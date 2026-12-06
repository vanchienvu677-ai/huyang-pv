//! 法兰螺栓加长与接管翻边细部计算模块
//!
//! 覆盖三类 L2 纯几何计算：① 内衬翻边螺栓加长（基础扣紧长度 + 翻边附加，
//! 按 ≤100 mm 取 5 mm 倍数、100~300 mm 查 HG/T 20613-2009 官方螺柱系列、
//! 超表 10 mm 回退的三段策略圆整）；② 接管内衬翻边细部（有效通径、
//! 通径缩减率、翻边展开外径与小通径告警）；③ 长筒体分段方案（按体系
//! 单段施工上限评估分段数与中间法兰对数）。
//!
//! 全部函数为无状态纯函数，非法/NaN 输入按 0 钳制或返回 `None`，零恐慌。

use crate::{BoltExtensionResult, LiningSystem};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 将非法（NaN/无穷）浮点钳制为 0，负值一并按 0 处理，保证输出有限非负
fn finite_nonneg(v: f64) -> f64 {
    if v.is_finite() { v.max(0.0) } else { 0.0 }
}

/// 内衬翻边螺栓长度几何输入
///
/// 基础扣紧长度（翻边衬里前的纯机械需求）
/// = 法兰 1 厚度 + 法兰 2 厚度 + 垫片厚 + 2×螺母厚 + 螺纹外露余量。
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FlangeBoltLengthInput {
    /// 配对法兰 1 厚度 C1（mm）
    pub c1_mm: f64,
    /// 配对法兰 2 厚度 C2（mm）
    pub c2_mm: f64,
    /// 垫片厚度（mm）
    pub gasket_thickness_mm: f64,
    /// 翻边衬里侧数（0/1/2，超过 2 按 2 钳制）
    pub flanged_sides: u8,
    /// 单侧翻边衬里厚度（mm）
    pub lining_thickness_mm: f64,
    /// 螺柱公称直径（mm，M12~M64 即 12~64，用于查螺母表；0 会就近回落 M12）
    pub thread_dia_mm: u32,
    /// 螺距（mm），用于推导螺纹外露余量
    pub thread_pitch_mm: f64,
    /// 螺母厚度 m（mm）；None 时查 pv-standards GB/T 6170 六角螺母表（含就近匹配）
    pub nut_thickness_mm: Option<f64>,
    /// 螺纹外露余量（mm）；None 时取 3 倍螺距（外露 2~3 扣的工艺经验值）
    pub thread_allowance_mm: Option<f64>,
}

/// 螺栓长度三段向上圆整策略：≤100 mm 取 5 mm 倍数；100~300 mm 调
/// HG/T 20613-2009 官方螺柱系列向上查表（40~280 mm 为 5 mm 档、
/// 290/300 mm 为 10 mm 跨档，区间内不会返回 None）；>300 mm 表外按 10 mm 回退。
fn round_bolt_length_three_stage(raw: f64) -> f64 {
    if !raw.is_finite() || raw <= 0.0 {
        return 0.0;
    }
    if raw <= 100.0 {
        (raw / 5.0).ceil() * 5.0
    } else if raw <= 300.0 {
        pv_standards::round_hgt20613_stud_length_mm(raw)
            .unwrap_or_else(|| (raw / 10.0).ceil() * 10.0)
    } else {
        (raw / 10.0).ceil() * 10.0
    }
}

/// 由配对法兰几何量计算内衬翻边加长螺栓长度
///
/// 基础扣紧长度 = C1+C2+垫片厚+2×螺母厚+外露余量，衬里附加 = min(侧数,2)×衬里厚，
/// 两者之和按三段策略圆整为推荐长度；非法/NaN 输入按 0 处理，输出有限非负。
#[must_use]
pub fn compute_lining_bolt_length_from_geometry(
    input: &FlangeBoltLengthInput,
) -> BoltExtensionResult {
    let c1 = finite_nonneg(input.c1_mm);
    let c2 = finite_nonneg(input.c2_mm);
    let gasket = finite_nonneg(input.gasket_thickness_mm);
    let lining = finite_nonneg(input.lining_thickness_mm);
    let pitch = finite_nonneg(input.thread_pitch_mm);
    let nut = match input.nut_thickness_mm {
        Some(t) if t.is_finite() && t >= 0.0 => t,
        _ => pv_standards::find_hex_nut_washer(input.thread_dia_mm)
            .map(|spec| spec.nut_height_m_mm)
            .unwrap_or(0.0),
    };
    let allowance = match input.thread_allowance_mm {
        Some(a) if a.is_finite() && a >= 0.0 => a,
        _ => 3.0 * pitch,
    };
    let base = c1 + c2 + gasket + 2.0 * nut + allowance;
    let lining_part = f64::from(input.flanged_sides.min(2)) * lining;
    let recommended = round_bolt_length_three_stage(base + lining_part);
    BoltExtensionResult {
        base_bolt_length_mm: base,
        added_length_mm: (recommended - base).max(0.0),
        recommended_bolt_length_mm: recommended,
    }
}

