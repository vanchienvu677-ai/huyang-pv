//! GB/T 14689 图幅/比例自动选择与四大工程表格（标题栏、BOM、设计数据表、管口表、技术要求）排版

use crate::dto::{ExportBomTable, ExportTechSummary};
use crate::dxf::details::draw_standard_welding_details;
use crate::dxf::projection::{
    AnchorBoltTemplateSpec, measure_primary_envelope, project_anchor_bolt_template_view,
    project_front_view, project_nozzle_orientation_view, project_unfold_plate_layout,
};
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::dxf::{DrawingLanguage, DxfExportOptions, PaperSize};
use crate::error::ExportError;
use pv_calc::build_document_lining_card;
use pv_kernel::EvaluatedScene;
use pv_model::{AttachmentKind, LiningKind, MainComponentKind, PvDocument, SightGlassKind, TowerInternalKind};
use pv_standards::{PipeSeries, find_steel_pipe};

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
    draw_title_block(&mut sheet, doc, scene, scale, tb_x, tb_y, tb_w, tb_h, text_h, title_h, lang, options);

    // 3. 设计数据表 / 技术特性表（右上角向下生长，自动区分单腔/双腔换热器）
    let tech_bot_y = draw_design_data_table(&mut sheet, doc, scene, tech, tb_x, iy1, tb_w, scale, text_h, lang);

    // 4. 管口表（紧贴设计数据表下方）
    let noz_top_y = tech_bot_y - 6.0 * scale;
    let noz_bot_y = draw_nozzle_table(&mut sheet, doc, tb_x, noz_top_y, tb_w, scale, text_h, lang);

    // 5. 零部件明细表（BOM 表，避让标题栏上方 SEC-28 存证校验行后由下向上生长；支持主体/管口明细表分离或自动续表）
    let signer_for_layout = options.sei_gate.as_ref().map_or_else(
        crate::sei_gate::SeiComplianceGate::unsigned,
        Clone::clone,
    );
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
        project_front_view(&mut sheet, doc, front_cx, front_cy, text_h);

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
        project_front_view(&mut sheet, doc, front_cx, front_cy, text_h);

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
    let signer = options.sei_gate.as_ref().map_or_else(
        crate::sei_gate::SeiComplianceGate::unsigned,
        Clone::clone,
    );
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
        );
        return (top_y, true);
    }

    (top_y, false)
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
) -> f64 {
    // 底行表头 + 数据行 + 顶行净重总计（严格按 GB/T 10609.2 / 高惠图面明细表由下向上生长）
    let total_rows = rows.len() + 2;
    let total_h = row_h * (total_rows as f64);
    let data_top_y = base_y + row_h * ((rows.len() + 1) as f64);

    sheet.add_rect("PV_TABLE", x, base_y, w, total_h);
    sheet.add_line("PV_TABLE", x, base_y + row_h, x + w, base_y + row_h);

    // 7 列真实竖向表格分隔线：件号 | 图号/标准号 | 名称 | 数量 | 材料 | 单重 | 总重
    let col_fracs: [f64; 7] = [0.07, 0.28, 0.21, 0.07, 0.15, 0.11, 0.11];
    let mut col_x = [0.0_f64; 8];
    col_x[0] = x;
    for i in 0..7 {
        col_x[i + 1] = col_x[i] + w * col_fracs[i];
    }
    for &cx in &col_x[1..7] {
        sheet.add_line("PV_TABLE", cx, base_y, cx, data_top_y);
    }

    let headers = match lang {
        DrawingLanguage::Chinese => ["件号", "图号/标准号", "零件名称", "数量", "材料", "单重", "总重"],
        DrawingLanguage::English => ["No.", "Dwg./Std.", "Part Name", "Qty", "Material", "Unit", "Total"],
        DrawingLanguage::Bilingual => ["件号/No", "图号/Std", "名称/Name", "数/Qty", "材料/Mat", "单重/Ut", "总重/Tot"],
    };
    for (ci, hdr) in headers.iter().enumerate() {
        let cx = 0.5 * (col_x[ci] + col_x[ci + 1]);
        sheet.add_text(
            "PV_TEXT",
            cx,
            base_y + row_h * 0.28,
            text_h * 0.72,
            0.0,
            TextAlign::Center,
            *hdr,
        );
    }

    for (i, row) in rows.iter().enumerate() {
        let ry = base_y + row_h * ((i + 1) as f64);
        sheet.add_line("PV_TABLE", x, ry + row_h, x + w, ry + row_h);
        let short_std: String = row.standard_or_drawing.chars().take(15).collect();
        let short_name: String = row.name.chars().take(11).collect();
        let short_mat: String = row.material.chars().take(9).collect();
        let cells: [(String, TextAlign); 7] = [
            (format!("{:>2}", row.item_no), TextAlign::Center),
            (short_std, TextAlign::Left),
            (short_name, TextAlign::Left),
            (format!("{}", row.quantity), TextAlign::Center),
            (short_mat, TextAlign::Center),
            (format!("{:.1}", row.unit_weight_kg), TextAlign::Center),
            (format!("{:.1}", row.total_weight_kg), TextAlign::Center),
        ];
        for (ci, (val, align)) in cells.iter().enumerate() {
            let tx = match align {
                TextAlign::Left => col_x[ci] + 1.8 * scale,
                TextAlign::Center => 0.5 * (col_x[ci] + col_x[ci + 1]),
                TextAlign::Right => col_x[ci + 1] - 1.8 * scale,
            };
            sheet.add_text(
                "PV_TEXT",
                tx,
                ry + row_h * 0.28,
                text_h * 0.68,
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
        text_h * 0.74,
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
            format!("{:.0} / {:.0}", doc.meta.design_temp_a_c, doc.meta.design_temp_b_c)
        } else {
            format!("{:.0}", doc.meta.design_temp_a_c)
        },
    ));
    rows.push((lang.pick("设计规范", "Design Code"), doc.meta.design_code.clone()));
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
        format!("{:.2} / {:.1}mm", doc.meta.weld_joint_efficiency, doc.meta.corr_allow_a_mm),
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
            shell_mats.into_iter().take(3).collect::<Vec<_>>().join(" / "),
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
        rows.push((lang.pick("耐压试验", "Pressure Test"), t.pressure_test_desc.clone()));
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

    let row_h = if rows.len() > 12 { 5.8 * scale } else { 6.8 * scale };
    let total_h = row_h * (rows.len() as f64);
    let bot_y = top_y - total_h;
    sheet.add_rect("PV_TABLE", x, bot_y, w, total_h);
    let mid_x = x + w * 0.44;
    sheet.add_line("PV_TABLE", mid_x, bot_y, mid_x, top_y);

    for (i, (k, v)) in rows.iter().enumerate() {
        let ry = top_y - row_h * ((i + 1) as f64);
        sheet.add_line("PV_TABLE", x, ry, x + w, ry);
        sheet.add_text("PV_TEXT", x + 2.5 * scale, ry + row_h * 0.28, text_h * 0.74, 0.0, TextAlign::Left, k);
        sheet.add_text("PV_TEXT", mid_x + 2.5 * scale, ry + row_h * 0.28, text_h * 0.74, 0.0, TextAlign::Left, v);
    }

    bot_y
}

