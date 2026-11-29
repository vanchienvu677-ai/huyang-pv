//! GB/T 12337 钢制球形储罐壁厚初算与橘瓣/混合式瓜瓣展开尺寸引擎

use crate::compliance::StrengthEstimator;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// 球罐设计输入参数（GB/T 12337）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SphericalTankInput {
    /// 球壳内径 Di（mm）
    pub inner_diameter_mm: f64,
    /// 设计压力 p（MPa）
    pub design_pressure_mpa: f64,
    /// 材料设计温度许用应力 `[σ]^t`（MPa）
    pub allowable_stress_mpa: f64,
    /// 焊接接头系数 φ（球罐 100% 探伤常取 1.0）
    pub joint_efficiency: f64,
    /// 腐蚀裕量 C2（mm）
    pub corrosion_allowance_mm: f64,
    /// 钢板负偏差 C1（mm）
    pub mill_tolerance_mm: f64,
    /// 球壳分带数（3 带：极带+赤道带；5 带：上下极+上下温带+赤道带）
    pub band_count: u32,
    /// 赤道带瓜瓣片数（常用 12 / 16 / 20 / 24）
    pub equator_petals: u32,
    /// 钢材密度（kg/m³）
    pub steel_density_kg_m3: f64,
}

impl Default for SphericalTankInput {
    fn default() -> Self {
        Self {
            inner_diameter_mm: 9100.0,
            design_pressure_mpa: 2.16,
            allowable_stress_mpa: 196.0,
            joint_efficiency: 1.0,
            corrosion_allowance_mm: 2.0,
            mill_tolerance_mm: 0.8,
            band_count: 3,
            equator_petals: 16,
            steel_density_kg_m3: 7850.0,
        }
    }
}

/// 单带球壳瓜瓣几何下料尺寸摘要
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SpherePetalBandSpec {
    /// 带区名称（如 `"赤道带"` / `"上温带"` / `"下温带"` / `"上极带"` / `"下极带"`）
    pub band_name: String,
    /// 该带球壳片数
    pub petal_count: u32,
    /// 纬度下界（度，赤道为 0°）
    pub lat_min_deg: f64,
    /// 纬度上界（度）
    pub lat_max_deg: f64,
    /// 经向弧长（mm）
    pub meridian_arc_mm: f64,
    /// 最大纬向宽弧长（mm）
    pub max_latitude_arc_mm: f64,
    /// 单瓣理论净重（kg）
    pub unit_weight_kg: f64,
}

/// GB/T 12337 球罐计算结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SphericalTankCalcResult {
    /// 名义几何容积（m³）
    pub volume_m3: f64,
    /// 计算厚度 δ（mm）：`p·Di / (4·[σ]^t·φ - p)`
    pub calculated_thickness_mm: f64,
    /// 圆整后推荐名义壁厚 δn（mm）
    pub nominal_thickness_mm: f64,
    /// 球壳总外表面积（m²）
    pub outer_area_m2: f64,
    /// 球壳金属总净重（kg）
    pub shell_weight_kg: f64,
    /// 各带瓜瓣尺寸表
    pub bands: Vec<SpherePetalBandSpec>,
    /// 瓜瓣总片数
    pub total_petals: u32,
}

/// GB/T 12337 球罐计算引擎
pub struct SphericalTankEngine;

