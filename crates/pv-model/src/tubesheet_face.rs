//! 换热器管板端面与组关联轻耦合规格（第 2C-A 批新增，文档侧表 `__hx_face.{node_id}`）
//!
//! - [`TubesheetFaceSpec`]：管板两侧端面参数（边缘连接型式 / 管程侧密封面与分程隔板槽 /
//!   管端接头外伸与复层厚度 / 壳程侧接管颈式与拉杆盲孔），全部字段 `serde(default)`，旧档零迁移成本
//! - [`SaddlePairRole`]：卧式鞍座对角色（固定端 / 滑动端 / 独立鞍座）
//! - [`HxFaceSpec`]：`__hx_face.` 键统一挂载载荷（管板端面 + 换热器总成组 ID + 鞍座对组 ID）
//! - [`tube_bundle_gate_issues`]：换热管束制造导出阻断门禁核（孔桥为负 / 布管参数非法 /
//!   有效换热管数为 0），消费端（制造导出 / 正式 BOM / 下料）必须先过核再输出

use crate::attachments::{AttachmentKind, TubeLayoutPattern};
use crate::{NodeId, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_1_SQRT_2, SQRT_2};

// ---------------------------------------------------------------------------
// 管板端面与组关联
// ---------------------------------------------------------------------------

/// 管板与壳体/管箱的边缘连接型式（GB/T 151-2026 典型结构）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum TubesheetEdgeConnection {
    /// 管板兼作法兰（延长部分兼作法兰，默认态）
    #[default]
    FlangeIntegral,
    /// 焊接式（管板直接与筒体焊接）
    Welded,
    /// 夹持式（固定管板夹持于两法兰之间）
    Clamped,
    /// 双管板（双管板结构，用于防交叉污染工况）
    DoubleTubesheet,
}

/// 卧式鞍座对角色（NB/T 47065.1 固定端 / 滑动端成对布置）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum SaddlePairRole {
    /// 固定端（承受管线推力与轴向载荷）
    Fixed,
    /// 滑动端（长圆孔，允许热伸缩）
    Sliding,
    /// 独立鞍座（不成对管理，默认态）
    #[default]
    Independent,
}

/// 管板端面规格（管程侧 / 壳程侧分列，全字段 serde 默认，空值即不干预消费端）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct TubesheetFaceSpec {
    /// 边缘连接型式
    pub edge_connection: TubesheetEdgeConnection,
    /// 兼作法兰时的法兰标准键（如 "NB/T 47023-2012"；空串=未指定）
    pub flange_standard_key: String,
    // ---- 管程侧（管箱侧）端面 ----
    /// 管程侧密封面型式（空串=无；"FF" 全平面 / "RF" 突面 / "MFM" 凹凸面 / "TG" 榫槽面）
    pub tubeside_facing: String,
    /// 管程侧是否设分程隔板槽（多管程换热器）
    pub tubeside_partition_groove: bool,
    /// 管端接头型式键（"weld" 强度焊 / "expand" 胀接 / "weld_expand" 胀焊并用；空串=未指定）
    pub tube_joint_kind: String,
    /// 换热管伸出管板背面长度（mm，强度焊一般 2~3 mm；0=未指定）
    pub tube_projection_mm: f64,
    /// 管程侧复合层/堆焊层厚度（mm，0=无复层）
    pub tubeside_clad_thk_mm: f64,
    // ---- 壳程侧（壳体侧）端面 ----
    /// 壳程侧接管颈型式键（"socket" 平焊 / "wn" 带颈对焊 / "clamped" 夹持止口；空串=未指定）
    pub shellside_neck_kind: String,
    /// 壳程侧接管颈高度（mm，0=未指定）
    pub neck_height_mm: f64,
    /// 壳程侧接管颈角焊缝半径（mm，0=未指定）
    pub neck_fillet_r_mm: f64,
    /// 拉杆盲孔深度（mm，夹持式管板拉杆改盲孔时填写；0=未指定）
    pub tie_rod_blind_hole_depth_mm: f64,
    /// 壳程侧复合层/堆焊层厚度（mm，0=无复层）
    pub shellside_clad_thk_mm: f64,
}

impl TubesheetFaceSpec {
    /// 判断端面配置是否全为默认（未干预消费端）
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// `__hx_face.{node_id}` 键统一挂载载荷：管板端面 + 换热器组关联 ID
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(default)]
pub struct HxFaceSpec {
    /// 管板端面参数（仅管板节点填写）
    pub tubesheet_face: TubesheetFaceSpec,
    /// 换热器总成组 ID（管板 / 管束 / 管箱同组同值，驱动联动重算与整体拆装口径）
    pub hx_assembly_group_id: Option<String>,
    /// 鞍座对组 ID（同一卧式容器固定端与滑动端共用同值）
    pub saddle_pair_group_id: Option<String>,
    /// 鞍座对角色
    pub saddle_role: SaddlePairRole,
}

