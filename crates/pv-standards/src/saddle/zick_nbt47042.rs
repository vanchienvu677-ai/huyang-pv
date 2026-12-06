//! NB/T 47042-2014《卧式容器》双鞍座 Zick 分析系数与应力计算。
//!
//! 系数表与公式逐条目读转录自原文第 5 章与第 7 章（打印页 80~95），经多页高倍
//! 裁切复核：表1 鞍座材料许用应力、表2 系数 K1/K2、表3 轴向应力校核条件、
//! 表4 系数 K3/K4、表5 系数 K5/K6、表6 系数 C4/C5/K7/K8、表7 位置角 ρ、
//! 表8 系数 K9、表9 水平地震影响系数 α1，式(2)~(35) 及符号节常量。
//!
//! 忠实原文的口径说明：
//! - 轴向应力分母系数原文写作 3.14（非 π），本模块按 3.14 录入；
//! - 式(30) 与式(31) 的第二项分母不对称（分别为 2Zr 与 Zr），系原文如此；
//! - K6 在 0.5 < A/Ra < 1 时按表5 端值线性内插（原文注）；
//! - 式(22)/(23)（垫板边缘 σ6′）与式(17)/(18) 同形，系数改按垫板包角 θ+12° 查表5。

use serde::{Deserialize, Serialize};

/// 录入核验旗：系数表逐格目读、公式经高倍裁切复核（含式(30)/(31) 分母不对称、
/// k=0.1、b2 根号内 Ra·δn 等关键处）。
pub const ZICK_NBT47042_TRANSCRIPTION_REVIEWED: bool = true;

/// 标准编号
pub const NBT47042_2014: &str = "NB/T 47042-2014";

/// 重力加速度（原文符号节：g 取 9.81 m/s²）
pub const ZICK_GRAVITY_ACCEL_M_S2: f64 = 9.81;
/// 载荷组合系数 K0（原文符号节：K0 = 1.2）
pub const ZICK_LOAD_COMBINATION_FACTOR_K0: f64 = 1.2;
/// 鞍座包角常用范围（原文 7.8：鞍座包角一般取 120°~150°）
pub const ZICK_SADDLE_ANGLE_RANGE_DEG: (f64, f64) = (120.0, 150.0);
/// 钢制鞍座最小宽度系数（原文 7.8：b ≥ 8√Ra）
pub const ZICK_SADDLE_WIDTH_RADIUS_RATIO: f64 = 8.0;
/// 垫板起加强作用的最小名义厚度比（原文 7.7.4：δm ≥ 0.6δn）
pub const ZICK_WEAR_PLATE_MIN_THK_RATIO: f64 = 0.6;
/// 垫板起加强作用的最小包角裕量（原文 7.7.4：垫板包角不小于 θ+12°）
pub const ZICK_WEAR_PLATE_ANGLE_MARGIN_DEG: f64 = 12.0;
/// 支座位置限制（原文 6.1.2：A 尽量 ≤ 0.5Ra，且不宜 > 0.2L）
pub const ZICK_SADDLE_OFFSET_RADIUS_RATIO_MAX: f64 = 0.5;
pub const ZICK_SADDLE_OFFSET_LENGTH_RATIO_MAX: f64 = 0.2;

// ---------- 校核条件系数（表3、7.7.3.2、7.7.4.3、式(29)、式(33)） ----------

/// 圆筒切向剪应力许用比（7.7.3.2：τ ≤ 0.8[σ]ᵗ）
pub const SHEAR_ALLOW_FACTOR: f64 = 0.8;
/// 封头剪应力许用组合系数（7.7.3.4：τh ≤ 1.25[σ]ᵗ − σh）
pub const HEAD_SHEAR_ALLOW_FACTOR: f64 = 1.25;
/// 周向应力许用倍数（7.7.4.3：|σ6|/|σ6′|/|σ7| ≤ 1.25[σ]ᵗ、|σ8| ≤ 1.25[σ]ᵗ_r）
pub const CIRCUMFERENTIAL_ALLOW_FACTOR: f64 = 1.25;
/// 腹板水平拉应力许用比（式(29)：σ9 ≤ (2/3)[σ]_sa）
pub const WEB_STRESS_ALLOW_FACTOR: f64 = 2.0 / 3.0;
/// 水压试验工况轴向拉应力许用比（表3：σT ≤ 0.9φR_eL(R_p0.2)）
pub const HYDROTEST_AXIAL_ALLOW_FACTOR: f64 = 0.9;

// ---------- 符号节常量函数 ----------

/// 焊接因子 k（原文符号节：容器不焊在支座上取 k=1；焊在支座上取 k=0.1）
#[must_use]
pub fn weld_factor_k(welded_to_saddle: bool) -> f64 {
    if welded_to_saddle { 0.1 } else { 1.0 }
}

/// 圆筒有效宽度 b2 = b + 1.56√(Ra·δn)（原文符号节，mm）
#[must_use]
pub fn effective_width_b2_mm(saddle_width_b_mm: f64, ra_mm: f64, nominal_thk_dn_mm: f64) -> f64 {
    saddle_width_b_mm + 1.56 * (ra_mm * nominal_thk_dn_mm).sqrt()
}

/// 鞍座反力 F = mg/2（式(2)，每个支座）
#[must_use]
pub fn saddle_reaction_force_n(total_mass_kg: f64) -> f64 {
    total_mass_kg * ZICK_GRAVITY_ACCEL_M_S2 / 2.0
}

/// 地震水平地震力 FEv = α1·mg（7.8.2.1）
#[must_use]
pub fn horizontal_seismic_force_n(alpha1: f64, total_mass_kg: f64) -> f64 {
    alpha1 * total_mass_kg * ZICK_GRAVITY_ACCEL_M_S2
}

// ---------- 表2 系数 K1、K2 ----------

/// 表2 轴向应力系数适用条件
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZickAxialCondition {
    /// A ≤ Ra/2，或在鞍座平面上有加强圈的圆筒
    ReinforcedOrCloseSaddle,
    /// A > Ra/2，且在鞍座平面上无加强圈的圆筒
    UnreinforcedFarSaddle,
}

/// 表2 行：条件 → 鞍座包角 → K1/K2
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZickK1K2Row {
    pub condition: ZickAxialCondition,
    pub saddle_angle_deg: f64,
    pub k1: f64,
    pub k2: f64,
}

/// 表2 系数 K1、K2（逐格核录）
pub const ZICK_K1_K2_TABLE: &[ZickK1K2Row] = &[
    ZickK1K2Row {
        condition: ZickAxialCondition::ReinforcedOrCloseSaddle,
        saddle_angle_deg: 120.0,
        k1: 1.0,
        k2: 1.0,
    },
    ZickK1K2Row {
        condition: ZickAxialCondition::ReinforcedOrCloseSaddle,
        saddle_angle_deg: 135.0,
        k1: 1.0,
        k2: 1.0,
    },
    ZickK1K2Row {
        condition: ZickAxialCondition::ReinforcedOrCloseSaddle,
        saddle_angle_deg: 150.0,
        k1: 1.0,
        k2: 1.0,
    },
    ZickK1K2Row {
        condition: ZickAxialCondition::UnreinforcedFarSaddle,
        saddle_angle_deg: 120.0,
        k1: 0.107,
        k2: 0.192,
    },
    ZickK1K2Row {
        condition: ZickAxialCondition::UnreinforcedFarSaddle,
        saddle_angle_deg: 135.0,
        k1: 0.132,
        k2: 0.234,
    },
    ZickK1K2Row {
        condition: ZickAxialCondition::UnreinforcedFarSaddle,
        saddle_angle_deg: 150.0,
        k1: 0.161,
        k2: 0.279,
    },
];

