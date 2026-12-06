//! 换热器管板内衬/耐蚀覆层面积计算模块。
//!
//! # 根因背景（只读分析结论）
//!
//! `pv-calc` 的 `evaluate_document_lining_area_with_mode`（lib.rs 约 L243-347）遍历
//! `MainComponentKind` 时，match 的 `_ => {}` 兜底分支静默丢弃了
//! `pv_model::MainComponentKind::Tubesheet { outer_diameter_mm, thickness_mm,
//! tube_od_mm, tube_pitch_mm, hole_count }`，导致换热器管板的内衬/耐蚀覆层面积
//! 被计为 0。本模块提供纯函数接口，供后续在该分支接线时调用。
//!
//! 当前文件尚未被 lib.rs 以 `mod lining_tubesheet;` 声明，因此保持自洽：
//! 不依赖 crate 内其他模块，仅使用 std 与 serde/schemars 派生宏。
//!
//! # 计算口径
//!
//! - 毛端面面积按整圆端面计：`PI/4 * D^2`（mm^2 除以 1e6 换算为 m^2）；
//! - 单孔面积按 `(tube_od + 0.5)^2` 计，+0.5 mm 为焊缝/胀接间隙裕量；
//! - `hole_count = 0` 表示无有效穿管孔信息，保守按整圆端面不扣孔
//!   （面积略偏大，对覆层用料估算偏安全）；
//! - 孔面积合计达到或超过毛端面面积时视为异常口径，防御性不扣孔，
//!   保证结果不返负；
//! - 任一步出现非有限中间值时统一返回 0.0。

use serde::{Deserialize, Serialize};

/// 管板内衬/耐蚀覆层面积计算的输入参数。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TubesheetLiningAreaInput {
    /// 管板有效覆层/衬里直径（mm），按整圆端面计毛面积。
    pub effective_diameter_mm: f64,
    /// 衬里面数：1 = 仅管程侧单面衬；2 = 管程 + 壳程双侧衬；内部钳制到 0~2。
    pub lining_sides: u8,
    /// 换热管外径（mm）。保留字段，供后续布管校核使用。
    pub tube_od_mm: f64,
    /// 换热管孔间距（mm）。保留字段，供后续布管校核使用。
    pub tube_pitch_mm: f64,
    /// 有效穿管孔数；0 表示无有效孔信息，保守按整圆端面不扣孔。
    pub hole_count: u32,
}

/// 按整圆端面（扣孔并按面数折算）计算管板内衬/耐蚀覆层面积，单位 m^2。
///
/// - 直径非正或非有限时返回 0.0；
/// - `lining_sides` 钳制到 0~2（0 返回 0.0，大于 2 按 2 计）；
/// - 任一步出现非有限中间值返回 0.0，结果额外做非负防御。
#[must_use]
pub fn compute_tubesheet_lining_area_m2(input: &TubesheetLiningAreaInput) -> f64 {
    let diameter = input.effective_diameter_mm;
    if !diameter.is_finite() || diameter <= 0.0 {
        return 0.0;
    }
    let gross_face = std::f64::consts::PI / 4.0 * diameter * diameter / 1e6;
    if !gross_face.is_finite() || gross_face <= 0.0 {
        return 0.0;
    }

    let holes_area = if input.hole_count == 0 {
        // hole_count = 0：无有效孔信息，保守按整圆端面不扣孔（口径见模块文档）。
        0.0
    } else {
        let hole_diameter = input.tube_od_mm + 0.5;
        let single_hole = std::f64::consts::PI / 4.0 * hole_diameter * hole_diameter / 1e6;
        let single_invalid = !hole_diameter.is_finite()
            || hole_diameter <= 0.0
            || !single_hole.is_finite()
            || single_hole <= 0.0;
        if single_invalid {
            // tube_od 非法导致单孔面积无效：整体输入不可信，防御性返回 0.0。
            return 0.0;
        }
        let holes_total = single_hole * f64::from(input.hole_count);
        if !holes_total.is_finite() {
            // 任一步出现非有限值：整体结果不可信，防御性返回 0.0。
            return 0.0;
        }
        if holes_total >= gross_face {
            // 孔面积合计达到/超过毛端面：异常口径，防御性不扣孔，保证不返负。
            0.0
        } else {
            holes_total
        }
    };

    let net_face = gross_face - holes_area;
    let sides = f64::from(u32::from(input.lining_sides).min(2));
    let area = net_face * sides;
    if area.is_finite() && area > 0.0 {
        area
    } else {
        0.0
    }
}

