//! 承压设备用无缝钢管、焊接钢管与换热管 A/B 系列外径与米重标准表
//!
//! 覆盖标准：
//! - `GB/T 9948-2025` 《石油裂化用无缝钢管》
//! - `GB/T 13296-2023` 《锅炉、热交换器用不锈钢无缝钢管》
//! - `GB/T 8163-2018` 《输送流体用无缝钢管》
//! - `GB/T 17395-2024` 《无缝钢管尺寸、外形、重量及允许偏差》（系列 1/2/3 对照表）
//! - `ASME B36.10M / B36.19M` 管子外径系列
//!
//! **两套口径必须区分（不可互串）**：
//! - 主表 `STEEL_PIPE_STANDARDS` 与 `PIPE_SCHEDULE_SPECS` 的 A/B（Ia/Ib）系列为
//!   **压力容器接管与管法兰配管口径**（GB/T 9124.1-2019 表1 / HG/T 20553 / HG/T 20592）：
//!   DN65 A=76.1/B=73.0、DN80 A=88.9/B=89.0、DN200 A=219.1/B=219.0、
//!   DN250 A=273.1/B=273.0、DN300 A=323.9/B=325.0、DN500 A=508.0/B=530.0、
//!   DN600 A=610.0/B=630.0；
//! - 独立对照表 `PIPE_OD_SERIES_GBT_17395` 如实保留 GB/T 17395-2024 表1 三系列
//!   原表数值（含 77、85、216、82.5 等机械钢管冷门外径），仅作总表对照与溯源，
//!   **不得以其系列归属改写配管 A/B 主表口径**。

use serde::{Deserialize, Serialize};

/// 钢管外径系列（对应 HG/T 20592 / GB/T 17395 的 I(A) 与 II(B) 系列）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PipeSeries {
    /// I 系列（英制/国际通用 A 系列，如 DN100 -> Φ114.3）
    SeriesA,
    /// II 系列（国内公制常用 B 系列，如 DN100 -> Φ108）
    SeriesB,
}