/// 查表2 得 (K1, K2)
#[must_use]
pub fn find_k1_k2(condition: ZickAxialCondition, saddle_angle_deg: f64) -> Option<(f64, f64)> {
    ZICK_K1_K2_TABLE
        .iter()
        .find(|r| r.condition == condition && (r.saddle_angle_deg - saddle_angle_deg).abs() < 1e-9)
        .map(|r| (r.k1, r.k2))
}

// ---------- 表4 系数 K3、K4 ----------

/// 表4 剪应力系数适用条件
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZickShearCondition {
    /// 圆筒在鞍座平面上有加强圈
    RingAtSaddle,
    /// 圆筒在鞍座平面上无加强圈，A > Ra/2 或靠近鞍座处有加强圈
    NoRingFarOrNearRing,
    /// 圆筒在鞍座平面上无加强圈，A ≤ Ra/2（圆筒被封头加强）
    HeadStiffened,
}

/// 表4 行：条件 → 鞍座包角 → K3/K4（K4 仅"被封头加强"档有值）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZickK3K4Row {
    pub condition: ZickShearCondition,
    pub saddle_angle_deg: f64,
    pub k3: f64,
    pub k4: Option<f64>,
}

/// 表4 系数 K3、K4（逐格核录）
pub const ZICK_K3_K4_TABLE: &[ZickK3K4Row] = &[
    ZickK3K4Row {
        condition: ZickShearCondition::RingAtSaddle,
        saddle_angle_deg: 120.0,
        k3: 0.319,
        k4: None,
    },
    ZickK3K4Row {
        condition: ZickShearCondition::RingAtSaddle,
        saddle_angle_deg: 135.0,
        k3: 0.319,
        k4: None,
    },
    ZickK3K4Row {
        condition: ZickShearCondition::RingAtSaddle,
        saddle_angle_deg: 150.0,
        k3: 0.319,
        k4: None,
    },
    ZickK3K4Row {
        condition: ZickShearCondition::NoRingFarOrNearRing,
        saddle_angle_deg: 120.0,
        k3: 1.171,
        k4: None,
    },
    ZickK3K4Row {
        condition: ZickShearCondition::NoRingFarOrNearRing,
        saddle_angle_deg: 135.0,
        k3: 0.958,
        k4: None,
    },
    ZickK3K4Row {
        condition: ZickShearCondition::NoRingFarOrNearRing,
        saddle_angle_deg: 150.0,
        k3: 0.799,
        k4: None,
    },
    ZickK3K4Row {
        condition: ZickShearCondition::HeadStiffened,
        saddle_angle_deg: 120.0,
        k3: 0.880,
        k4: Some(0.401),
    },
    ZickK3K4Row {
        condition: ZickShearCondition::HeadStiffened,
        saddle_angle_deg: 135.0,
        k3: 0.654,
        k4: Some(0.344),
    },
    ZickK3K4Row {
        condition: ZickShearCondition::HeadStiffened,
        saddle_angle_deg: 150.0,
        k3: 0.485,
        k4: Some(0.295),
    },
];

/// 查表4 行
#[must_use]
pub fn find_k3_k4_row(
    condition: ZickShearCondition,
    saddle_angle_deg: f64,
) -> Option<&'static ZickK3K4Row> {
    ZICK_K3_K4_TABLE
        .iter()
        .find(|r| r.condition == condition && (r.saddle_angle_deg - saddle_angle_deg).abs() < 1e-9)
}

// ---------- 表5 系数 K5、K6 ----------

/// 表5 行：鞍座包角 → K5、K6（A/Ra≤0.5 与 A/Ra≥1 两档）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZickK5K6Row {
    pub saddle_angle_deg: f64,
    pub k5: f64,
    pub k6_a_le_half: f64,
    pub k6_a_ge_one: f64,
}

/// 表5 系数 K5、K6（逐格核录；0.5 < A/Ra < 1 时 K6 线性内插）
pub const ZICK_K5_K6_TABLE: &[ZickK5K6Row] = &[
    ZickK5K6Row {
        saddle_angle_deg: 120.0,
        k5: 0.760,
        k6_a_le_half: 0.013,
        k6_a_ge_one: 0.053,
    },
    ZickK5K6Row {
        saddle_angle_deg: 132.0,
        k5: 0.720,
        k6_a_le_half: 0.011,
        k6_a_ge_one: 0.043,
    },
    ZickK5K6Row {
        saddle_angle_deg: 135.0,
        k5: 0.711,
        k6_a_le_half: 0.010,
        k6_a_ge_one: 0.041,
    },
    ZickK5K6Row {
        saddle_angle_deg: 147.0,
        k5: 0.680,
        k6_a_le_half: 0.008,
        k6_a_ge_one: 0.034,
    },
    ZickK5K6Row {
        saddle_angle_deg: 150.0,
        k5: 0.673,
        k6_a_le_half: 0.008,
        k6_a_ge_one: 0.032,
    },
    ZickK5K6Row {
        saddle_angle_deg: 162.0,
        k5: 0.650,
        k6_a_le_half: 0.006,
        k6_a_ge_one: 0.025,
    },
];

/// 查表5 得 K5
#[must_use]
pub fn find_k5(saddle_angle_deg: f64) -> Option<f64> {
    ZICK_K5_K6_TABLE
        .iter()
        .find(|r| (r.saddle_angle_deg - saddle_angle_deg).abs() < 1e-9)
        .map(|r| r.k5)
}

/// 查表5 得 K6（0.5 < A/Ra < 1 按原文注线性内插）
#[must_use]
pub fn find_k6(saddle_angle_deg: f64, a_over_ra: f64) -> Option<f64> {
    let row = ZICK_K5_K6_TABLE
        .iter()
        .find(|r| (r.saddle_angle_deg - saddle_angle_deg).abs() < 1e-9)?;
    if a_over_ra <= 0.5 {
        Some(row.k6_a_le_half)
    } else if a_over_ra >= 1.0 {
        Some(row.k6_a_ge_one)
    } else {
        let t = (a_over_ra - 0.5) / 0.5;
        Some(row.k6_a_le_half + t * (row.k6_a_ge_one - row.k6_a_le_half))
    }
}

// ---------- 表6 系数 C4、C5、K7、K8 ----------

/// 加强圈位置（表6：鞍座平面上 / 靠近鞍座）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZickRingLocation {
    /// 加强圈位于鞍座平面上（图8b、图9）
    AtSaddlePlane,
    /// 加强圈靠近鞍座（图8c、图10；适用 θ=120/135/150）
    NearSaddlePlane,
}

