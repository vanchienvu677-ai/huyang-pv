//! GB 4053.3-2025《固定式金属梯及平台安全要求 第3部分：工业防护栏杆及平台》
//! 结构限值表。
//!
//! 数值逐条核录自原文文本层（发布 2025-12-31、实施 2027-01-01，代替
//! GB 4053.3-2009；本表按 2025 版录入，使用方应关注实施日期切换）。
//! 覆盖：一般要求（第4章）、防护栏杆结构要求（第5章）、平台结构要求（第6章）、
//! 自闭门（7.1）。荷载与限值均为标准值口径，均布与集中活荷载不同时作用（4.5 d）。

use serde::{Deserialize, Serialize};

/// 标准编号
pub const GB4053_3_2025: &str = "GB 4053.3-2025";

/// 录入核验旗：全部限值经文本层直读并经整页目读二次核验。
pub const GB4053_3_TRANSCRIPTION_REVIEWED: bool = true;

// ---------- 4.1/4.2 一般要求 ----------

/// 通行平台与水平面的最大倾角（4.1；工作平台和梯间平台应水平设置）
pub const WALKWAY_MAX_INCLINATION_DEG: f64 = 10.0;

/// 敞开边缘应设置防护栏杆的最小临空高度（4.2.1）
pub const GUARDRAIL_REQUIRED_CLEARANCE_MM: f64 = 1200.0;

// ---------- 4.4 防护栏杆荷载 ----------

/// 顶部横杆任意位置和方向集中活荷载标准值（4.4.1）
pub const TOP_RAIL_POINT_LOAD_KN: f64 = 0.89;
/// 顶部横杆均布活荷载标准值（4.4.1，与集中活荷载不同时作用）
pub const TOP_RAIL_UNIFORM_LOAD_KN_M: f64 = 0.70;
/// 顶部横杆挠度容许值为相邻立柱间距的 1/250（4.4.1）
pub const TOP_RAIL_DEFLECTION_SPAN_RATIO: f64 = 250.0;
/// 中间横杆、中间立杆、底部横杆各自单独承受的集中活荷载标准值（4.4.2）
pub const INTERMEDIATE_MEMBER_POINT_LOAD_KN: f64 = 0.22;
/// 中间杆件挠度容许值为跨度的 1/200（4.4.2）
pub const INTERMEDIATE_DEFLECTION_SPAN_RATIO: f64 = 200.0;
/// 立柱顶部位移容许值（4.4.3）
pub const POST_TOP_DISPLACEMENT_MAX_MM: f64 = 30.0;

// ---------- 4.5 平台荷载 ----------

/// 无设备或堆料区域均布活荷载标准值（4.5 a）
pub const PLATFORM_MIN_UNIFORM_LOAD_KN_M2: f64 = 2.0;
/// 任意边长 200 mm 正方形区域集中活荷载标准值（4.5 b）
pub const PLATFORM_POINT_LOAD_KN: f64 = 1.5;
/// 集中活荷载作用区域边长（4.5 b）
pub const PLATFORM_POINT_LOAD_PATCH_MM: f64 = 200.0;
/// 参观平台均布活荷载标准值（4.5 c）
pub const PLATFORM_VIEWING_MIN_UNIFORM_LOAD_KN_M2: f64 = 3.5;
/// 平台板挠度容许值 10 mm（4.5 e，与跨度 1/200 取较小值）
pub const PLATFORM_PLATE_DEFLECTION_MAX_MM: f64 = 10.0;
/// 平台板挠度跨度比 1/200（4.5 e）
pub const PLATFORM_PLATE_DEFLECTION_SPAN_RATIO: f64 = 200.0;

// ---------- 5.2 防护栏杆高度分档 ----------

/// 防护栏杆高度分档（5.2.1，按临空高度确定最小高度）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GuardrailHeightBand {
    /// 临空高度下界（mm，含）
    pub clearance_min_mm: f64,
    /// 临空高度上界（mm，不含；最高档为 `None` 表示无上界）
    pub clearance_max_mm: Option<f64>,
    /// 防护栏杆最小高度（mm）
    pub min_height_mm: f64,
}

/// 防护栏杆高度分档表（5.2.1：临空高度 <2 m → ≥900 mm；
/// ≥2 m 且 <20 m → ≥1050 mm；≥20 m → ≥1200 mm）
pub const GUARDRAIL_HEIGHT_BANDS: &[GuardrailHeightBand] = &[
    GuardrailHeightBand {
        clearance_min_mm: 0.0,
        clearance_max_mm: Some(2000.0),
        min_height_mm: 900.0,
    },
    GuardrailHeightBand {
        clearance_min_mm: 2000.0,
        clearance_max_mm: Some(20_000.0),
        min_height_mm: 1050.0,
    },
    GuardrailHeightBand {
        clearance_min_mm: 20_000.0,
        clearance_max_mm: None,
        min_height_mm: 1200.0,
    },
];

