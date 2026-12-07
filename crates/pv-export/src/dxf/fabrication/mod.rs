//! 车间制造图 / 展开排板与下料图 DXF (AC1009 R12) 生成引擎
//! 面向下料、卷板、开孔、组对与无损检测车间，独立输出带 GB/T 14689 标准图框与标题栏的制造图：
//! 1. 筒体 + 裙座全展开排板图（按钢板幅宽自动分圈、标注 A/B 类纵环缝与错缝距离 ≥300mm）；
//! 2. 精确开孔展开投影（采用柱-柱相贯线 `ΔS = R·asin(r·cosφ/R), ΔZ = r·sinφ` 绘出含 DN1800 大开孔马鞍轮廓）；
//! 3. 开孔展开坐标表（位号 / 所属筒节 / 开孔直径 / 方位角 / 弧长 S / 本节高度 Z / 总标高 EL）；
//! 4. 封头毛坯下料圆 + 基础环/抗风圈下料环板图 + 制造焊接工艺要求。

mod collect;
mod render;
pub mod sheet_metal_unfold;

use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::dxf::{DxfTextEncoding, PaperSize};
use crate::error::ExportError;
use collect::{
    collect_fabrication_items, draw_cone_sector_blank, draw_strip_blank,
    draw_tubesheet_layout_blank,
};
use pv_kernel::{EvaluatedScene, bolt_hole_angle_deg};
use pv_model::PvDocument;
use render::{
    choose_safe_long_seam_x, compute_safe_ring_seam_zs, draw_fab_tech_notes, draw_fab_title_block,
    draw_opening_coord_table, draw_shell_unfold_course, long_seam_conflicts_opening,
    ring_seam_conflicts_opening, select_fab_paper_and_scale,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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
            encoding: DxfTextEncoding::default(),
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
        .fold(None, |acc: Option<f64>, v| {
            Some(acc.map_or(v, |a| a.min(v)))
        });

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
        let base_angle_deg = seam_plan.angles_deg.get(course_idx).copied().unwrap_or(0.0);
        let base_offset = (base_angle_deg / 360.0) * w;
        let mut prev_seam: Option<f64> = None;
        for b in 0..bands {
            a_seq += 1;
            let z_lo = band_edges[b];
            let z_hi = band_edges[b + 1];
            let band_h = (z_hi - z_lo).max(0.0);
            let (seam_offset, hit) = if bands == 1 {
                (
                    0.0,
                    long_seam_conflicts_opening(&course.openings, z_lo, z_hi, 0.0, w),
                )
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
            let ang = if w > 1e-3 {
                (seam_offset / w) * 360.0
            } else {
                0.0
            };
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

/// 加强圈双侧交错间断焊放样参数（依据 GB/T 150.3-2024 §5.5.4 / HG/T 20583-2020）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StiffeningRingWeldSpec {
    /// 是否为内加强圈（内加强圈要求单侧总焊长 >= 1/2 周长，外加强圈 >= 1/3 周长）
    pub on_inside: bool,
    /// 与筒体贴合圆直径（mm）
    pub contact_dia_mm: f64,
    /// 贴合圆周长（mm）
    pub circumference_mm: f64,
    /// 单侧均布焊缝段数
    pub segment_count: u32,
    /// 单段间断焊弧长（mm）
    pub segment_arc_mm: f64,
    /// 相邻焊段中心距（mm）
    pub pitch_mm: f64,
    /// 实际单侧间断净距（mm，须 <= 8δ）
    pub clear_gap_mm: f64,
    /// 单侧总有效焊长占贴合圆周长比例（0.0~1.0）
    pub single_side_coverage: f64,
}

/// 按 GB/T 150.3-2024 §5.5.4 计算外/内加强圈双侧交错间断焊弧长与均布段数
#[must_use]
pub fn calc_stiffening_ring_intermittent_weld(
    contact_dia_mm: f64,
    shell_thk_mm: f64,
    on_inside: bool,
) -> StiffeningRingWeldSpec {
    let dia = contact_dia_mm.max(100.0);
    let thk = shell_thk_mm.max(4.0);
    let circ = std::f64::consts::PI * dia;
    // 单段最小焊长取 max(50mm, 4δ) 并向上圆整至 5mm 倍数
    let raw_seg = (4.0 * thk).max(50.0);
    let seg_len = ((raw_seg / 5.0).ceil() * 5.0).min(circ);
    let max_clear_gap = (8.0 * thk).max(40.0);
    let min_coverage = if on_inside { 0.50 } else { 1.0 / 3.0 };
    let max_pitch_by_gap = seg_len + max_clear_gap;
    let max_pitch_by_cov = seg_len / min_coverage;
    let max_pitch = max_pitch_by_gap.min(max_pitch_by_cov).max(seg_len);
    let count = ((circ / max_pitch).ceil() as u32).max(4);
    let pitch = circ / f64::from(count);
    let actual_seg = seg_len.min(pitch);
    let clear_gap = (pitch - actual_seg).max(0.0);
    let coverage = ((actual_seg * f64::from(count)) / circ).min(1.0);

    StiffeningRingWeldSpec {
        on_inside,
        contact_dia_mm: dia,
        circumference_mm: circ,
        segment_count: count,
        segment_arc_mm: actual_seg,
        pitch_mm: pitch,
        clear_gap_mm: clear_gap,
        single_side_coverage: coverage,
    }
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
    intermittent_weld: Option<StiffeningRingWeldSpec>,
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
    // 共享孔表成孔明细（孔位+成孔直径；None = 无管束附件，退回示意网格口径）
    hole_table: Option<(Vec<(f64, f64)>, f64)>,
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
    let n = courses.len();
    let cols_per_row = if n > 3 { n.div_ceil(2) } else { n.max(1) };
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
        + (if blanks_h > 0.0 {
            blanks_h + gap_y
        } else {
            0.0
        })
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
    draw_fab_title_block(
        &mut sheet, doc, scene, scale, tb_x, tb_y, tb_w, tb_h, text_h, title_h,
    );

    // 3. 右上角开孔展开坐标表（向下生长）
    let tbl_bot_y =
        draw_opening_coord_table(&mut sheet, &all_openings, tb_x, iy1, tb_w, scale, text_h);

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
                sheet.add_circle(
                    "PV_OUTLINE",
                    cx + r_bcd * ang.cos(),
                    cy + r_bcd * ang.sin(),
                    hole_r,
                );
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
        if let Some(weld) = rb.intermittent_weld {
            let r_weld = if weld.on_inside { ro } else { ri };
            let seg_deg =
                ((weld.segment_arc_mm / weld.circumference_mm.max(1.0)) * 360.0).clamp(2.0, 45.0);
            // 最多绘 48 段示意弧，保证大图元密度可控
            let draw_n = weld.segment_count.min(48);
            let draw_step = 360.0 / f64::from(draw_n.max(1));
            let draw_arc = seg_deg.min(draw_step * 0.75);
            for i in 0..draw_n {
                let a0 = f64::from(i) * draw_step;
                sheet.add_arc("PV_WELD", cx, cy, r_weld, a0, a0 + draw_arc);
            }
            sheet.add_text(
                "PV_WELD",
                cx,
                cy - ro - text_h * 1.6,
                text_h * 0.72,
                0.0,
                TextAlign::Center,
                format!(
                    "间断焊: {}段×L{:.0} 距{:.0} 占比{:.0}% (GB/T 150.3)",
                    weld.segment_count,
                    weld.segment_arc_mm,
                    weld.pitch_mm,
                    weld.single_side_coverage * 100.0
                ),
            );
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    /// 测试校验原始中文文本时显式使用 UTF-8；生产默认已改为 R12 安全的 AutoCadUnicode
    fn utf8_fab_options() -> FabricationDxfOptions {
        FabricationDxfOptions {
            encoding: DxfTextEncoding::Utf8,
            ..Default::default()
        }
    }

    #[test]
    fn analyze_shell_weld_seams_produces_numbered_seams() {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let scene = pv_kernel::evaluate_document(&doc);
        let rep = analyze_shell_weld_seams(&doc, &scene, &utf8_fab_options());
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
        let rep = analyze_shell_weld_seams(&doc, &scene, &utf8_fab_options());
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
        let rep_s = analyze_shell_weld_seams(&single, &scene_s, &utf8_fab_options());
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
        let (dxf, _) =
            crate::dxf::export_fabrication_dxf_to_string(&doc, &scene, &utf8_fab_options())
                .map_err(|e| format!("应能导出制造图：{e}"))?;
        assert!(
            dxf.contains("相邻筒节纵缝错开校核"),
            "制造图工艺要求应含跨筒节错开校核行"
        );
        assert!(dxf.contains("GB/T 150.4"), "应注明规范依据");
        // 合规时措辞应为"已满足"，不得出现"严禁下料"
        assert!(
            !dxf.contains("存在不合规项，严禁下料"),
            "合规设备不应出现禁止下料措辞"
        );
        Ok(())
    }

    #[test]
    fn stiffening_ring_intermittent_weld_satisfies_gb150_rules_and_renders() -> Result<(), String> {
        let ext = calc_stiffening_ring_intermittent_weld(2024.0, 12.0, false);
        assert!(ext.segment_arc_mm >= 50.0);
        assert!(ext.clear_gap_mm <= 8.0 * 12.0 + 1e-6);
        assert!(ext.single_side_coverage >= (1.0 / 3.0) - 1e-6);

        let inside = calc_stiffening_ring_intermittent_weld(2000.0, 14.0, true);
        assert!(inside.segment_arc_mm >= 55.0);
        assert!(inside.clear_gap_mm <= 8.0 * 14.0 + 1e-6);
        assert!(inside.single_side_coverage >= 0.50 - 1e-6);

        let doc = pv_model::presets::preset_y101_spray_tower();
        let scene = pv_kernel::evaluate_document(&doc);
        let (dxf, _) =
            crate::dxf::export_fabrication_dxf_to_string(&doc, &scene, &utf8_fab_options())
                .map_err(|e| format!("应能导出制造图：{e}"))?;
        if dxf.contains("抗风圈") || dxf.contains("加强圈") {
            assert!(dxf.contains("间断焊:"));
        }
        Ok(())
    }
}