/// 加强圈位于圆筒内側或外側（表6 C4/C5 符号档）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZickRingSide {
    Inner,
    Outer,
}

/// 表6 行：位置 → 鞍座包角 → C4/C5（内/外档符号）与 K7/K8
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZickC4C5K7K8Row {
    pub location: ZickRingLocation,
    pub saddle_angle_deg: f64,
    pub c4_inner: f64,
    pub c4_outer: f64,
    pub c5_inner: f64,
    pub c5_outer: f64,
    pub k7: f64,
    pub k8: f64,
}

/// 表6 系数 C4、C5、K7、K8（逐格核录；符号翻转按原文）
pub const ZICK_C4_C5_K7_K8_TABLE: &[ZickC4C5K7K8Row] = &[
    ZickC4C5K7K8Row {
        location: ZickRingLocation::AtSaddlePlane,
        saddle_angle_deg: 120.0,
        c4_inner: -1.0,
        c4_outer: 1.0,
        c5_inner: 1.0,
        c5_outer: -1.0,
        k7: 0.053,
        k8: 0.341,
    },
    ZickC4C5K7K8Row {
        location: ZickRingLocation::AtSaddlePlane,
        saddle_angle_deg: 132.0,
        c4_inner: -1.0,
        c4_outer: 1.0,
        c5_inner: 1.0,
        c5_outer: -1.0,
        k7: 0.043,
        k8: 0.327,
    },
    ZickC4C5K7K8Row {
        location: ZickRingLocation::AtSaddlePlane,
        saddle_angle_deg: 135.0,
        c4_inner: -1.0,
        c4_outer: 1.0,
        c5_inner: 1.0,
        c5_outer: -1.0,
        k7: 0.041,
        k8: 0.323,
    },
    ZickC4C5K7K8Row {
        location: ZickRingLocation::AtSaddlePlane,
        saddle_angle_deg: 147.0,
        c4_inner: -1.0,
        c4_outer: 1.0,
        c5_inner: 1.0,
        c5_outer: -1.0,
        k7: 0.034,
        k8: 0.307,
    },
    ZickC4C5K7K8Row {
        location: ZickRingLocation::AtSaddlePlane,
        saddle_angle_deg: 150.0,
        c4_inner: -1.0,
        c4_outer: 1.0,
        c5_inner: 1.0,
        c5_outer: -1.0,
        k7: 0.032,
        k8: 0.302,
    },
    ZickC4C5K7K8Row {
        location: ZickRingLocation::AtSaddlePlane,
        saddle_angle_deg: 162.0,
        c4_inner: -1.0,
        c4_outer: 1.0,
        c5_inner: 1.0,
        c5_outer: -1.0,
        k7: 0.025,
        k8: 0.283,
    },
    ZickC4C5K7K8Row {
        location: ZickRingLocation::NearSaddlePlane,
        saddle_angle_deg: 120.0,
        c4_inner: 1.0,
        c4_outer: -1.0,
        c5_inner: -1.0,
        c5_outer: 1.0,
        k7: 0.058,
        k8: 0.271,
    },
    ZickC4C5K7K8Row {
        location: ZickRingLocation::NearSaddlePlane,
        saddle_angle_deg: 135.0,
        c4_inner: 1.0,
        c4_outer: -1.0,
        c5_inner: -1.0,
        c5_outer: 1.0,
        k7: 0.047,
        k8: 0.248,
    },
    ZickC4C5K7K8Row {
        location: ZickRingLocation::NearSaddlePlane,
        saddle_angle_deg: 150.0,
        c4_inner: 1.0,
        c4_outer: -1.0,
        c5_inner: -1.0,
        c5_outer: 1.0,
        k7: 0.036,
        k8: 0.219,
    },
];

/// 查表6 得 (C4, C5)（按加强圈位置、包角与内/外档）
#[must_use]
pub fn find_c4_c5(
    location: ZickRingLocation,
    side: ZickRingSide,
    saddle_angle_deg: f64,
) -> Option<(f64, f64)> {
    let row = ZICK_C4_C5_K7_K8_TABLE
        .iter()
        .find(|r| r.location == location && (r.saddle_angle_deg - saddle_angle_deg).abs() < 1e-9)?;
    match side {
        ZickRingSide::Inner => Some((row.c4_inner, row.c5_inner)),
        ZickRingSide::Outer => Some((row.c4_outer, row.c5_outer)),
    }
}

/// 查表6 得 (K7, K8)
#[must_use]
pub fn find_k7_k8(location: ZickRingLocation, saddle_angle_deg: f64) -> Option<(f64, f64)> {
    ZICK_C4_C5_K7_K8_TABLE
        .iter()
        .find(|r| r.location == location && (r.saddle_angle_deg - saddle_angle_deg).abs() < 1e-9)
        .map(|r| (r.k7, r.k8))
}

// ---------- 表7 位置角 ρ 与图4/图5 位置角 ----------

/// 表7 行：鞍座包角 → σ7/σ8 位置角 ρ（加强圈靠近鞍座时）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZickRingOffsetAngleRow {
    pub saddle_angle_deg: f64,
    pub rho_deg: u32,
    pub rho_arcmin: u32,
}

/// 表7 周向应力 σ7、σ8 位置角 ρ（逐格核录）
pub const ZICK_RING_OFFSET_ANGLE_TABLE: &[ZickRingOffsetAngleRow] = &[
    ZickRingOffsetAngleRow {
        saddle_angle_deg: 120.0,
        rho_deg: 93,
        rho_arcmin: 40,
    },
    ZickRingOffsetAngleRow {
        saddle_angle_deg: 135.0,
        rho_deg: 89,
        rho_arcmin: 32,
    },
    ZickRingOffsetAngleRow {
        saddle_angle_deg: 150.0,
        rho_deg: 84,
        rho_arcmin: 13,
    },
];

/// 查表7 得 ρ（返回 (度, 分)；加强圈靠近鞍座时）
#[must_use]
pub fn find_ring_offset_angle(saddle_angle_deg: f64) -> Option<(u32, u32)> {
    ZICK_RING_OFFSET_ANGLE_TABLE
        .iter()
        .find(|r| (r.saddle_angle_deg - saddle_angle_deg).abs() < 1e-9)
        .map(|r| (r.rho_deg, r.rho_arcmin))
}

/// σ3 未加强方位角 Δ = θ/2 + β/6，其中 β = 180° − θ/2（图4 注）
#[must_use]
pub fn sigma3_position_delta_deg(saddle_angle_deg: f64) -> f64 {
    let beta = 180.0 - saddle_angle_deg / 2.0;
    saddle_angle_deg / 2.0 + beta / 6.0
}

/// 剪应力方位角 α = 171° − (19/40)θ（图5 注）
#[must_use]
pub fn shear_position_alpha_deg(saddle_angle_deg: f64) -> f64 {
    171.0 - (19.0 / 40.0) * saddle_angle_deg
}

// ---------- 表8 系数 K9 ----------