/// 按临空高度查防护栏杆最小高度（5.2.1）。临空高度不足 4.2.1 强制设置门槛
/// `GUARDRAIL_REQUIRED_CLEARANCE_MM` 时返回 `None`（是否设置按 4.2.2 风险判断）。
#[must_use]
pub fn find_guardrail_min_height(clearance_mm: f64) -> Option<f64> {
    if clearance_mm < GUARDRAIL_REQUIRED_CLEARANCE_MM {
        return None;
    }
    GUARDRAIL_HEIGHT_BANDS
        .iter()
        .find(|b| {
            clearance_mm >= b.clearance_min_mm
                && b.clearance_max_mm.is_none_or(|max| clearance_mm < max)
        })
        .map(|b| b.min_height_mm)
}

// ---------- 5.2.2 高度计算中的可踩踏凸起 ----------

/// 可踩踏局部凸起的最小宽度（5.2.2 c）
pub const STEPPABLE_RISE_MIN_WIDTH_MM: f64 = 220.0;
/// 可踩踏局部凸起的最大高度（5.2.2 c）
pub const STEPPABLE_RISE_MAX_HEIGHT_MM: f64 = 450.0;

// ---------- 5.3 立柱 ----------

/// 立柱最大间距（5.3.1）
pub const POST_MAX_SPACING_MM: f64 = 1000.0;
/// 立柱采用管材时最小壁厚（5.3.2）
pub const POST_TUBE_MIN_WALL_MM: f64 = 3.0;
/// 立柱采用角型或 T 型截面型材时最小壁厚（5.3.2）
pub const POST_ANGLE_T_SECTION_MIN_WALL_MM: f64 = 5.0;
/// 立柱采用板材时最小壁厚（5.3.2）
pub const POST_PLATE_MIN_WALL_MM: f64 = 6.0;

// ---------- 5.4 顶部横杆与扶手 ----------

/// 扶手圆管直径下限（5.4.2）
pub const HANDRAIL_TUBE_DIAMETER_MIN_MM: f64 = 30.0;
/// 扶手圆管直径上限（5.4.2）
pub const HANDRAIL_TUBE_DIAMETER_MAX_MM: f64 = 50.0;
/// 扶手非圆形截面外接圆直径上限（5.4.2）
pub const HANDRAIL_NONROUND_OUTER_DIAMETER_MAX_MM: f64 = 57.0;
/// 扶手非圆形截面圆角半径下限（5.4.2）
pub const HANDRAIL_NONROUND_FILLET_MIN_MM: f64 = 3.0;
/// 扶手管材最小壁厚（5.4.3）
pub const HANDRAIL_TUBE_MIN_WALL_MM: f64 = 2.0;
/// 扶手不倒圆时两立柱间净空距离下限（5.4.4 a）
pub const HANDRAIL_CLEAR_GAP_MIN_MM: f64 = 50.0;
/// 扶手不倒圆时两立柱间净空距离上限（5.4.4 a）
pub const HANDRAIL_CLEAR_GAP_MAX_MM: f64 = 120.0;
/// 扶手倒圆时两立柱间净空距离下限（5.4.4 b）
pub const HANDRAIL_ROUNDED_GAP_MIN_MM: f64 = 50.0;
/// 扶手倒圆时两立柱间净空距离上限（5.4.4 b）
pub const HANDRAIL_ROUNDED_GAP_MAX_MM: f64 = 80.0;
/// 扶手倒圆半径上限（5.4.4 b）
pub const HANDRAIL_ROUNDED_RADIUS_MAX_MM: f64 = 200.0;
/// 扶手外侧预留间隙下限（5.4.5）
pub const HANDRAIL_OUTER_CLEARANCE_MIN_MM: f64 = 75.0;

// ---------- 5.5 中间横杆与中间立杆 ----------

/// 中间横杆与上下方构件的竖向净距上限（5.5.1）
pub const INTERMEDIATE_RAIL_MAX_VERTICAL_GAP_MM: f64 = 500.0;
/// 中间立杆与相邻立杆或立柱的水平净距上限（5.5.2）
pub const INTERMEDIATE_POST_MAX_HORIZONTAL_GAP_MM: f64 = 180.0;

