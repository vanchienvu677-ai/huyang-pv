//! Phase 3 绕管式换热器（Spiral-Wound Heat Exchanger, SWHE）多层螺旋缠绕几何与传热面积计算引擎
//!
//! 依据绕管换热器多层交替螺旋缠绕几何关系（相邻层旋向相反、径向层距 `S_r`、轴向管心距 `S_a`、缠绕角 `α`）：
//! - 第 `k` 层缠绕半径 `R_k = R_core + (k - 0.5) * S_r`
//! - 单层管数 `N_k = floor(2·π·R_k·sin(α) / S_a)`
//! - 单管螺旋展开长 `L_tube = H_bundle / sin(α)`（各层等长控制阻力均衡时微调缠绕角，此处给基准恒角解析模型）

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// 绕管换热器设计输入参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WoundTubeInput {
    /// 壳体内径 Di（mm）
    pub shell_inner_diameter_mm: f64,
    /// 中心芯筒外径 D_core（mm）
    pub core_outer_diameter_mm: f64,
    /// 绕管换热管外径 d_o（mm，常用 10 / 12 / 14 / 16）
    pub tube_od_mm: f64,
    /// 绕管壁厚 t_tube（mm）
    pub tube_wall_mm: f64,
    /// 有效缠绕管束高度 H_bundle（mm）
    pub bundle_height_mm: f64,
    /// 径向层间距 S_r（mm，通常为 `d_o + 垫条厚`）
    pub radial_pitch_mm: f64,
    /// 轴向同层管心距 S_a（mm）
    pub axial_pitch_mm: f64,
    /// 基准螺旋缠绕升角 α（度，常用 8°~18°）
    pub helix_angle_deg: f64,
    /// 换热管材料密度（kg/m³，奥氏体不锈钢常用 7930）
    pub tube_density_kg_m3: f64,
}

impl Default for WoundTubeInput {
    fn default() -> Self {
        Self {
            shell_inner_diameter_mm: 1600.0,
            core_outer_diameter_mm: 325.0,
            tube_od_mm: 14.0,
            tube_wall_mm: 1.5,
            bundle_height_mm: 6500.0,
            radial_pitch_mm: 18.0,
            axial_pitch_mm: 19.0,
            helix_angle_deg: 12.0,
            tube_density_kg_m3: 7930.0,
        }
    }
}

/// 单层螺旋缠绕统计
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WoundLayerSpec {
    /// 层号（从内向外 1, 2, ...）
    pub layer_index: u32,
    /// 该层旋向（`"右旋"` / `"左旋"` 交替）
    pub winding_direction: String,
    /// 该层平均缠绕直径（mm）
    pub mean_diameter_mm: f64,
    /// 该层并绕管根数
    pub tube_count: u32,
    /// 单根管螺旋展开长度（m）
    pub tube_length_m: f64,
    /// 该层外表面换热面积（m²）
    pub heat_transfer_area_m2: f64,
}

/// 绕管换热器计算结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WoundTubeCalcResult {
    /// 总缠绕层数
    pub layer_count: u32,
    /// 总缠绕管根数
    pub total_tube_count: u32,
    /// 总换热管展开长度（m）
    pub total_tube_length_m: f64,
    /// 总外表面换热面积（m²）
    pub total_heat_transfer_area_m2: f64,
    /// 管束金属总净重（kg）
    pub tube_bundle_weight_kg: f64,
    /// 各层缠绕明细
    pub layers: Vec<WoundLayerSpec>,
}

/// 绕管换热器计算引擎
pub struct WoundTubeEngine;

impl WoundTubeEngine {
    /// 计算绕管换热器各层缠绕参数、总传热面积与管束重量
    #[must_use]
    pub fn calculate(input: &WoundTubeInput) -> WoundTubeCalcResult {
        let di = input.shell_inner_diameter_mm.max(400.0);
        let d_core = input.core_outer_diameter_mm.clamp(100.0, di * 0.65);
        let sr = input.radial_pitch_mm.max(input.tube_od_mm + 2.0);
        let sa = input.axial_pitch_mm.max(input.tube_od_mm + 2.0);
        let alpha_rad = input.helix_angle_deg.clamp(4.0, 35.0).to_radians();
        let sin_a = alpha_rad.sin().max(0.05);

        // 壳壁预留 20mm 间隙
        let avail_radial = ((di - d_core) * 0.5 - 20.0).max(sr);
        let layer_count = ((avail_radial / sr).floor() as u32).max(1);

        let tube_len_m = (input.bundle_height_mm.max(500.0) / sin_a) / 1000.0;
        let tube_od_m = input.tube_od_mm.max(6.0) / 1000.0;
        let tube_id_m = (input.tube_od_mm - 2.0 * input.tube_wall_mm.max(0.5)).max(2.0) / 1000.0;
        let tube_sec_m2 = 0.25 * PI * (tube_od_m * tube_od_m - tube_id_m * tube_id_m);

        let mut layers = Vec::with_capacity(layer_count as usize);
        let mut total_tube_count = 0_u32;
        let mut total_tube_length_m = 0.0_f64;
        let mut total_area_m2 = 0.0_f64;

        for k in 1..=layer_count {
            let mean_dia = d_core + (2.0 * f64::from(k) - 1.0) * sr;
            let n_k = ((PI * mean_dia * sin_a) / sa).floor().max(1.0) as u32;
            let layer_len = f64::from(n_k) * tube_len_m;
            let layer_area = layer_len * PI * tube_od_m;

            total_tube_count = total_tube_count.saturating_add(n_k);
            total_tube_length_m += layer_len;
            total_area_m2 += layer_area;

            layers.push(WoundLayerSpec {
                layer_index: k,
                winding_direction: if k % 2 == 1 {
                    "右旋".to_string()
                } else {
                    "左旋".to_string()
                },
                mean_diameter_mm: mean_dia,
                tube_count: n_k,
                tube_length_m: tube_len_m,
                heat_transfer_area_m2: layer_area,
            });
        }

        let tube_bundle_weight_kg =
            total_tube_length_m * tube_sec_m2 * input.tube_density_kg_m3.max(7700.0);

        WoundTubeCalcResult {
            layer_count,
            total_tube_count,
            total_tube_length_m,
            total_heat_transfer_area_m2: total_area_m2,
            tube_bundle_weight_kg,
            layers,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wound_tube_layers_alternate_direction_and_accumulate_area() {
        let res = WoundTubeEngine::calculate(&WoundTubeInput::default());
        assert!(res.layer_count >= 25);
        assert!(res.total_tube_count >= 500);
        assert!(res.total_heat_transfer_area_m2 > 500.0);
        assert!(res.tube_bundle_weight_kg > 5000.0);
        assert_eq!(res.layers[0].winding_direction, "右旋");
        assert_eq!(res.layers[1].winding_direction, "左旋");
    }
}