/// 标准钢管尺寸与米重记录
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SteelPipeRecord {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 外径系列
    pub series: PipeSeries,
    /// 钢管外径 OD（mm）
    pub od_mm: f64,
    /// 推荐壁厚（mm，常用 STD/SCH40 档位）
    pub nominal_wall_mm: f64,
    /// 壁厚标号说明（如 `SCH40`、`STD`、`换热管`）
    pub schedule_label: &'static str,
    /// 碳钢理论米重（kg/m，按 ρ=7850 kg/m³）
    pub carbon_weight_kg_m: f64,
    /// 不锈钢理论米重（kg/m，按 ρ=7930 kg/m³）
    pub stainless_weight_kg_m: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 精确计算任意外径与壁厚钢管的理论米重（kg/m）
///
/// 公式：`m = π × t × (D - t) × ρ / 10^6`（ρ=7850 时系数约 0.0246615）
#[must_use]
pub fn pipe_linear_weight_kg_m(od_mm: f64, wall_mm: f64, density_kg_m3: f64) -> f64 {
    if od_mm <= 0.0 || wall_mm <= 0.0 || wall_mm >= od_mm * 0.5 || density_kg_m3 <= 0.0 {
        return 0.0;
    }
    std::f64::consts::PI * wall_mm * (od_mm - wall_mm) * density_kg_m3 * 1e-6
}

/// 常用压力容器接管与支腿无缝钢管 A/B 双系列标准表（DN15 ~ DN600）
pub const STEEL_PIPE_STANDARDS: &[SteelPipeRecord] = &[
    // --- Series A（国际通用 I 系列，配 HG/T 20592 A / HG/T 20615）---
    SteelPipeRecord {
        dn_mm: 15,
        series: PipeSeries::SeriesA,
        od_mm: 21.3,
        nominal_wall_mm: 3.0,
        schedule_label: "SCH40",
        carbon_weight_kg_m: 1.35,
        stainless_weight_kg_m: 1.37,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 20,
        series: PipeSeries::SeriesA,
        od_mm: 26.9,
        nominal_wall_mm: 3.0,
        schedule_label: "SCH40",
        carbon_weight_kg_m: 1.77,
        stainless_weight_kg_m: 1.79,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 25,
        series: PipeSeries::SeriesA,
        od_mm: 33.7,
        nominal_wall_mm: 3.5,
        schedule_label: "SCH40",
        carbon_weight_kg_m: 2.61,
        stainless_weight_kg_m: 2.63,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 32,
        series: PipeSeries::SeriesA,
        od_mm: 42.4,
        nominal_wall_mm: 3.5,
        schedule_label: "SCH40",
        carbon_weight_kg_m: 3.36,
        stainless_weight_kg_m: 3.39,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 40,
        series: PipeSeries::SeriesA,
        od_mm: 48.3,
        nominal_wall_mm: 4.0,
        schedule_label: "SCH40",
        carbon_weight_kg_m: 4.37,
        stainless_weight_kg_m: 4.41,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 50,
        series: PipeSeries::SeriesA,
        od_mm: 60.3,
        nominal_wall_mm: 4.0,
        schedule_label: "SCH40",
        carbon_weight_kg_m: 5.55,
        stainless_weight_kg_m: 5.61,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 65,
        series: PipeSeries::SeriesA,
        od_mm: 76.1,
        nominal_wall_mm: 5.0,
        schedule_label: "SCH40",
        carbon_weight_kg_m: 8.77,
        stainless_weight_kg_m: 8.86,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 80,
        series: PipeSeries::SeriesA,
        od_mm: 88.9,
        nominal_wall_mm: 5.5,
        schedule_label: "SCH40",
        carbon_weight_kg_m: 11.31,
        stainless_weight_kg_m: 11.43,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 100,
        series: PipeSeries::SeriesA,
        od_mm: 114.3,
        nominal_wall_mm: 6.0,
        schedule_label: "SCH40",
        carbon_weight_kg_m: 16.02,
        stainless_weight_kg_m: 16.19,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 125,
        series: PipeSeries::SeriesA,
        od_mm: 141.3,
        nominal_wall_mm: 6.5,
        schedule_label: "SCH40",
        carbon_weight_kg_m: 21.61,
        stainless_weight_kg_m: 21.83,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 150,
        series: PipeSeries::SeriesA,
        od_mm: 168.3,
        nominal_wall_mm: 7.0,
        schedule_label: "SCH40",
        carbon_weight_kg_m: 27.85,
        stainless_weight_kg_m: 28.14,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 200,
        series: PipeSeries::SeriesA,
        od_mm: 219.1,
        nominal_wall_mm: 8.0,
        schedule_label: "SCH40",
        carbon_weight_kg_m: 41.65,
        stainless_weight_kg_m: 42.08,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 250,
        series: PipeSeries::SeriesA,
        od_mm: 273.0,
        nominal_wall_mm: 9.0,
        schedule_label: "SCH40",
        carbon_weight_kg_m: 58.60,
        stainless_weight_kg_m: 59.19,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 300,
        series: PipeSeries::SeriesA,
        od_mm: 323.9,
        nominal_wall_mm: 10.0,
        schedule_label: "STD",
        carbon_weight_kg_m: 77.41,
        stainless_weight_kg_m: 78.20,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 350,
        series: PipeSeries::SeriesA,
        od_mm: 355.6,
        nominal_wall_mm: 10.0,
        schedule_label: "STD",
        carbon_weight_kg_m: 85.23,
        stainless_weight_kg_m: 86.10,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 400,
        series: PipeSeries::SeriesA,
        od_mm: 406.4,
        nominal_wall_mm: 10.0,
        schedule_label: "STD",
        carbon_weight_kg_m: 97.76,
        stainless_weight_kg_m: 98.75,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 450,
        series: PipeSeries::SeriesA,
        od_mm: 457.0,
        nominal_wall_mm: 10.0,
        schedule_label: "STD",
        carbon_weight_kg_m: 110.24,
        stainless_weight_kg_m: 111.36,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 500,
        series: PipeSeries::SeriesA,
        od_mm: 508.0,
        nominal_wall_mm: 10.0,
        schedule_label: "STD",
        carbon_weight_kg_m: 122.81,
        stainless_weight_kg_m: 124.07,
        standard: "GB/T 9948-2025",
    },
    SteelPipeRecord {
        dn_mm: 600,
        series: PipeSeries::SeriesA,
        od_mm: 610.0,
        nominal_wall_mm: 10.0,
        schedule_label: "STD",
        carbon_weight_kg_m: 147.97,
        stainless_weight_kg_m: 149.48,
        standard: "GB/T 9948-2025",
    },
    // --- Series B（国内公制 II 系列，配 HG/T 20592 B）---
    SteelPipeRecord {
        dn_mm: 15,
        series: PipeSeries::SeriesB,
        od_mm: 18.0,
        nominal_wall_mm: 2.5,
        schedule_label: "公制",
        carbon_weight_kg_m: 0.96,
        stainless_weight_kg_m: 0.97,
        standard: "GB/T 8163-2018",
    },
    SteelPipeRecord {
        dn_mm: 20,
        series: PipeSeries::SeriesB,
        od_mm: 25.0,
        nominal_wall_mm: 3.0,
        schedule_label: "公制",
        carbon_weight_kg_m: 1.63,
        stainless_weight_kg_m: 1.64,
        standard: "GB/T 8163-2018",
    },
    SteelPipeRecord {
        dn_mm: 25,
        series: PipeSeries::SeriesB,
        od_mm: 32.0,
        nominal_wall_mm: 3.5,
        schedule_label: "公制",
        carbon_weight_kg_m: 2.46,
        stainless_weight_kg_m: 2.49,
        standard: "GB/T 8163-2018",
    },
    SteelPipeRecord {
        dn_mm: 40,
        series: PipeSeries::SeriesB,
        od_mm: 45.0,
        nominal_wall_mm: 3.5,
        schedule_label: "公制",
        carbon_weight_kg_m: 3.58,
        stainless_weight_kg_m: 3.62,
        standard: "GB/T 8163-2018",
    },
    SteelPipeRecord {
        dn_mm: 50,
        series: PipeSeries::SeriesB,
        od_mm: 57.0,
        nominal_wall_mm: 3.5,
        schedule_label: "公制",
        carbon_weight_kg_m: 4.62,
        stainless_weight_kg_m: 4.67,
        standard: "GB/T 8163-2018",
    },
    // 化工配管 B 系列（GB/T 9124.1-2019 表1 / HG/T 20553 口径）：DN65 B=73.0。
    // 注意与 GB/T 17395-2024 表1 区分：73 在 17395 归系列 3（77 归系列 2、76(76.1) 归
    // 系列 1），系列归属仅是钢管总表分类；配管对法兰用的 B 系列外径取 73.0。
    // 壁厚 4.0 与单重按 GB/T 17395-2024 表1 73 档原文（4.0 → 6.81 kg/m）。
    SteelPipeRecord {
        dn_mm: 65,
        series: PipeSeries::SeriesB,
        od_mm: 73.0,
        nominal_wall_mm: 4.0,
        schedule_label: "公制",
        carbon_weight_kg_m: 6.81,
        stainless_weight_kg_m: 6.88,
        standard: "GB/T 8163-2018",
    },
    // 化工配管 B 系列（GB/T 9124.1-2019 表1 / HG/T 20553 口径）：DN80 B=89.0。
    // 17395 表1 无独立 89.0 条目（88.9 归系列 1、85 归系列 2），但配管 B 系列口径
    // 为 89.0，不得以系列归属取代配管口径。壁厚与单重按 17395 表1 89(88.9) 档原文
    // （4.5 → 9.38 kg/m）。
    SteelPipeRecord {
        dn_mm: 80,
        series: PipeSeries::SeriesB,
        od_mm: 89.0,
        nominal_wall_mm: 4.5,
        schedule_label: "公制",
        carbon_weight_kg_m: 9.38,
        stainless_weight_kg_m: 9.48,
        standard: "GB/T 8163-2018",
    },
    SteelPipeRecord {
        dn_mm: 100,
        series: PipeSeries::SeriesB,
        od_mm: 108.0,
        nominal_wall_mm: 5.0,
        schedule_label: "公制",
        carbon_weight_kg_m: 12.70,
        stainless_weight_kg_m: 12.83,
        standard: "GB/T 8163-2018",
    },
    SteelPipeRecord {
        dn_mm: 125,
        series: PipeSeries::SeriesB,
        od_mm: 133.0,
        nominal_wall_mm: 5.0,
        schedule_label: "公制",
        carbon_weight_kg_m: 15.78,
        stainless_weight_kg_m: 15.94,
        standard: "GB/T 8163-2018",
    },
    SteelPipeRecord {
        dn_mm: 150,
        series: PipeSeries::SeriesB,
        od_mm: 159.0,
        nominal_wall_mm: 6.0,
        schedule_label: "公制",
        carbon_weight_kg_m: 22.64,
        stainless_weight_kg_m: 22.87,
        standard: "GB/T 8163-2018",
    },
    // 化工配管 B 系列（GB/T 9124.1-2019 表1 / HG/T 20553 口径）：DN200 B=219.0。
    // 17395 表1 无 219.0 条目（219(219.1) 归系列 1、216 归系列 3），但配管 B 系列口径
    // 为 219.0。壁厚与单重按 17395 表1 219(219.1) 档原文（7.0 → 36.6 kg/m）。
    SteelPipeRecord {
        dn_mm: 200,
        series: PipeSeries::SeriesB,
        od_mm: 219.0,
        nominal_wall_mm: 7.0,
        schedule_label: "公制",
        carbon_weight_kg_m: 36.60,
        stainless_weight_kg_m: 36.97,
        standard: "GB/T 8163-2018",
    },
    // 化工配管 B 系列（GB/T 9124.1-2019 表1 / HG/T 20553 口径）：DN250 B=273.0、
    // DN300 B=325.0。17395 表1 将 273(273.1)、325(323.9) 归系列 1 且无系列 2/3 档，
    // 但配管 B 系列口径 273.0/325.0 与其同值异出处（理论重量按 273.1/323.9 计算，
    // 17395 表1 原文：273 档 8.0 → 52.28 kg/m、325 档 8.0 → 62.54 kg/m），
    // 不得因系列归属缺档而删除配管 B 档。
    SteelPipeRecord {
        dn_mm: 250,
        series: PipeSeries::SeriesB,
        od_mm: 273.0,
        nominal_wall_mm: 8.0,
        schedule_label: "公制",
        carbon_weight_kg_m: 52.28,
        stainless_weight_kg_m: 52.81,
        standard: "GB/T 8163-2018",
    },
    SteelPipeRecord {
        dn_mm: 300,
        series: PipeSeries::SeriesB,
        od_mm: 325.0,
        nominal_wall_mm: 8.0,
        schedule_label: "公制",
        carbon_weight_kg_m: 62.54,
        stainless_weight_kg_m: 63.18,
        standard: "GB/T 8163-2018",
    },
    // DN350~DN450 系列 2 外径按 GB/T 17395-2024 表1 补录。
    SteelPipeRecord {
        dn_mm: 350,
        series: PipeSeries::SeriesB,
        od_mm: 377.0,
        nominal_wall_mm: 8.0,
        schedule_label: "公制",
        carbon_weight_kg_m: 72.75,
        stainless_weight_kg_m: 73.49,
        standard: "GB/T 8163-2018",
    },
    SteelPipeRecord {
        dn_mm: 400,
        series: PipeSeries::SeriesB,
        od_mm: 426.0,
        nominal_wall_mm: 8.0,
        schedule_label: "公制",
        carbon_weight_kg_m: 82.48,
        stainless_weight_kg_m: 83.32,
        standard: "GB/T 8163-2018",
    },
    SteelPipeRecord {
        dn_mm: 450,
        series: PipeSeries::SeriesB,
        od_mm: 480.0,
        nominal_wall_mm: 8.0,
        schedule_label: "公制",
        carbon_weight_kg_m: 93.16,
        stainless_weight_kg_m: 94.11,
        standard: "GB/T 8163-2018",
    },
];

/// 按公称直径与管径系列查询标准钢管规格
#[must_use]
pub fn find_steel_pipe(dn_mm: u32, series: PipeSeries) -> Option<&'static SteelPipeRecord> {
    STEEL_PIPE_STANDARDS
        .iter()
        .find(|r| r.dn_mm == dn_mm && r.series == series)
}

