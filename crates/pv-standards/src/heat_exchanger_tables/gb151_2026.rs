//! GB/T 151-2026 管壳式热交换器钢制光管管束数据。PDF 页码自封面起计。

use super::{
    TieRodStandardRecord, TubeBundleGrade, TubePitchStandardRecord, TubesheetHoleToleranceRecord,
};

pub const GB151_CURRENT_STANDARD: &str = "GB/T 151-2026";
pub const GB151_LEGACY_STANDARD: &str = "GB/T 151-2014";

const fn pitch(od: f64, min: f64, partition: f64, bend: f64) -> TubePitchStandardRecord {
    TubePitchStandardRecord {
        standard: GB151_CURRENT_STANDARD,
        tube_od_mm: od,
        min_pitch_mm: min,
        partition_adjacent_pitch_mm: partition,
        u_bend_min_radius_mm: bend,
    }
}

/// 表 7-2（印刷页 20，PDF 第 34 页）与表 7-11（印刷页 25，PDF 第 39 页）。
/// 外径 10 mm 的常用中心距为 13~14 mm，此处取下限。
pub const GB151_TUBE_PITCH_STANDARDS: &[TubePitchStandardRecord] = &[
    pitch(10.0, 13.0, 28.0, 20.0),
    pitch(12.0, 16.0, 30.0, 24.0),
    pitch(14.0, 19.0, 32.0, 30.0),
    pitch(16.0, 22.0, 35.0, 32.0),
    pitch(19.0, 25.0, 38.0, 40.0),
    pitch(20.0, 26.0, 40.0, 40.0),
    pitch(22.0, 28.0, 42.0, 45.0),
    pitch(25.0, 32.0, 44.0, 50.0),
    pitch(30.0, 38.0, 50.0, 60.0),
    pitch(32.0, 40.0, 52.0, 65.0),
    pitch(35.0, 44.0, 56.0, 70.0),
    pitch(38.0, 48.0, 60.0, 76.0),
    pitch(45.0, 57.0, 68.0, 90.0),
    pitch(50.0, 64.0, 76.0, 100.0),
    pitch(55.0, 70.0, 78.0, 110.0),
    pitch(57.0, 72.0, 80.0, 115.0),
];

/// 表 7-29（印刷页 38，PDF 第 52 页），空白单元格为 `None`。
pub const GB151_BAFFLE_MIN_THICKNESS_MM: [[Option<u8>; 6]; 10] = {
    const fn row(values: [u8; 6]) -> [Option<u8>; 6] {
        let mut result = [None; 6];
        let mut i = 0;
        while i < values.len() {
            if values[i] != 0 {
                result[i] = Some(values[i]);
            }
            i += 1;
        }
        result
    }
    [
        row([3, 4, 5, 8, 10, 10]),
        row([4, 5, 6, 10, 10, 12]),
        row([5, 6, 8, 10, 12, 16]),
        row([6, 8, 10, 12, 16, 16]),
        row([0, 10, 12, 16, 20, 20]),
        row([0, 12, 14, 18, 22, 24]),
        row([0, 14, 18, 22, 24, 24]),
        row([0, 0, 20, 24, 24, 24]),
        row([0, 0, 22, 24, 26, 26]),
        row([0, 0, 22, 24, 26, 28]),
    ]
};

#[must_use]
pub fn gb151_baffle_min_thickness_mm(dn: f64, span: f64) -> Option<f64> {
    if !(0.0 < dn && dn <= 6000.0 && span.is_finite() && span > 0.0) {
        return None;
    }
    let dn_bands = [
        700.0, 900.0, 1500.0, 2000.0, 2600.0, 3200.0, 4000.0, 5000.0, 6000.0,
    ];
    let row = if dn < 400.0 {
        0
    } else {
        1 + dn_bands.iter().position(|&upper| dn <= upper)?
    };
    let col = [300.0, 600.0, 900.0, 1200.0, 1500.0, f64::INFINITY]
        .iter()
        .position(|&upper| span <= upper)?;
    GB151_BAFFLE_MIN_THICKNESS_MM[row][col].map(f64::from)
}

/// 表 7-28（印刷页 38，PDF 第 52 页）的一般情况，返回名义外径和下偏差绝对值。
/// 管材作圆筒、浮头式及设计文件另有规定时，另按表注和 7.8.2.2.2 校核。
#[must_use]
pub fn gb151_baffle_outer_diameter(dn: f64) -> Option<(f64, f64)> {
    let bands = [
        (400.0, 2.5, 0.5),
        (500.0, 3.5, 0.5),
        (900.0, 4.5, 0.8),
        (1300.0, 6.0, 0.8),
        (1700.0, 7.0, 1.0),
        (2100.0, 8.5, 1.0),
        (2300.0, 12.0, 1.4),
    ];
    let (allowance, tolerance) = if dn < 2300.0 {
        let &(_, allowance, tolerance) = bands.iter().find(|&&(upper, ..)| dn < upper)?;
        (allowance, tolerance)
    } else {
        let inclusive_bands = [
            (2600.0, 14.0, 1.6),
            (3200.0, 16.0, 1.8),
            (4000.0, 18.0, 2.0),
            (5000.0, 20.0, 2.5),
            (6000.0, 22.0, 3.0),
        ];
        let &(_, allowance, tolerance) =
            inclusive_bands.iter().find(|&&(upper, ..)| dn <= upper)?;
        (allowance, tolerance)
    };
    (dn > allowance).then_some((dn - allowance, tolerance))
}

