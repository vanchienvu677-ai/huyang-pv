//! 2D 纸面避让打断引擎（`GapCutter`）：中心线/剖切线经过标注文字框或交叉尺寸线时
//! 按 `margin_mm` 纸面留白自动断开，消除穿字压线；借鉴 SolidCraft 0.57
//! `feature-drawing` 的纸面让位思路并按本仓库 `layout_ir` 契约落地。
//!
//! 坐标约定与 [`super::paper`] 一致：图纸左下角为原点，y 轴向上，单位毫米。
//!
//! 组成：
//! - [`GapObstacles`]：从 [`DrawingSheet`] 收集全部文字外接框（对齐/旋转感知）与
//!   尺寸线/引线障碍（`PV_DIM` / `PV_NOZZLE_TAG` 线段），并对文字框预留 `margin_mm`；
//! - [`GapCutter`]：一次性构建均匀网格空间索引加速候选查询，带 [`MAX_GAP_WORK`]
//!   工作量预算熔断，防止超大图卡顿；
//! - [`CutFragment`] / [`CutArcFragment`]：保留的几何片段，携带距原起点的累积距离
//!   `distance_mm`（驱动虚线/点划线保持连续相位，避免断相后从头重排）；
//! - [`apply_paper_gap_relief`]：整页收口——把 subject 图层（中心线/剖切线）的
//!   直线与圆弧原地替换为断开后的片段，预览、DXF、矢量 PDF 与 PNG 四端同源生效。
//!
//! 断开算法：
//! - 直线：对每个文字框做 Liang–Barsky 参数区间裁剪，对每条交叉尺寸线求交点
//!   并按 `margin / |sinφ|` 沿受裁线展宽留白区间（近平行不裁，防展宽发散）；
//! - 圆弧：在角度域做精确区间代数——`cosθ/sinθ` 约束集合、尺寸线走廊平移到
//!   `sin(θ+ψ)` / `cos(θ−ω)` 后复用同一代数，交并补全程解析，无采样近似。
//!
//! 相位连续性：片段的 `distance_mm` 单调划分原线长（单测锁死），供渲染端按
//! 累积距离推进虚线相位；当前栅格/PDF 渲染器在每个断口处重启虚线相位（即
//! CAD 中修剪线的通行做法，断口恰好落在留白处，视觉无断相冲突）。

use super::paper_gap_grid::{GapGrid, GapWorkState, gather_candidates};
use super::paper_gap_spans::{
    ANGLE_EPS_DEG, arc_inside_box_span, arc_inside_line_span, complement_intervals,
    complement_spans, shift_spans,
};
use crate::dxf::sheet::{DrawingSheet, Entity2D, TextAlign};
use crate::layout_ir::paper::Rect2D;
use crate::layout_ir::text_metrics::measure_line_width_mm;

/// 纸面留白（mm）：断口两侧各保留的净空，输入文字框按此值外扩
pub const PAPER_GAP_MARGIN_MM: f64 = 1.0;

/// 中心线延出轮廓规范值（mm）：GB/T 4458.4 中心线超出轮廓约 2~5 mm，取上限 5
pub const CENTERLINE_OVERSHOOT_MM: f64 = 5.0;

/// 避让打断的工作量预算（候选考察次数）：超出即熔断，其余线保持原样不裁
pub const MAX_GAP_WORK: usize = 240_000;

/// 盲孔侧视底面虚线统一表达的短划长度（mm）
pub const BLIND_HOLE_DASH_MM: f64 = 4.0;

/// 盲孔侧视底面虚线统一表达的空档长度（mm）
pub const BLIND_HOLE_GAP_MM: f64 = 1.5;

/// 需要纸面避让打断的受裁图层：中心线与剖切线（尺寸线自身按 GB 排版已避字，不裁）
pub const GAP_SUBJECT_LAYERS: [&str; 2] = ["PV_CENTER", "PV_SECTION"];