impl HxFaceSpec {
    /// 是否无任何有效配置（空值即从侧表清理）
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tubesheet_face.is_empty()
            && self.hx_assembly_group_id.is_none()
            && self.saddle_pair_group_id.is_none()
            && self.saddle_role == SaddlePairRole::Independent
    }
}

impl PvDocument {
    /// 读取构件的换热器端面/组关联侧表载荷（无记录返回默认值）
    #[must_use]
    pub fn get_hx_face(&self, node_id: NodeId) -> HxFaceSpec {
        self.meta
            .extra_params
            .get(&format!("__hx_face.{node_id}"))
            .and_then(|s| serde_json::from_str::<HxFaceSpec>(s).ok())
            .unwrap_or_default()
    }

    /// 写入换热器端面/组关联侧表载荷（全空时自动清理侧表键）
    pub fn set_hx_face(&mut self, node_id: NodeId, spec: &HxFaceSpec) {
        let key = format!("__hx_face.{node_id}");
        if spec.is_empty() {
            self.meta.extra_params.remove(&key);
        } else if let Ok(json) = serde_json::to_string(spec) {
            self.meta.extra_params.insert(key, json);
        }
        self.dirty = true;
    }
}

// ---------------------------------------------------------------------------
// 制造导出阻断门禁核（换热管束）
// ---------------------------------------------------------------------------

/// 按排列形式给出（行距, 行内孔距）——与 pv-kernel 布管生成器网格严格同构：
/// 30° 正三角行距 0.866p；60° 转角三角为 30° 的转置网格（圆域计数不变，同式扫描）；
/// 90° 正方行距 p、不错位；45° 转角正方行距 0.7071p、行内孔距 1.4142p、奇行错位 0.7071p。
const fn layout_grid_pitches(layout: TubeLayoutPattern, pitch_mm: f64) -> (f64, f64) {
    match layout {
        TubeLayoutPattern::Triangular30 | TubeLayoutPattern::RotatedTriangular60 => {
            (pitch_mm * 0.866_025_4, pitch_mm)
        }
        TubeLayoutPattern::Square90 => (pitch_mm, pitch_mm),
        TubeLayoutPattern::RotatedSquare45 => (pitch_mm * FRAC_1_SQRT_2, pitch_mm * SQRT_2),
    }
}

/// 交错行平移量（与布管生成器 `row.rem_euclid(2)` 同源，负行号奇偶与正行号对称一致）
fn row_stagger_offset(layout: TubeLayoutPattern, pitch_mm: f64, row: i64) -> f64 {
    let odd = row.rem_euclid(2) == 1;
    match layout {
        TubeLayoutPattern::Triangular30 | TubeLayoutPattern::RotatedTriangular60 => {
            if odd {
                pitch_mm * 0.5
            } else {
                0.0
            }
        }
        TubeLayoutPattern::Square90 => 0.0,
        TubeLayoutPattern::RotatedSquare45 => {
            if odd {
                pitch_mm * FRAC_1_SQRT_2
            } else {
                0.0
            }
        }
    }
}

/// 统计圆心距布管中心不超过 `radius_mm` 的孔位总数（行距扫描，交错行平移半距）。
///
/// 修复历史缺陷：旧实现 `row` 只从 0 单向递增，漏算下半圆全部负行号（少算近一半管子）；
/// 且行内下界误写为 `floor((w − o)/p)`（丢了负号），`offset = 0` 时恒 `k_low == k_high`
/// 每行只数出 1 根。现按布管生成器网格逐行精确枚举：行覆盖 `[−R, +R]` 全部整数行，
/// 行内孔位 `x = offset + k·col_pitch` 落在 `[−w, w]` ⇔
/// `k_min = ceil((−w − offset)/col_pitch) ≤ k ≤ k_max = floor((w − offset)/col_pitch)`。
#[must_use]
pub fn count_holes_within(radius_mm: f64, layout: TubeLayoutPattern, pitch_mm: f64) -> usize {
    if pitch_mm <= 0.0 || radius_mm < 0.0 {
        return 0;
    }
    let (row_pitch, col_pitch) = layout_grid_pitches(layout, pitch_mm);
    if row_pitch <= 0.0 || col_pitch <= 0.0 {
        return 0;
    }
    // 防御极端参数：有效行数超 10^6 视为非法输入（工程布管行数 < 10^3），避免整数枚举失控
    if radius_mm / row_pitch > 1.0e6 || radius_mm / col_pitch > 1.0e6 {
        return 0;
    }
    let r2 = radius_mm * radius_mm;
    let mut count = 0usize;
    let row_max = (radius_mm / row_pitch).ceil() as i64;
    for row in -row_max..=row_max {
        let y = row as f64 * row_pitch;
        if y * y > r2 {
            continue;
        }
        let row_half_width = (r2 - y * y).sqrt();
        let offset = row_stagger_offset(layout, pitch_mm, row);
        let k_min = ((-row_half_width - offset) / col_pitch).ceil() as i64;
        let k_max = ((row_half_width - offset) / col_pitch).floor() as i64;
        count += (k_max - k_min + 1).max(0) as usize;
    }
    count
}