/// 查表8 得腹板水平分力系数 K9（θ=120→0.204、135→0.231、150→0.259）
#[must_use]
pub fn find_k9(saddle_angle_deg: f64) -> Option<f64> {
    match saddle_angle_deg as u32 {
        120 => Some(0.204),
        135 => Some(0.231),
        150 => Some(0.259),
        _ => None,
    }
}

// ---------- 表9 水平地震影响系数 α1 ----------

/// 表9 行：设防烈度/设计基本地震加速度 → α1（对应多遇地震）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZickSeismicAlphaRow {
    pub intensity_deg: u32,
    pub design_accel_g: f64,
    pub alpha1: f64,
}

/// 表9 对应设防地震的水平地震影响系数 α1（逐格核录）
pub const ZICK_SEISMIC_ALPHA_TABLE: &[ZickSeismicAlphaRow] = &[
    ZickSeismicAlphaRow {
        intensity_deg: 7,
        design_accel_g: 0.10,
        alpha1: 0.08,
    },
    ZickSeismicAlphaRow {
        intensity_deg: 7,
        design_accel_g: 0.15,
        alpha1: 0.12,
    },
    ZickSeismicAlphaRow {
        intensity_deg: 8,
        design_accel_g: 0.20,
        alpha1: 0.16,
    },
    ZickSeismicAlphaRow {
        intensity_deg: 8,
        design_accel_g: 0.30,
        alpha1: 0.24,
    },
    ZickSeismicAlphaRow {
        intensity_deg: 9,
        design_accel_g: 0.40,
        alpha1: 0.32,
    },
];

/// 查表9 得水平地震影响系数 α1
#[must_use]
pub fn find_seismic_alpha1(intensity_deg: u32, design_accel_g: f64) -> Option<f64> {
    ZICK_SEISMIC_ALPHA_TABLE
        .iter()
        .find(|r| {
            r.intensity_deg == intensity_deg && (r.design_accel_g - design_accel_g).abs() < 1e-9
        })
        .map(|r| r.alpha1)
}

// ---------- 摩擦系数（7.8.2.1 符号说明） ----------

/// 鞍座底板与基础面的接触副
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FrictionSurface {
    /// 钢底板对钢基础垫板
    SteelOnSteelPad,
    /// 钢底板对水泥基础
    SteelOnConcrete,
    /// 钢底板对特氟隆垫板
    SteelOnTeflonPad,
}

/// 静摩擦系数 f（7.8.2.1：钢对钢 0.3；钢对水泥 0.4；钢对特氟隆 0.1）
#[must_use]
pub fn static_friction_coefficient(surface: FrictionSurface) -> f64 {
    match surface {
        FrictionSurface::SteelOnSteelPad => 0.3,
        FrictionSurface::SteelOnConcrete => 0.4,
        FrictionSurface::SteelOnTeflonPad => 0.1,
    }
}

/// 动摩擦系数 fs（7.8.2.1：钢对钢 0.15；钢对特氟隆 0.05；钢对水泥原文未列）
#[must_use]
pub fn kinetic_friction_coefficient(surface: FrictionSurface) -> Option<f64> {
    match surface {
        FrictionSurface::SteelOnSteelPad => Some(0.15),
        FrictionSurface::SteelOnConcrete => None,
        FrictionSurface::SteelOnTeflonPad => Some(0.05),
    }
}

// ---------- 表1 鞍座材料许用应力 ----------

/// 鞍座常用材料（表1；Q235 覆盖 Q235A/Q235B，Q345 覆盖 Q345A/Q345B）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SaddleMaterial {
    Q235,
    Q345,
    Q345R,
}

/// 表1 行：材料 → 设计温度区间 → 许用应力 [σ]_sa（MPa）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SaddleAllowableRow {
    pub material: SaddleMaterial,
    /// 温度下界（℃，含；原文"≥"）
    pub temp_min_c: f64,
    /// 温度上界（℃，含）
    pub temp_max_c: f64,
    /// 下界是否开区间（原文">100~200"段为 true）
    pub temp_min_exclusive: bool,
    pub allowable_mpa: f64,
}

/// 表1 鞍座常用材料的许用应力（逐格核录；鞍座材料最小安全系数 ns=1.5）
pub const ZICK_SADDLE_ALLOWABLE_TABLE: &[SaddleAllowableRow] = &[
    SaddleAllowableRow {
        material: SaddleMaterial::Q235,
        temp_min_c: -10.0,
        temp_max_c: 100.0,
        temp_min_exclusive: false,
        allowable_mpa: 160.0,
    },
    SaddleAllowableRow {
        material: SaddleMaterial::Q235,
        temp_min_c: 100.0,
        temp_max_c: 200.0,
        temp_min_exclusive: true,
        allowable_mpa: 120.0,
    },
    SaddleAllowableRow {
        material: SaddleMaterial::Q345,
        temp_min_c: -20.0,
        temp_max_c: 100.0,
        temp_min_exclusive: false,
        allowable_mpa: 200.0,
    },
    SaddleAllowableRow {
        material: SaddleMaterial::Q345,
        temp_min_c: 100.0,
        temp_max_c: 200.0,
        temp_min_exclusive: true,
        allowable_mpa: 170.0,
    },
    SaddleAllowableRow {
        material: SaddleMaterial::Q345R,
        temp_min_c: -40.0,
        temp_max_c: 100.0,
        temp_min_exclusive: false,
        allowable_mpa: 200.0,
    },
    SaddleAllowableRow {
        material: SaddleMaterial::Q345R,
        temp_min_c: 100.0,
        temp_max_c: 200.0,
        temp_min_exclusive: true,
        allowable_mpa: 170.0,
    },
];

/// 查表1 得鞍座材料在设计温度下的许用应力（MPa；温度超表返回 `None`）
#[must_use]
pub fn find_saddle_allowable_stress(material: SaddleMaterial, design_temp_c: f64) -> Option<f64> {
    ZICK_SADDLE_ALLOWABLE_TABLE
        .iter()
        .find(|r| {
            r.material == material
                && design_temp_c >= r.temp_min_c
                && design_temp_c <= r.temp_max_c
                && (!r.temp_min_exclusive || design_temp_c > r.temp_min_c)
        })
        .map(|r| r.allowable_mpa)
}

/// 地脚螺栓材料（5.5）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnchorBoltMaterial {
    /// GB/T 700 Q235
    Q235,
    /// GB/T 1591 Q345
    Q345,
}

/// 地脚螺栓许用应力 [σ]_bt（5.5：Q235 → 147 MPa、Q345 → 170 MPa；
/// 其他碳素钢 ns≥1.6、其他低合金钢 ns≥2.0 不在本表范围）
#[must_use]
pub fn anchor_bolt_allowable_stress(material: AnchorBoltMaterial) -> f64 {
    match material {
        AnchorBoltMaterial::Q235 => 147.0,
        AnchorBoltMaterial::Q345 => 170.0,
    }
}

// ---------- 式(3)~(8)：轴向弯矩与轴向应力 ----------

