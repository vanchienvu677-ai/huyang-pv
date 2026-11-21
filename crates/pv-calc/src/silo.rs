//! 工业散料筒仓（Silo）Janssen 侧压力、仓壁厚度与锥斗容积计算引擎
//!
//! 依据经典 Janssen 深仓公式（与 GB 50077 / EN 1991-4 一致）：
//! `p_h(z) = (γ · R_h / μ) · (1 - exp(-μ · k · z / R_h))`
//! 其中水力半径 `R_h = D / 4`，`γ = ρ · g` 为散料重度（kN/m³），`μ` 为仓壁摩擦系数，`k` 为侧压力系数。

use crate::compliance::StrengthEstimator;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// 工业料仓设计输入参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SiloDesignInput {
    /// 筒仓内径 D（mm）
    pub diameter_mm: f64,
    /// 直筒仓壁高 H_cyl（mm）
    pub cylinder_height_mm: f64,
    /// 卸料锥斗垂直高 H_hopper（mm）
    pub hopper_height_mm: f64,
    /// 卸料口内径 d_out（mm）
    pub outlet_diameter_mm: f64,
    /// 散料堆积密度 ρ（kg/m³，如聚丙烯颗粒 550、水泥 1450、石英砂 1600）
    pub bulk_density_kg_m3: f64,
    /// 散料与仓壁摩擦系数 μ（如 0.35）
    pub wall_friction_mu: f64,
    /// 侧压力系数 k（常用 0.40~0.55）
    pub lateral_pressure_ratio_k: f64,
    /// 仓壁钢材许用应力 `[σ]`（MPa）
    pub allowable_stress_mpa: f64,
    /// 腐蚀/磨损裕量（mm）
    pub wear_allowance_mm: f64,
}

impl Default for SiloDesignInput {
    fn default() -> Self {
        Self {
            diameter_mm: 5000.0,
            cylinder_height_mm: 9000.0,
            hopper_height_mm: 3600.0,
            outlet_diameter_mm: 500.0,
            bulk_density_kg_m3: 850.0,
            wall_friction_mu: 0.38,
            lateral_pressure_ratio_k: 0.45,
            allowable_stress_mpa: 145.0,
            wear_allowance_mm: 2.0,
        }
    }
}

/// 料仓工程计算结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SiloCalcResult {
    /// 总有效容积（圆筒 + 锥斗，m³）
    pub total_volume_m3: f64,
    /// 最大满料散料总重（kg）
    pub max_stored_mass_kg: f64,
    /// 筒仓底部 Janssen 最大水平侧压力 `p_h_max`（kPa）
    pub max_horizontal_pressure_kpa: f64,
    /// 筒仓底部竖向压力 `p_v_max`（kPa）
    pub max_vertical_pressure_kpa: f64,
    /// 推荐仓壁名义厚度（mm）
    pub recommended_shell_thickness_mm: f64,
    /// 卸料锥斗半顶角（度，越陡越防架桥）
    pub hopper_half_angle_deg: f64,
}

/// 工业料仓计算引擎
pub struct SiloEngine;

impl SiloEngine {
    /// 执行 Janssen 侧压力、容积、物料重与仓壁厚初算
    #[must_use]
    pub fn calculate(input: &SiloDesignInput) -> SiloCalcResult {
        let d_m = (input.diameter_mm / 1000.0).max(0.5);
        let h_cyl_m = (input.cylinder_height_mm / 1000.0).max(0.5);
        let h_hop_m = (input.hopper_height_mm / 1000.0).max(0.2);
        let d_out_m = (input.outlet_diameter_mm / 1000.0).clamp(0.1, d_m * 0.8);

        let r1 = d_m * 0.5;
        let r2 = d_out_m * 0.5;
        let vol_cyl = PI * r1 * r1 * h_cyl_m;
        let vol_hop = (PI * h_hop_m / 3.0) * (r1 * r1 + r1 * r2 + r2 * r2);
        let total_volume_m3 = vol_cyl + vol_hop;
        let max_stored_mass_kg = total_volume_m3 * input.bulk_density_kg_m3.max(100.0);

        // Janssen 深仓侧压力公式（kPa）
        let gamma_kn_m3 = input.bulk_density_kg_m3.max(100.0) * 9.806_65 / 1000.0;
        let r_h = d_m * 0.25;
        let mu = input.wall_friction_mu.clamp(0.1, 0.9);
        let k = input.lateral_pressure_ratio_k.clamp(0.2, 0.9);

        let p_h_max_kpa = (gamma_kn_m3 * r_h / mu) * (1.0 - (-mu * k * h_cyl_m / r_h).exp());
        let p_v_max_kpa = p_h_max_kpa / k;

        // 仓壁环向拉力壁厚初算（MPa）
        let p_h_mpa = p_h_max_kpa / 1000.0;
        let calc_thk = (p_h_mpa * input.diameter_mm) / (2.0 * input.allowable_stress_mpa.max(60.0) * 0.85);
        let recommended_shell_thickness_mm =
            StrengthEstimator::round_up_plate_thickness((calc_thk + input.wear_allowance_mm.max(0.0)).max(6.0));

        let hopper_half_angle_deg = ((r1 - r2) / h_hop_m).atan().to_degrees();

        SiloCalcResult {
            total_volume_m3,
            max_stored_mass_kg,
            max_horizontal_pressure_kpa: p_h_max_kpa,
            max_vertical_pressure_kpa: p_v_max_kpa,
            recommended_shell_thickness_mm,
            hopper_half_angle_deg,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn janssen_silo_pressure_stays_below_hydrostatic_and_volume_matches() {
        let inp = SiloDesignInput::default();
        let res = SiloEngine::calculate(&inp);
        assert!(res.total_volume_m3 > 195.0 && res.total_volume_m3 < 210.0);
        // Janssen 侧压力因仓壁摩擦承载，严格小于无摩擦静液压力 k*γ*H
        let hydro_kpa =
            inp.lateral_pressure_ratio_k * (inp.bulk_density_kg_m3 * 9.806_65 / 1000.0) * 9.0;
        assert!(res.max_horizontal_pressure_kpa > 0.0);
        assert!(res.max_horizontal_pressure_kpa < hydro_kpa);
        assert!(res.hopper_half_angle_deg > 25.0 && res.hopper_half_angle_deg < 45.0);
    }
}