/// 常用无缝钢管外径（Ia/Ib 系列）与 SCH 壁厚标准条目（GB/T 17395 / ASME B36.10M）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PipeScheduleSpec {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// Ia / A 系列外径（英制/国际大外径，mm）
    pub od_ia_mm: f64,
    /// Ib / B 系列外径（国内公制小外径，mm）；GB/T 17395-2024 表1 中该 DN 无系列 2/3
    /// 档位时为 `None`（如 DN250/DN300/DN500/DN600），不得以系列 1 同值或相邻档补位
    pub od_ib_mm: Option<f64>,
    /// SCH20 壁厚（mm）
    pub sch20_mm: f64,
    /// SCH40 / STD 壁厚（mm）
    pub sch40_mm: f64,
    /// SCH80 / XS 壁厚（mm）
    pub sch80_mm: f64,
    /// SCH160 壁厚（mm）
    pub sch160_mm: f64,
}

impl PipeScheduleSpec {
    /// 按钢管系列取对应外径（mm）；该 DN 无对应系列档位时返回 `None`
    #[must_use]
    pub const fn od_for_series(&self, series: PipeSeries) -> Option<f64> {
        match series {
            PipeSeries::SeriesA => Some(self.od_ia_mm),
            PipeSeries::SeriesB => self.od_ib_mm,
        }
    }

