//! 接管净长与管材重量唯一口径回归测试（DN1000+DN100 WN 审核算例铁证）
//!
//! 审核算例（2026-12-06 法兰与接管专项审核第三节）：
//! DN1000 筒体（壁厚 10）+ DN100 PN16 WN HG/T 20592（B 系列，H=52，C=20）+
//! P=700 mm、L2=0、壁厚 6 → 净长 `Lnet = 700 - 500 - 52 = 148 mm`；
//! 管重 `ρ·π/4·(108²-96²)·0.148 ≈ 2.234 kg`。

use super::net_length::{
    NozzleNetLengthInput, flange_axial_occupancy_mm, nozzle_net_length_and_weight,
    shell_inner_intersect_mm,
};
use pv_model::MainComponentKind;

const CARBON_STEEL_DENSITY: f64 = 7850.0;

/// 审核铁证算例：DN1000 筒体 + DN100 PN16 WN B 系、P=700 → Lnet=148 mm
#[test]
fn dn1000_cylinder_dn100_wn_b_series_net_length_matches_audit() {
    let parent = MainComponentKind::Cylinder {
        inner_diameter_mm: 1000.0,
        thickness_mm: 10.0,
        length_mm: 3000.0,
    };
    let r = nozzle_net_length_and_weight(&NozzleNetLengthInput {
        parent_kind: &parent,
        axial_offset_mm: 0.0,
        fallback_parent_inner_radius_mm: 500.0,
        dn_mm: 100.0,
        wall_thickness_mm: 6.0,
        projection_mm: 700.0,
        internal_projection_mm: 0.0,
        eccentricity_mm: 0.0,
        tilt_angle_deg: 90.0,
        flange_type: Some("WN"),
        flange_total_height_h_mm: Some(52.0),
        flange_thickness_c_mm: 20.0,
        pipe_series_b: true,
        density_kg_m3: CARBON_STEEL_DENSITY,
    });
    assert!(
        (r.net_length_mm - 148.0).abs() < 0.5,
        "审核铁证：净长应为 148 mm，实得 {}",
        r.net_length_mm
    );
    // 管重：π/4·(108²-96²)/1e6 ×0.148 ×7850 ≈ 2.234 kg
    assert!(
        (r.pipe_net_weight_kg - 2.234).abs() < 0.05,
        "净长 148 mm 的管重应约 2.23 kg，实得 {}",
        r.pipe_net_weight_kg
    );
    // B 系列标准外径 108
    assert!((r.pipe_od_mm - 108.0).abs() < 0.1);
    // 扣减明细链逐项可追溯
    assert!((r.breakdown.face_plane_mm - 700.0).abs() < 1e-9);
    assert!((r.breakdown.shell_inner_intersect_mm - 500.0).abs() < 1e-6);
    assert!((r.breakdown.flange_axial_mm - 52.0).abs() < 1e-9);
}

/// 历史缺陷回归：净长不再等于外伸高度 P（700 → 148，杜绝约 52% 虚高）
#[test]
fn net_length_no_longer_equals_projection() {
    let parent = MainComponentKind::Cylinder {
        inner_diameter_mm: 1000.0,
        thickness_mm: 10.0,
        length_mm: 3000.0,
    };
    let r = nozzle_net_length_and_weight(&NozzleNetLengthInput {
        parent_kind: &parent,
        axial_offset_mm: 0.0,
        fallback_parent_inner_radius_mm: 500.0,
        dn_mm: 100.0,
        wall_thickness_mm: 6.0,
        projection_mm: 700.0,
        internal_projection_mm: 0.0,
        eccentricity_mm: 0.0,
        tilt_angle_deg: 90.0,
        flange_type: Some("WN"),
        flange_total_height_h_mm: Some(52.0),
        flange_thickness_c_mm: 20.0,
        pipe_series_b: true,
        density_kg_m3: CARBON_STEEL_DENSITY,
    });
    assert!(
        r.net_length_mm < 200.0,
        "净长必须扣除半外径与法兰总高，不得等于外伸高度 P"
    );
}