/// 表 7-28 注 1 和注 2。小口径管壳按实测最小内径取值，浮动管板外径用于校核下限。
#[must_use]
pub fn gb151_baffle_outer_diameter_for_shell(
    dn: f64,
    pipe_shell_min_id: Option<f64>,
    floating_tubesheet_od: Option<f64>,
) -> Option<(f64, f64)> {
    let (mut od, tolerance) = gb151_baffle_outer_diameter(dn)?;
    if let Some(min_id) = pipe_shell_min_id.filter(|_| dn <= 400.0) {
        if !min_id.is_finite() || min_id <= 2.0 {
            return None;
        }
        od = min_id - 2.0;
    }
    if let Some(tubesheet_od) = floating_tubesheet_od {
        if !tubesheet_od.is_finite() || tubesheet_od <= 0.0 {
            return None;
        }
        od = od.max(tubesheet_od + 2.0);
    }
    Some((od, tolerance))
}

/// 表 7-42（印刷页 47，PDF 第 61 页）。DN 4000 和 5000 落入原表两个分档，查表时取较大数量。
pub const GB151_TIE_ROD_SHELL_DN_BANDS_MM: [f64; 18] = [
    400.0, 700.0, 900.0, 1300.0, 1500.0, 1800.0, 2000.0, 2300.0, 2600.0, 2800.0, 3000.0, 3200.0,
    3400.0, 3600.0, 3800.0, 4000.0, 5000.0, 6000.0,
];

/// 表 7-42（印刷页 47，PDF 第 61 页），行对应直径 10、12、16 mm。
pub const GB151_TIE_ROD_MIN_COUNTS: [[u32; 18]; 3] = [
    [
        4, 6, 10, 12, 16, 18, 24, 32, 40, 48, 56, 64, 72, 80, 88, 98, 136, 178,
    ],
    [
        4, 4, 8, 10, 12, 14, 18, 24, 28, 32, 40, 44, 52, 56, 64, 68, 96, 124,
    ],
    [
        4, 4, 6, 6, 8, 10, 12, 14, 16, 20, 24, 26, 28, 32, 36, 40, 56, 74,
    ],
];

/// 表 7-41~7-43（印刷页 47，PDF 第 61 页）。同截面积替代见 7.8.5.2。
#[must_use]
pub fn find_gb151_tie_rod(tube_od_mm: f64, shell_dn_mm: f64) -> Option<TieRodStandardRecord> {
    if !(10.0..=57.0).contains(&tube_od_mm) || !shell_dn_mm.is_finite() || shell_dn_mm <= 0.0 {
        return None;
    }
    let (row, max_tube_od_mm, tie_rod_dia_mm, thread_depth_la_mm, end_length_lb_mm, chamfer_b_mm) =
        if tube_od_mm <= 14.0 {
            (0, 14.0, 10.0, 13.0, 40.0, 1.5)
        } else if tube_od_mm < 25.0 {
            (1, 25.0, 12.0, 16.0, 50.0, 2.0)
        } else {
            (2, 57.0, 16.0, 22.0, 60.0, 2.0)
        };
    let col = GB151_TIE_ROD_SHELL_DN_BANDS_MM
        .iter()
        .enumerate()
        .position(|(i, &upper)| shell_dn_mm < upper || (i == 17 && shell_dn_mm == upper))?;
    Some(TieRodStandardRecord {
        standard: GB151_CURRENT_STANDARD,
        max_tube_od_mm,
        tie_rod_dia_mm,
        min_count: GB151_TIE_ROD_MIN_COUNTS[row][col],
        thread_depth_la_mm,
        end_length_lb_mm,
        chamfer_b_mm,
    })
}

const fn hole(grade: TubeBundleGrade, od: f64, diameter: f64) -> TubesheetHoleToleranceRecord {
    let (upper, lower) = if od <= 16.0 {
        (0.05, -0.10)
    } else if od <= 25.0 {
        (0.10, -0.10)
    } else if od <= 35.0 {
        (0.10, -0.15)
    } else if od <= 50.0 {
        (0.10, -0.20)
    } else {
        (0.15, -0.25)
    };
    TubesheetHoleToleranceRecord {
        standard: GB151_CURRENT_STANDARD,
        grade,
        tube_od_mm: od,
        tubesheet_hole_dia_mm: diameter,
        tubesheet_hole_upper_tol_mm: upper,
        tubesheet_hole_lower_tol_mm: lower,
    }
}

use TubeBundleGrade::{GradeI, GradeII, GradeTI};

