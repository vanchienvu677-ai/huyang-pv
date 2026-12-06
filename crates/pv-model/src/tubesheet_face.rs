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
        layout_pattern,
        tube_od_mm,
        pitch_mm,
        length_mm,
        outer_limit_dia_mm,
        center_exclude_dia_mm,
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
    // 有效换热管数 = 几何可布孔位 − 中心禁布孔位 − 手动删除孔位；≤ 0 即阻断
    let limit_r = outer_limit_dia_mm * 0.5;
    let total = count_holes_within(limit_r - tube_od_mm * 0.5, *layout_pattern, *pitch_mm);
    let excluded = if *center_exclude_dia_mm > 0.0 {
        count_holes_within(center_exclude_dia_mm * 0.5, *layout_pattern, *pitch_mm)
    } else {
        0
    };
    let effective = total
        .saturating_sub(excluded)
        .saturating_sub(disabled_tube_indices.len());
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
mod tests {
    use super::*;

    /// 合法固定管板管束样本（30° 正三角，pitch 32 / od 25，孔桥 7）
    fn legal_bundle() -> AttachmentKind {
        AttachmentKind::TubeBundle {
            bundle_kind: crate::attachments::TubeBundleKind::FixedTubesheet,
            layout_pattern: TubeLayoutPattern::Triangular30,
            tube_od_mm: 25.0,
            tube_wall_thickness_mm: 2.5,
            pitch_mm: 32.0,
            length_mm: 4000.0,
            outer_limit_dia_mm: 600.0,
            baffle_count: 8,
            baffle_cut_ratio: 0.25,
            tie_rod_count: 6,
            tie_rod_dia_mm: 12.0,
            pass_partition_lanes: 1,
            u_bend_min_radius_mm: 0.0,
            axial_start_mm: 0.0,
            center_exclude_dia_mm: 0.0,
            disabled_tube_indices: Vec::new(),
            tie_rod_tube_indices: Vec::new(),
            hx_assembly_group_id: None,
        }
    }

    #[test]
    fn legal_bundle_passes_gate() {
        assert!(tube_bundle_gate_issues(&legal_bundle()).is_empty());
    }

    #[test]
    fn negative_bridge_is_blocked() {
        let mut kind = legal_bundle();
        if let AttachmentKind::TubeBundle {
            pitch_mm,
            tube_od_mm,
            ..
        } = &mut kind
        {
            *pitch_mm = 18.0;
            *tube_od_mm = 25.0;
        }
        let issues = tube_bundle_gate_issues(&kind);
        assert!(
            issues.iter().any(|s| s.contains("孔桥为负值")),
            "孔桥为负必须阻断：{issues:?}"
        );
    }

    #[test]
    fn missing_params_are_blocked() {
        let mut kind = legal_bundle();
        if let AttachmentKind::TubeBundle { pitch_mm, .. } = &mut kind {
            *pitch_mm = 0.0;
        }
        assert!(!tube_bundle_gate_issues(&kind).is_empty());
    }

    #[test]
    fn zero_effective_tubes_are_blocked_by_tiny_limit() {
        let mut kind = legal_bundle();
        if let AttachmentKind::TubeBundle {
            outer_limit_dia_mm, ..
        } = &mut kind
        {
            // 限定圆小到容不下任何孔位（孔有效域半径 5 − od/2 12.5 为负 → 0 孔）
            *outer_limit_dia_mm = 10.0;
        }
        let issues = tube_bundle_gate_issues(&kind);
        assert!(
            issues.iter().any(|s| s.contains("有效换热管数为 0")),
            "零有效管孔必须阻断：{issues:?}"
        );
    }