/// 内伸 L2 计入净长（L2=30 → Lnet=178）
#[test]
fn internal_projection_l2_extends_net_length() {
    let parent = MainComponentKind::Cylinder {
        inner_diameter_mm: 1000.0,
        thickness_mm: 10.0,
        length_mm: 3000.0,
    };
    let r = nozzle_net_length_and_weight(&NozzleNetLengthInput {
        parent_kind: &parent,
        axial_offset_mm: 0.0,
        fallback_parent_inner_radius_mm: 500.0,
        dn_mm: 100.0,
        wall_thickness_mm: 6.0,
        projection_mm: 700.0,
        internal_projection_mm: 30.0,
        eccentricity_mm: 0.0,
        tilt_angle_deg: 90.0,
        flange_type: Some("WN"),
        flange_total_height_h_mm: Some(52.0),
        flange_thickness_c_mm: 20.0,
        pipe_series_b: true,
        density_kg_m3: CARBON_STEEL_DENSITY,
    });
    assert!((r.net_length_mm - 178.0).abs() < 0.5);
    assert!((r.breakdown.internal_projection_mm - 30.0).abs() < 1e-9);
}

/// SO 法兰与查表缺失：按盘厚 C 扣减（保守，管端抵法兰背面，不猜值）
#[test]
fn slip_on_flange_and_missing_table_fall_back_to_thickness_c() {
    let h = flange_axial_occupancy_mm("SO", None, 20.0);
    assert!((h - 20.0).abs() < 1e-9);
    let h_wn = flange_axial_occupancy_mm("WN", Some(52.0), 20.0);
    assert!((h_wn - 52.0).abs() < 1e-9);
    // WN 缺 H 时也不猜值，回退盘厚
    let h_wn_missing = flange_axial_occupancy_mm("WN", None, 20.0);
    assert!((h_wn_missing - 20.0).abs() < 1e-9);
}

/// 切向偏心 E：内壁交点按 sqrt(R²-E²) 缩短
#[test]
fn eccentric_radial_nozzle_shortens_intersect() {
    let parent = MainComponentKind::Cylinder {
        inner_diameter_mm: 1000.0,
        thickness_mm: 10.0,
        length_mm: 3000.0,
    };
    let s_center = shell_inner_intersect_mm(&parent, 0.0, 0.0, 90.0, 500.0);
    let s_ecc = shell_inner_intersect_mm(&parent, 0.0, 150.0, 90.0, 500.0);
    assert!((s_center - 500.0).abs() < 1e-6);
    let expected = (500.0_f64 * 500.0 - 150.0 * 150.0).sqrt();
    assert!((s_ecc - expected).abs() < 1e-6);
}

/// 锥壳径向口按轴向位置的局部内半径取交点（中部 = 450）
#[test]
fn cone_shell_uses_local_inner_radius() {
    let parent = MainComponentKind::Cone {
        d1_mm: 1000.0,
        d2_mm: 800.0,
        thickness_mm: 10.0,
        length_mm: 1000.0,
    };
    let s = shell_inner_intersect_mm(&parent, 500.0, 0.0, 90.0, 400.0);
    assert!(
        (s - 450.0).abs() < 0.5,
        "锥壳中部局部半径应为 450，实得 {s}"
    );
}

/// 椭圆封头轴向口：内顶点深度 = 直边 + Di/4（偏心口按椭圆纵坐标缩短曲面段，
/// 直边段不参与弦长扣减——旧实现 `Di/4 - t/2` 与 `sqrt(R²-E²)` 均已废弃）
#[test]
fn elliptical_head_axial_nozzle_uses_inner_apex_depth() {
    let parent = MainComponentKind::EllipticalHead {
        inner_diameter_mm: 1000.0,
        thickness_mm: 10.0,
        blank_thickness_mm: 10.0,
        min_formed_thickness_mm: 8.5,
        straight_flange_mm: 25.0,
        flipped: false,
        standard: "GB/T 25198-2023".to_string(),
    };
    // 内顶点 = 直边 25 + hi 250 = 275（hi=Di/4，不再扣 t/2）
    let s = shell_inner_intersect_mm(&parent, 0.0, 0.0, 90.0, 500.0);
    assert!(
        (s - 275.0).abs() < 0.5,
        "椭圆封头内顶点深度应为 275（直边+Di/4），实得 {s}"
    );
}

