//! 管法兰紧固件、六角螺母垫圈与地脚螺栓标准表
//!
//! 覆盖标准：
//! - `HG/T 20613-2009` 《钢制管法兰用紧固件（PN系列）》全常用压力级（PN6~PN100）
//! - `HG/T 20634-2009` 《钢制管法兰用紧固件（Class系列）》全常用磅级（Class 150~1500）
//! - `GB/T 6170-2015` 《1型六角螺母》 / `GB/T 97.1-2002` 《平垫圈 A级》
//! - `GB/T 799-2020` 《地脚螺栓》

use serde::{Deserialize, Serialize};

/// 管法兰成套紧固件规格（含 1 根全螺纹螺柱 + 2 件重型六角螺母，适用 RF 密封面标准垫片）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FlangeBoltSetSpec {
    /// 标准体系：`PN`（HG/T 20613）或 `Class`（HG/T 20634）
    pub series: &'static str,
    /// 压力等级值（PN 系列为 bar 如 6/10/16/25/40/63/100；Class 系列为 150/300/600/900/1500）
    pub pressure_rating: u32,
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 螺纹规格（如 `M16`、`M20`、`M27`）
    pub bolt_size: &'static str,
    /// 每副法兰所需螺栓数量（件）
    pub bolt_count: u32,
    /// 标准螺柱长度 L（mm，对焊法兰 WN + RF + 缠绕垫片）
    pub stud_length_mm: f64,
    /// 单套重量（1 根螺柱 + 2 螺母，kg）
    pub unit_set_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

impl FlangeBoltSetSpec {
    /// 一副法兰全部紧固件总重（kg）
    #[must_use]
    pub fn total_weight_kg(&self) -> f64 {
        self.unit_set_weight_kg * f64::from(self.bolt_count)
    }

    /// 按密封面型式（RF / FF / MFM / TG / RJ）修正后的标准螺柱长度（mm）
    #[must_use]
    pub fn stud_length_for_facing(&self, facing: &str) -> f64 {
        stud_length_for_facing_mm(self.stud_length_mm, facing)
    }
}

/// HG/T 20613-2009《钢制管法兰用紧固件（PN系列）》表 5.0.7-2 ~ 表 5.0.7-23 收录的
/// 管法兰用双头螺柱 / 全螺纹螺柱标准公称长度系列（mm：40 ~ 300）
///
/// 注：40~280 mm 为 5 mm 步进全系列（40/45/50 见表 5.0.7-2 等小口径档：DN10/15 LSR=40、
/// DN20/25 LSR=45、DN32~65 LSR=50），280 mm 以上在表 5.0.7-14/22/23 中按 290、300 mm 跨档。
pub const HGT20613_STUD_LENGTH_SERIES_MM: &[f64] = &[
    40.0, 45.0, 50.0, 55.0, 60.0, 65.0, 70.0, 75.0, 80.0, 85.0, 90.0, 95.0, 100.0, 105.0, 110.0,
    115.0, 120.0, 125.0, 130.0, 135.0, 140.0, 145.0, 150.0, 155.0, 160.0, 165.0, 170.0, 175.0,
    180.0, 185.0, 190.0, 195.0, 200.0, 205.0, 210.0, 215.0, 220.0, 225.0, 230.0, 235.0, 240.0,
    245.0, 250.0, 255.0, 260.0, 265.0, 270.0, 275.0, 280.0, 290.0, 300.0,
];

/// 按 HG/T 20613-2009 官方螺柱长度系列向上查表圆整（mm）
///
/// 返回 `>= required_length_mm` 的最小标准长度；输入非正/非有限或超过 300 mm 表上限时返回 `None`（禁止静默截断）。
#[must_use]
pub fn round_hgt20613_stud_length_mm(required_length_mm: f64) -> Option<f64> {
    if !required_length_mm.is_finite() || required_length_mm <= 0.0 {
        return None;
    }
    HGT20613_STUD_LENGTH_SERIES_MM
        .iter()
        .copied()
        .find(|&len| len + 1e-9 >= required_length_mm)
}