/// 线障碍与受裁线近平行时放弃裁剪的最小 |sinφ|（约 14.5°，防留白沿受裁线发散）
const LINE_CROSS_MIN_SIN: f64 = 0.25;

/// 判断图层是否为需要纸面避让打断的受裁图层
#[must_use]
pub fn is_gap_subject_layer(layer: &str) -> bool {
    GAP_SUBJECT_LAYERS.contains(&layer)
}

/// 直线避让片段：保留的几何段 + 距原起点累积距离（驱动虚线相位）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutFragment {
    pub x1: f64,
    pub y1: f64,
    pub x2: f64,
    pub y2: f64,
    /// 距原线起点的累积距离（mm）
    pub distance_mm: f64,
}

impl CutFragment {
    /// 片段自身长度（mm）
    #[must_use]
    pub fn length_mm(&self) -> f64 {
        (self.x2 - self.x1).hypot(self.y2 - self.y1)
    }
}

/// 圆弧避让片段：保留的角度区间 + 距原弧起点累积弧长（mm）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CutArcFragment {
    /// 世界角度起点（度，含原 `start_deg` 基准，可能大于 360 表示跨零继续）
    pub start_deg: f64,
    /// 世界角度终点（度）
    pub end_deg: f64,
    /// 距原弧起点的累积弧长（mm）
    pub distance_mm: f64,
}

impl CutArcFragment {
    /// 片段角度跨度（度）
    #[must_use]
    pub fn span_deg(&self) -> f64 {
        self.end_deg - self.start_deg
    }
}

/// 整页避让打断统计（供回归门禁与状态栏遥测）
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PaperGapStats {
    /// 受裁直线实体数（打断前）
    pub lines_before: usize,
    /// 受裁直线实体数（打断后，只增不减）
    pub lines_after: usize,
    /// 受裁圆弧实体数（打断前）
    pub arcs_before: usize,
    /// 受裁圆弧实体数（打断后）
    pub arcs_after: usize,
    /// 实际产生的断口数（每多一个片段记一个断口）
    pub cuts_applied: usize,
    /// 工作量预算是否熔断（熔断后其余受裁线保持原样）
    pub budget_exhausted: bool,
    /// 实际消耗的工作量（候选考察次数）
    pub work_used: usize,
}

/// 文字外接框障碍（已按 `margin_mm` 外扩）与尺寸线/引线线障碍的集合
#[derive(Debug, Clone, PartialEq)]
pub struct GapObstacles {
    /// 已外扩的文字框集合
    pub boxes: Vec<Rect2D>,
    /// 尺寸线/引线线障碍（原始坐标，留白在裁剪时按角度展宽施加）
    pub lines: Vec<[f64; 4]>,
    /// 纸面留白（mm）
    pub margin_mm: f64,
}

impl GapObstacles {
    /// 构建空障碍集（`margin_mm` 为纸面留白）
    #[must_use]
    pub fn new(margin_mm: f64) -> Self {
        Self {
            boxes: Vec::new(),
            lines: Vec::new(),
            margin_mm: margin_mm.max(0.0),
        }
    }

