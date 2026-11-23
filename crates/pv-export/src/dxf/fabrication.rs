//! 车间制造图 / 展开排板与下料图 DXF (AC1009 R12) 生成引擎
//!
//! 面向下料、卷板、开孔、组对与无损检测车间，独立输出带 GB/T 14689 标准图框与标题栏的制造图：
//! 1. 筒体 + 裙座全展开排板图（按钢板幅宽自动分圈、标注 A/B 类纵环缝与错缝距离 ≥300mm）；
//! 2. 精确开孔展开投影（采用柱-柱相贯线 `ΔS = R·asin(r·cosφ/R), ΔZ = r·sinφ` 绘出含 DN1800 大开孔马鞍轮廓）；
//! 3. 开孔展开坐标表（位号 / 所属筒节 / 开孔直径 / 方位角 / 弧长 S / 本节高度 Z / 总标高 EL）；
//! 4. 封头毛坯下料圆 + 基础环/抗风圈下料环板图 + 制造焊接工艺要求。

use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::dxf::{DxfTextEncoding, PaperSize};
use crate::error::ExportError;
use pv_geom::formulas::elliptical_head_blank_diameter_mm;
use pv_kernel::{EvaluatedScene, bolt_hole_angle_deg};
use pv_model::{AttachmentKind, MainComponent, MainComponentKind, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

const FAB_SCALES: [f64; 10] = [10.0, 15.0, 20.0, 25.0, 30.0, 40.0, 50.0, 75.0, 100.0, 150.0];

/// 独立车间制造图（展开排板 + 开孔下料）DXF 导出选项
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FabricationDxfOptions {
    /// 可选指定图幅（为空时自动匹配 A1 / A0）
    pub paper_size: Option<PaperSize>,
    /// 可选强制比例分母（为空时按排板总包络自动匹配）
    pub forced_scale: Option<f64>,
    /// 文本编码策略
    pub encoding: DxfTextEncoding,
    /// 钢板标准幅宽（mm，默认 2000mm，用于长筒节自动分圈排板）
    pub plate_width_mm: f64,
    /// 相邻筒节 A 类纵缝最小错开弧长（mm，默认 300mm）
    pub min_long_seam_stagger_mm: f64,
}

impl Default for FabricationDxfOptions {
    fn default() -> Self {
        Self {
            paper_size: None,
            forced_scale: None,
            encoding: DxfTextEncoding::Utf8,
            plate_width_mm: 2000.0,
            min_long_seam_stagger_mm: 300.0,
        }
    }
}

/// 单条筒体环/纵焊缝明细记录（供 2D 展开图编号与桌面端实时汇总表共用真源）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ShellWeldSeamEntry {
    /// 焊缝编号（如 `A1` / `A2` / `B1` / `B2`）
    pub seam_code: String,
    /// 焊缝类别（`A类纵缝` / `B类环缝`）
    pub seam_class: String,
    /// 所属筒节名称
    pub course_name: String,
    /// 材料牌号
    pub material: String,
    /// 筒节名义厚度（mm）
    pub thickness_mm: f64,
    /// 焊缝展开长度（mm）
    pub length_mm: f64,
    /// 位置说明（如 `EL 2000` 或 `方位 180° (S=1890)`）
    pub position_label: String,
    /// 是否满足 GB/T 150.4 相邻纵缝错开要求（≥3δ 且 ≥100mm 且 ≥设定错缝距）
    pub stagger_ok: bool,
    /// 是否邻近开孔需 100% RT 探伤
    pub near_opening_rt100: bool,
}

/// 整机筒体环纵焊缝展开汇总报告
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ShellWeldSeamReport {
    pub entries: Vec<ShellWeldSeamEntry>,
    pub total_a_length_m: f64,
    pub total_b_length_m: f64,
    pub course_count: usize,
    pub band_count: usize,
    pub near_opening_count: usize,
    pub min_required_stagger_mm: f64,
    /// GB/T 150.4 **相邻筒节之间**纵缝错开的最小弧长（mm）；无相邻对时为 `None`
    pub cross_course_min_stagger_mm: Option<f64>,
    /// 相邻筒节纵缝错开是否全部满足 `≥ max(3δ, 100mm)`
    pub cross_course_stagger_ok: bool,
}

/// 直接从 3D 文档解析全机筒体/裙座环纵焊缝分带、编号、长度与错缝校核结果
#[must_use]
pub fn analyze_shell_weld_seams(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    options: &FabricationDxfOptions,
) -> ShellWeldSeamReport {
    let plate_w = options.plate_width_mm.clamp(1000.0, 4000.0);
    let stagger = options.min_long_seam_stagger_mm.clamp(100.0, 1200.0);
    let items = collect_fabrication_items(doc, scene);
    let courses = &items.courses;

    // ---- GB/T 150.4：相邻筒节之间纵缝错开的自动排版 ----
    //
    // 既有逻辑只处理「同一筒节内多板带」的错缝（板幅排布问题）；
    // 而规范约束的是「相邻筒节之间」的纵缝错开——此前完全未覆盖。
    // 此处复用 pv-calc::seam_layout 的推荐算法，把每个筒节的首条 A 类纵缝
    // 基准角设为推荐值，使跨筒节错开自动满足规范。
    let seam_inputs: Vec<pv_calc::seam_layout::ShellCourseSeamInput> = courses
        .iter()
        .map(|c| pv_calc::seam_layout::ShellCourseSeamInput {
            name: c.name.clone(),
            inner_diameter_mm: c.inner_diameter_mm,
            thickness_mm: c.thickness_mm,
            length_mm: c.length_mm,
            seam_angle_deg: 0.0,
        })
        .collect();
    let seam_plan = pv_calc::seam_layout::recommend_longitudinal_seam_layout(&seam_inputs);
    let cross_course_min_stagger_mm = seam_plan
        .adjacent_stagger_mm
        .iter()
        .copied()
        .fold(None, |acc: Option<f64>, v| Some(acc.map_or(v, |a| a.min(v))));

    let mut entries = Vec::new();
    let mut a_seq = 0_usize;
    let mut b_seq = 0_usize;
    let mut total_a_mm = 0.0_f64;
    let mut total_b_mm = 0.0_f64;
    let mut band_count = 0_usize;
    let mut near_opening_count = 0_usize;
    let mut max_thk = 0.0_f64;

    for (course_idx, course) in courses.iter().enumerate() {
        max_thk = max_thk.max(course.thickness_mm);
        let w = course.unfold_length_mm;
        let h = course.length_mm;
        let ring_zs = compute_safe_ring_seam_zs(&course.openings, h, plate_w);
        let bands = ring_zs.len() + 1;
        band_count += bands;

        for &bz in &ring_zs {
            b_seq += 1;
            let hit = ring_seam_conflicts_opening(&course.openings, bz, 50.0);
            if hit {
                near_opening_count += 1;
            }
            total_b_mm += w;
            entries.push(ShellWeldSeamEntry {
                seam_code: format!("B{b_seq}"),
                seam_class: "B类环缝".to_string(),
                course_name: course.name.clone(),
                material: course.material.clone(),
                thickness_mm: course.thickness_mm,
                length_mm: w,
                position_label: format!("EL {:.0}", course.elev_start_mm + bz),
                stagger_ok: true,
                near_opening_rt100: hit,
            });
        }

        let mut band_edges = Vec::with_capacity(bands + 1);
        band_edges.push(0.0);
        band_edges.extend(ring_zs.iter().copied());
        band_edges.push(h);

        let code_min_stagger = stagger.max(3.0 * course.thickness_mm).max(100.0);
        // 本筒节的首条纵缝基准角：取跨筒节排版推荐值（GB/T 150.4）
        let base_angle_deg = seam_plan
            .angles_deg
            .get(course_idx)
            .copied()
            .unwrap_or(0.0);
        let base_offset = (base_angle_deg / 360.0) * w;
        let mut prev_seam: Option<f64> = None;
        for b in 0..bands {
            a_seq += 1;
            let z_lo = band_edges[b];
            let z_hi = band_edges[b + 1];
            let band_h = (z_hi - z_lo).max(0.0);
            let (seam_offset, hit) = if bands == 1 {
                (0.0, long_seam_conflicts_opening(&course.openings, z_lo, z_hi, 0.0, w))
            } else {
                let preferred = if b % 2 == 0 {
                    base_offset
                } else {
                    (base_offset + stagger.max(400.0)).rem_euclid(w)
                };
                choose_safe_long_seam_x(
                    &course.openings,
                    z_lo,
                    z_hi,
                    w,
                    preferred,
                    prev_seam,
                    stagger,
                )
            };
            let stagger_ok = prev_seam.is_none_or(|p| {
                let d = (seam_offset - p).abs();
                d.min(w - d) + 1e-6 >= code_min_stagger
            });
            prev_seam = Some(seam_offset);
            if hit {
                near_opening_count += 1;
            }
            total_a_mm += band_h;
            let ang = if w > 1e-3 { (seam_offset / w) * 360.0 } else { 0.0 };
            entries.push(ShellWeldSeamEntry {
                seam_code: format!("A{a_seq}"),
                seam_class: "A类纵缝".to_string(),
                course_name: course.name.clone(),
                material: course.material.clone(),
                thickness_mm: course.thickness_mm,
                length_mm: band_h,
                position_label: format!("方位 {:.0}° (S={:.0})", ang, seam_offset),
                stagger_ok,
                near_opening_rt100: hit,
            });
        }
    }

    ShellWeldSeamReport {
        entries,
        total_a_length_m: (total_a_mm / 1000.0 * 100.0).round() / 100.0,
        total_b_length_m: (total_b_mm / 1000.0 * 100.0).round() / 100.0,
        course_count: courses.len(),
        band_count,
        near_opening_count,
        min_required_stagger_mm: stagger.max(3.0 * max_thk).max(100.0),
        cross_course_min_stagger_mm,
        cross_course_stagger_ok: seam_plan.all_compliant,
    }
}