/// - 若模型中显式定义了有效壁厚（`wall_thickness_mm > 0.1`），则以显式壁厚为准。
pub fn format_pipe_spec(dn_mm: f64, wall_thickness_mm: f64, is_class_series: bool) -> String {
    let dn_u32 = dn_mm.round() as u32;
    let series = if is_class_series {
        PipeSeries::SeriesA
    } else {
        PipeSeries::SeriesB
    };

    // 优先判定大通径人孔/卷制接管，避免底层 find_steel_pipe 的 min_by_key 贪心兜底导致分支不可达
    let (od, default_thk) = if dn_u32 >= 500 {
        let od = match dn_u32 {
            500 => 530.0,
            600 => 630.0,
            _ => dn_mm + 30.0,
        };
        (od, 8.0)
    } else if let Some(rec) = find_steel_pipe(dn_u32, series) {
        (rec.od_mm, rec.nominal_wall_mm)
    } else {
        (dn_mm + 8.0, 4.0)
    };

    let thk = if wall_thickness_mm > 0.1 {
        wall_thickness_mm
    } else {
        default_thk
    };

    if (thk.fract()).abs() < 1e-3 {
        format!("Φ{od:.0}×{thk:.0}")
    } else {
        format!("Φ{od:.0}×{thk:.1}")
    }
}

