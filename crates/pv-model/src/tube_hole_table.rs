//! 管板共享孔表（第 4B 批新增）——布管孔位的全链路唯一真源。
//!
//! 历史缺陷：内核布管（637 管腿）、弹窗布管图、DXF 部件图（220 孔上限）与下料展开图
//! （96 孔上限）各自内置一套网格生成器，导致同一文档四种口径的孔数互不一致。
//! 本模块把「基准网格生成 + 删孔/拉杆覆盖 + 成孔直径与公差 + 最小孔桥」收拢为单一实现：
//!
//! - 内部算术保持 `f32`（与 `pv-kernel::heat_exchanger` 原生成器逐位一致，回归零漂移）；
//! - 消费端（pv-kernel / pv-export / pv-fab-quote）一律经本模块取孔位，不得私建网格；
//! - 孔号 `hole_id` 按行列扫描序自 1 递增，同参数下跨会话稳定，可作为图纸标注与工艺追溯键。

use crate::attachments::{AttachmentKind, TubeBundleKind, TubeLayoutPattern};
use crate::{MainComponentKind, PvDocument};
use pv_standards::TubeBundleGrade;
use serde::Serialize;
use std::collections::BTreeSet;
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// 基准网格生成（与内核布管引擎逐位一致）
// ---------------------------------------------------------------------------

/// 单个布管孔位（管板中心坐标系，mm）
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TubeHolePoint {
    pub x_mm: f64,
    pub y_mm: f64,
}

/// 基准网格生成参数（行距/错位规则与内核布管生成器严格同构）
#[derive(Debug, Clone, PartialEq)]
pub struct TubeGridSpec {
    pub pattern: TubeLayoutPattern,
    /// 管心距（mm）
    pub pitch_mm: f64,
    /// 布管限定圆直径（mm）
    pub outer_limit_dia_mm: f64,
    /// 换热管外径（mm，孔心须满足到中心距离 + r ≤ 限定圆半径）
    pub tube_od_mm: f64,
    /// 分程槽道半宽（mm；0 = 无槽道避让）
    pub lane_half_y_mm: f64,
    /// 分程数（≥2 时槽道同时避让 `|x| < 半宽`）
    pub pass_lanes: u32,
}

/// 分程槽道半宽规则（自内核 `solve_tube_layout` 迁入的唯一真源）：
/// U 形管须满足最小弯管半径且不小于 `0.6p`；固定管板双/四分程取 `max(0.45p, r + 6)`。
#[must_use]
pub fn pass_lane_half_width_mm(
    bundle_kind: TubeBundleKind,
    pitch_mm: f64,
    tube_od_mm: f64,
    pass_partition_lanes: u32,
    u_bend_min_radius_mm: f64,
) -> f64 {
    let tube_r = ((tube_od_mm * 0.5).max(1.0)) as f32;
    let pitch = (pitch_mm as f32).max(tube_r * 2.0 + 0.5);
    match bundle_kind {
        TubeBundleKind::UTube => {
            let min_u_radius = (u_bend_min_radius_mm.max(2.0 * tube_od_mm)) as f32;
            min_u_radius.max(pitch * 0.6)
        }
        TubeBundleKind::FixedTubesheet => {
            if pass_partition_lanes > 0 {
                (pitch * 0.45).max(tube_r + 6.0)
            } else {
                0.0
            }
        }
    }
    .into()
}

