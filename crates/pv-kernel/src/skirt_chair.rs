//! 裙座地脚螺栓座（NB/T 47041-2014）的派生尺寸与钢材算量——3D 内核计重与报价 BOM 拆行扣减的单一真源。
//!
//! 此前内核与 BOM 各写一套公式：盖板宽度内核按螺栓弦距推、BOM 按螺栓直径推；BOM 又把
//! 3D 里并不存在的垫板重量连同筋板盖板一起从母裙座行扣掉，使裙座行被少算。派生尺寸的
//! 取整 / 下限 / 回退规则只在本模块实现一处，内核建模与计重、BOM 拆行都从这里取数。
//!
//! 溯源说明：筋板高度、厚度、盖板厚度取自设计输入（`SkirtChairSpec`）并做几何防退化
//! 钳位；非圈座盖板与筋板的切向间距按螺栓弦距的 0.36 倍推定（38~95 mm），这是几何占位
//! 规则而不是 NB/T 47041 的查表尺寸。
//! TODO(溯源): 待录入标准螺栓座尺寸表后以查表值替换上述占位规则。

use std::f64::consts::{PI, TAU};

use pv_model::SkirtChairSpec;

/// 地脚螺栓座的派生尺寸（mm）与钢材算量（全部螺栓座合计）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkirtChairSteel {
    /// 地脚螺栓数（防退化钳位到 4~48）
    pub bolt_count: u32,
    /// 螺栓圆半径；螺栓圆直径不大于裙座内径时回退为裙座外半径与基础环外半径的中点
    pub bolt_circle_radius_mm: f64,
    /// 筋板径向宽度（不小于 55）
    pub rib_width_mm: f64,
    /// 筋板高度（钳位 80~600）
    pub rib_height_mm: f64,
    /// 筋板厚度（钳位 8~40）
    pub rib_thickness_mm: f64,
    /// 盖板厚度（钳位 10~60）
    pub cap_thickness_mm: f64,
    /// 筋板中心到螺栓轴线的切向距离，两筋板对称布置于 ±本值
    pub rib_half_span_mm: f64,
    /// 单座盖板的切向宽度；圈座为整圈环板、单环板座无盖板时为 0
    pub cap_width_mm: f64,
    /// 是否为圈座（整圈上盖环板）
    pub is_ring_cap: bool,
    /// 双筋板钢材体积（m³）
    pub ribs_volume_m3: f64,
    /// 盖板钢材体积（m³）：圈座为整圈环板，其余为每座一块矩形盖板
    pub cap_volume_m3: f64,
    /// 筋板双面大面 + 盖板上下面涂装面积（m²）
    pub coat_area_m2: f64,
}

impl SkirtChairSteel {
    /// 筋板与盖板钢材体积合计（m³）——内核计入裙座实体、BOM 从母裙座行扣减的都是这个量
    #[must_use]
    pub fn total_volume_m3(self) -> f64 {
        self.ribs_volume_m3 + self.cap_volume_m3
    }
}

/// 钳位到 `[lo, hi]`；输入为 NaN 时取下限（`f64::clamp` 遇 NaN 会 panic，损坏文档不应拖垮建模）
fn clamp_finite(value: f64, lo: f64, hi: f64) -> f64 {
    if value.is_nan() { lo } else { value.clamp(lo, hi) }
}

