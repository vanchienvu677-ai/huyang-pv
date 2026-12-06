//! SH/T 3097-2017《石油化工静电接地设计规范》静电极值与接地件规格表。
//!
//! 数值逐条复核自原文文本层与整页目读（打印页 4~6）：接地电阻三级限值（4.3.1）、
//! 静电接地端子型式（4.4.3）、专用金属接地板设置（4.4.4）、静电接地支线与连接线
//! 最小规格（表4.5.1）、干线与接地体用钢材最小规格（表4.7.1）、复合型防腐接地
//! 材料最小规格（表4.7.2）、连接搭接要求（4.8.2）、固定设备接地点（5.1）。
//! 接地板截面与长度均为"不宜小于/宜为"的推荐值口径（原文用词如实保留于注释）。

use serde::{Deserialize, Serialize};

/// 标准编号
pub const SHT3097_2017: &str = "SH/T 3097-2017";

/// 录入核验旗：全部数值经文本层直读与整页目读逐行互证。
pub const STATIC_EARTHING_TRANSCRIPTION_REVIEWED: bool = true;

// ---------- 4.3 静电接地系统接地电阻限值 ----------

/// 静电接地系统静电接地电阻值上限（4.3.1：不应大于 10^6 Ω）
pub const SYSTEM_RESISTANCE_MAX_OHM: f64 = 1_000_000.0;
/// 专设静电接地体对地电阻值上限（4.3.1：不应大于 100 Ω）
pub const DEDICATED_EARTHER_MAX_OHM: f64 = 100.0;
/// 山区等土壤电阻率较高地区专设接地体对地电阻值上限（4.3.1：不应大于 1000 Ω）
pub const MOUNTAIN_SOIL_EARTHER_MAX_OHM: f64 = 1000.0;

// ---------- 4.4.4 专用金属接地板 ----------

/// 管道静电接地引下线用金属接地板最小截面（4.4.4 c：不宜小于 50 mm×10 mm）
pub const PIPE_DOWN_LEAD_PLATE_SECTION_MM: (f64, f64) = (50.0, 10.0);
/// 管道跨接用金属接地板最小截面（4.4.4 c：不宜小于 50 mm×6 mm）
pub const PIPE_BONDING_PLATE_SECTION_MM: (f64, f64) = (50.0, 6.0);
/// 金属接地板最小有效长度（4.4.4 c/d：宜为 60 mm）
pub const PLATE_MIN_EFFECTIVE_LENGTH_MM: f64 = 60.0;
/// 管道有保温层时接地板应伸出保温层外的长度（4.4.4 c：60 mm）
pub const PIPE_PLATE_INSULATION_PROTRUDE_MM: f64 = 60.0;
/// 设备接地用金属接地板最小截面（4.4.4 d：不宜小于 50 mm×10 mm）
pub const EQUIPMENT_PLATE_SECTION_MM: (f64, f64) = (50.0, 10.0);
/// 小型设备接地板最小有效长度（4.4.4 d：宜为 60 mm）
pub const EQUIPMENT_PLATE_SMALL_LENGTH_MM: f64 = 60.0;
/// 大型设备接地板最小有效长度（4.4.4 d：宜为 110 mm）
pub const EQUIPMENT_PLATE_LARGE_LENGTH_MM: f64 = 110.0;
/// 设备有保温层时接地板应伸出保温层外的长度（4.4.4 d：60 mm 或 110 mm）
pub const EQUIPMENT_PLATE_INSULATION_PROTRUDE_MM: [f64; 2] = [60.0, 110.0];
/// 接地用螺栓最小规格（4.4.4 e：不应小于 M10）
pub const GROUNDING_BOLT_MIN_SPEC: &str = "M10";
/// 钢筋混凝土基础作静电接地体时预埋钢板规格（4.4.4 f：200 mm×200 mm×6 mm）
pub const FOUNDATION_EMBEDDED_PLATE_MM: (f64, f64, f64) = (200.0, 200.0, 6.0);

// ---------- 表4.5.1 静电接地支线、连接线的最小规格 ----------

/// 表4.5.1 的设备类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EarthingEquipmentKind {
    /// 固定设备
    Fixed,
    /// 大型移动设备
    LargeMobile,
    /// 一般移动设备
    GeneralMobile,
    /// 振动和频繁移动的器件
    Vibrating,
}

/// 表4.5.1 行：设备类型对应支线与连接线最小规格
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BranchWireSpecRow {
    /// 设备类型
    pub kind: EarthingEquipmentKind,
    /// 接地支线最小规格原文描述（固定设备为三种任选）
    pub branch_line_spec: &'static str,
    /// 支线铜芯最小截面积（mm²）
    pub branch_min_copper_area_mm2: f64,
    /// 连接线最小规格（表内为"—"时为 `None`）
    pub connector_spec: Option<&'static str>,
    /// 连接线铜芯最小截面积（mm²；无连接线要求时为 `None`）
    pub connector_min_copper_area_mm2: Option<f64>,
}