    /// 收集障碍是否为空（空集时整页无需打断）
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.boxes.is_empty() && self.lines.is_empty()
    }

    /// 推入一个文字外接框（自动按 `margin_mm` 外扩）
    pub fn push_text_box(&mut self, rect: Rect2D) {
        let inflated = rect.padded(self.margin_mm);
        if inflated.w > 2.0 * self.margin_mm - 1e-9 && inflated.h > 2.0 * self.margin_mm - 1e-9 {
            self.boxes.push(inflated);
        }
    }

    /// 推入一条线障碍（尺寸线/尺寸界线/引线）
    pub fn push_line(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) {
        if [x1, y1, x2, y2].iter().all(|v| v.is_finite()) && (x2 - x1).hypot(y2 - y1) > 1e-9 {
            self.lines.push([x1, y1, x2, y2]);
        }
    }

    /// 从整页 `DrawingSheet` 收集全部障碍：
    /// - 每条 `Text` 实体 → 对齐/旋转感知的外接框（经 [`text_obstacle_rect`] 估算）；
    /// - `PV_DIM`（尺寸线/尺寸界线/引线）与 `PV_NOZZLE_TAG`（管口位号引线）的
    ///   直线与折线段 → 线障碍。
    #[must_use]
    pub fn from_sheet(sheet: &DrawingSheet) -> Self {
        let mut obs = Self::new(PAPER_GAP_MARGIN_MM);
        for entity in &sheet.entities {
            match entity {
                Entity2D::Text {
                    x,
                    y,
                    height,
                    rotation_deg,
                    align,
                    content,
                    ..
                } => {
                    if content.trim().is_empty() {
                        continue;
                    }
                    obs.push_text_box(text_obstacle_rect(
                        *x,
                        *y,
                        *height,
                        *rotation_deg,
                        *align,
                        content,
                    ));
                }
                Entity2D::Line {
                    layer,
                    x1,
                    y1,
                    x2,
                    y2,
                    ..
                } => {
                    if is_gap_line_obstacle_layer(layer) {
                        obs.push_line(*x1, *y1, *x2, *y2);
                    }
                }
                Entity2D::Polyline { layer, points, .. } => {
                    if is_gap_line_obstacle_layer(layer) {
                        for win in points.windows(2) {
                            obs.push_line(win[0].0, win[0].1, win[1].0, win[1].1);
                        }
                    }
                }
                Entity2D::Circle { .. } | Entity2D::Arc { .. } => {}
            }
        }
        obs
    }
}

/// 线障碍图层：尺寸标注与管口位号引线（中心线在此两图层穿字压线时须断开）
#[must_use]
fn is_gap_line_obstacle_layer(layer: &str) -> bool {
    layer == "PV_DIM" || layer == "PV_NOZZLE_TAG"
}

/// 估算文字实体的纸面外接框（世界坐标，含旋转）：
/// 先按字高与估算字宽构造以锚点为基准的未旋转矩形（对齐语义与画布渲染一致：
/// y 为文字基线，`Left` 向右排 / `Center` 居中 / `Right` 向左收），再旋转四角取包围盒。
/// 公开给桌面端 2D 预览离散缓存复用，保证避让与命中测试共用同一文字框真源。
#[must_use]
pub fn text_obstacle_rect(
    x: f64,
    y: f64,
    height: f64,
    rotation_deg: f64,
    align: TextAlign,
    content: &str,
) -> Rect2D {
    let h = height.max(0.5);
    let w = measure_line_width_mm(content, h).max(h * 0.6);
    let off_x = match align {
        TextAlign::Left => 0.0,
        TextAlign::Center => -0.5 * w,
        TextAlign::Right => -w,
    };
    // 未旋转矩形四角相对锚点的偏移（i 沿字宽方向，j 沿字高方向）
    let corners = [(off_x, 0.0), (off_x + w, 0.0), (off_x, h), (off_x + w, h)];
    let rad = rotation_deg.to_radians();
    let (sin_a, cos_a) = rad.sin_cos();
    let mut min_x = f64::INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    for (dx, dy) in corners {
        let px = x + dx * cos_a - dy * sin_a;
        let py = y + dx * sin_a + dy * cos_a;
        min_x = min_x.min(px);
        min_y = min_y.min(py);
        max_x = max_x.max(px);
        max_y = max_y.max(py);
    }
    Rect2D::new(min_x, min_y, max_x - min_x, max_y - min_y)
}

/// 二维纸面避让打断器：网格索引 + 工作量预算熔断 + Liang–Barsky/角度域精确裁剪
pub struct GapCutter {
    obs: GapObstacles,
    grid: Option<GapGrid>,
    stamp: Vec<u32>,
    epoch: u32,
    work: usize,
    exhausted: bool,
}

