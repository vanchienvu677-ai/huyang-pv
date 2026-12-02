//! GB/T 14689 图幅/比例自动选择与四大工程表格（标题栏、BOM、设计数据表、管口表、技术要求）排版

mod continuation;
mod native_dims;
mod nozzle_and_notes;
pub mod symbols;

pub use native_dims::NativeDimensionSpec;
use nozzle_and_notes::draw_tech_notes;
pub use nozzle_and_notes::{
    NonstandardBomNote, NozzleTableRow, build_equipment_tech_notes, collect_nonstandard_bom_notes,
    draw_nonstandard_notes, draw_nozzle_table, format_pipe_spec,
};
pub use symbols::{
    WeldBasicSymbol, draw_elevation_symbol, draw_roughness_symbol, draw_section_symbol,
    draw_weld_symbol,
};

use crate::dto::{ExportBomTable, ExportTechSummary};
use crate::dxf::details::{draw_standard_welding_details, select_welding_details_for_doc};
use crate::dxf::projection::{
    AnchorBoltTemplateSpec, decide_break_view_plan, measure_primary_envelope,
    project_anchor_bolt_template_view, project_front_view, project_nozzle_orientation_view,
    project_unfold_plate_layout,
};
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::dxf::{
    DrawingLanguage, DrawingScaleMode, DxfExportOptions, PaperOrientation, PaperSize,
    TitleBlockStyle,
};
use crate::error::ExportError;
use pv_kernel::EvaluatedScene;
use pv_model::{AttachmentKind, LiningKind, MainComponentKind, PvDocument};

/// GB/T 14689 出图比例序列（含常用「必要时」档位，1:X 分母）
pub const STANDARD_SCALES: [f64; 10] = [5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 75.0, 100.0];

/// 任务书要求覆盖的最小比例序列（1:5 ~ 1:100，全部包含于 [`STANDARD_SCALES`]）
pub const REQUIRED_SCALE_SERIES: [f64; 8] = [5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 50.0, 100.0];

/// 自动匹配图幅与出图比例并组装完整 2D 工程图纸 `DrawingSheet`
pub fn build_engineering_sheet(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    bom: &ExportBomTable,
    tech: Option<&ExportTechSummary>,
    options: &DxfExportOptions,
) -> Result<DrawingSheet, ExportError> {
    Ok(build_engineering_sheet_with_meta(doc, scene, bom, tech, options)?.sheet)
}

/// 带 DWG 原生标注语义的完整图纸构建结果
#[derive(Debug, Clone)]
pub struct EngineeringSheetBuild {
    /// 2D 图纸（超幅内容自动并排第 2 张续图）
    pub sheet: DrawingSheet,
    /// 原生 DWG 尺寸标注语义（线性/直径/半径/角度，坐标为模型空间毫米）
    pub native_dims: Vec<NativeDimensionSpec>,
    /// DIMLFAC 测量比例因子（显示值 = 原生标注几何测量值 × 本因子 = 覆写文本真实值）
    ///
    /// 默认（模型空间 1:1 放大图框）为 1.0；图纸空间 1:1 缩实体模式下等于出图比例
    /// 分母 `scale`，供 DWG 写出端写入 DIMSTYLE `DIMLFAC`。
    pub paper_dimlfac: f64,
}

