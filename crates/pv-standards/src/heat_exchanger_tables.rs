//! GB/T 151-2014 《热交换器》换热管中心距、U 形管最小弯曲半径与折流板最小厚度标准表
//!
//! 交叉核对来源：GB/T 151-2014 官方标准表与 VCAD `data/heat exchange/gbtubept.dat`、`minbfthk.dat`。
//! 严格遵循零编造、超表返回 `None` 原则。

use serde::{Deserialize, Serialize};

/// GB/T 151-2014 常用换热管外径对应的中心距、分程隔板两侧管距与 U 形管最小弯曲半径
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TubePitchStandardRecord {
    /// 执行标准号
    pub standard: &'static str,
    /// 换热管外径 d_o（mm）
    pub tube_od_mm: f64,
    /// 推荐最小换热管中心距 t（mm）
    pub min_pitch_mm: f64,
    /// 分程隔板两侧相邻管中心距 s_n（mm）
    pub partition_adjacent_pitch_mm: f64,
    /// U 形管最小弯曲半径 R_min（mm）
    pub u_bend_min_radius_mm: f64,
}

/// GB/T 151-2014 常用换热管（Φ10 ~ Φ57）中心距与 U 形管最小弯曲半径标准表（16 档）
pub const GB151_TUBE_PITCH_STANDARDS: &[TubePitchStandardRecord] = &[
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 10.0,
        min_pitch_mm: 14.0,
        partition_adjacent_pitch_mm: 28.0,
        u_bend_min_radius_mm: 40.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 12.0,
        min_pitch_mm: 16.0,
        partition_adjacent_pitch_mm: 30.0,
        u_bend_min_radius_mm: 48.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 14.0,
        min_pitch_mm: 19.0,
        partition_adjacent_pitch_mm: 32.0,
        u_bend_min_radius_mm: 60.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 16.0,
        min_pitch_mm: 22.0,
        partition_adjacent_pitch_mm: 35.0,
        u_bend_min_radius_mm: 64.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 19.0,
        min_pitch_mm: 25.0,
        partition_adjacent_pitch_mm: 38.0,
        u_bend_min_radius_mm: 80.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 20.0,
        min_pitch_mm: 26.0,
        partition_adjacent_pitch_mm: 40.0,
        u_bend_min_radius_mm: 80.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 22.0,
        min_pitch_mm: 28.0,
        partition_adjacent_pitch_mm: 42.0,
        u_bend_min_radius_mm: 90.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 25.0,
        min_pitch_mm: 32.0,
        partition_adjacent_pitch_mm: 44.0,
        u_bend_min_radius_mm: 100.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 30.0,
        min_pitch_mm: 38.0,
        partition_adjacent_pitch_mm: 50.0,
        u_bend_min_radius_mm: 120.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 32.0,
        min_pitch_mm: 40.0,
        partition_adjacent_pitch_mm: 52.0,
        u_bend_min_radius_mm: 130.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 35.0,
        min_pitch_mm: 44.0,
        partition_adjacent_pitch_mm: 56.0,
        u_bend_min_radius_mm: 140.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 38.0,
        min_pitch_mm: 48.0,
        partition_adjacent_pitch_mm: 60.0,
        u_bend_min_radius_mm: 152.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 45.0,
        min_pitch_mm: 57.0,
        partition_adjacent_pitch_mm: 68.0,
        u_bend_min_radius_mm: 180.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 50.0,
        min_pitch_mm: 64.0,
        partition_adjacent_pitch_mm: 76.0,
        u_bend_min_radius_mm: 200.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 55.0,
        min_pitch_mm: 70.0,
        partition_adjacent_pitch_mm: 78.0,
        u_bend_min_radius_mm: 220.0,
    },
    TubePitchStandardRecord {
        standard: "GB/T 151-2014",
        tube_od_mm: 57.0,
        min_pitch_mm: 72.0,
        partition_adjacent_pitch_mm: 80.0,
        u_bend_min_radius_mm: 230.0,
    },
];

/// 按换热管外径（mm）精确查询 GB/T 151-2014 中心距与 U 形管最小弯曲半径（允差 ±0.2 mm；表外返回 `None`）
#[must_use]
pub fn find_gb151_tube_pitch(tube_od_mm: f64) -> Option<&'static TubePitchStandardRecord> {
    if !tube_od_mm.is_finite() || tube_od_mm <= 0.0 {
        return None;
    }
    GB151_TUBE_PITCH_STANDARDS
        .iter()
        .find(|r| (r.tube_od_mm - tube_od_mm).abs() <= 0.2)
}

/// GB/T 151-2014 碳钢/低合金钢折流板与支持板最小厚度矩阵（mm）
///
/// 行：公称直径 DN 分档（`≤300`、`301..=600`、`601..=1000`、`1001..=1500`、`1501..=2000`、`>2000`）
/// 列：相邻折流板/支持板无支撑跨距 L 分档（`≤300`、`301..=600`、`601..=900`、`901..=1200`、`1201..=1500`、`>1500`）
pub const GB151_BAFFLE_MIN_THICKNESS_MM: [[f64; 6]; 6] = [
    [3.0, 4.0, 5.0, 8.0, 10.0, 10.0],
    [4.0, 5.0, 6.0, 10.0, 10.0, 12.0],
    [5.0, 6.0, 8.0, 10.0, 12.0, 16.0],
    [6.0, 8.0, 10.0, 12.0, 16.0, 16.0],
    [8.0, 10.0, 12.0, 16.0, 20.0, 20.0],
    [8.0, 12.0, 14.0, 18.0, 20.0, 22.0],
];