/// 接管内衬翻边细部几何输入
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleFlaringDetailInput {
    /// 接管位号（如 N1）
    pub nozzle_tag: String,
    /// 接管内径 Di（mm）
    pub inner_diameter_mm: f64,
    /// 法兰密封面外径（mm），供下游翻边坯料排板比对
    pub flange_seal_face_od_mm: f64,
    /// 法兰密封面宽度（mm）
    pub flange_seal_face_width_mm: f64,
    /// 衬里厚度 t（mm）
    pub lining_thickness_mm: f64,
    /// 翻边圆角半径 R（mm）；None 时取工艺下限 max(1.5t, 6 mm)
    pub flaring_radius_mm: Option<f64>,
}

/// 接管内衬翻边细部结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleFlaringDetail {
    /// 接管位号
    pub nozzle_tag: String,
    /// 衬里后有效通径（mm，Di - 2t）
    pub effective_bore_mm: f64,
    /// 通径缩减率（%，2t/Di×100）
    pub bore_reduction_pct: f64,
    /// 翻边展开外径（mm）
    pub flaring_expanded_od_mm: f64,
    /// 翻边圆角半径（mm）
    pub flaring_radius_mm: f64,
    /// 有效通径小于 15 mm 的施工告警（窄径翻边易起皱，需工艺专项确认）
    pub min_bore_warning: bool,
}

/// 计算接管内衬翻边细部
///
/// 几何口径：
/// - 衬里后有效通径 = Di - 2t；缩减率 = 2t / Di × 100%；
/// - 翻边展开外径按衬里自筒体内壁向外翻越法兰密封面的直段折算：
///   展开外径 = 有效通径 + 2×(衬里厚 t + 圆角 R + 密封面宽度)，
///   即每侧翻边需补足衬里厚度、圆角弧长的直段折算与密封面覆盖三段材料。
///
/// Di 或 t 非法（非有限或 ≤0）返回 None；有效通径退化为非正（衬里过厚）亦返回 None；
/// R 非法时钳制为工艺下限 max(1.5t, 6 mm)（至少 1.5 倍衬里厚且不小于 6 mm）。
#[must_use]
pub fn compute_nozzle_flaring_detail(
    input: &NozzleFlaringDetailInput,
) -> Option<NozzleFlaringDetail> {
    let di = input.inner_diameter_mm;
    if !di.is_finite() || di <= 0.0 {
        return None;
    }
    let t = input.lining_thickness_mm;
    if !t.is_finite() || t <= 0.0 {
        return None;
    }
    let width = finite_nonneg(input.flange_seal_face_width_mm);
    let radius = match input.flaring_radius_mm {
        Some(r) if r.is_finite() && r > 0.0 => r,
        _ => (1.5 * t).max(6.0),
    };
    let effective_bore = di - 2.0 * t;
    if !effective_bore.is_finite() || effective_bore <= 0.0 {
        return None;
    }
    let reduction = 2.0 * t / di * 100.0;
    let expanded = effective_bore + 2.0 * (t + radius + width);
    if !expanded.is_finite() || expanded <= 0.0 {
        return None;
    }
    Some(NozzleFlaringDetail {
        nozzle_tag: input.nozzle_tag.clone(),
        effective_bore_mm: effective_bore,
        bore_reduction_pct: reduction,
        flaring_expanded_od_mm: expanded,
        flaring_radius_mm: radius,
        min_bore_warning: effective_bore < 15.0,
    })
}