/// 表4.5.1 静电接地支线、连接线的最小规格（行归属逐行核录）
pub const BRANCH_WIRE_SPEC_TABLE: &[BranchWireSpecRow] = &[
    BranchWireSpecRow {
        kind: EarthingEquipmentKind::Fixed,
        branch_line_spec: "16mm² 多股铜芯电线；φ8mm 镀锌圆钢；12mm×4mm 镀锌扁钢（任选）",
        branch_min_copper_area_mm2: 16.0,
        connector_spec: Some("6mm² 铜芯软绞线或软铜编织线"),
        connector_min_copper_area_mm2: Some(6.0),
    },
    BranchWireSpecRow {
        kind: EarthingEquipmentKind::LargeMobile,
        branch_line_spec: "16mm² 铜芯软绞线或橡套铜芯软电缆",
        branch_min_copper_area_mm2: 16.0,
        connector_spec: None,
        connector_min_copper_area_mm2: None,
    },
    BranchWireSpecRow {
        kind: EarthingEquipmentKind::GeneralMobile,
        branch_line_spec: "10mm² 铜芯软绞线或橡套铜芯软电缆",
        branch_min_copper_area_mm2: 10.0,
        connector_spec: None,
        connector_min_copper_area_mm2: None,
    },
    BranchWireSpecRow {
        kind: EarthingEquipmentKind::Vibrating,
        branch_line_spec: "6mm² 铜芯软绞线",
        branch_min_copper_area_mm2: 6.0,
        connector_spec: None,
        connector_min_copper_area_mm2: None,
    },
];

/// 按设备类型查静电接地支线与连接线最小规格（表4.5.1）
#[must_use]
pub fn find_branch_wire_spec(kind: EarthingEquipmentKind) -> Option<&'static BranchWireSpecRow> {
    BRANCH_WIRE_SPEC_TABLE.iter().find(|r| r.kind == kind)
}

// ---------- 表4.7.1 干线和接地体用钢材最小规格 ----------

/// 扁钢最小截面积，地上（表4.7.1：100 mm²）
pub const FLAT_STEEL_MIN_SECTION_ABOVE_MM2: f64 = 100.0;
/// 扁钢最小截面积，地下（表4.7.1：160 mm²）
pub const FLAT_STEEL_MIN_SECTION_BELOW_MM2: f64 = 160.0;
/// 扁钢最小厚度（表4.7.1：地上、地下均 4 mm）
pub const FLAT_STEEL_MIN_THICKNESS_MM: f64 = 4.0;
/// 圆钢最小直径，地上（表4.7.1：φ12 mm）
pub const ROUND_STEEL_MIN_DIA_ABOVE_MM: f64 = 12.0;
/// 圆钢最小直径，地下（表4.7.1：φ14 mm）
pub const ROUND_STEEL_MIN_DIA_BELOW_MM: f64 = 14.0;
/// 角钢最小规格，地下（表4.7.1：50 mm×5 mm；地上原文为"—"）
pub const ANGLE_STEEL_MIN_SPEC_BELOW_MM: (f64, f64) = (50.0, 5.0);
/// 钢管最小直径，地下（表4.7.1：50 mm；地上原文为"—"）
pub const STEEL_PIPE_MIN_DIA_BELOW_MM: f64 = 50.0;

// ---------- 表4.7.2 复合型防腐接地材料最小规格 ----------

/// 复合型防腐扁钢最小截面积（表4.7.2：地上、地下均 100 mm²）
pub const COMPOSITE_FLAT_STEEL_MIN_SECTION_MM2: f64 = 100.0;
/// 复合型防腐扁钢最小厚度（表4.7.2：地上、地下均 4 mm）
pub const COMPOSITE_FLAT_STEEL_MIN_THICKNESS_MM: f64 = 4.0;
/// 复合型防腐圆钢最小直径（表4.7.2：地上、地下均 φ12 mm）
pub const COMPOSITE_ROUND_STEEL_MIN_DIA_MM: f64 = 12.0;
/// 复合型防腐角钢最小规格（表4.7.2：地上、地下均 50 mm×5 mm）
pub const COMPOSITE_ANGLE_STEEL_MIN_SPEC_MM: (f64, f64) = (50.0, 5.0);

// ---------- 4.8 静电接地的连接 ----------

/// 搭接焊长度为扁钢宽度的倍数（4.8.2 a：2 倍）
pub const LAP_WELD_FLAT_WIDTH_RATIO: f64 = 2.0;
/// 搭接焊长度为圆钢直径的倍数（4.8.2 a：6 倍）
pub const LAP_WELD_ROUND_DIA_RATIO: f64 = 6.0;

// ---------- 5.1 固定设备 ----------

