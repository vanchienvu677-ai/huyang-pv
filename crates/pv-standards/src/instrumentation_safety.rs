//! 液位计、安全泄放装置与储罐呼吸/阻火/孔类附件标准表
//!
//! 覆盖标准：
//! - `HG/T 21584-2016` 《磁性液位计》 / `HG/T 21588-2016` 《透光式玻璃板液面计》
//! - `GB/T 12243-2021` 《弹簧直接载荷式安全阀》
//! - `GB/T 567.1-2012` 《爆破片安全装置》
//! - `SY/T 0511.1-2010` 《石油储罐附件 第1部分：呼吸阀》
//! - `GB/T 13347-2010` 《石油气体管道阻火器》
//! - `SH/T 3007-2014` 《石油化工储运系统罐区设计规范》（透光孔、量油孔、清扫孔）

use serde::{Deserialize, Serialize};

/// 液位计 / 液面计标准规格记录
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LevelGaugeStandardRecord {
    /// 类型代号（如 `"MAG"` 磁翻板、`"GLASS_PLATE"` 玻璃板、`"GLASS_TUBE"` 玻璃管）
    pub gauge_kind: &'static str,
    /// 法兰公称直径 DN（mm）
    pub flange_dn_mm: u32,
    /// 公称压力 PN（bar）
    pub pn_bar: u32,
    /// 标准中心距 C（mm）
    pub center_distance_mm: f64,
    /// 含球阀/针阀成套参考总重（kg）
    pub assembly_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 常用磁翻板与玻璃板液位计标准表
pub const LEVEL_GAUGE_STANDARDS: &[LevelGaugeStandardRecord] = &[
    // HG/T 21584-2016 磁翻板液位计（DN20/DN25 PN16/PN40）
    LevelGaugeStandardRecord {
        gauge_kind: "MAG",
        flange_dn_mm: 20,
        pn_bar: 16,
        center_distance_mm: 500.0,
        assembly_weight_kg: 11.5,
        standard: "HG/T 21584-2016",
    },
    LevelGaugeStandardRecord {
        gauge_kind: "MAG",
        flange_dn_mm: 20,
        pn_bar: 16,
        center_distance_mm: 800.0,
        assembly_weight_kg: 14.8,
        standard: "HG/T 21584-2016",
    },
    LevelGaugeStandardRecord {
        gauge_kind: "MAG",
        flange_dn_mm: 20,
        pn_bar: 16,
        center_distance_mm: 1000.0,
        assembly_weight_kg: 17.0,
        standard: "HG/T 21584-2016",
    },
    LevelGaugeStandardRecord {
        gauge_kind: "MAG",
        flange_dn_mm: 20,
        pn_bar: 16,
        center_distance_mm: 1500.0,
        assembly_weight_kg: 22.5,
        standard: "HG/T 21584-2016",
    },
    LevelGaugeStandardRecord {
        gauge_kind: "MAG",
        flange_dn_mm: 25,
        pn_bar: 16,
        center_distance_mm: 2000.0,
        assembly_weight_kg: 29.0,
        standard: "HG/T 21584-2016",
    },
    LevelGaugeStandardRecord {
        gauge_kind: "MAG",
        flange_dn_mm: 25,
        pn_bar: 40,
        center_distance_mm: 1000.0,
        assembly_weight_kg: 21.5,
        standard: "HG/T 21584-2016",
    },
    LevelGaugeStandardRecord {
        gauge_kind: "MAG",
        flange_dn_mm: 25,
        pn_bar: 40,
        center_distance_mm: 1500.0,
        assembly_weight_kg: 28.0,
        standard: "HG/T 21584-2016",
    },
    LevelGaugeStandardRecord {
        gauge_kind: "MAG",
        flange_dn_mm: 25,
        pn_bar: 40,
        center_distance_mm: 2000.0,
        assembly_weight_kg: 35.0,
        standard: "HG/T 21584-2016",
    },
    // HG/T 21588-2016 玻璃板液面计（PN16/PN40）
    LevelGaugeStandardRecord {
        gauge_kind: "GLASS_PLATE",
        flange_dn_mm: 20,
        pn_bar: 16,
        center_distance_mm: 500.0,
        assembly_weight_kg: 16.5,
        standard: "HG/T 21588-2016",
    },
    LevelGaugeStandardRecord {
        gauge_kind: "GLASS_PLATE",
        flange_dn_mm: 20,
        pn_bar: 16,
        center_distance_mm: 800.0,
        assembly_weight_kg: 23.0,
        standard: "HG/T 21588-2016",
    },
    LevelGaugeStandardRecord {
        gauge_kind: "GLASS_PLATE",
        flange_dn_mm: 20,
        pn_bar: 16,
        center_distance_mm: 1100.0,
        assembly_weight_kg: 31.5,
        standard: "HG/T 21588-2016",
    },
    LevelGaugeStandardRecord {
        gauge_kind: "GLASS_PLATE",
        flange_dn_mm: 20,
        pn_bar: 40,
        center_distance_mm: 800.0,
        assembly_weight_kg: 27.5,
        standard: "HG/T 21588-2016",
    },
    LevelGaugeStandardRecord {
        gauge_kind: "GLASS_PLATE",
        flange_dn_mm: 20,
        pn_bar: 40,
        center_distance_mm: 1400.0,
        assembly_weight_kg: 44.0,
        standard: "HG/T 21588-2016",
    },
];

/// 弹簧直接载荷式安全阀标准规格（GB/T 12243-2021）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SafetyValveStandardRecord {
    /// 进口公称直径 DN（mm）
    pub inlet_dn_mm: u32,
    /// 出口公称直径 DN（mm）
    pub outlet_dn_mm: u32,
    /// 公称压力 PN（bar）
    pub pn_bar: u32,
    /// 喉径 d0（mm）
    pub orifice_dia_mm: f64,
    /// 进出口中心高 H1 × 出口中心距 L1（mm）
    pub inlet_to_center_mm: f64,
    pub outlet_to_center_mm: f64,
    /// 整阀参考重量（kg）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 常用安全阀规格表（DN25 ~ DN150，PN16 / PN40）
pub const SAFETY_VALVE_STANDARDS: &[SafetyValveStandardRecord] = &[
    SafetyValveStandardRecord {
        inlet_dn_mm: 25,
        outlet_dn_mm: 40,
        pn_bar: 16,
        orifice_dia_mm: 20.0,
        inlet_to_center_mm: 105.0,
        outlet_to_center_mm: 115.0,
        unit_weight_kg: 12.5,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 40,
        outlet_dn_mm: 50,
        pn_bar: 16,
        orifice_dia_mm: 25.0,
        inlet_to_center_mm: 125.0,
        outlet_to_center_mm: 125.0,
        unit_weight_kg: 18.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 50,
        outlet_dn_mm: 80,
        pn_bar: 16,
        orifice_dia_mm: 32.0,
        inlet_to_center_mm: 140.0,
        outlet_to_center_mm: 145.0,
        unit_weight_kg: 26.5,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 80,
        outlet_dn_mm: 100,
        pn_bar: 16,
        orifice_dia_mm: 50.0,
        inlet_to_center_mm: 165.0,
        outlet_to_center_mm: 165.0,
        unit_weight_kg: 46.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 100,
        outlet_dn_mm: 150,
        pn_bar: 16,
        orifice_dia_mm: 65.0,
        inlet_to_center_mm: 195.0,
        outlet_to_center_mm: 190.0,
        unit_weight_kg: 78.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 150,
        outlet_dn_mm: 200,
        pn_bar: 16,
        orifice_dia_mm: 100.0,
        inlet_to_center_mm: 240.0,
        outlet_to_center_mm: 240.0,
        unit_weight_kg: 145.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 25,
        outlet_dn_mm: 50,
        pn_bar: 40,
        orifice_dia_mm: 20.0,
        inlet_to_center_mm: 115.0,
        outlet_to_center_mm: 125.0,
        unit_weight_kg: 16.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 50,
        outlet_dn_mm: 80,
        pn_bar: 40,
        orifice_dia_mm: 32.0,
        inlet_to_center_mm: 155.0,
        outlet_to_center_mm: 155.0,
        unit_weight_kg: 34.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 80,
        outlet_dn_mm: 100,
        pn_bar: 40,
        orifice_dia_mm: 50.0,
        inlet_to_center_mm: 185.0,
        outlet_to_center_mm: 180.0,
        unit_weight_kg: 58.0,
        standard: "GB/T 12243-2021",
    },
    SafetyValveStandardRecord {
        inlet_dn_mm: 100,
        outlet_dn_mm: 150,
        pn_bar: 40,
        orifice_dia_mm: 65.0,
        inlet_to_center_mm: 215.0,
        outlet_to_center_mm: 205.0,
        unit_weight_kg: 96.0,
        standard: "GB/T 12243-2021",
    },
];

/// 爆破片安全装置（夹持器 + 爆破片，GB/T 567.1-2012）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RuptureDiscStandardRecord {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 公称压力 PN（bar）
    pub pn_bar: u32,
    /// 夹持器安装高度 H（mm）
    pub holder_height_mm: f64,
    /// 成套夹持器与爆破片参考重（kg）
    pub assembly_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 常用爆破片安全装置标准表
pub const RUPTURE_DISC_STANDARDS: &[RuptureDiscStandardRecord] = &[
    RuptureDiscStandardRecord {
        dn_mm: 25,
        pn_bar: 16,
        holder_height_mm: 42.0,
        assembly_weight_kg: 2.2,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 50,
        pn_bar: 16,
        holder_height_mm: 48.0,
        assembly_weight_kg: 4.5,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 80,
        pn_bar: 16,
        holder_height_mm: 54.0,
        assembly_weight_kg: 7.8,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 100,
        pn_bar: 16,
        holder_height_mm: 60.0,
        assembly_weight_kg: 11.2,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 150,
        pn_bar: 16,
        holder_height_mm: 68.0,
        assembly_weight_kg: 19.5,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 200,
        pn_bar: 16,
        holder_height_mm: 76.0,
        assembly_weight_kg: 31.0,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 50,
        pn_bar: 40,
        holder_height_mm: 56.0,
        assembly_weight_kg: 6.2,
        standard: "GB/T 567.1-2012",
    },
    RuptureDiscStandardRecord {
        dn_mm: 100,
        pn_bar: 40,
        holder_height_mm: 68.0,
        assembly_weight_kg: 15.8,
        standard: "GB/T 567.1-2012",
    },
];

/// 储罐呼吸阀（SY/T 0511.1-2010）与管道阻火器（GB/T 13347-2010）规格记录
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BreatherArrestorRecord {
    /// 附件类型：`"BREATHER"` 呼吸阀 / `"ARRESTOR"` 阻火器 / `"COMBINED"` 阻火呼吸阀
    pub device_kind: &'static str,
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 外形总高 H（mm）
    pub total_height_mm: f64,
    /// 外形最大直径 D（mm）
    pub outer_dia_mm: f64,
    /// 参考单重（kg）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 常用呼吸阀与阻火器标准表（DN50 ~ DN250）
pub const BREATHER_ARRESTOR_STANDARDS: &[BreatherArrestorRecord] = &[
    BreatherArrestorRecord {
        device_kind: "BREATHER",
        dn_mm: 50,
        total_height_mm: 265.0,
        outer_dia_mm: 210.0,
        unit_weight_kg: 11.5,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "BREATHER",
        dn_mm: 80,
        total_height_mm: 310.0,
        outer_dia_mm: 260.0,
        unit_weight_kg: 18.0,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "BREATHER",
        dn_mm: 100,
        total_height_mm: 355.0,
        outer_dia_mm: 300.0,
        unit_weight_kg: 24.5,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "BREATHER",
        dn_mm: 150,
        total_height_mm: 430.0,
        outer_dia_mm: 380.0,
        unit_weight_kg: 42.0,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "BREATHER",
        dn_mm: 200,
        total_height_mm: 510.0,
        outer_dia_mm: 460.0,
        unit_weight_kg: 68.0,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "BREATHER",
        dn_mm: 250,
        total_height_mm: 580.0,
        outer_dia_mm: 540.0,
        unit_weight_kg: 98.0,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "ARRESTOR",
        dn_mm: 50,
        total_height_mm: 180.0,
        outer_dia_mm: 185.0,
        unit_weight_kg: 9.5,
        standard: "GB/T 13347-2010",
    },
    BreatherArrestorRecord {
        device_kind: "ARRESTOR",
        dn_mm: 80,
        total_height_mm: 210.0,
        outer_dia_mm: 235.0,
        unit_weight_kg: 15.0,
        standard: "GB/T 13347-2010",
    },
    BreatherArrestorRecord {
        device_kind: "ARRESTOR",
        dn_mm: 100,
        total_height_mm: 240.0,
        outer_dia_mm: 280.0,
        unit_weight_kg: 22.0,
        standard: "GB/T 13347-2010",
    },
    BreatherArrestorRecord {
        device_kind: "ARRESTOR",
        dn_mm: 150,
        total_height_mm: 290.0,
        outer_dia_mm: 365.0,
        unit_weight_kg: 38.5,
        standard: "GB/T 13347-2010",
    },
    BreatherArrestorRecord {
        device_kind: "ARRESTOR",
        dn_mm: 200,
        total_height_mm: 340.0,
        outer_dia_mm: 445.0,
        unit_weight_kg: 62.0,
        standard: "GB/T 13347-2010",
    },
    BreatherArrestorRecord {
        device_kind: "COMBINED",
        dn_mm: 100,
        total_height_mm: 560.0,
        outer_dia_mm: 300.0,
        unit_weight_kg: 44.0,
        standard: "SY/T 0511.1-2010",
    },
    BreatherArrestorRecord {
        device_kind: "COMBINED",
        dn_mm: 150,
        total_height_mm: 680.0,
        outer_dia_mm: 380.0,
        unit_weight_kg: 76.0,
        standard: "SY/T 0511.1-2010",
    },
];

/// 常压储罐专用孔类附件（透光孔、量油孔、清扫孔，SH/T 3007-2014 / HG/T 21540）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct TankHatchRecord {
    /// 孔类代号：`"GAUGE_HATCH"` 量油孔 / `"LIGHT_HATCH"` 透光孔 / `"CLEANOUT"` 清扫孔
    pub hatch_kind: &'static str,
    /// 公称尺寸描述（如 `"DN150"`、`"DN500"`、`"600×800"`）
    pub nominal_size: &'static str,
    /// 公称通径或等效宽度（mm）
    pub dn_mm: u32,
    /// 参考成套总重（kg）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 常用储罐透光孔、量油孔与清扫孔标准表
pub const TANK_HATCH_STANDARDS: &[TankHatchRecord] = &[
    TankHatchRecord {
        hatch_kind: "GAUGE_HATCH",
        nominal_size: "DN150",
        dn_mm: 150,
        unit_weight_kg: 16.5,
        standard: "SH/T 3007-2014",
    },
    TankHatchRecord {
        hatch_kind: "GAUGE_HATCH",
        nominal_size: "DN200",
        dn_mm: 200,
        unit_weight_kg: 24.0,
        standard: "SH/T 3007-2014",
    },
    TankHatchRecord {
        hatch_kind: "LIGHT_HATCH",
        nominal_size: "DN500",
        dn_mm: 500,
        unit_weight_kg: 48.0,
        standard: "SH/T 3007-2014",
    },
    TankHatchRecord {
        hatch_kind: "CLEANOUT",
        nominal_size: "600×600",
        dn_mm: 600,
        unit_weight_kg: 135.0,
        standard: "SH/T 3007-2014",
    },
    TankHatchRecord {
        hatch_kind: "CLEANOUT",
        nominal_size: "600×900",
        dn_mm: 900,
        unit_weight_kg: 195.0,
        standard: "SH/T 3007-2014",
    },
];

/// 查询液位计 / 液面计标准规格（超表压力上限时返回 `None`，禁止静默降级至低压力等级）
#[must_use]
pub fn find_level_gauge(
    is_magnetic: bool,
    pn_bar: u32,
    center_distance_mm: f64,
) -> Option<&'static LevelGaugeStandardRecord> {
    let kind = if is_magnetic { "MAG" } else { "GLASS_PLATE" };
    LEVEL_GAUGE_STANDARDS
        .iter()
        .filter(|r| r.gauge_kind == kind && r.pn_bar >= pn_bar)
        .min_by(|a, b| {
            a.pn_bar.cmp(&b.pn_bar).then_with(|| {
                (a.center_distance_mm - center_distance_mm)
                    .abs()
                    .total_cmp(&(b.center_distance_mm - center_distance_mm).abs())
            })
        })
}

/// 查询弹簧安全阀标准规格（超表压力上限时返回 `None`，禁止静默降级至低压力等级）
#[must_use]
pub fn find_safety_valve(
    inlet_dn_mm: u32,
    pn_bar: u32,
) -> Option<&'static SafetyValveStandardRecord> {
    SAFETY_VALVE_STANDARDS
        .iter()
        .filter(|r| r.pn_bar >= pn_bar)
        .min_by_key(|r| (r.pn_bar - pn_bar, r.inlet_dn_mm.abs_diff(inlet_dn_mm)))
}