/// 展开板上的单个开孔特征
#[derive(Debug, Clone)]
struct UnfoldOpening {
    tag: String,
    parent_name: String,
    hole_dia_mm: f64,
    angle_deg: f64,
    arc_s_mm: f64,
    local_z_mm: f64,
    global_el_mm: f64,
    has_repad: bool,
    note: String,
}

/// 单段圆筒/裙座展开排板数据
#[derive(Debug, Clone)]
struct ShellUnfoldCourse {
    name: String,
    material: String,
    inner_diameter_mm: f64,
    thickness_mm: f64,
    length_mm: f64,
    unfold_length_mm: f64,
    elev_start_mm: f64,
    openings: Vec<UnfoldOpening>,
}

/// 封头毛坯下料圆数据
#[derive(Debug, Clone)]
struct HeadBlankItem {
    name: String,
    material: String,
    thickness_mm: f64,
    blank_diameter_mm: f64,
}

/// 环板类下料件（基础环 / 抗风圈 / 加强环）
#[derive(Debug, Clone)]
struct RingBlankItem {
    name: String,
    material: String,
    inner_diameter_mm: f64,
    outer_diameter_mm: f64,
    thickness_mm: f64,
    bolt_circle_mm: Option<f64>,
    bolt_count: u32,
}

/// 锥壳扇形下料展开件
#[derive(Debug, Clone)]
struct ConeBlankItem {
    name: String,
    material: String,
    thickness_mm: f64,
    r_in_mm: f64,
    r_out_mm: f64,
    sweep_deg: f64,
    chord_span_mm: f64,
}

/// 换热器管板布管下料件
#[derive(Debug, Clone)]
struct TubesheetBlankItem {
    name: String,
    material: String,
    outer_diameter_mm: f64,
    thickness_mm: f64,
    tube_od_mm: f64,
    tube_pitch_mm: f64,
    hole_count: u32,
}

/// 条料/扁钢类下料件（螺旋抗风板 / 补强扁钢）
#[derive(Debug, Clone)]
struct StripBlankItem {
    name: String,
    material: String,
    width_mm: f64,
    thickness_mm: f64,
    length_mm: f64,
    count: u32,
    process_note: String,
}

struct CollectedFabricationItems {
    courses: Vec<ShellUnfoldCourse>,
    heads: Vec<HeadBlankItem>,
    rings: Vec<RingBlankItem>,
    cones: Vec<ConeBlankItem>,
    tubesheets: Vec<TubesheetBlankItem>,
    strips: Vec<StripBlankItem>,
    all_openings: Vec<UnfoldOpening>,
}