/// 需设置不少于 2 处接地点的设备直径门槛（5.1.2：直径 ≥2.5 m）
pub const MULTI_GROUND_POINT_DIAMETER_M: f64 = 2.5;
/// 需设置不少于 2 处接地点的设备容积门槛（5.1.2：容积 ≥50 m³）
pub const MULTI_GROUND_POINT_VOLUME_M3: f64 = 50.0;
/// 接地点最少数量（5.1.2：不应少于 2 处，沿设备外围均匀布置）
pub const MIN_GROUNDING_POINTS: u32 = 2;
/// 接地点最大间距（5.1.2：不应大于 30 m）
pub const MAX_GROUNDING_POINT_SPACING_M: f64 = 30.0;
/// 有振动性能的固定设备振动部件接地用铜芯软绞线最小截面（5.1.3：不小于 6 mm²，
/// 严禁使用单股线）
pub const VIBRATING_PART_MIN_COPPER_AREA_MM2: f64 = 6.0;

/// 按设备直径与容积确定最少接地点数（5.1.2）。
///
/// 直径 ≥2.5 m 或容积 ≥50 m³ 时不应少于 2 处，其余按 1 处返回。
#[must_use]
pub fn min_grounding_points(diameter_m: f64, volume_m3: f64) -> u32 {
    if diameter_m >= MULTI_GROUND_POINT_DIAMETER_M || volume_m3 >= MULTI_GROUND_POINT_VOLUME_M3 {
        MIN_GROUNDING_POINTS
    } else {
        1
    }
}

#[cfg(test)]
mod static_earthing_tests {
    use super::*;

    #[test]
    fn resistance_limits_match_4_3_1() {
        assert_eq!(SYSTEM_RESISTANCE_MAX_OHM, 1_000_000.0);
        assert_eq!(DEDICATED_EARTHER_MAX_OHM, 100.0);
        assert_eq!(MOUNTAIN_SOIL_EARTHER_MAX_OHM, 1000.0);
    }

    #[test]
    fn branch_wire_table_matches_table_4_5_1() {
        let fixed = find_branch_wire_spec(EarthingEquipmentKind::Fixed);
        assert_eq!(fixed.map(|r| r.branch_min_copper_area_mm2), Some(16.0));
        assert_eq!(
            fixed.map(|r| r.connector_min_copper_area_mm2),
            Some(Some(6.0))
        );
        let large = find_branch_wire_spec(EarthingEquipmentKind::LargeMobile);
        assert_eq!(large.map(|r| r.branch_min_copper_area_mm2), Some(16.0));
        assert_eq!(large.map(|r| r.connector_spec), Some(None));
        let general = find_branch_wire_spec(EarthingEquipmentKind::GeneralMobile);
        assert_eq!(general.map(|r| r.branch_min_copper_area_mm2), Some(10.0));
        let vibrating = find_branch_wire_spec(EarthingEquipmentKind::Vibrating);
        assert_eq!(vibrating.map(|r| r.branch_min_copper_area_mm2), Some(6.0));
    }

    #[test]
    fn steel_specs_match_table_4_7() {
        assert_eq!(FLAT_STEEL_MIN_SECTION_ABOVE_MM2, 100.0);
        assert_eq!(FLAT_STEEL_MIN_SECTION_BELOW_MM2, 160.0);
        assert_eq!(ROUND_STEEL_MIN_DIA_ABOVE_MM, 12.0);
        assert_eq!(ROUND_STEEL_MIN_DIA_BELOW_MM, 14.0);
        assert_eq!(COMPOSITE_FLAT_STEEL_MIN_SECTION_MM2, 100.0);
        assert_eq!(COMPOSITE_ROUND_STEEL_MIN_DIA_MM, 12.0);
    }

    #[test]
    fn grounding_points_match_5_1_2() {
        // 直径 ≥2.5 m 或容积 ≥50 m³ → 2 处
        assert_eq!(min_grounding_points(2.5, 10.0), 2);
        assert_eq!(min_grounding_points(1.0, 50.0), 2);
        assert_eq!(min_grounding_points(3.0, 80.0), 2);
        // 均不足 → 1 处
        assert_eq!(min_grounding_points(2.4, 49.9), 1);
    }

    #[test]
    fn plate_and_lap_values_match_4_4_4_4_8_2() {
        assert_eq!(PIPE_BONDING_PLATE_SECTION_MM, (50.0, 6.0));
        assert_eq!(EQUIPMENT_PLATE_SECTION_MM, (50.0, 10.0));
        assert_eq!(EQUIPMENT_PLATE_SMALL_LENGTH_MM, 60.0);
        assert_eq!(EQUIPMENT_PLATE_LARGE_LENGTH_MM, 110.0);
        assert_eq!(FOUNDATION_EMBEDDED_PLATE_MM, (200.0, 200.0, 6.0));
        assert_eq!(LAP_WELD_FLAT_WIDTH_RATIO, 2.0);
        assert_eq!(LAP_WELD_ROUND_DIA_RATIO, 6.0);
    }
}
