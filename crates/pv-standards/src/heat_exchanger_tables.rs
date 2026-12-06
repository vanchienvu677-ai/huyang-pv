//! 换热器标准尺寸和制造公差。

use serde::{Deserialize, Serialize};

mod gb151_2026;
mod gb29465;

pub use gb151_2026::{
    GB151_BAFFLE_MIN_THICKNESS_MM, GB151_CURRENT_STANDARD, GB151_LEGACY_STANDARD,
    GB151_TIE_ROD_MIN_COUNTS, GB151_TIE_ROD_SHELL_DN_BANDS_MM, GB151_TUBE_PITCH_STANDARDS,
    GB151_TUBESHEET_HOLE_TOLERANCES, find_gb151_tie_rod, gb151_baffle_hole,
    gb151_baffle_min_thickness_mm, gb151_baffle_outer_diameter,
    gb151_baffle_outer_diameter_for_shell, gb151_ligament_widths,
};

/// 读取项目指定的历史版本，未显式指定时采用现行版。
#[must_use]
pub fn gb151_project_standard(design_code: &str) -> &'static str {
    if design_code.contains(GB151_LEGACY_STANDARD) && !design_code.contains(GB151_CURRENT_STANDARD)
    {
        GB151_LEGACY_STANDARD
    } else {
        GB151_CURRENT_STANDARD
    }
}

/// GB/T 151-2026 钢制换热管常用中心距及 U 形管最小弯曲半径。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TubePitchStandardRecord {
    pub standard: &'static str,
    pub tube_od_mm: f64,
    pub min_pitch_mm: f64,
    pub partition_adjacent_pitch_mm: f64,
    pub u_bend_min_radius_mm: f64,
}

/// 按换热管公称外径查表，表外规格返回 `None`。
#[must_use]
pub fn find_gb151_tube_pitch(tube_od_mm: f64) -> Option<&'static TubePitchStandardRecord> {
    GB151_TUBE_PITCH_STANDARDS
        .iter()
        .find(|r| (r.tube_od_mm - tube_od_mm).abs() < 1e-6)
}

/// GB/T 151-2026 拉杆直径、数量及端部尺寸。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TieRodStandardRecord {
    pub standard: &'static str,
    /// 适用换热管外径区间上限，25 mm 档不含上限。
    pub max_tube_od_mm: f64,
    pub tie_rod_dia_mm: f64,
    pub min_count: u32,
    pub thread_depth_la_mm: f64,
    pub end_length_lb_mm: f64,
    pub chamfer_b_mm: f64,
}

/// GB/T 151-2026 钢制管束制造级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TubeBundleGrade {
    GradeTI,
    GradeI,
    #[default]
    GradeII,
}

/// GB/T 151-2026 钢制管板管孔公称直径与允许偏差。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TubesheetHoleToleranceRecord {
    pub standard: &'static str,
    pub grade: TubeBundleGrade,
    pub tube_od_mm: f64,
    pub tubesheet_hole_dia_mm: f64,
    pub tubesheet_hole_upper_tol_mm: f64,
    pub tubesheet_hole_lower_tol_mm: f64,
}

/// 按钢制换热管公称外径及管束级别查表，表外规格返回 `None`。
#[must_use]
pub fn find_gb151_tubesheet_hole_tolerance(
    tube_od_mm: f64,
    grade: TubeBundleGrade,
) -> Option<&'static TubesheetHoleToleranceRecord> {
    GB151_TUBESHEET_HOLE_TOLERANCES
        .iter()
        .find(|r| r.grade == grade && (r.tube_od_mm - tube_od_mm).abs() < 1e-6)
}

pub use gb29465::{
    FloatingHeadFlangeMass, FloatingHeadFlangePair, FloatingHeadShellFlangeRecord,
    GB29465_COVER_FLANGE_STANDARDS, GB29465_SHELL_FLANGE_STANDARDS, find_gb29465_cover_flange,
    find_gb29465_shell_flange,
};

/// 浮头式热交换器 B 型对开勾圈与浮头管板参考尺寸系列。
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
#[path = "heat_exchanger_tables/tests.rs"]
mod tests;