impl GapCutter {
    /// 一次性构建打断器（含空间索引与代际戳）
    #[must_use]
    pub fn new(obs: GapObstacles) -> Self {
        let stamp = vec![0_u32; obs.boxes.len().max(obs.lines.len())];
        let grid = GapGrid::build(&obs);
        Self {
            obs,
            grid,
            stamp,
            epoch: 0,
            work: 0,
            exhausted: false,
        }
    }

    /// 是否已触发工作量熔断
    #[must_use]
    pub fn budget_exhausted(&self) -> bool {
        self.exhausted
    }

    /// 实际消耗的工作量
    #[must_use]
    pub fn work_used(&self) -> usize {
        self.work
    }
}

impl GapCutter {
    /// 直线 Liang–Barsky 参数区间裁剪：返回线段落在（已外扩）盒内的 `[t0, t1]`
    #[must_use]
    fn clip_segment_box(px: f64, py: f64, dx: f64, dy: f64, r: &Rect2D) -> Option<(f64, f64)> {
        let (l, rt, b, t) = r.edges();
        let mut t0 = 0.0_f64;
        let mut t1 = 1.0_f64;
        let checks = [(-dx, px - l), (dx, rt - px), (-dy, py - b), (dy, t - py)];
        for (p, q) in checks {
            if p.abs() < 1e-12 {
                if q < 0.0 {
                    return None;
                }
            } else {
                let rat = q / p;
                if p < 0.0 {
                    if rat > t1 {
                        return None;
                    }
                    if rat > t0 {
                        t0 = rat;
                    }
                } else {
                    if rat < t0 {
                        return None;
                    }
                    if rat < t1 {
                        t1 = rat;
                    }
                }
            }
        }
        if t1 - t0 <= 1e-9 {
            return None;
        }
        Some((t0, t1))
    }

    /// 线障碍交叉留白区间：求受裁线与障碍线交点参数 t，
    /// 沿受裁线按 `margin / |sinφ|` 展宽（近平行放弃，防发散）
    fn line_cross_interval(
        margin_mm: f64,
        px: f64,
        py: f64,
        dx: f64,
        dy: f64,
        subj_len: f64,
        ln: &[f64; 4],
    ) -> Option<(f64, f64)> {
        let ex = ln[2] - ln[0];
        let ey = ln[3] - ln[1];
        let e_len = ex.hypot(ey);
        let denom = dx * ey - dy * ex;
        let sin_phi = denom.abs() / (subj_len * e_len);
        if sin_phi < LINE_CROSS_MIN_SIN {
            return None;
        }
        let qx = px - ln[0];
        let qy = py - ln[1];
        // 交点参数：P + t·d = Q + s·e，对 e/d 叉乘消元（q = P − Q）
        let t = (qy * ex - qx * ey) / denom;
        let s = (qy * dx - qx * dy) / denom;
        if !(-1e-9..=1.0 + 1e-9).contains(&s) || !(-1e-9..=1.0 + 1e-9).contains(&t) {
            return None;
        }
        let half_t = (margin_mm / sin_phi / subj_len).min(0.5);
        Some((t - half_t, t + half_t))
    }