// ---------- 5.6 踢脚板 ----------

/// 踢脚板顶部在平台面之上最小高度（5.6.1）
pub const TOEBOARD_MIN_HEIGHT_MM: f64 = 100.0;
/// 踢脚板底部与平台面间隙上限（5.6.2；无排水排液要求时可不留空隙）
pub const TOEBOARD_MAX_BOTTOM_GAP_MM: f64 = 10.0;
/// 相邻防护栏杆踢脚板之间间隙上限（5.6.3）
pub const TOEBOARD_MAX_ADJACENT_GAP_MM: f64 = 25.0;
/// 踢脚板最小厚度（5.6.4）
pub const TOEBOARD_MIN_THICKNESS_MM: f64 = 2.0;

// ---------- 6.1/6.2 平台尺寸与上方空间 ----------

/// 单人偶尔通行的通行平台最小净宽度（6.1.2；"偶尔"指每年低于 30 天且每天低于 2 h）
pub const WALKWAY_MIN_WIDTH_MM: f64 = 500.0;
/// 其余通行平台最小净宽度（6.1.2）
pub const WALKWAY_GENERAL_MIN_WIDTH_MM: f64 = 750.0;
/// 通行平台顶部之下障碍物区高度（6.1.3）
pub const OBSTRUCTION_ZONE_HEIGHT_MM: f64 = 200.0;
/// 障碍物区内通行净宽度下限（6.1.3）
pub const OBSTRUCTION_ZONE_MIN_WIDTH_MM: f64 = 500.0;
/// 直梯梯间平台最小宽度（6.1.4，且不小于梯子宽度）
pub const LANDING_WIDTH_STRAIGHT_LADDER_MIN_MM: f64 = 700.0;
/// 斜梯梯间平台最小宽度（6.1.4，且不小于梯子宽度）
pub const LANDING_WIDTH_INCLINED_LADDER_MIN_MM: f64 = 760.0;
/// 直梯梯间平台行进方向最小长度（6.1.4，且不小于梯子宽度）
pub const LANDING_LENGTH_STRAIGHT_LADDER_MIN_MM: f64 = 700.0;
/// 斜梯梯间平台行进方向最小长度（6.1.4，且不小于梯子宽度）
pub const LANDING_LENGTH_INCLINED_LADDER_MIN_MM: f64 = 850.0;
/// 平台上方最小净空高度（6.2）
pub const HEADROOM_MIN_MM: f64 = 2000.0;
/// 作为疏散通道时平台上方最小净空高度（6.2）
pub const HEADROOM_ESCAPE_MIN_MM: f64 = 2100.0;

// ---------- 6.3 平台板 ----------

/// 相邻平台板上表面高度差上限（6.3.2；平台板不应相互搭接）
pub const PLATE_MAX_LEVEL_DIFF_MM: f64 = 4.0;
/// 荷载作用后平台板高度差上限（6.3.3）
pub const PLATE_MAX_LOADED_LEVEL_DIFF_MM: f64 = 4.0;
/// 相邻平台板间隙上限（6.3.4）
pub const PLATE_MAX_GAP_MM: f64 = 20.0;
/// 非作业场所上方格栅板净空间隙上限（6.3.5 a）
pub const GRATING_NONWORK_MAX_OPENING_MM: f64 = 35.0;
/// 作业场所上方格栅板横杆中心间距上限（6.3.5 b）
pub const GRATING_WORK_MAX_BAR_PITCH_MM: f64 = 100.0;
/// 作业场所上方格栅板净空间隙上限（6.3.5 b）
pub const GRATING_WORK_MAX_OPENING_MM: f64 = 25.0;

/// 平台板间隙防护分档（6.3.6）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GapProtectionBand {
    /// 间隙下界（mm，不含）
    pub gap_min_mm: f64,
    /// 间隙上界（mm，含；`None` 表示无上界即强制防护栏杆）
    pub gap_max_mm: Option<f64>,
    /// 填缝板应将间隙减小至（mm；强制防护栏杆档为 `None`）
    pub fill_to_mm: Option<f64>,
    /// 挡板最小安装高度（mm；无挡板要求档为 `None`）
    pub baffle_min_height_mm: Option<f64>,
    /// 是否要求安装扶手（6.3.6 b：安装挡板时应安装扶手或同等作用构件）
    pub handrail_required: bool,
    /// 是否强制安装防护栏杆（6.3.6 c：间隙大于 180 mm）
    pub guardrail_required: bool,
}

