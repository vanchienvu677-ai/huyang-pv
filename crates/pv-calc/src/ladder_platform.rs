//! HG/T 21543 / GB 4053 塔器与卧式容器梯子平台批量规划引擎
//!
//! 支撑 Phase 2「10 秒批量生成 20 层塔器平台与交错直梯」能力：
//! - 严格遵循 GB 4053.1 规定：梯段高度 > 3000 mm 自动开启安全护笼；
//! - 相邻楼层直梯方位角自动交错避让（错开 35°，见 `batch_generate_tower_platforms`），防止检修通行干涉。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

fn default_ladder_standard() -> String {
    "HG/T 21543-2018".to_string()
}

/// 按所选执行标准返回默认直梯净宽（mm）
///
/// - 中石化 SEI `D-CV510901C-2024`（`LD5n`）：`500.0 mm`
/// - `HG/T 21543-2018` / `GB 4053.1-2009` 常规直梯：`450.0 mm`
#[must_use]
pub fn default_ladder_width_for_standard(standard_code: &str) -> f64 {
    if standard_code.to_ascii_uppercase().contains("D-CV510901C")
        || standard_code.contains("SEI")
    {
        500.0
    } else {
        450.0
    }
}

/// 按执行标准与平台标高返回护栏高度（mm）——批量规划与 GUI 弹窗共用唯一口径
///
/// 依据 GB 4053.3 / SEI D-CV510901C-2024：SEI 标准或平台标高 ≥ 20000mm 取 1200mm，其余 1050mm。
#[must_use]
pub fn guardrail_height_for_standard(standard_code: &str, elevation_mm: f64) -> f64 {
    let code = standard_code.to_ascii_uppercase();
    if code.contains("D-CV510901C") || code.contains("SEI") || elevation_mm >= 20_000.0 {
        1200.0
    } else {
        1050.0
    }
}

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
    /// 执行标准号（如 `"HG/T 21543-2018"` 或 `"D-CV510901C-2024"`，自动驱动默认梯宽）
    #[serde(default = "default_ladder_standard")]
    pub standard_code: String,
    /// 非标覆写梯宽（mm；`None` 时按 `standard_code` 自动取标准值）
    #[serde(default)]
    pub ladder_width_mm: Option<f64>,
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
            standard_code: default_ladder_standard(),
            ladder_width_mm: None,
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
        let start_elev = if cfg.start_elevation_mm.is_finite() {
            cfg.start_elevation_mm.max(0.0)
        } else {
            3200.0
        };
        let spacing = cfg.level_spacing_mm.clamp(2200.0, 8000.0);
        let width = cfg.platform_width_mm.clamp(600.0, 1800.0);
        let sweep = cfg.sweep_angle_deg.clamp(45.0, 360.0);
        let rail_h = cfg.guardrail_height_mm.clamp(1050.0, 1250.0);
        // GB 4053.1-2009 第 5.4.1 条：钢直梯内侧净宽 400mm~600mm
        let ladder_w = cfg
            .ladder_width_mm
            .unwrap_or_else(|| default_ladder_width_for_standard(&cfg.standard_code))
            .clamp(400.0, 600.0);

        let mut platforms = Vec::with_capacity(levels as usize);
        let mut ladders = Vec::with_capacity(levels as usize);

        let mut prev_elev = 0.0_f64;
        for i in 0..levels {
            let level_no = i + 1;
            let elev = start_elev + spacing * f64::from(i);
            let stagger = if i % 2 == 0 { 0.0 } else { 35.0 };
            let plat_start = (cfg.start_angle_deg + stagger).rem_euclid(360.0);

            platforms.push(PlannedPlatform {
                level_no,
                name: format!("塔器平台#{level_no} (EL+{elev:.0})"),
                elevation_mm: elev,
                start_angle_deg: plat_start,
                sweep_angle_deg: sweep,
                width_mm: width,
                guardrail_height_mm: guardrail_height_for_standard(&cfg.standard_code, elev)
                    .max(rail_h),
            });

            let ladder_h = (elev - prev_elev).max(1000.0);
            let ladder_angle = (plat_start + sweep * 0.5).rem_euclid(360.0);
            ladders.push(PlannedLadder {
                segment_no: level_no,
                name: format!("直梯#{level_no} ({prev_elev:.0}~{elev:.0})"),
                start_elevation_mm: prev_elev,
                end_elevation_mm: elev,
                angle_deg: ladder_angle,
                width_mm: ladder_w,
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

    #[test]
    fn ladder_width_follows_selected_standard_and_allows_override() {
        let sei_cfg = TowerPlatformBatchConfig {
            levels: 2,
            standard_code: "D-CV510901C-2024".to_string(),
            ..Default::default()
        };
        let sei_plan = LadderPlatformPlanner::batch_generate_tower_platforms(&sei_cfg);
        assert!((sei_plan.ladders[0].width_mm - 500.0).abs() < 1e-6);

        let hg_cfg = TowerPlatformBatchConfig {
            levels: 2,
            standard_code: "HG/T 21543-2018".to_string(),
            ..Default::default()
        };
        let hg_plan = LadderPlatformPlanner::batch_generate_tower_platforms(&hg_cfg);
        assert!((hg_plan.ladders[0].width_mm - 450.0).abs() < 1e-6);

        let custom_cfg = TowerPlatformBatchConfig {
            levels: 1,
            ladder_width_mm: Some(520.0),
            ..Default::default()
        };
        let custom_plan = LadderPlatformPlanner::batch_generate_tower_platforms(&custom_cfg);
        assert!((custom_plan.ladders[0].width_mm - 520.0).abs() < 1e-6);
    }
}
