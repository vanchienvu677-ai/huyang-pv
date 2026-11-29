//! GB/T 14689 图幅/比例自动选择与四大工程表格（标题栏、BOM、设计数据表、管口表、技术要求）排版

mod nozzle_and_notes;

use nozzle_and_notes::draw_tech_notes;
pub use nozzle_and_notes::{
    NozzleTableRow, build_equipment_tech_notes, draw_nozzle_table, format_pipe_spec,
};

use crate::dto::{ExportBomTable, ExportTechSummary};
use crate::dxf::details::draw_standard_welding_details;
use crate::dxf::projection::{
    AnchorBoltTemplateSpec, measure_primary_envelope, project_anchor_bolt_template_view,
    project_front_view, project_nozzle_orientation_view, project_unfold_plate_layout,
};
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::dxf::{DrawingLanguage, DxfExportOptions, PaperSize};
use crate::error::ExportError;
use pv_kernel::EvaluatedScene;
use pv_model::{AttachmentKind, LiningKind, MainComponentKind, PvDocument};

const STANDARD_SCALES: [f64; 10] = [5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 75.0, 100.0];

/// 自动匹配图幅与出图比例并组装完整 2D 工程图纸 `DrawingSheet`
pub fn build_engineering_sheet(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    bom: &ExportBomTable,
    tech: Option<&ExportTechSummary>,
    options: &DxfExportOptions,
) -> Result<DrawingSheet, ExportError> {
    if doc.assemblies.is_empty() {
        return Err(ExportError::EmptyScene(
            "当前文档无任何装配点，无法生成 DXF 工程图".to_string(),
        ));
    }

    let env = measure_primary_envelope(doc);
    let (paper, scale) = select_paper_and_scale(&env, options)?;
    let (pw, ph) = paper.dimensions_mm();
    let mut sheet = DrawingSheet::new(pw, ph, scale);

    // 模型空间 1:1 实体 + 放大 scale 倍图框
    let frame_w = pw * scale;
    let frame_h = ph * scale;
    let text_h = 3.5 * scale;
    let title_h = 5.0 * scale;

    // 1. GB/T 14689 图框（外框 0..W, 0..H；左侧装订边 25mm，其余三边 10mm）
    sheet.add_rect("PV_FRAME", 0.0, 0.0, frame_w, frame_h);
    let ix0 = 25.0 * scale;
    let iy0 = 10.0 * scale;
    let ix1 = frame_w - 10.0 * scale;
    let iy1 = frame_h - 10.0 * scale;
    sheet.add_rect("PV_FRAME", ix0, iy0, ix1 - ix0, iy1 - iy0);

    // 2. 右下角标题栏（GB/T 10609.1：180 × 56 mm）
    let tb_w = 180.0 * scale;
    let tb_h = 56.0 * scale;
    let tb_x = ix1 - tb_w;
    let tb_y = iy0;
    let lang = options.language;
    draw_title_block(
        &mut sheet, doc, scene, scale, tb_x, tb_y, tb_w, tb_h, text_h, title_h, lang, options,
    );

    // 3. 设计数据表 / 技术特性表（右上角向下生长，自动区分单腔/双腔换热器）
    let tech_bot_y = draw_design_data_table(
        &mut sheet, doc, scene, tech, tb_x, iy1, tb_w, scale, text_h, lang,
    );

    // 4. 管口表（紧贴设计数据表下方）
    let noz_top_y = tech_bot_y - 6.0 * scale;
    let noz_bot_y = draw_nozzle_table(&mut sheet, doc, tb_x, noz_top_y, tb_w, scale, text_h, lang);

    // 5. 零部件明细表（BOM 表，避让标题栏上方 SEC-28 存证校验行后由下向上生长；支持主体/管口明细表分离或自动续表）
    let signer_for_layout = options
        .sei_gate
        .as_ref()
        .map_or_else(crate::sei_gate::SeiComplianceGate::unsigned, Clone::clone);
    let trace_h_reserve =
        (signer_for_layout.traceability_lines(lang).len() as f64 + 1.0) * (text_h * 0.62);
    let bom_base_y = tb_y + tb_h + trace_h_reserve;
    let bom_avail_h = (noz_bot_y - 6.0 * scale - bom_base_y).max(32.0 * scale);
    let (bom_top_y, used_bom_continuation) = draw_bom_table(
        &mut sheet,
        bom,
        tb_x,
        bom_base_y,
        tb_w,
        scale,
        text_h,
        bom_avail_h,
        lang,
        options.separate_nozzle_bom,
    );

    // 6. 左侧/中部绘图区布局（立式高塔采用左主视 + 中列上下方位图/地脚模板/技术要求，杜绝视图重叠）
    let right_reserved_x = if used_bom_continuation {
        tb_x - tb_w - 8.0 * scale
    } else {
        tb_x
    };
    let draw_area_w = (right_reserved_x - ix0).max(100.0 * scale);
    let draw_area_h = (iy1 - iy0).max(100.0 * scale);

    let skirt_bolt_info = doc.assemblies.iter().find_map(|ap| {
        ap.main_chain.iter().find_map(|mc| match &mc.kind {
            MainComponentKind::Skirt {
                bottom_diameter_mm,
                thickness_mm,
                base_ring_od_mm,
                anchor_bolt_count,
                anchor_bolt_size,
                anchor_bolt_circle_mm,
                ..
            } if *anchor_bolt_count > 0 => Some((
                bottom_diameter_mm + 2.0 * thickness_mm,
                *base_ring_od_mm,
                *anchor_bolt_circle_mm,
                *anchor_bolt_count,
                anchor_bolt_size.clone(),
            )),
            _ => None,
        })
    });

    if env.is_vertical {
        let front_cx = ix0 + draw_area_w * 0.25;
        let front_cy = iy0 + draw_area_h * 0.52;
        project_front_view(&mut sheet, doc, bom, front_cx, front_cy, text_h);

        let mid_cx = ix0 + draw_area_w * 0.72;
        if options.include_nozzle_orientation_view {
            let noz_cy = iy0 + draw_area_h * 0.74;
            project_nozzle_orientation_view(
                &mut sheet,
                doc,
                mid_cx,
                noz_cy,
                env.max_shell_od_mm * 0.5,
                text_h,
            );
        }

        if let Some((skirt_od, br_od, bcd, bolt_cnt, bolt_size)) = skirt_bolt_info {
            let tpl_cy = iy0 + draw_area_h * 0.38;
            let max_tpl_r = (draw_area_w * 0.14).min(draw_area_h * 0.12);
            let spec = AnchorBoltTemplateSpec {
                skirt_od_mm: skirt_od,
                base_ring_od_mm: br_od,
                bcd_mm: bcd,
                bolt_count: bolt_cnt,
                bolt_size: &bolt_size,
                max_draw_radius: Some(max_tpl_r),
            };
            project_anchor_bolt_template_view(&mut sheet, mid_cx, tpl_cy, &spec, text_h);
        }

        let (notes_x, notes_y) = if noz_bot_y - bom_top_y > 45.0 * scale {
            (tb_x, noz_bot_y - 8.0 * scale)
        } else {
            (ix0 + draw_area_w * 0.46, iy0 + draw_area_h * 0.24)
        };
        draw_tech_notes(&mut sheet, doc, tech, notes_x, notes_y, text_h, lang);
        let _ = draw_standard_welding_details(
            &mut sheet,
            doc,
            ix0 + draw_area_w * 0.46,
            iy0 + 6.0 * scale,
            scale,
            text_h,
        );
    } else {
        let front_cx = ix0 + draw_area_w * 0.44;
        let front_cy = iy0 + draw_area_h * 0.62;
        project_front_view(&mut sheet, doc, bom, front_cx, front_cy, text_h);

        if options.include_nozzle_orientation_view {
            let noz_cx = ix0 + draw_area_w * 0.22;
            let noz_cy = iy0 + draw_area_h * 0.24;
            project_nozzle_orientation_view(
                &mut sheet,
                doc,
                noz_cx,
                noz_cy,
                env.max_shell_od_mm * 0.5,
                text_h,
            );
        }

        if let Some((skirt_od, br_od, bcd, bolt_cnt, bolt_size)) = skirt_bolt_info {
            let tpl_cx = ix0 + draw_area_w * 0.68;
            let tpl_cy = iy0 + draw_area_h * 0.24;
            let max_tpl_r = (draw_area_w * 0.16).min(draw_area_h * 0.14);
            let spec = AnchorBoltTemplateSpec {
                skirt_od_mm: skirt_od,
                base_ring_od_mm: br_od,
                bcd_mm: bcd,
                bolt_count: bolt_cnt,
                bolt_size: &bolt_size,
                max_draw_radius: Some(max_tpl_r),
            };
            project_anchor_bolt_template_view(&mut sheet, tpl_cx, tpl_cy, &spec, text_h);
        }

        let _ = draw_standard_welding_details(
            &mut sheet,
            doc,
            ix0 + draw_area_w * 0.44,
            iy0 + 6.0 * scale,
            scale,
            text_h,
        );

        let notes_x = if noz_bot_y - bom_top_y > 45.0 * scale {
            tb_x
        } else {
            ix0 + 8.0 * scale
        };
        let notes_y = if noz_bot_y - bom_top_y > 45.0 * scale {
            noz_bot_y - 8.0 * scale
        } else {
            iy0 + 55.0 * scale
        };
        draw_tech_notes(&mut sheet, doc, tech, notes_x, notes_y, text_h, lang);
    }

    // 8. 可选展开排板图（置于图幅右侧外独立参考区，不与总图图框重叠）
    if options.include_unfold_sheet {
        project_unfold_plate_layout(&mut sheet, doc, scene, frame_w + 40.0 * scale, iy0, text_h);
    }

    // 9. SEC-28 防伪水印（最后叠加，确保位于所有图元之上）
    //    是否绘制完全由签署状态决定，无任何选项可关闭。
    let gate = options
        .sei_gate
        .as_ref()
        .map_or_else(crate::sei_gate::SeiComplianceGate::unsigned, Clone::clone);
    crate::sei_gate::draw_sketch_watermark(&mut sheet, &gate, frame_w, frame_h, text_h * 3.2);

    Ok(sheet)
}

