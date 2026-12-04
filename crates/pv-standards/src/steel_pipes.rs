//! 承压设备用无缝钢管、焊接钢管与换热管 A/B 系列外径与米重标准表
//!
//! 覆盖标准：
//! - `GB/T 9948-2025` 《石油裂化用无缝钢管》
//! - `GB/T 13296-2023` 《锅炉、热交换器用不锈钢无缝钢管》
//! - `GB/T 8163-2018` 《输送流体用无缝钢管》
//! - `ASME B36.10M / B36.19M` 管子外径系列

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
    SteelPipeRecord {
        dn_mm: 80,
        series: PipeSeries::SeriesB,
        od_mm: 89.0,
        nominal_wall_mm: 4.5,
        schedule_label: "公制",
        carbon_weight_kg_m: 9.38,
        stainless_weight_kg_m: 9.47,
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
];

/// 按公称直径与管径系列查询标准钢管规格
#[must_use]
pub fn find_steel_pipe(dn_mm: u32, series: PipeSeries) -> Option<&'static SteelPipeRecord> {
    STEEL_PIPE_STANDARDS
        .iter()
        .find(|r| r.dn_mm == dn_mm && r.series == series)
        .or_else(|| {
            STEEL_PIPE_STANDARDS
                .iter()
                .filter(|r| r.series == series)
                .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
        })
}