/// 生成基准网格孔位（行列扫描序；内部 `f32` 算术与内核布管生成器逐位一致）。
#[must_use]
pub fn generate_grid_points(spec: &TubeGridSpec) -> Vec<TubeHolePoint> {
    let r_limit = (spec.outer_limit_dia_mm * 0.5).max(10.0) as f32;
    let tube_r = (spec.tube_od_mm * 0.5).max(1.0) as f32;
    let pitch = (spec.pitch_mm as f32).max(tube_r * 2.0 + 0.5);
    let max_center_r = (r_limit - tube_r).max(0.0);
    let max_center_r2 = max_center_r * max_center_r;
    let lane_half_y = spec.lane_half_y_mm as f32;
    let pass_lanes = spec.pass_lanes;

    let mut out = Vec::new();
    let cos30 = 0.866_025_4_f32;
    let inv_sqrt2 = std::f32::consts::FRAC_1_SQRT_2;

    match spec.pattern {
        TubeLayoutPattern::Triangular30 => {
            let dy = pitch * cos30;
            let max_rows = (max_center_r / dy).ceil() as i32;
            let max_cols = (max_center_r / pitch).ceil() as i32;
            for row in -max_rows..=max_rows {
                let y = row as f32 * dy;
                if lane_half_y > 0.0 && y.abs() < lane_half_y {
                    continue;
                }
                let shift = if row.rem_euclid(2) == 1 {
                    pitch * 0.5
                } else {
                    0.0
                };
                for col in -max_cols..=max_cols {
                    let x = col as f32 * pitch + shift;
                    if pass_lanes >= 2 && lane_half_y > 0.0 && x.abs() < lane_half_y {
                        continue;
                    }
                    if x * x + y * y <= max_center_r2 {
                        out.push(TubeHolePoint {
                            x_mm: f64::from(x),
                            y_mm: f64::from(y),
                        });
                    }
                }
            }
        }
        TubeLayoutPattern::RotatedTriangular60 => {
            let dx = pitch * cos30;
            let max_cols = (max_center_r / dx).ceil() as i32;
            let max_rows = (max_center_r / pitch).ceil() as i32;
            for col in -max_cols..=max_cols {
                let x = col as f32 * dx;
                if pass_lanes >= 2 && lane_half_y > 0.0 && x.abs() < lane_half_y {
                    continue;
                }
                let shift = if col.rem_euclid(2) == 1 {
                    pitch * 0.5
                } else {
                    0.0
                };
                for row in -max_rows..=max_rows {
                    let y = row as f32 * pitch + shift;
                    if lane_half_y > 0.0 && y.abs() < lane_half_y {
                        continue;
                    }
                    if x * x + y * y <= max_center_r2 {
                        out.push(TubeHolePoint {
                            x_mm: f64::from(x),
                            y_mm: f64::from(y),
                        });
                    }
                }
            }
        }
        TubeLayoutPattern::Square90 => {
            let max_n = (max_center_r / pitch).ceil() as i32;
            for row in -max_n..=max_n {
                let y = row as f32 * pitch;
                if lane_half_y > 0.0 && y.abs() < lane_half_y {
                    continue;
                }
                for col in -max_n..=max_n {
                    let x = col as f32 * pitch;
                    if pass_lanes >= 2 && lane_half_y > 0.0 && x.abs() < lane_half_y {
                        continue;
                    }
                    if x * x + y * y <= max_center_r2 {
                        out.push(TubeHolePoint {
                            x_mm: f64::from(x),
                            y_mm: f64::from(y),
                        });
                    }
                }
            }
        }
        TubeLayoutPattern::RotatedSquare45 => {
            let step = pitch * inv_sqrt2;
            let max_n = (max_center_r / step).ceil() as i32;
            for row in -max_n..=max_n {
                let y = row as f32 * step;
                if lane_half_y > 0.0 && y.abs() < lane_half_y {
                    continue;
                }
                for col in -max_n..=max_n {
                    if (row + col).rem_euclid(2) != 0 {
                        continue;
                    }
                    let x = col as f32 * step;
                    if pass_lanes >= 2 && lane_half_y > 0.0 && x.abs() < lane_half_y {
                        continue;
                    }
                    if x * x + y * y <= max_center_r2 {
                        out.push(TubeHolePoint {
                            x_mm: f64::from(x),
                            y_mm: f64::from(y),
                        });
                    }
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------------------
// 共享孔表
// ---------------------------------------------------------------------------

/// 管孔用途分类
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TubeHolePurpose {
    /// 换热管穿管孔
    TubePass,
    /// 拉杆孔（管板侧拉杆定距管紧固孔）
    TieRod,
}

/// 人工删孔留痕（孔位已从孔表中移除，仅保留追溯记录）
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct DeletedHoleRecord {
    /// 基准网格下标（与弹窗删孔序一致）
    pub base_index: usize,
    pub x_mm: f64,
    pub y_mm: f64,
}

/// 共享孔表中的单个成孔条目
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TubeHoleEntry {
    /// 稳定孔号（自 1 递增，行列扫描序，同参数跨会话稳定）
    pub hole_id: u32,
    /// 基准网格下标（与弹窗删孔/拉杆序一致）
    pub base_index: usize,
    pub x_mm: f64,
    pub y_mm: f64,
    /// 成孔直径（mm）
    pub drilled_dia_mm: f64,
    /// 孔径上偏差（mm；GB/T 151 表外规格为 0 并整表标记待核）
    pub upper_dev_mm: f64,
    pub purpose: TubeHolePurpose,
}

/// 成孔直径来源（溯源红线：无标准依据不得冒充查表值）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HoleDiaSource {
    /// GB/T 151 管板管孔直径与允差表命中
    Gb151Table,
    /// 表外规格：成孔直径按换热管外径名义值暂记，待核
    PendingCheck,
}

/// 管板共享孔表（基准网格 − 中心禁布 − 人工删孔，拉杆位单列用途）
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TubeHoleTable {
    pub pattern: TubeLayoutPattern,
    pub pitch_mm: f64,
    pub outer_limit_dia_mm: f64,
    pub tube_od_mm: f64,
    /// 分程槽道半宽（mm）
    pub lane_half_y_mm: f64,
    pub pass_partition_lanes: u32,
    /// 成孔条目（穿管孔 + 拉杆孔）
    pub entries: Vec<TubeHoleEntry>,
    /// 人工删孔留痕
    pub deleted: Vec<DeletedHoleRecord>,
    /// 穿管孔成孔直径（mm）
    pub drilled_dia_mm: f64,
    /// 穿管孔上偏差（mm）
    pub hole_upper_dev_mm: f64,
    pub hole_dia_source: HoleDiaSource,
    /// 实测最小孔桥（相邻孔边净距最小值，mm；不足 2 孔时为 f64::INFINITY）
    pub min_ligament_mm: f64,
    /// 拉杆盲孔深度（mm；0 = 通孔/未指定）
    pub tie_rod_blind_depth_mm: f64,
    /// 换热管伸出管板背面长度（mm；0 = 未指定）
    pub tube_projection_mm: f64,
}

impl TubeHoleTable {
    /// 实际成孔总数（穿管 + 拉杆；不含中心禁布与人工删孔）
    #[must_use]
    pub fn hole_count(&self) -> usize {
        self.entries.len()
    }

    /// 换热管穿管孔数（= 有效换热管数）
    #[must_use]
    pub fn tube_pass_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.purpose == TubeHolePurpose::TubePass)
            .count()
    }

    /// 拉杆孔数
    #[must_use]
    pub fn tie_rod_count(&self) -> usize {
        self.entries
            .iter()
            .filter(|e| e.purpose == TubeHolePurpose::TieRod)
            .count()
    }

    /// 穿管孔心坐标（供 3D 实体 / DXF / 下料直接消费）
    #[must_use]
    pub fn tube_pass_points(&self) -> Vec<(f64, f64)> {
        self.entries
            .iter()
            .filter(|e| e.purpose == TubeHolePurpose::TubePass)
            .map(|e| (e.x_mm, e.y_mm))
            .collect()
    }

    /// 全部成孔心坐标（穿管 + 拉杆，管板钻孔口径）
    #[must_use]
    pub fn drilled_points(&self) -> Vec<(f64, f64)> {
        self.entries.iter().map(|e| (e.x_mm, e.y_mm)).collect()
    }

    /// 成孔直径口径备注（表外规格如实标注待核，不得冒充查表值）
    #[must_use]
    pub fn hole_dia_note(&self) -> String {
        match self.hole_dia_source {
            HoleDiaSource::Gb151Table => format!(
                "管孔 Φ{:.1} (+{:.2}/0)（GB/T 151 表）",
                self.drilled_dia_mm, self.hole_upper_dev_mm
            ),
            HoleDiaSource::PendingCheck => {
                format!("管孔 Φ{:.1}（表外待核）", self.drilled_dia_mm)
            }
        }
    }

    /// 最小孔桥校核是否为负（孔心距 < 成孔直径即孔位重叠，阻断制造）
    #[must_use]
    pub fn has_negative_ligament(&self) -> bool {
        self.entries.len() >= 2 && self.min_ligament_mm < 0.0
    }
}

/// 由管板级别标签解析管束级别（TI 整支独立判定 → I 级精确核 → 其余 II 级）。
///
/// 与部件图（`hx_parts`）的历史判定分支同口径，收拢为唯一真源；
/// `tubesheet_grade_label_is_first_class` 的精确核修复历史 `contains("I级")` 误判。
#[must_use]
pub fn bundle_grade_from_label(label: &str) -> TubeBundleGrade {
    let upper = label.trim().to_ascii_uppercase();
    if matches!(upper.as_str(), "TI" | "TI级" | "TI 级") {
        TubeBundleGrade::GradeTI
    } else if crate::attachments_decoupled::tubesheet_grade_label_is_first_class(label) {
        TubeBundleGrade::GradeI
    } else {
        TubeBundleGrade::GradeII
    }
}

/// 共享孔表构建输入（由 `AttachmentKind::TubeBundle` 逐字段构造，全链路参数单源）
#[derive(Debug, Clone, PartialEq)]
pub struct TubeHoleTableSpec {
    pub bundle_kind: TubeBundleKind,
    pub pattern: TubeLayoutPattern,
    pub tube_od_mm: f64,
    pub pitch_mm: f64,
    pub outer_limit_dia_mm: f64,
    pub pass_partition_lanes: u32,
    pub u_bend_min_radius_mm: f64,
    /// 中心圆禁布直径（mm，0 = 不启用）
    pub center_exclude_dia_mm: f64,
    /// 手动删除孔位（基准网格下标）
    pub disabled_tube_indices: Vec<usize>,
    /// 拉杆孔位（基准网格下标）
    pub tie_rod_tube_indices: Vec<usize>,
    /// 拉杆盲孔深度（mm，0 = 通孔/未指定）
    pub tie_rod_blind_depth_mm: f64,
    /// 换热管外伸长度（mm，0 = 未指定）
    pub tube_projection_mm: f64,
    /// 管束级别（管孔公差查表键；默认 II 级）
    pub grade: TubeBundleGrade,
}

impl TubeHoleTableSpec {
    /// 从管束附件规格提取（孔表口径与内核布管引擎同一参数源）
    #[must_use]
    pub fn from_bundle(kind: &AttachmentKind) -> Option<Self> {
        let AttachmentKind::TubeBundle {
            bundle_kind,
            layout_pattern,
            tube_od_mm,
            pitch_mm,
            outer_limit_dia_mm,
            pass_partition_lanes,
            u_bend_min_radius_mm,
            center_exclude_dia_mm,
            disabled_tube_indices,
            tie_rod_tube_indices,
            ..
        } = kind
        else {
            return None;
        };
        Some(Self {
            bundle_kind: *bundle_kind,
            pattern: *layout_pattern,
            tube_od_mm: *tube_od_mm,
            pitch_mm: *pitch_mm,
            outer_limit_dia_mm: *outer_limit_dia_mm,
            pass_partition_lanes: *pass_partition_lanes,
            u_bend_min_radius_mm: *u_bend_min_radius_mm,
            center_exclude_dia_mm: *center_exclude_dia_mm,
            disabled_tube_indices: disabled_tube_indices.clone(),
            tie_rod_tube_indices: tie_rod_tube_indices.clone(),
            tie_rod_blind_depth_mm: 0.0,
            tube_projection_mm: 0.0,
            grade: TubeBundleGrade::GradeII,
        })
    }

    /// 并入管板端面规格（拉杆盲孔深度 / 换热管外伸）
    #[must_use]
    pub fn with_face_spec(mut self, face: &crate::tubesheet_face::TubesheetFaceSpec) -> Self {
        if face.tie_rod_blind_hole_depth_mm > 0.0 {
            self.tie_rod_blind_depth_mm = face.tie_rod_blind_hole_depth_mm;
        }
        if face.tube_projection_mm > 0.0 {
            self.tube_projection_mm = face.tube_projection_mm;
        }
        self
    }
}

/// 构建共享孔表（基准网格 − 中心禁布 − 人工删孔；U 形管按上半平面镜像成对口径展开）
///
/// U 形管口径与内核一致：先按上半平面（`y ≥ lane_half_y`）布点，再关于 `y = 0` 镜像成对，
/// 基准网格下标 = 展开后直管腿序（偶数下标为上腿，奇数下标为镜像腿），与弹窗删孔序一致。
#[must_use]
pub fn build_tube_hole_table(spec: &TubeHoleTableSpec) -> TubeHoleTable {
    let lane_half_y = pass_lane_half_width_mm(
        spec.bundle_kind,
        spec.pitch_mm,
        spec.tube_od_mm,
        spec.pass_partition_lanes,
        spec.u_bend_min_radius_mm,
    );
    let grid_spec = TubeGridSpec {
        pattern: spec.pattern,
        pitch_mm: spec.pitch_mm,
        outer_limit_dia_mm: spec.outer_limit_dia_mm,
        tube_od_mm: spec.tube_od_mm,
        lane_half_y_mm: lane_half_y,
        pass_lanes: if spec.bundle_kind == TubeBundleKind::UTube {
            1
        } else {
            spec.pass_partition_lanes
        },
    };
    let half_plane = generate_grid_points(&grid_spec);
    let base_points: Vec<TubeHolePoint> = if spec.bundle_kind == TubeBundleKind::UTube {
        let mut mirrored = Vec::with_capacity(half_plane.len() * 2);
        for pt in &half_plane {
            if pt.y_mm >= lane_half_y - 1e-3 {
                mirrored.push(*pt);
                mirrored.push(TubeHolePoint {
                    x_mm: pt.x_mm,
                    y_mm: -pt.y_mm,
                });
            }
        }
        mirrored
    } else {
        half_plane
    };

    // 成孔直径与上偏差：GB/T 151 管板管孔表精确匹配，表外按名义值暂记待核（不编造数值）
    let tol = pv_standards::find_gb151_tubesheet_hole_tolerance(spec.tube_od_mm, spec.grade);
    let (drilled_dia, upper_dev, source) = match tol {
        Some(rec) => (
            rec.tubesheet_hole_dia_mm,
            rec.tubesheet_hole_upper_tol_mm,
            HoleDiaSource::Gb151Table,
        ),
        None => (spec.tube_od_mm, 0.0, HoleDiaSource::PendingCheck),
    };

    let disabled: BTreeSet<usize> = spec.disabled_tube_indices.iter().copied().collect();
    let tie_rods: BTreeSet<usize> = spec.tie_rod_tube_indices.iter().copied().collect();
    let center_excl_r = spec.center_exclude_dia_mm * 0.5;

    let mut entries = Vec::new();
    let mut deleted = Vec::new();
    let mut hole_id = 0_u32;
    for (base_idx, pt) in base_points.iter().enumerate() {
        if center_excl_r > 0.5 && pt.x_mm.hypot(pt.y_mm) < center_excl_r {
            continue;
        }
        if disabled.contains(&base_idx) {
            deleted.push(DeletedHoleRecord {
                base_index: base_idx,
                x_mm: pt.x_mm,
                y_mm: pt.y_mm,
            });
            continue;
        }
        hole_id += 1;
        let purpose = if tie_rods.contains(&base_idx) {
            TubeHolePurpose::TieRod
        } else {
            TubeHolePurpose::TubePass
        };
        entries.push(TubeHoleEntry {
            hole_id,
            base_index: base_idx,
            x_mm: pt.x_mm,
            y_mm: pt.y_mm,
            drilled_dia_mm: drilled_dia,
            upper_dev_mm: upper_dev,
            purpose,
        });
    }

    let min_ligament_mm = min_ligament_of(&entries, spec.pitch_mm.max(1.0));

    TubeHoleTable {
        pattern: spec.pattern,
        pitch_mm: spec.pitch_mm,
        outer_limit_dia_mm: spec.outer_limit_dia_mm,
        tube_od_mm: spec.tube_od_mm,
        lane_half_y_mm: lane_half_y,
        pass_partition_lanes: spec.pass_partition_lanes,
        entries,
        deleted,
        drilled_dia_mm: drilled_dia,
        hole_upper_dev_mm: upper_dev,
        hole_dia_source: source,
        min_ligament_mm,
        tie_rod_blind_depth_mm: spec.tie_rod_blind_depth_mm,
        tube_projection_mm: spec.tube_projection_mm,
    }
}

/// 实测最小孔桥：任意两孔孔心距减两孔成孔半径之和的最小值（mm）。
///
/// 行列扫描序下用网格单元哈希取 3×3 邻域，O(n) 复杂度；不足 2 孔时返回 `f64::INFINITY`。
fn min_ligament_of(entries: &[TubeHoleEntry], pitch_mm: f64) -> f64 {
    if entries.len() < 2 {
        return f64::INFINITY;
    }
    let cell = pitch_mm.max(1.0);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (idx, e) in entries.iter().enumerate() {
        let key = (
            (e.x_mm / cell).floor() as i64,
            (e.y_mm / cell).floor() as i64,
        );
        grid.entry(key).or_default().push(idx);
    }
    let mut min_gap = f64::INFINITY;
    for (idx, e) in entries.iter().enumerate() {
        let cx = (e.x_mm / cell).floor() as i64;
        let cy = (e.y_mm / cell).floor() as i64;
        for dx in -1..=1_i64 {
            for dy in -1..=1_i64 {
                for &other in grid.get(&(cx + dx, cy + dy)).into_iter().flatten() {
                    if other <= idx {
                        continue;
                    }
                    let o = &entries[other];
                    let dist = (e.x_mm - o.x_mm).hypot(e.y_mm - o.y_mm);
                    let gap = dist - e.drilled_dia_mm * 0.5 - o.drilled_dia_mm * 0.5;
                    if gap < min_gap {
                        min_gap = gap;
                    }
                }
            }
        }
    }
    min_gap
}

// ---------------------------------------------------------------------------
// 文档级入口
// ---------------------------------------------------------------------------

impl PvDocument {
    /// 取文档首个管束附件的共享孔表（无管束返回 `None`）。
    ///
    /// 拉杆盲孔深度与换热管外伸并入首个管板端面规格（与管束编组同源）。
    #[must_use]
    pub fn first_tube_hole_table(&self) -> Option<TubeHoleTable> {
        let mut spec = self
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .flat_map(|mc| mc.attachments.iter())
            .find_map(|att| TubeHoleTableSpec::from_bundle(&att.kind))?;
        let ts_ctx = self
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .find(|mc| matches!(mc.kind, MainComponentKind::Tubesheet { .. }))
            .map(|mc| {
                (
                    self.get_hx_face(mc.id).tubesheet_face,
                    self.get_main_extra_meta(mc.id),
                )
            });
        if let Some((face, extra)) = ts_ctx {
            spec = spec.with_face_spec(&face);
            spec.grade = bundle_grade_from_label(&extra.tubesheet_grade);
        }
        Some(build_tube_hole_table(&spec))
    }
}

// ---------------------------------------------------------------------------
// 单元测试

#[cfg(test)]
mod tests;