fn select_paper_and_scale(
    env: &crate::dxf::projection::VesselEnvelope2D,
    options: &DxfExportOptions,
) -> Result<(PaperSize, f64), ExportError> {
    let req_w = if env.is_vertical {
        env.radial_span_mm * 1.6
    } else {
        env.axial_length_mm * 1.35
    };
    let req_h = if env.is_vertical {
        env.axial_length_mm * 1.35
    } else {
        env.radial_span_mm * 1.8
    };

    if let (Some(paper), Some(scale)) = (options.paper_size, options.forced_scale) {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(ExportError::InvalidParameter(format!(
                "强制出图比例必须为正数: {scale}"
            )));
        }
        return Ok((paper, scale));
    }

    let papers: &[PaperSize] = match options.paper_size {
        Some(PaperSize::A3) => &[PaperSize::A3],
        Some(PaperSize::A2) => &[PaperSize::A2],
        Some(PaperSize::A1) => &[PaperSize::A1],
        Some(PaperSize::A0) => &[PaperSize::A0],
        None => &[PaperSize::A2, PaperSize::A1, PaperSize::A0],
    };

    for &paper in papers {
        let (pw, ph) = paper.dimensions_mm();
        let usable_w = (pw - 220.0).max(160.0);
        let usable_h = (ph - 40.0).max(160.0);
        for &scale in &STANDARD_SCALES {
            if let Some(forced) = options.forced_scale
                && (scale - forced).abs() > 1e-6
            {
                continue;
            }
            if req_w <= usable_w * scale && req_h <= usable_h * scale {
                return Ok((paper, scale));
            }
        }
    }

    Ok((
        options.paper_size.unwrap_or(PaperSize::A0),
        options.forced_scale.unwrap_or(100.0),
    ))
}