/// 组装完整 2D 工程图纸并登记原生 DWG 尺寸标注语义
pub fn build_engineering_sheet_with_meta(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    bom: &ExportBomTable,
    tech: Option<&ExportTechSummary>,
    options: &DxfExportOptions,
) -> Result<EngineeringSheetBuild, ExportError> {
    if doc.assemblies.is_empty() {
        return Err(ExportError::EmptyScene(
            "当前文档无任何装配点，无法生成 DXF 工程图".to_string(),
        ));
    }

    let env = measure_primary_envelope(doc);
    let (paper, scale) = select_paper_and_scale(&env, options)?;
    // 图幅方向：横放保持 (宽, 高)，竖放按 GB/T 14689 允许口径宽高互换
    let (pw, ph) = match options.orientation {
        PaperOrientation::Landscape => paper.dimensions_mm(),
        PaperOrientation::Portrait => {
            let (w, h) = paper.dimensions_mm();
            (h, w)
        }
    };
    let mut sheet = DrawingSheet::new(pw, ph, scale);

    // 模型空间 1:1 实体 + 放大 scale 倍图框（Paper1To1 模式在末尾整体变换到图纸空间）
    let frame_w = pw * scale;
    let frame_h = ph * scale;
    let text_h = options.dim_style.text_height_mm.max(1.8) * scale;
    let title_h = 5.0 * scale;
    let mut native_dims = Vec::new();

    // 超长设备断开缩短画法判定（L/D > 阈值默认 8.0 或手动开启）
    let break_plan = decide_break_view_plan(
        env.axial_length_mm,
        env.max_shell_od_mm,
        options.break_view.force_enabled,
        options.break_view.auto_ld_ratio,
        options.break_view.keep_ratio,
    );

    // 多页续图预算：技术要求行数 / 焊接详图卡数超出单幅容量时自动拆第 2 张续图
    let lang = options.language;
    let notes_lines = build_equipment_tech_notes(doc, tech, lang);
    let details_list = select_welding_details_for_doc(doc);
    let (binding_mm_pre, side_mm_pre) = options.title_block_style.margins_mm_for(paper);
    let inner_h_mm = ph - binding_mm_pre - side_mm_pre;
    let notes_step = text_h * 1.65;
    let notes_capacity = ((inner_h_mm * scale * 0.5 / notes_step).floor() as usize).max(8);
    let needs_continuation = notes_lines.len() > notes_capacity || details_list.len() > 12;

    // 1. GB/T 14689.1 图框（装订边 a=25 / 紧凑 10mm；其余三边 c 按 A0/A1=10、A2~A4=5 分档）
    sheet.add_rect("PV_FRAME", 0.0, 0.0, frame_w, frame_h);
    let (binding_mm, side_mm) = options.title_block_style.margins_mm_for(paper);
    let ix0 = binding_mm * scale;
    let iy0 = side_mm * scale;
    let ix1 = frame_w - side_mm * scale;
    let iy1 = frame_h - side_mm * scale;
    sheet.add_rect("PV_FRAME", ix0, iy0, ix1 - ix0, iy1 - iy0);

    // 2. 右下角标题栏（GB/T 10609.1：180 × 56 mm；化工双签署模板加高至 64mm）
    let tb_w = 180.0 * scale;
    let tb_h = match options.title_block_style {
        TitleBlockStyle::ChemicalDesignDualSign => 64.0,
        _ => 56.0,
    } * scale;
    let tb_x = ix1 - tb_w;
    let tb_y = iy0;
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
    let (bom_top_y, used_bom_continuation, bom_drawn) = draw_bom_table(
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

    // 5.1 非标件注记（消费 BomItem.standard_status 口径：非标(改自…) + 关键偏差明细）
    let nonstandard_notes = collect_nonstandard_bom_notes(doc, bom);
    if !nonstandard_notes.is_empty() {
        draw_nonstandard_notes(
            &mut sheet,
            &nonstandard_notes,
            tb_x,
            bom_top_y + 4.0 * scale,
            tb_w,
            text_h,
            lang,
        );
    }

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
        project_front_view(
            &mut sheet,
            doc,
            bom,
            front_cx,
            front_cy,
            text_h,
            break_plan.as_ref(),
            &mut native_dims,
            &options.dim_style,
        );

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
                options.dim_style.show_orientation_symbol,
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
        // 超幅续图：第 1 张只保留限量技术要求 + 续图指引，详图移至第 2 张
        let first_sheet_note_limit = if needs_continuation {
            notes_capacity.max(4)
        } else {
            usize::MAX
        };
        draw_tech_notes(
            &mut sheet,
            doc,
            tech,
            notes_x,
            notes_y,
            text_h,
            lang,
            first_sheet_note_limit,
            needs_continuation,
        );
        if !needs_continuation {
            let _ = draw_standard_welding_details(
                &mut sheet,
                doc,
                ix0 + draw_area_w * 0.46,
                iy0 + 6.0 * scale,
                scale,
                text_h,
                Some(&options.weld_node_library),
            );
        }
    } else {
        let front_cx = ix0 + draw_area_w * 0.44;
        let front_cy = iy0 + draw_area_h * 0.62;
        project_front_view(
            &mut sheet,
            doc,
            bom,
            front_cx,
            front_cy,
            text_h,
            break_plan.as_ref(),
            &mut native_dims,
            &options.dim_style,
        );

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
                options.dim_style.show_orientation_symbol,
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

        if !needs_continuation {
            let _ = draw_standard_welding_details(
                &mut sheet,
                doc,
                ix0 + draw_area_w * 0.44,
                iy0 + 6.0 * scale,
                scale,
                text_h,
                Some(&options.weld_node_library),
            );
        }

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
        let first_sheet_note_limit = if needs_continuation {
            notes_capacity.max(4)
        } else {
            usize::MAX
        };
        draw_tech_notes(
            &mut sheet,
            doc,
            tech,
            notes_x,
            notes_y,
            text_h,
            lang,
            first_sheet_note_limit,
            needs_continuation,
        );
    }

    // 8. 可选展开排板图（置于图幅右侧外独立参考区，不与总图图框重叠）
    if options.include_unfold_sheet {
        project_unfold_plate_layout(&mut sheet, doc, scene, frame_w + 40.0 * scale, iy0, text_h);
    }

    // 8.1 超幅自动拆第 2 张续图（详图 + BOM 续表 + 完整技术要求），
    //     与第 1 张并排落位、共用一个 DXF 文件；第 1 张图幅尺寸保持不变。
    if needs_continuation {
        let remaining_rows = bom.rows.len().saturating_sub(bom_drawn);
        continuation::draw_continuation_sheet(
            &mut sheet,
            doc,
            bom,
            tech,
            options,
            remaining_rows,
            frame_w + 40.0 * scale,
            iy0,
            frame_w,
            frame_h,
            scale,
            text_h,
            &details_list,
            lang,
            paper,
        );
    }

    // 9. SEC-28 防伪水印（最后叠加，确保位于所有图元之上）
    //    是否绘制完全由签署状态决定，无任何选项可关闭。
    let gate = options
        .sei_gate
        .as_ref()
        .map_or_else(crate::sei_gate::SeiComplianceGate::unsigned, Clone::clone);
    crate::sei_gate::draw_sketch_watermark(&mut sheet, &gate, frame_w, frame_h, text_h * 3.2);

    // 10. 图纸空间 1:1 模式：整体把实体缩放回纸面毫米（图框不缩放，
    //     标注文字保持真实毫米内容，原生 DWG 尺寸标注随同一变换并对齐 DIMLFAC）
    let mut paper_dimlfac = 1.0_f64;
    if options.scale_mode == DrawingScaleMode::Paper1To1ScaledEntityWithDimlfac {
        apply_paper_space_1to1(&mut sheet, &mut native_dims);
        paper_dimlfac = scale;
    }

    Ok(EngineeringSheetBuild {
        sheet,
        native_dims,
        paper_dimlfac,
    })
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

    // 用户指定图幅时只在该幅面（含竖放互换后的有效绘图区）内选比例；
    // 未指定时按 GB/T 14689 基本幅面 + 加长幅由小到大自动匹配
    let papers: Vec<PaperSize> = match options.paper_size {
        Some(p) => vec![p],
        None => PaperSize::auto_candidates().to_vec(),
    };

    for &paper in &papers {
        let (pw_raw, ph_raw) = paper.dimensions_mm();
        let (pw, ph) = match options.orientation {
            PaperOrientation::Landscape => (pw_raw, ph_raw),
            PaperOrientation::Portrait => (ph_raw, pw_raw),
        };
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

/// 图纸空间 1:1 模式整体变换：全部实体坐标与包络除以比例分母，
/// 原生标注定义点随同一变换（评审 P2-4：否则 DWG 原生 DIMENSION 与几何错位 scale 倍），
/// 图框保持纸面毫米，标注文字内容仍为真实毫米值（配合原生 DWG `DIMLFAC`）。
/// 变换后 `sheet.scale` 归一为 1.0，写出端 `$LTSCALE`/`linetype_scale` 随之取图纸 1:1。
fn apply_paper_space_1to1(sheet: &mut DrawingSheet, native_dims: &mut [NativeDimensionSpec]) {
    let inv = 1.0 / sheet.scale.max(1.0);
    let scale_pt = |(x, y): (f64, f64)| (x * inv, y * inv);
    for dim in native_dims.iter_mut() {
        dim.map_points(|p| {
            let (x, y) = scale_pt((p[0], p[1]));
            [x, y]
        });
    }
    sheet.scale = 1.0;
    for entity in &mut sheet.entities {
        match entity {
            crate::dxf::sheet::Entity2D::Line { x1, y1, x2, y2, .. } => {
                *x1 *= inv;
                *y1 *= inv;
                *x2 *= inv;
                *y2 *= inv;
            }
            crate::dxf::sheet::Entity2D::Circle { cx, cy, radius, .. } => {
                *cx *= inv;
                *cy *= inv;
                *radius *= inv;
            }
            crate::dxf::sheet::Entity2D::Arc { cx, cy, radius, .. } => {
                *cx *= inv;
                *cy *= inv;
                *radius *= inv;
            }
            crate::dxf::sheet::Entity2D::Polyline { points, .. } => {
                for pt in points.iter_mut() {
                    *pt = scale_pt(*pt);
                }
            }
            crate::dxf::sheet::Entity2D::Text { x, y, height, .. } => {
                *x *= inv;
                *y *= inv;
                // 字高随图纸空间缩放，保证纸面字高恒为样式值
                *height *= inv;
            }
        }
    }
    sheet.extents.min_x *= inv;
    sheet.extents.min_y *= inv;
    sheet.extents.max_x *= inv;
    sheet.extents.max_y *= inv;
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
    if options.title_block_style == TitleBlockStyle::ChemicalDesignDualSign {
        // 化工双签署图框：上段为设计单位一级签署（SEC-28 签署列），
        // 下段为制造单位二级签署简式行（制造设计/制造校核/制造审核空签署格）
        let upper_h = h * 0.62;
        crate::dxf::sei::draw_signature_column(
            &mut *sheet,
            &signer,
            x,
            y,
            70.0 * scale,
            upper_h,
            text_h,
            lang,
        );
        draw_dual_sign_stage2(
            sheet,
            x,
            y + upper_h,
            70.0 * scale,
            h - upper_h,
            scale,
            text_h,
            lang,
        );
    } else {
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
    }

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
    let bilingual = options.title_block_style == TitleBlockStyle::BilingualExport;
    sheet.add_text(
        "PV_TEXT",
        split_x + (w - 70.0 * scale) * 0.5,
        // 设备名行恒高于单位名行（+11.5·scale），双语/非双语共用基准，避免与单位名行同位叠印
        row2_y + 11.5 * scale,
        title_h,
        0.0,
        TextAlign::Center,
        format!("{} {}", doc.meta.equipment_tag, doc.meta.equipment_name),
    );
    if bilingual {
        // 双语出口图框：设备名行下方加英文总装图标题行（纯图形布局表述，非标准数值）
        sheet.add_text(
            "PV_TEXT",
            split_x + (w - 70.0 * scale) * 0.5,
            row2_y + 3.0 * scale,
            text_h * 0.55,
            0.0,
            TextAlign::Center,
            "GENERAL ASSEMBLY DRAWING",
        );
    }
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

/// 化工双签署图框第二级签署行（制造单位版）：制造设计 / 制造校核 / 制造审核三格空签署栏
///
/// 纯图形布局（栏目文字 + 空签署线 + 分隔竖线），签署内容由制造厂填记，无标准数值编造。
#[allow(clippy::too_many_arguments)]
fn draw_dual_sign_stage2(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    scale: f64,
    text_h: f64,
    lang: DrawingLanguage,
) {
    // 与上段（设计单位签署）之间的水平分隔线
    sheet.add_line("PV_TABLE", x, y, x + w, y);
    let roles: [&str; 3] = match lang {
        DrawingLanguage::Chinese => ["制造设计", "制造校核", "制造审核"],
        DrawingLanguage::English => ["Fab. Designer", "Fab. Checker", "Fab. Inspector"],
        DrawingLanguage::Bilingual => ["制造设计", "制造校核", "制造审核"],
    };
    let col = w / 3.0;
    for (i, role) in roles.iter().enumerate() {
        let cell_x = x + col * i as f64;
        let cx = cell_x + col * 0.5;
        sheet.add_text(
            "PV_TABLE",
            cx,
            y + h * 0.68,
            text_h * 0.58,
            0.0,
            TextAlign::Center,
            *role,
        );
        // 空签署线（留给制造厂手签/盖章）
        sheet.add_line(
            "PV_TABLE",
            cell_x + 5.0 * scale,
            y + h * 0.26,
            cell_x + col - 5.0 * scale,
            y + h * 0.26,
        );
        if i > 0 {
            sheet.add_line("PV_TABLE", cell_x, y, cell_x, y + h);
        }
    }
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
) -> (f64, bool, usize) {
    // 参考同类化工 CAD 软件习惯：支持将「主体零部件明细表」与「管口成套明细表」拆分为左右两张独立表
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
            return (top_y, true, main_shown + noz_shown);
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
        return (top_y, true, primary_cnt + cont_cnt);
    }

    (top_y, false, primary_cnt)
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
    // 工作压力 / 温度统一走 M 泳道 typed accessor（兼容旧中文键与英文键）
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
    // MAWP 无 typed 字段：按弹窗可能写入的键名回退；未录入显示占位，不虚构数值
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
    // 四级签署链与 SEC-28 门禁互补：此处呈报签署状态便于图审前核对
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

    /// 必过 TDD：扩充图幅（A4 + 5 种 GB/T 14689 加长幅）、横竖方向尺寸互换与比例序列覆盖
    #[test]
    fn test_extended_paper_sizes_and_portrait_dimensions() -> Result<(), ExportError> {
        // 1. GB/T 14689-2008 表 1 基本幅面 + 加长幅横向尺寸
        assert_eq!(PaperSize::A4.dimensions_mm(), (297.0, 210.0));
        assert_eq!(PaperSize::A0.dimensions_mm(), (1189.0, 841.0));
        assert_eq!(PaperSize::A0PlusQuarter.dimensions_mm(), (1486.0, 841.0));
        assert_eq!(PaperSize::A0PlusHalf.dimensions_mm(), (1783.0, 841.0));
        assert_eq!(PaperSize::A1PlusHalf.dimensions_mm(), (1261.0, 594.0));
        assert_eq!(PaperSize::A2PlusHalf.dimensions_mm(), (891.0, 420.0));
        assert_eq!(PaperSize::A3PlusHalf.dimensions_mm(), (630.0, 297.0));

        // 2. 任务书要求的最小比例序列 1:5 ~ 1:100 必须全部覆盖
        for s in REQUIRED_SCALE_SERIES {
            assert!(
                STANDARD_SCALES.iter().any(|v| (v - s).abs() < 1e-9),
                "比例序列缺少 1:{s}"
            );
        }

        // 3. 竖放方向：A1 横放 841×594，竖放应为 594×841（图纸尺寸宽高互换）
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let landscape = build_engineering_sheet(
            &doc,
            &scene,
            &ExportBomTable::from_document_and_scene(&doc, &scene),
            None,
            &DxfExportOptions {
                paper_size: Some(PaperSize::A1),
                forced_scale: Some(10.0),
                encoding: DxfTextEncoding::Utf8,
                ..Default::default()
            },
        )?;
        assert!((landscape.paper_width_mm - 841.0).abs() < 1e-6);
        assert!((landscape.paper_height_mm - 594.0).abs() < 1e-6);

        let portrait = build_engineering_sheet(
            &doc,
            &scene,
            &ExportBomTable::from_document_and_scene(&doc, &scene),
            None,
            &DxfExportOptions {
                paper_size: Some(PaperSize::A1),
                forced_scale: Some(10.0),
                encoding: DxfTextEncoding::Utf8,
                orientation: PaperOrientation::Portrait,
                ..Default::default()
            },
        )?;
        assert!(
            (portrait.paper_width_mm - 594.0).abs() < 1e-6,
            "竖放宽度应为 A1 短边"
        );
        assert!(
            (portrait.paper_height_mm - 841.0).abs() < 1e-6,
            "竖放高度应为 A1 长边"
        );

        // 4. 加长幅 A0+1/2 可被指定并按真实尺寸落图
        let extended = build_engineering_sheet(
            &doc,
            &scene,
            &ExportBomTable::from_document_and_scene(&doc, &scene),
            None,
            &DxfExportOptions {
                paper_size: Some(PaperSize::A0PlusHalf),
                forced_scale: Some(10.0),
                encoding: DxfTextEncoding::Utf8,
                ..Default::default()
            },
        )?;
        assert!((extended.paper_width_mm - 1783.0).abs() < 1e-6);
        assert!((extended.paper_height_mm - 841.0).abs() < 1e-6);

        // 5. 图框模板边距：无装订边模板四边 10mm；标准装订左侧 25mm
        assert_eq!(
            TitleBlockStyle::GbCompactNoBinding.margins_mm(),
            (10.0, 10.0)
        );
        assert_eq!(
            TitleBlockStyle::GbStandardBinding.margins_mm(),
            (25.0, 10.0)
        );
        assert_eq!(
            TitleBlockStyle::ChemicalDesignDualSign.margins_mm(),
            (25.0, 10.0)
        );
        Ok(())
    }

    /// 双比例模式：图纸空间 1:1 时全部实体缩放至纸面毫米且包络同步
    #[test]
    fn paper_1to1_scale_mode_shrinks_entities_to_paper_space() -> Result<(), ExportError> {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let bom = ExportBomTable::from_document_and_scene(&doc, &scene);
        let base_opts = DxfExportOptions {
            paper_size: Some(PaperSize::A2),
            forced_scale: Some(20.0),
            encoding: DxfTextEncoding::Utf8,
            ..Default::default()
        };
        let model_space = build_engineering_sheet(&doc, &scene, &bom, None, &base_opts)?;
        let mut paper_opts = base_opts.clone();
        paper_opts.scale_mode = DrawingScaleMode::Paper1To1ScaledEntityWithDimlfac;
        let paper_space = build_engineering_sheet(&doc, &scene, &bom, None, &paper_opts)?;
        // 图幅保持纸面毫米不变
        assert!((model_space.paper_width_mm - paper_space.paper_width_mm).abs() < 1e-6);
        // 实体包络整体缩小为 1/scale（约 1/20）
        let ratio = paper_space.extents.width() / model_space.extents.width();
        assert!(
            (ratio - 1.0 / 20.0).abs() < 5e-3,
            "图纸空间实体包络应缩为 1/20，实际 {ratio}"
        );
        Ok(())
    }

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

        // 写入入口同步了全部别名，弹窗 / 图纸 / 模型树三侧同源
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

    /// 构造带多标高工艺接管的高塔（测试专用：程序化追加 14 个接管附件）
    fn tower_with_many_nozzles() -> PvDocument {
        use pv_model::{Attachment, MfgStatus, PartVisual};
        let mut doc = presets::preset_y101_spray_tower();
        let mut next_id: pv_model::NodeId = 900_001;
        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                if !matches!(mc.kind, MainComponentKind::Cylinder { .. }) {
                    continue;
                }
                for i in 0..14_usize {
                    mc.attachments.push(Attachment {
                        id: next_id,
                        name: format!("VX{i}"),
                        material: "S30408".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 100.0,
                            projection_mm: 200.0,
                            wall_thickness_mm: 6.0,
                            axial_offset_mm: 300.0 + f64::from(i as u32) * 250.0,
                            angle_deg: f64::from(i as u32 * 23),
                            has_repad: false,
                            pn_mpa: 1.6,
                            is_manhole: false,
                            flange_spec: Default::default(),
                        },
                        visual: PartVisual::rgb(228, 134, 52),
                        mfg: MfgStatus::default(),
                    });
                    next_id += 1;
                }
                break;
            }
        }
        doc
    }

    /// 必过 TDD：单设备管口数 > 12 时管口方位圆必须按标高段自动拆分（下段 / 中段 / 塔顶）
    #[test]
    fn test_tower_splits_nozzle_orientation_by_elevation_band() {
        use crate::dxf::projection::project_nozzle_orientation_view;
        use pv_geom::drafting::Entity2D;
        let doc = tower_with_many_nozzles();
        let mut sheet = DrawingSheet::new(841.0, 594.0, 10.0);
        project_nozzle_orientation_view(&mut sheet, &doc, 420.0, 300.0, 600.0, 3.5, true);
        let texts: Vec<String> = sheet
            .entities
            .iter()
            .filter_map(|e| match e {
                Entity2D::Text { content, .. } => Some(content.clone()),
                _ => None,
            })
            .collect();
        assert!(
            texts.iter().any(|t| t.contains("管口方位图(下段")),
            "超过 12 个管口必须拆出「下段」方位圆，实际标题: {texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.contains("管口方位图(塔顶")),
            "超过 12 个管口必须拆出「塔顶」方位圆，实际标题: {texts:?}"
        );
    }

    /// 必过 TDD：L/D > 8 超长设备自动启用断开缩短画法，且总长标注保持真实毫米值
    #[test]
    fn test_long_vessel_enables_break_view_keeping_true_length_dim() -> Result<(), ExportError> {
        use crate::dxf::projection::{decide_break_view_plan, measure_primary_envelope};
        let doc = tower_with_many_nozzles();
        let scene = evaluate_document(&doc);
        let env = measure_primary_envelope(&doc);
        let ratio = env.axial_length_mm / env.max_shell_od_mm.max(1.0);
        assert!(
            ratio > crate::dxf::BreakViewOptions::default().auto_ld_ratio,
            "测试塔长径比应超过默认阈值 8.0，实际 {ratio:.2}"
        );
        // 1) 自动判定：不强制开启也应得到断开方案
        let plan = decide_break_view_plan(
            env.axial_length_mm,
            env.max_shell_od_mm,
            false,
            crate::dxf::BreakViewOptions::default().auto_ld_ratio,
            crate::dxf::BreakViewOptions::default().keep_ratio,
        )
        .ok_or_else(|| {
            ExportError::InvalidParameter("L/D>8 塔应自动生成断开缩短方案".to_string())
        })?;
        let drawn = plan.total_drawn_len(env.axial_length_mm);
        assert!(
            drawn < env.axial_length_mm - 600.0,
            "断开画法必须显著缩短图面长度: drawn={drawn} vs total={}",
            env.axial_length_mm
        );
        // 2) 全链导出：图面含断开标记文本 + 真实总长标注值
        let (dxf, _) = export_dxf_to_string(
            &doc,
            &scene,
            None,
            None,
            &DxfExportOptions {
                encoding: DxfTextEncoding::Utf8,
                ..Default::default()
            },
        )?;
        assert!(dxf.contains("断开（图形缩短"), "DXF 应写出断开缩短标记");
        let total_text = format!("{:.0}", env.axial_length_mm);
        assert!(
            dxf.contains(&total_text),
            "断开画法下总长标注必须保持真实毫米值 {total_text}"
        );
        Ok(())
    }

    /// 必过 TDD：自定义图层（issue_gate 草稿水印 PV_DRAFT）进入 DXF LAYER 表；
    /// 非标法兰经尺寸覆写推导出「非标(改自 …)」标准列注记与关键偏差
    #[test]
    fn test_dxf_exports_custom_layers_and_nonstandard_bom_notes() -> Result<(), ExportError> {
        use pv_standards::StandardDimOverride;
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        // 设计规范含待定项：draft 门禁会在图纸内 intern PV_DRAFT 草稿水印图层
        doc.meta.design_code = "GB/T 150-2024 待定".to_string();
        // 找第一个非人孔工艺接管，注入非标关键尺寸覆写（外径 230 ≠ 标准表值）
        let nozzle_id = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .flat_map(|mc| mc.attachments.iter())
            .find(|a| {
                matches!(
                    a.kind,
                    AttachmentKind::Nozzle {
                        is_manhole: false,
                        ..
                    }
                )
            })
            .map(|a| a.id)
            .ok_or_else(|| {
                ExportError::InvalidParameter("预置设备缺少工艺接管，无法构造非标场景".to_string())
            })?;
        doc.set_standard_override(
            nozzle_id,
            Some(&StandardDimOverride {
                outer_diameter_mm: Some(230.0),
                ..Default::default()
            }),
        );
        let scene = evaluate_document(&doc);
        let bom = ExportBomTable::from_document_and_scene(&doc, &scene);

        // 1) 非标注记推导：标准列为「非标(改自 …)」且带关键偏差摘要
        let notes = collect_nonstandard_bom_notes(&doc, &bom);
        assert!(
            notes
                .iter()
                .any(|n| n.standard_column.contains("非标(改自") && n.deviation_summary.is_some()),
            "尺寸覆写法兰应推导为改制非标并带偏差摘要: {notes:?}"
        );

        // 2) 总图实体层非标注记文本落图
        let mut sheet = build_engineering_sheet_with_meta(
            &doc,
            &scene,
            &bom,
            None,
            &DxfExportOptions {
                encoding: DxfTextEncoding::Utf8,
                ..Default::default()
            },
        )?
        .sheet;
        use pv_geom::drafting::Entity2D;
        let all_text = sheet
            .entities
            .iter()
            .filter_map(|e| match e {
                Entity2D::Text { content, .. } => Some(content.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            all_text.contains("非标(改自"),
            "总图非标件注记区应写出「非标(改自 …)」文本"
        );

        // 3) issue_gate 草稿水印 intern_layer 的 PV_DRAFT 自定义层必须写入 LAYER 表段
        //    （评审 P2-7：解析 TABLES 段的 LAYER 表断言，而非全文 contains——
        //     ENTITIES 段图层引用在无 LAYER 表的旧实现下同样含该词，判别力不足）
        let ctx = crate::issue_gate::ExportComplianceContext::draft(None);
        ctx.enforce_sheet(&mut sheet)?;
        let (dxf_text, _) = crate::dxf::r12_writer::write_r12_dxf(&sheet, DxfTextEncoding::Utf8);
        // LAYER 表段 = 表头「2\nLAYER」之后至首个「ENDTAB」
        let layer_table_body = dxf_text
            .split("2\nLAYER")
            .nth(1)
            .and_then(|seg| seg.split("ENDTAB").next())
            .unwrap_or("");
        assert!(
            !layer_table_body.is_empty(),
            "DXF 必须存在 LAYER 表段（TABLES 结构完整性）"
        );
        assert!(
            layer_table_body.contains("PV_DRAFT"),
            "DXF LAYER 表段内必须存在 PV_DRAFT 层定义（LAYER 表修复回退时此断言必须变红）"
        );
        assert!(dxf_text.contains("ENTITIES"), "DXF 结构完整性校验");
        Ok(())
    }

    /// 评审 P2-4 回归：图纸空间 1:1 模式下原生标注定义点随整体变换、
    /// 出图比例归一（写出端 LTSCALE 自动取 1）且 DIMLFAC 因子等于比例分母
    #[test]
    fn paper_1to1_transforms_native_dims_coords_and_ltscale() -> Result<(), ExportError> {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let bom = ExportBomTable::from_document_and_scene(&doc, &scene);
        let base_opts = DxfExportOptions {
            paper_size: Some(PaperSize::A1),
            forced_scale: Some(20.0),
            encoding: DxfTextEncoding::Utf8,
            ..Default::default()
        };
        let model_build = build_engineering_sheet_with_meta(&doc, &scene, &bom, None, &base_opts)?;
        assert!(
            !model_build.native_dims.is_empty(),
            "默认模式应产出原生标注"
        );
        let mut paper_opts = base_opts.clone();
        paper_opts.scale_mode = DrawingScaleMode::Paper1To1ScaledEntityWithDimlfac;
        let paper_build = build_engineering_sheet_with_meta(&doc, &scene, &bom, None, &paper_opts)?;
        assert_eq!(
            model_build.native_dims.len(),
            paper_build.native_dims.len(),
            "两种模式标注条数应一致"
        );
        for (m, p) in model_build.native_dims.iter().zip(&paper_build.native_dims) {
            assert!(
                matches!(
                    (m, p),
                    (
                        NativeDimensionSpec::Linear { .. },
                        NativeDimensionSpec::Linear { .. }
                    ) | (
                        NativeDimensionSpec::Diameter { .. },
                        NativeDimensionSpec::Diameter { .. }
                    ) | (
                        NativeDimensionSpec::Radius { .. },
                        NativeDimensionSpec::Radius { .. }
                    ) | (
                        NativeDimensionSpec::Angular { .. },
                        NativeDimensionSpec::Angular { .. }
                    )
                ),
                "条目类型应逐条对应"
            );
            if let (
                NativeDimensionSpec::Linear {
                    p1: m1,
                    p2: m2,
                    line_point: ml,
                    ..
                },
                NativeDimensionSpec::Linear {
                    p1: c1,
                    p2: c2,
                    line_point: cl,
                    ..
                },
            ) = (m, p)
            {
                for (mm, pp) in [(m1, c1), (m2, c2), (ml, cl)] {
                    for k in 0..2 {
                        let expect = mm[k] / 20.0;
                        assert!(
                            (expect - pp[k]).abs() < 5e-3 * expect.abs().max(1.0),
                            "1:1 模式标注坐标应缩为 1/scale: 期望 {expect} 实际 {}",
                            pp[k]
                        );
                    }
                }
            }
        }
        // 出图比例归一：写出端 $LTSCALE / linetype_scale 随 sheet.scale 取 1
        assert!((model_build.sheet.scale - 20.0).abs() < 1e-9);
        assert!(
            (paper_build.sheet.scale - 1.0).abs() < 1e-9,
            "图纸 1:1 模式 sheet.scale 应归一为 1（LTSCALE 取 1）"
        );
        // DIMLFAC 因子 = 比例分母（默认模式为 1）
        assert!((paper_build.paper_dimlfac - 20.0).abs() < 1e-9);
        assert!((model_build.paper_dimlfac - 1.0).abs() < 1e-9);
        Ok(())
    }

    /// 评审 P2-5 回归：断开双折线符号以壳体中轴对称横跨直径、两线沿法向分开
    #[test]
    fn break_symbol_spans_shell_symmetrically_with_separated_pair() -> Result<(), ExportError> {
        use pv_geom::drafting::Entity2D;
        let doc = tower_with_many_nozzles();
        let scene = evaluate_document(&doc);
        let build = build_engineering_sheet_with_meta(
            &doc,
            &scene,
            &ExportBomTable::from_document_and_scene(&doc, &scene),
            None,
            &DxfExportOptions {
                encoding: DxfTextEncoding::Utf8,
                ..Default::default()
            },
        )?;
        let sheet = &build.sheet;
        // 断开符号为 PV_OUTLINE 上 5 点折线（两个断开位置 × 两条平行线）
        let breaks: Vec<&Vec<(f64, f64)>> = sheet
            .entities
            .iter()
            .filter_map(|e| match e {
                Entity2D::Polyline {
                    layer,
                    points,
                    closed,
                    ..
                } if *layer == "PV_OUTLINE" && !*closed && points.len() == 5 => Some(points),
                _ => None,
            })
            .collect();
        assert!(
            breaks.len() >= 4,
            "断开符号应产出至少 4 条五点折线（2 位置 × 2 平行线），实际 {}",
            breaks.len()
        );
        // 立式：折线以中轴对称水平横跨直径（模型空间坐标，跨度 ≈ max_od 真实毫米），
        // 且同位置两线沿法向（竖直）分开 ≈1.8·h
        let xs: Vec<f64> = breaks
            .iter()
            .flat_map(|pts| pts.iter().map(|p| p.0))
            .collect();
        let span_x = xs.iter().cloned().fold(f64::MIN, f64::max)
            - xs.iter().cloned().fold(f64::MAX, f64::min);
        let max_od = measure_primary_envelope(&doc).max_shell_od_mm;
        let expect_span = max_od;
        assert!(
            (span_x - expect_span).abs() < expect_span * 0.12,
            "断开折线应横跨筒体直径: x 跨度 {span_x} 期望 ≈{expect_span}"
        );
        // 两两成对：按起点 y 分组，同 x 起点折线应对（y 相差 ≈1.8·h·scale）
        let mut paired = 0_usize;
        for a in &breaks {
            for b in &breaks {
                if std::ptr::eq(*a, *b) {
                    continue;
                }
                let dy = (a[0].1 - b[0].1).abs();
                if (a[0].0 - b[0].0).abs() < 1.0 && dy > 1.0 {
                    paired += 1;
                }
            }
        }
        assert!(
            paired >= 4,
            "每个断开位置应有一对沿法向分开的平行折线，配对计数 {paired}"
        );
        Ok(())
    }

    /// 评审 P2-2 回归：balloon_order 三种规则产生不同的件号布排输出
    #[test]
    fn balloon_order_rules_produce_distinct_layouts() -> Result<(), ExportError> {
        use pv_geom::drafting::Entity2D;
        let doc = tower_with_many_nozzles();
        let scene = evaluate_document(&doc);
        let bom = ExportBomTable::from_document_and_scene(&doc, &scene);
        let mut ball_x = Vec::new();
        for order in [
            crate::dxf::BalloonOrder::ByCategory,
            crate::dxf::BalloonOrder::Clockwise,
            crate::dxf::BalloonOrder::BottomToTop,
        ] {
            let build = build_engineering_sheet_with_meta(
                &doc,
                &scene,
                &bom,
                None,
                &DxfExportOptions {
                    encoding: DxfTextEncoding::Utf8,
                    dim_style: crate::dxf::DimAndBalloonStyle {
                        balloon_order: order,
                        ..Default::default()
                    },
                    ..Default::default()
                },
            )?;
            // 收集件号气球数字文本（单字符数字文本且位于 PV_DIM 层）
            let sig: Vec<(f64, f64)> = build
                .sheet
                .entities
                .iter()
                .filter_map(|e| match e {
                    Entity2D::Text {
                        layer,
                        x,
                        y,
                        content,
                        ..
                    } if *layer == "PV_DIM"
                        && content.len() <= 2
                        && content.chars().all(|c| c.is_ascii_digit()) =>
                    {
                        Some((*x, *y))
                    }
                    _ => None,
                })
                .collect();
            assert!(sig.len() >= 8, "规则 {order:?} 应产出足够件号气球");
            ball_x.push((order, sig));
        }
        // 三规则两两不同（布排位置序列差异）
        for i in 0..ball_x.len() {
            for j in (i + 1)..ball_x.len() {
                let (a, b) = (&ball_x[i].1, &ball_x[j].1);
                let diff = a
                    .iter()
                    .zip(b.iter())
                    .any(|(pa, pb)| (pa.1 - pb.1).abs() > 1.0 || (pa.0 - pb.0).abs() > 1.0);
                assert!(
                    diff,
                    "balloon_order {:?} 与 {:?} 的件号布排必须不同",
                    ball_x[i].0, ball_x[j].0
                );
            }
        }
        Ok(())
    }

    /// 评审 P2-2 补强：arrow_len_mm / leader_len_mm 必须真实影响出图几何
    /// （leader_len_mm 决定引线外推落点、arrow_len_mm 决定实心箭头长度）
    #[test]
    fn dim_style_arrow_and_leader_lengths_affect_output() -> Result<(), ExportError> {
        use pv_geom::drafting::Entity2D;
        let doc = tower_with_many_nozzles();
        let scene = evaluate_document(&doc);
        let bom = ExportBomTable::from_document_and_scene(&doc, &scene);
        let dump = |style: crate::dxf::DimAndBalloonStyle| -> Result<Vec<String>, ExportError> {
            let build = build_engineering_sheet_with_meta(
                &doc,
                &scene,
                &bom,
                None,
                &DxfExportOptions {
                    encoding: DxfTextEncoding::Utf8,
                    dim_style: style,
                    ..Default::default()
                },
            )?;
            Ok(build
                .sheet
                .entities
                .iter()
                .map(|e| match e {
                    Entity2D::Line {
                        layer,
                        x1,
                        y1,
                        x2,
                        y2,
                        ..
                    } => format!("L {layer} {x1:.3},{y1:.3}-{x2:.3},{y2:.3}"),
                    Entity2D::Text {
                        layer,
                        x,
                        y,
                        content,
                        ..
                    } => format!("T {layer} {x:.3},{y:.3} {content}"),
                    other => format!("{other:?}"),
                })
                .collect())
        };
        let base = dump(crate::dxf::DimAndBalloonStyle::default())?;
        let big_leader = dump(crate::dxf::DimAndBalloonStyle {
            leader_len_mm: 120.0,
            ..Default::default()
        })?;
        let big_arrow = dump(crate::dxf::DimAndBalloonStyle {
            arrow_len_mm: 40.0,
            ..Default::default()
        })?;
        assert_ne!(
            base, big_leader,
            "leader_len_mm 变化必须改变出图几何（引线外推落点）"
        );
        assert_ne!(
            base, big_arrow,
            "arrow_len_mm 变化必须改变出图几何（实心箭头长度）"
        );
        Ok(())
    }

    /// 评审 P2-3：双语出口图框与化工双签署图框的端到端渲染差异
    #[test]
    fn title_block_styles_render_bilingual_and_dual_sign_content() -> Result<(), ExportError> {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let bom = ExportBomTable::from_document_and_scene(&doc, &scene);
        let texts_of = |style: TitleBlockStyle| -> Result<String, ExportError> {
            let build = build_engineering_sheet_with_meta(
                &doc,
                &scene,
                &bom,
                None,
                &DxfExportOptions {
                    encoding: DxfTextEncoding::Utf8,
                    title_block_style: style,
                    ..Default::default()
                },
            )?;
            Ok(build
                .sheet
                .entities
                .iter()
                .filter_map(|e| match e {
                    pv_geom::drafting::Entity2D::Text { content, .. } => Some(content.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
                .join("\n"))
        };
        let plain = texts_of(TitleBlockStyle::GbStandardBinding)?;
        let bilingual = texts_of(TitleBlockStyle::BilingualExport)?;
        let dual_sign = texts_of(TitleBlockStyle::ChemicalDesignDualSign)?;
        assert!(
            bilingual.contains("GENERAL ASSEMBLY DRAWING"),
            "双语出口图框应写出英文总装图标题行"
        );
        assert!(
            !plain.contains("GENERAL ASSEMBLY DRAWING"),
            "默认图框不应出现英文标题行"
        );
        assert!(
            dual_sign.contains("制造校核") && dual_sign.contains("制造审核"),
            "化工双签署图框应含制造单位二级签署行"
        );
        assert!(!plain.contains("制造审核"), "默认图框不应出现二级签署行");
        Ok(())
    }

    /// 评审复核 NF-1 回归：非双语默认图框的单位名行与设备名行不得同位叠印
    #[test]
    fn default_title_block_company_and_equipment_lines_do_not_overlap() -> Result<(), ExportError> {
        use pv_geom::drafting::Entity2D;
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let bom = ExportBomTable::from_document_and_scene(&doc, &scene);
        let build = build_engineering_sheet_with_meta(
            &doc,
            &scene,
            &bom,
            None,
            &DxfExportOptions {
                encoding: DxfTextEncoding::Utf8,
                ..Default::default()
            },
        )?;
        let company = doc.meta.company_name.trim().to_string();
        let equip_line = format!("{} {}", doc.meta.equipment_tag, doc.meta.equipment_name)
            .trim()
            .to_string();
        let mut company_y = None;
        let mut equip_y = None;
        for e in &build.sheet.entities {
            if let Entity2D::Text { y, content, .. } = e {
                let c = content.trim();
                if c == company.as_str() {
                    company_y = Some(*y);
                }
                if c == equip_line.as_str() {
                    equip_y = Some(*y);
                }
            }
        }
        assert!(company_y.is_some(), "标题栏应渲染单位名行「{company}」");
        assert!(equip_y.is_some(), "标题栏应渲染设备名行「{equip_line}」");
        let cy = company_y.unwrap_or(f64::NAN);
        let ey = equip_y.unwrap_or(f64::NAN);
        assert!(
            (cy - ey).abs() > 1.0,
            "非双语默认图框单位名与设备名不得同位叠印（y: {cy:.2} vs {ey:.2}）"
        );
        Ok(())
    }

    /// 评审 P2-6 回归：球壳半径与锥壳半顶角进入原生标注清单（Radius / Angular 直出）
    #[test]
    fn sphere_and_cone_register_radius_and_angular_native_dims() -> Result<(), ExportError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        // 塔顶加一段球壳（圆形特征）与锥壳变径段（角度特征）
        use pv_model::MainComponentKind;
        if let Some(ap) = doc.assemblies.first_mut() {
            ap.main_chain.push(pv_model::MainComponent {
                id: 990_001,
                name: "过渡锥段".to_string(),
                kind: MainComponentKind::Cone {
                    d1_mm: 1200.0,
                    d2_mm: 800.0,
                    thickness_mm: 12.0,
                    length_mm: 900.0,
                },
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                visual: pv_model::PartVisual::rgb(180, 180, 180),
                mfg: pv_model::MfgStatus::default(),
                attachments: Vec::new(),
            });
            ap.main_chain.push(pv_model::MainComponent {
                id: 990_002,
                name: "球顶封头".to_string(),
                kind: MainComponentKind::SphereShell {
                    inner_diameter_mm: 800.0,
                    thickness_mm: 10.0,
                    petal_bands: 3,
                },
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                visual: pv_model::PartVisual::rgb(180, 180, 180),
                mfg: pv_model::MfgStatus::default(),
                attachments: Vec::new(),
            });
        }
        let scene = evaluate_document(&doc);
        let build = build_engineering_sheet_with_meta(
            &doc,
            &scene,
            &ExportBomTable::from_document_and_scene(&doc, &scene),
            None,
            &DxfExportOptions {
                encoding: DxfTextEncoding::Utf8,
                ..Default::default()
            },
        )?;
        assert!(
            build
                .native_dims
                .iter()
                .any(|d| matches!(d, NativeDimensionSpec::Radius { .. })),
            "球壳应注册 Radius 原生标注"
        );
        assert!(
            build
                .native_dims
                .iter()
                .any(|d| matches!(d, NativeDimensionSpec::Angular { .. })),
            "锥壳应注册 Angular 原生标注"
        );
        assert!(
            build
                .native_dims
                .iter()
                .any(|d| matches!(d, NativeDimensionSpec::Linear { .. })),
            "既有线性标注不回归"
        );
        Ok(())
    }

    /// 评审 P2-1：GB/T 324 焊接符号 / A-A 剖切符号 / 粗糙度符号端到端挂图
    #[test]
    fn symbols_are_attached_to_details_and_front_view() -> Result<(), ExportError> {
        use pv_geom::drafting::Entity2D;
        // U 型管换热器：含管板断面卡（A-A + 管板加工面粗糙度）与焊缝类卡（GB/T 324 符号）
        let doc = presets::preset_u_tube_exchanger();
        let scene = evaluate_document(&doc);
        let build = build_engineering_sheet_with_meta(
            &doc,
            &scene,
            &ExportBomTable::from_document_and_scene(&doc, &scene),
            None,
            &DxfExportOptions {
                encoding: DxfTextEncoding::Utf8,
                ..Default::default()
            },
        )?;
        let sheet = &build.sheet;
        let texts: Vec<String> = sheet
            .entities
            .iter()
            .filter_map(|e| match e {
                Entity2D::Text { content, .. } => Some(content.clone()),
                _ => None,
            })
            .collect();
        let joined = texts.join("\n");
        // 1) 焊接符号：焊缝类详图卡挂 GB/T 324 符号（尾部注记 + PV_WELD 层图元）
        assert!(
            joined.contains("GB/T 324"),
            "焊缝类详图卡应挂 GB/T 324 焊接符号尾注"
        );
        let weld_prims = sheet
            .entities
            .iter()
            .filter(|e| match e {
                Entity2D::Line { layer, .. }
                | Entity2D::Polyline { layer, .. }
                | Entity2D::Arc { layer, .. } => *layer == "PV_WELD",
                _ => false,
            })
            .count();
        assert!(weld_prims >= 6, "焊接符号图元应成组落图，实际 {weld_prims}");
        // 2) 剖切符号：管板 / U 型管断面卡挂 A-A（预置设备含换热器时必有管板卡）
        if joined.contains("A-A") {
            // 满足即可：存在 A-A 剖切标注文本
        } else {
            return Err(ExportError::InvalidParameter(
                "预置设备应挂管板断面卡并产出 A-A 剖切符号".to_string(),
            ));
        }
        // 3) 粗糙度符号：法兰密封面 / 管板加工面挂 Ra 值文本
        assert!(
            joined.contains("Ra3.2"),
            "机加工面应挂 GB/T 131 粗糙度符号(Ra3.2)"
        );
        Ok(())
    }

    /// 评审 P3-1 / P3-2：图框边距按幅面分档（A0/A1 c=10，A2~A4 c=5）；自动候选序列由小到大
    #[test]
    fn frame_margins_follow_paper_grade_and_auto_candidates_ascending() {
        // GB/T 14689.1 分档：留装订边 a=25；c：A0/A1=10、A2~A4=5
        assert_eq!(
            TitleBlockStyle::GbStandardBinding.margins_mm_for(PaperSize::A0),
            (25.0, 10.0)
        );
        assert_eq!(
            TitleBlockStyle::GbStandardBinding.margins_mm_for(PaperSize::A1),
            (25.0, 10.0)
        );
        assert_eq!(
            TitleBlockStyle::GbStandardBinding.margins_mm_for(PaperSize::A2),
            (25.0, 5.0)
        );
        assert_eq!(
            TitleBlockStyle::GbStandardBinding.margins_mm_for(PaperSize::A3),
            (25.0, 5.0)
        );
        assert_eq!(
            TitleBlockStyle::GbStandardBinding.margins_mm_for(PaperSize::A4),
            (25.0, 5.0)
        );
        // 加长幅按短边所属基本幅面归档
        assert_eq!(
            TitleBlockStyle::GbStandardBinding.margins_mm_for(PaperSize::A0PlusHalf),
            (25.0, 10.0)
        );
        assert_eq!(
            TitleBlockStyle::GbStandardBinding.margins_mm_for(PaperSize::A2PlusHalf),
            (25.0, 5.0)
        );
        // 无装订边紧凑模板仍四边 10
        assert_eq!(
            TitleBlockStyle::GbCompactNoBinding.margins_mm_for(PaperSize::A2),
            (10.0, 10.0)
        );
        // 自动候选序列按图幅面积严格递增，且最小幅面 A4 在首位（自动匹配可选中最小幅面）
        let seq = PaperSize::auto_candidates();
        assert_eq!(seq[0], PaperSize::A4);
        for w in seq.windows(2) {
            let (aw, ah) = w[0].dimensions_mm();
            let (bw, bh) = w[1].dimensions_mm();
            assert!(
                aw * ah < bw * bh,
                "自动候选序列应按面积由小到大: {}×{} 需 < {}×{}",
                aw,
                ah,
                bw,
                bh
            );
        }
    }
}