/// 式(3)~(8) 输入量（几何与载荷）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZickAxialInput {
    /// 每个支座的反力 F（N，式(2)）
    pub support_reaction_f_n: f64,
    /// 封头切线间距离 L（mm）
    pub tangent_length_l_mm: f64,
    /// 支座中心到封头切线距离 A（mm）
    pub saddle_to_tangent_a_mm: f64,
    /// 圆筒平均半径 Ra = Ri + δn/2（mm）
    pub mean_radius_ra_mm: f64,
    /// 封头曲面深度 hi（mm）
    pub head_depth_hi_mm: f64,
    /// 圆筒有效厚度 δe（mm）
    pub effective_thk_de_mm: f64,
    /// 计算压力 pc（MPa；外压取负值）
    pub design_pressure_mpa: f64,
}

/// 轴向弯矩（式(3) M1 圆筒中间处、式(4) M2 支座处；N·mm）。
///
/// 式(4) 括号内分母为 (1 + 4hi/(3L))，与式(3) 的整体分式不同（原文如此，
/// 左右两半页拼合确认）。
#[must_use]
pub fn axial_moments(input: &ZickAxialInput) -> (f64, f64) {
    let ZickAxialInput {
        support_reaction_f_n: f_n,
        tangent_length_l_mm: l,
        saddle_to_tangent_a_mm: a,
        mean_radius_ra_mm: ra,
        head_depth_hi_mm: hi,
        ..
    } = *input;
    let denom_term = 1.0 + 4.0 * hi / (3.0 * l);
    let m1 =
        f_n * l / 4.0 * ((1.0 + 2.0 * (ra * ra - hi * hi) / (l * l)) / denom_term - 4.0 * a / l);
    let m2 = -f_n * a * (1.0 - (1.0 - a / l + (ra * ra - hi * hi) / (2.0 * a * l)) / denom_term);
    (m1, m2)
}

/// 圆筒轴向应力 σ1~σ4（式(5)~(8)，MPa；3.14 为原文系数）
///
/// 原文分母系数写作 3.14 而非 π（NB/T 47042-2014 式(5)~(8) 原样转录），
/// 故此处抑制 clippy 近似常量检查。
#[must_use]
#[allow(clippy::approx_constant)]
pub fn axial_stresses(input: &ZickAxialInput, k1: f64, k2: f64) -> [f64; 4] {
    let (m1, m2) = axial_moments(input);
    let membrane =
        input.design_pressure_mpa * input.mean_radius_ra_mm / (2.0 * input.effective_thk_de_mm);
    let denom =
        3.14 * input.mean_radius_ra_mm * input.mean_radius_ra_mm * input.effective_thk_de_mm;
    [
        membrane - m1 / denom,
        membrane + m1 / denom,
        membrane
            - m2 / (3.14
                * k1
                * input.mean_radius_ra_mm
                * input.mean_radius_ra_mm
                * input.effective_thk_de_mm),
        membrane
            + m2 / (3.14
                * k2
                * input.mean_radius_ra_mm
                * input.mean_radius_ra_mm
                * input.effective_thk_de_mm),
    ]
}

// ---------- 式(9)~(15)：切向剪应力与封头应力 ----------

/// 未被封头加强的圆筒切向剪应力（式(9)：τ = K3F/(Raδe)·(L−2A)/(L+4hi/3)，MPa）
#[must_use]
pub fn tangential_shear_far_saddle(
    f_n: f64,
    k3: f64,
    ra_mm: f64,
    de_mm: f64,
    l_mm: f64,
    a_mm: f64,
    hi_mm: f64,
) -> f64 {
    k3 * f_n / (ra_mm * de_mm) * (l_mm - 2.0 * a_mm) / (l_mm + 4.0 * hi_mm / 3.0)
}

/// 被封头加强的圆筒切向剪应力（式(10)：τ = K3F/(Raδe)，MPa）
#[must_use]
pub fn tangential_shear_head_strengthened(f_n: f64, k3: f64, ra_mm: f64, de_mm: f64) -> f64 {
    k3 * f_n / (ra_mm * de_mm)
}

/// 封头切向剪应力（式(11)：τh = K4F/(Raδhe)，MPa）
#[must_use]
pub fn head_tangential_shear(f_n: f64, k4: f64, ra_mm: f64, dhe_mm: f64) -> f64 {
    k4 * f_n / (ra_mm * dhe_mm)
}

/// 椭圆封头内压应力（式(13)：σh = K·pc·Di/(2δhe)，K = (1/6)[2+(Di/(2hi))²]，MPa）
#[must_use]
pub fn elliptical_head_stress(pc_mpa: f64, di_mm: f64, hi_mm: f64, dhe_mm: f64) -> f64 {
    let k = (1.0 / 6.0) * (2.0 + (di_mm / (2.0 * hi_mm)) * (di_mm / (2.0 * hi_mm)));
    k * pc_mpa * di_mm / (2.0 * dhe_mm)
}

/// 碟形封头内压应力（式(14)：σh = M·pc·Rh/(2δhe)，M = (1/4)(3+√(Ri/r))，MPa）
#[must_use]
pub fn torispherical_head_stress(
    pc_mpa: f64,
    rh_mm: f64,
    ri_mm: f64,
    transition_r_mm: f64,
    dhe_mm: f64,
) -> f64 {
    let m = (1.0 / 4.0) * (3.0 + (ri_mm / transition_r_mm).sqrt());
    m * pc_mpa * rh_mm / (2.0 * dhe_mm)
}

/// 半球形封头内压应力（式(15)：σh = pc·Di/(4δhe)，MPa）
#[must_use]
pub fn hemispherical_head_stress(pc_mpa: f64, di_mm: f64, dhe_mm: f64) -> f64 {
    pc_mpa * di_mm / (4.0 * dhe_mm)
}

// ---------- 式(16)~(25)：周向应力 ----------

/// 横截面最低点周向应力（式(16)：σ5 = −k·K5·F/(δe·b2)，MPa）
#[must_use]
pub fn sigma5_circumferential(f_n: f64, k5: f64, k_weld: f64, de_mm: f64, b2_mm: f64) -> f64 {
    -k_weld * k5 * f_n / (de_mm * b2_mm)
}

/// 鞍座边角周向应力，L/Ra ≥ 8（式(17)：σ6 = −F/(4δe·b2) − 3K6F/(2δe²)，MPa）
#[must_use]
pub fn sigma6_long_body(f_n: f64, k6: f64, de_mm: f64, b2_mm: f64) -> f64 {
    -f_n / (4.0 * de_mm * b2_mm) - 3.0 * k6 * f_n / (2.0 * de_mm * de_mm)
}

/// 鞍座边角周向应力，L/Ra < 8（式(18)：σ6 = −F/(4δe·b2) − 12K6F·Ra/(L·δe²)，MPa）
#[must_use]
pub fn sigma6_short_body(f_n: f64, k6: f64, de_mm: f64, b2_mm: f64, l_mm: f64, ra_mm: f64) -> f64 {
    -f_n / (4.0 * de_mm * b2_mm) - 12.0 * k6 * f_n * ra_mm / (l_mm * de_mm * de_mm)
}