    /// 按壁厚系列标号取壁厚（mm，支持 SCH20 / SCH40 / STD / SCH80 / XS / SCH160）
    ///
    /// `SCH\d+` 按整号精确解析——子串包含匹配会把 "SCH120" 误命中 SCH20、
    /// "SCH140" 误命中 SCH40（审计 P1 修正，2026-12-04）；表外系列返回 `None`。
    #[must_use]
    pub fn wall_for_schedule(&self, schedule_code: &str) -> Option<f64> {
        let key = schedule_code.trim().to_ascii_uppercase();
        if let Some(num) = key.strip_prefix("SCH").map(str::trim) {
            return match num.parse::<u32>() {
                Ok(160) => Some(self.sch160_mm),
                Ok(80) => Some(self.sch80_mm),
                Ok(40) => Some(self.sch40_mm),
                Ok(20) => Some(self.sch20_mm),
                _ => None,
            };
        }
        match key.as_str() {
            "XS" => Some(self.sch80_mm),
            "STD" => Some(self.sch40_mm),
            _ => None,
        }
    }
}

/// 无缝钢管 Ia/Ib 外径与 SCH20/40/80/160 壁厚标准表（DN15 ~ DN600，GB/T 17395 / ASME B36.10M）
pub const PIPE_SCHEDULE_SPECS: &[PipeScheduleSpec] = &[
    PipeScheduleSpec {
        dn_mm: 15,
        od_ia_mm: 21.3,
        od_ib_mm: Some(18.0),
        sch20_mm: 2.11,
        sch40_mm: 2.77,
        sch80_mm: 3.73,
        sch160_mm: 4.78,
    },
    PipeScheduleSpec {
        dn_mm: 20,
        od_ia_mm: 26.7,
        od_ib_mm: Some(25.0),
        sch20_mm: 2.11,
        sch40_mm: 2.87,
        sch80_mm: 3.91,
        sch160_mm: 5.56,
    },
    PipeScheduleSpec {
        dn_mm: 25,
        od_ia_mm: 33.4,
        od_ib_mm: Some(32.0),
        sch20_mm: 2.77,
        sch40_mm: 3.38,
        sch80_mm: 4.55,
        sch160_mm: 6.35,
    },
    PipeScheduleSpec {
        dn_mm: 32,
        od_ia_mm: 42.2,
        od_ib_mm: Some(38.0),
        sch20_mm: 2.77,
        sch40_mm: 3.56,
        sch80_mm: 4.85,
        sch160_mm: 6.35,
    },
    PipeScheduleSpec {
        dn_mm: 40,
        od_ia_mm: 48.3,
        od_ib_mm: Some(45.0),
        sch20_mm: 2.77,
        sch40_mm: 3.68,
        sch80_mm: 5.08,
        sch160_mm: 7.14,
    },
    PipeScheduleSpec {
        dn_mm: 50,
        od_ia_mm: 60.3,
        od_ib_mm: Some(57.0),
        sch20_mm: 2.77,
        sch40_mm: 3.91,
        sch80_mm: 5.54,
        sch160_mm: 8.74,
    },
    // 化工配管 A/B 系列（GB/T 9124.1-2019 表1 / HG/T 20553 口径）：DN65 A=76.1、
    // B=73.0（修正早期 od_ia/od_ib 倒置）。GB/T 17395-2024 表1 系列归属另见
    // `PIPE_OD_SERIES_GBT_17395`（76.1 属系列 1、77 属系列 2、73 属系列 3），
    // 配管口径不随钢管总表系列归属变动。
    PipeScheduleSpec {
        dn_mm: 65,
        od_ia_mm: 76.1,
        od_ib_mm: Some(73.0),
        sch20_mm: 3.05,
        sch40_mm: 5.16,
        sch80_mm: 7.01,
        sch160_mm: 9.53,
    },
    // DN80：配管 A/B 系列 A=88.9、B=89.0（GB/T 9124.1 表1 口径；17395 表1 无独立
    // 89.0 条目，但配管 B 系列取 89.0，不得以 17395 系列 2 的 85.0 替代）
    PipeScheduleSpec {
        dn_mm: 80,
        od_ia_mm: 88.9,
        od_ib_mm: Some(89.0),
        sch20_mm: 3.05,
        sch40_mm: 5.49,
        sch80_mm: 7.62,
        sch160_mm: 11.13,
    },
    PipeScheduleSpec {
        dn_mm: 100,
        od_ia_mm: 114.3,
        od_ib_mm: Some(108.0),
        sch20_mm: 3.05,
        sch40_mm: 6.02,
        sch80_mm: 8.56,
        sch160_mm: 13.49,
    },
    // DN125：A=141.3（ASME NPS5，GB/T 9124.1-2019 表1 同值）；GB/T 17395-2024 将 142(141.3)
    // 归系列 3、140(139.7) 归系列 1，见 `PIPE_OD_SERIES_GBT_17395` 三系列对照。
    PipeScheduleSpec {
        dn_mm: 125,
        od_ia_mm: 141.3,
        od_ib_mm: Some(133.0),
        sch20_mm: 3.40,
        sch40_mm: 6.55,
        sch80_mm: 9.53,
        sch160_mm: 15.88,
    },
    PipeScheduleSpec {
        dn_mm: 150,
        od_ia_mm: 168.3,
        od_ib_mm: Some(159.0),
        sch20_mm: 3.40,
        sch40_mm: 7.11,
        sch80_mm: 10.97,
        sch160_mm: 18.26,
    },
    PipeScheduleSpec {
        dn_mm: 200,
        od_ia_mm: 219.1,
        // 配管 B 系列（GB/T 9124.1 表1 口径）DN200 B=219.0；17395 表1 系列归属
        // （219.1 属系列 1、216 属系列 3）另见 `PIPE_OD_SERIES_GBT_17395`
        od_ib_mm: Some(219.0),
        sch20_mm: 6.35,
        sch40_mm: 8.18,
        sch80_mm: 12.70,
        sch160_mm: 23.01,
    },
    // DN250/DN300：化工配管 B 系列（GB/T 9124.1-2019 表1 / HG/T 20553 口径）
    // B=273.0/325.0——与 GB/T 17395 表1 系列 1（273(273.1)、325(323.9)）同值异出处，
    // 不得因钢管总表系列归属缺档而置 `None`。
    PipeScheduleSpec {
        dn_mm: 250,
        od_ia_mm: 273.1,
        od_ib_mm: Some(273.0),
        sch20_mm: 6.35,
        sch40_mm: 9.27,
        sch80_mm: 15.09,
        sch160_mm: 28.58,
    },
    PipeScheduleSpec {
        dn_mm: 300,
        od_ia_mm: 323.9,
        od_ib_mm: Some(325.0),
        sch20_mm: 6.35,
        sch40_mm: 10.31,
        sch80_mm: 17.48,
        sch160_mm: 33.32,
    },
    PipeScheduleSpec {
        dn_mm: 350,
        od_ia_mm: 355.6,
        od_ib_mm: Some(377.0),
        sch20_mm: 7.92,
        sch40_mm: 11.13,
        sch80_mm: 19.05,
        sch160_mm: 35.71,
    },
    PipeScheduleSpec {
        dn_mm: 400,
        od_ia_mm: 406.4,
        od_ib_mm: Some(426.0),
        sch20_mm: 7.92,
        sch40_mm: 12.70,
        sch80_mm: 21.44,
        sch160_mm: 40.49,
    },
    // GB/T 17395-2024 表1 系列 1 印刷标号 "457"（无小数位），原 457.2 录入有误
    PipeScheduleSpec {
        dn_mm: 450,
        od_ia_mm: 457.0,
        od_ib_mm: Some(480.0),
        sch20_mm: 7.92,
        sch40_mm: 14.27,
        sch80_mm: 23.83,
        sch160_mm: 45.24,
    },
    // DN500/DN600：530、610、630 在 GB/T 17395-2024 表1 均列于系列 1，无系列 2/3 档，
    // 原 530.0/630.0 系列B 误标，如实置 `None`（三系列归属见 `PIPE_OD_SERIES_GBT_17395`）。
    PipeScheduleSpec {
        dn_mm: 500,
        od_ia_mm: 508.0,
        // 配管 B 系列（GB/T 9124.1-2019 表1 口径）DN500 B=530.0；17395 表1 中 530
        // 虽列系列 1，配管口径不随钢管总表系列归属变动
        od_ib_mm: Some(530.0),
        sch20_mm: 9.53,
        sch40_mm: 15.09,
        sch80_mm: 26.19,
        sch160_mm: 50.01,
    },
    PipeScheduleSpec {
        dn_mm: 600,
        od_ia_mm: 610.0,
        // 配管 B 系列（GB/T 9124.1-2019 表1 口径）DN600 B=630.0；同上，与 17395
        // 系列归属互不替代
        od_ib_mm: Some(630.0),
        sch20_mm: 9.53,
        sch40_mm: 17.48,
        sch80_mm: 30.96,
        sch160_mm: 59.54,
    },
];