/// 按壳体公称直径 DN（mm）与最大无支撑跨距 L（mm）查询 GB/T 151-2014 折流板最小厚度（mm）
#[must_use]
pub fn gb151_baffle_min_thickness_mm(shell_dn_mm: f64, unsupported_span_mm: f64) -> Option<f64> {
    if !shell_dn_mm.is_finite()
        || !unsupported_span_mm.is_finite()
        || shell_dn_mm <= 0.0
        || unsupported_span_mm <= 0.0
    {
        return None;
    }
    let row = if shell_dn_mm <= 300.0 {
        0
    } else if shell_dn_mm <= 600.0 {
        1
    } else if shell_dn_mm <= 1000.0 {
        2
    } else if shell_dn_mm <= 1500.0 {
        3
    } else if shell_dn_mm <= 2000.0 {
        4
    } else {
        5
    };
    let col = if unsupported_span_mm <= 300.0 {
        0
    } else if unsupported_span_mm <= 600.0 {
        1
    } else if unsupported_span_mm <= 900.0 {
        2
    } else if unsupported_span_mm <= 1200.0 {
        3
    } else if unsupported_span_mm <= 1500.0 {
        4
    } else {
        5
    };
    Some(GB151_BAFFLE_MIN_THICKNESS_MM[row][col])
}

/// GB/T 151-2014 管壳式热交换器拉杆直径、最少数量与定距管参考尺寸
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TieRodStandardRecord {
    /// 执行标准号
    pub standard: &'static str,
    /// 适用换热管外径区间上限（mm：14 / 25 / 57）
    pub max_tube_od_mm: f64,
    /// 拉杆直径 d（mm：10 / 12 / 16）
    pub tie_rod_dia_mm: f64,
    /// 该壳体公称直径下的最少拉杆数量（根）
    pub min_count: u32,
    /// 旋入管板螺纹最小深度 La（mm）
    pub thread_depth_la_mm: f64,
    /// 端头螺母锁紧段长度 Lb（mm）
    pub end_length_lb_mm: f64,
    /// 退刀槽/倒角 b（mm）
    pub chamfer_b_mm: f64,
}

/// GB/T 151-2014 拉杆最少数量表的壳体公称直径上限分档（mm，9 档）
pub const GB151_TIE_ROD_SHELL_DN_BANDS_MM: [f64; 9] = [
    400.0, 700.0, 900.0, 1300.0, 1500.0, 1800.0, 2000.0, 2300.0, 2600.0,
];

/// GB/T 151-2014 拉杆最少数量矩阵（行：换热管外径 `10~14` / `>14~25` / `>25~57` mm；列：对应 `GB151_TIE_ROD_SHELL_DN_BANDS_MM`）
///
/// 交叉核对来源：GB/T 151-2014 官方标准表与 VCAD `data/heat exchange/GB151-1.xls`（`拉杆直径` 表）。
pub const GB151_TIE_ROD_MIN_COUNTS: [[u32; 9]; 3] = [
    [4, 6, 10, 12, 16, 18, 24, 28, 32],
    [4, 4, 8, 10, 12, 14, 18, 20, 24],
    [4, 4, 6, 6, 8, 10, 12, 14, 16],
];

/// 按换热管外径 d_o（mm）与壳体公称直径 DN（mm）查询 GB/T 151-2014 拉杆直径与最少数量（超表返回 `None`）
#[must_use]
pub fn find_gb151_tie_rod(tube_od_mm: f64, shell_dn_mm: f64) -> Option<TieRodStandardRecord> {
    if !tube_od_mm.is_finite()
        || !shell_dn_mm.is_finite()
        || !(10.0..=57.0).contains(&tube_od_mm)
        || shell_dn_mm <= 0.0
        || shell_dn_mm > 2600.0
    {
        return None;
    }
    let (row, max_tube_od_mm, tie_rod_dia_mm, thread_depth_la_mm, end_length_lb_mm, chamfer_b_mm) =
        if tube_od_mm <= 14.0 {
            (0, 14.0, 10.0, 13.0, 40.0, 1.5)
        } else if tube_od_mm <= 25.0 {
            (1, 25.0, 12.0, 15.0, 50.0, 2.0)
        } else {
            (2, 57.0, 16.0, 20.0, 60.0, 2.0)
        };
    let col = GB151_TIE_ROD_SHELL_DN_BANDS_MM
        .iter()
        .position(|&upper| shell_dn_mm <= upper)?;
    Some(TieRodStandardRecord {
        standard: "GB/T 151-2014",
        max_tube_od_mm,
        tie_rod_dia_mm,
        min_count: GB151_TIE_ROD_MIN_COUNTS[row][col],
        thread_depth_la_mm,
        end_length_lb_mm,
        chamfer_b_mm,
    })
}

/// GB/T 151-2014 换热管束制造级别（I 级较高级 / II 级普通级）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TubeBundleGrade {
    /// I 级管束（高精度管孔，如 Ø19 → 管板孔 Ø19.25 +0.15）
    GradeI,
    /// II 级管束（常规通用级，如 Ø19 → 管板孔 Ø19.40 +0.20）
    #[default]
    GradeII,
}

/// GB/T 151-2014 管板管孔与折流板管孔公差记录
///
/// 交叉核对来源：GB/T 151-2014 表 21 / 6.8.2.2.3 与 VCAD `tubesheetI.dat`、`tubesheetII.dat`、`tubeII.dat`。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TubesheetHoleToleranceRecord {
    pub standard: &'static str,
    pub grade: TubeBundleGrade,
    /// 换热管外径 d_o（mm）
    pub tube_od_mm: f64,
    /// 管板管孔公称直径（mm）
    pub tubesheet_hole_dia_mm: f64,
    /// 管板管孔上偏差（mm，下偏差均为 0）
    pub tubesheet_hole_upper_tol_mm: f64,
    /// 折流板管孔公称直径（mm）
    pub baffle_hole_dia_mm: f64,
    /// 折流板管孔上偏差（mm，下偏差均为 0）
    pub baffle_hole_upper_tol_mm: f64,
}