/// 组装完整独立车间制造图 `DrawingSheet`
pub fn build_fabrication_sheet(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    options: &FabricationDxfOptions,
) -> Result<DrawingSheet, ExportError> {
    if doc.assemblies.is_empty() {
        return Err(ExportError::EmptyScene(
            "当前文档无任何装配点，无法生成制造图 DXF".to_string(),
        ));
    }

    let plate_w = options.plate_width_mm.clamp(800.0, 4000.0);
    let stagger = options.min_long_seam_stagger_mm.clamp(100.0, 1200.0);
    let CollectedFabricationItems {
        courses,
        heads,
        rings,
        cones,
        tubesheets,
        strips,
        all_openings,
    } = collect_fabrication_items(doc, scene);

    if courses.is_empty()
        && heads.is_empty()
        && rings.is_empty()
        && cones.is_empty()
        && tubesheets.is_empty()
        && strips.is_empty()
    {
        return Err(ExportError::EmptyScene(
            "当前文档无可展开排板的筒体、裙座、锥壳、管板或封头构件".to_string(),
        ));
    }

    // 估算 2 行排板网格所需总宽高（模型空间 mm）
    let gap_x = 1200.0;
    let gap_y = 1800.0;
    let cols_per_row = if courses.len() > 3 {
        courses.len().div_ceil(2)
    } else {
        courses.len().max(1)
    };
    let mut row0_w = 0.0_f64;
    let mut row0_h = 0.0_f64;
    let mut row1_w = 0.0_f64;
    let mut row1_h = 0.0_f64;
    for (idx, c) in courses.iter().enumerate() {
        if idx < cols_per_row {
            row0_w += c.unfold_length_mm + gap_x;
            row0_h = row0_h.max(c.length_mm);
        } else {
            row1_w += c.unfold_length_mm + gap_x;
            row1_h = row1_h.max(c.length_mm);
        }
    }
    let blanks_w: f64 = heads
        .iter()
        .map(|h| h.blank_diameter_mm + 900.0)
        .chain(rings.iter().map(|r| r.outer_diameter_mm + 900.0))
        .chain(cones.iter().map(|c| c.chord_span_mm + 900.0))
        .chain(tubesheets.iter().map(|t| t.outer_diameter_mm + 900.0))
        .sum();
    let blanks_h: f64 = heads
        .iter()
        .map(|h| h.blank_diameter_mm)
        .chain(rings.iter().map(|r| r.outer_diameter_mm))
        .chain(cones.iter().map(|c| (c.r_out_mm - c.r_in_mm).max(800.0)))
        .chain(tubesheets.iter().map(|t| t.outer_diameter_mm))
        .fold(0.0_f64, f64::max);

    let req_draw_w = row0_w.max(row1_w).max(blanks_w).max(4000.0) + 1800.0;
    let req_draw_h = row0_h
        + (if row1_h > 0.0 { row1_h + gap_y } else { 0.0 })
        + (if blanks_h > 0.0 { blanks_h + gap_y } else { 0.0 })
        + 2600.0;

    let (paper, scale) = select_fab_paper_and_scale(req_draw_w, req_draw_h, options)?;
    let (pw, ph) = paper.dimensions_mm();
    let mut sheet = DrawingSheet::new(pw, ph, scale);

    let frame_w = pw * scale;
    let frame_h = ph * scale;
    let text_h = 3.5 * scale;
    let title_h = 4.8 * scale;

    // 1. GB/T 14689 制造图标准图框
    sheet.add_rect("PV_FRAME", 0.0, 0.0, frame_w, frame_h);
    let ix0 = 25.0 * scale;
    let iy0 = 10.0 * scale;
    let ix1 = frame_w - 10.0 * scale;
    let iy1 = frame_h - 10.0 * scale;
    sheet.add_rect("PV_FRAME", ix0, iy0, ix1 - ix0, iy1 - iy0);

    // 2. 右下角制造图标题栏（180×56 mm）
    let tb_w = 180.0 * scale;
    let tb_h = 56.0 * scale;
    let tb_x = ix1 - tb_w;
    let tb_y = iy0;
    draw_fab_title_block(&mut sheet, doc, scene, scale, tb_x, tb_y, tb_w, tb_h, text_h, title_h);

    // 3. 右上角开孔展开坐标表（向下生长）
    let tbl_bot_y = draw_opening_coord_table(
        &mut sheet,
        &all_openings,
        tb_x,
        iy1,
        tb_w,
        scale,
        text_h,
    );

    // 4. 制造与焊接工艺要求（位于开孔表与标题栏之间）
    // GB/T 150.4 相邻筒节纵缝错开：此处重算排版推荐（纯函数，开销可忽略），
    // 与 analyze_shell_weld_seams 使用同一算法，保证图面与焊缝报告口径一致。
    let notes_seam_inputs: Vec<pv_calc::seam_layout::ShellCourseSeamInput> = courses
        .iter()
        .map(|c| pv_calc::seam_layout::ShellCourseSeamInput {
            name: c.name.clone(),
            inner_diameter_mm: c.inner_diameter_mm,
            thickness_mm: c.thickness_mm,
            length_mm: c.length_mm,
            seam_angle_deg: 0.0,
        })
        .collect();
    let notes_seam_plan =
        pv_calc::seam_layout::recommend_longitudinal_seam_layout(&notes_seam_inputs);
    let notes_y = (tbl_bot_y - 8.0 * scale).max(tb_y + tb_h + 42.0 * scale);
    draw_fab_tech_notes(
        &mut sheet,
        doc,
        plate_w,
        stagger,
        tb_x,
        notes_y,
        text_h,
        notes_seam_plan.cross_course_min_stagger_mm(),
        notes_seam_plan.all_compliant,
    );

    // 5. 左侧绘图区：筒体 + 裙座全展开排板图（按 2 行自顶向下排布）
    let top_row_top = iy1 - 14.0 * scale;
    let mut cur_x = ix0 + 18.0 * scale;
    let row0_base_y = top_row_top - row0_h;
    let row1_base_y = row0_base_y - gap_y - row1_h;
    let mut a_seq = 0_usize;
    let mut b_seq = 0_usize;

    for (idx, course) in courses.iter().enumerate() {
        let is_row1 = idx >= cols_per_row;
        if idx == cols_per_row {
            cur_x = ix0 + 18.0 * scale;
        }
        let base_y = if is_row1 { row1_base_y } else { row0_base_y };
        draw_shell_unfold_course(
            &mut sheet,
            course,
            cur_x,
            base_y,
            plate_w,
            stagger,
            notes_seam_plan.angles_deg.get(idx).copied(),
            text_h,
            &mut a_seq,
            &mut b_seq,
        );
        cur_x += course.unfold_length_mm + gap_x;
    }

    // 6. 左下方：封头毛坯下料圆 + 基础环/抗风圈下料环板图
    let blanks_base_y = iy0 + 18.0 * scale;
    let mut bx = ix0 + 18.0 * scale;
    for hb in &heads {
        let r = hb.blank_diameter_mm * 0.5;
        let cx = bx + r;
        let cy = blanks_base_y + r;
        sheet.add_circle("PV_OUTLINE", cx, cy, r);
        sheet.add_line("PV_CENTER", cx - r - 80.0, cy, cx + r + 80.0, cy);
        sheet.add_line("PV_CENTER", cx, cy - r - 80.0, cx, cy + r + 80.0);
        sheet.add_horizontal_dim(
            cx - r,
            cx + r,
            cy - r,
            cy - r - text_h * 2.5,
            text_h * 0.85,
            format!("Φ{:.0}", hb.blank_diameter_mm),
        );
        sheet.add_text(
            "PV_TEXT",
            cx,
            cy + text_h * 0.5,
            text_h * 0.9,
            0.0,
            TextAlign::Center,
            format!("{} 封头下料", hb.name),
        );
        sheet.add_text(
            "PV_TEXT",
            cx,
            cy - text_h * 1.1,
            text_h * 0.8,
            0.0,
            TextAlign::Center,
            format!("δ={:.0}  {}", hb.thickness_mm, hb.material),
        );
        bx += hb.blank_diameter_mm + 900.0;
    }

    for rb in &rings {
        let ro = rb.outer_diameter_mm * 0.5;
        let ri = (rb.inner_diameter_mm * 0.5).max(ro * 0.25);
        let cx = bx + ro;
        let cy = blanks_base_y + ro;
        sheet.add_circle("PV_OUTLINE", cx, cy, ro);
        sheet.add_circle("PV_OUTLINE", cx, cy, ri);
        if let Some(bcd) = rb.bolt_circle_mm {
            let r_bcd = bcd * 0.5;
            sheet.add_circle("PV_CENTER", cx, cy, r_bcd);
            let n = rb.bolt_count.clamp(4, 48);
            let hole_r = (text_h * 0.35).clamp(18.0, 36.0);
            for i in 0..n {
                // SEC-17：螺栓孔跨正交轴均布（n = 4p+2 时须避开 90°/270°）
                let ang = bolt_hole_angle_deg(n, i).to_radians();
                sheet.add_circle("PV_OUTLINE", cx + r_bcd * ang.cos(), cy + r_bcd * ang.sin(), hole_r);
            }
        }
        sheet.add_line("PV_CENTER", cx - ro - 80.0, cy, cx + ro + 80.0, cy);
        sheet.add_line("PV_CENTER", cx, cy - ro - 80.0, cx, cy + ro + 80.0);
        sheet.add_text(
            "PV_TEXT",
            cx,
            cy + text_h * 0.4,
            text_h * 0.82,
            0.0,
            TextAlign::Center,
            &rb.name,
        );
        sheet.add_text(
            "PV_TEXT",
            cx,
            cy - text_h * 1.1,
            text_h * 0.76,
            0.0,
            TextAlign::Center,
            format!(
                "Φ{:.0}/Φ{:.0} δ={:.0} {}",
                rb.outer_diameter_mm, rb.inner_diameter_mm, rb.thickness_mm, rb.material
            ),
        );
        bx += rb.outer_diameter_mm + 900.0;
    }

    for cb in &cones {
        draw_cone_sector_blank(&mut sheet, cb, bx, blanks_base_y, text_h);
        bx += cb.chord_span_mm + 900.0;
    }

    for tb in &tubesheets {
        draw_tubesheet_layout_blank(&mut sheet, tb, bx, blanks_base_y, text_h);
        bx += tb.outer_diameter_mm + 900.0;
    }

    for sb in &strips {
        draw_strip_blank(&mut sheet, sb, bx, blanks_base_y, text_h, scale);
        bx += 1200.0 * scale;
    }

    Ok(sheet)
}