    /// 对直线段做纸面避让裁剪：返回保留片段（含距原起点累积距离）。
    /// 无障碍命中时返回覆盖整段的单片段；整段落入障碍时返回空（调用方保留原线）。
    #[must_use]
    pub fn cut_segment(&mut self, x1: f64, y1: f64, x2: f64, y2: f64) -> Vec<CutFragment> {
        let dx = x2 - x1;
        let dy = y2 - y1;
        let len = dx.hypot(dy);
        if !len.is_finite() || len < 1e-9 {
            return Vec::new();
        }
        let margin_mm = self.obs.margin_mm;
        let mut blocked: Vec<(f64, f64)> = Vec::new();
        let query = Rect2D::new(
            x1.min(x2) - margin_mm,
            y1.min(y2) - margin_mm,
            dx.abs() + 2.0 * margin_mm,
            dy.abs() + 2.0 * margin_mm,
        );
        {
            let GapCutter {
                obs,
                grid,
                stamp,
                epoch,
                work,
                exhausted,
            } = self;
            let Some(grid) = grid.as_ref() else {
                return vec![CutFragment {
                    x1,
                    y1,
                    x2,
                    y2,
                    distance_mm: 0.0,
                }];
            };
            let mut state = GapWorkState {
                stamp,
                epoch,
                work,
                exhausted,
            };
            gather_candidates(grid, obs, &mut state, &query, |is_box, idx| {
                if is_box {
                    if let Some((t0, t1)) = Self::clip_segment_box(x1, y1, dx, dy, &obs.boxes[idx])
                    {
                        blocked.push((t0, t1));
                    }
                } else if let Some((t0, t1)) =
                    Self::line_cross_interval(margin_mm, x1, y1, dx, dy, len, &obs.lines[idx])
                {
                    blocked.push((t0, t1));
                }
                true
            });
        }
        complement_intervals(&blocked)
            .into_iter()
            .map(|(t0, t1)| CutFragment {
                x1: x1 + dx * t0,
                y1: y1 + dy * t0,
                x2: x1 + dx * t1,
                y2: y1 + dy * t1,
                distance_mm: t0 * len,
            })
            .collect()
    }

    /// 对圆弧做纸面避让裁剪（角度域精确区间代数，无采样近似）。
    /// `start_deg`/`end_deg` 语义与 `DrawingSheet::add_arc` 一致（逆时针，跨零以
    /// `end > start` 或模 360 归一表达）；返回保留角度片段与累积弧长。
    #[must_use]
    pub fn cut_arc(
        &mut self,
        cx: f64,
        cy: f64,
        radius: f64,
        start_deg: f64,
        end_deg: f64,
    ) -> Vec<CutArcFragment> {
        if !radius.is_finite() || radius <= 1e-9 {
            return Vec::new();
        }
        let margin_mm = self.obs.margin_mm;
        let sweep = (end_deg - start_deg).rem_euclid(360.0);
        let sweep = if sweep <= ANGLE_EPS_DEG { 360.0 } else { sweep };
        let mut blocked: Vec<(f64, f64)> = Vec::new();
        let query = Rect2D::new(
            cx - radius - margin_mm,
            cy - radius - margin_mm,
            2.0 * radius + 2.0 * margin_mm,
            2.0 * radius + 2.0 * margin_mm,
        );
        {
            let GapCutter {
                obs,
                grid,
                stamp,
                epoch,
                work,
                exhausted,
            } = self;
            if let Some(grid) = grid.as_ref() {
                let mut state = GapWorkState {
                    stamp,
                    epoch,
                    work,
                    exhausted,
                };
                gather_candidates(grid, obs, &mut state, &query, |is_box, idx| {
                    if is_box {
                        blocked.extend(arc_inside_box_span(cx, cy, radius, &obs.boxes[idx]));
                    } else {
                        blocked.extend(arc_inside_line_span(
                            cx,
                            cy,
                            radius,
                            &obs.lines[idx],
                            margin_mm,
                        ));
                    }
                    true
                });
            }
        }
        // 障碍角度区间从世界角域平移到以 start_deg 为原点的相对域（跨零归一），
        // 再在 [0, sweep) 内求保留补集
        let blocked_rel = shift_spans(&blocked, start_deg);
        complement_spans(&blocked_rel, sweep)
            .into_iter()
            .map(|(s, l)| CutArcFragment {
                start_deg: start_deg + s,
                end_deg: start_deg + s + l,
                distance_mm: radius * s.to_radians(),
            })
            .collect()
    }
}