/// 按密封面型式修正管法兰螺柱标准长度（以 RF 基准长加减并按 HG/T 20613 标准长度系列向上查表圆整）
#[must_use]
pub fn stud_length_for_facing_mm(base_rf_length_mm: f64, facing: &str) -> f64 {
    let f = facing.trim().to_ascii_uppercase();
    let delta = if f == "FF" {
        -5.0
    } else if f == "MFM" || f == "FM" || f == "M" || f == "TG" || f == "T" || f == "G" {
        5.0
    } else if f == "RJ" || f == "RTJ" {
        15.0
    } else {
        0.0
    };
    let raw = (base_rf_length_mm + delta).max(55.0);
    round_hgt20613_stud_length_mm(raw).unwrap_or_else(|| (raw / 10.0).ceil() * 10.0)
}

/// 管法兰全压力级成套紧固件表（HG/T 20613-2009 PN6~PN100 + HG/T 20634-2009 Class 150~1500）
pub const FLANGE_BOLT_SET_STANDARDS: &[FlangeBoltSetSpec] = &[
    // --- HG/T 20613-2009 PN6 ---
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 6,
        dn_mm: 25,
        bolt_size: "M10",
        bolt_count: 4,
        stud_length_mm: 65.0,
        unit_set_weight_kg: 0.08,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 6,
        dn_mm: 50,
        bolt_size: "M12",
        bolt_count: 4,
        stud_length_mm: 70.0,
        unit_set_weight_kg: 0.11,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 6,
        dn_mm: 80,
        bolt_size: "M16",
        bolt_count: 4,
        stud_length_mm: 80.0,
        unit_set_weight_kg: 0.23,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 6,
        dn_mm: 100,
        bolt_size: "M16",
        bolt_count: 4,
        stud_length_mm: 80.0,
        unit_set_weight_kg: 0.23,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 6,
        dn_mm: 150,
        bolt_size: "M16",
        bolt_count: 8,
        stud_length_mm: 85.0,
        unit_set_weight_kg: 0.24,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 6,
        dn_mm: 200,
        bolt_size: "M16",
        bolt_count: 8,
        stud_length_mm: 90.0,
        unit_set_weight_kg: 0.25,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 6,
        dn_mm: 300,
        bolt_size: "M20",
        bolt_count: 12,
        stud_length_mm: 100.0,
        unit_set_weight_kg: 0.42,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 6,
        dn_mm: 400,
        bolt_size: "M20",
        bolt_count: 16,
        stud_length_mm: 105.0,
        unit_set_weight_kg: 0.44,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 6,
        dn_mm: 500,
        bolt_size: "M20",
        bolt_count: 20,
        stud_length_mm: 110.0,
        unit_set_weight_kg: 0.46,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 6,
        dn_mm: 600,
        bolt_size: "M24",
        bolt_count: 20,
        stud_length_mm: 125.0,
        unit_set_weight_kg: 0.74,
        standard: "HG/T 20613-2009",
    },
    // --- HG/T 20613-2009 PN10 ---
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 10,
        dn_mm: 50,
        bolt_size: "M16",
        bolt_count: 4,
        stud_length_mm: 85.0,
        unit_set_weight_kg: 0.24,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 10,
        dn_mm: 100,
        bolt_size: "M16",
        bolt_count: 8,
        stud_length_mm: 90.0,
        unit_set_weight_kg: 0.25,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 10,
        dn_mm: 150,
        bolt_size: "M20",
        bolt_count: 8,
        stud_length_mm: 105.0,
        unit_set_weight_kg: 0.44,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 10,
        dn_mm: 200,
        bolt_size: "M20",
        bolt_count: 8,
        stud_length_mm: 105.0,
        unit_set_weight_kg: 0.44,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 10,
        dn_mm: 250,
        bolt_size: "M20",
        bolt_count: 12,
        stud_length_mm: 110.0,
        unit_set_weight_kg: 0.46,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 10,
        dn_mm: 300,
        bolt_size: "M20",
        bolt_count: 12,
        stud_length_mm: 115.0,
        unit_set_weight_kg: 0.47,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 10,
        dn_mm: 400,
        bolt_size: "M24",
        bolt_count: 16,
        stud_length_mm: 130.0,
        unit_set_weight_kg: 0.76,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 10,
        dn_mm: 500,
        bolt_size: "M24",
        bolt_count: 20,
        stud_length_mm: 135.0,
        unit_set_weight_kg: 0.78,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 10,
        dn_mm: 600,
        bolt_size: "M27",
        bolt_count: 20,
        stud_length_mm: 145.0,
        unit_set_weight_kg: 1.08,
        standard: "HG/T 20613-2009",
    },
    // --- HG/T 20613-2009 PN16 ---
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 15,
        bolt_size: "M12",
        bolt_count: 4,
        stud_length_mm: 70.0,
        unit_set_weight_kg: 0.11,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 20,
        bolt_size: "M12",
        bolt_count: 4,
        stud_length_mm: 75.0,
        unit_set_weight_kg: 0.12,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 25,
        bolt_size: "M12",
        bolt_count: 4,
        stud_length_mm: 75.0,
        unit_set_weight_kg: 0.12,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 40,
        bolt_size: "M16",
        bolt_count: 4,
        stud_length_mm: 85.0,
        unit_set_weight_kg: 0.24,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 50,
        bolt_size: "M16",
        bolt_count: 4,
        stud_length_mm: 85.0,
        unit_set_weight_kg: 0.24,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 80,
        bolt_size: "M16",
        bolt_count: 8,
        stud_length_mm: 90.0,
        unit_set_weight_kg: 0.25,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 100,
        bolt_size: "M16",
        bolt_count: 8,
        stud_length_mm: 90.0,
        unit_set_weight_kg: 0.25,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 150,
        bolt_size: "M20",
        bolt_count: 8,
        stud_length_mm: 105.0,
        unit_set_weight_kg: 0.44,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 200,
        bolt_size: "M20",
        bolt_count: 12,
        stud_length_mm: 110.0,
        unit_set_weight_kg: 0.46,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 250,
        bolt_size: "M24",
        bolt_count: 12,
        stud_length_mm: 125.0,
        unit_set_weight_kg: 0.74,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 300,
        bolt_size: "M24",
        bolt_count: 12,
        stud_length_mm: 130.0,
        unit_set_weight_kg: 0.76,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 400,
        bolt_size: "M27",
        bolt_count: 16,
        stud_length_mm: 145.0,
        unit_set_weight_kg: 1.08,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 500,
        bolt_size: "M30",
        bolt_count: 20,
        stud_length_mm: 160.0,
        unit_set_weight_kg: 1.48,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 16,
        dn_mm: 600,
        bolt_size: "M33",
        bolt_count: 20,
        stud_length_mm: 175.0,
        unit_set_weight_kg: 1.98,
        standard: "HG/T 20613-2009",
    },
    // --- HG/T 20613-2009 PN25 / PN40 ---
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 25,
        dn_mm: 50,
        bolt_size: "M16",
        bolt_count: 4,
        stud_length_mm: 90.0,
        unit_set_weight_kg: 0.25,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 25,
        dn_mm: 80,
        bolt_size: "M16",
        bolt_count: 8,
        stud_length_mm: 95.0,
        unit_set_weight_kg: 0.26,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 25,
        dn_mm: 100,
        bolt_size: "M20",
        bolt_count: 8,
        stud_length_mm: 110.0,
        unit_set_weight_kg: 0.46,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 25,
        dn_mm: 150,
        bolt_size: "M24",
        bolt_count: 8,
        stud_length_mm: 130.0,
        unit_set_weight_kg: 0.76,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 25,
        dn_mm: 200,
        bolt_size: "M24",
        bolt_count: 12,
        stud_length_mm: 135.0,
        unit_set_weight_kg: 0.78,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 25,
        dn_mm: 250,
        bolt_size: "M27",
        bolt_count: 12,
        stud_length_mm: 150.0,
        unit_set_weight_kg: 1.11,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 25,
        dn_mm: 300,
        bolt_size: "M27",
        bolt_count: 16,
        stud_length_mm: 155.0,
        unit_set_weight_kg: 1.14,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 25,
        dn_mm: 400,
        bolt_size: "M33",
        bolt_count: 16,
        stud_length_mm: 185.0,
        unit_set_weight_kg: 2.06,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 25,
        dn_mm: 500,
        bolt_size: "M33",
        bolt_count: 20,
        stud_length_mm: 195.0,
        unit_set_weight_kg: 2.15,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 40,
        dn_mm: 25,
        bolt_size: "M12",
        bolt_count: 4,
        stud_length_mm: 75.0,
        unit_set_weight_kg: 0.12,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 40,
        dn_mm: 50,
        bolt_size: "M16",
        bolt_count: 4,
        stud_length_mm: 90.0,
        unit_set_weight_kg: 0.25,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 40,
        dn_mm: 80,
        bolt_size: "M16",
        bolt_count: 8,
        stud_length_mm: 100.0,
        unit_set_weight_kg: 0.27,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 40,
        dn_mm: 100,
        bolt_size: "M20",
        bolt_count: 8,
        stud_length_mm: 115.0,
        unit_set_weight_kg: 0.47,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 40,
        dn_mm: 150,
        bolt_size: "M24",
        bolt_count: 8,
        stud_length_mm: 135.0,
        unit_set_weight_kg: 0.78,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 40,
        dn_mm: 200,
        bolt_size: "M27",
        bolt_count: 12,
        stud_length_mm: 155.0,
        unit_set_weight_kg: 1.14,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 40,
        dn_mm: 250,
        bolt_size: "M30",
        bolt_count: 12,
        stud_length_mm: 170.0,
        unit_set_weight_kg: 1.54,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 40,
        dn_mm: 300,
        bolt_size: "M30",
        bolt_count: 16,
        stud_length_mm: 175.0,
        unit_set_weight_kg: 1.58,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 40,
        dn_mm: 400,
        bolt_size: "M36",
        bolt_count: 16,
        stud_length_mm: 210.0,
        unit_set_weight_kg: 2.75,
        standard: "HG/T 20613-2009",
    },
    // --- HG/T 20613-2009 PN63 / PN100 ---
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 63,
        dn_mm: 50,
        bolt_size: "M20",
        bolt_count: 4,
        stud_length_mm: 115.0,
        unit_set_weight_kg: 0.47,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 63,
        dn_mm: 100,
        bolt_size: "M24",
        bolt_count: 8,
        stud_length_mm: 140.0,
        unit_set_weight_kg: 0.80,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 63,
        dn_mm: 150,
        bolt_size: "M30",
        bolt_count: 8,
        stud_length_mm: 170.0,
        unit_set_weight_kg: 1.54,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 63,
        dn_mm: 200,
        bolt_size: "M33",
        bolt_count: 12,
        stud_length_mm: 195.0,
        unit_set_weight_kg: 2.15,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 63,
        dn_mm: 300,
        bolt_size: "M36",
        bolt_count: 16,
        stud_length_mm: 220.0,
        unit_set_weight_kg: 2.86,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 100,
        dn_mm: 50,
        bolt_size: "M24",
        bolt_count: 4,
        stud_length_mm: 135.0,
        unit_set_weight_kg: 0.78,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 100,
        dn_mm: 100,
        bolt_size: "M27",
        bolt_count: 8,
        stud_length_mm: 165.0,
        unit_set_weight_kg: 1.20,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 100,
        dn_mm: 150,
        bolt_size: "M30",
        bolt_count: 12,
        stud_length_mm: 195.0,
        unit_set_weight_kg: 1.72,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 100,
        dn_mm: 200,
        bolt_size: "M36",
        bolt_count: 12,
        stud_length_mm: 225.0,
        unit_set_weight_kg: 2.92,
        standard: "HG/T 20613-2009",
    },
    FlangeBoltSetSpec {
        series: "PN",
        pressure_rating: 100,
        dn_mm: 300,
        bolt_size: "M45",
        bolt_count: 16,
        stud_length_mm: 270.0,
        unit_set_weight_kg: 5.42,
        standard: "HG/T 20613-2009",
    },
    // --- HG/T 20634-2009 Class 150 / 300 / 600 / 900 / 1500 ---
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 150,
        dn_mm: 25,
        bolt_size: "M14",
        bolt_count: 4,
        stud_length_mm: 70.0,
        unit_set_weight_kg: 0.15,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 150,
        dn_mm: 50,
        bolt_size: "M16",
        bolt_count: 4,
        stud_length_mm: 90.0,
        unit_set_weight_kg: 0.25,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 150,
        dn_mm: 80,
        bolt_size: "M16",
        bolt_count: 4,
        stud_length_mm: 95.0,
        unit_set_weight_kg: 0.26,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 150,
        dn_mm: 100,
        bolt_size: "M16",
        bolt_count: 8,
        stud_length_mm: 95.0,
        unit_set_weight_kg: 0.26,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 150,
        dn_mm: 150,
        bolt_size: "M20",
        bolt_count: 8,
        stud_length_mm: 110.0,
        unit_set_weight_kg: 0.46,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 150,
        dn_mm: 200,
        bolt_size: "M20",
        bolt_count: 8,
        stud_length_mm: 115.0,
        unit_set_weight_kg: 0.47,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 150,
        dn_mm: 250,
        bolt_size: "M22",
        bolt_count: 12,
        stud_length_mm: 125.0,
        unit_set_weight_kg: 0.63,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 150,
        dn_mm: 300,
        bolt_size: "M22",
        bolt_count: 12,
        stud_length_mm: 130.0,
        unit_set_weight_kg: 0.65,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 150,
        dn_mm: 400,
        bolt_size: "M27",
        bolt_count: 16,
        stud_length_mm: 145.0,
        unit_set_weight_kg: 1.08,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 150,
        dn_mm: 500,
        bolt_size: "M30",
        bolt_count: 20,
        stud_length_mm: 165.0,
        unit_set_weight_kg: 1.50,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 150,
        dn_mm: 600,
        bolt_size: "M33",
        bolt_count: 20,
        stud_length_mm: 180.0,
        unit_set_weight_kg: 2.02,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 300,
        dn_mm: 50,
        bolt_size: "M16",
        bolt_count: 8,
        stud_length_mm: 95.0,
        unit_set_weight_kg: 0.26,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 300,
        dn_mm: 100,
        bolt_size: "M20",
        bolt_count: 8,
        stud_length_mm: 120.0,
        unit_set_weight_kg: 0.48,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 300,
        dn_mm: 150,
        bolt_size: "M20",
        bolt_count: 12,
        stud_length_mm: 130.0,
        unit_set_weight_kg: 0.51,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 300,
        dn_mm: 200,
        bolt_size: "M22",
        bolt_count: 12,
        stud_length_mm: 145.0,
        unit_set_weight_kg: 0.70,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 300,
        dn_mm: 300,
        bolt_size: "M27",
        bolt_count: 16,
        stud_length_mm: 175.0,
        unit_set_weight_kg: 1.24,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 300,
        dn_mm: 400,
        bolt_size: "M33",
        bolt_count: 20,
        stud_length_mm: 200.0,
        unit_set_weight_kg: 2.20,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 600,
        dn_mm: 50,
        bolt_size: "M16",
        bolt_count: 8,
        stud_length_mm: 110.0,
        unit_set_weight_kg: 0.29,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 600,
        dn_mm: 100,
        bolt_size: "M22",
        bolt_count: 8,
        stud_length_mm: 150.0,
        unit_set_weight_kg: 0.72,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 600,
        dn_mm: 150,
        bolt_size: "M27",
        bolt_count: 12,
        stud_length_mm: 175.0,
        unit_set_weight_kg: 1.24,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 600,
        dn_mm: 200,
        bolt_size: "M30",
        bolt_count: 12,
        stud_length_mm: 200.0,
        unit_set_weight_kg: 1.75,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 600,
        dn_mm: 300,
        bolt_size: "M33",
        bolt_count: 20,
        stud_length_mm: 230.0,
        unit_set_weight_kg: 2.48,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 900,
        dn_mm: 100,
        bolt_size: "M30",
        bolt_count: 8,
        stud_length_mm: 175.0,
        unit_set_weight_kg: 1.58,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 900,
        dn_mm: 150,
        bolt_size: "M30",
        bolt_count: 12,
        stud_length_mm: 200.0,
        unit_set_weight_kg: 1.75,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 900,
        dn_mm: 200,
        bolt_size: "M36",
        bolt_count: 12,
        stud_length_mm: 230.0,
        unit_set_weight_kg: 2.98,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 1500,
        dn_mm: 100,
        bolt_size: "M33",
        bolt_count: 8,
        stud_length_mm: 200.0,
        unit_set_weight_kg: 2.20,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 1500,
        dn_mm: 150,
        bolt_size: "M36",
        bolt_count: 12,
        stud_length_mm: 265.0,
        unit_set_weight_kg: 3.35,
        standard: "HG/T 20634-2009",
    },
    FlangeBoltSetSpec {
        series: "Class",
        pressure_rating: 1500,
        dn_mm: 200,
        bolt_size: "M42",
        bolt_count: 12,
        stud_length_mm: 300.0,
        unit_set_weight_kg: 5.10,
        standard: "HG/T 20634-2009",
    },
];