/// 平台板间隙防护分档表（6.3.6）
pub const GAP_PROTECTION_BANDS: &[GapProtectionBand] = &[
    GapProtectionBand {
        gap_min_mm: 25.0,
        gap_max_mm: Some(120.0),
        fill_to_mm: Some(25.0),
        baffle_min_height_mm: Some(50.0),
        handrail_required: false,
        guardrail_required: false,
    },
    GapProtectionBand {
        gap_min_mm: 120.0,
        gap_max_mm: Some(180.0),
        fill_to_mm: Some(25.0),
        baffle_min_height_mm: Some(100.0),
        handrail_required: true,
        guardrail_required: false,
    },
    GapProtectionBand {
        gap_min_mm: 180.0,
        gap_max_mm: None,
        fill_to_mm: None,
        baffle_min_height_mm: None,
        handrail_required: false,
        guardrail_required: true,
    },
];

/// 按平台板间隙查防护措施分档（6.3.6；间隙不大于 25 mm 无需本表措施时返回 `None`）
#[must_use]
pub fn find_gap_protection(gap_mm: f64) -> Option<&'static GapProtectionBand> {
    GAP_PROTECTION_BANDS
        .iter()
        .find(|b| gap_mm > b.gap_min_mm && b.gap_max_mm.is_none_or(|max| gap_mm <= max))
}

// ---------- 7.1 自闭门 ----------

/// 自闭门最小打开角度（7.1.2 d）
pub const SELF_CLOSING_GATE_MIN_OPEN_ANGLE_DEG: f64 = 90.0;
/// 自闭门底部距平台最小高度（7.1.2 h）
pub const SELF_CLOSING_GATE_BOTTOM_GAP_MIN_MM: f64 = 120.0;
/// 自闭门底部距平台最大高度（7.1.2 h）
pub const SELF_CLOSING_GATE_BOTTOM_GAP_MAX_MM: f64 = 500.0;

#[cfg(test)]
mod gb4053_tests {
    use super::*;

    #[test]
    fn guardrail_height_bands_match_5_2_1() {
        // 临空高度不足 1200 mm 不强制（返回 None）
        assert_eq!(find_guardrail_min_height(1199.0), None);
        assert_eq!(find_guardrail_min_height(0.0), None);
        // 三档最小高度
        assert_eq!(find_guardrail_min_height(1200.0), Some(900.0));
        assert_eq!(find_guardrail_min_height(1999.0), Some(900.0));
        assert_eq!(find_guardrail_min_height(2000.0), Some(1050.0));
        assert_eq!(find_guardrail_min_height(19_999.0), Some(1050.0));
        assert_eq!(find_guardrail_min_height(20_000.0), Some(1200.0));
        assert_eq!(find_guardrail_min_height(50_000.0), Some(1200.0));
    }

    #[test]
    fn gap_protection_bands_match_6_3_6() {
        // ≤25 mm 无需措施
        assert_eq!(find_gap_protection(25.0), None);
        // 25~120：填缝至 ≤25 或 ≥50 挡板
        let a = find_gap_protection(26.0);
        assert_eq!(a.map(|b| b.baffle_min_height_mm), Some(Some(50.0)));
        assert!(!a.is_some_and(|b| b.guardrail_required));
        // 120~180：填缝至 ≤25 或 ≥100 挡板 + 扶手
        let b = find_gap_protection(180.0);
        assert_eq!(b.map(|band| band.baffle_min_height_mm), Some(Some(100.0)));
        assert!(b.is_some_and(|band| band.handrail_required));
        // >180：强制防护栏杆
        let c = find_gap_protection(180.1);
        assert!(c.is_some_and(|band| band.guardrail_required));
        assert_eq!(find_gap_protection(500.0), c);
    }

    #[test]
    fn load_values_match_4_4_4_5() {
        assert_eq!(TOP_RAIL_POINT_LOAD_KN, 0.89);
        assert_eq!(TOP_RAIL_UNIFORM_LOAD_KN_M, 0.70);
        assert_eq!(INTERMEDIATE_MEMBER_POINT_LOAD_KN, 0.22);
        assert_eq!(PLATFORM_MIN_UNIFORM_LOAD_KN_M2, 2.0);
        assert_eq!(PLATFORM_POINT_LOAD_KN, 1.5);
        assert_eq!(PLATFORM_POINT_LOAD_PATCH_MM, 200.0);
        assert_eq!(PLATFORM_VIEWING_MIN_UNIFORM_LOAD_KN_M2, 3.5);
    }
}