/// 工业级标准 12 列管口方位表行记录
#[derive(Debug, Clone, PartialEq)]
pub struct NozzleTableRow {
    pub tag: String,
    pub dn_mm: f64,
    pub pn_str: String,
    pub conn_std: String,
    pub flange_type: String,
    pub face: String,
    pub pipe_spec: String,
    pub material: String,
    pub purpose: String,
    pub proj_mm: f64,
    pub elev_mm: f64,
    pub angle_deg: f64,
}

/// 绘制 12 列化工管口方位表并返回下边界坐标 `bot_y`
#[allow(clippy::too_many_arguments)]
pub fn draw_nozzle_table(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    x: f64,
    top_y: f64,
    w: f64,
    scale: f64,
    text_h: f64,
    lang: DrawingLanguage,
) -> f64 {
    let mut nozzles: Vec<NozzleTableRow> = Vec::new();

    for ap in &doc.assemblies {
        let mut cursor_mm = 0.0_f64;
        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
            let prev_mc = mc_idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev_mc, mc);
            let advance = mc.kind.axial_advance_mm();
            let seg_cursor_mm = if nested_in_skirt {
                cursor_mm - advance
            } else {
                cursor_mm
            };
            if !nested_in_skirt {
                cursor_mm += advance;
            }

            for att in &mc.attachments {
                match &att.kind {
                    AttachmentKind::Nozzle {
                        dn_mm,
                        pn_mpa,
                        projection_mm,
                        wall_thickness_mm,
                        axial_offset_mm,
                        angle_deg,
                        is_manhole,
                        flange_spec,
                        ..
                    } => {
                        let elev_mm = seg_cursor_mm + *axial_offset_mm;
                        let (pn_str, conn_std, flange_type, face) = if *is_manhole {
                            (
                                flange_spec.pressure_display(*pn_mpa),
                                "HG/T21515".to_string(),
                                if flange_spec.flange_type.trim().is_empty() {
                                    "WN".to_string()
                                } else {
                                    flange_spec.flange_type.trim().to_string()
                                },
                                if flange_spec.facing.trim().is_empty() {
                                    "RF".to_string()
                                } else {
                                    flange_spec.facing.trim().to_string()
                                },
                            )
                        } else if *pn_mpa > 0.0 || flange_spec.is_class_series() {
                            let std_label = if flange_spec.standard.contains("20623A") {
                                "HG/T20623A"
                            } else if flange_spec.standard.contains("20623B") {
                                "HG/T20623B"
                            } else if flange_spec.standard.contains("20615") {
                                "HG/T20615"
                            } else if flange_spec.standard.contains("20592") {
                                "HG/T20592"
                            } else if !flange_spec.standard.trim().is_empty() {
                                flange_spec.standard.trim()
                            } else {
                                "HG/T20592"
                            };
                            (
                                flange_spec.pressure_display(*pn_mpa),
                                std_label.to_string(),
                                if flange_spec.flange_type.trim().is_empty() {
                                    "WN".to_string()
                                } else {
                                    flange_spec.flange_type.trim().to_string()
                                },
                                if flange_spec.facing.trim().is_empty() {
                                    "RF".to_string()
                                } else {
                                    flange_spec.facing.trim().to_string()
                                },
                            )
                        } else {
                            (
                                lang.pick("常压", "ATM").to_string(),
                                lang.pick("无焊法兰", "None").to_string(),
                                "-".to_string(),
                                "-".to_string(),
                            )
                        };

                        let pipe_spec = format_pipe_spec(*dn_mm, *wall_thickness_mm, flange_spec.is_class_series());
                        let material = {
                            let eff = flange_spec.effective_flange_material(&mc.material);
                            if !eff.trim().is_empty() {
                                eff.trim().to_string()
                            } else if !att.material.trim().is_empty() {
                                att.material.trim().to_string()
                            } else if !mc.material.trim().is_empty() {
                                mc.material.trim().to_string()
                            } else {
                                "Q345R".to_string()
                            }
                        };

                        let mut purpose = if !flange_spec.service_purpose.trim().is_empty() {
                            flange_spec.service_purpose.trim().to_string()
                        } else if *is_manhole {
                            lang.pick("人孔", "Manhole").to_string()
                        } else {
                            lang.pick("工艺接管", "Process Nozzle").to_string()
                        };
                        if flange_spec.has_blind_flange {
                            purpose.push_str("+BL");
                        }
                        if flange_spec.has_elbow {
                            if flange_spec.elbow_radius_kind.eq_ignore_ascii_case("SR") {
                                purpose.push_str(&lang.pick("+90°SR弯头", "+90°SR Elbow"));
                            } else {
                                purpose.push_str(&lang.pick("+90°LR弯头", "+90°LR Elbow"));
                            }
                        }
                        if flange_spec.reinforce_type.trim() == "整体锻管" {
                            purpose.push_str(&lang.pick("(锻管)", "(Forged)"));
                        }
                        if (flange_spec.tilt_angle_deg - 90.0).abs() > 0.5 {
                            purpose.push_str(&format!("(α={:.0}°)", flange_spec.tilt_angle_deg));
                        }
                        if *is_manhole && !flange_spec.manhole_open_dir.trim().is_empty() {
                            purpose.push_str(&format!("({})", flange_spec.manhole_open_dir.trim()));
                        }
                        if flange_spec.internal_projection_mm > 1.0 {
                            purpose.push_str(&format!("(内伸{:.0})", flange_spec.internal_projection_mm));
                        }
                        if flange_spec.eccentricity_mm.abs() > 1.0 {
                            purpose.push_str(&format!("(偏心{:.0})", flange_spec.eccentricity_mm));
                        }

                        nozzles.push(NozzleTableRow {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pn_str,
                            conn_std,
                            flange_type,
                            face,
                            pipe_spec,
                            material,
                            purpose,
                            proj_mm: *projection_mm,
                            elev_mm,
                            angle_deg: *angle_deg,
                        });
                    }
                    AttachmentKind::Handhole {
                        dn_mm,
                        pn_mpa,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        ..
                    } => {
                        let elev_mm = seg_cursor_mm + *axial_offset_mm;
                        let material = if !att.material.trim().is_empty() {
                            att.material.trim().to_string()
                        } else if !mc.material.trim().is_empty() {
                            mc.material.trim().to_string()
                        } else {
                            "Q345R".to_string()
                        };
                        nozzles.push(NozzleTableRow {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pn_str: if *pn_mpa > 0.0 { format!("{pn_mpa:.1}") } else { lang.pick("常压", "ATM").to_string() },
                            conn_std: "HG/T21528".to_string(),
                            flange_type: "SO".to_string(),
                            face: "RF".to_string(),
                            pipe_spec: format_pipe_spec(*dn_mm, 0.0, false),
                            material,
                            purpose: lang.pick("手孔", "Handhole").to_string(),
                            proj_mm: *projection_mm,
                            elev_mm,
                            angle_deg: *angle_deg,
                        });
                    }
                    AttachmentKind::LevelGauge {
                        dn_mm,
                        pn_mpa,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        ..
                    } => {
                        let elev_mm = seg_cursor_mm + *axial_offset_mm;
                        let material = if !att.material.trim().is_empty() {
                            att.material.trim().to_string()
                        } else if !mc.material.trim().is_empty() {
                            mc.material.trim().to_string()
                        } else {
                            "S30408".to_string()
                        };
                        nozzles.push(NozzleTableRow {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pn_str: if *pn_mpa > 0.0 { format!("{pn_mpa:.1}") } else { "1.6".to_string() },
                            conn_std: "HG/T20592".to_string(),
                            flange_type: "WN".to_string(),
                            face: "RF".to_string(),
                            pipe_spec: format_pipe_spec(*dn_mm, 0.0, false),
                            material,
                            purpose: lang.pick("液位计口", "Level Gauge").to_string(),
                            proj_mm: *projection_mm,
                            elev_mm,
                            angle_deg: *angle_deg,
                        });
                    }
                    AttachmentKind::DrainAndVentSet {
                        dn_mm,
                        pn_mpa,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        ..
                    } => {
                        let elev_mm = seg_cursor_mm + *axial_offset_mm;
                        let material = if !att.material.trim().is_empty() {
                            att.material.trim().to_string()
                        } else if !mc.material.trim().is_empty() {
                            mc.material.trim().to_string()
                        } else {
                            "Q345R".to_string()
                        };
                        nozzles.push(NozzleTableRow {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pn_str: if *pn_mpa > 0.0 { format!("{pn_mpa:.1}") } else { "1.6".to_string() },
                            conn_std: "HG/T20592".to_string(),
                            flange_type: "WN".to_string(),
                            face: "RF".to_string(),
                            pipe_spec: format_pipe_spec(*dn_mm, 0.0, false),
                            material,
                            purpose: lang.pick("排净/放空", "Drain/Vent").to_string(),
                            proj_mm: *projection_mm,
                            elev_mm,
                            angle_deg: *angle_deg,
                        });
                    }
                    AttachmentKind::SafetyReliefDevice {
                        dn_mm,
                        set_pressure_mpa,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        ..
                    } => {
                        let elev_mm = seg_cursor_mm + *axial_offset_mm;
                        let material = if !att.material.trim().is_empty() {
                            att.material.trim().to_string()
                        } else if !mc.material.trim().is_empty() {
                            mc.material.trim().to_string()
                        } else {
                            "16MnIII".to_string()
                        };
                        nozzles.push(NozzleTableRow {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pn_str: if *set_pressure_mpa > 0.0 {
                                format!("{set_pressure_mpa:.1}")
                            } else {
                                "1.6".to_string()
                            },
                            conn_std: "HG/T20592".to_string(),
                            flange_type: "WN".to_string(),
                            face: "RF".to_string(),
                            pipe_spec: format_pipe_spec(*dn_mm, 0.0, false),
                            material,
                            purpose: lang.pick("安全阀口", "Safety Valve").to_string(),
                            proj_mm: *projection_mm,
                            elev_mm,
                            angle_deg: *angle_deg,
                        });
                    }
                    AttachmentKind::BreatherAndArrestor {
                        dn_mm,
                        projection_mm,
                        angle_deg,
                        ..
                    } => {
                        let elev_mm = seg_cursor_mm + advance;
                        let material = if !att.material.trim().is_empty() {
                            att.material.trim().to_string()
                        } else if !mc.material.trim().is_empty() {
                            mc.material.trim().to_string()
                        } else {
                            "Q345R".to_string()
                        };
                        nozzles.push(NozzleTableRow {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pn_str: lang.pick("常压", "ATM").to_string(),
                            conn_std: "SY/T0511".to_string(),
                            flange_type: "FF".to_string(),
                            face: "FF".to_string(),
                            pipe_spec: format_pipe_spec(*dn_mm, 0.0, false),
                            material,
                            purpose: lang.pick("呼吸阀/阻火", "Breather/Arrestor").to_string(),
                            proj_mm: *projection_mm,
                            elev_mm,
                            angle_deg: *angle_deg,
                        });
                    }
                    _ => {}
                }
            }
        }
    }

    let shown = nozzles.len().min(24);
    let omitted_noz = nozzles.len().saturating_sub(shown);
    let row_h = if shown > 12 { 4.8 * scale } else { 6.2 * scale };
    // 标题行「管口表」+ 列头行 + 数据行 + 底部注记行
    let total_h = row_h * ((shown + 3) as f64);
    let bot_y = top_y - total_h;
    let col_hdr_top = top_y - row_h;
    let note_top = bot_y + row_h;
    sheet.add_rect("PV_TABLE", x, bot_y, w, total_h);
    sheet.add_line("PV_TABLE", x, col_hdr_top, x + w, col_hdr_top);
    sheet.add_line("PV_TABLE", x, col_hdr_top - row_h, x + w, col_hdr_top - row_h);
    sheet.add_line("PV_TABLE", x, note_top, x + w, note_top);

    let base_title = lang.pick("管  口  表", "NOZZLE SCHEDULE");
    let title = if omitted_noz > 0 {
        format!("{base_title} (+{omitted_noz})")
    } else {
        base_title
    };
    sheet.add_text(
        "PV_TEXT",
        x + w * 0.5,
        col_hdr_top + row_h * 0.28,
        text_h * 0.80,
        0.0,
        TextAlign::Center,
        title,
    );

    // 12 列国标化工设备管口方位表：
    // 1.符号 | 2.DN | 3.PN | 4.连接标准 | 5.法兰型式 | 6.密封面 | 7.接管规格 | 8.材质 | 9.用途/名称 | 10.外伸 | 11.标高 | 12.方位
    let col_fracs: [f64; 12] = [
        0.08, 0.06, 0.07, 0.13, 0.06, 0.06, 0.11, 0.09, 0.12, 0.07, 0.08, 0.07,
    ];
    let mut col_x = [0.0_f64; 13];
    col_x[0] = x;
    for i in 0..12 {
        col_x[i + 1] = col_x[i] + w * col_fracs[i];
    }
    for &cx in &col_x[1..12] {
        sheet.add_line("PV_TABLE", cx, note_top, cx, col_hdr_top);
    }

    let headers = match lang {
        DrawingLanguage::Chinese => [
            "符号", "DN", "PN", "连接标准", "法兰型式", "密封面", "接管规格", "材质", "用途/名称",
            "外伸", "标高", "方位",
        ],
        DrawingLanguage::English => [
            "Mark", "DN", "PN", "Standard", "Type", "Face", "Pipe Size", "Material", "Service",
            "Proj.", "Elev.", "Angle",
        ],
        DrawingLanguage::Bilingual => [
            "符号/Mk", "DN", "PN", "标准/Std", "型式/Typ", "面/Face", "接管/Pipe", "材质/Mat",
            "用途/Use", "外伸/H", "标高/EL", "方位/Ang",
        ],
    };
    for (ci, hdr) in headers.iter().enumerate() {
        let cx = 0.5 * (col_x[ci] + col_x[ci + 1]);
        sheet.add_text(
            "PV_TEXT",
            cx,
            col_hdr_top - row_h + row_h * 0.28,
            text_h * 0.58,
            0.0,
            TextAlign::Center,
            *hdr,
        );
    }

    for (i, n) in nozzles.iter().take(shown).enumerate() {
        let ry = col_hdr_top - row_h * ((i + 2) as f64);
        sheet.add_line("PV_TABLE", x, ry, x + w, ry);
        let short_tag: String = n.tag.chars().take(8).collect();
        let short_std: String = n.conn_std.chars().take(12).collect();
        let short_flange_type: String = n.flange_type.chars().take(6).collect();
        let short_face: String = n.face.chars().take(6).collect();
        let short_pipe: String = n.pipe_spec.chars().take(12).collect();
        let short_mat: String = n.material.chars().take(10).collect();
        let short_use: String = n.purpose.chars().take(12).collect();
        let vals = [
            short_tag,
            format!("{:.0}", n.dn_mm),
            n.pn_str.clone(),
            short_std,
            short_flange_type,
            short_face,
            short_pipe,
            short_mat,
            short_use,
            format!("{:.0}", n.proj_mm),
            format!("{:.0}", n.elev_mm),
            format!("{:.0}°", n.angle_deg),
        ];
        for (ci, val) in vals.iter().enumerate() {
            let cx = 0.5 * (col_x[ci] + col_x[ci + 1]);
            sheet.add_text(
                "PV_TEXT",
                cx,
                ry + row_h * 0.28,
                text_h * 0.52,
                0.0,
                TextAlign::Center,
                val,
            );
        }
    }

    let mut adopted_flange_stds: Vec<&str> = Vec::new();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if let AttachmentKind::Nozzle {
                    pn_mpa,
                    is_manhole,
                    flange_spec,
                    ..
                } = &att.kind
                    && !*is_manhole
                    && (*pn_mpa > 0.0 || flange_spec.is_class_series())
                {
                    let s = flange_spec.standard.trim();
                    if !s.is_empty() && !adopted_flange_stds.contains(&s) {
                        adopted_flange_stds.push(s);
                    }
                }
            }
        }
    }
    let note_prefix = lang.pick(
        "注: 管法兰按",
        "Note: Flanges comply with",
    );
    let note_suffix = lang.pick(
        "执行，外伸自壳体中心线算起，标高自基准面算起。",
        ", proj. from centerline, elev. from datum.",
    );
    let sep = if matches!(lang, DrawingLanguage::English) {
        ", "
    } else {
        "、"
    };
    let std_list = if adopted_flange_stds.is_empty() {
        "HG/T 20592-2009".to_string()
    } else {
        adopted_flange_stds.join(sep)
    };
    let footer_note = format!("{note_prefix} {std_list} {note_suffix}");
    sheet.add_text(
        "PV_TEXT",
        x + 2.5 * scale,
        bot_y + row_h * 0.28,
        text_h * 0.52,
        0.0,
        TextAlign::Left,
        &footer_note,
    );

    bot_y
}