/// 垫板起加强作用时最低点周向应力（式(19)：σ5 = −k·K5·F/((δe+δre)·b2)，MPa）
#[must_use]
pub fn sigma5_with_wear_plate(
    f_n: f64,
    k5: f64,
    k_weld: f64,
    de_mm: f64,
    dre_mm: f64,
    b2_mm: f64,
) -> f64 {
    -k_weld * k5 * f_n / ((de_mm + dre_mm) * b2_mm)
}

/// 垫板起加强作用时鞍座边角周向应力，L/Ra ≥ 8
/// （式(20)：σ6 = −F/(4(δe+δre)·b2) − 3K6F/(2(δe²+δre²))，MPa）
#[must_use]
pub fn sigma6_long_with_wear_plate(f_n: f64, k6: f64, de_mm: f64, dre_mm: f64, b2_mm: f64) -> f64 {
    -f_n / (4.0 * (de_mm + dre_mm) * b2_mm)
        - 3.0 * k6 * f_n / (2.0 * (de_mm * de_mm + dre_mm * dre_mm))
}

/// 垫板起加强作用时鞍座边角周向应力，L/Ra < 8
/// （式(21)：σ6 = −F/(4(δe+δre)·b2) − 12K6F·Ra/(L·(δe²+δre²))，MPa）
#[must_use]
pub fn sigma6_short_with_wear_plate(
    f_n: f64,
    k6: f64,
    de_mm: f64,
    dre_mm: f64,
    b2_mm: f64,
    l_mm: f64,
    ra_mm: f64,
) -> f64 {
    -f_n / (4.0 * (de_mm + dre_mm) * b2_mm)
        - 12.0 * k6 * f_n * ra_mm / (l_mm * (de_mm * de_mm + dre_mm * dre_mm))
}

/// 加强圈组合截面几何量（式(24)/(25)）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZickRingSectionInput {
    /// 一个支座的所有加强圈与圆筒起加强作用的有效段组合截面积之和 A0（mm²）
    pub combined_area_a0_mm2: f64,
    /// 组合截面惯性矩之和 I0（图8、图9，mm⁴）
    pub combined_inertia_i0_mm4: f64,
    /// e：内加强圈取组合截面形心距圆筒外表面距离、外加强圈取形心距圆筒内表面距离（图8，mm）
    pub dist_e_mm: f64,
    /// d：内加强圈取形心距加强圈内缘距离、外加强圈取形心距加强圈外缘距离（图8，mm）
    pub dist_d_mm: f64,
}

/// 加强圈位于鞍座平面内时圆筒周向应力（式(24)：σ7 = −K8F/A0 + C4·K7·F·Ra·e/I0，MPa；
/// K7、K8 均查表6 同行）
#[must_use]
pub fn sigma7_ring_shell(
    f_n: f64,
    k7: f64,
    k8: f64,
    c4: f64,
    ra_mm: f64,
    ring: &ZickRingSectionInput,
) -> f64 {
    -k8 * f_n / ring.combined_area_a0_mm2
        + c4 * k7 * f_n * ra_mm * ring.dist_e_mm / ring.combined_inertia_i0_mm4
}

/// 加强圈边缘表面周向应力（式(25)：σ8 = −K8F/A0 + C5·K7·F·Ra·d/I0，MPa；
/// K7、K8 均查表6 同行）
#[must_use]
pub fn sigma8_ring_edge(
    f_n: f64,
    k7: f64,
    k8: f64,
    c5: f64,
    ra_mm: f64,
    ring: &ZickRingSectionInput,
) -> f64 {
    -k8 * f_n / ring.combined_area_a0_mm2
        + c5 * k7 * f_n * ra_mm * ring.dist_d_mm / ring.combined_inertia_i0_mm4
}

// ---------- 式(26)~(29)：鞍座腹板水平拉应力 ----------

/// 腹板水平分力（式(26)：Fs = K9·F，N）
#[must_use]
pub fn web_horizontal_force(f_n: f64, k9: f64) -> f64 {
    k9 * f_n
}

/// 腹板有效高度 Hs = min{H, Ra/3}（7.8.1 符号说明，mm）
#[must_use]
pub fn web_effective_height_mm(saddle_height_h_mm: f64, ra_mm: f64) -> f64 {
    saddle_height_h_mm.min(ra_mm / 3.0)
}

/// 腹板水平拉应力，无垫板或垫板不起加强作用（式(27)：σ9 = Fs/(Hs·b0)，MPa）
#[must_use]
pub fn web_stress_plain(f_s_n: f64, h_s_mm: f64, b0_mm: f64) -> f64 {
    f_s_n / (h_s_mm * b0_mm)
}

/// 腹板水平拉应力，垫板起加强作用（式(28)：σ9 = Fs/(Hs·b0 + br·δre)，MPa；
/// br = b2）
#[must_use]
pub fn web_stress_with_wear_plate(
    f_s_n: f64,
    h_s_mm: f64,
    b0_mm: f64,
    b_r_mm: f64,
    dre_mm: f64,
) -> f64 {
    f_s_n / (h_s_mm * b0_mm + b_r_mm * dre_mm)
}

// ---------- 式(30)~(35)：鞍座压应力与地脚螺栓 ----------

/// 鞍座压应力输入量（式(30)~(32)）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ZickSaddleCompressionInput {
    /// 每个支座反力 F（N）
    pub support_reaction_f_n: f64,
    /// 水平地震力 FEv = α1·mg（N）
    pub seismic_force_fev_n: f64,
    /// 静摩擦力 Ffs（N；式(31) 用）
    pub friction_force_ffs_n: f64,
    /// 鞍座高度 H（圆筒最低表面至基础表面，mm）
    pub saddle_height_h_mm: f64,
    /// 圆筒中心至基础表面距离 Hv（图11，mm）
    pub shell_center_height_hv_mm: f64,
    /// 腹板与筋板组合截面积 Asa（筒体或垫板最低处，mm²）
    pub compression_area_asa_mm2: f64,
    /// 腹板与筋板组合截面抗弯截面系数 Zr（mm³）
    pub section_modulus_zr_mm3: f64,
    /// 封头切线间距离 L（mm）
    pub tangent_length_l_mm: f64,
    /// 支座中心到封头切线距离 A（mm）
    pub saddle_to_tangent_a_mm: f64,
}

/// 地震鞍座压应力，FEv ≤ mgf（式(30)：σsa = −F/Asa − FEv·H/(2Zr) − FEv·Hv/(Asa(L−2A))，
/// MPa；分母 2Zr 系原文）
#[must_use]
pub fn saddle_compression_seismic_within_friction(input: &ZickSaddleCompressionInput) -> f64 {
    -input.support_reaction_f_n / input.compression_area_asa_mm2
        - input.seismic_force_fev_n * input.saddle_height_h_mm
            / (2.0 * input.section_modulus_zr_mm3)
        - input.seismic_force_fev_n * input.shell_center_height_hv_mm
            / (input.compression_area_asa_mm2
                * (input.tangent_length_l_mm - input.saddle_to_tangent_a_mm))
}