/// 查询爆破片安全装置标准规格（超表压力上限时返回 `None`，禁止静默降级至低压力等级）
#[must_use]
pub fn find_rupture_disc(dn_mm: u32, pn_bar: u32) -> Option<&'static RuptureDiscStandardRecord> {
    RUPTURE_DISC_STANDARDS
        .iter()
        .filter(|r| r.pn_bar >= pn_bar)
        .min_by_key(|r| (r.pn_bar - pn_bar, r.dn_mm.abs_diff(dn_mm)))
}

/// 查询呼吸阀 / 阻火器标准规格
#[must_use]
pub fn find_breather_arrestor(
    device_kind: &str,
    dn_mm: u32,
) -> Option<&'static BreatherArrestorRecord> {
    let key = device_kind.trim().to_ascii_uppercase();
    BREATHER_ARRESTOR_STANDARDS
        .iter()
        .filter(|r| r.device_kind == key)
        .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
}

/// 查询储罐孔类附件标准规格
#[must_use]
pub fn find_tank_hatch(hatch_kind: &str, dn_mm: u32) -> Option<&'static TankHatchRecord> {
    let key = hatch_kind.trim().to_ascii_uppercase();
    TANK_HATCH_STANDARDS
        .iter()
        .filter(|r| r.hatch_kind == key)
        .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
}
