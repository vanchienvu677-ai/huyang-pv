//! GB 50341-2014 立式圆筒形钢制焊接油罐/常压储罐计算与罐底排版引擎
//!
//! - 变壁厚圈板逐圈定点法（One-Foot Method）：
//!   - 设计工况：`t_d = 4.9 * D_m * (H_m - 0.3) * ρ_rel / [σ]_d + C`
//!   - 充水试压工况：`t_t = 4.9 * D_m * (H_m - 0.3) / [σ]_t`
//! - 罐底板排版（中幅板 + 边缘弓形板面积与理论重量估算）
//! - 拱顶 / 锥顶几何与容积计算

use crate::compliance::StrengthEstimator;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// 立式常压储罐罐顶形式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum StorageTankRoofType {
    /// 自支撑球冠拱顶（常用曲率半径 R = 0.8~1.2 * D）
    #[default]
    SelfSupportedDome,
    /// 自支撑锥顶（常用坡度 1:6 ~ 1:16）
    SelfSupportedCone,
}

/// GB 50341 立式常压储罐设计输入参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StorageTankDesignInput {
    /// 罐体内径 D（mm）
    pub diameter_mm: f64,
    /// 罐壁总高 H（mm）
    pub total_height_mm: f64,
    /// 单圈钢板有效幅宽（mm，常用 1500 / 1800 / 2000）
    pub course_width_mm: f64,
    /// 介质密度（kg/m³，计算相对密度时相对水 1000 kg/m³）
    pub fluid_density_kg_m3: f64,
    /// 设计工况许用应力 `[σ]_d`（MPa）
    pub design_allowable_stress_mpa: f64,
    /// 充水试压工况许用应力 `[σ]_t`（MPa）
    pub test_allowable_stress_mpa: f64,
    /// 腐蚀裕量 C（mm）
    pub corrosion_allowance_mm: f64,
    /// 钢材密度（kg/m³，碳钢 7850）
    pub steel_density_kg_m3: f64,
    /// 罐顶形式
    pub roof_type: StorageTankRoofType,
    /// 拱顶曲率半径系数（R / D，默认 1.0）或锥顶坡高系数（h / D，默认 0.1）
    pub roof_shape_factor: f64,
}

impl Default for StorageTankDesignInput {
    fn default() -> Self {
        Self {
            diameter_mm: 9000.0,
            total_height_mm: 8000.0,
            course_width_mm: 2000.0,
            fluid_density_kg_m3: 1000.0,
            design_allowable_stress_mpa: 160.0,
            test_allowable_stress_mpa: 185.0,
            corrosion_allowance_mm: 1.5,
            steel_density_kg_m3: 7850.0,
            roof_type: StorageTankRoofType::SelfSupportedDome,
            roof_shape_factor: 1.0,
        }
    }
}

/// 单圈变壁厚罐壁计算结果（自下而上第 1 圈起）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TankShellCourseCalc {
    /// 圈号（1 = 最底圈）
    pub course_no: u32,
    /// 本圈高度（mm）
    pub height_mm: f64,
    /// 距液面顶部计算液柱高 H（mm）
    pub liquid_head_mm: f64,
    /// 设计工况计算厚度（mm）
    pub design_thickness_mm: f64,
    /// 试水工况计算厚度（mm）
    pub test_thickness_mm: f64,
    /// 圆整后推荐名义厚度（mm，满足最小壁厚保护）
    pub nominal_thickness_mm: f64,
    /// 本圈壁板净重（kg）
    pub weight_kg: f64,
}

/// 罐底排版计算摘要（中幅板 + 边缘弓形板）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TankBottomLayoutCalc {
    /// 罐底外径（mm，含边缘伸出余量）
    pub bottom_outer_diameter_mm: f64,
    /// 推荐中幅板厚度（mm）
    pub center_plate_thickness_mm: f64,
    /// 推荐边缘弓形板厚度（mm）
    pub annular_plate_thickness_mm: f64,
    /// 边缘环板宽度（mm）
    pub annular_ring_width_mm: f64,
    /// 罐底总面积（m²）
    pub total_area_m2: f64,
    /// 罐底金属净重（kg）
    pub total_weight_kg: f64,
}

/// 罐顶几何与重量摘要
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TankRoofCalc {
    pub roof_type: StorageTankRoofType,
    /// 罐顶拱高/锥高（mm）
    pub rise_height_mm: f64,
    /// 推荐顶板名义厚度（mm）
    pub nominal_thickness_mm: f64,
    /// 顶板表面积（m²）
    pub surface_area_m2: f64,
    /// 顶板净重（kg）
    pub weight_kg: f64,
}

/// GB 50341 立式常压储罐完整计算结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StorageTankCalcResult {
    /// 名义几何容积（m³）
    pub nominal_volume_m3: f64,
    /// 各圈变壁厚计算表（自下而上）
    pub courses: Vec<TankShellCourseCalc>,
    /// 罐底排版摘要
    pub bottom: TankBottomLayoutCalc,
    /// 罐顶计算摘要
    pub roof: TankRoofCalc,
    /// 储罐金属总净重（罐底 + 罐壁 + 罐顶，kg）
    pub total_steel_weight_kg: f64,
}

/// GB 50341 立式常压储罐计算引擎
pub struct StorageTankEngine;