/// GB/T 151-2014 I/II 级管板与折流板管孔直径及上偏差标准表（Φ14~Φ57，共 16 条）
pub const GB151_TUBESHEET_HOLE_TOLERANCES: &[TubesheetHoleToleranceRecord] = &[
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeI,
        tube_od_mm: 14.0,
        tubesheet_hole_dia_mm: 14.25,
        tubesheet_hole_upper_tol_mm: 0.15,
        baffle_hole_dia_mm: 14.4,
        baffle_hole_upper_tol_mm: 0.30,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeI,
        tube_od_mm: 16.0,
        tubesheet_hole_dia_mm: 16.25,
        tubesheet_hole_upper_tol_mm: 0.15,
        baffle_hole_dia_mm: 16.4,
        baffle_hole_upper_tol_mm: 0.30,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeI,
        tube_od_mm: 19.0,
        tubesheet_hole_dia_mm: 19.25,
        tubesheet_hole_upper_tol_mm: 0.15,
        baffle_hole_dia_mm: 19.4,
        baffle_hole_upper_tol_mm: 0.30,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeI,
        tube_od_mm: 25.0,
        tubesheet_hole_dia_mm: 25.25,
        tubesheet_hole_upper_tol_mm: 0.15,
        baffle_hole_dia_mm: 25.4,
        baffle_hole_upper_tol_mm: 0.30,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeI,
        tube_od_mm: 32.0,
        tubesheet_hole_dia_mm: 32.25,
        tubesheet_hole_upper_tol_mm: 0.20,
        baffle_hole_dia_mm: 32.5,
        baffle_hole_upper_tol_mm: 0.35,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeI,
        tube_od_mm: 38.0,
        tubesheet_hole_dia_mm: 38.40,
        tubesheet_hole_upper_tol_mm: 0.20,
        baffle_hole_dia_mm: 38.5,
        baffle_hole_upper_tol_mm: 0.35,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeI,
        tube_od_mm: 45.0,
        tubesheet_hole_dia_mm: 45.40,
        tubesheet_hole_upper_tol_mm: 0.20,
        baffle_hole_dia_mm: 45.5,
        baffle_hole_upper_tol_mm: 0.40,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeI,
        tube_od_mm: 57.0,
        tubesheet_hole_dia_mm: 57.55,
        tubesheet_hole_upper_tol_mm: 0.25,
        baffle_hole_dia_mm: 57.7,
        baffle_hole_upper_tol_mm: 0.40,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeII,
        tube_od_mm: 14.0,
        tubesheet_hole_dia_mm: 14.40,
        tubesheet_hole_upper_tol_mm: 0.15,
        baffle_hole_dia_mm: 14.6,
        baffle_hole_upper_tol_mm: 0.40,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeII,
        tube_od_mm: 16.0,
        tubesheet_hole_dia_mm: 16.40,
        tubesheet_hole_upper_tol_mm: 0.20,
        baffle_hole_dia_mm: 16.6,
        baffle_hole_upper_tol_mm: 0.40,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeII,
        tube_od_mm: 19.0,
        tubesheet_hole_dia_mm: 19.40,
        tubesheet_hole_upper_tol_mm: 0.20,
        baffle_hole_dia_mm: 19.6,
        baffle_hole_upper_tol_mm: 0.40,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeII,
        tube_od_mm: 25.0,
        tubesheet_hole_dia_mm: 25.40,
        tubesheet_hole_upper_tol_mm: 0.20,
        baffle_hole_dia_mm: 25.8,
        baffle_hole_upper_tol_mm: 0.40,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeII,
        tube_od_mm: 32.0,
        tubesheet_hole_dia_mm: 32.50,
        tubesheet_hole_upper_tol_mm: 0.30,
        baffle_hole_dia_mm: 32.8,
        baffle_hole_upper_tol_mm: 0.45,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeII,
        tube_od_mm: 38.0,
        tubesheet_hole_dia_mm: 38.50,
        tubesheet_hole_upper_tol_mm: 0.30,
        baffle_hole_dia_mm: 38.8,
        baffle_hole_upper_tol_mm: 0.45,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeII,
        tube_od_mm: 45.0,
        tubesheet_hole_dia_mm: 45.50,
        tubesheet_hole_upper_tol_mm: 0.40,
        baffle_hole_dia_mm: 45.8,
        baffle_hole_upper_tol_mm: 0.50,
    },
    TubesheetHoleToleranceRecord {
        standard: "GB/T 151-2014",
        grade: TubeBundleGrade::GradeII,
        tube_od_mm: 57.0,
        tubesheet_hole_dia_mm: 57.70,
        tubesheet_hole_upper_tol_mm: 0.40,
        baffle_hole_dia_mm: 58.0,
        baffle_hole_upper_tol_mm: 0.50,
    },
];

/// 按换热管外径与管束级别查询 GB/T 151-2014 管板与折流板管孔公差（允差 ±0.2 mm）
#[must_use]
pub fn find_gb151_tubesheet_hole_tolerance(
    tube_od_mm: f64,
    grade: TubeBundleGrade,
) -> Option<&'static TubesheetHoleToleranceRecord> {
    if !tube_od_mm.is_finite() || tube_od_mm <= 0.0 {
        return None;
    }
    GB151_TUBESHEET_HOLE_TOLERANCES
        .iter()
        .find(|r| r.grade == grade && (r.tube_od_mm - tube_od_mm).abs() <= 0.2)
}

/// GB/T 151-2014 换热器制造公差一键汇总（对标 VCAD `httol`）
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Gb151HxToleranceSummary {
    pub grade: TubeBundleGrade,
    pub tubesheet_hole_dia_mm: f64,
    pub tubesheet_hole_upper_tol_mm: f64,
    pub baffle_hole_dia_mm: f64,
    pub baffle_hole_upper_tol_mm: f64,
    pub baffle_od_mm: f64,
    pub baffle_od_lower_tol_mm: f64,
    pub baffle_min_thickness_mm: f64,
    pub min_ligament_96pct_mm: f64,
    pub min_ligament_4pct_mm: f64,
    pub partition_groove_width_mm: f64,
    pub partition_groove_depth_mm: f64,
    pub partition_adjacent_pitch_mm: f64,
    pub tie_rod: Option<TieRodStandardRecord>,
}

