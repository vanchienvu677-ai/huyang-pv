use super::types::{HeadSpecRecord, HeadStandardType};

/// GB/T 25198-2023 常用标准化工公称通径系列 (40 档)
pub const HEAD_DN_LIST: [u32; 40] = [
    300, 350, 400, 450, 500, 550, 600, 650, 700, 750, 800, 850, 900, 950, 1000,
    1100, 1200, 1300, 1400, 1500, 1600, 1700, 1800, 1900, 2000, 2100, 2200, 2300,
    2400, 2500, 2600, 2700, 2800, 2900, 3000, 3200, 3400, 3600, 3800, 4000,
];

/// 依据 GB/T 25198-2023 标准规范几何公式计算 2:1 椭圆形封头 (EHA) 规格
pub fn compute_eha_spec(dn: u32) -> HeadSpecRecord {
    let di = dn as f64;
    let hi = di * 0.25;
    let h = if dn <= 2000 { 25.0 } else { 40.0 };
    let total_h = hi + h;
    let di_m = di / 1000.0;
    let h_m = h / 1000.0;
    let s_dish = 1.084 * di_m * di_m;
    let s_straight = std::f64::consts::PI * di_m * h_m;
    let area_m2 = s_dish + s_straight;
    let v_dish = (std::f64::consts::PI / 24.0) * di_m * di_m * di_m;
    let v_straight = (std::f64::consts::PI * 0.25) * di_m * di_m * h_m;
    let vol_m3 = v_dish + v_straight;
    let d0 = 1.21 * di + 2.0 * h;

    HeadSpecRecord {
        standard: "GB/T 25198-2023",
        head_type: HeadStandardType::EHA,
        dn_mm: dn,
        inner_diameter_di: di,
        inner_depth_hi: hi,
        straight_flange_h: h,
        total_depth_h: total_h,
        internal_surface_area_m2: (area_m2 * 1000.0).round() / 1000.0,
        internal_volume_m3: (vol_m3 * 10000.0).round() / 10000.0,
        blank_diameter_d0: d0.round(),
    }
}

/// 依据 GB/T 25198-2023 标准规范几何公式计算标准碟形封头 (THA: Ri=Di, r=0.1Di) 规格
pub fn compute_tha_spec(dn: u32) -> HeadSpecRecord {
    let di = dn as f64;
    let hi = (1.0 - (0.65_f64).sqrt()) * di;
    let h = if dn <= 2000 { 25.0 } else { 40.0 };
    let total_h = hi + h;
    let di_m = di / 1000.0;
    let h_m = h / 1000.0;
    let s_dish = 0.925 * di_m * di_m;
    let s_straight = std::f64::consts::PI * di_m * h_m;
    let area_m2 = s_dish + s_straight;
    let v_dish = 0.103 * di_m * di_m * di_m;
    let v_straight = (std::f64::consts::PI * 0.25) * di_m * di_m * h_m;
    let vol_m3 = v_dish + v_straight;
    let d0 = 1.18 * di + 2.0 * h;

    HeadSpecRecord {
        standard: "GB/T 25198-2023",
        head_type: HeadStandardType::THA,
        dn_mm: dn,
        inner_diameter_di: di,
        inner_depth_hi: hi,
        straight_flange_h: h,
        total_depth_h: total_h,
        internal_surface_area_m2: (area_m2 * 1000.0).round() / 1000.0,
        internal_volume_m3: (vol_m3 * 10000.0).round() / 10000.0,
        blank_diameter_d0: d0.round(),
    }
}

/// 依据 GB/T 25198-2023 计算半球形封头 (HHA: Ri=0.5Di, h=0) 规格
pub fn compute_hha_spec(dn: u32) -> HeadSpecRecord {
    let di = dn as f64;
    let hi = di * 0.5;
    let h = 0.0;
    let di_m = di / 1000.0;
    let area_m2 = (std::f64::consts::PI * 0.5) * di_m * di_m;
    let vol_m3 = (std::f64::consts::PI / 12.0) * di_m * di_m * di_m;
    let d0 = 1.414 * di;

    HeadSpecRecord {
        standard: "GB/T 25198-2023",
        head_type: HeadStandardType::HHA,
        dn_mm: dn,
        inner_diameter_di: di,
        inner_depth_hi: hi,
        straight_flange_h: h,
        total_depth_h: hi,
        internal_surface_area_m2: (area_m2 * 1000.0).round() / 1000.0,
        internal_volume_m3: (vol_m3 * 10000.0).round() / 10000.0,
        blank_diameter_d0: d0.round(),
    }
}

/// 依据 GB/T 25198-2023 计算球冠形封头 (SDH: Ri=Di, 无直边) 规格
pub fn compute_sdh_spec(dn: u32) -> HeadSpecRecord {
    let di = dn as f64;
    let hi = (1.0 - (0.75_f64).sqrt()) * di; // ~0.134 * Di
    let h = 0.0;
    let r_m = di / 2000.0;
    let hi_m = hi / 1000.0;
    let area_m2 = std::f64::consts::PI * (r_m * r_m + hi_m * hi_m);
    let vol_m3 = (std::f64::consts::PI * hi_m / 6.0) * (3.0 * r_m * r_m + hi_m * hi_m);
    let d0 = 2.0 * ((di * 0.5).powi(2) + hi * hi).sqrt();

    HeadSpecRecord {
        standard: "GB/T 25198-2023",
        head_type: HeadStandardType::SDH,
        dn_mm: dn,
        inner_diameter_di: di,
        inner_depth_hi: hi,
        straight_flange_h: h,
        total_depth_h: hi,
        internal_surface_area_m2: (area_m2 * 1000.0).round() / 1000.0,
        internal_volume_m3: (vol_m3 * 10000.0).round() / 10000.0,
        blank_diameter_d0: d0.round(),
    }
}