/// 常用无缝钢管外径（Ia/Ib 系列）与 SCH 壁厚标准条目（GB/T 17395 / ASME B36.10M）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PipeScheduleSpec {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// Ia / A 系列外径（英制/国际大外径，mm）
    pub od_ia_mm: f64,
    /// Ib / B 系列外径（国内公制小外径，mm）
    pub od_ib_mm: f64,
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
    /// 按钢管系列取对应外径（mm）
    #[must_use]
    pub const fn od_for_series(&self, series: PipeSeries) -> f64 {
        match series {
            PipeSeries::SeriesA => self.od_ia_mm,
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
        od_ib_mm: 18.0,
        sch20_mm: 2.11,
        sch40_mm: 2.77,
        sch80_mm: 3.73,
        sch160_mm: 4.78,
    },
    PipeScheduleSpec {
        dn_mm: 20,
        od_ia_mm: 26.7,
        od_ib_mm: 25.0,
        sch20_mm: 2.11,
        sch40_mm: 2.87,
        sch80_mm: 3.91,
        sch160_mm: 5.56,
    },
    PipeScheduleSpec {
        dn_mm: 25,
        od_ia_mm: 33.4,
        od_ib_mm: 32.0,
        sch20_mm: 2.77,
        sch40_mm: 3.38,
        sch80_mm: 4.55,
        sch160_mm: 6.35,
    },
    PipeScheduleSpec {
        dn_mm: 32,
        od_ia_mm: 42.2,
        od_ib_mm: 38.0,
        sch20_mm: 2.77,
        sch40_mm: 3.56,
        sch80_mm: 4.85,
        sch160_mm: 6.35,
    },
    PipeScheduleSpec {
        dn_mm: 40,
        od_ia_mm: 48.3,
        od_ib_mm: 45.0,
        sch20_mm: 2.77,
        sch40_mm: 3.68,
        sch80_mm: 5.08,
        sch160_mm: 7.14,
    },
    PipeScheduleSpec {
        dn_mm: 50,
        od_ia_mm: 60.3,
        od_ib_mm: 57.0,
        sch20_mm: 2.77,
        sch40_mm: 3.91,
        sch80_mm: 5.54,
        sch160_mm: 8.74,
    },
    PipeScheduleSpec {
        dn_mm: 65,
        od_ia_mm: 73.0,
        od_ib_mm: 76.0,
        sch20_mm: 3.05,
        sch40_mm: 5.16,
        sch80_mm: 7.01,
        sch160_mm: 9.53,
    },
    PipeScheduleSpec {
        dn_mm: 80,
        od_ia_mm: 88.9,
        od_ib_mm: 89.0,
        sch20_mm: 3.05,
        sch40_mm: 5.49,
        sch80_mm: 7.62,
        sch160_mm: 11.13,
    },
    PipeScheduleSpec {
        dn_mm: 100,
        od_ia_mm: 114.3,
        od_ib_mm: 108.0,
        sch20_mm: 3.05,
        sch40_mm: 6.02,
        sch80_mm: 8.56,
        sch160_mm: 13.49,
    },
    PipeScheduleSpec {
        dn_mm: 125,
        od_ia_mm: 141.3,
        od_ib_mm: 133.0,
        sch20_mm: 3.40,
        sch40_mm: 6.55,
        sch80_mm: 9.53,
        sch160_mm: 15.88,
    },
    PipeScheduleSpec {
        dn_mm: 150,
        od_ia_mm: 168.3,
        od_ib_mm: 159.0,
        sch20_mm: 3.40,
        sch40_mm: 7.11,
        sch80_mm: 10.97,
        sch160_mm: 18.26,
    },
    PipeScheduleSpec {
        dn_mm: 200,
        od_ia_mm: 219.1,
        od_ib_mm: 219.0,
        sch20_mm: 6.35,
        sch40_mm: 8.18,
        sch80_mm: 12.70,
        sch160_mm: 23.01,
    },
    PipeScheduleSpec {
        dn_mm: 250,
        od_ia_mm: 273.1,
        od_ib_mm: 273.0,
        sch20_mm: 6.35,
        sch40_mm: 9.27,
        sch80_mm: 15.09,
        sch160_mm: 28.58,
    },
    PipeScheduleSpec {
        dn_mm: 300,
        od_ia_mm: 323.9,
        od_ib_mm: 325.0,
        sch20_mm: 6.35,
        sch40_mm: 10.31,
        sch80_mm: 17.48,
        sch160_mm: 33.32,
    },
    PipeScheduleSpec {
        dn_mm: 350,
        od_ia_mm: 355.6,
        od_ib_mm: 377.0,
        sch20_mm: 7.92,
        sch40_mm: 11.13,
        sch80_mm: 19.05,
        sch160_mm: 35.71,
    },
    PipeScheduleSpec {
        dn_mm: 400,
        od_ia_mm: 406.4,
        od_ib_mm: 426.0,
        sch20_mm: 7.92,
        sch40_mm: 12.70,
        sch80_mm: 21.44,
        sch160_mm: 40.49,
    },
    PipeScheduleSpec {
        dn_mm: 450,
        od_ia_mm: 457.2,
        od_ib_mm: 480.0,
        sch20_mm: 7.92,
        sch40_mm: 14.27,
        sch80_mm: 23.83,
        sch160_mm: 45.24,
    },
    PipeScheduleSpec {
        dn_mm: 500,
        od_ia_mm: 508.0,
        od_ib_mm: 530.0,
        sch20_mm: 9.53,
        sch40_mm: 15.09,
        sch80_mm: 26.19,
        sch160_mm: 50.01,
    },
    PipeScheduleSpec {
        dn_mm: 600,
        od_ia_mm: 610.0,
        od_ib_mm: 630.0,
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

/// 按公称直径与 A/B 配管系列精确查询标准管外径（mm）
#[must_use]
pub fn lookup_pipe_od_by_series(dn_mm: u32, series: PipeSeries) -> Option<f64> {
    STEEL_PIPE_STANDARDS
        .iter()
        .find(|r| r.dn_mm == dn_mm && r.series == series)
        .map(|r| r.od_mm)
        .or_else(|| find_pipe_schedule_exact(dn_mm).map(|r| r.od_for_series(series)))
}

/// 按公称直径与壁厚系列标号（如 `"SCH40"` / `"SCH80"`）精确查询标准壁厚（mm）
#[must_use]
pub fn lookup_pipe_schedule_wall_mm(dn_mm: u32, schedule_code: &str) -> Option<f64> {
    find_pipe_schedule_exact(dn_mm).and_then(|r| r.wall_for_schedule(schedule_code))
}