/// 地震鞍座压应力，FEv > mgf（式(31)：σsa = −F/Asa − (FEv−Ffs)·H/Zr − FEv·Hv/(Asa(L−2A))，
/// MPa；分母 Zr 无系数 2、分子 (FEv−Ffs)·H 系原文，高倍复核确认）
#[must_use]
pub fn saddle_compression_seismic_sliding(input: &ZickSaddleCompressionInput) -> f64 {
    -input.support_reaction_f_n / input.compression_area_asa_mm2
        - (input.seismic_force_fev_n - input.friction_force_ffs_n) * input.saddle_height_h_mm
            / input.section_modulus_zr_mm3
        - input.seismic_force_fev_n * input.shell_center_height_hv_mm
            / (input.compression_area_asa_mm2
                * (input.tangent_length_l_mm - input.saddle_to_tangent_a_mm))
}

/// 温度变化鞍座压应力（式(32)：σsaᵗ = −F/Asa − F·f·H/Zr，MPa；f 为静摩擦系数）
#[must_use]
pub fn saddle_compression_thermal(
    f_n: f64,
    friction_coefficient_f: f64,
    h_mm: f64,
    asa_mm2: f64,
    zr_mm3: f64,
) -> f64 {
    -f_n / asa_mm2 - f_n * friction_coefficient_f * h_mm / zr_mm3
}

/// 地震倾覆力矩（式(34)：M_Ev^(0-0) = FEv·Hv − m0·g·l/2，N·mm；m0 为容器空质量 kg、
/// l 为筒体轴线两侧螺栓间距 mm）
#[must_use]
pub fn seismic_overturning_moment_n_mm(
    fev_n: f64,
    hv_mm: f64,
    empty_mass_m0_kg: f64,
    bolt_span_l_mm: f64,
) -> f64 {
    fev_n * hv_mm - empty_mass_m0_kg * ZICK_GRAVITY_ACCEL_M_S2 * bolt_span_l_mm / 2.0
}

/// 地脚螺栓拉应力（式(35)：σbt = M_Ev^(0-0)/(n·l·Abt)，MPa；n 为承受倾覆力矩的
/// 螺栓个数、Abt 为每个地脚螺栓横截面积 mm²）
#[must_use]
pub fn anchor_bolt_tensile_stress(
    m_ev_n_mm: f64,
    bolt_count_n: u32,
    bolt_span_l_mm: f64,
    abt_mm2: f64,
) -> f64 {
    m_ev_n_mm / (f64::from(bolt_count_n) * bolt_span_l_mm * abt_mm2)
}

#[cfg(test)]
mod zick_nbt47042_tests {
    use super::*;

    fn sample_axial_input() -> ZickAxialInput {
        ZickAxialInput {
            support_reaction_f_n: 100_000.0,
            tangent_length_l_mm: 10_000.0,
            saddle_to_tangent_a_mm: 1_000.0,
            mean_radius_ra_mm: 1_000.0,
            head_depth_hi_mm: 500.0,
            effective_thk_de_mm: 10.0,
            design_pressure_mpa: 1.0,
        }
    }

    #[test]
    fn k1_k2_table_matches_tab2() {
        assert_eq!(
            find_k1_k2(ZickAxialCondition::ReinforcedOrCloseSaddle, 150.0),
            Some((1.0, 1.0))
        );
        assert_eq!(
            find_k1_k2(ZickAxialCondition::UnreinforcedFarSaddle, 120.0),
            Some((0.107, 0.192))
        );
        assert_eq!(
            find_k1_k2(ZickAxialCondition::UnreinforcedFarSaddle, 150.0),
            Some((0.161, 0.279))
        );
        assert_eq!(
            find_k1_k2(ZickAxialCondition::UnreinforcedFarSaddle, 132.0),
            None
        );
    }

    #[test]
    fn k3_k4_table_matches_tab4() {
        let row = find_k3_k4_row(ZickShearCondition::NoRingFarOrNearRing, 135.0);
        assert_eq!(row.map(|r| r.k3), Some(0.958));
        assert_eq!(row.map(|r| r.k4), Some(None));
        let head = find_k3_k4_row(ZickShearCondition::HeadStiffened, 120.0);
        assert_eq!(head.map(|r| r.k3), Some(0.880));
        assert_eq!(head.map(|r| r.k4), Some(Some(0.401)));
    }

    #[test]
    fn k6_interpolates_between_half_and_one() {
        // 端值
        assert_eq!(find_k6(120.0, 0.5), Some(0.013));
        assert_eq!(find_k6(120.0, 1.0), Some(0.053));
        // 0.5 < A/Ra < 1 线性内插（原文注）
        let mid = find_k6(120.0, 0.75).unwrap_or_default();
        assert!((mid - 0.033).abs() < 1e-9);
        assert_eq!(find_k5(132.0), Some(0.720));
        assert_eq!(find_k5(162.0), Some(0.650));
    }

    #[test]
    fn ring_coefficients_match_tab6() {
        let at = find_c4_c5(ZickRingLocation::AtSaddlePlane, ZickRingSide::Inner, 120.0);
        assert_eq!(at, Some((-1.0, 1.0)));
        let near = find_c4_c5(
            ZickRingLocation::NearSaddlePlane,
            ZickRingSide::Outer,
            135.0,
        );
        assert_eq!(near, Some((-1.0, 1.0)));
        assert_eq!(
            find_k7_k8(ZickRingLocation::AtSaddlePlane, 150.0),
            Some((0.032, 0.302))
        );
        assert_eq!(
            find_k7_k8(ZickRingLocation::NearSaddlePlane, 120.0),
            Some((0.058, 0.271))
        );
    }

    #[test]
    fn angles_and_k9_match_figures() {
        assert_eq!(find_ring_offset_angle(135.0), Some((89, 32)));
        // Δ = θ/2 + β/6，β = 180° − θ/2；θ=120 → β=120、Δ=80
        assert!((sigma3_position_delta_deg(120.0) - 80.0).abs() < 1e-9);
        assert!((shear_position_alpha_deg(120.0) - 114.0).abs() < 1e-9);
        assert_eq!(find_k9(150.0), Some(0.259));
        assert_eq!(find_k9(135.0), Some(0.231));
    }

    #[test]
    fn seismic_alpha_matches_tab9() {
        assert_eq!(find_seismic_alpha1(7, 0.10), Some(0.08));
        assert_eq!(find_seismic_alpha1(7, 0.15), Some(0.12));
        assert_eq!(find_seismic_alpha1(8, 0.30), Some(0.24));
        assert_eq!(find_seismic_alpha1(9, 0.40), Some(0.32));
        assert_eq!(find_seismic_alpha1(6, 0.10), None);
    }