/// 汇总当前设备所涉及的国家标准 / 行业标准完整引用（均含年号与《完整标准名称》）
fn collect_document_standard_citations(doc: &PvDocument) -> Vec<&'static str> {
    let mut refs: Vec<&'static str> = Vec::new();
    let mut push_unique = |item: &'static str| {
        if !refs.contains(&item) {
            refs.push(item);
        }
    };

    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            match &mc.kind {
                MainComponentKind::EllipticalHead { .. }
                | MainComponentKind::SphericalDishedHead { .. } => {
                    push_unique("GB/T 25198-2023 《压力容器封头》");
                }
                MainComponentKind::ExpansionJoint { .. } => {
                    push_unique("GB/T 16749-2018 《压力容器波形膨胀节》");
                }
                MainComponentKind::Tubesheet { .. } => {
                    push_unique("GB/T 151-2014 《热交换器》");
                }
                MainComponentKind::SphereShell { .. } => {
                    push_unique("GB/T 12337-2014 《钢制球形储罐》");
                }
                MainComponentKind::TankBottom { .. } | MainComponentKind::TankRoof { .. } => {
                    push_unique("GB 50341-2014 《立式圆筒形钢制焊接油罐设计规范》");
                }
                MainComponentKind::EquipmentFlange { .. } => {
                    push_unique("NB/T 47020-2012 《压力容器法兰分类与技术条件》");
                    push_unique("NB/T 47027-2012 《压力容器法兰用紧固件》");
                }
                _ => {}
            }

            for att in &mc.attachments {
                match &att.kind {
                    AttachmentKind::Nozzle {
                        pn_mpa,
                        flange_spec,
                        ..
                    } if *pn_mpa > 0.0 || flange_spec.is_class_series() => {
                        push_unique(flange_spec.full_standard_citation());
                    }
                    AttachmentKind::Saddle { .. } => {
                        push_unique("NB/T 47065.1-2018 《容器支座 第1部分：鞍式支座》");
                    }
                    AttachmentKind::SupportLeg { .. } => {
                        push_unique("NB/T 47065.2-2018 《容器支座 第2部分：腿式支座》");
                    }
                    AttachmentKind::SupportLug { .. } => {
                        push_unique("NB/T 47065.3-2018 《容器支座 第3部分：耳式支座》");
                    }
                    AttachmentKind::LiftingLug { .. } => {
                        push_unique("HG/T 21574-2018 《化工设备吊耳设计选用规范》");
                    }
                    AttachmentKind::SightGlass { glass_kind, .. } => match glass_kind {
                        SightGlassKind::Circular => {
                            push_unique("HG/T 21619-1986 《压力容器视镜（圆形带颈视镜）》");
                        }
                        SightGlassKind::Oblong => {
                            push_unique("HG/T 21620-1986 《压力容器视镜（长圆形视镜）》");
                        }
                    },
                    AttachmentKind::TowerInternal { internal_kind, .. } => {
                        if *internal_kind == TowerInternalKind::MeshDemister {
                            push_unique("HG/T 21618-1998 《丝网除沫器》");
                        }
                    }
                    AttachmentKind::Platform { .. } => {
                        push_unique("HG/T 21543-2018 《化工设备梯子、平台设计规范》");
                    }
                    AttachmentKind::Ladder { is_spiral, .. } => {
                        if *is_spiral {
                            push_unique("GB 4053.2-2009 《固定式钢梯及平台安全要求 第2部分：钢斜梯》");
                            push_unique("HG/T 21543-2018 《化工设备梯子、平台设计规范》");
                        } else {
                            push_unique("GB 4053.1-2009 《固定式钢梯及平台安全要求 第1部分：钢直梯》");
                        }
                    }
                    AttachmentKind::TubeBundle { .. } => {
                        push_unique("GB/T 151-2014 《热交换器》");
                    }
                    AttachmentKind::LevelGauge { is_magnetic, .. } => {
                        if *is_magnetic {
                            push_unique("HG/T 21584-2016 《磁性液位计》");
                        } else {
                            push_unique("HG/T 21588-1995 《玻璃板液面计》");
                        }
                    }
                    AttachmentKind::Handhole { is_quick_open, .. } => {
                        if *is_quick_open {
                            push_unique("HG/T 21528-2005 《回转盖板式平焊法兰手孔》");
                        } else {
                            push_unique("HG/T 21527-2005 《板式平焊法兰手孔》");
                        }
                    }
                    AttachmentKind::InsulationSupportRing { .. }
                    | AttachmentKind::InternalBaffleOrPipe { .. } => {
                        push_unique("HG/T 20583-2020 《钢制化工容器结构设计规范》");
                    }
                    AttachmentKind::BracketSupport { .. } => {
                        push_unique("NB/T 47065.4-2018 《容器支座 第4部分：支承式支座》");
                    }
                    AttachmentKind::NameplateAndGround { .. } => {
                        if doc.meta.design_pressure_a_mpa <= 0.0 {
                            push_unique("NB/T 47003.1-2022 《钢制焊接常压容器》");
                        } else {
                            push_unique("TSG 21-2016 《固定式压力容器安全技术监察规程》");
                        }
                    }
                    AttachmentKind::SafetyReliefDevice { .. } => {
                        push_unique("GB/T 12243-2021 《弹簧直接载荷式安全阀》");
                        push_unique("GB/T 567-2012 《爆破片安全装置》");
                    }
                    AttachmentKind::ExternalJacketOrCoil { .. } => {
                        push_unique("NB/T 47003.1-2022 《常压容器》");
                    }
                    AttachmentKind::AgitatorAssembly { .. } => {
                        push_unique("HG/T 20569-2013 《机械搅拌设备》");
                    }
                    AttachmentKind::BreatherAndArrestor { .. } => {
                        push_unique("GB/T 13347-2010 《石油气体管道阻火器》");
                        push_unique("SY/T 0511.1-2010 《石油储罐附件 呼吸阀》");
                    }
                    AttachmentKind::CathodicAnode { .. } => {
                        push_unique("GB/T 4948-2002 《铝-锌-铟系合金牺牲阳极》");
                    }
                    AttachmentKind::DrainAndVentSet { .. } => {
                        push_unique("HG/T 20583-2020 《钢制化工容器结构设计规范》");
                    }
                    _ => {}
                }
            }
        }
    }

    refs
}

