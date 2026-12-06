//! NB/T 47042-2014 双鞍座 Zick 强度校核输入输出数据结构定义

use pv_standards::saddle::zick_nbt47042 as zb;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 封头型式（决定封头内压应力 σh 计算式，式(13)/(14)/(15)）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum SaddleZickHeadKind {
    /// 标准椭圆封头（式(13)，hi = Di/4）
    #[default]
    Elliptical,
    /// 碟形封头（式(14)，Rh 取 Di、r 取 0.1Di 缺省口径）
    Torispherical,
    /// 半球形封头（式(15)）
    Hemispherical,
}

impl SaddleZickHeadKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Elliptical => "椭圆封头",
            Self::Torispherical => "碟形封头",
            Self::Hemispherical => "半球形封头",
        }
    }
}

/// 加强圈位置（表 6 适用条件）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum SaddleZickRingLocation {
    /// 鞍座平面上（图 8b、图 9）
    #[default]
    AtSaddlePlane,
    /// 靠近鞍座（图 8c、图 10，表 6 仅 θ=120/135/150°）
    NearSaddlePlane,
}

/// 加强圈安装侧（表 6 C4/C5 符号档）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum SaddleZickRingSide {
    /// 内侧加强圈
    #[default]
    Inner,
    /// 外侧加强圈
    Outer,
}

/// 加强圈组合截面输入（式(24)/(25)）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SaddleZickRingInput {
    pub location: SaddleZickRingLocation,
    pub side: SaddleZickRingSide,
    /// 一个支座所有加强圈与筒体有效段组合截面积之和 A0（mm²）
    pub combined_area_a0_mm2: f64,
    /// 组合截面惯性矩之和 I0（mm⁴）
    pub combined_inertia_i0_mm4: f64,
    /// e：内圈取形心距筒体外表面、外圈取形心距筒体内表面（mm）
    pub dist_e_mm: f64,
    /// d：内圈取形心距加强圈内缘、外圈取形心距加强圈外缘（mm）
    pub dist_d_mm: f64,
    /// 加强圈材料设计温度下许用应力 [σ]^t_r（MPa）
    pub ring_allowable_mpa: f64,
}

/// 鞍座压应力工况输入（式(30)~(33)，腹板+筋板组合截面）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SaddleZickCompressionInput {
    /// 水平地震力 FEv = α1·mg（N；<=0 表示不校核地震工况）
    pub seismic_force_fev_n: f64,
    /// 静摩擦力 Ffs = m·g·f（N；FEv ≤ Ffs 用式(30)，> 用式(31)）
    pub friction_force_ffs_n: f64,
    /// 鞍座高度 H（圆筒最低表面至基础表面，mm）
    pub saddle_height_h_mm: f64,
    /// 圆筒中心至基础表面距离 Hv（图 11，mm）
    pub shell_center_height_hv_mm: f64,
    /// 腹板与筋板组合截面积 Asa（mm²）
    pub compression_area_asa_mm2: f64,
    /// 腹板与筋板组合截面抗弯截面系数 Zr（mm³）
    pub section_modulus_zr_mm3: f64,
    /// 鞍座材料许用应力 [σ]_sa（MPa，查表 1）
    pub saddle_allowable_mpa: f64,
    /// 温变工况底板静摩擦系数 f（>0 时同步按式(32) 校核 σsa^t；默认 0 不校核）
    #[serde(default)]
    pub thermal_friction_coeff: f64,
}

/// NB/T 47042 双鞍座 Zick 校核输入参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SaddleZickInput {
    pub inner_diameter_mm: f64,
    #[serde(default = "default_nominal_thk")]
    pub nominal_thickness_mm: f64,
    pub effective_thickness_mm: f64,
    pub shell_length_mm: f64,
    pub head_depth_mm: f64,
    pub saddle_offset_a_mm: f64,
    pub wrap_angle_deg: f64,
    pub saddle_width_b_mm: f64,
    pub saddle_load_n: f64,
    pub design_pressure_mpa: f64,
    pub allowable_stress_mpa: f64,
    pub yield_strength_mpa: f64,
    pub elastic_modulus_mpa: f64,
    pub weld_phi: f64,
    #[serde(default)]
    pub welded_to_saddle: bool,
    #[serde(default)]
    pub head_kind: SaddleZickHeadKind,
    #[serde(default)]
    pub head_effective_thickness_mm: f64,
    pub has_wear_plate: bool,
    pub wear_plate_thickness_mm: f64,
    pub wear_plate_width_mm: f64,
    #[serde(default)]
    pub wear_plate_wrap_angle_deg: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ring: Option<SaddleZickRingInput>,
    #[serde(default)]
    pub saddle_height_h_mm: f64,
    #[serde(default)]
    pub web_thickness_b0_mm: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saddle_material_allowable_mpa: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saddle_compression: Option<SaddleZickCompressionInput>,
}

fn default_nominal_thk() -> f64 {
    14.0
}

impl Default for SaddleZickInput {
    fn default() -> Self {
        Self {
            inner_diameter_mm: 2400.0,
            nominal_thickness_mm: 14.0,
            effective_thickness_mm: 14.0,
            shell_length_mm: 8000.0,
            head_depth_mm: 600.0,
            saddle_offset_a_mm: 1000.0,
            wrap_angle_deg: 120.0,
            saddle_width_b_mm: 250.0,
            saddle_load_n: 220_000.0,
            design_pressure_mpa: 1.0,
            allowable_stress_mpa: 170.0,
            yield_strength_mpa: 295.0,
            elastic_modulus_mpa: 190_000.0,
            weld_phi: 0.85,
            welded_to_saddle: false,
            head_kind: SaddleZickHeadKind::Elliptical,
            head_effective_thickness_mm: 0.0,
            has_wear_plate: false,
            wear_plate_thickness_mm: 0.0,
            wear_plate_width_mm: 0.0,
            wear_plate_wrap_angle_deg: 0.0,
            ring: None,
            saddle_height_h_mm: 0.0,
            web_thickness_b0_mm: 0.0,
            saddle_material_allowable_mpa: None,
            saddle_compression: None,
        }
    }
}