impl StorageTankEngine {
    /// 按 GB 50341 定点法执行立式常压储罐圈板壁厚、罐底排版与罐顶核算
    #[must_use]
    pub fn calculate(input: &StorageTankDesignInput) -> StorageTankCalcResult {
        let d_mm = input.diameter_mm.max(1000.0);
        let h_mm = input.total_height_mm.max(1000.0);
        let cw_mm = input.course_width_mm.clamp(1000.0, 3000.0);
        let d_m = d_mm / 1000.0;
        let rho_rel = (input.fluid_density_kg_m3 / 1000.0).max(1.0);
        let s_d = input.design_allowable_stress_mpa.max(80.0);
        let s_t = input.test_allowable_stress_mpa.max(100.0);
        let corr = input.corrosion_allowance_mm.max(0.0);
        let steel_rho = input.steel_density_kg_m3.max(7700.0);

        // GB 50341 最小名义壁厚保护（按罐径分级）
        let min_shell_thk = if d_m < 15.0 {
            5.0
        } else if d_m < 36.0 {
            6.0
        } else if d_m <= 60.0 {
            8.0
        } else {
            10.0
        };

        let n_courses = ((h_mm / cw_mm).ceil() as u32).max(1);
        let mut courses = Vec::with_capacity(n_courses as usize);
        let mut remaining_h = h_mm;

        for idx in 0..n_courses {
            let course_h = remaining_h.min(cw_mm);
            let liquid_head_m = remaining_h / 1000.0;
            let eff_h = (liquid_head_m - 0.3).max(0.1);

            let t_d = (4.9 * d_m * eff_h * rho_rel) / s_d + corr;
            let t_t = (4.9 * d_m * eff_h) / s_t;
            let req = t_d.max(t_t).max(min_shell_thk);
            let nom = StrengthEstimator::round_up_plate_thickness(req);

            let wt =
                PI * ((d_mm + nom) / 1000.0) * (course_h / 1000.0) * (nom / 1000.0) * steel_rho;
            courses.push(TankShellCourseCalc {
                course_no: idx + 1,
                height_mm: course_h,
                liquid_head_mm: remaining_h,
                design_thickness_mm: t_d,
                test_thickness_mm: t_t,
                nominal_thickness_mm: nom,
                weight_kg: wt,
            });
            remaining_h = (remaining_h - course_h).max(0.0);
        }

        // 罐底排版：外径加 100mm 边缘伸出余量
        let bot_od = d_mm + 100.0;
        let center_nom_thk = StrengthEstimator::round_up_plate_thickness((6.0 + corr).max(6.0));
        let first_course_thk = courses
            .first()
            .map(|c| c.nominal_thickness_mm)
            .unwrap_or(6.0);
        let annular_thk =
            StrengthEstimator::round_up_plate_thickness(first_course_thk.max(center_nom_thk));
        let annular_w = if d_m >= 12.5 { 1000.0 } else { 600.0 };
        let r_bot = bot_od / 2000.0;
        let r_inner = ((bot_od - 2.0 * annular_w).max(200.0)) / 2000.0;
        let total_bot_area = PI * r_bot * r_bot;
        let center_area = PI * r_inner * r_inner;
        let annular_area = (total_bot_area - center_area).max(0.0);
        let bot_weight = (center_area * (center_nom_thk / 1000.0)
            + annular_area * (annular_thk / 1000.0))
            * steel_rho;

        let bottom = TankBottomLayoutCalc {
            bottom_outer_diameter_mm: bot_od,
            center_plate_thickness_mm: center_nom_thk,
            annular_plate_thickness_mm: annular_thk,
            annular_ring_width_mm: annular_w,
            total_area_m2: total_bot_area,
            total_weight_kg: bot_weight,
        };

        // 罐顶计算
        let (rise_mm, roof_area) = match input.roof_type {
            StorageTankRoofType::SelfSupportedDome => {
                let r_sphere = (d_mm * input.roof_shape_factor.clamp(0.8, 1.5)).max(d_mm * 0.6);
                let half_d = d_mm * 0.5;
                let rise = r_sphere - (r_sphere * r_sphere - half_d * half_d).max(0.0).sqrt();
                let area = 2.0 * PI * (r_sphere / 1000.0) * (rise / 1000.0);
                (rise, area)
            }
            StorageTankRoofType::SelfSupportedCone => {
                let rise = d_mm * input.roof_shape_factor.clamp(0.06, 0.25);
                let r_m = d_m * 0.5;
                let slant = (r_m * r_m + (rise / 1000.0).powi(2)).sqrt();
                (rise, PI * r_m * slant)
            }
        };
        let roof_thk = StrengthEstimator::round_up_plate_thickness((5.0 + corr).max(5.0));
        let roof_wt = roof_area * (roof_thk / 1000.0) * steel_rho;
        let roof = TankRoofCalc {
            roof_type: input.roof_type,
            rise_height_mm: rise_mm,
            nominal_thickness_mm: roof_thk,
            surface_area_m2: roof_area,
            weight_kg: roof_wt,
        };

        let shell_weight: f64 = courses.iter().map(|c| c.weight_kg).sum();
        let nominal_volume_m3 = PI * (d_m * 0.5).powi(2) * (h_mm / 1000.0);
        let total_steel_weight_kg = shell_weight + bottom.total_weight_kg + roof.weight_kg;

        StorageTankCalcResult {
            nominal_volume_m3,
            courses,
            bottom,
            roof,
            total_steel_weight_kg,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gb50341_500m3_tank_produces_monotonic_course_thicknesses() {
        let res = StorageTankEngine::calculate(&StorageTankDesignInput::default());
        assert!(res.nominal_volume_m3 > 500.0 && res.nominal_volume_m3 < 520.0);
        assert_eq!(res.courses.len(), 4);
        // 底圈厚度必须大于等于顶圈厚度
        assert!(res.courses[0].nominal_thickness_mm >= res.courses[3].nominal_thickness_mm);
        assert!(res.total_steel_weight_kg > 10_000.0);
    }
}