fn collect_fabrication_items(
    doc: &PvDocument,
    scene: &EvaluatedScene,
) -> CollectedFabricationItems {
    let mut courses = Vec::new();
    let mut heads = Vec::new();
    let mut rings = Vec::new();
    let mut cones = Vec::new();
    let mut tubesheets = Vec::new();
    let mut strips = Vec::new();
    let mut all_openings = Vec::new();

    for ap in &doc.assemblies {
        let mut chain_cursor = 0.0_f64;
        for (idx, mc) in ap.main_chain.iter().enumerate() {
            let prev = idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested = pv_model::is_skirt_nested_bottom_head(prev, mc);
            let adv = mc.kind.axial_advance_mm();
            let elev_start = if nested { chain_cursor - adv } else { chain_cursor };

            match &mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let unfold_len = scene
                        .props_by_id
                        .get(&mc.id)
                        .map(|p| p.unfold_length_mm)
                        .filter(|&v| v > 1.0)
                        .unwrap_or(PI * (inner_diameter_mm + thickness_mm));
                    let openings = collect_course_openings(
                        mc,
                        *inner_diameter_mm,
                        *thickness_mm,
                        unfold_len,
                        elev_start,
                    );
                    all_openings.extend(openings.clone());

                    // 采集筒节上的抗风圈 / 加强环 / 螺旋抗风板下料
                    for att in &mc.attachments {
                        match &att.kind {
                            AttachmentKind::StiffeningRing {
                                height_mm,
                                thickness_mm: ring_t,
                                ..
                            } => {
                                let shell_od = inner_diameter_mm + 2.0 * thickness_mm;
                                rings.push(RingBlankItem {
                                    name: att.name.clone(),
                                    material: att.material.clone(),
                                    inner_diameter_mm: shell_od,
                                    outer_diameter_mm: shell_od + 2.0 * height_mm,
                                    thickness_mm: *ring_t,
                                    bolt_circle_mm: None,
                                    bolt_count: 0,
                                });
                            }
                            AttachmentKind::HelicalStrake {
                                height_mm,
                                pitch_mm,
                                starts,
                                width_mm,
                                thickness_mm: strake_t,
                                ..
                            } => {
                                let turns = (*height_mm / (*pitch_mm).max(500.0)).max(0.25);
                                let r_shell = (inner_diameter_mm + 2.0 * thickness_mm) * 0.5;
                                let single_len = height_mm.hypot(turns * 2.0 * PI * r_shell);
                                strips.push(StripBlankItem {
                                    name: att.name.clone(),
                                    material: att.material.clone(),
                                    width_mm: *width_mm,
                                    thickness_mm: *strake_t,
                                    length_mm: single_len,
                                    count: (*starts).max(1),
                                    process_note: "数控下料→螺旋煨弯→双面角焊".to_string(),
                                });
                            }
                            _ => {}
                        }
                    }

                    courses.push(ShellUnfoldCourse {
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        inner_diameter_mm: *inner_diameter_mm,
                        thickness_mm: *thickness_mm,
                        length_mm: *length_mm,
                        unfold_length_mm: unfold_len,
                        elev_start_mm: elev_start,
                        openings,
                    });
                }
                MainComponentKind::Skirt {
                    bottom_diameter_mm,
                    thickness_mm,
                    height_mm,
                    base_ring_od_mm,
                    base_ring_thickness_mm,
                    anchor_bolt_count,
                    anchor_bolt_circle_mm,
                    ..
                } => {
                    let unfold_len = PI * (bottom_diameter_mm + thickness_mm);
                    let mut openings = collect_course_openings(
                        mc,
                        *bottom_diameter_mm,
                        *thickness_mm,
                        unfold_len,
                        elev_start,
                    );
                    // 检查紧随裙座的套入下封头是否有穿裙座底排液弯管（如 N3）
                    if let Some(next_mc) = ap.main_chain.get(idx + 1)
                        && pv_model::is_skirt_nested_bottom_head(Some(mc), next_mc)
                    {
                        for att in &next_mc.attachments {
                            if let AttachmentKind::DrainAndVentSet {
                                dn_mm,
                                axial_offset_mm,
                                angle_deg,
                                has_siphon_or_elbow: true,
                                ..
                            } = att.kind
                            {
                                let drop_h = if axial_offset_mm > 80.0 {
                                    axial_offset_mm.clamp(180.0, 950.0)
                                } else {
                                    380.0
                                };
                                let head_bottom_z =
                                    (*height_mm - next_mc.kind.axial_advance_mm()).max(0.0);
                                let hole_z = (head_bottom_z - drop_h).max(200.0);
                                let ang = angle_deg.rem_euclid(360.0);
                                let arc_s = unfold_len * (ang / 360.0);
                                let sleeve_dia = dn_mm + 58.0;
                                openings.push(UnfoldOpening {
                                    tag: format!("{}(穿裙套管)", att.name),
                                    parent_name: mc.name.clone(),
                                    hole_dia_mm: sleeve_dia,
                                    angle_deg: ang,
                                    arc_s_mm: arc_s,
                                    local_z_mm: hole_z,
                                    global_el_mm: elev_start + hole_z,
                                    has_repad: true,
                                    note: "SH/T3096 穿裙座加强套管".to_string(),
                                });
                            }
                        }
                    }
                    all_openings.extend(openings.clone());

                    if *base_ring_od_mm > bottom_diameter_mm + 2.0 * thickness_mm
                        && *base_ring_thickness_mm > 0.0
                    {
                        let radial_out =
                            (base_ring_od_mm - (bottom_diameter_mm + 2.0 * thickness_mm)) * 0.5;
                        let inner_d = (bottom_diameter_mm - 2.0 * radial_out.clamp(40.0, 140.0))
                            .max(bottom_diameter_mm * 0.84);
                        rings.push(RingBlankItem {
                            name: format!("{}-基础环", mc.name),
                            material: mc.material.clone(),
                            inner_diameter_mm: inner_d,
                            outer_diameter_mm: *base_ring_od_mm,
                            thickness_mm: *base_ring_thickness_mm,
                            bolt_circle_mm: (*anchor_bolt_count > 0)
                                .then_some(*anchor_bolt_circle_mm),
                            bolt_count: *anchor_bolt_count,
                        });
                    }

                    courses.push(ShellUnfoldCourse {
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        inner_diameter_mm: *bottom_diameter_mm,
                        thickness_mm: *thickness_mm,
                        length_mm: *height_mm,
                        unfold_length_mm: unfold_len,
                        elev_start_mm: elev_start,
                        openings,
                    });
                }
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let blank_d = elliptical_head_blank_diameter_mm(
                        *inner_diameter_mm,
                        *straight_flange_mm,
                        *thickness_mm,
                    );
                    heads.push(HeadBlankItem {
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        thickness_mm: *thickness_mm,
                        blank_diameter_mm: blank_d,
                    });
                }
                MainComponentKind::SphericalDishedHead {
                    head_kind,
                    inner_diameter_mm,
                    thickness_mm,
                    crown_radius_mm,
                    knuckle_radius_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let dome_h = pv_model::spherical_head_dome_height_mm(
                        *head_kind,
                        *inner_diameter_mm,
                        *crown_radius_mm,
                        *knuckle_radius_mm,
                    );
                    let r_in = inner_diameter_mm * 0.5;
                    let blank_d = 2.0 * (r_in * r_in + dome_h * dome_h).sqrt()
                        + 2.0 * straight_flange_mm
                        + thickness_mm;
                    heads.push(HeadBlankItem {
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        thickness_mm: *thickness_mm,
                        blank_diameter_mm: blank_d,
                    });
                }
                MainComponentKind::Cone {
                    d1_mm,
                    d2_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let r_sm = 0.5 * (d1_mm.min(*d2_mm) + thickness_mm);
                    let r_lg = 0.5 * (d1_mm.max(*d2_mm) + thickness_mm);
                    let dr = (r_lg - r_sm).abs();
                    let slant = length_mm.hypot(dr);
                    if dr > 10.0 && slant > 10.0 {
                        let r_out = slant * r_lg / dr;
                        let r_in = (r_out - slant).max(10.0);
                        let sweep_deg = ((360.0 * r_lg) / r_out).clamp(15.0, 350.0);
                        let half_rad = (sweep_deg * 0.5).to_radians();
                        let chord_span = (2.0 * r_out * half_rad.sin()).clamp(900.0, 4200.0);
                        cones.push(ConeBlankItem {
                            name: mc.name.clone(),
                            material: mc.material.clone(),
                            thickness_mm: *thickness_mm,
                            r_in_mm: r_in,
                            r_out_mm: r_out,
                            sweep_deg,
                            chord_span_mm: chord_span,
                        });
                    }
                }
                MainComponentKind::Tubesheet {
                    outer_diameter_mm,
                    thickness_mm,
                    tube_od_mm,
                    tube_pitch_mm,
                    hole_count,
                } => {
                    tubesheets.push(TubesheetBlankItem {
                        name: mc.name.clone(),
                        material: mc.material.clone(),
                        outer_diameter_mm: *outer_diameter_mm,
                        thickness_mm: *thickness_mm,
                        tube_od_mm: *tube_od_mm,
                        tube_pitch_mm: *tube_pitch_mm,
                        hole_count: *hole_count,
                    });
                }
                _ => {}
            }

            if !nested {
                chain_cursor += adv;
            }
        }
    }

    CollectedFabricationItems {
        courses,
        heads,
        rings,
        cones,
        tubesheets,
        strips,
        all_openings,
    }
}

fn draw_cone_sector_blank(
    sheet: &mut DrawingSheet,
    cb: &ConeBlankItem,
    bx: f64,
    base_y: f64,
    text_h: f64,
) {
    let max_r = 2200.0_f64;
    let k = if cb.r_out_mm > max_r { max_r / cb.r_out_mm } else { 1.0 };
    let ro = cb.r_out_mm * k;
    let ri = cb.r_in_mm * k;
    let half = cb.sweep_deg * 0.5;
    let a0 = 90.0 - half;
    let a1 = 90.0 + half;
    let cx = bx + cb.chord_span_mm * 0.5;
    let cy = base_y + (ro - ri).max(400.0) * 0.3;

    sheet.add_arc("PV_OUTLINE", cx, cy, ro, a0, a1);
    sheet.add_arc("PV_OUTLINE", cx, cy, ri, a0, a1);
    for deg in [a0, a1] {
        let rad = deg.to_radians();
        sheet.add_line(
            "PV_OUTLINE",
            cx + ri * rad.cos(),
            cy + ri * rad.sin(),
            cx + ro * rad.cos(),
            cy + ro * rad.sin(),
        );
    }
    let mid_y = cy + 0.5 * (ri + ro);
    sheet.add_text(
        "PV_TEXT",
        cx,
        mid_y + text_h * 0.5,
        text_h * 0.82,
        0.0,
        TextAlign::Center,
        format!("{} 锥壳扇形下料", cb.name),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        mid_y - text_h * 1.0,
        text_h * 0.72,
        0.0,
        TextAlign::Center,
        format!(
            "R={:.0}/r={:.0} θ={:.1}° δ={:.0} {}",
            cb.r_out_mm, cb.r_in_mm, cb.sweep_deg, cb.thickness_mm, cb.material
        ),
    );
}