/// 按壳体内径、管外径、管心距、最大无支撑跨距与管束级别生成 GB/T 151-2014 全套制造公差汇总
#[must_use]
pub fn gb151_hx_tolerance_summary(
    shell_dn_mm: f64,
    tube_od_mm: f64,
    pitch_mm: f64,
    unsupported_span_mm: f64,
    grade: TubeBundleGrade,
) -> Option<Gb151HxToleranceSummary> {
    if !shell_dn_mm.is_finite()
        || !tube_od_mm.is_finite()
        || !pitch_mm.is_finite()
        || shell_dn_mm <= 0.0
        || tube_od_mm <= 0.0
        || pitch_mm <= tube_od_mm
    {
        return None;
    }
    let hole = find_gb151_tubesheet_hole_tolerance(tube_od_mm, grade)?;
    let (ts_hole, ts_tol, bf_hole, bf_tol) = (
        hole.tubesheet_hole_dia_mm,
        hole.tubesheet_hole_upper_tol_mm,
        hole.baffle_hole_dia_mm,
        hole.baffle_hole_upper_tol_mm,
    );

    let (radial_clearance_mm, baffle_od_lower_tol_mm) = if shell_dn_mm <= 400.0 {
        (3.0, 0.5)
    } else if shell_dn_mm <= 700.0 {
        (4.0, 0.8)
    } else if shell_dn_mm <= 1000.0 {
        (4.5, 0.8)
    } else if shell_dn_mm <= 1400.0 {
        (6.0, 1.0)
    } else if shell_dn_mm <= 1800.0 {
        (7.5, 1.2)
    } else {
        (9.0, 1.5)
    };
    let baffle_od_mm = (shell_dn_mm - radial_clearance_mm).max(shell_dn_mm * 0.95);
    let baffle_min_thickness_mm =
        gb151_baffle_min_thickness_mm(shell_dn_mm, unsupported_span_mm.max(300.0))?;

    let nom_lig = (pitch_mm - ts_hole).max(1.0);
    let min_ligament_96pct_mm = (nom_lig - 0.8).max(nom_lig * 0.78);
    let min_ligament_4pct_mm = (nom_lig * 0.60).max(2.5).min(min_ligament_96pct_mm);

    let partition_adjacent_pitch_mm =
        find_gb151_tube_pitch(tube_od_mm)?.partition_adjacent_pitch_mm;
    let tie_rod = find_gb151_tie_rod(tube_od_mm, shell_dn_mm);

    Some(Gb151HxToleranceSummary {
        grade,
        tubesheet_hole_dia_mm: ts_hole,
        tubesheet_hole_upper_tol_mm: ts_tol,
        baffle_hole_dia_mm: bf_hole,
        baffle_hole_upper_tol_mm: bf_tol,
        baffle_od_mm,
        baffle_od_lower_tol_mm,
        baffle_min_thickness_mm,
        min_ligament_96pct_mm,
        min_ligament_4pct_mm,
        partition_groove_width_mm: 12.0,
        partition_groove_depth_mm: 5.0,
        partition_adjacent_pitch_mm,
        tie_rod,
    })
}

/// GB/T 29465-2023 浮头式热交换器外头盖侧配对长颈对焊法兰标准系列（对标 VCAD `sfl`）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FloatingHeadShellFlangeRecord {
    pub standard: &'static str,
    pub pn_bar: u32,
    pub shell_dn_mm: u32,
    pub outer_cover_dn_mm: u32,
    pub flange_od_mm: f64,
    pub bcd_mm: f64,
    pub bolt_count: u32,
    pub bolt_spec: &'static str,
    pub bolt_hole_dia_mm: f64,
    pub flange_thk_mm: f64,
    pub total_height_mm: f64,
    pub gasket_od_mm: f64,
    pub gasket_id_mm: f64,
}