impl SphericalTankEngine {
    /// 计算球壳壁厚、容积、总重与各带瓜瓣展开尺寸表
    #[must_use]
    pub fn calculate(input: &SphericalTankInput) -> SphericalTankCalcResult {
        let di = input.inner_diameter_mm.max(2000.0);
        let p = input.design_pressure_mpa.max(0.0);
        let denom =
            (4.0 * input.allowable_stress_mpa.max(80.0) * input.joint_efficiency.clamp(0.5, 1.0)
                - p)
                .max(1.0);
        let calc_thk = (p * di) / denom;
        let req_thk =
            calc_thk + input.corrosion_allowance_mm.max(0.0) + input.mill_tolerance_mm.max(0.0);
        let nom_thk = StrengthEstimator::round_up_plate_thickness(req_thk.max(12.0));

        let ri_m = di / 2000.0;
        let ro_m = (di + 2.0 * nom_thk) / 2000.0;
        let r_mid_mm = di * 0.5 + nom_thk * 0.5;
        let volume_m3 = (4.0 / 3.0) * PI * ri_m.powi(3);
        let outer_area_m2 = 4.0 * PI * ro_m * ro_m;
        let solid_vol_m3 = (4.0 / 3.0) * PI * (ro_m.powi(3) - ri_m.powi(3));
        let shell_weight_kg = solid_vol_m3 * input.steel_density_kg_m3.max(7700.0);

        let eq_petals = input.equator_petals.clamp(8, 36);
        let band_defs: Vec<(&str, f64, f64, u32)> = if input.band_count >= 5 {
            let temp_p = (eq_petals / 2).max(6);
            vec![
                ("上极带", 65.0, 90.0, 3),
                ("上温带", 25.0, 65.0, temp_p),
                ("赤道带", -25.0, 25.0, eq_petals),
                ("下温带", -65.0, -25.0, temp_p),
                ("下极带", -90.0, -65.0, 3),
            ]
        } else {
            vec![
                ("上极带", 35.0, 90.0, 6),
                ("赤道带", -35.0, 35.0, eq_petals),
                ("下极带", -90.0, -35.0, 6),
            ]
        };

        let mut bands = Vec::with_capacity(band_defs.len());
        let mut total_petals = 0_u32;
        for (name, lat_lo, lat_hi, cnt) in band_defs {
            let meridian_arc = r_mid_mm * (lat_hi - lat_lo).abs().to_radians();
            // 跨赤道带（lat_lo <= 0 <= lat_hi）的最大纬向弧宽位于赤道 0°（cos(0)=1.0）
            let max_cos = if lat_lo <= 0.0 && lat_hi >= 0.0 {
                1.0
            } else {
                lat_lo
                    .to_radians()
                    .cos()
                    .max(lat_hi.to_radians().cos())
                    .max(0.2)
            };
            let max_lat_arc = (2.0 * PI * r_mid_mm * max_cos) / f64::from(cnt);
            // 球带面积占比 = 0.5 * (sin(hi) - sin(lo))
            let area_frac = 0.5 * (lat_hi.to_radians().sin() - lat_lo.to_radians().sin()).abs();
            let unit_wt = (shell_weight_kg * area_frac) / f64::from(cnt);
            total_petals += cnt;
            bands.push(SpherePetalBandSpec {
                band_name: name.to_string(),
                petal_count: cnt,
                lat_min_deg: lat_lo,
                lat_max_deg: lat_hi,
                meridian_arc_mm: meridian_arc,
                max_latitude_arc_mm: max_lat_arc,
                unit_weight_kg: unit_wt,
            });
        }

        SphericalTankCalcResult {
            volume_m3,
            calculated_thickness_mm: calc_thk,
            nominal_thickness_mm: nom_thk,
            outer_area_m2,
            shell_weight_kg,
            bands,
            total_petals,
        }
    }

    /// 导出瓜瓣尺寸 CSV 文本（供 Excel 打开排料）
    #[must_use]
    pub fn export_petals_csv(result: &SphericalTankCalcResult) -> String {
        let mut out = String::from(
            "带区,片数,纬度下界(°),纬度上界(°),经向弧长(mm),最大纬向弧宽(mm),单瓣重(kg)\n",
        );
        for b in &result.bands {
            out.push_str(&format!(
                "{},{},{:.1},{:.1},{:.1},{:.1},{:.1}\n",
                b.band_name,
                b.petal_count,
                b.lat_min_deg,
                b.lat_max_deg,
                b.meridian_arc_mm,
                b.max_latitude_arc_mm,
                b.unit_weight_kg
            ));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gb12337_400m3_sphere_thickness_and_petal_weights_conserve_shell_weight() {
        let res = SphericalTankEngine::calculate(&SphericalTankInput::default());
        assert!(res.volume_m3 > 390.0 && res.volume_m3 < 405.0);
        // p=2.16, Di=9100, [σ]=196, φ=1.0 -> δ = 25.13mm -> 加裕量后名义厚度 28~30mm
        assert!(res.calculated_thickness_mm > 24.0 && res.calculated_thickness_mm < 26.5);
        let sum_band_wt: f64 = res
            .bands
            .iter()
            .map(|b| b.unit_weight_kg * f64::from(b.petal_count))
            .sum();
        assert!((sum_band_wt - res.shell_weight_kg).abs() < 1e-3);
        let csv = SphericalTankEngine::export_petals_csv(&res);
        assert!(csv.contains("赤道带"));
        // 回归：赤道带跨 0° 纬线，最大纬向弧宽应按赤道 cos(0°)=1.0 计算
        let eq = res.bands.iter().find(|b| b.band_name == "赤道带");
        assert!(eq.is_some());
        if let Some(eq_band) = eq {
            let r_mid = (9100.0 + res.nominal_thickness_mm) * 0.5;
            let expected_arc = (2.0 * PI * r_mid) / f64::from(eq_band.petal_count);
            assert!((eq_band.max_latitude_arc_mm - expected_arc).abs() < 1e-3);
        }
    }
}