fn draw_tubesheet_layout_blank(
    sheet: &mut DrawingSheet,
    tb: &TubesheetBlankItem,
    bx: f64,
    base_y: f64,
    text_h: f64,
) {
    let ro = tb.outer_diameter_mm * 0.5;
    let dl_r = (ro - 55.0).max(ro * 0.78);
    let cx = bx + ro;
    let cy = base_y + ro;
    sheet.add_circle("PV_OUTLINE", cx, cy, ro);
    sheet.add_circle("PV_CENTER", cx, cy, dl_r);
    sheet.add_line("PV_CENTER", cx - ro - 80.0, cy, cx + ro + 80.0, cy);
    sheet.add_line("PV_CENTER", cx, cy - ro - 80.0, cx, cy + ro + 80.0);

    let pitch = tb.tube_pitch_mm.max(16.0);
    let hole_r = (tb.tube_od_mm * 0.5).clamp(4.0, pitch * 0.42);
    let row_dy = pitch * 0.866_025_4;
    let max_rows = ((dl_r / row_dy).floor() as i32).min(12);
    let mut drawn = 0_usize;
    'holes: for ry_idx in -max_rows..=max_rows {
        let y = (ry_idx as f64) * row_dy;
        let x_off = if ry_idx.rem_euclid(2) != 0 { pitch * 0.5 } else { 0.0 };
        let max_cols = ((dl_r / pitch).floor() as i32).min(12);
        for rx_idx in -max_cols..=max_cols {
            let x = (rx_idx as f64) * pitch + x_off;
            if x.hypot(y) + hole_r <= dl_r {
                sheet.add_circle("PV_HIDDEN", cx + x, cy + y, hole_r);
                drawn += 1;
                if drawn >= 96 {
                    break 'holes;
                }
            }
        }
    }

    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - ro - text_h * 1.8,
        text_h * 0.82,
        0.0,
        TextAlign::Center,
        format!("{} 管板布管下料 Φ{:.0}×δ{:.0}", tb.name, tb.outer_diameter_mm, tb.thickness_mm),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - ro - text_h * 3.4,
        text_h * 0.72,
        0.0,
        TextAlign::Center,
        format!(
            "管孔Φ{:.0} 管距{:.0} 共{}孔 {}",
            tb.tube_od_mm, tb.tube_pitch_mm, tb.hole_count, tb.material
        ),
    );
}

fn draw_strip_blank(
    sheet: &mut DrawingSheet,
    sb: &StripBlankItem,
    bx: f64,
    by: f64,
    text_h: f64,
    scale: f64,
) {
    let w = (800.0 * scale).clamp(400.0, 1600.0);
    let h = (sb.width_mm * 2.0).clamp(200.0, 600.0);
    let cx = bx + w * 0.5;
    let cy = by + h * 0.5;

    sheet.add_line("PV_OUTLINE", bx, by, bx + w, by);
    sheet.add_line("PV_OUTLINE", bx + w, by, bx + w, by + h);
    sheet.add_line("PV_OUTLINE", bx + w, by + h, bx, by + h);
    sheet.add_line("PV_OUTLINE", bx, by + h, bx, by);

    sheet.add_text(
        "PV_TEXT",
        cx,
        cy + text_h * 0.4,
        text_h * 0.82,
        0.0,
        TextAlign::Center,
        &sb.name,
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - text_h * 1.1,
        text_h * 0.76,
        0.0,
        TextAlign::Center,
        format!(
            "{}条 {:.0}×{:.0} L={:.0}mm {} ({})",
            sb.count, sb.width_mm, sb.thickness_mm, sb.length_mm, sb.material, sb.process_note
        ),
    );
}

fn collect_course_openings(
    mc: &MainComponent,
    inner_diameter_mm: f64,
    _thickness_mm: f64,
    unfold_len: f64,
    elev_start_mm: f64,
) -> Vec<UnfoldOpening> {
    let mut out = Vec::new();
    for att in &mc.attachments {
        match att.kind {
            AttachmentKind::Nozzle {
                dn_mm,
                wall_thickness_mm,
                axial_offset_mm,
                angle_deg,
                has_repad,
                pn_mpa,
                ..
            } => {
                let hole_d = dn_mm + 2.0 * wall_thickness_mm;
                let ang = angle_deg.rem_euclid(360.0);
                let ratio = dn_mm / inner_diameter_mm.max(1.0);
                let note = if ratio > 0.5 {
                    format!("马鞍大开孔 d/Di={ratio:.2}")
                } else if pn_mpa <= 0.0 {
                    "无焊法兰套管".to_string()
                } else if has_repad {
                    "带补强圈".to_string()
                } else {
                    "常规开孔".to_string()
                };
                out.push(UnfoldOpening {
                    tag: att.name.clone(),
                    parent_name: mc.name.clone(),
                    hole_dia_mm: hole_d,
                    angle_deg: ang,
                    arc_s_mm: unfold_len * (ang / 360.0),
                    local_z_mm: axial_offset_mm,
                    global_el_mm: elev_start_mm + axial_offset_mm,
                    has_repad,
                    note,
                });
            }
            AttachmentKind::Handhole {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            }
            | AttachmentKind::SightGlass {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            }
            | AttachmentKind::SafetyReliefDevice {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            }
            | AttachmentKind::BreatherAndArrestor {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            }
            | AttachmentKind::DrainAndVentSet {
                dn_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                let ang = angle_deg.rem_euclid(360.0);
                out.push(UnfoldOpening {
                    tag: att.name.clone(),
                    parent_name: mc.name.clone(),
                    hole_dia_mm: dn_mm + 16.0,
                    angle_deg: ang,
                    arc_s_mm: unfold_len * (ang / 360.0),
                    local_z_mm: axial_offset_mm,
                    global_el_mm: elev_start_mm + axial_offset_mm,
                    has_repad: false,
                    note: att.kind.type_label().to_string(),
                });
            }
            AttachmentKind::LevelGauge {
                dn_mm,
                center_distance_mm,
                axial_offset_mm,
                angle_deg,
                ..
            } => {
                let ang = angle_deg.rem_euclid(360.0);
                for (suffix, z_loc) in [("下口", axial_offset_mm), ("上口", axial_offset_mm + center_distance_mm)] {
                    out.push(UnfoldOpening {
                        tag: format!("{}-{suffix}", att.name),
                        parent_name: mc.name.clone(),
                        hole_dia_mm: dn_mm + 12.0,
                        angle_deg: ang,
                        arc_s_mm: unfold_len * (ang / 360.0),
                        local_z_mm: z_loc,
                        global_el_mm: elev_start_mm + z_loc,
                        has_repad: false,
                        note: "液位计引出".to_string(),
                    });
                }
            }
            _ => {}
        }
    }
    out
}