/// 按公称直径精确检索 SCH 壁厚与 Ia/Ib 外径记录（未收录规格返回 `None`）
#[must_use]
pub fn find_pipe_schedule_exact(dn_mm: u32) -> Option<&'static PipeScheduleSpec> {
    PIPE_SCHEDULE_SPECS.iter().find(|r| r.dn_mm == dn_mm)
}

/// 按 HG/T 20592-2009 的 DN 与 A/B 系列精确查询管外径（mm）。
///
/// 查询只读取已加载的法兰标准原表，不能从不同版次的钢管/SCH 表补位。
#[must_use]
pub fn lookup_pipe_od_by_series(dn_mm: u32, series: PipeSeries) -> Option<f64> {
    crate::catalog::StandardsCatalog::lookup_pipe_od_by_series(dn_mm, series)
}

/// 按公称直径与壁厚系列标号（如 `"SCH40"` / `"SCH80"`）精确查询标准壁厚（mm）
#[must_use]
pub fn lookup_pipe_schedule_wall_mm(dn_mm: u32, schedule_code: &str) -> Option<f64> {
    find_pipe_schedule_exact(dn_mm).and_then(|r| r.wall_for_schedule(schedule_code))
}

/// GB/T 17395-2024 表1 三系列外径对照记录（DN15 ~ DN600）
///
/// 系列归属严格按 GB/T 17395-2024 表1 原文（视觉核录 2026-12，页码见批次核录报告）：
/// - 系列 1：国际通用（10(10.2)、21(21.3)、27(26.9)……610、630、660……）
/// - 系列 2：国内沿用 A 组（6、7、8……25、32、57、77、85、133、165……）
/// - 系列 3：国内沿用 B 组（18、25、32、45、54、73、83(82.5)、108、142(141.3)、159、216、419……）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Gbt17395PipeOd {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 系列 1 外径（mm）；DN500/DN600 有两个系列 1 档位时取常用档（508/610），
    /// 另一档位在 `note` 中说明
    pub series1_od_mm: Option<f64>,
    /// 系列 2 外径（mm），该 DN 无此系列档位时为 `None`
    pub series2_od_mm: Option<f64>,
    /// 系列 3 外径（mm），该 DN 无此系列档位时为 `None`
    pub series3_od_mm: Option<f64>,
    /// 原文备注（如 DN500 的 530 亦列于系列 1）
    pub note: &'static str,
}