/// 整页纸面避让打断收口：把受裁图层（[`GAP_SUBJECT_LAYERS`]）的直线与圆弧
/// 原地替换为按障碍断开的片段；其余图元不动，外包络维持原值（断开只减不改界）。
pub fn apply_paper_gap_relief(sheet: &mut DrawingSheet) -> PaperGapStats {
    let mut stats = PaperGapStats::default();
    let has_subject = sheet.entities.iter().any(|e| {
        matches!(e, Entity2D::Line { .. } | Entity2D::Arc { .. }) && is_gap_subject_layer(e.layer())
    });
    if !has_subject {
        return stats;
    }
    let obs = GapObstacles::from_sheet(sheet);
    if obs.is_empty() {
        return stats;
    }
    let mut cutter = GapCutter::new(obs);
    let mut rebuilt = Vec::with_capacity(sheet.entities.len());
    for entity in sheet.entities.drain(..) {
        match entity {
            Entity2D::Line {
                layer,
                x1,
                y1,
                x2,
                y2,
                pick_tag,
            } if is_gap_subject_layer(layer) => {
                stats.lines_before += 1;
                let fragments = cutter.cut_segment(x1, y1, x2, y2);
                let unchanged = fragments.len() == 1
                    && (fragments[0].x1 - x1).abs() < 1e-9
                    && (fragments[0].y1 - y1).abs() < 1e-9
                    && (fragments[0].x2 - x2).abs() < 1e-9
                    && (fragments[0].y2 - y2).abs() < 1e-9;
                if fragments.is_empty() || unchanged {
                    // 整段落入障碍（宁可不裁也不丢线）或与原线重合：保留原实体
                    rebuilt.push(Entity2D::Line {
                        layer,
                        x1,
                        y1,
                        x2,
                        y2,
                        pick_tag,
                    });
                    stats.lines_after += 1;
                } else {
                    // 单片段也可能因线端落入障碍而缩短，必须以片段替换原线
                    stats.lines_after += fragments.len();
                    if fragments[0].distance_mm > 1e-9 {
                        stats.cuts_applied += 1;
                    }
                    stats.cuts_applied += fragments.len() - 1;
                    if let Some(last) = fragments.last() {
                        let orig_len = (x2 - x1).hypot(y2 - y1);
                        if last.distance_mm + last.length_mm() < orig_len - 1e-9 {
                            stats.cuts_applied += 1;
                        }
                    }
                    for f in fragments {
                        rebuilt.push(Entity2D::Line {
                            layer,
                            x1: f.x1,
                            y1: f.y1,
                            x2: f.x2,
                            y2: f.y2,
                            pick_tag: None,
                        });
                    }
                }
            }
            Entity2D::Arc {
                layer,
                cx,
                cy,
                radius,
                start_angle_deg,
                end_angle_deg,
                pick_tag,
            } if is_gap_subject_layer(layer) => {
                stats.arcs_before += 1;
                let fragments = cutter.cut_arc(cx, cy, radius, start_angle_deg, end_angle_deg);
                let sweep = (end_angle_deg - start_angle_deg).rem_euclid(360.0);
                let sweep = if sweep <= ANGLE_EPS_DEG { 360.0 } else { sweep };
                let unchanged = fragments.len() == 1
                    && (fragments[0].start_deg - start_angle_deg).abs() < 1e-9
                    && (fragments[0].span_deg() - sweep).abs() < 1e-9;
                if fragments.is_empty() || unchanged {
                    // 整段落入障碍或与原弧重合：保留原实体（宁可不裁也不丢线）
                    rebuilt.push(Entity2D::Arc {
                        layer,
                        cx,
                        cy,
                        radius,
                        start_angle_deg,
                        end_angle_deg,
                        pick_tag,
                    });
                    stats.arcs_after += 1;
                } else {
                    stats.arcs_after += fragments.len();
                    if fragments[0].distance_mm > 1e-9 {
                        stats.cuts_applied += 1;
                    }
                    stats.cuts_applied += fragments.len() - 1;
                    if let Some(last) = fragments.last() {
                        let last_end_mm = last.distance_mm + radius * last.span_deg().to_radians();
                        if last_end_mm < radius * sweep.to_radians() - 1e-9 {
                            stats.cuts_applied += 1;
                        }
                    }
                    for f in fragments {
                        rebuilt.push(Entity2D::Arc {
                            layer,
                            cx,
                            cy,
                            radius,
                            start_angle_deg: f.start_deg,
                            end_angle_deg: f.end_deg,
                            pick_tag: None,
                        });
                    }
                }
            }
            other => rebuilt.push(other),
        }
    }
    sheet.entities = rebuilt;
    stats.budget_exhausted = cutter.budget_exhausted();
    stats.work_used = cutter.work_used();
    stats
}

