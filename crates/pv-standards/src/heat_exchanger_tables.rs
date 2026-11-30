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
}