#[allow(clippy::too_many_arguments)]
fn draw_shell_unfold_course(
    sheet: &mut DrawingSheet,
    course: &ShellUnfoldCourse,
    x0: f64,
    y0: f64,
    plate_width_mm: f64,
    stagger_mm: f64,
    preferred_base_angle_deg: Option<f64>,
    text_h: f64,
    a_seq: &mut usize,
    b_seq: &mut usize,
) {
    let w = course.unfold_length_mm;
    let h = course.length_mm;
    let r_mid = (course.inner_diameter_mm + course.thickness_mm) * 0.5;

    // 外框下料边界
    sheet.add_rect("PV_OUTLINE", x0, y0, w, h);
    // 左右两端 A 类纵缝边线
    sheet.add_line("PV_WELD", x0, y0, x0, y0 + h);
    sheet.add_line("PV_WELD", x0 + w, y0, x0 + w, y0 + h);

    // 底部 0° / 90° / 180° / 270° / 360° 展开基准方位线（PV_CENTER 在预览与 DXF 中为红色点划线）
    for (deg, lbl) in [(0.0, "0°"), (90.0, "90°"), (180.0, "180°"), (270.0, "270°"), (360.0, "360°")] {
        let gx = x0 + w * (deg / 360.0);
        sheet.add_line("PV_CENTER", gx, y0 - text_h * 1.4, gx, y0 + h + text_h * 1.4);
        sheet.add_text(
            "PV_TEXT",
            gx,
            y0 - text_h * 2.5,
            text_h * 0.72,
            0.0,
            TextAlign::Center,
            lbl,
        );
    }

    // 顶部方位标尺（与底部 0°→90°→180°→270°→360° 坐标方向严格一致）与 180° 红中线强调标注
    let ruler_y = y0 + h + text_h * 1.5;
    sheet.add_line("PV_DIM", x0, ruler_y, x0 + w, ruler_y);
    for (frac, top_lbl) in [
        (0.0_f64, "0°"),
        (0.25, "90°"),
        (0.50, "180°"),
        (0.75, "270°"),
        (1.00, "360°"),
    ] {
        let rx = x0 + w * frac;
        let tick_layer = if (frac - 0.5).abs() < 1e-6 { "PV_CENTER" } else { "PV_DIM" };
        sheet.add_line(tick_layer, rx, ruler_y - text_h * 0.35, rx, ruler_y + text_h * 0.45);
        sheet.add_text(
            tick_layer,
            rx,
            ruler_y + text_h * 0.65,
            text_h * 0.72,
            0.0,
            TextAlign::Center,
            top_lbl,
        );
    }
    // 180° 贯穿筒节中心红点划线额外伸出标记
    let mid_x = x0 + w * 0.5;
    sheet.add_line("PV_CENTER", mid_x, y0 - text_h * 1.8, mid_x, ruler_y + text_h * 0.5);

    // 按钢板幅宽自动分带（B 类环缝自动避让开孔 + 错开 A 类纵缝自动避让开孔）
    let ring_zs = compute_safe_ring_seam_zs(&course.openings, h, plate_width_mm);
    let bands = ring_zs.len() + 1;
    for &bz in &ring_zs {
        *b_seq += 1;
        let by = y0 + bz;
        let hit_opening = ring_seam_conflicts_opening(&course.openings, bz, 50.0);
        sheet.add_line("PV_WELD", x0, by, x0 + w, by);
        let warn_suffix = if hit_opening { " (邻近开孔100%RT)" } else { "" };
        sheet.add_text(
            "PV_WELD",
            x0 + w + text_h * 0.6,
            by - text_h * 0.35,
            text_h * 0.68,
            0.0,
            TextAlign::Left,
            format!("B{b_seq}环缝 EL{:.0}{warn_suffix}", course.elev_start_mm + bz),
        );
    }

    // 在各板带上布置满足 GB/T 150.4 跨筒节及带间错缝 >= stagger_mm 且自动避让开孔的 A 类纵缝并顺序编号
    let base_offset = preferred_base_angle_deg
        .map(|deg| (deg.rem_euclid(360.0) / 360.0) * w)
        .unwrap_or(w * 0.5)
        .clamp(250.0_f64.min(w * 0.5), (w - 250.0).max(w * 0.5));
    if bands == 1 {
        *a_seq += 1;
        let (seam_offset, has_conflict) = choose_safe_long_seam_x(
            &course.openings,
            0.0,
            h,
            w,
            base_offset,
            None,
            stagger_mm,
        );
        let sx = x0 + seam_offset;
        sheet.add_line("PV_WELD", sx, y0, sx, y0 + h);
        let lbl = if has_conflict {
            format!("A{a_seq}纵缝(近孔100%RT)")
        } else {
            format!("A{a_seq}纵缝")
        };
        sheet.add_text(
            "PV_WELD",
            sx + text_h * 0.4,
            y0 + h * 0.5,
            text_h * 0.64,
            0.0,
            TextAlign::Left,
            lbl,
        );
    } else {
        let mut band_edges = Vec::with_capacity(bands + 1);
        band_edges.push(0.0);
        band_edges.extend(ring_zs.iter().copied());
        band_edges.push(h);
        let mut prev_seam: Option<f64> = None;
        for b in 0..bands {
            *a_seq += 1;
            let z_lo = band_edges[b];
            let z_hi = band_edges[b + 1];
            let preferred = if b % 2 == 0 {
                base_offset
            } else {
                let shifted = (base_offset + stagger_mm.max(400.0)).rem_euclid(w);
                shifted.clamp(250.0_f64.min(w * 0.5), (w - 250.0).max(w * 0.5))
            };
            let (seam_offset, has_conflict) = choose_safe_long_seam_x(
                &course.openings,
                z_lo,
                z_hi,
                w,
                preferred,
                prev_seam,
                stagger_mm,
            );
            prev_seam = Some(seam_offset);
            let sx = x0 + seam_offset;
            sheet.add_line("PV_WELD", sx, y0 + z_lo, sx, y0 + z_hi);
            let lbl = if has_conflict {
                format!("A{a_seq}纵缝(近孔100%RT)")
            } else {
                format!("A{a_seq}纵缝")
            };
            sheet.add_text(
                "PV_WELD",
                sx + text_h * 0.4,
                y0 + 0.5 * (z_lo + z_hi),
                text_h * 0.62,
                0.0,
                TextAlign::Left,
                lbl,
            );
        }
    }

    // 精确绘制展开板上的每一个开孔（柱-柱马鞍相贯展开曲线）
    for op in &course.openings {
        draw_developed_opening(sheet, op, x0, y0, w, r_mid, text_h);
    }

    // 展开总宽 / 总高尺寸标注
    sheet.add_horizontal_dim(
        x0,
        x0 + w,
        y0 + h,
        y0 + h + text_h * 2.8,
        text_h * 0.85,
        format!("L={w:.0} (π·Dm)"),
    );
    sheet.add_vertical_dim(
        y0,
        y0 + h,
        x0,
        x0 - text_h * 3.0,
        text_h * 0.85,
        format!("H={h:.0} ({bands}幅)"),
    );

    // 筒节排板标题
    sheet.add_text(
        "PV_TEXT",
        x0 + w * 0.5,
        y0 + h + text_h * 5.0,
        text_h * 0.95,
        0.0,
        TextAlign::Center,
        format!(
            "{} 展开排板  Di{:.0}×δ{:.0}  {}  (EL{:.0}~{:.0})",
            course.name,
            course.inner_diameter_mm,
            course.thickness_mm,
            course.material,
            course.elev_start_mm,
            course.elev_start_mm + h
        ),
    );
}

fn ring_seam_conflicts_opening(openings: &[UnfoldOpening], z_seam: f64, min_clear: f64) -> bool {
    openings.iter().any(|op| {
        let r_eff = op.hole_dia_mm * 0.5 * if op.has_repad { 1.42 } else { 1.0 };
        (z_seam - op.local_z_mm).abs() < r_eff + min_clear
    })
}

/// 计算 B 类环缝标高，在板宽允许范围内自动微调以避开开孔边缘（>= 50mm）
fn compute_safe_ring_seam_zs(
    openings: &[UnfoldOpening],
    length_mm: f64,
    plate_width_mm: f64,
) -> Vec<f64> {
    let bands = ((length_mm / plate_width_mm).ceil() as usize).max(1);
    if bands <= 1 {
        return Vec::new();
    }
    let band_h = length_mm / (bands as f64);
    let mut zs = Vec::with_capacity(bands - 1);
    let max_shift = (plate_width_mm - band_h).max(200.0).min(band_h * 0.35);

    for b in 1..bands {
        let nominal = band_h * (b as f64);
        let mut chosen = nominal;
        if ring_seam_conflicts_opening(openings, nominal, 50.0) {
            let steps = (max_shift / 50.0).ceil() as i32;
            'search: for step in 1..=steps {
                let delta = f64::from(step) * 50.0;
                for dir in [1.0_f64, -1.0_f64] {
                    let cand = nominal + dir * delta;
                    let prev_z = zs.last().copied().unwrap_or(0.0);
                    if cand > prev_z + 300.0
                        && cand < length_mm - 300.0
                        && (cand - prev_z) <= plate_width_mm
                        && !ring_seam_conflicts_opening(openings, cand, 50.0)
                    {
                        chosen = cand;
                        break 'search;
                    }
                }
            }
        }
        zs.push(chosen);
    }
    zs
}