#[allow(clippy::too_many_arguments)]
fn draw_title_block(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    scale: f64,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    text_h: f64,
    title_h: f64,
    lang: DrawingLanguage,
    options: &DxfExportOptions,
) {
    sheet.add_rect("PV_TABLE", x, y, w, h);
    // 右侧标题区水平分栏
    let row1_y = y + 18.0 * scale;
    let row2_y = y + 36.0 * scale;
    let split_x = x + 70.0 * scale;
    sheet.add_line("PV_TABLE", split_x, row1_y, x + w, row1_y);
    sheet.add_line("PV_TABLE", split_x, row2_y, x + w, row2_y);
    // 左侧签字区与右侧标题区竖线（GB/T 10609.1）；签字栏内部三栏分隔由 sei.rs 负责
    sheet.add_line("PV_TABLE", split_x, y, split_x, y + h);

    // SEC-28：填入实际责任签署人（设计/校核/审核/审定），未签角色留空并标注（待签）
    let signer = options
        .sei_gate
        .as_ref()
        .map_or_else(crate::sei_gate::SeiComplianceGate::unsigned, Clone::clone);
    crate::dxf::sei::draw_signature_column(
        &mut *sheet,
        &signer,
        x,
        y,
        70.0 * scale,
        h,
        text_h,
        lang,
    );

    // SEC-28：特种设备设计许可编号 + SHA-256 存证校验（位于签字区下方通栏）
    let trace = signer.traceability_lines(lang);
    let trace_h = text_h * 0.62;
    for (i, line) in trace.iter().enumerate() {
        sheet.add_text(
            "PV_TEXT",
            x + 3.0 * scale,
            y + h + (i as f64 + 0.6) * trace_h,
            trace_h,
            0.0,
            TextAlign::Left,
            line,
        );
    }

    // 单位 / 设备名 / 位号 / 比例 / 质量
    sheet.add_text(
        "PV_TEXT",
        split_x + (w - 70.0 * scale) * 0.5,
        row2_y + 7.0 * scale,
        text_h,
        0.0,
        TextAlign::Center,
        &doc.meta.company_name,
    );
    sheet.add_text(
        "PV_TEXT",
        split_x + (w - 70.0 * scale) * 0.5,
        row1_y + 6.0 * scale,
        title_h,
        0.0,
        TextAlign::Center,
        format!("{} {}", doc.meta.equipment_tag, doc.meta.equipment_name),
    );
    let meta_line = match lang {
        DrawingLanguage::Chinese => format!(
            "比例 1:{scale:.0} | 净重 {:.0}kg | 水压重 {:.0}kg",
            scene.summary.dry_weight_kg, scene.summary.hydro_test_weight_kg
        ),
        DrawingLanguage::English => format!(
            "Scale 1:{scale:.0} | Dry {:.0}kg | Hydro {:.0}kg",
            scene.summary.dry_weight_kg, scene.summary.hydro_test_weight_kg
        ),
        DrawingLanguage::Bilingual => format!(
            "比例/Scale 1:{scale:.0} | 净重/Dry {:.0}kg | 水压/Hydro {:.0}kg",
            scene.summary.dry_weight_kg, scene.summary.hydro_test_weight_kg
        ),
    };
    sheet.add_text(
        "PV_TEXT",
        split_x + 4.0 * scale,
        y + 6.0 * scale,
        text_h * 0.78,
        0.0,
        TextAlign::Left,
        meta_line,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_bom_table(
    sheet: &mut DrawingSheet,
    bom: &ExportBomTable,
    x: f64,
    base_y: f64,
    w: f64,
    scale: f64,
    text_h: f64,
    max_col_height: f64,
    lang: DrawingLanguage,
    separate_nozzle_bom: bool,
) -> (f64, bool) {
    // 借鉴高惠/VCAD 习惯：支持将「主体零部件明细表」与「管口成套明细表」拆分为左右两张独立表
    if separate_nozzle_bom {
        let (main_bom, noz_bom) = bom.split_main_and_nozzle();
        if !main_bom.rows.is_empty() && !noz_bom.rows.is_empty() {
            let max_len = main_bom.rows.len().max(noz_bom.rows.len());
            let row_h = if max_len > 26 {
                4.5 * scale
            } else if max_len > 15 {
                5.5 * scale
            } else {
                6.8 * scale
            };
            let cap_per_col = ((max_col_height / row_h).floor() as usize)
                .saturating_sub(2)
                .clamp(6, 44);
            let main_shown = main_bom.rows.len().min(cap_per_col);
            let noz_shown = noz_bom.rows.len().min(cap_per_col);
            let main_title = format!(
                "{}：{:.1} kg ({}/{})",
                lang.pick("主体明细表", "Main Vessel BOM"),
                main_bom.total_weight_kg,
                main_shown,
                main_bom.rows.len()
            );
            let noz_title = format!(
                "{}：{:.1} kg | {} {:.1} kg",
                lang.pick("管口明细表", "Nozzle BOM"),
                noz_bom.total_weight_kg,
                lang.pick("总净重", "Total"),
                bom.total_weight_kg
            );
            let top_y = draw_bom_column(
                sheet,
                &main_bom.rows[..main_shown],
                x,
                base_y,
                w,
                row_h,
                scale,
                text_h,
                &main_title,
                lang,
                false,
            );
            let left_x = x - w - 6.0 * scale;
            let _ = draw_bom_column(
                sheet,
                &noz_bom.rows[..noz_shown],
                left_x,
                base_y,
                w,
                row_h,
                scale,
                text_h,
                &noz_title,
                lang,
                true,
            );
            return (top_y, true);
        }
    }

    let row_h = if bom.rows.len() > 30 {
        4.3 * scale
    } else if bom.rows.len() > 18 {
        5.4 * scale
    } else {
        7.0 * scale
    };
    let cap_per_col = ((max_col_height / row_h).floor() as usize)
        .saturating_sub(2)
        .clamp(6, 44);
    let primary_cnt = bom.rows.len().min(cap_per_col);
    let remain = bom.rows.len().saturating_sub(primary_cnt);
    let cont_cnt = remain.min(cap_per_col);
    let omitted = bom.rows.len().saturating_sub(primary_cnt + cont_cnt);

    let primary_footer = if cont_cnt > 0 {
        format!(
            "{} ({})",
            lang.pick("零件明细表（余项见左侧续表）", "PARTS LIST (Cont. Left)"),
            bom.rows.len()
        )
    } else if omitted > 0 {
        format!(
            "{}：{:.1} kg ({}, +{} BOM)",
            lang.pick("设备总净重合计", "Total Net Weight"),
            bom.total_weight_kg,
            bom.rows.len(),
            omitted
        )
    } else {
        format!(
            "{}：{:.1} kg ({})",
            lang.pick("设备总净重合计", "Total Net Weight"),
            bom.total_weight_kg,
            bom.rows.len()
        )
    };
    let top_y = draw_bom_column(
        sheet,
        &bom.rows[..primary_cnt],
        x,
        base_y,
        w,
        row_h,
        scale,
        text_h,
        &primary_footer,
        lang,
        false,
    );

    if cont_cnt > 0 {
        let cont_x = x - w - 6.0 * scale;
        let cont_footer = if omitted > 0 {
            format!(
                "{} {:.1} kg (+{} BOM)",
                lang.pick("明细表（续）总净重", "BOM (Cont.) Total"),
                bom.total_weight_kg,
                omitted
            )
        } else {
            format!(
                "{}：{:.1} kg ({})",
                lang.pick("明细表（续）设备总净重合计", "BOM (Cont.) Total Net Weight"),
                bom.total_weight_kg,
                bom.rows.len()
            )
        };
        let _ = draw_bom_column(
            sheet,
            &bom.rows[primary_cnt..primary_cnt + cont_cnt],
            cont_x,
            base_y,
            w,
            row_h,
            scale,
            text_h,
            &cont_footer,
            lang,
            false,
        );
        return (top_y, true);
    }

    (top_y, false)
}

/// 自适应格式化明细表单重/总重：小件（<1kg）保留 3 位小数，中件（<10kg）2 位，大件 1 位
#[must_use]
pub fn format_bom_weight(kg: f64) -> String {
    let v = if kg.is_finite() && kg >= 0.0 { kg } else { 0.0 };
    if v > 0.0 && v < 1.0 {
        format!("{v:.3}")
    } else if v < 10.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.1}")
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_bom_column(
    sheet: &mut DrawingSheet,
    rows: &[crate::dto::ExportBomRow],
    x: f64,
    base_y: f64,
    w: f64,
    row_h: f64,
    scale: f64,
    text_h: f64,
    summary_text: &str,
    lang: DrawingLanguage,
    is_nozzle_table: bool,
) -> f64 {
    // 底行表头 + 数据行 + 顶行净重总计（严格按 GB/T 10609.2 / 化工院习惯由下向上生长）
    let total_rows = rows.len() + 2;
    let total_h = row_h * (total_rows as f64);
    let data_top_y = base_y + row_h * ((rows.len() + 1) as f64);

    sheet.add_rect("PV_TABLE", x, base_y, w, total_h);
    sheet.add_line("PV_TABLE", x, base_y + row_h, x + w, base_y + row_h);

    // 对标化工院 9 列明细表：
    // - 主体/总明细表：件号 | 图号/标准号 | 名称 | 规格 | 材料 | 数量 | 单重 | 总重 | 备注
    // - 管口明细表：   管口 | 件号 | 标准号 | 名称 | 规格 | 材料 | 数量 | 单重 | 总重
    let col_fracs: [f64; 9] = if is_nozzle_table {
        [0.07, 0.05, 0.17, 0.13, 0.21, 0.12, 0.05, 0.10, 0.10]
    } else {
        [0.05, 0.17, 0.14, 0.19, 0.11, 0.05, 0.08, 0.08, 0.13]
    };
    let mut col_x = [0.0_f64; 10];
    col_x[0] = x;
    for i in 0..9 {
        col_x[i + 1] = col_x[i] + w * col_fracs[i];
    }
    for &cx in &col_x[1..9] {
        sheet.add_line("PV_TABLE", cx, base_y, cx, data_top_y);
    }

    let headers: [&str; 9] = if is_nozzle_table {
        match lang {
            DrawingLanguage::Chinese => [
                "管口",
                "件号",
                "标准号",
                "名称",
                "规格",
                "材料",
                "数量",
                "单重",
                "总重",
            ],
            DrawingLanguage::English => [
                "Mark", "No.", "Std.", "Part", "Spec.", "Mat.", "Qty", "Unit", "Total",
            ],
            DrawingLanguage::Bilingual => [
                "管口/Mk",
                "号/No",
                "标准/Std",
                "名称/Nm",
                "规格/Sp",
                "材/Mat",
                "数/Q",
                "单/Ut",
                "总/Tot",
            ],
        }
    } else {
        match lang {
            DrawingLanguage::Chinese => [
                "件号",
                "图号/标准号",
                "名称",
                "规格",
                "材料",
                "数量",
                "单重",
                "总重",
                "备注",
            ],
            DrawingLanguage::English => [
                "No.",
                "Dwg./Std.",
                "Part",
                "Spec.",
                "Mat.",
                "Qty",
                "Unit",
                "Total",
                "Remark",
            ],
            DrawingLanguage::Bilingual => [
                "号/No",
                "图号/Std",
                "名称/Nm",
                "规格/Sp",
                "材/Mat",
                "数/Q",
                "单/Ut",
                "总/Tot",
                "备注/Rm",
            ],
        }
    };

    for (ci, hdr) in headers.iter().enumerate() {
        let cx = 0.5 * (col_x[ci] + col_x[ci + 1]);
        sheet.add_text(
            "PV_TEXT",
            cx,
            base_y + row_h * 0.28,
            text_h * 0.58,
            0.0,
            TextAlign::Center,
            *hdr,
        );
    }

    for (i, row) in rows.iter().enumerate() {
        let ry = base_y + row_h * ((i + 1) as f64);
        sheet.add_line("PV_TABLE", x, ry + row_h, x + w, ry + row_h);
        let short_std: String = row.standard_or_drawing.chars().take(18).collect();
        let short_name: String = row.name.chars().take(12).collect();
        let short_spec: String = row.effective_spec().chars().take(20).collect();
        let short_mat: String = row.material.chars().take(11).collect();
        let short_rmk: String = row.effective_remark().chars().take(12).collect();
        let unit_wt = format_bom_weight(row.unit_weight_kg);
        let tot_wt = format_bom_weight(row.total_weight_kg);

        let cells: [(String, TextAlign); 9] = if is_nozzle_table {
            let tag: String = row
                .nozzle_tag
                .as_deref()
                .unwrap_or(&row.name)
                .chars()
                .take(6)
                .collect();
            [
                (tag, TextAlign::Center),
                (format!("{:>2}", row.item_no), TextAlign::Center),
                (short_std, TextAlign::Left),
                (short_name, TextAlign::Left),
                (short_spec, TextAlign::Left),
                (short_mat, TextAlign::Center),
                (format!("{}", row.quantity), TextAlign::Center),
                (unit_wt, TextAlign::Center),
                (tot_wt, TextAlign::Center),
            ]
        } else {
            [
                (format!("{:>2}", row.item_no), TextAlign::Center),
                (short_std, TextAlign::Left),
                (short_name, TextAlign::Left),
                (short_spec, TextAlign::Left),
                (short_mat, TextAlign::Center),
                (format!("{}", row.quantity), TextAlign::Center),
                (unit_wt, TextAlign::Center),
                (tot_wt, TextAlign::Center),
                (short_rmk, TextAlign::Left),
            ]
        };

        for (ci, (val, align)) in cells.iter().enumerate() {
            let tx = match align {
                TextAlign::Left => col_x[ci] + 1.2 * scale,
                TextAlign::Center => 0.5 * (col_x[ci] + col_x[ci + 1]),
                TextAlign::Right => col_x[ci + 1] - 1.2 * scale,
            };
            sheet.add_text(
                "PV_TEXT",
                tx,
                ry + row_h * 0.28,
                text_h * 0.54,
                0.0,
                *align,
                val,
            );
        }
    }

    sheet.add_text(
        "PV_TEXT",
        x + 3.0 * scale,
        data_top_y + row_h * 0.28,
        text_h * 0.70,
        0.0,
        TextAlign::Left,
        summary_text,
    );

    base_y + total_h
}

#[allow(clippy::too_many_arguments)]
fn draw_design_data_table(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
    x: f64,
    top_y: f64,
    w: f64,
    scale: f64,
    text_h: f64,
    lang: DrawingLanguage,
) -> f64 {
    let is_dual = doc.meta.design_pressure_b_mpa > 0.0
        || doc.assemblies.iter().any(|a| {
            a.main_chain.iter().any(|m| {
                m.attachments
                    .iter()
                    .any(|att| matches!(att.kind, AttachmentKind::TubeBundle { .. }))
            })
        });

    let mut rows: Vec<(String, String)> = Vec::new();
    rows.push((
        lang.pick("设计数据表", "DESIGN DATA"),
        if is_dual {
            lang.pick("壳程 / 管程", "Shell / Tube")
        } else {
            lang.pick("单腔", "Single")
        },
    ));
    rows.push((
        lang.pick("设计压力 (MPa)", "Design Press. (MPa)"),
        if is_dual {
            format!(
                "{:.2} / {:.2}",
                doc.meta.design_pressure_a_mpa, doc.meta.design_pressure_b_mpa
            )
        } else {
            format!("{:.2}", doc.meta.design_pressure_a_mpa)
        },
    ));
    rows.push((
        lang.pick("设计温度 (℃)", "Design Temp. (C)"),
        if is_dual {
            format!(
                "{:.0} / {:.0}",
                doc.meta.design_temp_a_c, doc.meta.design_temp_b_c
            )
        } else {
            format!("{:.0}", doc.meta.design_temp_a_c)
        },
    ));
    rows.push((
        lang.pick("设计规范", "Design Code"),
        doc.meta.design_code.clone(),
    ));
    rows.push((
        lang.pick("设计使用年限", "Design Life"),
        format!("{} {}", doc.meta.design_life_years, lang.pick("年", "yr")),
    ));
    rows.push((lang.pick("介质", "Medium"), doc.meta.medium.clone()));
    if doc.meta.design_pressure_a_mpa <= 0.0 {
        rows.push((
            lang.pick("容器类别", "Vessel Category"),
            lang.pick("常压非监检容器", "Atmospheric Vessel"),
        ));
    } else {
        rows.push((
            lang.pick("TSG 21-2016 类别", "TSG 21-2016 Category"),
            tech.map(|t| t.tsg21_category.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| scene.summary.tsg21_category.clone()),
        ));
    }
    rows.push((
        lang.pick("焊接接头系数 / 腐蚀裕量", "Joint Eff. / Corr. Allow."),
        format!(
            "{:.2} / {:.1}mm",
            doc.meta.weld_joint_efficiency, doc.meta.corr_allow_a_mm
        ),
    ));
    let mut shell_mats: Vec<String> = Vec::new();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if !mc.material.trim().is_empty() && !shell_mats.contains(&mc.material) {
                shell_mats.push(mc.material.clone());
            }
        }
    }
    if !shell_mats.is_empty() {
        rows.push((
            lang.pick("主要受压元件材质", "Main Shell Materials"),
            shell_mats
                .into_iter()
                .take(3)
                .collect::<Vec<_>>()
                .join(" / "),
        ));
    }
    rows.push((
        lang.pick("全容积 (m³)", "Total Volume (m³)"),
        format!("{:.2}", scene.summary.total_internal_vol_m3),
    ));
    rows.push((
        lang.pick("净重/操作/充水 (kg)", "Empty/Oper./Full Wt (kg)"),
        format!(
            "{:.0} / {:.0} / {:.0}",
            scene.summary.dry_weight_kg,
            scene.summary.operating_weight_kg,
            scene.summary.hydro_test_weight_kg
        ),
    ));
    let ndt_desc = doc
        .meta
        .extra_params
        .get("无损检测")
        .cloned()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| {
            if doc.meta.design_pressure_a_mpa <= 0.0 {
                "A/B:20%RT-III; C/D:100%MT-I".to_string()
            } else if let Some(t) = tech
                && !t.ndt_requirement.is_empty()
            {
                format!("A/B:{}; C/D:100%MT-I", t.ndt_requirement)
            } else {
                "A/B:20%RT-II; C/D:100%MT-I".to_string()
            }
        });
    rows.push((lang.pick("无损检测 (NDT)", "NDT Requirement"), ndt_desc));
    if doc.meta.design_pressure_a_mpa <= 0.0 {
        rows.push((
            lang.pick("试验要求", "Test Requirement"),
            lang.pick("盛水试验（常压容器）", "Water Fill Leak Test (ATM)"),
        ));
    } else if let Some(t) = tech
        && !t.pressure_test_desc.is_empty()
    {
        rows.push((
            lang.pick("耐压试验", "Pressure Test"),
            t.pressure_test_desc.clone(),
        ));
    }
    // ---- 对标 VCAD 18 项 / 高惠 .ghpv contrast 表补齐的缺失项 ----
    // 这些字段高惠 .ghpv 的 contrast 表中全部具备（已核实真实文件 223 键），
    // 且 ghpv.rs 导入时已整体 dump 进 extra_params，故此处只需按高惠真实键名渲染，
    // 无需改动 pv-model。键名与中文标签的映射即"高惠技术特性表字段对照表"。
    const GAOHUI_TECH_KEYS: [(&str, &str); 8] = [
        // (高惠 .ghpv contrast 键, 图面中文标签)
        ("WorkingPressureA", "最高工作压力 (MPa)"),
        ("WorkingTemperatureA", "工作温度 (℃)"),
        ("LEAKAGETESTINGA", "气密性/泄漏试验"),
        ("DesignExPressureA", "设计外压/负压 (MPa)"),
        ("pwhtA", "焊后热处理 (PWHT)"),
        ("mtpipenameA", "接管材料"),
        ("mtgasketnameA", "垫片材料"),
        ("PERMISSIONLEVEL", "特种设备设计许可级别"),
    ];
    for (key, label) in GAOHUI_TECH_KEYS {
        if let Some(val) = doc.meta.extra_params.get(key)
            && !val.trim().is_empty()
        {
            rows.push((label.to_string(), val.trim().to_string()));
        }
    }
    // 高惠的四级签署链（dwgdesign/dwgckd/dwgdiscapp/dwgappr + dwgdate + dwgdescription）
    // 与 SEC-28 门禁互为补充：此处呈报签署状态，便于图审前核对。
    if let Some(desc) = doc
        .meta
        .extra_params
        .get("dwgdescription")
        .filter(|s| !s.trim().is_empty())
    {
        let signers = [
            ("dwgdesign", "设计"),
            ("dwgckd", "校核"),
            ("dwgdiscapp", "审定"),
            ("dwgappr", "批准"),
        ]
        .iter()
        .filter_map(|(k, lbl)| {
            doc.meta
                .extra_params
                .get(*k)
                .filter(|s| !s.trim().is_empty())
                .map(|s| format!("{lbl}:{}", s.trim()))
        })
        .collect::<Vec<_>>();
        let date = doc
            .meta
            .extra_params
            .get("dwgdate")
            .filter(|s| !s.trim().is_empty())
            .map(|s| format!(" 日期:{}", s.trim()))
            .unwrap_or_default();
        rows.push((
            "图签状态".to_string(),
            if signers.is_empty() {
                format!("{}{}", desc.trim(), date)
            } else {
                format!("{} | {}{}", desc.trim(), signers.join(" / "), date)
            },
        ));
    }
    for key in ["基本风压Po(Pa)", "抗震设防烈度", "保温层厚度(mm)"] {
        if let Some(val) = doc.meta.extra_params.get(key)
            && !val.trim().is_empty()
        {
            rows.push((key.to_string(), val.clone()));
        }
    }
    if doc.lining.kind != LiningKind::None {
        rows.push((
            "特种防腐内衬".to_string(),
            format!(
                "{} {:.1}mm (电火花 {:.0}kV)",
                doc.lining.kind.label(),
                doc.lining.thickness_mm,
                doc.lining.spark_test_kv
            ),
        ));
    }

    let row_h = if rows.len() > 12 {
        5.8 * scale
    } else {
        6.8 * scale
    };
    let total_h = row_h * (rows.len() as f64);
    let bot_y = top_y - total_h;
    sheet.add_rect("PV_TABLE", x, bot_y, w, total_h);
    let mid_x = x + w * 0.44;
    sheet.add_line("PV_TABLE", mid_x, bot_y, mid_x, top_y);

    for (i, (k, v)) in rows.iter().enumerate() {
        let ry = top_y - row_h * ((i + 1) as f64);
        sheet.add_line("PV_TABLE", x, ry, x + w, ry);
        sheet.add_text(
            "PV_TEXT",
            x + 2.5 * scale,
            ry + row_h * 0.28,
            text_h * 0.74,
            0.0,
            TextAlign::Left,
            k,
        );
        sheet.add_text(
            "PV_TEXT",
            mid_x + 2.5 * scale,
            ry + row_h * 0.28,
            text_h * 0.74,
            0.0,
            TextAlign::Left,
            v,
        );
    }

    bot_y
}
