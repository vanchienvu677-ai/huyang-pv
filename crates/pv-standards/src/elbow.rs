//! GB/T 12459-2017 钢制对焊管件——90° 对焊弯头标准尺寸与弯曲半径的单一真源
//!
//! 3D 内核（pv-kernel）、报价 BOM（pv-fab-quote）与管口弹窗（pv-desktop）必须统一调用
//! [`elbow_bend_radius_mm`]，禁止各自估算：此前内核 / BOM 用“公称直径 × 1.5 再钳位到
//! [60, 450]”，弹窗查的是标准表，同一个弯头两处半径对不上；且 450 的上限把 DN350 以上
//! 弯头的半径压低了 16%~51%（DN500 长半径 762 被压到 450）。
//!
//! 数据溯源（2026-11-23 逐行核对）：
//! - 长半径 90° 弯头中心至端面尺寸 A：GB/T 12459-2017 表 2，DN15~DN1500；
//! - 短半径 90° 弯头中心至端面尺寸 A：GB/T 12459-2017 表 5，仅 DN25~DN600；
//! - 坡口处外径 I / II 系列：同两表，标准不提供的系列记为 0。
//!
//! 核对依据为公开转载的标准全文 PDF（`sanonpipe.com/uploads/GB_T12459-2017.pdf`，44 页，
//! 非官方发行渠道）。除 DN15 / DN20 的长半径统一取最小值 38 mm 外，各长半径值与
//! NPS×38.1 mm、各短半径值与 NPS×25.4 mm 之差都不超过 0.6 mm（取整），算术自洽
//! （见单元测试）。如与正式发行版本有出入，以正式版本为准并更新本表。
//!
//! 尺寸 A 按**公称尺寸**取值（长半径 1.5×NPS、短半径 1.0×NPS，NPS 为英制公称尺寸），
//! 不是钢管实际外径——DN100 长半径 A=152，而非 1.5×114.3=171.5。

/// 90° 对焊弯头标准规格
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ElbowSpec {
    pub dn_mm: u32,
    /// 坡口处外径，配管系列 I（英制管）(mm)
    pub od_series_i_mm: f64,
    /// 坡口处外径，配管系列 II（公制管）(mm)；标准不提供该系列时记为 0
    pub od_series_ii_mm: f64,
    /// 长半径（1.5D）中心至端面尺寸 A (mm)
    pub long_radius_a_mm: f64,
    /// 短半径（1.0D）中心至端面尺寸 A (mm)；标准不作规定的规格（DN15 / DN20 及 DN600 以上）记为 0
    pub short_radius_a_mm: f64,
}