/// 长筒体内衬分段施工方案
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SegmentedLiningPlan {
    /// 衬里总长（mm，非法输入钳制为 0）
    pub total_length_mm: f64,
    /// 采用的单段最大施工长度（mm）
    pub max_segment_length_mm: f64,
    /// 分段数（非法输入为 0，表示不构成可施工方案）
    pub segment_count: u32,
    /// 是否需要增设中间连接法兰
    pub needs_intermediate_flange: bool,
    /// 需增设的中间法兰对数（分段数 - 1）
    pub added_flange_pairs: u32,
    /// 中文施工建议备注
    pub notes: Vec<String>,
}

/// 评估长筒体内衬分段方案
///
/// - 总长非法（非有限或 ≤0）或单段上限非法（非有限或 ≤0）：无法形成有效分段，
///   返回 0 段方案并在备注说明（0 段表示不可施工，区别于单段整体成型）；
/// - 总长不超过单段上限：1 段整体成型，不增设法兰；
/// - 否则分段数 = 向上取整(总长/单段上限)，中间法兰对数 = 分段数 - 1。
#[must_use]
pub fn evaluate_lining_segmentation(
    total_length_mm: f64,
    inner_diameter_mm: f64,
    max_single_segment_mm: f64,
) -> SegmentedLiningPlan {
    let total_ok = total_length_mm.is_finite() && total_length_mm > 0.0;
    let max_ok = max_single_segment_mm.is_finite() && max_single_segment_mm > 0.0;
    if !total_ok || !max_ok {
        return SegmentedLiningPlan {
            total_length_mm: finite_nonneg(total_length_mm),
            max_segment_length_mm: finite_nonneg(max_single_segment_mm),
            segment_count: 0,
            needs_intermediate_flange: false,
            added_flange_pairs: 0,
            notes: vec!["输入长度非法（非有限或非正），无法形成有效分段施工方案".to_string()],
        };
    }
    if total_length_mm <= max_single_segment_mm {
        return SegmentedLiningPlan {
            total_length_mm,
            max_segment_length_mm: max_single_segment_mm,
            segment_count: 1,
            needs_intermediate_flange: false,
            added_flange_pairs: 0,
            notes: vec!["总长在单段施工上限内，建议整体一次衬里成型，无需中间连接法兰".to_string()],
        };
    }
    let ratio = (total_length_mm / max_single_segment_mm).ceil();
    let count = if ratio >= f64::from(u32::MAX) {
        u32::MAX
    } else {
        ratio as u32
    };
    let dia_ok = inner_diameter_mm.is_finite() && inner_diameter_mm > 0.0;
    let mut notes = vec![format!(
        "总长 {:.0} mm 超过单段上限 {:.0} mm，建议分 {} 段施工",
        total_length_mm, max_single_segment_mm, count
    )];
    if dia_ok {
        notes.push(format!(
            "筒体内径约 {:.0} mm，中间法兰翻边衬里需同步覆盖密封面并逐段电火花检漏",
            inner_diameter_mm
        ));
    } else {
        notes.push("段间增设中间连接法兰，翻边衬里同步覆盖密封面并逐段电火花检漏".to_string());
    }
    notes.push("各段纵缝相互错开，段间环缝与中间法兰翻边一体成型后再整体试压".to_string());
    SegmentedLiningPlan {
        total_length_mm,
        max_segment_length_mm: max_single_segment_mm,
        segment_count: count,
        needs_intermediate_flange: true,
        added_flange_pairs: count.saturating_sub(1),
        notes,
    }
}

