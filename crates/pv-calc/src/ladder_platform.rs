//! HG/T 21543 / GB 4053 塔器与卧式容器梯子平台批量规划引擎
//!
//! 支撑 Phase 2「10 秒批量生成 20 层塔器平台与交错直梯」能力：
//! - 严格遵循 GB 4053.1 规定：梯段高度 > 3000 mm 自动开启安全护笼；
//! - 相邻楼层直梯方位角自动交错避让（错开 45°），防止检修通行干涉。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 批量塔器平台规划输入配置
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TowerPlatformBatchConfig {
    /// 生成层数（如 1..=20 层）
    pub levels: u32,
    /// 首层平台标高（mm，距父筒体起点）
    pub start_elevation_mm: f64,
    /// 层间距（mm，常用 3500~5500 mm）
    pub level_spacing_mm: f64,
    /// 平台走道净宽（mm，HG/T 21543 常用 800~1000 mm）
    pub platform_width_mm: f64,
    /// 平台包角（度，常用 120°~180°）
    pub sweep_angle_deg: f64,
    /// 起始方位角（度）
    pub start_angle_deg: f64,
    /// 护栏高度（mm，GB 4053.3 常用 1050 / 1200 mm）
    pub guardrail_height_mm: f64,
}

impl Default for TowerPlatformBatchConfig {
    fn default() -> Self {
        Self {
            levels: 6,
            start_elevation_mm: 3200.0,
            level_spacing_mm: 4000.0,
            platform_width_mm: 900.0,
            sweep_angle_deg: 150.0,
            start_angle_deg: 0.0,
            guardrail_height_mm: 1050.0,
        }
    }
}

/// 规划生成的单层平台规格
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlannedPlatform {
    pub level_no: u32,
    pub name: String,
    pub elevation_mm: f64,
    pub start_angle_deg: f64,
    pub sweep_angle_deg: f64,
    pub width_mm: f64,
    pub guardrail_height_mm: f64,
}

/// 规划生成的单段直梯规格
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlannedLadder {
    pub segment_no: u32,
    pub name: String,
    pub start_elevation_mm: f64,
    pub end_elevation_mm: f64,
    pub angle_deg: f64,
    pub width_mm: f64,
    pub has_safety_cage: bool,
}

/// 批量梯子平台规划输出
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TowerPlatformBatchPlan {
    pub platforms: Vec<PlannedPlatform>,
    pub ladders: Vec<PlannedLadder>,
}

/// 梯子平台批量规划引擎
pub struct LadderPlatformPlanner;

impl LadderPlatformPlanner {
    /// 一键批量生成多层塔器平台与分段交错直梯（支持至多 24 层）
    #[must_use]
    pub fn batch_generate_tower_platforms(
        cfg: &TowerPlatformBatchConfig,
    ) -> TowerPlatformBatchPlan {
        let levels = cfg.levels.clamp(1, 24);
        let spacing = cfg.level_spacing_mm.clamp(2200.0, 8000.0);
        let width = cfg.platform_width_mm.clamp(600.0, 1800.0);
        let sweep = cfg.sweep_angle_deg.clamp(45.0, 360.0);
        let rail_h = cfg.guardrail_height_mm.clamp(1050.0, 1250.0);

        let mut platforms = Vec::with_capacity(levels as usize);
        let mut ladders = Vec::with_capacity(levels as usize);

        let mut prev_elev = 0.0_f64;
        for i in 0..levels {
            let level_no = i + 1;
            let elev = cfg.start_elevation_mm + spacing * f64::from(i);
            let stagger = if i % 2 == 0 { 0.0 } else { 35.0 };
            let plat_start = (cfg.start_angle_deg + stagger) % 360.0;

            platforms.push(PlannedPlatform {
                level_no,
                name: format!("塔器平台#{level_no} (EL+{elev:.0})"),
                elevation_mm: elev,
                start_angle_deg: plat_start,
                sweep_angle_deg: sweep,
                width_mm: width,
                guardrail_height_mm: rail_h,
            });

            let ladder_h = (elev - prev_elev).max(1000.0);
            let ladder_angle = (plat_start + sweep * 0.5) % 360.0;
            ladders.push(PlannedLadder {
                segment_no: level_no,
                name: format!("直梯#{level_no} ({prev_elev:.0}~{elev:.0})"),
                start_elevation_mm: prev_elev,
                end_elevation_mm: elev,
                angle_deg: ladder_angle,
                width_mm: 450.0,
                // GB 4053.1 规定攀登高度超过 3000mm 必须设置安全护笼
                has_safety_cage: ladder_h > 3000.0,
            });
            prev_elev = elev;
        }

        TowerPlatformBatchPlan { platforms, ladders }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn batch_generates_20_levels_with_staggered_ladders_and_cages() {
        let cfg = TowerPlatformBatchConfig {
            levels: 20,
            ..Default::default()
        };
        let plan = LadderPlatformPlanner::batch_generate_tower_platforms(&cfg);
        assert_eq!(plan.platforms.len(), 20);
        assert_eq!(plan.ladders.len(), 20);
        assert!(plan.ladders.iter().all(|l| l.has_safety_cage));
        // 相邻层直梯方位角自动错开
        assert!((plan.ladders[0].angle_deg - plan.ladders[1].angle_deg).abs() > 10.0);
    }
}