/// GB/T 12459-2017 表 2（长半径）与表 5（短半径），按 DN 升序，共 36 行
pub const ELBOW_SPECS: &[ElbowSpec] = &[
    ElbowSpec {
        dn_mm: 15,
        od_series_i_mm: 21.3,
        od_series_ii_mm: 18.0,
        long_radius_a_mm: 38.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 20,
        od_series_i_mm: 26.9,
        od_series_ii_mm: 25.0,
        long_radius_a_mm: 38.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 25,
        od_series_i_mm: 33.7,
        od_series_ii_mm: 32.0,
        long_radius_a_mm: 38.0,
        short_radius_a_mm: 25.0,
    },
    ElbowSpec {
        dn_mm: 32,
        od_series_i_mm: 42.4,
        od_series_ii_mm: 38.0,
        long_radius_a_mm: 48.0,
        short_radius_a_mm: 32.0,
    },
    ElbowSpec {
        dn_mm: 40,
        od_series_i_mm: 48.3,
        od_series_ii_mm: 45.0,
        long_radius_a_mm: 57.0,
        short_radius_a_mm: 38.0,
    },
    ElbowSpec {
        dn_mm: 50,
        od_series_i_mm: 60.3,
        od_series_ii_mm: 57.0,
        long_radius_a_mm: 76.0,
        short_radius_a_mm: 51.0,
    },
    ElbowSpec {
        dn_mm: 65,
        od_series_i_mm: 73.0,
        od_series_ii_mm: 76.0,
        long_radius_a_mm: 95.0,
        short_radius_a_mm: 64.0,
    },
    ElbowSpec {
        dn_mm: 80,
        od_series_i_mm: 88.9,
        od_series_ii_mm: 89.0,
        long_radius_a_mm: 114.0,
        short_radius_a_mm: 76.0,
    },
    ElbowSpec {
        dn_mm: 90,
        od_series_i_mm: 101.6,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 133.0,
        short_radius_a_mm: 89.0,
    },
    ElbowSpec {
        dn_mm: 100,
        od_series_i_mm: 114.3,
        od_series_ii_mm: 108.0,
        long_radius_a_mm: 152.0,
        short_radius_a_mm: 102.0,
    },
    ElbowSpec {
        dn_mm: 125,
        od_series_i_mm: 141.3,
        od_series_ii_mm: 133.0,
        long_radius_a_mm: 190.0,
        short_radius_a_mm: 127.0,
    },
    ElbowSpec {
        dn_mm: 150,
        od_series_i_mm: 168.3,
        od_series_ii_mm: 159.0,
        long_radius_a_mm: 229.0,
        short_radius_a_mm: 152.0,
    },
    ElbowSpec {
        dn_mm: 200,
        od_series_i_mm: 219.1,
        od_series_ii_mm: 219.0,
        long_radius_a_mm: 305.0,
        short_radius_a_mm: 203.0,
    },
    ElbowSpec {
        dn_mm: 250,
        od_series_i_mm: 273.0,
        od_series_ii_mm: 273.0,
        long_radius_a_mm: 381.0,
        short_radius_a_mm: 254.0,
    },
    ElbowSpec {
        dn_mm: 300,
        od_series_i_mm: 323.9,
        od_series_ii_mm: 325.0,
        long_radius_a_mm: 457.0,
        short_radius_a_mm: 305.0,
    },
    ElbowSpec {
        dn_mm: 350,
        od_series_i_mm: 355.6,
        od_series_ii_mm: 377.0,
        long_radius_a_mm: 533.0,
        short_radius_a_mm: 356.0,
    },
    ElbowSpec {
        dn_mm: 400,
        od_series_i_mm: 406.4,
        od_series_ii_mm: 426.0,
        long_radius_a_mm: 610.0,
        short_radius_a_mm: 406.0,
    },
    ElbowSpec {
        dn_mm: 450,
        od_series_i_mm: 457.0,
        od_series_ii_mm: 480.0,
        long_radius_a_mm: 686.0,
        short_radius_a_mm: 457.0,
    },
    ElbowSpec {
        dn_mm: 500,
        od_series_i_mm: 508.0,
        od_series_ii_mm: 530.0,
        long_radius_a_mm: 762.0,
        short_radius_a_mm: 508.0,
    },
    ElbowSpec {
        dn_mm: 550,
        od_series_i_mm: 559.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 838.0,
        short_radius_a_mm: 559.0,
    },
    ElbowSpec {
        dn_mm: 600,
        od_series_i_mm: 610.0,
        od_series_ii_mm: 630.0,
        long_radius_a_mm: 914.0,
        short_radius_a_mm: 610.0,
    },
    ElbowSpec {
        dn_mm: 650,
        od_series_i_mm: 660.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 991.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 700,
        od_series_i_mm: 711.0,
        od_series_ii_mm: 720.0,
        long_radius_a_mm: 1067.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 750,
        od_series_i_mm: 762.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1143.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 800,
        od_series_i_mm: 813.0,
        od_series_ii_mm: 820.0,
        long_radius_a_mm: 1219.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 850,
        od_series_i_mm: 864.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1295.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 900,
        od_series_i_mm: 914.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1372.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 950,
        od_series_i_mm: 965.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1448.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1000,
        od_series_i_mm: 1016.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1524.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1050,
        od_series_i_mm: 1067.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1600.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1100,
        od_series_i_mm: 1118.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1676.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1150,
        od_series_i_mm: 1168.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1753.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1200,
        od_series_i_mm: 1219.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1829.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1300,
        od_series_i_mm: 1321.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 1981.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1400,
        od_series_i_mm: 1422.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 2134.0,
        short_radius_a_mm: 0.0,
    },
    ElbowSpec {
        dn_mm: 1500,
        od_series_i_mm: 1524.0,
        od_series_ii_mm: 0.0,
        long_radius_a_mm: 2286.0,
        short_radius_a_mm: 0.0,
    },
];