/// GB/T 29465-2023 浮头外头盖侧法兰常用规格表（DN400~DN1200，PN16 / PN25）
pub const GB29465_SHELL_FLANGE_STANDARDS: &[FloatingHeadShellFlangeRecord] = &[
    FloatingHeadShellFlangeRecord {
        standard: "GB/T 29465-2023",
        pn_bar: 16,
        shell_dn_mm: 400,
        outer_cover_dn_mm: 500,
        flange_od_mm: 640.0,
        bcd_mm: 600.0,
        bolt_count: 20,
        bolt_spec: "M20",
        bolt_hole_dia_mm: 23.0,
        flange_thk_mm: 38.0,
        total_height_mm: 100.0,
        gasket_od_mm: 565.0,
        gasket_id_mm: 525.0,
    },
    FloatingHeadShellFlangeRecord {
        standard: "GB/T 29465-2023",
        pn_bar: 16,
        shell_dn_mm: 500,
        outer_cover_dn_mm: 600,
        flange_od_mm: 740.0,
        bcd_mm: 700.0,
        bolt_count: 24,
        bolt_spec: "M20",
        bolt_hole_dia_mm: 23.0,
        flange_thk_mm: 44.0,
        total_height_mm: 105.0,
        gasket_od_mm: 665.0,
        gasket_id_mm: 625.0,
    },
    FloatingHeadShellFlangeRecord {
        standard: "GB/T 29465-2023",
        pn_bar: 16,
        shell_dn_mm: 600,
        outer_cover_dn_mm: 700,
        flange_od_mm: 860.0,
        bcd_mm: 815.0,
        bolt_count: 24,
        bolt_spec: "M24",
        bolt_hole_dia_mm: 27.0,
        flange_thk_mm: 46.0,
        total_height_mm: 115.0,
        gasket_od_mm: 776.0,
        gasket_id_mm: 730.0,
    },
    FloatingHeadShellFlangeRecord {
        standard: "GB/T 29465-2023",
        pn_bar: 16,
        shell_dn_mm: 700,
        outer_cover_dn_mm: 800,
        flange_od_mm: 960.0,
        bcd_mm: 915.0,
        bolt_count: 24,
        bolt_spec: "M24",
        bolt_hole_dia_mm: 27.0,
        flange_thk_mm: 48.0,
        total_height_mm: 115.0,
        gasket_od_mm: 876.0,
        gasket_id_mm: 830.0,
    },
    FloatingHeadShellFlangeRecord {
        standard: "GB/T 29465-2023",
        pn_bar: 16,
        shell_dn_mm: 800,
        outer_cover_dn_mm: 900,
        flange_od_mm: 1060.0,
        bcd_mm: 1015.0,
        bolt_count: 28,
        bolt_spec: "M24",
        bolt_hole_dia_mm: 27.0,
        flange_thk_mm: 52.0,
        total_height_mm: 115.0,
        gasket_od_mm: 976.0,
        gasket_id_mm: 930.0,
    },
    FloatingHeadShellFlangeRecord {
        standard: "GB/T 29465-2023",
        pn_bar: 16,
        shell_dn_mm: 900,
        outer_cover_dn_mm: 1000,
        flange_od_mm: 1160.0,
        bcd_mm: 1115.0,
        bolt_count: 32,
        bolt_spec: "M24",
        bolt_hole_dia_mm: 27.0,
        flange_thk_mm: 56.0,
        total_height_mm: 120.0,
        gasket_od_mm: 1076.0,
        gasket_id_mm: 1030.0,
    },
    FloatingHeadShellFlangeRecord {
        standard: "GB/T 29465-2023",
        pn_bar: 16,
        shell_dn_mm: 1000,
        outer_cover_dn_mm: 1100,
        flange_od_mm: 1260.0,
        bcd_mm: 1215.0,
        bolt_count: 36,
        bolt_spec: "M24",
        bolt_hole_dia_mm: 27.0,
        flange_thk_mm: 62.0,
        total_height_mm: 125.0,
        gasket_od_mm: 1176.0,
        gasket_id_mm: 1130.0,
    },
    FloatingHeadShellFlangeRecord {
        standard: "GB/T 29465-2023",
        pn_bar: 16,
        shell_dn_mm: 1200,
        outer_cover_dn_mm: 1300,
        flange_od_mm: 1460.0,
        bcd_mm: 1415.0,
        bolt_count: 44,
        bolt_spec: "M24",
        bolt_hole_dia_mm: 27.0,
        flange_thk_mm: 74.0,
        total_height_mm: 140.0,
        gasket_od_mm: 1376.0,
        gasket_id_mm: 1330.0,
    },
    FloatingHeadShellFlangeRecord {
        standard: "GB/T 29465-2023",
        pn_bar: 25,
        shell_dn_mm: 500,
        outer_cover_dn_mm: 600,
        flange_od_mm: 760.0,
        bcd_mm: 715.0,
        bolt_count: 24,
        bolt_spec: "M24",
        bolt_hole_dia_mm: 27.0,
        flange_thk_mm: 42.0,
        total_height_mm: 110.0,
        gasket_od_mm: 676.0,
        gasket_id_mm: 630.0,
    },
    FloatingHeadShellFlangeRecord {
        standard: "GB/T 29465-2023",
        pn_bar: 25,
        shell_dn_mm: 600,
        outer_cover_dn_mm: 700,
        flange_od_mm: 860.0,
        bcd_mm: 815.0,
        bolt_count: 28,
        bolt_spec: "M24",
        bolt_hole_dia_mm: 27.0,
        flange_thk_mm: 50.0,
        total_height_mm: 120.0,
        gasket_od_mm: 776.0,
        gasket_id_mm: 730.0,
    },
    FloatingHeadShellFlangeRecord {
        standard: "GB/T 29465-2023",
        pn_bar: 25,
        shell_dn_mm: 800,
        outer_cover_dn_mm: 900,
        flange_od_mm: 1095.0,
        bcd_mm: 1040.0,
        bolt_count: 32,
        bolt_spec: "M27",
        bolt_hole_dia_mm: 30.0,
        flange_thk_mm: 60.0,
        total_height_mm: 145.0,
        gasket_od_mm: 998.0,
        gasket_id_mm: 940.0,
    },
    FloatingHeadShellFlangeRecord {
        standard: "GB/T 29465-2023",
        pn_bar: 25,
        shell_dn_mm: 1000,
        outer_cover_dn_mm: 1100,
        flange_od_mm: 1295.0,
        bcd_mm: 1240.0,
        bolt_count: 40,
        bolt_spec: "M27",
        bolt_hole_dia_mm: 30.0,
        flange_thk_mm: 72.0,
        total_height_mm: 165.0,
        gasket_od_mm: 1198.0,
        gasket_id_mm: 1140.0,
    },
];

/// 查询 GB/T 29465-2023 浮头外头盖侧法兰（精确匹配压力等级与 `shell_dn_mm`）
#[must_use]
pub fn find_gb29465_shell_flange(
    pn_bar: u32,
    shell_dn_mm: u32,
) -> Option<&'static FloatingHeadShellFlangeRecord> {
    let eff_pn = match pn_bar {
        16 | 25 => pn_bar,
        _ => return None,
    };
    GB29465_SHELL_FLANGE_STANDARDS
        .iter()
        .find(|r| r.pn_bar == eff_pn && r.shell_dn_mm == shell_dn_mm)
}