fn draw_tech_notes(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    tech: Option<&ExportTechSummary>,
    x: f64,
    start_y: f64,
    text_h: f64,
    lang: DrawingLanguage,
) {
    let note_1 = match lang {
        DrawingLanguage::English => format!(
            "1. Fabrication, inspection and acceptance per {} and TSG 21-2016.",
            doc.meta.design_code
        ),
        _ if doc.meta.design_pressure_a_mpa <= 0.0 => format!(
            "1. 本设备按 {} 制造、检验和验收，制造完毕后进行盛水试漏。",
            doc.meta.design_code
        ),
        _ => format!(
            "1. 本设备按 {} 及 TSG 21-2016 《固定式压力容器安全技术监察规程》 制造、检验和验收。",
            doc.meta.design_code
        ),
    };
    let note_2 = match lang {
        DrawingLanguage::English => {
            "2. Welding per NB/T 47015-2023; NDT per NB/T 47013.2~5-2015.".to_string()
        }
        _ => {
            "2. 焊接按 NB/T 47015-2023 《压力容器焊接规程》 执行，无损检测按 NB/T 47013.2~5-2015 《承压设备无损检测》 执行。".to_string()
        }
    };
    let mut lines = vec![
        format!("{}:", lang.pick("技术要求", "GENERAL NOTES")),
        note_1,
        note_2,
    ];

    let mut note_no = 3_usize;
    let adopted = collect_document_standard_citations(doc);
    if !adopted.is_empty() {
        lines.push(format!("{note_no}. 本图主要采用国家/行业标准："));
        for chunk in adopted.chunks(2) {
            lines.push(format!("   {}", chunk.join("；")));
        }
        note_no += 1;
    }

    if let Some(card) = build_document_lining_card(doc) {
        lines.push(format!(
            "{note_no}. 防腐内衬按 HG/T 20678-2000 《衬里钢壳设计技术规定》 执行，采用 {}，内焊缝打磨余高 <= {:.1}mm，基体转角 R >= {:.0}mm。",
            card.lining_system_category,
            card.surface_prep_gate.max_weld_reinforcement_mm,
            card.surface_prep_gate.min_internal_corner_radius_r_mm
        ));
        note_no += 1;
        if doc.lining.kind == LiningKind::GlassFlake {
            lines.push(format!(
                "{note_no}. 玻璃鳞片胶泥内衬严禁在壳体开设通气孔，免除抽真空负压试验。"
            ));
        }
    }

    if let Some(t) = tech {
        for note in &t.extra_tech_notes {
            lines.push(note.clone());
        }
    }

    let step = text_h * 1.65;
    for (idx, line) in lines.iter().enumerate() {
        sheet.add_text(
            "PV_TEXT",
            x,
            start_y - step * (idx as f64),
            text_h * 0.85,
            0.0,
            TextAlign::Left,
            line,
        );
    }
}