/// 换热管束制造导出阻断门禁核：布管参数非法 / 孔桥为负 / 有效换热管数为 0 时
/// 返回阻断原因（非空即阻断制造导出、正式 BOM 与下料；非管束节点恒返回空）
#[must_use]
pub fn tube_bundle_gate_issues(kind: &AttachmentKind) -> Vec<String> {
    let AttachmentKind::TubeBundle {
        bundle_kind,
        layout_pattern,
        tube_od_mm,
        pitch_mm,
        length_mm,
        outer_limit_dia_mm,
        center_exclude_dia_mm,
        pass_partition_lanes,
        u_bend_min_radius_mm,
        disabled_tube_indices,
        ..
    } = kind
    else {
        return Vec::new();
    };
    let mut issues = Vec::new();
    if *tube_od_mm <= 0.0 {
        issues.push("换热管外径未配置，阻断制造导出".to_string());
    }
    if *pitch_mm <= 0.0 {
        issues.push("管心距未配置，阻断制造导出".to_string());
    }
    if *length_mm <= 0.0 {
        issues.push("换热管直管段长度未配置，阻断制造导出".to_string());
    }
    if *outer_limit_dia_mm <= 0.0 {
        issues.push("布管限定圆直径未配置，阻断制造导出".to_string());
    }
    if !issues.is_empty() {
        return issues;
    }
    // 孔桥 = 管心距 − 换热管外径（GB/T 151 最小孔桥由设计给定，负值必为输入错误）
    let bridge = pitch_mm - tube_od_mm;
    if bridge < 0.0 {
        issues.push(format!(
            "布管孔桥为负值（管心距 {pitch_mm} − 管外径 {tube_od_mm} = {bridge:.2}），阻断制造导出"
        ));
    }
    // 有效换热管数 = 几何可布孔位 − 中心禁布孔位 − 手动删除孔位；≤ 0 即阻断。
    // 孔位口径统一消费共享孔表生成器（含分程槽道避让与 U 形管镜像展开），与内核布管逐位一致
    let is_u_tube = *bundle_kind == crate::attachments::TubeBundleKind::UTube;
    let lane_half_y = crate::tube_hole_table::pass_lane_half_width_mm(
        *bundle_kind,
        *pitch_mm,
        *tube_od_mm,
        *pass_partition_lanes,
        *u_bend_min_radius_mm,
    );
    let half_points =
        crate::tube_hole_table::generate_grid_points(&crate::tube_hole_table::TubeGridSpec {
            pattern: *layout_pattern,
            pitch_mm: *pitch_mm,
            outer_limit_dia_mm: *outer_limit_dia_mm,
            tube_od_mm: *tube_od_mm,
            lane_half_y_mm: lane_half_y,
            pass_lanes: if is_u_tube { 1 } else { *pass_partition_lanes },
        });
    let base_points: Vec<crate::tube_hole_table::TubeHolePoint> = if is_u_tube {
        let mut mirrored = Vec::with_capacity(half_points.len() * 2);
        for pt in &half_points {
            if pt.y_mm >= lane_half_y - 1e-3 {
                mirrored.push(*pt);
                mirrored.push(crate::tube_hole_table::TubeHolePoint {
                    x_mm: pt.x_mm,
                    y_mm: -pt.y_mm,
                });
            }
        }
        mirrored
    } else {
        half_points
    };
    let total = base_points.len();
    let excl_r = if *center_exclude_dia_mm > 0.5 {
        center_exclude_dia_mm * 0.5
    } else {
        0.0
    };
    let disabled_set: std::collections::BTreeSet<usize> =
        disabled_tube_indices.iter().copied().collect();
    let mut excluded = 0usize;
    let mut effective = 0usize;
    for (idx, p) in base_points.iter().enumerate() {
        if excl_r > 0.0 && p.x_mm.hypot(p.y_mm) < excl_r {
            excluded += 1;
            continue;
        }
        if !disabled_set.contains(&idx) {
            effective += 1;
        }
    }
    if effective == 0 {
        issues.push(format!(
            "有效换热管数为 0（几何可布孔位 {total}，中心禁布扣除 {excluded}，手动删除 {} 根），阻断制造导出",
            disabled_tube_indices.len()
        ));
    }
    issues
}

// ---------------------------------------------------------------------------
// 单元测试
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests;