/// 中心线两端按规范延出 [`CENTERLINE_OVERSHOOT_MM`]（GB/T 4458.4：中心线伸出轮廓
/// 约 2~5 mm）：按方向向量两端各延长 `overshoot_mm`，零长线原样返回。
#[must_use]
pub fn extend_centerline_overshoot(
    ax: f64,
    ay: f64,
    bx: f64,
    by: f64,
    overshoot_mm: f64,
) -> (f64, f64, f64, f64) {
    let len = (bx - ax).hypot(by - ay);
    if !len.is_finite() || len < 1e-9 || !overshoot_mm.is_finite() {
        return (ax, ay, bx, by);
    }
    let ux = (bx - ax) / len;
    let uy = (by - ay) / len;
    let ov = overshoot_mm.max(0.0);
    (ax - ux * ov, ay - uy * ov, bx + ux * ov, by + uy * ov)
}

/// 把实线段按「短划/空档」节拍切分为虚线片段（自起点起画短划，用于盲孔底面等
/// 需要统一虚线表达的隐藏线；画布/打印端对 `PV_HIDDEN` 的成组片段视觉连续）。
#[must_use]
pub fn split_dash_line(
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    dash_mm: f64,
    gap_mm: f64,
) -> Vec<(f64, f64, f64, f64)> {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = dx.hypot(dy);
    let dash = dash_mm.max(0.1);
    let gap = gap_mm.max(0.05);
    if !len.is_finite() || len < 1e-9 {
        return Vec::new();
    }
    if len <= dash + 1e-9 {
        return vec![(x1, y1, x2, y2)];
    }
    let ux = dx / len;
    let uy = dy / len;
    let mut out = Vec::new();
    let mut t = 0.0_f64;
    while t < len - 1e-9 {
        let t1 = (t + dash).min(len);
        out.push((x1 + ux * t, y1 + uy * t, x1 + ux * t1, y1 + uy * t1));
        t = t1 + gap;
    }
    out
}

/// 盲孔侧视统一表达：两侧孔壁自孔口向孔底的两列虚线 + 孔底一条横向虚线
/// （盲孔特征线，按 [`BLIND_HOLE_DASH_MM`] / [`BLIND_HOLE_GAP_MM`] 节拍离散，
/// 供调用方以 `PV_HIDDEN` 图层输出，保证全图盲孔表达一致）。
#[must_use]
pub fn blind_hole_side_hidden_segments(
    cx: f64,
    hole_top_y: f64,
    hole_bottom_y: f64,
    radius: f64,
) -> Vec<(f64, f64, f64, f64)> {
    if !radius.is_finite()
        || radius <= 1e-9
        || !hole_top_y.is_finite()
        || !hole_bottom_y.is_finite()
        || hole_bottom_y >= hole_top_y - 1e-9
    {
        return Vec::new();
    }
    let mut out = split_dash_line(
        cx - radius,
        hole_top_y,
        cx - radius,
        hole_bottom_y,
        BLIND_HOLE_DASH_MM,
        BLIND_HOLE_GAP_MM,
    );
    out.extend(split_dash_line(
        cx + radius,
        hole_top_y,
        cx + radius,
        hole_bottom_y,
        BLIND_HOLE_DASH_MM,
        BLIND_HOLE_GAP_MM,
    ));
    out.extend(split_dash_line(
        cx - radius,
        hole_bottom_y,
        cx + radius,
        hole_bottom_y,
        BLIND_HOLE_DASH_MM,
        BLIND_HOLE_GAP_MM,
    ));
    out
}