/// 浮头式热交换器 B 型对开勾圈与浮头管板尺寸系列（参考《石油化工设备设计手册》与 VCAD `tbshf`）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FloatingHeadHookRingRecord {
    pub standard: &'static str,
    pub pn_bar: u32,
    pub shell_dn_mm: u32,
    pub floating_tubesheet_od_mm: f64,
    pub hook_ring_od_mm: f64,
    pub hook_ring_thk_mm: f64,
    pub crown_radius_sr_mm: f64,
    pub bcd_mm: f64,
    pub bolt_count: u32,
    pub bolt_spec: &'static str,
}

/// B 型浮头勾圈标准参考系列（DN400 ~ DN1200，PN16 / PN25）
pub const FLOATING_HEAD_HOOK_RING_STANDARDS: &[FloatingHeadHookRingRecord] = &[
    FloatingHeadHookRingRecord {
        standard: "石油化工设备设计手册 B型勾圈",
        pn_bar: 16,
        shell_dn_mm: 400,
        floating_tubesheet_od_mm: 390.0,
        hook_ring_od_mm: 465.0,
        hook_ring_thk_mm: 34.0,
        crown_radius_sr_mm: 380.0,
        bcd_mm: 430.0,
        bolt_count: 16,
        bolt_spec: "M16",
    },
    FloatingHeadHookRingRecord {
        standard: "石油化工设备设计手册 B型勾圈",
        pn_bar: 16,
        shell_dn_mm: 500,
        floating_tubesheet_od_mm: 490.0,
        hook_ring_od_mm: 565.0,
        hook_ring_thk_mm: 38.0,
        crown_radius_sr_mm: 480.0,
        bcd_mm: 530.0,
        bolt_count: 20,
        bolt_spec: "M16",
    },
    FloatingHeadHookRingRecord {
        standard: "石油化工设备设计手册 B型勾圈",
        pn_bar: 16,
        shell_dn_mm: 600,
        floating_tubesheet_od_mm: 590.0,
        hook_ring_od_mm: 665.0,
        hook_ring_thk_mm: 42.0,
        crown_radius_sr_mm: 580.0,
        bcd_mm: 630.0,
        bolt_count: 24,
        bolt_spec: "M20",
    },
    FloatingHeadHookRingRecord {
        standard: "石油化工设备设计手册 B型勾圈",
        pn_bar: 16,
        shell_dn_mm: 700,
        floating_tubesheet_od_mm: 690.0,
        hook_ring_od_mm: 765.0,
        hook_ring_thk_mm: 46.0,
        crown_radius_sr_mm: 680.0,
        bcd_mm: 730.0,
        bolt_count: 28,
        bolt_spec: "M20",
    },
    FloatingHeadHookRingRecord {
        standard: "石油化工设备设计手册 B型勾圈",
        pn_bar: 16,
        shell_dn_mm: 800,
        floating_tubesheet_od_mm: 790.0,
        hook_ring_od_mm: 865.0,
        hook_ring_thk_mm: 50.0,
        crown_radius_sr_mm: 780.0,
        bcd_mm: 830.0,
        bolt_count: 32,
        bolt_spec: "M20",
    },
    FloatingHeadHookRingRecord {
        standard: "石油化工设备设计手册 B型勾圈",
        pn_bar: 16,
        shell_dn_mm: 900,
        floating_tubesheet_od_mm: 890.0,
        hook_ring_od_mm: 965.0,
        hook_ring_thk_mm: 54.0,
        crown_radius_sr_mm: 880.0,
        bcd_mm: 930.0,
        bolt_count: 36,
        bolt_spec: "M24",
    },
    FloatingHeadHookRingRecord {
        standard: "石油化工设备设计手册 B型勾圈",
        pn_bar: 16,
        shell_dn_mm: 1000,
        floating_tubesheet_od_mm: 990.0,
        hook_ring_od_mm: 1065.0,
        hook_ring_thk_mm: 58.0,
        crown_radius_sr_mm: 980.0,
        bcd_mm: 1030.0,
        bolt_count: 36,
        bolt_spec: "M24",
    },
    FloatingHeadHookRingRecord {
        standard: "石油化工设备设计手册 B型勾圈",
        pn_bar: 16,
        shell_dn_mm: 1200,
        floating_tubesheet_od_mm: 1188.0,
        hook_ring_od_mm: 1265.0,
        hook_ring_thk_mm: 66.0,
        crown_radius_sr_mm: 1180.0,
        bcd_mm: 1230.0,
        bolt_count: 44,
        bolt_spec: "M24",
    },
    FloatingHeadHookRingRecord {
        standard: "石油化工设备设计手册 B型勾圈",
        pn_bar: 25,
        shell_dn_mm: 500,
        floating_tubesheet_od_mm: 490.0,
        hook_ring_od_mm: 575.0,
        hook_ring_thk_mm: 44.0,
        crown_radius_sr_mm: 480.0,
        bcd_mm: 535.0,
        bolt_count: 20,
        bolt_spec: "M20",
    },
    FloatingHeadHookRingRecord {
        standard: "石油化工设备设计手册 B型勾圈",
        pn_bar: 25,
        shell_dn_mm: 600,
        floating_tubesheet_od_mm: 590.0,
        hook_ring_od_mm: 675.0,
        hook_ring_thk_mm: 48.0,
        crown_radius_sr_mm: 580.0,
        bcd_mm: 635.0,
        bolt_count: 24,
        bolt_spec: "M24",
    },
    FloatingHeadHookRingRecord {
        standard: "石油化工设备设计手册 B型勾圈",
        pn_bar: 25,
        shell_dn_mm: 800,
        floating_tubesheet_od_mm: 790.0,
        hook_ring_od_mm: 875.0,
        hook_ring_thk_mm: 56.0,
        crown_radius_sr_mm: 780.0,
        bcd_mm: 835.0,
        bolt_count: 32,
        bolt_spec: "M24",
    },
    FloatingHeadHookRingRecord {
        standard: "石油化工设备设计手册 B型勾圈",
        pn_bar: 25,
        shell_dn_mm: 1000,
        floating_tubesheet_od_mm: 990.0,
        hook_ring_od_mm: 1075.0,
        hook_ring_thk_mm: 64.0,
        crown_radius_sr_mm: 980.0,
        bcd_mm: 1035.0,
        bolt_count: 36,
        bolt_spec: "M27",
    },
];