/// 按公称直径 DN（整数）检索标准弯头规格；表外规格返回 `None`
#[must_use]
pub fn find_elbow(dn_mm: u32) -> Option<&'static ElbowSpec> {
    ELBOW_SPECS.iter().find(|r| r.dn_mm == dn_mm)
}

/// 90° 对焊弯头的弯曲半径（中心至端面尺寸 A，单位 mm）——3D 内核、BOM 与弹窗共用的单一真源。
///
/// - 长半径：表内规格（DN15~DN1500）取 GB/T 12459-2017 表 2 的标准值；表外按 1.5×DN 估算；
/// - 短半径：标准仅规定 DN25~DN600（表 5），表内取标准值；DN15 / DN20 与 DN600 以上
///   标准不作规定，按 1.0×DN 估算；
/// - 不设上限；下限 38 / 25 mm 仅为防几何退化，与最小规格的标准值相当；
/// - `radius_kind` 大小写不敏感，`"SR"` 为短半径，其余一律按长半径。
#[must_use]
pub fn elbow_bend_radius_mm(dn_mm: f64, radius_kind: &str) -> f64 {
    let is_short = radius_kind.trim().eq_ignore_ascii_case("SR");
    let spec = if dn_mm.is_finite() && dn_mm > 0.0 && dn_mm <= 1.0e6 {
        find_elbow(dn_mm.round() as u32)
    } else {
        None
    };
    if !is_short {
        spec.map_or_else(|| (1.5 * dn_mm).max(38.0), |e| e.long_radius_a_mm)
    } else {
        spec.filter(|e| e.short_radius_a_mm > 0.0)
            .map_or_else(|| dn_mm.max(25.0), |e| e.short_radius_a_mm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 与 [`ELBOW_SPECS`] 逐行对应的英制公称尺寸 NPS（in），取自表 2 / 表 5 的“公称尺寸”栏
    const NPS_IN: [f64; 36] = [
        0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 2.5, 3.0, 3.5, 4.0, 5.0, 6.0, 8.0, 10.0, 12.0, 14.0, 16.0,
        18.0, 20.0, 22.0, 24.0, 26.0, 28.0, 30.0, 32.0, 34.0, 36.0, 38.0, 40.0, 42.0, 44.0, 46.0,
        48.0, 52.0, 56.0, 60.0,
    ];

    /// GB/T 12459-2017 表 2 / 表 5 的 DN 与中心至端面尺寸 A（mm），逐行转录，短半径不作规定的记为 0
    const STANDARD_ROWS: [(u32, f64, f64); 36] = [
        (15, 38.0, 0.0),
        (20, 38.0, 0.0),
        (25, 38.0, 25.0),
        (32, 48.0, 32.0),
        (40, 57.0, 38.0),
        (50, 76.0, 51.0),
        (65, 95.0, 64.0),
        (80, 114.0, 76.0),
        (90, 133.0, 89.0),
        (100, 152.0, 102.0),
        (125, 190.0, 127.0),
        (150, 229.0, 152.0),
        (200, 305.0, 203.0),
        (250, 381.0, 254.0),
        (300, 457.0, 305.0),
        (350, 533.0, 356.0),
        (400, 610.0, 406.0),
        (450, 686.0, 457.0),
        (500, 762.0, 508.0),
        (550, 838.0, 559.0),
        (600, 914.0, 610.0),
        (650, 991.0, 0.0),
        (700, 1067.0, 0.0),
        (750, 1143.0, 0.0),
        (800, 1219.0, 0.0),
        (850, 1295.0, 0.0),
        (900, 1372.0, 0.0),
        (950, 1448.0, 0.0),
        (1000, 1524.0, 0.0),
        (1050, 1600.0, 0.0),
        (1100, 1676.0, 0.0),
        (1150, 1753.0, 0.0),
        (1200, 1829.0, 0.0),
        (1300, 1981.0, 0.0),
        (1400, 2134.0, 0.0),
        (1500, 2286.0, 0.0),
    ];

    #[test]
    fn table_is_well_formed_and_monotonic() {
        assert_eq!(ELBOW_SPECS.len(), STANDARD_ROWS.len());
        for w in ELBOW_SPECS.windows(2) {
            assert!(w[0].dn_mm < w[1].dn_mm, "DN 必须严格递增");
        }
        for e in ELBOW_SPECS {
            assert!(e.od_series_i_mm > 0.0 && e.od_series_ii_mm >= 0.0);
            assert!(e.long_radius_a_mm > 0.0);
            assert!(
                e.short_radius_a_mm == 0.0
                    || (e.short_radius_a_mm > 0.0 && e.short_radius_a_mm < e.long_radius_a_mm),
                "短半径须为 0（标准不作规定）或小于长半径"
            );
        }
    }

    #[test]
    fn table_matches_gb_t_12459_tables_2_and_5() {
        for (e, (dn, long_radius, short_radius)) in ELBOW_SPECS.iter().zip(STANDARD_ROWS) {
            assert_eq!(e.dn_mm, dn, "DN 行错位");
            assert_eq!(
                e.long_radius_a_mm, long_radius,
                "DN{dn} 长半径 A 与表 2 不符"
            );
            assert_eq!(
                e.short_radius_a_mm, short_radius,
                "DN{dn} 短半径 A 与表 5 不符"
            );
        }
    }

    #[test]
    fn table_is_arithmetically_consistent_with_nps() {
        // 转录双保险：长半径 A≈1.5×NPS、短半径 A≈1.0×NPS（NPS 为英制公称尺寸，1 in = 25.4 mm）。
        // DN15 / DN20 的长半径按标准最小值 38 mm，不参与长半径校验。
        for (e, nps) in ELBOW_SPECS.iter().zip(NPS_IN) {
            if e.dn_mm > 20 {
                assert!(
                    (e.long_radius_a_mm - 1.5 * nps * 25.4).abs() < 0.6,
                    "DN{} 长半径 {} 与 1.5×NPS({nps}in) 不符",
                    e.dn_mm,
                    e.long_radius_a_mm
                );
            }
            if e.short_radius_a_mm > 0.0 {
                assert!(
                    (e.short_radius_a_mm - nps * 25.4).abs() < 0.6,
                    "DN{} 短半径 {} 与 1.0×NPS({nps}in) 不符",
                    e.dn_mm,
                    e.short_radius_a_mm
                );
            }
        }
    }

    #[test]
    fn radius_matches_standard_table_for_common_sizes() {
        assert_eq!(elbow_bend_radius_mm(100.0, "LR"), 152.0);
        assert_eq!(elbow_bend_radius_mm(100.0, "SR"), 102.0);
        assert_eq!(elbow_bend_radius_mm(250.0, "LR"), 381.0);
        assert_eq!(elbow_bend_radius_mm(250.0, "SR"), 254.0);
        assert_eq!(elbow_bend_radius_mm(600.0, "LR"), 914.0);
        assert_eq!(elbow_bend_radius_mm(600.0, "SR"), 610.0);
        // 原弹窗表缺的行与 DN600 以上：按标准值，而不是 1.5×DN 估算
        assert_eq!(elbow_bend_radius_mm(90.0, "LR"), 133.0);
        assert_eq!(elbow_bend_radius_mm(90.0, "SR"), 89.0);
        assert_eq!(elbow_bend_radius_mm(700.0, "LR"), 1067.0);
        assert_eq!(elbow_bend_radius_mm(1500.0, "LR"), 2286.0);
    }

    #[test]
    fn large_sizes_are_no_longer_capped_at_450() {
        // 回归：此前统一钳位到 450，DN350 以上弯头的长半径被压低 16%~51%
        for dn in [350.0_f64, 400.0, 450.0, 500.0, 600.0] {
            let r = elbow_bend_radius_mm(dn, "LR");
            assert!(r > 450.0, "DN{dn:.0} 长半径不应再被钳位，实际 {r}");
            assert!(
                (r - 1.5 * dn).abs() / (1.5 * dn) < 0.03,
                "DN{dn:.0} 长半径 {r} 应与 1.5D 相差不到 3%"
            );
        }
    }

    #[test]
    fn small_sizes_follow_standard_instead_of_60mm_floor() {
        // 回归：此前下限钳位到 60，DN40 以下的弯头半径被高估
        assert_eq!(elbow_bend_radius_mm(25.0, "LR"), 38.0);
        assert_eq!(elbow_bend_radius_mm(25.0, "SR"), 25.0);
        assert_eq!(elbow_bend_radius_mm(32.0, "LR"), 48.0);
        assert_eq!(elbow_bend_radius_mm(40.0, "SR"), 38.0);
    }

    #[test]
    fn sizes_without_short_radius_fall_back_to_one_diameter() {
        // DN15 / DN20 与 DN600 以上：表 5 不作规定，按 1.0×DN 估算
        assert_eq!(elbow_bend_radius_mm(15.0, "SR"), 25.0);
        assert_eq!(elbow_bend_radius_mm(20.0, "SR"), 25.0);
        assert_eq!(elbow_bend_radius_mm(15.0, "LR"), 38.0);
        assert_eq!(elbow_bend_radius_mm(700.0, "SR"), 700.0);
        assert_eq!(find_elbow(650).map(|e| e.short_radius_a_mm), Some(0.0));
    }

    #[test]
    fn radius_kind_is_case_insensitive_and_trimmed() {
        assert_eq!(elbow_bend_radius_mm(100.0, "sr"), 102.0);
        assert_eq!(elbow_bend_radius_mm(100.0, "Sr"), 102.0);
        assert_eq!(elbow_bend_radius_mm(100.0, " SR "), 102.0);
        assert_eq!(elbow_bend_radius_mm(100.0, "lr"), 152.0);
        assert_eq!(elbow_bend_radius_mm(100.0, ""), 152.0);
    }

    #[test]
    fn off_table_sizes_estimate_and_degenerate_input_stays_positive() {
        // 超出标准范围（>DN1500）：按 1.5D / 1.0D 估算
        assert_eq!(elbow_bend_radius_mm(1600.0, "LR"), 2400.0);
        assert_eq!(elbow_bend_radius_mm(1600.0, "SR"), 1600.0);
        // 非标准 DN 查不到表：按公称直径估算
        assert_eq!(elbow_bend_radius_mm(248.0, "LR"), 372.0);
        // 四舍五入后落在表内则取标准值
        assert_eq!(elbow_bend_radius_mm(249.6, "LR"), 381.0);
        for bad in [0.0, -50.0, f64::NAN] {
            assert!(elbow_bend_radius_mm(bad, "LR") > 0.0);
            assert!(elbow_bend_radius_mm(bad, "SR") > 0.0);
        }
    }
}