/// 六角螺母（GB/T 6170-2015）与平垫圈（GB/T 97.1-2002）规格表
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HexNutWasherSpec {
    /// 螺纹公称直径（mm，如 16 对应 M16）
    pub thread_dia_mm: u32,
    /// 螺母对边宽度 S（mm）
    pub nut_width_s_mm: f64,
    /// 螺母厚度 m（mm）
    pub nut_height_m_mm: f64,
    /// 单件螺母重（kg）
    pub nut_weight_kg: f64,
    /// 平垫圈外径 d2（mm）
    pub washer_od_mm: f64,
    /// 平垫圈厚度 h（mm）
    pub washer_thk_mm: f64,
    /// 单件平垫圈重（kg）
    pub washer_weight_kg: f64,
}

/// 常用 M12 ~ M64 螺母与平垫圈表
pub const HEX_NUT_WASHER_SPECS: &[HexNutWasherSpec] = &[
    HexNutWasherSpec {
        thread_dia_mm: 12,
        nut_width_s_mm: 18.0,
        nut_height_m_mm: 10.8,
        nut_weight_kg: 0.016,
        washer_od_mm: 24.0,
        washer_thk_mm: 2.5,
        washer_weight_kg: 0.006,
    },
    HexNutWasherSpec {
        thread_dia_mm: 16,
        nut_width_s_mm: 24.0,
        nut_height_m_mm: 14.8,
        nut_weight_kg: 0.033,
        washer_od_mm: 30.0,
        washer_thk_mm: 3.0,
        washer_weight_kg: 0.011,
    },
    HexNutWasherSpec {
        thread_dia_mm: 20,
        nut_width_s_mm: 30.0,
        nut_height_m_mm: 18.0,
        nut_weight_kg: 0.064,
        washer_od_mm: 37.0,
        washer_thk_mm: 3.0,
        washer_weight_kg: 0.017,
    },
    HexNutWasherSpec {
        thread_dia_mm: 22,
        nut_width_s_mm: 34.0,
        nut_height_m_mm: 19.4,
        nut_weight_kg: 0.088,
        washer_od_mm: 39.0,
        washer_thk_mm: 3.0,
        washer_weight_kg: 0.019,
    },
    HexNutWasherSpec {
        thread_dia_mm: 24,
        nut_width_s_mm: 36.0,
        nut_height_m_mm: 21.5,
        nut_weight_kg: 0.110,
        washer_od_mm: 44.0,
        washer_thk_mm: 4.0,
        washer_weight_kg: 0.032,
    },
    HexNutWasherSpec {
        thread_dia_mm: 27,
        nut_width_s_mm: 41.0,
        nut_height_m_mm: 23.8,
        nut_weight_kg: 0.165,
        washer_od_mm: 50.0,
        washer_thk_mm: 4.0,
        washer_weight_kg: 0.042,
    },
    HexNutWasherSpec {
        thread_dia_mm: 30,
        nut_width_s_mm: 46.0,
        nut_height_m_mm: 25.6,
        nut_weight_kg: 0.223,
        washer_od_mm: 56.0,
        washer_thk_mm: 4.0,
        washer_weight_kg: 0.053,
    },
    HexNutWasherSpec {
        thread_dia_mm: 33,
        nut_width_s_mm: 50.0,
        nut_height_m_mm: 28.7,
        nut_weight_kg: 0.295,
        washer_od_mm: 60.0,
        washer_thk_mm: 5.0,
        washer_weight_kg: 0.075,
    },
    HexNutWasherSpec {
        thread_dia_mm: 36,
        nut_width_s_mm: 55.0,
        nut_height_m_mm: 31.0,
        nut_weight_kg: 0.394,
        washer_od_mm: 66.0,
        washer_thk_mm: 5.0,
        washer_weight_kg: 0.092,
    },
    HexNutWasherSpec {
        thread_dia_mm: 42,
        nut_width_s_mm: 65.0,
        nut_height_m_mm: 34.0,
        nut_weight_kg: 0.650,
        washer_od_mm: 78.0,
        washer_thk_mm: 7.0,
        washer_weight_kg: 0.175,
    },
    HexNutWasherSpec {
        thread_dia_mm: 48,
        nut_width_s_mm: 75.0,
        nut_height_m_mm: 38.0,
        nut_weight_kg: 0.980,
        washer_od_mm: 92.0,
        washer_thk_mm: 8.0,
        washer_weight_kg: 0.290,
    },
    HexNutWasherSpec {
        thread_dia_mm: 56,
        nut_width_s_mm: 85.0,
        nut_height_m_mm: 45.0,
        nut_weight_kg: 1.480,
        washer_od_mm: 105.0,
        washer_thk_mm: 9.0,
        washer_weight_kg: 0.420,
    },
    HexNutWasherSpec {
        thread_dia_mm: 64,
        nut_width_s_mm: 95.0,
        nut_height_m_mm: 51.0,
        nut_weight_kg: 2.120,
        washer_od_mm: 115.0,
        washer_thk_mm: 9.0,
        washer_weight_kg: 0.495,
    },
];

