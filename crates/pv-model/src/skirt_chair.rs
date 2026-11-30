//! 裙座地脚螺栓座（NB/T 47041-2014）的派生尺寸与钢材算量——3D 内核计重、报价 BOM 拆行与
//! 强度计算书筋板/盖板校核共用的单一真源。
//!
//! 位置说明：计算下沉到 L1 `pv-model`（与 `StiffeningRingSection` 的截面计算同址），因为
//! pv-kernel（L2）与 pv-calc（L2）同层禁止互依赖，而两者都需要这里的派生尺寸。
//!
//! 此前内核与 BOM 各写一套公式：盖板宽度内核按螺栓弦距推、BOM 按螺栓直径推；BOM 又把
//! 3D 里并不存在的垫板重量连同筋板盖板一起从母裙座行扣掉，使裙座行被少算。派生尺寸的
//! 取整 / 下限 / 回退规则只在本模块实现一处。
//!
//! 溯源说明：筋板高度、厚度、盖板厚度优先取设计输入（`SkirtChairSpec`）并做防退化钳位；
//! 当传入地脚螺栓规格且命中 `pv_standards::SKIRT_CHAIR_DIM_STANDARDS`（源自 `qzlsz.dat` 工程标准表，
//! M24~M90 共 12 档）时，筋板内净距 `L3`、单座盖板宽度 `D` 与垫板外宽 `L1` 直接按标准表取值；
//! 超出表范围或未指定螺栓规格时，安全回退为螺栓弦距几何推导。

use std::f64::consts::{PI, TAU};

use super::SkirtChairSpec;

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
    /// 垫板推荐外宽 L1（mm，命中标准表时非零，未命中时为 0 表示交由调用方回退）
    pub pad_width_mm: f64,
    /// 垫板厚度（mm，钳位 8~50）
    pub pad_thickness_mm: f64,
    /// 筋板间距/盖板宽度/垫板宽度是否来自 `pv_standards::SKIRT_CHAIR_DIM_STANDARDS` 标准表
    pub from_standard_table: bool,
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
    if value.is_nan() {
        lo
    } else {
        value.clamp(lo, hi)
    }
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
    skirt_chair_steel_for_bolt(
        skirt_inner_diameter_mm,
        skirt_outer_diameter_mm,
        base_ring_outer_diameter_mm,
        base_ring_thickness_mm,
        anchor_bolt_count,
        anchor_bolt_circle_mm,
        None,
        chair,
    )
}

/// 结合地脚螺栓规格（如 `"M36"`）查表解析裙座螺栓座派生尺寸并计算钢材量。
///
/// 命中 `pv_standards::SKIRT_CHAIR_DIM_STANDARDS`（`qzlsz.dat`）时，直接取标准表 `L3`（筋板内净距）、
/// `D`（单座盖板宽）与 `L1`（垫板外宽），同时防相邻螺栓座切向重叠；未命中时退回弦距几何推导。
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn skirt_chair_steel_for_bolt(
    skirt_inner_diameter_mm: f64,
    skirt_outer_diameter_mm: f64,
    base_ring_outer_diameter_mm: f64,
    base_ring_thickness_mm: f64,
    anchor_bolt_count: u32,
    anchor_bolt_circle_mm: f64,
    anchor_bolt_size: Option<&str>,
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
    let pad_thickness_mm = clamp_finite(chair.pad_thickness_mm, 8.0, 50.0);
    let bolt_circle_radius_mm = if anchor_bolt_circle_mm > skirt_inner_diameter_mm {
        anchor_bolt_circle_mm * 0.5
    } else {
        0.5 * (skirt_r + base_ring_r)
    };
    let chord_pitch_mm = TAU * bolt_circle_radius_mm / f64::from(bolt_count);
    let std_dim = anchor_bolt_size.and_then(pv_standards::find_skirt_chair_dim);
    let from_standard_table = std_dim.is_some();
    let rib_half_span_mm = if let Some(rec) = std_dim {
        let max_half = (chord_pitch_mm * 0.44).max(38.0);
        ((rec.rib_clear_span_l3_mm + rib_thickness_mm) * 0.5).clamp(38.0, max_half)
    } else {
        (chord_pitch_mm * 0.36).clamp(38.0, 95.0)
    };
    let pad_width_mm = std_dim.map_or(0.0, |rec| rec.pad_width_l1_mm);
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
        (
            0.0,
            ring_area_m2 * (cap_thickness_mm / 1000.0),
            ring_area_m2 * 2.0,
        )
    } else {
        let min_cap_w = rib_half_span_mm * 2.0 + rib_thickness_mm;
        let cap_width_mm = if let Some(rec) = std_dim {
            let max_cap = (chord_pitch_mm * 0.92).max(min_cap_w);
            rec.cap_width_d_mm.max(min_cap_w).min(max_cap)
        } else {
            min_cap_w
        };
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
        pad_width_mm,
        pad_thickness_mm,
        from_standard_table,
        is_ring_cap,
        ribs_volume_m3,
        cap_volume_m3,
        coat_area_m2: ribs_coat_area_m2 + cap_coat_area_m2,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let s = skirt_chair_steel(
            CASE.0,
            CASE.1,
            CASE.2,
            CASE.3,
            CASE.4,
            CASE.5,
            &chair("加筋座"),
        );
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
        let s = skirt_chair_steel(
            CASE.0,
            CASE.1,
            CASE.2,
            CASE.3,
            CASE.4,
            CASE.5,
            &chair("圈座"),
        );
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
        let s = skirt_chair_steel(
            CASE.0,
            CASE.1,
            CASE.2,
            CASE.3,
            CASE.4,
            CASE.5,
            &chair("单环板"),
        );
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
        assert!(
            skirt_chair_steel(CASE.0, CASE.1, CASE.2, CASE.3, 0, CASE.5, &chair("圈座")).is_none()
        );
        assert!(
            skirt_chair_steel(
                CASE.0,
                CASE.1,
                2024.0,
                CASE.3,
                CASE.4,
                CASE.5,
                &chair("圈座")
            )
            .is_none()
        );
        assert!(
            skirt_chair_steel(CASE.0, CASE.1, CASE.2, 0.0, CASE.4, CASE.5, &chair("圈座"))
                .is_none(),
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
            assert_eq!(
                s.rib_width_mm, 55.0,
                "基础环外伸仅 5 mm 时筋板宽度取下限 55"
            );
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
    fn standard_table_bolt_spec_drives_rib_span_cap_and_pad_width() {
        let s = skirt_chair_steel_for_bolt(
            CASE.0,
            CASE.1,
            CASE.2,
            CASE.3,
            CASE.4,
            CASE.5,
            Some("M36"),
            &chair("加筋座"),
        );
        assert!(s.is_some());
        if let Some(s) = s {
            assert!(s.from_standard_table);
            // M36: L3=85, δg=16 => rib_half_span = (85+16)/2 = 50.5; D=200; L1=160
            assert!((s.rib_half_span_mm - 50.5).abs() < 1e-9);
            assert!((s.cap_width_mm - 200.0).abs() < 1e-9);
            assert!((s.pad_width_mm - 160.0).abs() < 1e-9);
        }
    }
}