/// 单项应力校核结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SaddleZickCheckItem {
    pub name: String,
    pub formula_ref: String,
    pub actual_mpa: f64,
    pub limit_mpa: f64,
    /// 分项结论：None = 未校核（前置缺失 / 表外 / 不适用）
    pub passed: Option<bool>,
    pub note: String,
}

/// 向后兼容旧类型别名
pub type SaddleStressCheckItem = SaddleZickCheckItem;

/// NB/T 47042 双鞍座 Zick 校核完整结果
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SaddleZickResult {
    pub standard: String,
    pub head_stiffened: bool,
    pub ring_at_saddle_plane: bool,
    pub wear_plate_effective: bool,
    pub wear_plate_gates: Vec<String>,
    pub mean_radius_ra_mm: f64,
    pub effective_width_b2_mm: f64,
    pub midspan_moment_nmm: f64,
    pub saddle_moment_nmm: f64,
    pub sigma_1_mpa: f64,
    pub sigma_2_mpa: f64,
    pub tau_max_mpa: f64,
    pub head_shear_tauh_mpa: f64,
    pub sigma_5_mpa: f64,
    pub sigma_6_mpa: f64,
    pub sigma_6_prime_mpa: f64,
    pub checks: Vec<SaddleZickCheckItem>,
    /// 整机结论：任一未过 Some(false)；存在未校核 None；全部适用项通过 Some(true)
    pub passed: Option<bool>,
    pub note: String,
}

/// 严格校验原始输入（不静默 clamp / max 兜底）
pub(super) fn validate_input(input: &SaddleZickInput) -> Option<String> {
    let nums = [
        input.inner_diameter_mm,
        input.nominal_thickness_mm,
        input.effective_thickness_mm,
        input.shell_length_mm,
        input.head_depth_mm,
        input.saddle_offset_a_mm,
        input.wrap_angle_deg,
        input.saddle_width_b_mm,
        input.saddle_load_n,
        input.design_pressure_mpa,
        input.allowable_stress_mpa,
        input.yield_strength_mpa,
        input.elastic_modulus_mpa,
        input.weld_phi,
        input.head_effective_thickness_mm,
        input.wear_plate_thickness_mm,
        input.wear_plate_width_mm,
        input.wear_plate_wrap_angle_deg,
        input.saddle_height_h_mm,
        input.web_thickness_b0_mm,
    ];
    if nums.iter().any(|v| !v.is_finite()) {
        return Some("存在非有限值（NaN/∞）输入".to_string());
    }
    if input.inner_diameter_mm <= 0.0
        || input.nominal_thickness_mm <= 0.0
        || input.effective_thickness_mm <= 0.0
        || input.shell_length_mm <= 0.0
        || input.head_depth_mm < 0.0
        || input.saddle_width_b_mm <= 0.0
        || input.saddle_load_n < 0.0
    {
        return Some("几何与载荷输入须满足 Di/δn/δe/L/b > 0 且 hi/F ≥ 0".to_string());
    }
    if input.saddle_offset_a_mm < 0.0 || input.shell_length_mm <= 2.0 * input.saddle_offset_a_mm {
        return Some("鞍座位置须满足 0 ≤ A < L/2".to_string());
    }
    if input.allowable_stress_mpa <= 0.0
        || input.yield_strength_mpa <= 0.0
        || input.elastic_modulus_mpa <= 0.0
    {
        return Some("材料力学参数须为正值".to_string());
    }
    let angle_range = zb::ZICK_SADDLE_ANGLE_RANGE_DEG.0..=zb::ZICK_SADDLE_ANGLE_RANGE_DEG.1;
    if !angle_range.contains(&input.wrap_angle_deg) {
        return Some(format!(
            "鞍座包角 {}° 超出 7.8 适用范围 120°~150°（不静默夹值）",
            input.wrap_angle_deg
        ));
    }
    if input.weld_phi <= 0.0 || input.weld_phi > 1.0 {
        return Some("焊接接头系数 φ 须在 (0, 1] 区间（不静默夹值）".to_string());
    }
    if input.head_effective_thickness_mm < 0.0
        || input.wear_plate_thickness_mm < 0.0
        || input.wear_plate_width_mm < 0.0
        || input.wear_plate_wrap_angle_deg < 0.0
        || input.saddle_height_h_mm < 0.0
        || input.web_thickness_b0_mm < 0.0
    {
        return Some("附件厚度/宽度/高度等辅助参数不得为负值".to_string());
    }
    if let Some(r) = &input.ring {
        let r_nums = [
            r.combined_area_a0_mm2,
            r.combined_inertia_i0_mm4,
            r.dist_e_mm,
            r.dist_d_mm,
            r.ring_allowable_mpa,
        ];
        if r_nums.iter().any(|v| !v.is_finite()) {
            return Some("加强圈组合截面参数含非有限值".to_string());
        }
    }
    if let Some(c) = &input.saddle_compression {
        let c_nums = [
            c.seismic_force_fev_n,
            c.friction_force_ffs_n,
            c.saddle_height_h_mm,
            c.shell_center_height_hv_mm,
            c.compression_area_asa_mm2,
            c.section_modulus_zr_mm3,
            c.saddle_allowable_mpa,
            c.thermal_friction_coeff,
        ];
        if c_nums.iter().any(|v| !v.is_finite()) {
            return Some("鞍座压应力工况参数含非有限值".to_string());
        }
    }
    None
}
