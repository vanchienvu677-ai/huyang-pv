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