/// 由管板外径保守扣除两侧垫片占位宽度，估算有效覆层/衬里直径（mm）。
///
/// 计算 `outer_diameter_mm - 2 * max(gasket_width_mm, 0)`，结果非负钳制；
/// 任一输入非有限时返回 0.0。便于与 `evaluate_document_lining_area` 联调映射。
#[must_use]
pub fn tubesheet_effective_diameter_mm(outer_diameter_mm: f64, gasket_width_mm: f64) -> f64 {
    if !outer_diameter_mm.is_finite() || !gasket_width_mm.is_finite() {
        return 0.0;
    }
    let gasket = gasket_width_mm.max(0.0);
    let effective = outer_diameter_mm - 2.0 * gasket;
    if effective.is_finite() && effective > 0.0 {
        effective
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f64 = 1e-9;

    fn input(diameter: f64, sides: u8) -> TubesheetLiningAreaInput {
        TubesheetLiningAreaInput {
            effective_diameter_mm: diameter,
            lining_sides: sides,
            tube_od_mm: 25.0,
            tube_pitch_mm: 32.0,
            hole_count: 0,
        }
    }

    #[test]
    fn single_side_d800_gross_area() {
        // 单侧 D=800：PI/4 * 0.8^2 ≈ 0.5026548245743669 m^2
        let area = compute_tubesheet_lining_area_m2(&input(800.0, 1));
        assert!((area - 0.502_654_824_574_366_9).abs() < EPS);
    }

    #[test]
    fn double_sides_doubles_area() {
        // 双侧衬面积翻倍：≈ 1.0053096491487338 m^2
        let area = compute_tubesheet_lining_area_m2(&input(800.0, 2));
        assert!((area - 2.0 * 0.502_654_824_574_366_9).abs() < EPS);
    }

    #[test]
    fn holes_deducted_from_gross() {
        // hole_count=100、tube_od=25：孔面积 = 100 * PI/4 * 25.5^2 / 1e6
        // ≈ 0.0510705155749191 m^2，净面积 ≈ 0.4515843089994478 m^2
        let mut data = input(800.0, 1);
        data.hole_count = 100;
        data.tube_od_mm = 25.0;
        let net = compute_tubesheet_lining_area_m2(&data);
        assert!((net - 0.451_584_308_999_447_8).abs() < EPS);
    }

    #[test]
    fn zero_hole_count_keeps_gross_conservatively() {
        // hole_count = 0 表示无有效孔信息：保守口径，按整圆端面不扣孔。
        let area = compute_tubesheet_lining_area_m2(&input(800.0, 1));
        assert!((area - 0.502_654_824_574_366_9).abs() < EPS);
    }

    #[test]
    fn oversized_holes_area_not_deducted_and_not_negative() {
        // hole_count 超大导致孔面积合计远超毛端面：防御性不扣孔，
        // 结果等于毛端面面积且不返负。
        let mut data = input(800.0, 1);
        data.hole_count = 100_000;
        let area = compute_tubesheet_lining_area_m2(&data);
        assert!((area - 0.502_654_824_574_366_9).abs() < EPS);
    }

    #[test]
    fn invalid_diameter_returns_zero() {
        // 直径 0 / 负 / NaN / 无穷大：全部返回 0.0
        assert_eq!(compute_tubesheet_lining_area_m2(&input(0.0, 1)), 0.0);
        assert_eq!(compute_tubesheet_lining_area_m2(&input(-800.0, 1)), 0.0);
        assert_eq!(compute_tubesheet_lining_area_m2(&input(f64::NAN, 1)), 0.0);
        assert_eq!(
            compute_tubesheet_lining_area_m2(&input(f64::INFINITY, 1)),
            0.0
        );
    }

    #[test]
    fn lining_sides_clamped() {
        // lining_sides = 5 钳制为 2；lining_sides = 0 返回 0.0
        let area = compute_tubesheet_lining_area_m2(&input(800.0, 5));
        assert!((area - 2.0 * 0.502_654_824_574_366_9).abs() < EPS);
        assert_eq!(compute_tubesheet_lining_area_m2(&input(800.0, 0)), 0.0);
    }

    #[test]
    fn effective_diameter_deducts_gasket_and_clamps() {
        // 800 - 2*25 = 750；负垫片宽钳为 0；过度扣除钳为 0；非有限输入返回 0。
        assert!((tubesheet_effective_diameter_mm(800.0, 25.0) - 750.0).abs() < EPS);
        assert_eq!(tubesheet_effective_diameter_mm(800.0, -5.0), 800.0);
        assert_eq!(tubesheet_effective_diameter_mm(10.0, 100.0), 0.0);
        assert_eq!(tubesheet_effective_diameter_mm(f64::NAN, 25.0), 0.0);
        assert_eq!(tubesheet_effective_diameter_mm(800.0, f64::INFINITY), 0.0);
    }

    // 端到端回归：`evaluate_document_lining_area` 对含管板构件文档的非零计重用例
    // 已落地于 `lib.rs` 的 `test_exchanger_tubesheet_lining_area_not_zero`，
    // 本模块仅保留纯函数口径测试，避免同一回归双份维护。
}