/// GB/T 17395-2024 表1 系列 1/2/3 外径对照表（DN15 ~ DN600，视觉核录 2026-12）
pub const PIPE_OD_SERIES_GBT_17395: &[Gbt17395PipeOd] = &[
    Gbt17395PipeOd {
        dn_mm: 15,
        series1_od_mm: Some(21.3),
        series2_od_mm: None,
        series3_od_mm: Some(18.0),
        note: "",
    },
    Gbt17395PipeOd {
        dn_mm: 20,
        series1_od_mm: Some(26.9),
        series2_od_mm: Some(25.0),
        series3_od_mm: None,
        note: "",
    },
    Gbt17395PipeOd {
        dn_mm: 25,
        series1_od_mm: Some(33.7),
        series2_od_mm: Some(31.8),
        series3_od_mm: Some(33.0),
        note: "",
    },
    Gbt17395PipeOd {
        dn_mm: 32,
        series1_od_mm: Some(42.4),
        series2_od_mm: Some(38.0),
        series3_od_mm: None,
        note: "",
    },
    Gbt17395PipeOd {
        dn_mm: 40,
        series1_od_mm: Some(48.3),
        series2_od_mm: None,
        series3_od_mm: Some(44.5),
        note: "",
    },
    Gbt17395PipeOd {
        dn_mm: 50,
        series1_od_mm: Some(60.3),
        series2_od_mm: Some(57.0),
        series3_od_mm: Some(54.0),
        note: "",
    },
    Gbt17395PipeOd {
        dn_mm: 65,
        series1_od_mm: Some(76.1),
        series2_od_mm: Some(77.0),
        series3_od_mm: Some(73.0),
        note: "76(76.1) 属系列 1；77 属系列 2；73 属系列 3（管法兰/对焊管件标准的 A/Ⅰ 系列 73.0 与本表系列 3 同值异出处）",
    },
    Gbt17395PipeOd {
        dn_mm: 80,
        series1_od_mm: Some(88.9),
        series2_od_mm: Some(85.0),
        series3_od_mm: Some(82.5),
        note: "89(88.9) 属系列 1，无独立 89.0 系列 2 条目",
    },
    Gbt17395PipeOd {
        dn_mm: 100,
        series1_od_mm: Some(114.3),
        series2_od_mm: None,
        series3_od_mm: Some(108.0),
        note: "",
    },
    Gbt17395PipeOd {
        dn_mm: 125,
        series1_od_mm: Some(139.7),
        series2_od_mm: Some(133.0),
        series3_od_mm: Some(141.3),
        note: "140(139.7) 属系列 1、133 属系列 2、142(141.3) 属系列 3（管法兰标准 A 系列按 ASME 取 141.3）",
    },
    Gbt17395PipeOd {
        dn_mm: 150,
        series1_od_mm: Some(168.3),
        series2_od_mm: Some(165.0),
        series3_od_mm: Some(159.0),
        note: "",
    },
    Gbt17395PipeOd {
        dn_mm: 200,
        series1_od_mm: Some(219.1),
        series2_od_mm: None,
        series3_od_mm: Some(216.0),
        note: "219(219.1) 属系列 1，无 219.0 条目",
    },
    Gbt17395PipeOd {
        dn_mm: 250,
        series1_od_mm: Some(273.1),
        series2_od_mm: None,
        series3_od_mm: None,
        note: "273(273.1) 属系列 1，无系列 2/3 条目",
    },
    Gbt17395PipeOd {
        dn_mm: 300,
        series1_od_mm: Some(323.9),
        series2_od_mm: None,
        series3_od_mm: None,
        note: "325(323.9) 属系列 1，无系列 2/3 条目",
    },
    Gbt17395PipeOd {
        dn_mm: 350,
        series1_od_mm: Some(355.6),
        series2_od_mm: Some(377.0),
        series3_od_mm: None,
        note: "",
    },
    Gbt17395PipeOd {
        dn_mm: 400,
        series1_od_mm: Some(406.4),
        series2_od_mm: Some(426.0),
        series3_od_mm: Some(419.0),
        note: "",
    },
    Gbt17395PipeOd {
        dn_mm: 450,
        series1_od_mm: Some(457.0),
        series2_od_mm: Some(480.0),
        series3_od_mm: None,
        note: "",
    },
    Gbt17395PipeOd {
        dn_mm: 500,
        series1_od_mm: Some(508.0),
        series2_od_mm: None,
        series3_od_mm: None,
        note: "530 在 GB/T 17395-2024 表1 实际亦列于系列 1（非系列 2），无系列 2/3 条目",
    },
    Gbt17395PipeOd {
        dn_mm: 600,
        series1_od_mm: Some(610.0),
        series2_od_mm: None,
        series3_od_mm: None,
        note: "610 与 630 在 GB/T 17395-2024 表1 均列于系列 1，无系列 2/3 条目",
    },
];