fn long_seam_conflicts_opening(
    openings: &[UnfoldOpening],
    z_lo: f64,
    z_hi: f64,
    s_seam: f64,
    unfold_w: f64,
) -> bool {
    openings.iter().any(|op| {
        let r_eff = op.hole_dia_mm * 0.5 * if op.has_repad { 1.42 } else { 1.0 };
        if op.local_z_mm + r_eff + 50.0 < z_lo || op.local_z_mm - r_eff - 50.0 > z_hi {
            return false;
        }
        let min_clear = if op.hole_dia_mm >= 600.0 { 100.0 } else { 50.0 };
        let direct = (s_seam - op.arc_s_mm).abs();
        let circ_dist = direct.min((unfold_w - direct).abs());
        circ_dist < r_eff + min_clear
    })
}

/// 为当前板带自动寻找避开所有开孔且与相邻板带错缝 >= stagger_mm 的 A 类纵缝弧长位置
fn choose_safe_long_seam_x(
    openings: &[UnfoldOpening],
    z_lo: f64,
    z_hi: f64,
    unfold_w: f64,
    preferred: f64,
    prev_seam: Option<f64>,
    stagger_mm: f64,
) -> (f64, bool) {
    let valid_stagger = |cand: f64| -> bool {
        match prev_seam {
            Some(p) => {
                let d = (cand - p).abs();
                d.min((unfold_w - d).abs()) >= stagger_mm
            }
            None => true,
        }
    };
    let margin = 200.0_f64.min(unfold_w * 0.1);
    if !long_seam_conflicts_opening(openings, z_lo, z_hi, preferred, unfold_w)
        && valid_stagger(preferred)
    {
        return (preferred, false);
    }
    let steps = ((unfold_w * 0.5) / 50.0).ceil() as i32;
    for step in 1..=steps {
        let delta = f64::from(step) * 50.0;
        for dir in [1.0_f64, -1.0_f64] {
            let cand = preferred + dir * delta;
            if cand >= margin
                && cand <= unfold_w - margin
                && valid_stagger(cand)
                && !long_seam_conflicts_opening(openings, z_lo, z_hi, cand, unfold_w)
            {
                return (cand, false);
            }
        }
    }
    (preferred, true)
}