/// 钢制 TI、I、II 级管板管孔直径及允许偏差，表 7-12~7-14（印刷页 26，PDF 第 40 页）。
pub const GB151_TUBESHEET_HOLE_TOLERANCES: &[TubesheetHoleToleranceRecord] = &[
    hole(GradeTI, 14.0, 14.20),
    hole(GradeTI, 16.0, 16.20),
    hole(GradeTI, 19.0, 19.20),
    hole(GradeTI, 25.0, 25.20),
    hole(GradeTI, 30.0, 30.30),
    hole(GradeTI, 32.0, 32.30),
    hole(GradeTI, 35.0, 35.35),
    hole(GradeTI, 38.0, 38.40),
    hole(GradeTI, 45.0, 45.45),
    hole(GradeTI, 50.0, 50.50),
    hole(GradeTI, 55.0, 55.60),
    hole(GradeTI, 57.0, 57.60),
    hole(GradeI, 14.0, 14.25),
    hole(GradeI, 16.0, 16.25),
    hole(GradeI, 19.0, 19.25),
    hole(GradeI, 25.0, 25.25),
    hole(GradeI, 30.0, 30.35),
    hole(GradeI, 32.0, 32.35),
    hole(GradeI, 35.0, 35.40),
    hole(GradeI, 38.0, 38.45),
    hole(GradeI, 45.0, 45.50),
    hole(GradeI, 50.0, 50.55),
    hole(GradeI, 55.0, 55.65),
    hole(GradeI, 57.0, 57.65),
    hole(GradeII, 14.0, 14.30),
    hole(GradeII, 16.0, 16.30),
    hole(GradeII, 19.0, 19.30),
    hole(GradeII, 25.0, 25.30),
    hole(GradeII, 30.0, 30.40),
    hole(GradeII, 32.0, 32.45),
    hole(GradeII, 35.0, 35.45),
    hole(GradeII, 38.0, 38.50),
    hole(GradeII, 45.0, 45.55),
    hole(GradeII, 50.0, 50.60),
    hole(GradeII, 55.0, 55.70),
    hole(GradeII, 57.0, 57.70),
];

/// 钢制光管折流板管孔名义直径与上偏差，表 7-30~7-32（印刷页 39，PDF 第 53 页）。
#[must_use]
pub fn gb151_baffle_hole(tube_od: f64, span: f64, grade: TubeBundleGrade) -> Option<(f64, f64)> {
    if !tube_od.is_finite() || tube_od <= 0.0 || !span.is_finite() || span <= 0.0 {
        return None;
    }
    let long_small_tube = tube_od <= 32.0 && span > 900.0;
    let (clearance, upper_tol) = match grade {
        GradeTI => (0.40, 0.25),
        GradeI => (if long_small_tube { 0.40 } else { 0.70 }, 0.30),
        GradeII => (if long_small_tube { 0.50 } else { 0.70 }, 0.40),
    };
    Some((tube_od + clearance, upper_tol))
}

/// 钢制管束孔桥的允许宽度与其余 4% 的最小宽度。
/// 9.4.5、表 9-2 和表 9-3（印刷页 121~122，PDF 第 135~136 页）。
#[must_use]
pub fn gb151_ligament_widths(
    hole: &TubesheetHoleToleranceRecord,
    pitch: f64,
    thickness: f64,
) -> Option<(f64, f64)> {
    if !pitch.is_finite() || !thickness.is_finite() || thickness <= 0.0 {
        return None;
    }
    let grade_ii_width = |nominal: f64, thickness: f64| {
        let od = hole.tube_od_mm;
        let drill_drift = 0.041 * thickness.min(160.0) / od;
        nominal - 2.0 * drill_drift - if od < 16.0 { 0.51 } else { 0.76 }
    };
    let grade_i_width = |nominal: f64, deviations: [f64; 3]| {
        let index = [5.0, 15.0, 30.0]
            .iter()
            .position(|&upper| nominal <= upper)?;
        Some(nominal - deviations[index])
    };
    let nominal = pitch - hole.tubesheet_hole_dia_mm;
    let (allowed, minimum) = match hole.grade {
        GradeII => (grade_ii_width(nominal, thickness), 0.6 * nominal),
        GradeI => {
            let other = super::find_gb151_tubesheet_hole_tolerance(hole.tube_od_mm, GradeII)?;
            (
                grade_i_width(nominal, [0.45, 0.60, 0.75])?,
                grade_ii_width(pitch - other.tubesheet_hole_dia_mm, 20.0),
            )
        }
        GradeTI => {
            let other = super::find_gb151_tubesheet_hole_tolerance(hole.tube_od_mm, GradeI)?;
            (
                grade_i_width(nominal, [0.3, 0.4, 0.5])?,
                grade_i_width(pitch - other.tubesheet_hole_dia_mm, [0.45, 0.60, 0.75])?,
            )
        }
    };
    (allowed > 0.0 && minimum > 0.0).then_some((allowed, minimum))
}