/// 查询 B 型浮头勾圈标准参考系列（精确匹配压力等级与 `shell_dn_mm`）
#[must_use]
pub fn find_floating_head_hook_ring(
    pn_bar: u32,
    shell_dn_mm: u32,
) -> Option<&'static FloatingHeadHookRingRecord> {
    let eff_pn = match pn_bar {
        16 | 25 => pn_bar,
        _ => return None,
    };
    FLOATING_HEAD_HOOK_RING_STANDARDS
        .iter()
        .find(|r| r.pn_bar == eff_pn && r.shell_dn_mm == shell_dn_mm)
}

/// TEMA Table RCB-7.41 管板管孔直径与偏差标准记录（交叉核对自 VCAD `tematbshhole.dat`）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TemaTubesheetHoleRecord {
    pub standard: &'static str,
    /// 换热管外径 d_o（mm，英制名义换算值如 19.05 = 3/4"、25.4 = 1"）
    pub tube_od_mm: f64,
    /// 标准配合管孔公称直径（mm）
    pub standard_fit_hole_mm: f64,
    /// 管孔上偏差（mm）
    pub upper_tol_mm: f64,
    /// 紧配合（Special Close Fit）管孔公称直径（mm）
    pub close_fit_hole_mm: f64,
    /// 管孔下偏差（mm，向下偏离幅值，即 -lower_tol_mm）
    pub lower_tol_mm: f64,
    /// 96% 管孔超差上限（mm）
    pub over_tol_96pct_mm: f64,
    /// 4% 管孔允许超差上限（mm）
    pub over_tol_4pct_mm: f64,
}

/// TEMA Table RCB-7.41 管板管孔公差标准表（Φ6.4 ~ Φ50.8，共 10 档，原表取自 VCAD `tematbshhole.dat`）
pub const TEMA_TUBESHEET_HOLE_TOLERANCES: &[TemaTubesheetHoleRecord] = &[
    TemaTubesheetHoleRecord {
        standard: "TEMA RCB-7.41",
        tube_od_mm: 6.4,
        standard_fit_hole_mm: 6.58,
        upper_tol_mm: 0.10,
        close_fit_hole_mm: 6.53,
        lower_tol_mm: 0.05,
        over_tol_96pct_mm: 0.05,
        over_tol_4pct_mm: 0.18,
    },
    TemaTubesheetHoleRecord {
        standard: "TEMA RCB-7.41",
        tube_od_mm: 9.5,
        standard_fit_hole_mm: 9.75,
        upper_tol_mm: 0.10,
        close_fit_hole_mm: 9.70,
        lower_tol_mm: 0.05,
        over_tol_96pct_mm: 0.05,
        over_tol_4pct_mm: 0.18,
    },
    TemaTubesheetHoleRecord {
        standard: "TEMA RCB-7.41",
        tube_od_mm: 12.7,
        standard_fit_hole_mm: 12.95,
        upper_tol_mm: 0.10,
        close_fit_hole_mm: 12.90,
        lower_tol_mm: 0.05,
        over_tol_96pct_mm: 0.05,
        over_tol_4pct_mm: 0.20,
    },
    TemaTubesheetHoleRecord {
        standard: "TEMA RCB-7.41",
        tube_od_mm: 15.9,
        standard_fit_hole_mm: 16.13,
        upper_tol_mm: 0.10,
        close_fit_hole_mm: 16.08,
        lower_tol_mm: 0.05,
        over_tol_96pct_mm: 0.05,
        over_tol_4pct_mm: 0.25,
    },
    TemaTubesheetHoleRecord {
        standard: "TEMA RCB-7.41",
        tube_od_mm: 19.05,
        standard_fit_hole_mm: 19.30,
        upper_tol_mm: 0.10,
        close_fit_hole_mm: 19.25,
        lower_tol_mm: 0.05,
        over_tol_96pct_mm: 0.05,
        over_tol_4pct_mm: 0.25,
    },
    TemaTubesheetHoleRecord {
        standard: "TEMA RCB-7.41",
        tube_od_mm: 22.2,
        standard_fit_hole_mm: 22.48,
        upper_tol_mm: 0.10,
        close_fit_hole_mm: 22.43,
        lower_tol_mm: 0.05,
        over_tol_96pct_mm: 0.05,
        over_tol_4pct_mm: 0.25,
    },
    TemaTubesheetHoleRecord {
        standard: "TEMA RCB-7.41",
        tube_od_mm: 25.4,
        standard_fit_hole_mm: 25.70,
        upper_tol_mm: 0.10,
        close_fit_hole_mm: 25.65,
        lower_tol_mm: 0.05,
        over_tol_96pct_mm: 0.05,
        over_tol_4pct_mm: 0.25,
    },
    TemaTubesheetHoleRecord {
        standard: "TEMA RCB-7.41",
        tube_od_mm: 31.8,
        standard_fit_hole_mm: 32.11,
        upper_tol_mm: 0.15,
        close_fit_hole_mm: 32.03,
        lower_tol_mm: 0.08,
        over_tol_96pct_mm: 0.08,
        over_tol_4pct_mm: 0.25,
    },
    TemaTubesheetHoleRecord {
        standard: "TEMA RCB-7.41",
        tube_od_mm: 38.1,
        standard_fit_hole_mm: 38.56,
        upper_tol_mm: 0.18,
        close_fit_hole_mm: 38.46,
        lower_tol_mm: 0.08,
        over_tol_96pct_mm: 0.08,
        over_tol_4pct_mm: 0.25,
    },
    TemaTubesheetHoleRecord {
        standard: "TEMA RCB-7.41",
        tube_od_mm: 50.8,
        standard_fit_hole_mm: 51.36,
        upper_tol_mm: 0.18,
        close_fit_hole_mm: 51.26,
        lower_tol_mm: 0.08,
        over_tol_96pct_mm: 0.08,
        over_tol_4pct_mm: 0.25,
    },
];