/// 解析地脚螺栓座的派生尺寸并计算钢材量。
///
/// 基础环无效（外径不大于裙座外径，或厚度为 0）或无地脚螺栓时返回 `None`——
/// 与 3D 内核建模的前提条件完全一致，BOM 不得在函数返回 `None` 时拆出螺栓座行。
/// 型式为“单环板”时没有筋板与盖板：体积与涂装面积为 0，派生尺寸仍然给出（内核据此画地脚螺栓）。
#[must_use]
pub fn skirt_chair_steel(
    skirt_inner_diameter_mm: f64,
    skirt_outer_diameter_mm: f64,
    base_ring_outer_diameter_mm: f64,
    base_ring_thickness_mm: f64,
    anchor_bolt_count: u32,
    anchor_bolt_circle_mm: f64,
    chair: &SkirtChairSpec,
) -> Option<SkirtChairSteel> {
    if anchor_bolt_count == 0
        || base_ring_thickness_mm <= 0.0
        || base_ring_outer_diameter_mm <= skirt_outer_diameter_mm
    {
        return None;
    }
    let kind = chair.chair_type.trim();
    let bolt_count = anchor_bolt_count.clamp(4, 48);
    let base_ring_r = base_ring_outer_diameter_mm * 0.5;
    let skirt_r = skirt_outer_diameter_mm * 0.5;
    let rib_width_mm = (base_ring_r - skirt_r).max(55.0);
    let rib_height_mm = clamp_finite(chair.rib_height_mm, 80.0, 600.0);
    let rib_thickness_mm = clamp_finite(chair.rib_thickness_mm, 8.0, 40.0);
    let cap_thickness_mm = clamp_finite(chair.cap_thickness_mm, 10.0, 60.0);
    let bolt_circle_radius_mm = if anchor_bolt_circle_mm > skirt_inner_diameter_mm {
        anchor_bolt_circle_mm * 0.5
    } else {
        0.5 * (skirt_r + base_ring_r)
    };
    let rib_half_span_mm =
        (TAU * bolt_circle_radius_mm / f64::from(bolt_count) * 0.36).clamp(38.0, 95.0);
    let n = f64::from(bolt_count);

    let is_ring_cap = kind == "圈座";
    let has_steel = kind != "单环板";
    let ribs_volume_m3 = if has_steel {
        n * 2.0 * rib_width_mm * rib_height_mm * rib_thickness_mm / 1.0e9
    } else {
        0.0
    };
    let ribs_coat_area_m2 = if has_steel {
        n * 2.0 * 2.0 * rib_width_mm * rib_height_mm / 1.0e6
    } else {
        0.0
    };
    let (cap_width_mm, cap_volume_m3, cap_coat_area_m2) = if !has_steel {
        (0.0, 0.0, 0.0)
    } else if is_ring_cap {
        let ring_area_m2 = PI * ((base_ring_r / 1000.0).powi(2) - (skirt_r / 1000.0).powi(2));
        (0.0, ring_area_m2 * (cap_thickness_mm / 1000.0), ring_area_m2 * 2.0)
    } else {
        let cap_width_mm = rib_half_span_mm * 2.0 + rib_thickness_mm;
        let blocks_area_m2 = n * rib_width_mm * cap_width_mm / 1.0e6;
        (
            cap_width_mm,
            blocks_area_m2 * (cap_thickness_mm / 1000.0),
            blocks_area_m2 * 2.0,
        )
    };

    Some(SkirtChairSteel {
        bolt_count,
        bolt_circle_radius_mm,
        rib_width_mm,
        rib_height_mm,
        rib_thickness_mm,
        cap_thickness_mm,
        rib_half_span_mm,
        cap_width_mm,
        is_ring_cap,
        ribs_volume_m3,
        cap_volume_m3,
        coat_area_m2: ribs_coat_area_m2 + cap_coat_area_m2,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::MainComponentKind;
    use pv_model::presets::preset_y101_spray_tower;

    fn chair(chair_type: &str) -> SkirtChairSpec {
        SkirtChairSpec {
            chair_type: chair_type.to_string(),
            rib_thickness_mm: 16.0,
            rib_height_mm: 300.0,
            cap_thickness_mm: 20.0,
            ..SkirtChairSpec::default()
        }
    }

    /// 裙座内径 2000 / 壁厚 12，基础环外径 2300 / 厚 20，12 个 M36 地脚螺栓，螺栓圆 2150
    const CASE: (f64, f64, f64, f64, u32, f64) = (2000.0, 2024.0, 2300.0, 20.0, 12, 2150.0);

    #[test]
    fn ribbed_chair_matches_hand_calculation() {
        // 筋板径向宽 (2300-2024)/2=138；弦距 2π×1075/12=562.9，×0.36=202.6 → 钳位 95
        // 双筋板体积 12×2×138×300×16 = 15 897 600 mm³；盖板宽 2×95+16=206，
        // 12×138×206×20 = 6 822 720 mm³
        let s = skirt_chair_steel(CASE.0, CASE.1, CASE.2, CASE.3, CASE.4, CASE.5, &chair("加筋座"));
        assert!(s.is_some());
        if let Some(s) = s {
            assert_eq!(s.bolt_count, 12);
            assert!(!s.is_ring_cap);
            assert_eq!(s.rib_width_mm, 138.0);
            assert_eq!(s.rib_half_span_mm, 95.0);
            assert_eq!(s.cap_width_mm, 206.0);
            assert!((s.ribs_volume_m3 - 0.015_897_6).abs() < 1e-12);
            assert!((s.cap_volume_m3 - 0.006_822_72).abs() < 1e-12);
            assert!((s.total_volume_m3() - 0.022_720_32).abs() < 1e-12);
            // 涂装：筋板 12×2×2×138×300 = 1 987 200 mm²→1.9872 m²；盖板 12×138×206 = 0.682272 m²
            assert!((s.coat_area_m2 - 2.669_472).abs() < 1e-9);
        }
    }

    #[test]
    fn ring_chair_cap_is_a_full_ring() {
        let s = skirt_chair_steel(CASE.0, CASE.1, CASE.2, CASE.3, CASE.4, CASE.5, &chair("圈座"));
        assert!(s.is_some());
        if let Some(s) = s {
            assert!(s.is_ring_cap);
            assert_eq!(s.cap_width_mm, 0.0);
            let ring_area = PI * (1.15_f64.powi(2) - 1.012_f64.powi(2));
            assert!((s.cap_volume_m3 - ring_area * 0.020).abs() < 1e-12);
            assert!((s.ribs_volume_m3 - 0.015_897_6).abs() < 1e-12);
        }
    }

    #[test]
    fn single_ring_plate_has_no_chair_steel_but_keeps_bolt_geometry() {
        let s = skirt_chair_steel(CASE.0, CASE.1, CASE.2, CASE.3, CASE.4, CASE.5, &chair("单环板"));
        assert!(s.is_some());
        if let Some(s) = s {
            assert_eq!(s.total_volume_m3(), 0.0);
            assert_eq!(s.coat_area_m2, 0.0);
            assert_eq!(s.bolt_count, 12);
            assert_eq!(s.bolt_circle_radius_mm, 1075.0);
        }
    }

    #[test]
    fn invalid_input_returns_none_and_derived_dims_are_clamped() {
        assert!(skirt_chair_steel(CASE.0, CASE.1, CASE.2, CASE.3, 0, CASE.5, &chair("圈座")).is_none());
        assert!(skirt_chair_steel(CASE.0, CASE.1, 2024.0, CASE.3, CASE.4, CASE.5, &chair("圈座")).is_none());
        assert!(
            skirt_chair_steel(CASE.0, CASE.1, CASE.2, 0.0, CASE.4, CASE.5, &chair("圈座")).is_none(),
            "基础环厚度为 0 时内核不建螺栓座"
        );
        let mut odd = chair("加筋座");
        odd.rib_height_mm = 5000.0;
        odd.rib_thickness_mm = 1.0;
        odd.cap_thickness_mm = 500.0;
        let s = skirt_chair_steel(CASE.0, CASE.1, 2034.0, CASE.3, 2, 0.0, &odd);
        assert!(s.is_some());
        if let Some(s) = s {
            assert_eq!(s.bolt_count, 4, "螺栓数下限 4");
            assert_eq!(s.rib_width_mm, 55.0, "基础环外伸仅 5 mm 时筋板宽度取下限 55");
            assert_eq!(s.rib_height_mm, 600.0);
            assert_eq!(s.rib_thickness_mm, 8.0);
            assert_eq!(s.cap_thickness_mm, 60.0);
            // 螺栓圆直径不大于裙座内径：回退为裙座外半径与基础环外半径的中点
            assert_eq!(s.bolt_circle_radius_mm, 0.5 * (1012.0 + 1017.0));
            assert_eq!(s.rib_half_span_mm, 95.0, "4 个螺栓弦距很大，取上限 95");
        }
        // 小裙座 48 个螺栓：弦距很小，筋板切向距离取下限 38
        let dense = skirt_chair_steel(600.0, 612.0, 700.0, 16.0, 48, 0.0, &chair("加筋座"));
        assert!(dense.is_some());
        if let Some(d) = dense {
            assert_eq!(d.bolt_count, 48);
            assert_eq!(d.rib_half_span_mm, 38.0);
            assert_eq!(d.cap_width_mm, 2.0 * 38.0 + 16.0);
        }
    }

    #[test]
    fn nan_dimensions_do_not_panic() {
        let mut bad = chair("加筋座");
        bad.rib_height_mm = f64::NAN;
        bad.cap_thickness_mm = f64::NAN;
        let s = skirt_chair_steel(CASE.0, CASE.1, CASE.2, CASE.3, CASE.4, f64::NAN, &bad);
        assert!(s.is_some());
        if let Some(s) = s {
            assert_eq!(s.rib_height_mm, 80.0);
            assert_eq!(s.cap_thickness_mm, 10.0);
            assert!(s.total_volume_m3().is_finite());
        }
    }

    #[test]
    fn kernel_skirt_weight_includes_exactly_this_chair_steel() {
        // 同一份文档把螺栓座改成无筋板盖板的“单环板”，3D 裙座实体的体积 / 重量差
        // 必须恰好等于本函数给出的钢材量——证明内核计重调的就是这个函数
        let doc = preset_y101_spray_tower();
        let with_chair = crate::evaluate_document(&doc);
        let mut bare_doc = preset_y101_spray_tower();
        if let Some(skirt) = bare_doc
            .assemblies
            .iter_mut()
            .flat_map(|a| &mut a.main_chain)
            .find(|m| matches!(m.kind, MainComponentKind::Skirt { .. }))
            && let MainComponentKind::Skirt { chair_spec, .. } = &mut skirt.kind
        {
            chair_spec.chair_type = "单环板".to_string();
        }
        let bare = crate::evaluate_document(&bare_doc);

        let mut checked = false;
        if let Some(skirt) = doc
            .assemblies
            .iter()
            .flat_map(|a| &a.main_chain)
            .find(|m| matches!(m.kind, MainComponentKind::Skirt { .. }))
            && let MainComponentKind::Skirt {
                bottom_diameter_mm,
                thickness_mm,
                base_ring_od_mm,
                base_ring_thickness_mm,
                anchor_bolt_count,
                anchor_bolt_circle_mm,
                chair_spec,
                ..
            } = &skirt.kind
            && let (Some(p_full), Some(p_bare)) =
                (with_chair.props_by_id.get(&skirt.id), bare.props_by_id.get(&skirt.id))
        {
            checked = true;
            let steel = skirt_chair_steel(
                *bottom_diameter_mm,
                *bottom_diameter_mm + 2.0 * *thickness_mm,
                *base_ring_od_mm,
                *base_ring_thickness_mm,
                *anchor_bolt_count,
                *anchor_bolt_circle_mm,
                chair_spec,
            );
            assert!(steel.is_some_and(|s| s.total_volume_m3() > 0.0), "Y-101 预设裙座应带筋板盖板");
            let expected_vol = steel.map_or(0.0, SkirtChairSteel::total_volume_m3);
            let rho = p_bare.weight_kg / p_bare.solid_volume_m3;
            let vol_diff = p_full.solid_volume_m3 - p_bare.solid_volume_m3;
            assert!(
                (vol_diff - expected_vol).abs() < 1.0e-9 * expected_vol,
                "3D 裙座体积差 {vol_diff} 应等于螺栓座钢材量 {expected_vol}"
            );
            let weight_diff = p_full.weight_kg - p_bare.weight_kg;
            assert!(
                (weight_diff - expected_vol * rho).abs() < 1.0e-6,
                "3D 裙座重量差 {weight_diff} 应等于螺栓座钢材量 × 密度"
            );
        }
        assert!(checked, "Y-101 预设应含裙座，且场景中能取到其物理属性");
    }
}