/// 地脚螺栓规格（GB/T 799-2020，适用裙座/鞍座/支腿基础固定）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AnchorBoltSpec {
    /// 螺纹规格（如 `M24`、`M36`）
    pub bolt_size: &'static str,
    /// 公称直径 d（mm）
    pub dia_mm: u32,
    /// 推荐埋深总长 L（mm）
    pub recommended_length_mm: f64,
    /// 螺纹有效应力截面积 As（mm²）
    pub stress_area_mm2: f64,
    /// 推荐基础环螺栓孔径（mm）
    pub base_hole_dia_mm: f64,
    /// 单根含双螺母垫板参考重（kg）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 常用塔器与容器地脚螺栓表（M16 ~ M64）
pub const ANCHOR_BOLT_SPECS: &[AnchorBoltSpec] = &[
    AnchorBoltSpec {
        bolt_size: "M16",
        dia_mm: 16,
        recommended_length_mm: 400.0,
        stress_area_mm2: 157.0,
        base_hole_dia_mm: 22.0,
        unit_weight_kg: 0.82,
        standard: "GB/T 799-2020",
    },
    AnchorBoltSpec {
        bolt_size: "M20",
        dia_mm: 20,
        recommended_length_mm: 500.0,
        stress_area_mm2: 245.0,
        base_hole_dia_mm: 26.0,
        unit_weight_kg: 1.55,
        standard: "GB/T 799-2020",
    },
    AnchorBoltSpec {
        bolt_size: "M24",
        dia_mm: 24,
        recommended_length_mm: 600.0,
        stress_area_mm2: 353.0,
        base_hole_dia_mm: 30.0,
        unit_weight_kg: 2.65,
        standard: "GB/T 799-2020",
    },
    AnchorBoltSpec {
        bolt_size: "M27",
        dia_mm: 27,
        recommended_length_mm: 700.0,
        stress_area_mm2: 459.0,
        base_hole_dia_mm: 33.0,
        unit_weight_kg: 3.90,
        standard: "GB/T 799-2020",
    },
    AnchorBoltSpec {
        bolt_size: "M30",
        dia_mm: 30,
        recommended_length_mm: 800.0,
        stress_area_mm2: 561.0,
        base_hole_dia_mm: 36.0,
        unit_weight_kg: 5.45,
        standard: "GB/T 799-2020",
    },
    AnchorBoltSpec {
        bolt_size: "M36",
        dia_mm: 36,
        recommended_length_mm: 1000.0,
        stress_area_mm2: 817.0,
        base_hole_dia_mm: 42.0,
        unit_weight_kg: 9.75,
        standard: "GB/T 799-2020",
    },
    AnchorBoltSpec {
        bolt_size: "M42",
        dia_mm: 42,
        recommended_length_mm: 1200.0,
        stress_area_mm2: 1121.0,
        base_hole_dia_mm: 48.0,
        unit_weight_kg: 15.8,
        standard: "GB/T 799-2020",
    },
    AnchorBoltSpec {
        bolt_size: "M48",
        dia_mm: 48,
        recommended_length_mm: 1400.0,
        stress_area_mm2: 1473.0,
        base_hole_dia_mm: 56.0,
        unit_weight_kg: 24.0,
        standard: "GB/T 799-2020",
    },
    AnchorBoltSpec {
        bolt_size: "M56",
        dia_mm: 56,
        recommended_length_mm: 1600.0,
        stress_area_mm2: 2030.0,
        base_hole_dia_mm: 64.0,
        unit_weight_kg: 37.2,
        standard: "GB/T 799-2020",
    },
    AnchorBoltSpec {
        bolt_size: "M64",
        dia_mm: 64,
        recommended_length_mm: 1800.0,
        stress_area_mm2: 2676.0,
        base_hole_dia_mm: 72.0,
        unit_weight_kg: 54.5,
        standard: "GB/T 799-2020",
    },
];