    #[test]
    fn deleting_all_holes_is_blocked() {
        let mut kind = legal_bundle();
        let total = count_holes_within(
            600.0 * 0.5 - 25.0 * 0.5,
            TubeLayoutPattern::Triangular30,
            32.0,
        );
        assert!(total > 0, "限定圆 600 内必有孔位");
        if let AttachmentKind::TubeBundle {
            disabled_tube_indices,
            ..
        } = &mut kind
        {
            *disabled_tube_indices = (0..total).collect();
        }
        let issues = tube_bundle_gate_issues(&kind);
        assert!(
            issues.iter().any(|s| s.contains("有效换热管数为 0")),
            "手动删光全部孔位必须阻断：{issues:?}"
        );
    }

    #[test]
    fn non_bundle_kind_passes_gate() {
        let kind = AttachmentKind::NameplateBracket {
            axial_offset_mm: 1000.0,
            angle_deg: 120.0,
            insulation_thickness_mm: 60.0,
            plate_width_mm: 200.0,
            plate_height_mm: 140.0,
            standoff_mm: 0.0,
            axial_datum: crate::attachments::AxialDatum::HeadTangent,
        };
        assert!(tube_bundle_gate_issues(&kind).is_empty());
    }

    #[test]
    fn hole_count_is_symmetric_and_positive() {
        let total = count_holes_within(275.0, TubeLayoutPattern::Triangular30, 32.0);
        assert!(total > 0);
        // 对称性：半径加大孔数单调不减
        let bigger = count_holes_within(300.0, TubeLayoutPattern::Triangular30, 32.0);
        assert!(bigger >= total);
    }

    /// 逐点枚举参考实现（独立于 `count_holes_within` 的行内区间代数，逐孔判定圆域）
    fn brute_force_count(radius_mm: f64, layout: TubeLayoutPattern, pitch_mm: f64) -> usize {
        let (row_pitch, col_pitch) = layout_grid_pitches(layout, pitch_mm);
        let row_max = (radius_mm / row_pitch).ceil() as i64;
        let col_max = (radius_mm / col_pitch).ceil() as i64;
        let mut n = 0usize;
        for row in -row_max..=row_max {
            let y = row as f64 * row_pitch;
            for k in -col_max..=col_max {
                let x = row_stagger_offset(layout, pitch_mm, row) + k as f64 * col_pitch;
                if x * x + y * y <= radius_mm * radius_mm {
                    n += 1;
                }
            }
        }
        n
    }

    /// 区间代数与逐点枚举在四种排列 × 多组工程参数下逐一相等
    #[test]
    fn interval_algebra_matches_pointwise_enumeration() {
        const LAYOUTS: [TubeLayoutPattern; 4] = [
            TubeLayoutPattern::Triangular30,
            TubeLayoutPattern::RotatedTriangular60,
            TubeLayoutPattern::Square90,
            TubeLayoutPattern::RotatedSquare45,
        ];
        for &layout in &LAYOUTS {
            for &(radius, pitch) in &[
                (287.5_f64, 32.0_f64),
                (175.3, 25.4),
                (512.7, 32.0),
                (96.5, 25.0),
                (343.9, 48.0),
            ] {
                assert_eq!(
                    count_holes_within(radius, layout, pitch),
                    brute_force_count(radius, layout, pitch),
                    "排列 {layout:?} 半径 {radius} 管心距 {pitch} 区间代数与逐点枚举不一致"
                );
            }
        }
    }

    /// 下半圆负行号必须计入：600 管板、30° 三角、p=32、od=25 的限定圆内
    /// 修复前每行只数 1 根且漏掉全部负行号；修复后与逐点枚举一致且远大于行数
    #[test]
    fn lower_half_rows_are_counted() {
        let total = count_holes_within(287.5, TubeLayoutPattern::Triangular30, 32.0);
        // 逐点参考：正负行号全部计入
        assert_eq!(
            total,
            brute_force_count(287.5, TubeLayoutPattern::Triangular30, 32.0)
        );
        // 有效行 21 行（row ∈ [−10, 10]），每行至少 1 孔且行内远多于 1 根
        assert!(
            total > 40,
            "修复前（每行 1 根 + 漏负行号）总量不足；当前 total = {total}"
        );
        // 单行验证：中心行 w = 287.5、offset = 0，x = k·32 ∈ [−287.5, 287.5] → k ∈ [−8, 8] 共 17 根
        assert_eq!(17, (2.0 * (287.5_f64 / 32.0).floor() + 1.0) as usize);
    }

