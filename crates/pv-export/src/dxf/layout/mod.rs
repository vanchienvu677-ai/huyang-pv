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

/// 从 `extra_params` 按候选键顺序取首个非空文本（无 typed accessor 的旧键专用）
fn design_extra_text(meta: &pv_model::ProjectMeta, keys: &[&str]) -> Option<String> {
    keys.iter()
        .find_map(|key| meta.extra_params.get(*key))
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// 主体受压元件材质：保留「Q245R衬HRLL」「16MnDR内衬PTFE」等已有衬里后缀，
/// 未写后缀但文档配置了内衬时按语言补出后缀，避免把衬里设备画成裸碳钢。
fn shell_material_label(material: &str, lining: LiningKind, lang: DrawingLanguage) -> String {
    let mat = material.trim();
    if mat.is_empty() {
        return String::new();
    }
    let already_lined = mat.contains('衬') || mat.contains('+') || mat.contains('/');
    if lining == LiningKind::None || already_lined {
        return mat.to_string();
    }
    let code = lining.code();
    let (zh_suffix, en_suffix) = match lining {
        LiningKind::Ptfe => (format!("内衬{code}"), format!("lined {code}")),
        LiningKind::Rubber | LiningKind::ButylRubber => (
            format!("衬{}", lining.label().trim_start_matches('衬')),
            format!("lined {code}"),
        ),
        _ => (format!("衬{code}"), format!("lined {code}")),
    };
    match lang {
        DrawingLanguage::English => format!("{mat} {en_suffix}"),
        DrawingLanguage::Bilingual => format!("{mat}{zh_suffix} / {mat} {en_suffix}"),
        DrawingLanguage::Chinese => format!("{mat}{zh_suffix}"),
    }
}

/// 容器类别归一：上游「第 I/II 类压力容器」「非监检范围（常压/微型）」等文案
/// 收敛为图面惯用的「Ⅰ/Ⅱ类」「常压(ATM)」写法，双语各自表述。
fn vessel_category_label(raw: &str, lang: DrawingLanguage) -> String {
    let text = raw.trim();
    if text.is_empty()
        || text.contains("非监检")
        || text.contains("常压")
        || text.contains("不属于")
        || text.to_uppercase().contains("ATM")
    {
        return lang.pick("常压(ATM)", "Atmospheric (ATM)");
    }
    let mut classes: Vec<&str> = Vec::new();
    if text.contains('Ⅰ') || (text.contains(" I ") && !text.contains(" II ")) {
        classes.push("Ⅰ");
    }
    if text.contains('Ⅱ') || text.contains(" II ") || text.contains("ClassII") {
        classes.push("Ⅱ");
    }
    if text.contains('Ⅲ') || text.contains(" III ") || text.contains("ClassIII") {
        classes.push("Ⅲ");
    }
    if classes.is_empty() {
        return lang.pick(text, text);
    }
    let joined = classes.join("/");
    lang.pick(&format!("{joined}类"), &format!("Class {joined}"))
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
    let meta = &doc.meta;
    let is_dual = meta.design_pressure_b_mpa > 0.0
        || doc.assemblies.iter().any(|a| {
            a.main_chain.iter().any(|m| {
                m.attachments
                    .iter()
                    .any(|att| matches!(att.kind, AttachmentKind::TubeBundle { .. }))
            })
        });

    // (标签, 值)：值为 None 表示跨双栏的分区标题行
    let mut rows: Vec<(String, Option<String>)> = Vec::new();
    rows.push((
        lang.pick("设计数据表", "DESIGN DATA"),
        Some(if is_dual {
            lang.pick("壳程 / 管程", "Shell / Tube")
        } else {
            lang.pick("单腔", "Single")
        }),
    ));

    // ---------------- 一、设计参数区 ----------------
    rows.push((lang.pick("一、设计参数区", "1. Design Parameters"), None));
    rows.push((
        lang.pick("设计压力 (MPa)", "Design Press. (MPa)"),
        Some(if is_dual {
            format!(
                "{:.2} / {:.2}",
                meta.design_pressure_a_mpa, meta.design_pressure_b_mpa
            )
        } else {
            format!("{:.2}", meta.design_pressure_a_mpa)
        }),
    ));
    rows.push((
        lang.pick("设计温度 (℃)", "Design Temp. (C)"),
        Some(if is_dual {
            format!("{:.0} / {:.0}", meta.design_temp_a_c, meta.design_temp_b_c)
        } else {
            format!("{:.0}", meta.design_temp_a_c)
        }),
    ));
    // 工作压力 / 温度统一走 M 泳道 typed accessor（兼容旧中文键与 GHPV 英文键）
    rows.push((
        lang.pick("最高工作压力 (MPa)", "Working Press. (MPa)"),
        Some(
            meta.working_pressure_mpa()
                .map(|v| format!("{v}"))
                .unwrap_or_else(|| lang.pick("未录入", "N/A")),
        ),
    ));
    rows.push((
        lang.pick("工作温度 (℃)", "Working Temp. (C)"),
        Some(
            meta.working_temp_c()
                .map(|v| format!("{v}"))
                .unwrap_or_else(|| lang.pick("未录入", "N/A")),
        ),
    ));
    rows.push((
        lang.pick("设计规范", "Design Code"),
        Some(meta.design_code.clone()),
    ));
    let design_life = format!("{} {}", meta.design_life_years, lang.pick("年", "yr"));
    rows.push((
        lang.pick("设计使用年限", "Design Life"),
        Some(match meta.design_life_note() {
            Some(note) if !note.trim().is_empty() => format!("{design_life}（{note}）"),
            _ => design_life,
        }),
    ));
    rows.push((lang.pick("介质", "Medium"), Some(meta.medium.clone())));
    rows.push((
        lang.pick("介质相态", "Medium Phase"),
        Some(
            meta.medium_phase()
                .map_or_else(|| lang.pick("未录入", "N/A"), |v| v.label().to_string()),
        ),
    ));
    rows.push((
        lang.pick("TSG 21 介质分组", "TSG 21 Medium Group"),
        Some(
            meta.tsg21_medium_group()
                .map_or_else(|| lang.pick("未录入", "N/A"), |v| v.label().to_string()),
        ),
    ));
    rows.push((
        lang.pick("物料密度 (kg/m³)", "Fluid Density (kg/m³)"),
        Some(format!("{:.1}", meta.fluid_density_kg_m3)),
    ));
    rows.push((
        lang.pick("全容积 (m³)", "Total Volume (m³)"),
        Some(format!("{:.2}", scene.summary.total_internal_vol_m3)),
    ));
    // 容器类别归一为「Ⅰ/Ⅱ类」「常压(ATM)」写法
    let category_raw = tech
        .map(|t| t.tsg21_category.as_str())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(scene.summary.tsg21_category.as_str());
    rows.push((
        lang.pick("容器类别", "Vessel Category"),
        Some(vessel_category_label(category_raw, lang)),
    ));
    // MAWP 无 typed 字段：按弹窗/高惠可能写入的键名回退；未录入显示占位，不虚构数值
    rows.push((
        lang.pick("MAWP (MPa)", "MAWP (MPa)"),
        Some(
            design_extra_text(
                meta,
                &["MAWP(MPa)", "MAWP", "最大允许工作压力(MPa)", "mawpA"],
            )
            .unwrap_or_else(|| lang.pick("—", "N/A")),
        ),
    ));
    rows.push((
        lang.pick("充装系数", "Filling Ratio"),
        Some(design_extra_text(meta, &["充装系数"]).unwrap_or_else(|| lang.pick("—", "N/A"))),
    ));
    rows.push((
        lang.pick("焊接接头系数 / 腐蚀裕量", "Joint Eff. / Corr. Allow."),
        Some(format!(
            "{:.2} / {:.1}mm",
            meta.weld_joint_efficiency, meta.corr_allow_a_mm
        )),
    ));
    rows.push((
        lang.pick("B 腔腐蚀裕量 (mm)", "B-side Corr. Allow. (mm)"),
        Some(format!("{:.1}", meta.corr_allow_b_mm)),
    ));
    // 主体材质支持「Q245R衬HRLL」「16MnDR内衬PTFE」等衬里后缀写法
    let mut shell_mats: Vec<String> = Vec::new();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            let labeled = shell_material_label(&mc.material, doc.lining.kind, lang);
            if !labeled.is_empty() && !shell_mats.contains(&labeled) {
                shell_mats.push(labeled);
            }
        }
    }
    if !shell_mats.is_empty() {
        rows.push((
            lang.pick("主要受压元件材质", "Main Shell Materials"),
            Some(
                shell_mats
                    .into_iter()
                    .take(3)
                    .collect::<Vec<_>>()
                    .join(" / "),
            ),
        ));
    }
    // 环境载荷与场地参数归入设计参数区
    for (key, label_zh, label_en) in [
        (
            "基本风压Po(Pa)",
            "基本风压 Po (Pa)",
            "Basic Wind Press. (Pa)",
        ),
        ("地面粗糙度类别", "地面粗糙度类别", "Terrain Roughness"),
        ("抗震设防烈度", "抗震设防烈度", "Seismic Fortification"),
        ("基本雪压(Pa)", "基本雪压 (Pa)", "Basic Snow Load (Pa)"),
        ("场地类别", "场地类别", "Site Category"),
        ("安全技术规范", "安全技术规范", "Safety Technical Code"),
        ("介质特性", "介质特性", "Medium Hazard"),
    ] {
        if let Some(val) = design_extra_text(meta, &[key]) {
            rows.push((lang.pick(label_zh, label_en), Some(val)));
        }
    }
    rows.push((
        lang.pick("填料信息", "Filler Info"),
        Some(
            meta.filler_info()
                .map_or_else(|| lang.pick("无", "None"), str::to_string),
        ),
    ));
    rows.push((
        lang.pick("净重/操作/充水 (kg)", "Empty/Oper./Full Wt (kg)"),
        Some(format!(
            "{:.0} / {:.0} / {:.0}",
            scene.summary.dry_weight_kg,
            scene.summary.operating_weight_kg,
            scene.summary.hydro_test_weight_kg
        )),
    ));

    // ---------------- 二、制造检验要求区 ----------------
    rows.push((
        lang.pick("二、制造检验要求区", "2. Fabrication & Inspection"),
        None,
    ));
    rows.push((
        lang.pick("焊接规程", "Welding Procedure"),
        Some(design_extra_text(meta, &["焊接规程"]).unwrap_or_else(|| lang.pick("—", "N/A"))),
    ));
    rows.push((
        lang.pick("焊接材料", "Welding Consumables"),
        Some(design_extra_text(meta, &["焊材标准"]).unwrap_or_else(|| lang.pick("—", "N/A"))),
    ));
    // 无损检测统一走 M 泳道 TechSpecKey accessor：弹窗写「无损检测要求」，图纸不再直读旧「无损检测」键
    let ndt_desc = meta
        .ndt_requirement()
        .map(str::to_string)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| {
            if meta.design_pressure_a_mpa <= 0.0 {
                lang.pick("A/B:20%RT-III; C/D:100%MT-I", "A/B:20%RT-III; C/D:100%MT-I")
            } else if let Some(t) = tech
                && !t.ndt_requirement.is_empty()
            {
                format!("A/B:{}; C/D:100%MT-I", t.ndt_requirement)
            } else {
                lang.pick("A/B:20%RT-II; C/D:100%MT-I", "A/B:20%RT-II; C/D:100%MT-I")
            }
        });
    rows.push((
        lang.pick("无损检测 (NDT)", "NDT Requirement"),
        Some(ndt_desc),
    ));
    rows.push((
        lang.pick("焊后热处理 (PWHT)", "PWHT"),
        Some(
            meta.pwht()
                .map_or_else(|| lang.pick("—", "N/A"), str::to_string),
        ),
    ));
    rows.push((
        lang.pick("泄漏试验", "Leak Test"),
        Some(
            meta.leak_test()
                .map_or_else(|| lang.pick("—", "N/A"), str::to_string),
        ),
    ));
    if meta.design_pressure_a_mpa <= 0.0 {
        rows.push((
            lang.pick("试验要求", "Test Requirement"),
            Some(lang.pick("盛水试漏 48h（常压）", "Water Fill Leak Test 48h (ATM)")),
        ));
    } else if let Some(t) = tech
        && !t.pressure_test_desc.is_empty()
    {
        rows.push((
            lang.pick("耐压试验", "Pressure Test"),
            Some(t.pressure_test_desc.clone()),
        ));
    }
    rows.push((
        lang.pick("保温材料", "Insulation Material"),
        Some(
            meta.insulation_material()
                .map_or_else(|| lang.pick("—", "N/A"), str::to_string),
        ),
    ));
    rows.push((
        lang.pick("保温层厚度 (mm)", "Insulation Thickness (mm)"),
        Some(
            meta.insulation_thickness_mm()
                .map_or_else(|| lang.pick("—", "N/A"), |v| format!("{v}")),
        ),
    ));
    if doc.lining.kind != LiningKind::None {
        rows.push((
            lang.pick("特种防腐内衬", "Special Lining"),
            Some(format!(
                "{} {:.1}mm (电火花 {:.0}kV)",
                doc.lining.kind.label(),
                doc.lining.thickness_mm,
                doc.lining.spark_test_kv
            )),
        ));
    }
    // .ghpv 独有且无 typed accessor 的制造检验键（已被 accessor 覆盖的 4 项不再重复渲染）
    for (key, label_zh, label_en) in [
        (
            "DesignExPressureA",
            "设计外压/负压 (MPa)",
            "External Design Press. (MPa)",
        ),
        ("mtpipenameA", "接管材料", "Nozzle Material"),
        ("mtgasketnameA", "垫片材料", "Gasket Material"),
        (
            "PERMISSIONLEVEL",
            "特种设备设计许可级别",
            "Design License Level",
        ),
        ("油漆包装运输", "油漆包装运输", "Painting & Packing"),
    ] {
        if let Some(val) = design_extra_text(meta, &[key]) {
            rows.push((lang.pick(label_zh, label_en), Some(val)));
        }
    }
    // 高惠四级签署链与 SEC-28 门禁互补：此处呈报签署状态便于图审前核对
    if let Some(desc) = design_extra_text(meta, &["dwgdescription"]) {
        let signers = [
            ("dwgdesign", "设计"),
            ("dwgckd", "校核"),
            ("dwgdiscapp", "审定"),
            ("dwgappr", "批准"),
        ]
        .iter()
        .filter_map(|(k, lbl)| design_extra_text(meta, &[*k]).map(|s| format!("{lbl}:{s}")))
        .collect::<Vec<_>>();
        let date = design_extra_text(meta, &["dwgdate"])
            .map(|s| format!(" 日期:{s}"))
            .unwrap_or_default();
        rows.push((
            lang.pick("图签状态", "Signature Status"),
            Some(if signers.is_empty() {
                format!("{desc}{date}")
            } else {
                format!("{desc} | {}{date}", signers.join(" / "))
            }),
        ));
    }
    // 备注行：监检说明走 accessor 优先，旧「备注」键回退
    if let Some(remark) = meta
        .supervision_note()
        .map(str::to_string)
        .filter(|s| !s.is_empty())
        .or_else(|| design_extra_text(meta, &["备注"]))
    {
        rows.push((lang.pick("备注", "Remarks"), Some(remark)));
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

    for (i, (k, v)) in rows.iter().enumerate() {
        let ry = top_y - row_h * ((i + 1) as f64);
        sheet.add_line("PV_TABLE", x, ry, x + w, ry);
        // 分区标题跨双栏，不画中间竖线；数据行才保留两栏分隔
        if v.is_some() {
            sheet.add_line("PV_TABLE", mid_x, ry, mid_x, ry + row_h);
        }
        let is_section = v.is_none();
        sheet.add_text(
            "PV_TEXT",
            x + 2.5 * scale,
            ry + row_h * 0.28,
            text_h * if is_section { 0.80 } else { 0.74 },
            0.0,
            TextAlign::Left,
            k,
        );
        if let Some(value) = v {
            sheet.add_text(
                "PV_TEXT",
                mid_x + 2.5 * scale,
                ry + row_h * 0.28,
                text_h * 0.74,
                0.0,
                TextAlign::Left,
                value,
            );
        }
    }

    bot_y
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dxf::{DxfTextEncoding, export_dxf_to_string};
    use pv_kernel::evaluate_document;
    use pv_model::{TechSpecKey, TechSpecMediumGroup, TechSpecMediumPhase, presets};

    fn utf8_dxf(doc: &PvDocument, lang: DrawingLanguage) -> Result<String, ExportError> {
        let scene = evaluate_document(doc);
        let (dxf, _) = export_dxf_to_string(
            doc,
            &scene,
            None,
            None,
            &DxfExportOptions {
                encoding: DxfTextEncoding::Utf8,
                language: lang,
                ..Default::default()
            },
        )?;
        Ok(dxf)
    }

    /// 图纸读弹窗键一致性：弹窗经 typed accessor 写入 → 生成 DXF → 断言行文本。
    /// 覆盖 M 泳道全部业务键，并验证双语标签成对出现。
    #[test]
    fn popup_accessor_keys_are_rendered_in_design_data_table() -> Result<(), ExportError> {
        let mut doc = presets::preset_3e_128_kettle_exchanger();
        let meta = &mut doc.meta;
        meta.set_working_pressure_mpa(Some(0.77));
        meta.set_working_temp_c(Some(137.0));
        meta.set_ndt_requirement(Some("RT 88% | 图纸一致性标记"));
        meta.set_pwht(Some("PWHT-图面一致"));
        meta.set_leak_test(Some("氦检漏-图面一致"));
        meta.set_insulation_material(Some("岩棉-图面一致"));
        meta.set_insulation_thickness_mm(Some(66.0));
        meta.set_medium_phase(Some(TechSpecMediumPhase::LiquidBelowBoilingPoint));
        meta.set_tsg21_medium_group(Some(TechSpecMediumGroup::Group1ToxicOrExplosive));
        meta.set_design_life_note(Some("12年（不含衬里）"));
        meta.set_supervision_note(Some("按压力容器设计制造但不属于压力容器-图面一致"));
        meta.set_filler_info(Some("陶瓷规整填料 250Y-图面一致"));
        // 无 typed accessor 的旧键仍按弹窗写出的键名读取
        for (key, value) in [
            ("焊接规程", "WPS-图面一致"),
            ("焊材标准", "焊材-图面一致"),
            ("基本雪压(Pa)", "678"),
            ("场地类别", "Ⅲ类"),
            ("充装系数", "0.88"),
        ] {
            meta.extra_params.insert(key.to_string(), value.to_string());
        }

        // 写入入口同步了全部别名，弹窗 / 图纸 / GHPV 三侧同源
        assert_eq!(
            meta.tech_spec_text(TechSpecKey::NdtRequirement),
            Some("RT 88% | 图纸一致性标记")
        );

        let zh = utf8_dxf(&doc, DrawingLanguage::Chinese)?;
        for expected in [
            "一、设计参数区",
            "二、制造检验要求区",
            "物料密度",
            "B 腔腐蚀裕量",
            "基本雪压",
            "场地类别",
            "充装系数",
            "MAWP",
            "填料信息",
            "备注",
            "0.77",
            "137",
            "RT 88% | 图纸一致性标记",
            "PWHT-图面一致",
            "氦检漏-图面一致",
            "岩棉-图面一致",
            "66",
            "第一组介质",
            "12年（不含衬里）",
            "按压力容器设计制造但不属于压力容器-图面一致",
            "陶瓷规整填料 250Y-图面一致",
            "WPS-图面一致",
            "焊材-图面一致",
            "678",
            "Ⅲ类",
            "0.88",
        ] {
            assert!(zh.contains(expected), "中文图面缺少行文本: {expected}");
        }

        let en = utf8_dxf(&doc, DrawingLanguage::English)?;
        for expected in [
            "1. Design Parameters",
            "2. Fabrication & Inspection",
            "NDT Requirement",
            "Leak Test",
            "Welding Procedure",
            "Welding Consumables",
            "MAWP",
        ] {
            assert!(en.contains(expected), "英文图面缺少行文本: {expected}");
        }

        let bi = utf8_dxf(&doc, DrawingLanguage::Bilingual)?;
        for expected in [
            "一、设计参数区 / 1. Design Parameters",
            "二、制造检验要求区 / 2. Fabrication & Inspection",
            "无损检测 (NDT) / NDT Requirement",
            "泄漏试验 / Leak Test",
            "填料信息 / Filler Info",
            "备注 / Remarks",
        ] {
            assert!(bi.contains(expected), "双语图面缺少行文本: {expected}");
        }
        Ok(())
    }

    /// 主体材质衬里后缀与容器类别写法符合湖阳在用图面惯例
    #[test]
    fn shell_material_and_vessel_category_writing_forms() -> Result<(), ExportError> {
        assert_eq!(
            shell_material_label("Q245R衬HRLL", LiningKind::Rubber, DrawingLanguage::Chinese),
            "Q245R衬HRLL"
        );
        assert_eq!(
            shell_material_label("16MnDR内衬PTFE", LiningKind::Ptfe, DrawingLanguage::Chinese),
            "16MnDR内衬PTFE"
        );
        assert_eq!(
            shell_material_label("16MnDR", LiningKind::Ptfe, DrawingLanguage::Chinese),
            "16MnDR内衬PTFE"
        );
        assert_eq!(
            shell_material_label("16MnDR", LiningKind::Ptfe, DrawingLanguage::English),
            "16MnDR lined PTFE"
        );
        assert_eq!(
            vessel_category_label("第 I 类压力容器", DrawingLanguage::Chinese),
            "Ⅰ类"
        );
        assert_eq!(
            vessel_category_label("第 II 类压力容器", DrawingLanguage::Chinese),
            "Ⅱ类"
        );
        assert_eq!(
            vessel_category_label(
                "划类参考:Ⅰ组介质Ⅰ类 Ⅱ组介质Ⅱ类(图A-1/A-2)",
                DrawingLanguage::Chinese
            ),
            "Ⅰ/Ⅱ类"
        );
        assert_eq!(
            vessel_category_label("非监检范围（常压/微型）", DrawingLanguage::Chinese),
            "常压(ATM)"
        );

        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                if mc.material.trim() == "Q345R" {
                    mc.material = "16MnDR".to_string();
                }
            }
        }
        let dxf = utf8_dxf(&doc, DrawingLanguage::Chinese)?;
        assert!(
            dxf.contains("16MnDR内衬PTFE"),
            "衬里设备主体材质应写出内衬后缀"
        );
        Ok(())
    }
}