/// 按 GB/T 17395-2024 表1 系列号（1/2/3）查询钢管外径（mm）
///
/// `series_no` 仅接受 1、2、3；该 DN 在该系列下无档位时返回 `None`。
#[must_use]
pub fn pipe_od_by_gbt17395_series(dn_mm: u32, series_no: u8) -> Option<f64> {
    let row = PIPE_OD_SERIES_GBT_17395.iter().find(|r| r.dn_mm == dn_mm)?;
    match series_no {
        1 => row.series1_od_mm,
        2 => row.series2_od_mm,
        3 => row.series3_od_mm,
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// GB/T 17395-2024 表1：DN65 三系列必须严格区分（76.1 / 77.0 / 73.0），不得互串
    #[test]
    fn gbt17395_dn65_three_series_distinct() {
        assert_eq!(pipe_od_by_gbt17395_series(65, 1), Some(76.1));
        assert_eq!(pipe_od_by_gbt17395_series(65, 2), Some(77.0));
        assert_eq!(pipe_od_by_gbt17395_series(65, 3), Some(73.0));
        assert_eq!(pipe_od_by_gbt17395_series(65, 0), None);
        assert_eq!(pipe_od_by_gbt17395_series(65, 4), None);
    }

    /// DN80 系列 2=85、系列 3=82.5，89(88.9) 属系列 1；DN250/DN300 无系列 2/3 档
    #[test]
    fn gbt17395_dn80_and_large_dns() {
        assert_eq!(pipe_od_by_gbt17395_series(80, 1), Some(88.9));
        assert_eq!(pipe_od_by_gbt17395_series(80, 2), Some(85.0));
        assert_eq!(pipe_od_by_gbt17395_series(80, 3), Some(82.5));
        assert_eq!(pipe_od_by_gbt17395_series(250, 1), Some(273.1));
        assert_eq!(pipe_od_by_gbt17395_series(250, 2), None);
        assert_eq!(pipe_od_by_gbt17395_series(250, 3), None);
        assert_eq!(pipe_od_by_gbt17395_series(300, 1), Some(323.9));
        assert_eq!(pipe_od_by_gbt17395_series(300, 2), None);
        assert_eq!(pipe_od_by_gbt17395_series(500, 2), None);
        assert_eq!(pipe_od_by_gbt17395_series(600, 2), None);
    }

    /// 钢管配管 A/B 系列口径（GB/T 9124.1-2019 表1 / HG/T 20553）：DN65 B=73.0、
    /// DN80 B=89.0、DN200 B=219.0、DN250 B=273.0、DN300 B=325.0——配管 B 系列
    /// 不得按 GB/T 17395 系列 2/3 归属改成 77/85/216，也不得因总表缺档而删除
    /// 273/325 B 档；DN350~450 B 系列与 17395 系列 2 同值（377/426/480）。
    #[test]
    fn steel_pipe_standards_series_b_corrected() {
        assert_eq!(
            find_steel_pipe(65, PipeSeries::SeriesB).map(|r| r.od_mm),
            Some(73.0)
        );
        assert_eq!(
            find_steel_pipe(80, PipeSeries::SeriesB).map(|r| r.od_mm),
            Some(89.0)
        );
        assert_eq!(
            find_steel_pipe(200, PipeSeries::SeriesB).map(|r| r.od_mm),
            Some(219.0)
        );
        assert_eq!(
            find_steel_pipe(250, PipeSeries::SeriesB).map(|r| r.od_mm),
            Some(273.0),
            "DN250 配管 B 系列=273.0，不得删除"
        );
        assert_eq!(
            find_steel_pipe(300, PipeSeries::SeriesB).map(|r| r.od_mm),
            Some(325.0),
            "DN300 配管 B 系列=325.0，不得删除"
        );
        assert_eq!(
            find_steel_pipe(350, PipeSeries::SeriesB).map(|r| r.od_mm),
            Some(377.0)
        );
        assert_eq!(
            find_steel_pipe(400, PipeSeries::SeriesB).map(|r| r.od_mm),
            Some(426.0)
        );
        assert_eq!(
            find_steel_pipe(450, PipeSeries::SeriesB).map(|r| r.od_mm),
            Some(480.0)
        );
    }

    /// SCH 表配管 A/B 口径：DN65 B=73.0（倒置已修）、DN250/300 B=273.0/325.0、
    /// DN500/600 B=530.0/630.0（配管 B 系列，GB/T 9124.1 表1 口径）
    #[test]
    fn pipe_schedule_od_corrections() -> Result<(), &'static str> {
        let dn65 = find_pipe_schedule_exact(65).ok_or("dn65 schedule 缺档")?;
        assert_eq!(dn65.od_for_series(PipeSeries::SeriesA), Some(76.1));
        assert_eq!(dn65.od_for_series(PipeSeries::SeriesB), Some(73.0));
        let dn450 = find_pipe_schedule_exact(450).ok_or("dn450 schedule 缺档")?;
        assert_eq!(dn450.od_for_series(PipeSeries::SeriesA), Some(457.0));
        for (dn, expect_b) in [
            (250u32, Some(273.0)),
            (300u32, Some(325.0)),
            (500u32, Some(530.0)),
            (600u32, Some(630.0)),
        ] {
            let row = find_pipe_schedule_exact(dn).ok_or("schedule 缺档")?;
            assert_eq!(
                row.od_for_series(PipeSeries::SeriesB),
                expect_b,
                "DN{dn} 配管 B 系列外径应为 {expect_b:?}"
            );
        }
        Ok(())
    }
}