/// 查询管法兰成套紧固件规格（`series` 为 `"PN"` 或 `"Class"`；超表压力上限返回 `None`，禁止静默降级）
#[must_use]
pub fn find_flange_bolt_set(
    series: &str,
    pressure_rating: u32,
    dn_mm: u32,
) -> Option<&'static FlangeBoltSetSpec> {
    let is_class = series.trim().eq_ignore_ascii_case("class");
    let target_series = if is_class { "Class" } else { "PN" };
    if let Some(exact) = FLANGE_BOLT_SET_STANDARDS.iter().find(|r| {
        r.series == target_series && r.pressure_rating == pressure_rating && r.dn_mm == dn_mm
    }) {
        return Some(exact);
    }
    let matched_rating = FLANGE_BOLT_SET_STANDARDS
        .iter()
        .filter(|r| r.series == target_series && r.pressure_rating >= pressure_rating)
        .map(|r| r.pressure_rating)
        .min()?;
    FLANGE_BOLT_SET_STANDARDS
        .iter()
        .filter(|r| {
            r.series == target_series && r.pressure_rating == matched_rating && r.dn_mm >= dn_mm
        })
        .min_by_key(|r| r.dn_mm)
        .or_else(|| {
            FLANGE_BOLT_SET_STANDARDS
                .iter()
                .filter(|r| r.series == target_series && r.pressure_rating == matched_rating)
                .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
        })
}