/// 椭圆封头偏心口：曲面段按 hi·sqrt(1-(2E/Di)²) 缩短，直边段不扣
#[test]
fn elliptical_head_eccentric_nozzle_shortens_dome_only() {
    let parent = MainComponentKind::EllipticalHead {
        inner_diameter_mm: 1000.0,
        thickness_mm: 10.0,
        blank_thickness_mm: 10.0,
        min_formed_thickness_mm: 8.5,
        straight_flange_mm: 25.0,
        flipped: false,
        standard: "GB/T 25198-2023".to_string(),
    };
    // E=300 → k = sqrt(1-0.6²) = 0.8 → 25 + 250*0.8 = 225
    let s_center = shell_inner_intersect_mm(&parent, 0.0, 0.0, 90.0, 500.0);
    let s_ecc = shell_inner_intersect_mm(&parent, 0.0, 300.0, 90.0, 500.0);
    assert!((s_center - 275.0).abs() < 0.5);
    assert!(
        (s_ecc - 225.0).abs() < 0.5,
        "偏心口交点 = 直边 + hi·k = 25 + 200 = 225，实得 {s_ecc}"
    );
    // 弦长式旧口径（对全深 sqrt(R²-E²）或对 hi 扣 t/2）都不复现：曲面段必须
    // 精确缩短为 hi·k，直边段 25 mm 原样保留
    assert!(
        (s_ecc - 25.0 - 250.0 * 0.8).abs() < 0.5,
        "直边段保留、曲面段缩短，实得 {s_ecc}"
    );
}

/// 碟形封头轴向口：曲面净高与 pv-model 体积公式同源，禁止直代球面内半径
#[test]
fn torispherical_head_axial_nozzle_uses_dome_height_not_crown_radius() {
    let parent = MainComponentKind::SphericalDishedHead {
        head_kind: pv_model::SphericalHeadKind::Torispherical,
        inner_diameter_mm: 1000.0,
        thickness_mm: 10.0,
        crown_radius_mm: 900.0,
        knuckle_radius_mm: 100.0,
        straight_flange_mm: 25.0,
        flipped: false,
        standard: "GB/T 25198-2023".to_string(),
    };
    let s = shell_inner_intersect_mm(&parent, 0.0, 0.0, 90.0, 500.0);
    let dome_h = pv_model::spherical_head_dome_height_mm(
        pv_model::SphericalHeadKind::Torispherical,
        1000.0,
        900.0,
        100.0,
    );
    assert!(
        (s - (25.0 + dome_h)).abs() < 0.5,
        "碟形封头顶点深度 = 直边 + 曲面净高（与体积公式同源），实得 {s}"
    );
    assert!(
        s < 25.0 + 900.0,
        "顶点深度不得直代球面内半径 900（旧缺陷会放大数倍）"
    );
    assert!(dome_h < 500.0, "碟形头曲面净高应远小于球面半径");
}

/// 半球封头轴向口：曲面净高 = Di/2（与体积公式同源校验）
#[test]
fn hemispherical_head_axial_nozzle_uses_half_inner_diameter() {
    let parent = MainComponentKind::SphericalDishedHead {
        head_kind: pv_model::SphericalHeadKind::Hemispherical,
        inner_diameter_mm: 1000.0,
        thickness_mm: 10.0,
        crown_radius_mm: 500.0,
        knuckle_radius_mm: 0.0,
        straight_flange_mm: 25.0,
        flipped: false,
        standard: "GB/T 25198-2023".to_string(),
    };
    let s = shell_inner_intersect_mm(&parent, 0.0, 0.0, 90.0, 500.0);
    assert!(
        (s - 525.0).abs() < 0.5,
        "半球封头顶点深度 = 直边 25 + Di/2 500 = 525，实得 {s}"
    );
}

/// 毛坯切割余量独立字段：不混入净重（净重仅由净长决定）
#[test]
fn blank_cutting_margin_is_separate_field() {
    let parent = MainComponentKind::Cylinder {
        inner_diameter_mm: 1000.0,
        thickness_mm: 10.0,
        length_mm: 3000.0,
    };
    let r = nozzle_net_length_and_weight(&NozzleNetLengthInput {
        parent_kind: &parent,
        axial_offset_mm: 0.0,
        fallback_parent_inner_radius_mm: 500.0,
        dn_mm: 100.0,
        wall_thickness_mm: 6.0,
        projection_mm: 700.0,
        internal_projection_mm: 0.0,
        eccentricity_mm: 0.0,
        tilt_angle_deg: 90.0,
        flange_type: Some("WN"),
        flange_total_height_h_mm: Some(52.0),
        flange_thickness_c_mm: 20.0,
        pipe_series_b: true,
        density_kg_m3: CARBON_STEEL_DENSITY,
    });
    assert!(r.blank_cutting_margin_mm > 0.0);
    let expect_wt = std::f64::consts::FRAC_PI_4
        * ((108.0_f64 * 108.0 - 96.0 * 96.0) / 1.0e6)
        * (148.0 / 1000.0)
        * CARBON_STEEL_DENSITY;
    assert!((r.pipe_net_weight_kg - expect_wt).abs() < 1e-6);
}