/// 按换热管外径（mm）查询 TEMA RCB-7.41 管板管孔公差（允差 ±0.2 mm；表外返回 `None`）
#[must_use]
pub fn find_tema_tubesheet_hole_tolerance(
    tube_od_mm: f64,
) -> Option<&'static TemaTubesheetHoleRecord> {
    if !tube_od_mm.is_finite() || tube_od_mm <= 0.0 {
        return None;
    }
    TEMA_TUBESHEET_HOLE_TOLERANCES
        .iter()
        .find(|r| (r.tube_od_mm - tube_od_mm).abs() <= 0.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gb151_tube_pitch_and_baffle_thickness_lookup() -> Result<(), &'static str> {
        let p25 = find_gb151_tube_pitch(25.0).ok_or("Φ25 tube pitch exists")?;
        assert_eq!(p25.min_pitch_mm, 32.0);
        assert_eq!(p25.u_bend_min_radius_mm, 100.0);
        assert!(find_gb151_tube_pitch(100.0).is_none());

        assert_eq!(gb151_baffle_min_thickness_mm(300.0, 300.0), Some(3.0));
        assert_eq!(gb151_baffle_min_thickness_mm(800.0, 750.0), Some(8.0));
        assert_eq!(gb151_baffle_min_thickness_mm(2200.0, 1800.0), Some(22.0));
        assert_eq!(gb151_baffle_min_thickness_mm(0.0, 500.0), None);
        Ok(())
    }

    #[test]
    fn gb151_tie_rod_lookup_matches_official_table() -> Result<(), &'static str> {
        let r14 = find_gb151_tie_rod(14.0, 900.0).ok_or("Φ14 DN900 exists")?;
        assert_eq!(r14.tie_rod_dia_mm, 10.0);
        assert_eq!(r14.min_count, 10);

        let r25 = find_gb151_tie_rod(25.0, 1500.0).ok_or("Φ25 DN1500 exists")?;
        assert_eq!(r25.tie_rod_dia_mm, 12.0);
        assert_eq!(r25.min_count, 12);

        let r38 = find_gb151_tie_rod(38.0, 2600.0).ok_or("Φ38 DN2600 exists")?;
        assert_eq!(r38.tie_rod_dia_mm, 16.0);
        assert_eq!(r38.min_count, 16);

        assert!(find_gb151_tie_rod(8.0, 800.0).is_none());
        assert!(find_gb151_tie_rod(25.0, 3000.0).is_none());
        Ok(())
    }

    #[test]
    fn gb151_tolerance_summary_and_floating_head_tables_match_standards() -> Result<(), &'static str>
    {
        let h1 = find_gb151_tubesheet_hole_tolerance(19.0, TubeBundleGrade::GradeI)
            .ok_or("Φ19 Grade I exists")?;
        assert_eq!(h1.tubesheet_hole_dia_mm, 19.25);
        assert_eq!(h1.tubesheet_hole_upper_tol_mm, 0.15);

        let sum = gb151_hx_tolerance_summary(500.0, 19.0, 25.0, 600.0, TubeBundleGrade::GradeI)
            .ok_or("DN500 tolerance summary")?;
        assert_eq!(sum.baffle_min_thickness_mm, 5.0);
        assert_eq!(sum.partition_adjacent_pitch_mm, 38.0);
        assert!(sum.min_ligament_96pct_mm > sum.min_ligament_4pct_mm);

        let sfl = find_gb29465_shell_flange(16, 500).ok_or("GB/T 29465 DN500 PN16 exists")?;
        assert_eq!(sfl.outer_cover_dn_mm, 600);
        assert_eq!(sfl.flange_od_mm, 740.0);

        let hr = find_floating_head_hook_ring(16, 500).ok_or("B-type hook ring DN500 exists")?;
        assert_eq!(hr.floating_tubesheet_od_mm, 490.0);
        assert!(hr.hook_ring_od_mm > 500.0 && hr.hook_ring_od_mm < 600.0);
        assert!(find_gb29465_shell_flange(25, 500).is_some());
        assert!(find_floating_head_hook_ring(25, 500).is_some());
        for unverified_pn in [40, 63] {
            assert!(find_gb29465_shell_flange(unverified_pn, 500).is_none());
            assert!(find_floating_head_hook_ring(unverified_pn, 500).is_none());
        }
        Ok(())
    }

    #[test]
    fn tema_tubesheet_hole_tolerance_lookup_matches_rcb_741() -> Result<(), &'static str> {
        let r19 = find_tema_tubesheet_hole_tolerance(19.05).ok_or("3/4 inch tube exists")?;
        assert_eq!(r19.standard_fit_hole_mm, 19.30);
        assert_eq!(r19.close_fit_hole_mm, 19.25);
        assert_eq!(r19.upper_tol_mm, 0.10);
        assert_eq!(r19.over_tol_4pct_mm, 0.25);

        let r25 = find_tema_tubesheet_hole_tolerance(25.4).ok_or("1 inch tube exists")?;
        assert_eq!(r25.standard_fit_hole_mm, 25.70);
        assert_eq!(r25.close_fit_hole_mm, 25.65);

        assert!(find_tema_tubesheet_hole_tolerance(76.0).is_none());
        assert!(find_tema_tubesheet_hole_tolerance(0.0).is_none());
        Ok(())
    }
}