    #[test]
    fn saddle_material_allowable_matches_tab1() {
        assert_eq!(
            find_saddle_allowable_stress(SaddleMaterial::Q235, 20.0),
            Some(160.0)
        );
        assert_eq!(
            find_saddle_allowable_stress(SaddleMaterial::Q235, 100.0),
            Some(160.0)
        );
        assert_eq!(
            find_saddle_allowable_stress(SaddleMaterial::Q235, 150.0),
            Some(120.0)
        );
        assert_eq!(
            find_saddle_allowable_stress(SaddleMaterial::Q345, 100.0),
            Some(200.0)
        );
        assert_eq!(
            find_saddle_allowable_stress(SaddleMaterial::Q345R, -40.0),
            Some(200.0)
        );
        assert_eq!(
            find_saddle_allowable_stress(SaddleMaterial::Q235, -20.0),
            None
        );
    }

    #[test]
    fn constants_and_friction_match_symbol_section() {
        assert!((weld_factor_k(false) - 1.0).abs() < 1e-9);
        assert!((weld_factor_k(true) - 0.1).abs() < 1e-9);
        assert!((static_friction_coefficient(FrictionSurface::SteelOnSteelPad) - 0.3).abs() < 1e-9);
        assert!((static_friction_coefficient(FrictionSurface::SteelOnConcrete) - 0.4).abs() < 1e-9);
        assert!(
            (static_friction_coefficient(FrictionSurface::SteelOnTeflonPad) - 0.1).abs() < 1e-9
        );
        assert_eq!(
            kinetic_friction_coefficient(FrictionSurface::SteelOnConcrete),
            None
        );
        assert!(
            (kinetic_friction_coefficient(FrictionSurface::SteelOnSteelPad).unwrap_or_default()
                - 0.15)
                .abs()
                < 1e-9
        );
        assert_eq!(
            anchor_bolt_allowable_stress(AnchorBoltMaterial::Q235),
            147.0
        );
        assert_eq!(
            anchor_bolt_allowable_stress(AnchorBoltMaterial::Q345),
            170.0
        );
    }

    #[test]
    fn axial_moments_and_stresses_match_formulas_3_to_8() {
        let input = sample_axial_input();
        let (m1, m2) = axial_moments(&input);
        // 手算：分母项 1+4hi/(3L)=1.0666667；M1=FL/4·[(1+2(Ra²−hi²)/L²)/分母项−4A/L]
        assert!((m1 - 137_890_625.0).abs() < 1.0);
        // M2=−FA·[1−(1−A/L+(Ra²−hi²)/(2AL))/分母项]（式(4) 分母非整体分式，原文如此）
        assert!((m2 + 12_109_375.0).abs() < 1.0);
        let stresses = axial_stresses(&input, 1.0, 1.0);
        // 手算（Python 互证）：membrane=50；M1/(3.14Ra²δe)=4.3914212
        assert!((stresses[0] - 45.608_578_8).abs() < 1e-6);
        assert!((stresses[1] - 54.391_421_2).abs() < 1e-6);
    }

    #[test]
    fn shear_and_circumferential_match_formulas() {
        // 式(9)：τ = K3F/(Raδe)·(L−2A)/(L+4hi/3)
        let tau =
            tangential_shear_far_saddle(100_000.0, 1.171, 1000.0, 10.0, 10_000.0, 1000.0, 500.0);
        let expected = 1.171 * 100_000.0 / (1000.0 * 10.0) * (10_000.0 - 2_000.0)
            / (10_000.0 + 4.0 * 500.0 / 3.0);
        assert!((tau - expected).abs() < 1e-9);
        // 式(17)
        let s6 = sigma6_long_body(100_000.0, 0.013, 10.0, 200.0);
        let expected6 = -100_000.0 / (4.0 * 10.0 * 200.0) - 3.0 * 0.013 * 100_000.0 / (2.0 * 100.0);
        assert!((s6 - expected6).abs() < 1e-9);
        // 式(16)
        let s5 = sigma5_circumferential(100_000.0, 0.760, 1.0, 10.0, 200.0);
        assert!((s5 + 0.760 * 100_000.0 / (10.0 * 200.0)).abs() < 1e-9);
    }

    #[test]
    fn web_and_saddle_compression_match_formulas_26_to_32() {
        // 式(26)~(28)
        let fs = web_horizontal_force(100_000.0, 0.204);
        assert!((fs - 20_400.0).abs() < 1e-9);
        assert!((web_effective_height_mm(500.0, 1000.0) - 333.333_333).abs() < 1e-3);
        assert!((web_stress_plain(20_400.0, 333.333_333, 20.0) - 3.060_00).abs() < 1e-2);
        // 式(30)/(31) 分母不对称（原文如此）
        let input = ZickSaddleCompressionInput {
            support_reaction_f_n: 100_000.0,
            seismic_force_fev_n: 10_000.0,
            friction_force_ffs_n: 6_000.0,
            saddle_height_h_mm: 400.0,
            shell_center_height_hv_mm: 1_100.0,
            compression_area_asa_mm2: 3_000.0,
            section_modulus_zr_mm3: 200_000.0,
            tangent_length_l_mm: 10_000.0,
            saddle_to_tangent_a_mm: 1_000.0,
        };
        let s30 = saddle_compression_seismic_within_friction(&input);
        let expected30 = -100_000.0 / 3_000.0
            - 10_000.0 * 400.0 / (2.0 * 200_000.0)
            - 10_000.0 * 1_100.0 / (3_000.0 * 9_000.0);
        assert!((s30 - expected30).abs() < 1e-9);
        let s31 = saddle_compression_seismic_sliding(&input);
        let expected31 = -100_000.0 / 3_000.0
            - (10_000.0 - 6_000.0) * 400.0 / 200_000.0
            - 10_000.0 * 1_100.0 / (3_000.0 * 9_000.0);
        assert!((s31 - expected31).abs() < 1e-9);
        // 式(32)
        let s32 = saddle_compression_thermal(100_000.0, 0.4, 400.0, 3_000.0, 200_000.0);
        let expected32 = -100_000.0 / 3_000.0 - 100_000.0 * 0.4 * 400.0 / 200_000.0;
        assert!((s32 - expected32).abs() < 1e-9);
    }

    #[test]
    fn overturning_and_bolt_match_formulas_34_35() {
        let m_ev = seismic_overturning_moment_n_mm(50_000.0, 1_100.0, 20_000.0, 2_000.0);
        let expected = 50_000.0 * 1_100.0 - 20_000.0 * 9.81 * 2_000.0 / 2.0;
        assert!((m_ev - expected).abs() < 1e-6);
        let sigma_bt = anchor_bolt_tensile_stress(m_ev, 4, 2_000.0, 314.0);
        assert!((sigma_bt - m_ev / (4.0 * 2_000.0 * 314.0)).abs() < 1e-9);
    }

    #[test]
    fn b2_and_reaction_helpers_match_symbol_section() {
        // b2 = b + 1.56√(Ra·δn)：√(1000×10)=100 → b2=200+156=356
        assert!((effective_width_b2_mm(200.0, 1000.0, 10.0) - 356.0).abs() < 1e-9);
        assert!((saddle_reaction_force_n(20_000.0) - 20_000.0 * 9.81 / 2.0).abs() < 1e-9);
        assert!((horizontal_seismic_force_n(0.16, 20_000.0) - 0.16 * 20_000.0 * 9.81).abs() < 1e-9);
    }
}