    /// 交错行（offset = p/2）行内计数独立推导：w = 286.16、p = 32 → k ∈ [−9, 8] 共 18 根
    #[test]
    fn staggered_row_offset_counting() {
        let w = (287.5_f64 * 287.5 - 32.0 * 0.866_025_4 * (32.0 * 0.866_025_4)).sqrt();
        let offset = 32.0 * 0.5;
        let k_min = ((-w - offset) / 32.0).ceil() as i64;
        let k_max = ((w - offset) / 32.0).floor() as i64;
        assert_eq!(k_min, -9);
        assert_eq!(k_max, 8);
        assert_eq!((k_max - k_min + 1) as usize, 18);
    }

    /// disabled_tube_indices 边界：删除 total−1 根仍放行，删除 total 根才阻断
    #[test]
    fn deleting_all_but_one_tube_passes_gate() {
        let mut kind = legal_bundle();
        let total = count_holes_within(
            600.0 * 0.5 - 25.0 * 0.5,
            TubeLayoutPattern::Triangular30,
            32.0,
        );
        assert!(total > 1, "限定圆 600 内至少 2 个孔位（当前 {total}）");
        if let AttachmentKind::TubeBundle {
            disabled_tube_indices,
            ..
        } = &mut kind
        {
            *disabled_tube_indices = (0..total - 1).collect();
        }
        assert!(
            tube_bundle_gate_issues(&kind).is_empty(),
            "删除 total−1 根后仍有 1 根有效管，不应阻断"
        );
    }

    #[test]
    fn hx_face_spec_roundtrip_and_empty_cleanup() {
        let mut doc = crate::presets::preset_3e_128_kettle_exchanger();
        // 空载荷写入即清理（键不落盘）
        doc.set_hx_face(7, &HxFaceSpec::default());
        assert!(!doc.meta.extra_params.contains_key("__hx_face.7"));
        // 非空载荷写入后可读回且逐字段一致
        let spec = HxFaceSpec {
            tubesheet_face: TubesheetFaceSpec {
                edge_connection: TubesheetEdgeConnection::DoubleTubesheet,
                flange_standard_key: "NB/T 47023-2012".to_string(),
                tubeside_facing: "MFM".to_string(),
                tubeside_partition_groove: true,
                tube_joint_kind: "weld_expand".to_string(),
                tube_projection_mm: 3.0,
                tubeside_clad_thk_mm: 3.0,
                shellside_neck_kind: "wn".to_string(),
                neck_height_mm: 60.0,
                neck_fillet_r_mm: 8.0,
                tie_rod_blind_hole_depth_mm: 40.0,
                shellside_clad_thk_mm: 2.0,
            },
            hx_assembly_group_id: Some("HX-A-01".to_string()),
            saddle_pair_group_id: Some("SADDLE-A".to_string()),
            saddle_role: SaddlePairRole::Fixed,
        };
        doc.set_hx_face(7, &spec);
        let loaded = doc.get_hx_face(7);
        assert_eq!(loaded, spec);
        // 旧档无该键时返回默认值
        let fresh = doc.get_hx_face(99);
        assert!(fresh.is_empty());
        assert_eq!(fresh.saddle_role, SaddlePairRole::Independent);
        // 管束节点组 ID 单独走变体字段（此处验证侧表组 ID 可独立于端面存在）
        let group_only = HxFaceSpec {
            hx_assembly_group_id: Some("HX-B-02".to_string()),
            ..HxFaceSpec::default()
        };
        assert!(!group_only.is_empty());
        doc.set_hx_face(8, &group_only);
        assert_eq!(
            doc.get_hx_face(8).hx_assembly_group_id.as_deref(),
            Some("HX-B-02")
        );
    }
}