/// 按螺纹公称直径查询六角螺母与平垫圈规格
#[must_use]
pub fn find_hex_nut_washer(thread_dia_mm: u32) -> Option<&'static HexNutWasherSpec> {
    HEX_NUT_WASHER_SPECS
        .iter()
        .find(|r| r.thread_dia_mm == thread_dia_mm)
        .or_else(|| {
            HEX_NUT_WASHER_SPECS
                .iter()
                .min_by_key(|r| r.thread_dia_mm.abs_diff(thread_dia_mm))
        })
}

/// 按螺栓规格（如 `"M36"`）或公称直径查询 GB/T 799 地脚螺栓规格
#[must_use]
pub fn find_anchor_bolt(size_or_dia: &str) -> Option<&'static AnchorBoltSpec> {
    let cleaned = size_or_dia.trim().to_ascii_uppercase();
    if let Some(hit) = ANCHOR_BOLT_SPECS.iter().find(|r| r.bolt_size == cleaned) {
        return Some(hit);
    }
    let digits: String = cleaned.chars().filter(char::is_ascii_digit).collect();
    let dia = digits.parse::<u32>().ok()?;
    ANCHOR_BOLT_SPECS
        .iter()
        .find(|r| r.dia_mm == dia)
        .or_else(|| {
            ANCHOR_BOLT_SPECS
                .iter()
                .min_by_key(|r| r.dia_mm.abs_diff(dia))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hgt20613_stud_length_series_rounds_accurately() {
        assert_eq!(round_hgt20613_stud_length_mm(118.0), Some(120.0));
        // 40/45/50 为官方表 5.0.7-2 小口径档标准长度（审计 P1 补正，2026-12-04）
        assert_eq!(round_hgt20613_stud_length_mm(40.0), Some(40.0));
        assert_eq!(round_hgt20613_stud_length_mm(45.0), Some(45.0));
        assert_eq!(round_hgt20613_stud_length_mm(50.0), Some(50.0));
        assert_eq!(round_hgt20613_stud_length_mm(52.0), Some(55.0));
        assert_eq!(round_hgt20613_stud_length_mm(280.0), Some(280.0));
        // 280 以上标准表跨档至 290、300
        assert_eq!(round_hgt20613_stud_length_mm(282.0), Some(290.0));
        assert_eq!(round_hgt20613_stud_length_mm(300.0), Some(300.0));
        assert_eq!(round_hgt20613_stud_length_mm(305.0), None);
        assert_eq!(round_hgt20613_stud_length_mm(-10.0), None);
    }
}