/// 在展开板上绘制柱-柱相贯开孔真实展开曲线（跨 0°/360° 纵缝自动分瓣绕回，杜绝压扁失真）
fn draw_developed_opening(
    sheet: &mut DrawingSheet,
    op: &UnfoldOpening,
    x0: f64,
    y0: f64,
    unfold_w: f64,
    shell_r: f64,
    text_h: f64,
) {
    let r_hole = (op.hole_dia_mm * 0.5).clamp(15.0, shell_r * 0.96);
    let cy = y0 + op.local_z_mm;
    let segs = if op.hole_dia_mm >= 500.0 { 48 } else { 24 };

    let crossed_seam = draw_saddle_loop_split(
        sheet,
        "PV_OUTLINE",
        x0,
        cy,
        unfold_w,
        op.arc_s_mm,
        r_hole,
        shell_r,
        segs,
    );

    if op.has_repad {
        let r_pad = (r_hole * 1.42).min(shell_r * 0.98);
        let _ = draw_saddle_loop_split(
            sheet,
            "PV_HIDDEN",
            x0,
            cy,
            unfold_w,
            op.arc_s_mm,
            r_pad,
            shell_r,
            segs,
        );
    }

    // 十字中心线 + 位号与坐标标注
    let cx = x0 + op.arc_s_mm;
    let cross = (r_hole * 1.25).max(text_h * 1.5);
    sheet.add_line(
        "PV_CENTER",
        (cx - cross).max(x0),
        cy,
        (cx + cross).min(x0 + unfold_w),
        cy,
    );
    sheet.add_line("PV_CENTER", cx, cy - cross, cx, cy + cross);
    let label = if crossed_seam {
        format!("{} Φ{:.0}(跨0°分瓣)", op.tag, op.hole_dia_mm)
    } else {
        format!("{} Φ{:.0}", op.tag, op.hole_dia_mm)
    };
    sheet.add_text(
        "PV_NOZZLE_TAG",
        cx.clamp(x0 + text_h * 2.0, x0 + unfold_w - text_h * 2.0),
        cy + r_hole + text_h * 0.5,
        text_h * 0.78,
        0.0,
        TextAlign::Center,
        label,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_saddle_loop_split(
    sheet: &mut DrawingSheet,
    layer: &'static str,
    x0: f64,
    cy: f64,
    unfold_w: f64,
    arc_s_mm: f64,
    r_curve: f64,
    shell_r: f64,
    segs: usize,
) -> bool {
    let mut raw_pts = Vec::with_capacity(segs + 1);
    let mut crosses = false;
    for i in 0..=segs {
        let phi = (i as f64 / segs as f64) * TAU;
        let ratio = ((r_curve * phi.cos()) / shell_r.max(1.0)).clamp(-0.999, 0.999);
        let ds = shell_r * ratio.asin();
        let dz = r_curve * phi.sin();
        let s = arc_s_mm + ds;
        if s < 0.0 || s > unfold_w {
            crosses = true;
        }
        raw_pts.push((s, cy + dz));
    }

    if !crosses {
        let pts = raw_pts.into_iter().map(|(s, y)| (x0 + s, y)).collect();
        sheet.add_polyline(layer, pts, true);
        return false;
    }

    // 跨 0°/360° 边界时按区段切分为独立开放曲线，避免跨幅连线或压扁
    let mut current: Vec<(f64, f64)> = Vec::new();
    let mut prev_wrapped: Option<f64> = None;
    for (s, y) in raw_pts {
        let sw = s.rem_euclid(unfold_w);
        if let Some(pw) = prev_wrapped
            && (sw - pw).abs() > unfold_w * 0.4
        {
            if current.len() >= 2 {
                sheet.add_polyline(layer, current, false);
            }
            current = Vec::new();
        }
        current.push((x0 + sw, y));
        prev_wrapped = Some(sw);
    }
    if current.len() >= 2 {
        sheet.add_polyline(layer, current, false);
    }
    true
}

fn select_fab_paper_and_scale(
    req_w: f64,
    req_h: f64,
    options: &FabricationDxfOptions,
) -> Result<(PaperSize, f64), ExportError> {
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
        None => &[PaperSize::A1, PaperSize::A0],
    };

    for &paper in papers {
        let (pw, ph) = paper.dimensions_mm();
        let usable_w = (pw - 235.0).max(200.0);
        let usable_h = (ph - 45.0).max(200.0);
        for &scale in &FAB_SCALES {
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
fn draw_fab_title_block(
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
) {
    sheet.add_rect("PV_TABLE", x, y, w, h);
    let row1_y = y + 18.0 * scale;
    let row2_y = y + 36.0 * scale;
    let split_x = x + 70.0 * scale;
    sheet.add_line("PV_TABLE", split_x, row1_y, x + w, row1_y);
    sheet.add_line("PV_TABLE", split_x, row2_y, x + w, row2_y);
    sheet.add_line("PV_TABLE", split_x, y, split_x, y + h);
    let sign_lbl_x = x + 22.0 * scale;
    let sign_date_x = x + 50.0 * scale;
    sheet.add_line("PV_TABLE", sign_lbl_x, y, sign_lbl_x, y + h);
    sheet.add_line("PV_TABLE", sign_date_x, y, sign_date_x, y + h);

    let sign_row_h = h / 4.0;
    for (idx, lbl) in ["审定", "审核", "工艺", "下料"].iter().enumerate() {
        let ry = y + (idx as f64) * sign_row_h;
        if idx > 0 {
            sheet.add_line("PV_TABLE", x, ry, split_x, ry);
        }
        sheet.add_text(
            "PV_TEXT",
            x + 11.0 * scale,
            ry + sign_row_h * 0.30,
            text_h * 0.80,
            0.0,
            TextAlign::Center,
            *lbl,
        );
    }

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
        format!("{} 制造排板与开孔下料图", doc.meta.equipment_tag),
    );
    sheet.add_text(
        "PV_TEXT",
        split_x + 4.0 * scale,
        y + 6.0 * scale,
        text_h * 0.82,
        0.0,
        TextAlign::Left,
        format!(
            "比例 1:{scale:.0} | 设备总净重 {:.0}kg | 制造图",
            scene.summary.dry_weight_kg
        ),
    );
}

fn draw_opening_coord_table(
    sheet: &mut DrawingSheet,
    openings: &[UnfoldOpening],
    x: f64,
    top_y: f64,
    w: f64,
    scale: f64,
    text_h: f64,
) -> f64 {
    let shown = openings.len().min(32);
    let row_h = if shown > 18 { 4.8 * scale } else { 6.2 * scale };
    let total_h = row_h * ((shown + 2) as f64);
    let bot_y = top_y - total_h;
    let col_hdr_top = top_y - row_h;

    sheet.add_rect("PV_TABLE", x, bot_y, w, total_h);
    sheet.add_line("PV_TABLE", x, col_hdr_top, x + w, col_hdr_top);
    sheet.add_line("PV_TABLE", x, col_hdr_top - row_h, x + w, col_hdr_top - row_h);

    sheet.add_text(
        "PV_TEXT",
        x + w * 0.5,
        col_hdr_top + 1.6 * scale,
        text_h * 0.82,
        0.0,
        TextAlign::Center,
        "开孔展开坐标表 (制造下料基准)",
    );

    // 8 列：位号 | 所属筒节 | 开孔Φ | 方位° | 弧长S | 本节Z | 总标高EL | 备注
    let fracs: [f64; 8] = [0.17, 0.15, 0.10, 0.08, 0.11, 0.11, 0.12, 0.16];
    let mut cx = [0.0_f64; 9];
    cx[0] = x;
    for i in 0..8 {
        cx[i + 1] = cx[i] + w * fracs[i];
    }
    for &lx in &cx[1..8] {
        sheet.add_line("PV_TABLE", lx, bot_y, lx, col_hdr_top);
    }

    let hdrs = [
        "位号",
        "所属筒节",
        "孔径Φ",
        "方位",
        "弧长S",
        "本节Z",
        "标高EL",
        "备注",
    ];
    for (ci, h) in hdrs.iter().enumerate() {
        sheet.add_text(
            "PV_TEXT",
            0.5 * (cx[ci] + cx[ci + 1]),
            col_hdr_top - row_h + 1.5 * scale,
            text_h * 0.68,
            0.0,
            TextAlign::Center,
            *h,
        );
    }

    for (i, op) in openings.iter().take(shown).enumerate() {
        let ry = col_hdr_top - row_h * ((i + 2) as f64);
        sheet.add_line("PV_TABLE", x, ry, x + w, ry);
        let short_tag: String = op.tag.chars().take(10).collect();
        let short_par: String = op.parent_name.chars().take(8).collect();
        let short_note: String = op.note.chars().take(12).collect();
        let vals = [
            short_tag,
            short_par,
            format!("{:.0}", op.hole_dia_mm),
            format!("{:.0}°", op.angle_deg),
            format!("{:.0}", op.arc_s_mm),
            format!("{:.0}", op.local_z_mm),
            format!("{:.0}", op.global_el_mm),
            short_note,
        ];
        for (ci, v) in vals.iter().enumerate() {
            sheet.add_text(
                "PV_TEXT",
                0.5 * (cx[ci] + cx[ci + 1]),
                ry + 1.4 * scale,
                text_h * 0.64,
                0.0,
                TextAlign::Center,
                v,
            );
        }
    }

    bot_y
}

#[allow(clippy::too_many_arguments)]
fn draw_fab_tech_notes(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    plate_w: f64,
    stagger: f64,
    x: f64,
    start_y: f64,
    text_h: f64,
    cross_course_min_stagger_mm: Option<f64>,
    cross_course_ok: bool,
) {
    let ndt_note = doc
        .meta
        .extra_params
        .get("无损检测")
        .cloned()
        .unwrap_or_else(|| "A/B类焊缝 20% RT-III，C/D类 100% MT-I".to_string());
    // GB/T 150.4 相邻筒节纵缝错开的实测值与合规结论（由 pv-calc::seam_layout 推荐排版得出）
    let cross_note = match cross_course_min_stagger_mm {
        Some(v) => format!(
            "本设备相邻筒节 A 类纵缝错开弧长实测最小值 {v:.0}mm（要求 >= max(3δ, 100mm)），{}",
            if cross_course_ok {
                "排版已满足 GB/T 150.4"
            } else {
                "存在不合规项，严禁下料"
            }
        ),
        None => "本设备仅 1 节筒节，无相邻筒节纵缝错开要求".to_string(),
    };
    let lines = [
        "制造与排板工艺要求:".to_string(),
        format!(
            "1. 筒节按钢板幅宽 <= {plate_w:.0}mm 分带排板，相邻筒节 A 类纵缝错开弧长 >= {stagger:.0}mm（且 >= 3δ）。"
        ),
        "2. 展开基准弧长按中径 Dm = Di + δ 计算；0° 线为展开左起点，逆时针方向增大。".to_string(),
        "3. 大口径开孔（d/Di > 0.5）按马鞍相贯展开曲线数控下料，严禁与纵环焊缝重合。".to_string(),
        "4. 焊缝坡口按 GB/T 985.1-2008 执行，焊接按 NB/T 47015-2023 执行。".to_string(),
        format!("5. 无损检测：{ndt_note}（NB/T 47013.2~5-2015）。"),
        format!("6. 相邻筒节纵缝错开校核：{cross_note}。"),
    ];
    let step = text_h * 1.55;
    for (i, line) in lines.iter().enumerate() {
        sheet.add_text(
            "PV_TEXT",
            x,
            start_y - step * (i as f64),
            text_h * 0.78,
            0.0,
            TextAlign::Left,
            line,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analyze_shell_weld_seams_produces_numbered_seams() {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let scene = pv_kernel::evaluate_document(&doc);
        let rep = analyze_shell_weld_seams(&doc, &scene, &FabricationDxfOptions::default());
        assert!(rep.course_count >= 1);
        assert!(!rep.entries.is_empty());
        assert!(rep.total_a_length_m > 0.0);
        assert!(rep.entries.iter().any(|e| e.seam_code.starts_with('A')));
    }

    /// GB/T 150.4：相邻筒节纵缝错开必须落到焊缝报告，且多筒节设备应判合规。
    ///
    /// 这是"DRC-5 只呈报在门禁告警、未落到焊缝报告与图面"这一缺口的回归测试。
    #[test]
    fn cross_course_seam_stagger_lands_in_report() -> Result<(), String> {
        // 3E-128 为 5 筒节多筒节设备
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let scene = pv_kernel::evaluate_document(&doc);
        let rep = analyze_shell_weld_seams(&doc, &scene, &FabricationDxfOptions::default());
        if rep.course_count < 2 {
            return Err("3E-128 应为多筒节设备".to_string());
        }
        let Some(min_stagger) = rep.cross_course_min_stagger_mm else {
            return Err("多筒节应给出跨筒节错开弧长".to_string());
        };
        if !rep.cross_course_stagger_ok {
            return Err(format!(
                "5 筒节设备跨筒节错开应合规，实测最小 {min_stagger:.0}mm"
            ));
        }
        if min_stagger < rep.min_required_stagger_mm - 1e-6 {
            return Err(format!(
                "实测 {min_stagger:.0}mm 应不小于要求 {:.0}mm",
                rep.min_required_stagger_mm
            ));
        }

        // 单筒节设备：应明确返回 None 而非伪造 0
        let single = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        let scene_s = pv_kernel::evaluate_document(&single);
        let rep_s = analyze_shell_weld_seams(&single, &scene_s, &FabricationDxfOptions::default());
        if rep_s.cross_course_min_stagger_mm.is_some() {
            return Err("单筒节设备不得伪造跨筒节错开值".to_string());
        }
        Ok(())
    }

    /// 跨筒节排版结论必须出现在制造图工艺要求图面上（可被车间直接读到）。
    #[test]
    fn cross_course_stagger_note_reaches_the_drawing() -> Result<(), String> {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let scene = pv_kernel::evaluate_document(&doc);
        let (dxf, _) = crate::dxf::export_fabrication_dxf_to_string(
            &doc,
            &scene,
            &FabricationDxfOptions::default(),
        )
        .map_err(|e| format!("应能导出制造图：{e}"))?;
        assert!(
            dxf.contains("相邻筒节纵缝错开校核"),
            "制造图工艺要求应含跨筒节错开校核行"
        );
        assert!(
            dxf.contains("GB/T 150.4"),
            "应注明规范依据"
        );
        // 合规时措辞应为"已满足"，不得出现"严禁下料"
        assert!(
            !dxf.contains("存在不合规项，严禁下料"),
            "合规设备不应出现禁止下料措辞"
        );
        Ok(())
    }
}