/// 按衬里体系返回单段最大施工长度（mm）
///
/// 数值为湖阳厂内工艺经验值（受滚塑炉行程、模压/贴衬设备幅面与吊装能力约束），
/// 非标准条文数据：
/// - PTFE 钠化板贴衬 3000；FEP 3000；PFA 模压 4000；PTFE 紧衬 4000；
/// - 滚塑聚烯烃（PO/PP/HDPE 三牌号统一）2500；
/// - 单层/双层/丁基三种橡胶 4000；玻璃鳞片胶泥 6000（原位抹涂不受板材幅面限制）；
/// - 无内衬返回 1.0e9（任何总长都不分段）。
#[must_use]
pub fn default_max_segment_length_mm(system: &LiningSystem) -> f64 {
    match system {
        LiningSystem::None => 1.0e9,
        LiningSystem::PtfeSheetBonded { .. } | LiningSystem::FepLined { .. } => 3000.0,
        LiningSystem::PfaMolded { .. } | LiningSystem::PtfeMoldedTight { .. } => 4000.0,
        LiningSystem::RotomoldedPolyolefin { .. } => 2500.0,
        LiningSystem::SingleLayerAcidRubber { .. }
        | LiningSystem::DualLayerCompositeRubber { .. }
        | LiningSystem::ButylRubberIir { .. } => 4000.0,
        LiningSystem::GlassFlakeVinylEster { .. } => 6000.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// M 系列螺栓几何输入快捷构造（螺母与外露余量均走默认推导）
    fn bolt_input(
        c1: f64,
        c2: f64,
        gasket: f64,
        sides: u8,
        lining: f64,
        dia: u32,
        pitch: f64,
    ) -> FlangeBoltLengthInput {
        FlangeBoltLengthInput {
            c1_mm: c1,
            c2_mm: c2,
            gasket_thickness_mm: gasket,
            flanged_sides: sides,
            lining_thickness_mm: lining,
            thread_dia_mm: dia,
            thread_pitch_mm: pitch,
            nut_thickness_mm: None,
            thread_allowance_mm: None,
        }
    }

    /// 接管翻边输入快捷构造（圆角走工艺下限）
    fn flaring_input(di: f64, t: f64, width: f64) -> NozzleFlaringDetailInput {
        NozzleFlaringDetailInput {
            nozzle_tag: "N1".to_string(),
            inner_diameter_mm: di,
            flange_seal_face_od_mm: di + 60.0,
            flange_seal_face_width_mm: width,
            lining_thickness_mm: t,
            flaring_radius_mm: None,
        }
    }

    #[test]
    fn m16_double_side_flanged_bolt_length() {
        // base = 18+18+3+2*14.8+6 = 74.6；raw = 74.6+2*4 = 82.6 → 5 mm 倍数向上 = 85
        let cfg = bolt_input(18.0, 18.0, 3.0, 2, 4.0, 16, 2.0);
        let r = compute_lining_bolt_length_from_geometry(&cfg);
        assert!((r.base_bolt_length_mm - 74.6).abs() < 1e-9);
        assert_eq!(r.recommended_bolt_length_mm, 85.0);
        assert!((r.added_length_mm - 10.4).abs() < 1e-9);
    }

    #[test]
    fn m24_bolt_length_hits_hgt20613_series() {
        // base = 28+28+4.5+2*21.5+9 = 112.5；raw = 120.5 → HG/T 20613 系列向上 = 125
        let cfg = bolt_input(28.0, 28.0, 4.5, 2, 4.0, 24, 3.0);
        let r = compute_lining_bolt_length_from_geometry(&cfg);
        assert!((r.base_bolt_length_mm - 112.5).abs() < 1e-9);
        assert_eq!(r.recommended_bolt_length_mm, 125.0);
        assert!((r.added_length_mm - 12.5).abs() < 1e-9);
    }

    #[test]
    fn m36_single_side_bolt_length_rounds_up() {
        // base = 34+34+4.5+2*31+12 = 146.5；raw = 146.5+4 = 150.5 → 系列向上 = 155
        let cfg = bolt_input(34.0, 34.0, 4.5, 1, 4.0, 36, 4.0);
        let r = compute_lining_bolt_length_from_geometry(&cfg);
        assert!((r.base_bolt_length_mm - 146.5).abs() < 1e-9);
        assert_eq!(r.recommended_bolt_length_mm, 155.0);
        assert!((r.added_length_mm - 8.5).abs() < 1e-9);
    }

    #[test]
    fn double_vs_single_side_diff_equals_lining_thickness() {
        // M16 几何、衬里厚 5：双侧 raw=84.6→85，单侧 raw=79.6→80，差恰为衬里厚
        let cfg_double = bolt_input(18.0, 18.0, 3.0, 2, 5.0, 16, 2.0);
        let cfg_single = bolt_input(18.0, 18.0, 3.0, 1, 5.0, 16, 2.0);
        let double = compute_lining_bolt_length_from_geometry(&cfg_double);
        let single = compute_lining_bolt_length_from_geometry(&cfg_single);
        assert_eq!(double.recommended_bolt_length_mm, 85.0);
        assert_eq!(single.recommended_bolt_length_mm, 80.0);
        let diff = double.recommended_bolt_length_mm - single.recommended_bolt_length_mm;
        assert!((diff - 5.0).abs() < 1e-9);
    }

    #[test]
    fn nozzle_flaring_normal_bore_no_warning() {
        // Di=100、t=3：有效通径 94，缩减率 6%，R 落工艺下限 6，展开外径 94+2*(3+6+12)=136
        let detail = compute_nozzle_flaring_detail(&flaring_input(100.0, 3.0, 12.0));
        assert!(detail.is_some(), "常规通径应给出翻边细部");
        if let Some(d) = detail {
            assert_eq!(d.effective_bore_mm, 94.0);
            assert!((d.bore_reduction_pct - 6.0).abs() < 1e-9);
            assert_eq!(d.flaring_radius_mm, 6.0);
            assert_eq!(d.flaring_expanded_od_mm, 136.0);
            assert!(!d.min_bore_warning);
        }
    }

    #[test]
    fn nozzle_flaring_small_bore_warning() {
        // Di=20、t=3：有效通径 14 → 触发小通径告警；展开外径 14+2*(3+6+8)=48
        let detail = compute_nozzle_flaring_detail(&flaring_input(20.0, 3.0, 8.0));
        assert!(detail.is_some(), "小通径仍应给出翻边细部");
        if let Some(d) = detail {
            assert_eq!(d.effective_bore_mm, 14.0);
            assert!((d.bore_reduction_pct - 30.0).abs() < 1e-9);
            assert!(d.min_bore_warning);
            assert_eq!(d.flaring_expanded_od_mm, 48.0);
        }
    }

    #[test]
    fn invalid_flaring_and_bolt_inputs_rejected() {
        assert!(compute_nozzle_flaring_detail(&flaring_input(0.0, 3.0, 12.0)).is_none());
        assert!(compute_nozzle_flaring_detail(&flaring_input(f64::NAN, 3.0, 12.0)).is_none());
        assert!(compute_nozzle_flaring_detail(&flaring_input(100.0, -1.0, 12.0)).is_none());
        // 全非法螺栓输入按 0 钳制：base=0、raw=0 → 推荐长度 0；侧数 9 钳制为 2
        let bad = FlangeBoltLengthInput {
            c1_mm: f64::NAN,
            c2_mm: f64::INFINITY,
            gasket_thickness_mm: -5.0,
            lining_thickness_mm: f64::NAN,
            thread_pitch_mm: f64::NAN,
            nut_thickness_mm: Some(0.0),
            thread_allowance_mm: Some(f64::NAN),
            flanged_sides: 9,
            thread_dia_mm: 16,
        };
        let r = compute_lining_bolt_length_from_geometry(&bad);
        assert_eq!(r.base_bolt_length_mm, 0.0);
        assert_eq!(r.recommended_bolt_length_mm, 0.0);
        assert_eq!(r.added_length_mm, 0.0);
    }

    #[test]
    fn segmentation_three_segments_two_flange_pairs() {
        let plan = evaluate_lining_segmentation(6000.0, 800.0, 2500.0);
        assert_eq!(plan.segment_count, 3);
        assert_eq!(plan.added_flange_pairs, 2);
        assert!(plan.needs_intermediate_flange);
        assert!((plan.max_segment_length_mm - 2500.0).abs() < 1e-9);
        assert!(!plan.notes.is_empty());
    }

    #[test]
    fn segmentation_within_limit_single_piece() {
        let plan = evaluate_lining_segmentation(2500.0, 800.0, 2500.0);
        assert_eq!(plan.segment_count, 1);
        assert_eq!(plan.added_flange_pairs, 0);
        assert!(!plan.needs_intermediate_flange);
    }

    #[test]
    fn segmentation_invalid_input_zero_segments() {
        let negative = evaluate_lining_segmentation(-100.0, 800.0, 2500.0);
        assert_eq!(negative.segment_count, 0);
        assert!(!negative.needs_intermediate_flange);
        assert!(evaluate_lining_segmentation(6000.0, 800.0, 0.0).segment_count == 0);
    }

    #[test]
    fn default_max_segment_values() {
        let ptfe = LiningSystem::PtfeSheetBonded {
            thickness_mm: 3.0,
            adhesive_type: "钠化处理+PFA 热风焊".to_string(),
            spark_voltage_kv: 15.0,
        };
        assert_eq!(default_max_segment_length_mm(&ptfe), 3000.0);
        assert_eq!(default_max_segment_length_mm(&LiningSystem::None), 1.0e9);
    }
}
