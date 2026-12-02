//! 压力容器工程规范速查引擎（借鉴 VCAD `stress`/`modu`/`tempa`/`sch`/`fmawp`/`nproj`/`baow`）
//!
//! 为强度计算书与桌面端实时弹窗/速查工具箱提供单一真源：
//! - `GB/T 150.2-2024` 常用受压钢材**按厚度分组**的许用应力 `[σ]^t`、弹性模量 `E^t` 与平均线膨胀系数 `α`
//! - `GB/T 17395 / ASME B36.10M` 无缝钢管 Ia/Ib 外径与 SCH20/40/80/160 壁厚速查
//! - `HG/T 20592-2009` 钢制管法兰各温度下最大允许工作压力 (MAWP) 速查
//! - `HG/T 20583-2020` 接管最小外伸高度速查（含保温层厚度与螺栓拆卸空间）
//! - 整机油漆外表面积、保温层表面积/体积/重量与外护铁皮面积估算

use pv_geom::formulas::{cone_props, elliptical_head_2to1_surface_area_m2};
use pv_model::{AttachmentKind, MainComponentKind, NodeId, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// 温度节点（℃）：扩展至 20~650℃（20/100/150/200/250/300/350/400/450/500/550/600/650）
const TEMP_GRID: [f64; 13] = [
    20.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0, 450.0, 500.0, 550.0, 600.0, 650.0,
];

/// 将既定已验证的 20~400℃（前 8 节点）许用应力映射至 13 节点网格；450~650℃ 留 None
/// TODO(溯源): 待对照 GB/T 150.2-2024 原版纸质扫描件逐牌号填入 450~650℃ 许用应力
const fn band8(a: [f64; 8]) -> [Option<f64>; 13] {
    [
        Some(a[0]),
        Some(a[1]),
        Some(a[2]),
        Some(a[3]),
        Some(a[4]),
        Some(a[5]),
        Some(a[6]),
        Some(a[7]),
        None,
        None,
        None,
        None,
        None,
    ]
}

const SKELETON_SIGMA_NONE: [Option<f64>; 13] = [None; 13];

/// GB/T 713 / GB/T 24511 按名义壁厚分档计算典型钢板厚度负偏差 `C1`（mm）
///
/// TODO(溯源): 极端厚板（>100mm）与特种镍基合金板负偏差待对照对应材质产品标准原文复核
#[must_use]
pub fn gb150_plate_negative_tolerance_c1_mm(is_stainless: bool, thickness_mm: f64) -> f64 {
    if !thickness_mm.is_finite() || thickness_mm <= 0.0 {
        return 0.3;
    }
    if is_stainless {
        // GB/T 24511 热轧不锈钢板常见负偏差：≤15mm 取 0.3，>15~50mm 取 0.5，>50mm 取 0.8
        if thickness_mm <= 15.0 {
            0.3
        } else if thickness_mm <= 50.0 {
            0.5
        } else {
            0.8
        }
    } else {
        // GB/T 713 承压碳钢/低合金热轧钢板典型负偏差：≤50mm 取 0.3，>50mm 按 0.8（具体可订货约定）
        if thickness_mm <= 50.0 { 0.3 } else { 0.8 }
    }
}

/// GB/T 150.2-2024 按厚度分组的材料许用应力带
#[derive(Debug, Clone, Copy)]
struct StressThicknessBand {
    /// 厚度上限（mm，含本数）
    max_thickness_mm: f64,
    /// 厚度区间标签
    thickness_label: &'static str,
    /// 对应 `TEMP_GRID`（20~650℃）的许用应力 `[σ]^t`（MPa），未核准高区留 `None`
    sigma_mpa: [Option<f64>; 13],
    /// 典型钢板负偏差 C1（mm，0.0 表示锻件等按机加工无负偏差；>0 时可叠加分档计算）
    mill_tolerance_mm: f64,
}

#[derive(Debug, Clone, Copy)]
struct Gb150MaterialSpec {
    grade: &'static str,
    standard_full: &'static str,
    density_kg_m3: f64,
    max_temp_c: f64,
    is_stainless: bool,
    /// 标准常温规定下屈服强度 ReL（MPa，铁素体/碳钢/低合金）
    rel_mpa: Option<f64>,
    /// 标准常温规定塑性延伸强度 Rp0.2（MPa，奥氏体/双相/镍基等）
    rp02_mpa: Option<f64>,
    /// 对应 `TEMP_GRID` 的弹性模量 `E^t`（MPa）
    elastic_modulus_mpa: [f64; 13],
    /// 对应 `TEMP_GRID` 的平均线膨胀系数 `α`（10^-6 / ℃）
    thermal_expansion_1e6: [f64; 13],
    bands: &'static [StressThicknessBand],
}

// 450~650℃ 为高温骨架外延 TODO(溯源): 待核对 GB/T 150.2-2024 物理特性表
const CARBON_E_MPA: [f64; 13] = [
    201_000.0, 196_000.0, 193_000.0, 190_000.0, 186_000.0, 181_000.0, 176_000.0, 170_000.0,
    163_000.0, 155_000.0, 146_000.0, 136_000.0, 125_000.0,
];
const CARBON_ALPHA_1E6: [f64; 13] = [
    11.5, 11.9, 12.2, 12.5, 12.8, 13.1, 13.4, 13.7, 14.0, 14.3, 14.5, 14.7, 14.9,
];

const STAINLESS_E_MPA: [f64; 13] = [
    195_000.0, 190_000.0, 186_000.0, 183_000.0, 179_000.0, 176_000.0, 172_000.0, 168_000.0,
    164_000.0, 159_000.0, 155_000.0, 150_000.0, 145_000.0,
];
const STAINLESS_ALPHA_1E6: [f64; 13] = [
    16.0, 16.5, 16.8, 17.1, 17.4, 17.7, 18.0, 18.2, 18.4, 18.6, 18.8, 19.0, 19.2,
];

const GB150_MATERIALS: &[Gb150MaterialSpec] = &[
    Gb150MaterialSpec {
        grade: "Q345R",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》",
        density_kg_m3: 7850.0,
        max_temp_c: 475.0,
        is_stainless: false,
        rel_mpa: Some(345.0),
        rp02_mpa: None,
        elastic_modulus_mpa: CARBON_E_MPA,
        thermal_expansion_1e6: CARBON_ALPHA_1E6,
        bands: &[
            StressThicknessBand {
                max_thickness_mm: 16.0,
                thickness_label: "≤16 mm",
                sigma_mpa: band8([189.0, 189.0, 189.0, 183.0, 172.0, 161.0, 147.0, 133.0]),
                mill_tolerance_mm: 0.3,
            },
            StressThicknessBand {
                max_thickness_mm: 36.0,
                thickness_label: ">16~36 mm",
                sigma_mpa: band8([185.0, 185.0, 183.0, 176.0, 166.0, 155.0, 142.0, 128.0]),
                mill_tolerance_mm: 0.3,
            },
            StressThicknessBand {
                max_thickness_mm: 60.0,
                thickness_label: ">36~60 mm",
                sigma_mpa: band8([181.0, 181.0, 175.0, 168.0, 158.0, 148.0, 136.0, 122.0]),
                mill_tolerance_mm: 0.3,
            },
            StressThicknessBand {
                max_thickness_mm: 100.0,
                thickness_label: ">60~100 mm",
                sigma_mpa: band8([174.0, 174.0, 167.0, 160.0, 151.0, 141.0, 130.0, 117.0]),
                mill_tolerance_mm: 0.3,
            },
        ],
    },
    Gb150MaterialSpec {
        grade: "Q245R",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》",
        density_kg_m3: 7850.0,
        max_temp_c: 425.0,
        is_stainless: false,
        rel_mpa: Some(245.0),
        rp02_mpa: None,
        elastic_modulus_mpa: CARBON_E_MPA,
        thermal_expansion_1e6: CARBON_ALPHA_1E6,
        bands: &[
            StressThicknessBand {
                max_thickness_mm: 16.0,
                thickness_label: "≤16 mm",
                sigma_mpa: band8([148.0, 148.0, 148.0, 140.0, 130.0, 120.0, 111.0, 100.0]),
                mill_tolerance_mm: 0.3,
            },
            StressThicknessBand {
                max_thickness_mm: 36.0,
                thickness_label: ">16~36 mm",
                sigma_mpa: band8([148.0, 148.0, 144.0, 136.0, 126.0, 116.0, 108.0, 97.0]),
                mill_tolerance_mm: 0.3,
            },
            StressThicknessBand {
                max_thickness_mm: 60.0,
                thickness_label: ">36~60 mm",
                sigma_mpa: band8([144.0, 144.0, 138.0, 130.0, 120.0, 111.0, 102.0, 92.0]),
                mill_tolerance_mm: 0.3,
            },
        ],
    },
    Gb150MaterialSpec {
        grade: "16MnDR",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》",
        density_kg_m3: 7850.0,
        max_temp_c: 350.0,
        is_stainless: false,
        rel_mpa: Some(315.0),
        rp02_mpa: None,
        elastic_modulus_mpa: CARBON_E_MPA,
        thermal_expansion_1e6: CARBON_ALPHA_1E6,
        bands: &[
            StressThicknessBand {
                max_thickness_mm: 16.0,
                thickness_label: "≤16 mm",
                sigma_mpa: band8([181.0, 181.0, 178.0, 170.0, 159.0, 148.0, 135.0, 120.0]),
                mill_tolerance_mm: 0.3,
            },
            StressThicknessBand {
                max_thickness_mm: 36.0,
                thickness_label: ">16~36 mm",
                sigma_mpa: band8([174.0, 174.0, 170.0, 162.0, 152.0, 141.0, 129.0, 115.0]),
                mill_tolerance_mm: 0.3,
            },
            StressThicknessBand {
                max_thickness_mm: 60.0,
                thickness_label: ">36~60 mm",
                sigma_mpa: band8([167.0, 167.0, 162.0, 154.0, 145.0, 135.0, 124.0, 110.0]),
                mill_tolerance_mm: 0.3,
            },
        ],
    },
    Gb150MaterialSpec {
        grade: "09MnNiDR",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》",
        density_kg_m3: 7850.0,
        max_temp_c: 350.0,
        is_stainless: false,
        rel_mpa: Some(300.0),
        rp02_mpa: None,
        elastic_modulus_mpa: CARBON_E_MPA,
        thermal_expansion_1e6: CARBON_ALPHA_1E6,
        bands: &[
            StressThicknessBand {
                max_thickness_mm: 16.0,
                thickness_label: "≤16 mm",
                sigma_mpa: band8([163.0, 163.0, 158.0, 152.0, 144.0, 136.0, 125.0, 114.0]),
                mill_tolerance_mm: 0.3,
            },
            StressThicknessBand {
                max_thickness_mm: 60.0,
                thickness_label: ">16~60 mm",
                sigma_mpa: band8([159.0, 159.0, 153.0, 147.0, 139.0, 131.0, 121.0, 110.0]),
                mill_tolerance_mm: 0.3,
            },
        ],
    },
    Gb150MaterialSpec {
        grade: "Q370R",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》",
        density_kg_m3: 7850.0,
        max_temp_c: 400.0,
        is_stainless: false,
        rel_mpa: Some(370.0),
        rp02_mpa: None,
        elastic_modulus_mpa: CARBON_E_MPA,
        thermal_expansion_1e6: CARBON_ALPHA_1E6,
        bands: &[
            StressThicknessBand {
                max_thickness_mm: 36.0,
                thickness_label: "≤36 mm",
                sigma_mpa: band8([196.0, 196.0, 194.0, 190.0, 182.0, 173.0, 159.0, 144.0]),
                mill_tolerance_mm: 0.3,
            },
            StressThicknessBand {
                max_thickness_mm: 60.0,
                thickness_label: ">36~60 mm",
                sigma_mpa: band8([192.0, 192.0, 189.0, 184.0, 176.0, 167.0, 154.0, 139.0]),
                mill_tolerance_mm: 0.3,
            },
        ],
    },
    Gb150MaterialSpec {
        grade: "S30408",
        standard_full: "GB/T 24511-2017 《承压设备用不锈钢和耐热钢钢板和钢带》",
        density_kg_m3: 7930.0,
        max_temp_c: 600.0,
        is_stainless: true,
        rel_mpa: None,
        rp02_mpa: Some(220.0),
        elastic_modulus_mpa: STAINLESS_E_MPA,
        thermal_expansion_1e6: STAINLESS_ALPHA_1E6,
        bands: &[StressThicknessBand {
            max_thickness_mm: 100.0,
            thickness_label: "≤100 mm",
            sigma_mpa: band8([137.0, 137.0, 129.0, 121.0, 115.0, 110.0, 105.0, 101.0]),
            mill_tolerance_mm: 0.3,
        }],
    },
    Gb150MaterialSpec {
        grade: "S30403",
        standard_full: "GB/T 24511-2017 《承压设备用不锈钢和耐热钢钢板和钢带》",
        density_kg_m3: 7930.0,
        max_temp_c: 425.0,
        is_stainless: true,
        rel_mpa: None,
        rp02_mpa: Some(180.0),
        elastic_modulus_mpa: STAINLESS_E_MPA,
        thermal_expansion_1e6: STAINLESS_ALPHA_1E6,
        bands: &[StressThicknessBand {
            max_thickness_mm: 100.0,
            thickness_label: "≤100 mm",
            // GB/T 150.2-2024 / GB/T 24511-2017 S30403 (304L) 许用应力低于 S30408 (304)
            sigma_mpa: band8([118.0, 118.0, 109.0, 100.0, 93.0, 88.0, 84.0, 81.0]),
            mill_tolerance_mm: 0.3,
        }],
    },
    Gb150MaterialSpec {
        grade: "S31603",
        standard_full: "GB/T 24511-2017 《承压设备用不锈钢和耐热钢钢板和钢带》",
        density_kg_m3: 7980.0,
        max_temp_c: 450.0,
        is_stainless: true,
        rel_mpa: None,
        rp02_mpa: Some(180.0),
        elastic_modulus_mpa: STAINLESS_E_MPA,
        thermal_expansion_1e6: STAINLESS_ALPHA_1E6,
        bands: &[StressThicknessBand {
            max_thickness_mm: 100.0,
            thickness_label: "≤100 mm",
            sigma_mpa: band8([120.0, 120.0, 112.0, 105.0, 100.0, 96.0, 92.0, 88.0]),
            mill_tolerance_mm: 0.3,
        }],
    },
    Gb150MaterialSpec {
        grade: "S32168",
        standard_full: "GB/T 24511-2017 《承压设备用不锈钢和耐热钢钢板和钢带》",
        density_kg_m3: 7930.0,
        max_temp_c: 600.0,
        is_stainless: true,
        rel_mpa: None,
        rp02_mpa: Some(205.0),
        elastic_modulus_mpa: STAINLESS_E_MPA,
        thermal_expansion_1e6: STAINLESS_ALPHA_1E6,
        bands: &[StressThicknessBand {
            max_thickness_mm: 100.0,
            thickness_label: "≤100 mm",
            sigma_mpa: band8([137.0, 137.0, 132.0, 127.0, 122.0, 118.0, 114.0, 110.0]),
            mill_tolerance_mm: 0.3,
        }],
    },
    Gb150MaterialSpec {
        grade: "16MnII",
        standard_full: "NB/T 47008-2017 《承压设备用碳素钢和合金钢锻件》",
        density_kg_m3: 7850.0,
        max_temp_c: 400.0,
        is_stainless: false,
        rel_mpa: Some(305.0),
        rp02_mpa: None,
        elastic_modulus_mpa: CARBON_E_MPA,
        thermal_expansion_1e6: CARBON_ALPHA_1E6,
        bands: &[
            StressThicknessBand {
                max_thickness_mm: 100.0,
                thickness_label: "≤100 mm",
                sigma_mpa: band8([170.0, 170.0, 166.0, 162.0, 153.0, 145.0, 134.0, 122.0]),
                mill_tolerance_mm: 0.0,
            },
            StressThicknessBand {
                max_thickness_mm: 300.0,
                thickness_label: ">100~300 mm",
                sigma_mpa: band8([163.0, 163.0, 159.0, 154.0, 146.0, 138.0, 128.0, 116.0]),
                mill_tolerance_mm: 0.0,
            },
        ],
    },
    Gb150MaterialSpec {
        grade: "16MnIII",
        standard_full: "NB/T 47008-2017 《承压设备用碳素钢和合金钢锻件》",
        density_kg_m3: 7850.0,
        max_temp_c: 400.0,
        is_stainless: false,
        rel_mpa: Some(325.0),
        rp02_mpa: None,
        elastic_modulus_mpa: CARBON_E_MPA,
        thermal_expansion_1e6: CARBON_ALPHA_1E6,
        bands: &[
            StressThicknessBand {
                max_thickness_mm: 100.0,
                thickness_label: "≤100 mm",
                sigma_mpa: band8([170.0, 170.0, 166.0, 162.0, 153.0, 145.0, 134.0, 122.0]),
                mill_tolerance_mm: 0.0,
            },
            StressThicknessBand {
                max_thickness_mm: 300.0,
                thickness_label: ">100~300 mm",
                sigma_mpa: band8([163.0, 163.0, 159.0, 154.0, 146.0, 138.0, 128.0, 116.0]),
                mill_tolerance_mm: 0.0,
            },
        ],
    },
    Gb150MaterialSpec {
        grade: "20#",
        standard_full: "GB/T 9948-2013 《石油裂化用无缝钢管》",
        density_kg_m3: 7850.0,
        max_temp_c: 425.0,
        is_stainless: false,
        rel_mpa: Some(245.0),
        rp02_mpa: None,
        elastic_modulus_mpa: CARBON_E_MPA,
        thermal_expansion_1e6: CARBON_ALPHA_1E6,
        bands: &[StressThicknessBand {
            max_thickness_mm: 40.0,
            thickness_label: "≤40 mm",
            sigma_mpa: band8([130.0, 130.0, 126.0, 122.0, 115.0, 109.0, 100.0, 90.0]),
            mill_tolerance_mm: 0.5,
        }],
    },
    Gb150MaterialSpec {
        grade: "Q235B",
        standard_full: "GB/T 3274-2017 《碳素结构钢和低合金结构钢热轧钢板和钢带》",
        density_kg_m3: 7850.0,
        max_temp_c: 300.0,
        is_stainless: false,
        rel_mpa: Some(235.0),
        rp02_mpa: None,
        elastic_modulus_mpa: CARBON_E_MPA,
        thermal_expansion_1e6: CARBON_ALPHA_1E6,
        bands: &[
            StressThicknessBand {
                max_thickness_mm: 16.0,
                thickness_label: "≤16 mm",
                sigma_mpa: band8([113.0, 113.0, 110.0, 106.0, 100.0, 95.0, 85.0, 76.0]),
                mill_tolerance_mm: 0.3,
            },
            StressThicknessBand {
                max_thickness_mm: 40.0,
                thickness_label: ">16~40 mm",
                sigma_mpa: band8([108.0, 108.0, 105.0, 101.0, 95.0, 90.0, 81.0, 72.0]),
                mill_tolerance_mm: 0.3,
            },
        ],
    },
    // --- 以下为新扩容牌号骨架：无本机官方原文许用应力表前一律留 None + TODO(溯源)，严禁编造 ---
    Gb150MaterialSpec {
        grade: "15CrMoR",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》（TODO(溯源)）",
        density_kg_m3: 7850.0,
        max_temp_c: 550.0,
        is_stainless: false,
        rel_mpa: None,
        rp02_mpa: None,
        elastic_modulus_mpa: CARBON_E_MPA,
        thermal_expansion_1e6: CARBON_ALPHA_1E6,
        bands: &[StressThicknessBand {
            max_thickness_mm: 100.0,
            thickness_label: "待查表(骨架)",
            sigma_mpa: SKELETON_SIGMA_NONE,
            mill_tolerance_mm: 0.3,
        }],
    },
    Gb150MaterialSpec {
        grade: "14Cr1MoR",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》（TODO(溯源)）",
        density_kg_m3: 7850.0,
        max_temp_c: 550.0,
        is_stainless: false,
        rel_mpa: None,
        rp02_mpa: None,
        elastic_modulus_mpa: CARBON_E_MPA,
        thermal_expansion_1e6: CARBON_ALPHA_1E6,
        bands: &[StressThicknessBand {
            max_thickness_mm: 100.0,
            thickness_label: "待查表(骨架)",
            sigma_mpa: SKELETON_SIGMA_NONE,
            mill_tolerance_mm: 0.3,
        }],
    },
    Gb150MaterialSpec {
        grade: "Q420R",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》（TODO(溯源)）",
        density_kg_m3: 7850.0,
        max_temp_c: 400.0,
        is_stainless: false,
        rel_mpa: None,
        rp02_mpa: None,
        elastic_modulus_mpa: CARBON_E_MPA,
        thermal_expansion_1e6: CARBON_ALPHA_1E6,
        bands: &[StressThicknessBand {
            max_thickness_mm: 60.0,
            thickness_label: "待查表(骨架)",
            sigma_mpa: SKELETON_SIGMA_NONE,
            mill_tolerance_mm: 0.3,
        }],
    },
    Gb150MaterialSpec {
        grade: "S22053",
        standard_full: "GB/T 24511-2017 《承压设备用不锈钢和耐热钢钢板和钢带》（TODO(溯源)）",
        density_kg_m3: 7800.0,
        max_temp_c: 250.0,
        is_stainless: true,
        rel_mpa: None,
        rp02_mpa: None,
        elastic_modulus_mpa: STAINLESS_E_MPA,
        thermal_expansion_1e6: STAINLESS_ALPHA_1E6,
        bands: &[StressThicknessBand {
            max_thickness_mm: 60.0,
            thickness_label: "待查表(骨架)",
            sigma_mpa: SKELETON_SIGMA_NONE,
            mill_tolerance_mm: 0.3,
        }],
    },
    Gb150MaterialSpec {
        grade: "08Ni3DR",
        standard_full: "GB/T 713-2023 《承压设备用钢板和钢带》（TODO(溯源)）",
        density_kg_m3: 7850.0,
        max_temp_c: 350.0,
        is_stainless: false,
        rel_mpa: None,
        rp02_mpa: None,
        elastic_modulus_mpa: CARBON_E_MPA,
        thermal_expansion_1e6: CARBON_ALPHA_1E6,
        bands: &[StressThicknessBand {
            max_thickness_mm: 50.0,
            thickness_label: "待查表(骨架)",
            sigma_mpa: SKELETON_SIGMA_NONE,
            mill_tolerance_mm: 0.3,
        }],
    },
    Gb150MaterialSpec {
        grade: "N08904",
        standard_full: "GB/T 24511 / ASME SB-625（TODO(溯源)）",
        density_kg_m3: 8000.0,
        max_temp_c: 400.0,
        is_stainless: true,
        rel_mpa: None,
        rp02_mpa: None,
        elastic_modulus_mpa: STAINLESS_E_MPA,
        thermal_expansion_1e6: STAINLESS_ALPHA_1E6,
        bands: &[StressThicknessBand {
            max_thickness_mm: 50.0,
            thickness_label: "待查表(骨架)",
            sigma_mpa: SKELETON_SIGMA_NONE,
            mill_tolerance_mm: 0.3,
        }],
    },
];

/// GB/T 150.2-2024 材料力学与热物性查询结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MaterialPropertyQueryResult {
    /// 匹配到的标准牌号
    pub grade: String,
    /// 材料执行标准（含年号全称）
    pub standard_full: String,
    /// 命中的厚度分组区间
    pub thickness_range_label: String,
    /// 常温 20℃ 许用应力 `[σ]` (MPa)
    pub sigma_20_mpa: f64,
    /// 设计温度下许用应力 `[σ]^t` (MPa)
    pub sigma_t_mpa: f64,
    /// 设计温度下弹性模量 `E^t` (MPa)
    pub elastic_modulus_mpa: f64,
    /// 设计温度下平均线膨胀系数 `α` (10^-6 / ℃)
    pub thermal_expansion_1e6_per_c: f64,
    /// 钢板/钢管典型负偏差 `C1` (mm)
    pub mill_tolerance_mm: f64,
    /// 密度 (kg/m³)
    pub density_kg_m3: f64,
    /// 推荐适用温度上限 (℃)
    pub max_temp_c: f64,
    /// 是否精确命中牌号库（false 表示回退到 Q345R）
    pub exact_match: bool,
    /// 查表越界说明：设计温度超出本库许用应力表覆盖上限、或名义厚度超出最后一档厚度分组时给出原因。
    /// `Some` 时 `sigma_t_mpa` 仅为边界钳位值，不得作为合格判定依据（审核 P0-2）。
    #[serde(default)]
    pub range_violation: Option<String>,
    /// 标准常温规定下屈服强度 ReL（MPa，铁素体/碳钢/低合金）
    #[serde(default)]
    pub rel_mpa: Option<f64>,
    /// 标准常温规定塑性延伸强度 Rp0.2（MPa，奥氏体/双相/镍基等）
    #[serde(default)]
    pub rp02_mpa: Option<f64>,
}

fn interp_temp_grid(values: &[f64], temp_c: f64) -> f64 {
    if values.is_empty() {
        return 0.0;
    }
    let last = values.len().min(TEMP_GRID.len()) - 1;
    if !temp_c.is_finite() {
        return values[last];
    }
    if temp_c <= TEMP_GRID[0] {
        return values[0];
    }
    if temp_c >= TEMP_GRID[last] {
        return values[last];
    }
    for i in 0..last {
        let t0 = TEMP_GRID[i];
        let t1 = TEMP_GRID[i + 1];
        if temp_c <= t1 {
            let ratio = ((temp_c - t0) / (t1 - t0)).clamp(0.0, 1.0);
            return values[i] + (values[i + 1] - values[i]) * ratio;
        }
    }
    values[last]
}

/// 在含 `Option` 的 20~650℃ 网格中线性插值许用应力，返回 `(有效值, 表内实际有值最高温度℃)`；
/// 仅在已知相邻两有效节点之间插值，绝不对 None 空洞进行静默外推
fn interp_opt_sigma_grid(values: &[Option<f64>; 13], temp_c: f64) -> (f64, Option<f64>) {
    let mut valid_pts: Vec<(f64, f64)> = Vec::new();
    for (t, v_opt) in TEMP_GRID.iter().zip(values.iter()) {
        if let Some(v) = v_opt {
            valid_pts.push((*t, *v));
        }
    }
    let Some(&(t_max, v_max)) = valid_pts.last() else {
        return (0.0, None);
    };
    let (t_min, v_min) = valid_pts[0];
    if !temp_c.is_finite() {
        return (v_max, Some(t_max));
    }
    if temp_c <= t_min {
        return (v_min, Some(t_max));
    }
    if temp_c >= t_max {
        return (v_max, Some(t_max));
    }
    for w in valid_pts.windows(2) {
        let (t0, v0) = w[0];
        let (t1, v1) = w[1];
        if temp_c <= t1 {
            let ratio = ((temp_c - t0) / (t1 - t0)).clamp(0.0, 1.0);
            return (v0 + (v1 - v0) * ratio, Some(t_max));
        }
    }
    (v_max, Some(t_max))
}

/// 列出 GB/T 150.2 速查库内置的全部受压材料牌号
#[must_use]
pub fn list_gb150_materials() -> Vec<&'static str> {
    GB150_MATERIALS.iter().map(|m| m.grade).collect()
}

/// 牌号别名（简写/俗称 → 库内标准牌号）。第三项为 `true` 时要求输入整串完全相等。
///
/// 仅在库内标准牌号一个都未命中时启用，沿用重构前的映射口径（316→S31603 偏保守取 316L 值）。
const GB150_GRADE_ALIASES: &[(&str, &str, bool)] = &[
    ("16MNR", "Q345R", false),
    ("20R", "Q245R", false),
    ("316L", "S31603", false),
    ("316", "S31603", false),
    ("321", "S32168", false),
    ("304L", "S30403", false),
    ("304", "S30408", false),
    ("16MN", "16MnII", false),
    ("20", "20#", true),
];

/// 牌号边界：前后字符不得为 ASCII 字母/数字（中文、空格、`+`、`/`、`-`、括号等均视为边界）
fn is_grade_boundary(c: Option<char>) -> bool {
    c.is_none_or(|ch| !ch.is_ascii_alphanumeric())
}

/// `haystack` 中是否以完整牌号形式出现 `token`（两端均为边界），防止 `16MnII` 误命中 `16MnIII`
fn contains_grade_token(haystack: &str, token: &str) -> bool {
    haystack.match_indices(token).any(|(i, _)| {
        is_grade_boundary(haystack[..i].chars().next_back())
            && is_grade_boundary(haystack[i + token.len()..].chars().next())
    })
}

/// 审核 P0-1：按「复合板基层优先 + 完整牌号 + 最长匹配」解析材料牌号，返回库内标准牌号。
///
/// 先按 `+`/`/` 切分复合板写法（如 `Q235B/S30408`、`Q345R+S30408`），优先从左到右在首个有效分段内
/// 匹配基层标准牌号（其次非整串别名），避免复层（如 `S30408`）因名称更长覆盖基层而偏危险；
/// 所有分段均未命中时再检查要求整串匹配的别名（如 `20` → `20#`）。
fn match_gb150_grade(material: &str) -> Option<&'static str> {
    let up = material.trim().to_uppercase();
    for seg in up.split(['+', '/', '＋', '／']) {
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        let mut best: Option<(usize, &'static str)> = None;
        for spec in GB150_MATERIALS {
            let token = spec.grade.to_uppercase();
            if contains_grade_token(seg, &token) && best.is_none_or(|(len, _)| token.len() > len) {
                best = Some((token.len(), spec.grade));
            }
        }
        if best.is_none() {
            for &(alias, grade, exact_only) in GB150_GRADE_ALIASES {
                if exact_only {
                    continue;
                }
                if contains_grade_token(seg, alias) && best.is_none_or(|(len, _)| alias.len() > len)
                {
                    best = Some((alias.len(), grade));
                }
            }
        }
        if let Some((_, grade)) = best {
            return Some(grade);
        }
    }
    for &(alias, grade, exact_only) in GB150_GRADE_ALIASES {
        if exact_only && up == alias {
            return Some(grade);
        }
    }
    None
}

/// 按牌号 + 名义厚度(mm) + 设计温度(℃) 查表并线性插值 GB/T 150.2-2024 许用应力、弹模与线膨胀系数
#[must_use]
pub fn lookup_gb150_material(
    material: &str,
    thickness_mm: f64,
    temp_c: f64,
) -> MaterialPropertyQueryResult {
    let matched = match_gb150_grade(material)
        .and_then(|grade| GB150_MATERIALS.iter().find(|m| m.grade == grade));
    let (spec, exact_match) = match matched {
        Some(s) => (s, true),
        None => (&GB150_MATERIALS[0], false),
    };

    let thk = if thickness_mm.is_finite() {
        thickness_mm.max(1.0)
    } else {
        1.0
    };
    let band = spec
        .bands
        .iter()
        .find(|b| thk <= b.max_thickness_mm)
        .unwrap_or(&spec.bands[spec.bands.len() - 1]);

    let (sigma_20_raw, _) = interp_opt_sigma_grid(&band.sigma_mpa, 20.0);
    let (sigma_t_raw, table_temp_top_opt) = interp_opt_sigma_grid(&band.sigma_mpa, temp_c);
    let sigma_t = (sigma_t_raw * 10.0).round() / 10.0;
    let e_t = interp_temp_grid(&spec.elastic_modulus_mpa, temp_c).round();
    let alpha_t = (interp_temp_grid(&spec.thermal_expansion_1e6, temp_c) * 100.0).round() / 100.0;
    let mill_tol_eff = if band.mill_tolerance_mm > 0.0 && thk > 50.0 {
        gb150_plate_negative_tolerance_c1_mm(spec.is_stainless, thk)
    } else {
        band.mill_tolerance_mm
    };

    // 审核 P0-2：越界不外推。温度上限取「材料推荐上限」与「本库温度表有效最高节点」两者较小值；
    // 厚度超出最后一档分组同样视为未覆盖（上方 band 仅为钳位展示值）。低于 20℃ 按 20℃ 取值属规范常规口径，不计越界。
    // 牌号未命中时不套用回退 Q345R 的越界判断，以免误导。
    let range_violation = if !exact_match {
        None
    } else {
        let Some(table_temp_top) = table_temp_top_opt else {
            return MaterialPropertyQueryResult {
                grade: spec.grade.to_string(),
                standard_full: spec.standard_full.to_string(),
                thickness_range_label: band.thickness_label.to_string(),
                sigma_20_mpa: 0.0,
                sigma_t_mpa: 0.0,
                elastic_modulus_mpa: e_t,
                thermal_expansion_1e6_per_c: alpha_t,
                mill_tolerance_mm: mill_tol_eff,
                density_kg_m3: spec.density_kg_m3,
                max_temp_c: spec.max_temp_c,
                exact_match,
                range_violation: Some(format!(
                    "{} 仅建标准牌号骨架，许用应力尚未对照 GB/T 150.2-2024 原文逐档签核（TODO(溯源)）",
                    spec.grade
                )),
                rel_mpa: spec.rel_mpa,
                rp02_mpa: spec.rp02_mpa,
            };
        };
        let temp_limit_c = spec.max_temp_c.min(table_temp_top);
        let table_max_thk = spec
            .bands
            .last()
            .map_or(f64::INFINITY, |b| b.max_thickness_mm);
        let mut violations: Vec<String> = Vec::new();
        if !temp_c.is_finite() {
            violations.push("设计温度非有限数值，无法查表".to_string());
        } else if temp_c > temp_limit_c + 1e-9 {
            violations.push(format!(
                "设计温度 {temp_c:.0}℃ 超出 {} 许用应力表覆盖上限 {temp_limit_c:.0}℃（材料推荐上限 {:.0}℃，本库温度表至 {table_temp_top:.0}℃），[σ]^t 不得外推",
                spec.grade, spec.max_temp_c
            ));
        }
        if !thickness_mm.is_finite() || thickness_mm <= 0.0 {
            violations.push("名义厚度无效（非正或非有限数值），无法按厚度分组查表".to_string());
        } else if thk > table_max_thk + 1e-9 {
            violations.push(format!(
                "名义厚度 {thk:.1} mm 超出 {} 许用应力表厚度分组上限 {table_max_thk:.0} mm，不得套用最后一档",
                spec.grade
            ));
        }
        if violations.is_empty() {
            None
        } else {
            Some(violations.join("；"))
        }
    };

    MaterialPropertyQueryResult {
        grade: spec.grade.to_string(),
        standard_full: spec.standard_full.to_string(),
        thickness_range_label: band.thickness_label.to_string(),
        sigma_20_mpa: sigma_20_raw,
        sigma_t_mpa: sigma_t,
        elastic_modulus_mpa: e_t,
        thermal_expansion_1e6_per_c: alpha_t,
        mill_tolerance_mm: mill_tol_eff,
        density_kg_m3: spec.density_kg_m3,
        max_temp_c: spec.max_temp_c,
        exact_match,
        range_violation,
        rel_mpa: spec.rel_mpa,
        rp02_mpa: spec.rp02_mpa,
    }
}

/// 常用无缝钢管外径与 SCH 壁厚速查记录（GB/T 17395 / ASME B36.10M）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PipeScheduleRecord {
    pub dn_mm: u32,
    /// Ia 系列外径（美标/欧标大外径，mm）
    pub od_ia_mm: f64,
    /// Ib 系列外径（国标小外径，mm）
    pub od_ib_mm: f64,
    pub sch20_mm: f64,
    pub sch40_mm: f64,
    pub sch80_mm: f64,
    pub sch160_mm: f64,
}

pub const PIPE_SCHEDULE_TABLE: &[PipeScheduleRecord] = &[
    PipeScheduleRecord {
        dn_mm: 15,
        od_ia_mm: 21.3,
        od_ib_mm: 18.0,
        sch20_mm: 2.11,
        sch40_mm: 2.77,
        sch80_mm: 3.73,
        sch160_mm: 4.78,
    },
    PipeScheduleRecord {
        dn_mm: 20,
        od_ia_mm: 26.7,
        od_ib_mm: 25.0,
        sch20_mm: 2.11,
        sch40_mm: 2.87,
        sch80_mm: 3.91,
        sch160_mm: 5.56,
    },
    PipeScheduleRecord {
        dn_mm: 25,
        od_ia_mm: 33.4,
        od_ib_mm: 32.0,
        sch20_mm: 2.77,
        sch40_mm: 3.38,
        sch80_mm: 4.55,
        sch160_mm: 6.35,
    },
    PipeScheduleRecord {
        dn_mm: 32,
        od_ia_mm: 42.2,
        od_ib_mm: 38.0,
        sch20_mm: 2.77,
        sch40_mm: 3.56,
        sch80_mm: 4.85,
        sch160_mm: 6.35,
    },
    PipeScheduleRecord {
        dn_mm: 40,
        od_ia_mm: 48.3,
        od_ib_mm: 45.0,
        sch20_mm: 2.77,
        sch40_mm: 3.68,
        sch80_mm: 5.08,
        sch160_mm: 7.14,
    },
    PipeScheduleRecord {
        dn_mm: 50,
        od_ia_mm: 60.3,
        od_ib_mm: 57.0,
        sch20_mm: 2.77,
        sch40_mm: 3.91,
        sch80_mm: 5.54,
        sch160_mm: 8.74,
    },
    PipeScheduleRecord {
        dn_mm: 65,
        od_ia_mm: 73.0,
        od_ib_mm: 76.0,
        sch20_mm: 3.05,
        sch40_mm: 5.16,
        sch80_mm: 7.01,
        sch160_mm: 9.53,
    },
    PipeScheduleRecord {
        dn_mm: 80,
        od_ia_mm: 88.9,
        od_ib_mm: 89.0,
        sch20_mm: 3.05,
        sch40_mm: 5.49,
        sch80_mm: 7.62,
        sch160_mm: 11.13,
    },
    PipeScheduleRecord {
        dn_mm: 100,
        od_ia_mm: 114.3,
        od_ib_mm: 108.0,
        sch20_mm: 3.05,
        sch40_mm: 6.02,
        sch80_mm: 8.56,
        sch160_mm: 13.49,
    },
    PipeScheduleRecord {
        dn_mm: 125,
        od_ia_mm: 141.3,
        od_ib_mm: 133.0,
        sch20_mm: 3.40,
        sch40_mm: 6.55,
        sch80_mm: 9.53,
        sch160_mm: 15.88,
    },
    PipeScheduleRecord {
        dn_mm: 150,
        od_ia_mm: 168.3,
        od_ib_mm: 159.0,
        sch20_mm: 3.40,
        sch40_mm: 7.11,
        sch80_mm: 10.97,
        sch160_mm: 18.26,
    },
    PipeScheduleRecord {
        dn_mm: 200,
        od_ia_mm: 219.1,
        od_ib_mm: 219.0,
        sch20_mm: 6.35,
        sch40_mm: 8.18,
        sch80_mm: 12.70,
        sch160_mm: 23.01,
    },
    PipeScheduleRecord {
        dn_mm: 250,
        od_ia_mm: 273.1,
        od_ib_mm: 273.0,
        sch20_mm: 6.35,
        sch40_mm: 9.27,
        sch80_mm: 15.09,
        sch160_mm: 28.58,
    },
    PipeScheduleRecord {
        dn_mm: 300,
        od_ia_mm: 323.9,
        od_ib_mm: 325.0,
        sch20_mm: 6.35,
        sch40_mm: 10.31,
        sch80_mm: 17.48,
        sch160_mm: 33.32,
    },
    PipeScheduleRecord {
        dn_mm: 350,
        od_ia_mm: 355.6,
        od_ib_mm: 377.0,
        sch20_mm: 7.92,
        sch40_mm: 11.13,
        sch80_mm: 19.05,
        sch160_mm: 35.71,
    },
    PipeScheduleRecord {
        dn_mm: 400,
        od_ia_mm: 406.4,
        od_ib_mm: 426.0,
        sch20_mm: 7.92,
        sch40_mm: 12.70,
        sch80_mm: 21.44,
        sch160_mm: 40.49,
    },
    PipeScheduleRecord {
        dn_mm: 450,
        od_ia_mm: 457.2,
        od_ib_mm: 480.0,
        sch20_mm: 7.92,
        sch40_mm: 14.27,
        sch80_mm: 23.83,
        sch160_mm: 45.24,
    },
    PipeScheduleRecord {
        dn_mm: 500,
        od_ia_mm: 508.0,
        od_ib_mm: 530.0,
        sch20_mm: 9.53,
        sch40_mm: 15.09,
        sch80_mm: 26.19,
        sch160_mm: 50.01,
    },
    PipeScheduleRecord {
        dn_mm: 600,
        od_ia_mm: 610.0,
        od_ib_mm: 630.0,
        sch20_mm: 9.53,
        sch40_mm: 17.48,
        sch80_mm: 30.96,
        sch160_mm: 59.54,
    },
];

/// 按公称直径 DN 速查无缝钢管外径与 SCH 壁厚
#[must_use]
pub fn lookup_pipe_schedule(dn_mm: u32) -> Option<&'static PipeScheduleRecord> {
    PIPE_SCHEDULE_TABLE
        .iter()
        .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
}

/// HG/T 20592-2009 管法兰材料组别（用于 MAWP 压力-温度额定值速查）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum FlangeMatGroup {
    /// 碳钢（20# / Q235B / 16Mn，HG/T 20592 3E0 组）
    #[default]
    CarbonSteel3E0,
    /// 304 奥氏体不锈钢（S30408，11E0 组）
    Stainless304,
    /// 316L 奥氏体不锈钢（S31603，14E0 组）
    Stainless316L,
}

impl FlangeMatGroup {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CarbonSteel3E0 => "碳钢 (20#/16Mn, 3E0)",
            Self::Stainless304 => "304 不锈钢 (S30408)",
            Self::Stainless316L => "316L 不锈钢 (S31603)",
        }
    }

    /// 按材料牌号字符串推断管法兰压力-温度额定值材料组别
    #[must_use]
    pub fn from_material(material: &str) -> Self {
        let u = material.to_ascii_uppercase();
        if u.contains("316") || u.contains("S31603") || u.contains("S31608") {
            Self::Stainless316L
        } else if u.contains("304")
            || u.contains("S30408")
            || u.contains("S30403")
            || u.contains("321")
            || u.contains("S32168")
        {
            Self::Stainless304
        } else {
            Self::CarbonSteel3E0
        }
    }

    pub const ALL: [Self; 3] = [
        Self::CarbonSteel3E0,
        Self::Stainless304,
        Self::Stainless316L,
    ];
}

/// 查询 HG/T 20592-2009 管法兰在指定温度下的最大允许工作压力 MAWP（MPa）；超过 400℃ 返回 `None`
#[must_use]
pub fn lookup_flange_mawp_20592_checked(
    group: FlangeMatGroup,
    pn_bar: u32,
    temp_c: f64,
) -> Option<f64> {
    if !temp_c.is_finite() || temp_c > 400.0 {
        return None;
    }
    let pn_mpa = f64::from(pn_bar) / 10.0;
    // 对应 TEMP_GRID [20, 100, 150, 200, 250, 300, 350, 400] 的折减系数（依据 HG/T 20592-2009 附录压力-温度额定值）
    let factors: [f64; 8] = match group {
        FlangeMatGroup::CarbonSteel3E0 => [1.00, 0.93, 0.88, 0.83, 0.76, 0.69, 0.64, 0.56],
        FlangeMatGroup::Stainless304 => [1.00, 0.91, 0.82, 0.75, 0.70, 0.65, 0.62, 0.59],
        FlangeMatGroup::Stainless316L => [1.00, 0.90, 0.81, 0.74, 0.69, 0.64, 0.61, 0.58],
    };
    let ratio = interp_temp_grid(&factors, temp_c);
    Some((pn_mpa * ratio * 1000.0).round() / 1000.0)
}

/// 查询 HG/T 20592-2009 管法兰在指定温度下的最大允许工作压力 MAWP（MPa）；超过 400℃ 返回 `0.0`（不再静默钳位）
#[must_use]
pub fn lookup_flange_mawp_20592(group: FlangeMatGroup, pn_bar: u32, temp_c: f64) -> f64 {
    lookup_flange_mawp_20592_checked(group, pn_bar, temp_c).unwrap_or(0.0)
}

/// 查询 ASME B16.5 / HG/T 20615 Class 系列管法兰在指定温度下的最大允许工作压力 MAWP（MPa）
///
/// 覆盖常用压力级：Class 150 / 300 / 600 / 900 / 1500 / 2500；表外 Class 等级或超过 400℃ 返回 `None`。
#[must_use]
pub fn lookup_flange_mawp_asme_class(
    group: FlangeMatGroup,
    class_rating: u32,
    temp_c: f64,
) -> Option<f64> {
    if !temp_c.is_finite() || temp_c > 400.0 {
        return None;
    }
    // 对应 TEMP_GRID [20, 100, 150, 200, 250, 300, 350, 400] ℃（单位：MPa，依据 ASME B16.5 Group 1.1 / 2.1 / 2.2）
    let curve: [f64; 8] = match (group, class_rating) {
        (FlangeMatGroup::CarbonSteel3E0, 150) => [1.96, 1.77, 1.58, 1.38, 1.21, 1.02, 0.84, 0.65],
        (FlangeMatGroup::CarbonSteel3E0, 300) => [5.11, 4.66, 4.51, 4.38, 4.19, 3.98, 3.76, 3.47],
        (FlangeMatGroup::CarbonSteel3E0, 600) => [10.21, 9.32, 9.02, 8.76, 8.39, 7.96, 7.51, 6.94],
        (FlangeMatGroup::CarbonSteel3E0, 900) => {
            [15.32, 13.98, 13.52, 13.14, 12.58, 11.95, 11.27, 10.42]
        }
        (FlangeMatGroup::CarbonSteel3E0, 1500) => {
            [25.53, 23.30, 22.54, 21.90, 20.97, 19.91, 18.78, 17.36]
        }
        (FlangeMatGroup::CarbonSteel3E0, 2500) => {
            [42.55, 38.83, 37.56, 36.50, 34.95, 33.18, 31.30, 28.93]
        }
        (FlangeMatGroup::Stainless304, 150) => [1.90, 1.57, 1.42, 1.32, 1.21, 1.02, 0.84, 0.65],
        (FlangeMatGroup::Stainless304, 300) => [4.96, 4.09, 3.70, 3.45, 3.25, 3.09, 2.99, 2.90],
        (FlangeMatGroup::Stainless304, 600) => [9.93, 8.17, 7.40, 6.90, 6.50, 6.18, 5.97, 5.80],
        (FlangeMatGroup::Stainless304, 900) => [14.89, 12.26, 11.10, 10.34, 9.75, 9.27, 8.96, 8.70],
        (FlangeMatGroup::Stainless304, 1500) => {
            [24.82, 20.43, 18.50, 17.24, 16.24, 15.46, 14.93, 14.50]
        }
        (FlangeMatGroup::Stainless304, 2500) => {
            [41.37, 34.06, 30.84, 28.73, 27.07, 25.76, 24.88, 24.16]
        }
        (FlangeMatGroup::Stainless316L, 150) => [1.90, 1.62, 1.48, 1.37, 1.21, 1.02, 0.84, 0.65],
        (FlangeMatGroup::Stainless316L, 300) => [4.96, 4.22, 3.85, 3.57, 3.34, 3.16, 3.03, 2.94],
        (FlangeMatGroup::Stainless316L, 600) => [9.93, 8.44, 7.70, 7.13, 6.68, 6.32, 6.07, 5.89],
        (FlangeMatGroup::Stainless316L, 900) => {
            [14.89, 12.66, 11.55, 10.70, 10.01, 9.49, 9.10, 8.83]
        }
        (FlangeMatGroup::Stainless316L, 1500) => {
            [24.82, 21.10, 19.25, 17.83, 16.69, 15.81, 15.16, 14.72]
        }
        (FlangeMatGroup::Stainless316L, 2500) => {
            [41.37, 35.16, 32.08, 29.72, 27.81, 26.35, 25.27, 24.53]
        }
        _ => return None,
    };
    Some((interp_temp_grid(&curve, temp_c) * 1000.0).round() / 1000.0)
}

/// 整机法兰压力-温度 MAWP 自动校核条目
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FlangeMawpAuditItem {
    /// 构件节点 ID
    pub node_id: NodeId,
    /// 构件名称/管口位号
    pub name: String,
    /// 法兰类别（`"设备法兰"` / `"接管法兰"`）
    pub kind_label: String,
    /// 压力等级描述（如 `"PN16"` / `"Class 150"`）
    pub rating_label: String,
    /// 法兰材料
    pub material: String,
    /// 校核所用设计压力（MPa）
    pub design_pressure_mpa: f64,
    /// 校核所用设计温度（℃）
    pub design_temp_c: f64,
    /// 该温度下允许的最大工作压力 MAWP（MPa）
    pub allowable_mawp_mpa: f64,
    /// 是否合格（`allowable_mawp_mpa >= design_pressure_mpa`）
    pub passed: bool,
    /// 富裕量（MPa，负值表示超压）
    pub margin_mpa: f64,
}

/// 遍历整台 `PvDocument`，自动校核所有设备法兰与接管法兰在设计温度下的 MAWP 是否满足设计压力
#[must_use]
pub fn audit_document_flange_mawp(doc: &PvDocument) -> Vec<FlangeMawpAuditItem> {
    let mut items = Vec::new();
    let doc_max_p = doc
        .meta
        .design_pressure_a_mpa
        .max(doc.meta.design_pressure_b_mpa)
        .max(0.0);
    let doc_max_t = if doc.meta.design_pressure_b_mpa > 0.0 {
        doc.meta.design_temp_a_c.max(doc.meta.design_temp_b_c)
    } else {
        doc.meta.design_temp_a_c
    };

    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            let cond = doc.get_design_cond(mc.id);
            let (mc_p, mc_t) = if cond.override_enabled {
                (
                    cond.design_internal_p_mpa.max(0.0),
                    cond.design_internal_t_c,
                )
            } else {
                (doc_max_p, doc_max_t)
            };

            if let MainComponentKind::EquipmentFlange { pn_mpa, .. } = &mc.kind
                && *pn_mpa > 0.0
            {
                let pn_bar = (*pn_mpa * 10.0).round().max(1.0) as u32;
                let mat = if mc.material.trim().is_empty() {
                    doc.meta.material_preset.flange_forging.as_str()
                } else {
                    mc.material.as_str()
                };
                let group = FlangeMatGroup::from_material(mat);
                let mawp_opt = lookup_flange_mawp_20592_checked(group, pn_bar, mc_t);
                let (mawp, passed, rating_label) = match mawp_opt {
                    Some(m) => (m, m + 1e-6 >= mc_p, format!("PN{pn_bar}")),
                    None => (0.0, false, format!("PN{pn_bar} (超温>{mc_t:.0}℃越界)")),
                };
                let margin = ((mawp - mc_p) * 1000.0).round() / 1000.0;
                items.push(FlangeMawpAuditItem {
                    node_id: mc.id,
                    name: mc.name.clone(),
                    kind_label: "设备法兰".to_string(),
                    rating_label,
                    material: mat.to_string(),
                    design_pressure_mpa: mc_p,
                    design_temp_c: mc_t,
                    allowable_mawp_mpa: mawp,
                    passed,
                    margin_mpa: margin,
                });
            }

            for att in &mc.attachments {
                if let AttachmentKind::Nozzle {
                    pn_mpa,
                    flange_spec,
                    ..
                } = &att.kind
                {
                    if *pn_mpa <= 0.0 && flange_spec.class_rating.is_none() {
                        continue;
                    }
                    let fallback_mat = if att.material.trim().is_empty() {
                        mc.material.as_str()
                    } else {
                        att.material.as_str()
                    };
                    let mat = flange_spec.effective_flange_material(fallback_mat);
                    let group = FlangeMatGroup::from_material(mat);
                    let (rating_label, mawp, passed) = if flange_spec.is_class_series()
                        && let Some(cl) = flange_spec.class_rating
                    {
                        match lookup_flange_mawp_asme_class(group, cl, mc_t) {
                            Some(cl_mawp) => {
                                (format!("Class {cl}"), cl_mawp, cl_mawp + 1e-6 >= mc_p)
                            }
                            None => (format!("Class {cl} (超温/越界)"), 0.0, false),
                        }
                    } else {
                        let pn_bar = (*pn_mpa * 10.0).round().max(1.0) as u32;
                        match lookup_flange_mawp_20592_checked(group, pn_bar, mc_t) {
                            Some(m) => (format!("PN{pn_bar}"), m, m + 1e-6 >= mc_p),
                            None => (format!("PN{pn_bar} (超温>{mc_t:.0}℃越界)"), 0.0, false),
                        }
                    };
                    let margin = ((mawp - mc_p) * 1000.0).round() / 1000.0;
                    items.push(FlangeMawpAuditItem {
                        node_id: att.id,
                        name: att.name.clone(),
                        kind_label: "接管法兰".to_string(),
                        rating_label,
                        material: mat.to_string(),
                        design_pressure_mpa: mc_p,
                        design_temp_c: mc_t,
                        allowable_mawp_mpa: mawp,
                        passed,
                        margin_mpa: margin,
                    });
                }
            }
        }
    }
    items
}

/// 法兰螺栓预紧力矩参考计算结果（工程估算，依据 $T = K \cdot F \cdot d$）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BoltTorqueEstimate {
    /// 螺栓公称直径 d（mm）
    pub bolt_dia_mm: f64,
    /// 螺距 p（mm，公制粗牙）
    pub pitch_mm: f64,
    /// 螺纹有效应力截面积 A_t（mm²）
    pub tensile_stress_area_mm2: f64,
    /// 目标预紧应力（MPa）
    pub preload_stress_mpa: f64,
    /// 螺母系数 K（二硫化钼润滑常用 0.14~0.16，干态常用 0.20）
    pub friction_k: f64,
    /// 单根螺栓目标轴向预紧力 F（kN）
    pub axial_preload_kn: f64,
    /// 单根螺栓推荐紧固力矩 T（N·m）
    pub tightening_torque_nm: f64,
    /// 推荐施工紧固工具
    pub recommended_tool: String,
}

/// 计算公制螺栓单根推荐预紧力矩（$T = K \cdot F \cdot d$；非法输入返回 `None`）
///
/// - `bolt_dia_mm`: 螺栓公称直径（如 16.0 / 20.0 / 24.0 / 30.0 / 36.0）
/// - `preload_stress_mpa`: 目标预紧应力（35CrMoA 常用 240~320 MPa，S30408 常用 120~160 MPa）
/// - `friction_k`: 扭矩系数 $K$（`<= 0.0` 时默认取 0.16，对应二硫化钼润滑）
#[must_use]
pub fn calc_flange_bolt_torque_nm(
    bolt_dia_mm: f64,
    preload_stress_mpa: f64,
    friction_k: f64,
) -> Option<BoltTorqueEstimate> {
    if !bolt_dia_mm.is_finite()
        || !preload_stress_mpa.is_finite()
        || bolt_dia_mm < 8.0
        || bolt_dia_mm > 100.0
        || preload_stress_mpa <= 0.0
    {
        return None;
    }
    let k = if friction_k.is_finite() && friction_k > 0.0 {
        friction_k
    } else {
        0.16
    };
    // ISO 261 / GB/T 196 常用公制粗牙螺距（M30 以上压力容器双头螺柱按 NB/T 47027 常用 3.0~4.0 mm 细牙）
    let pitch_mm = match bolt_dia_mm.round() as u32 {
        8 => 1.25,
        10 => 1.5,
        12 => 1.75,
        14 | 16 => 2.0,
        18 | 20 | 22 => 2.5,
        24 | 27 => 3.0,
        30..=36 => 3.0,
        39..=52 => 3.0,
        _ => 4.0,
    };
    let d_eff = (bolt_dia_mm - 0.9382 * pitch_mm).max(1.0);
    let area_mm2 = std::f64::consts::FRAC_PI_4 * d_eff * d_eff;
    let force_n = preload_stress_mpa * area_mm2;
    let torque_nm = k * force_n * (bolt_dia_mm / 1000.0);
    let recommended_tool = if torque_nm <= 300.0 {
        "手动定力矩扳手".to_string()
    } else if torque_nm <= 2500.0 {
        "液压扭矩扳手".to_string()
    } else {
        "液压螺栓拉伸器".to_string()
    };

    Some(BoltTorqueEstimate {
        bolt_dia_mm,
        pitch_mm,
        tensile_stress_area_mm2: (area_mm2 * 10.0).round() / 10.0,
        preload_stress_mpa,
        friction_k: k,
        axial_preload_kn: (force_n / 100.0).round() / 10.0,
        tightening_torque_nm: torque_nm.round(),
        recommended_tool,
    })
}

/// 推荐接管最小外伸高度（从壳体外壁至法兰密封面，mm，依据 HG/T 20583-2020 螺栓拆卸与保温余量）
#[must_use]
pub fn recommend_nozzle_projection_mm(dn_mm: f64, pn_mpa: f64, insulation_mm: f64) -> f64 {
    let base_bare: f64 = if dn_mm <= 50.0 {
        125.0
    } else if dn_mm <= 150.0 {
        150.0
    } else if dn_mm <= 350.0 {
        175.0
    } else if dn_mm <= 600.0 {
        200.0
    } else {
        250.0
    };
    let high_pn_extra = if pn_mpa >= 4.0 {
        50.0
    } else if pn_mpa >= 2.5 {
        25.0
    } else {
        0.0
    };
    let insul_extra = if insulation_mm > 0.0 {
        insulation_mm + 50.0
    } else {
        0.0
    };
    let raw = (base_bare + high_pn_extra).max(100.0 + insul_extra);
    (raw / 10.0).ceil() * 10.0
}

/// 整机油漆与保温工程量估算结果（借鉴 VCAD `baow`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct InsulationPaintEstimate {
    /// 设备裸壳外表面积（用于油漆/防腐底面漆核算，m²）
    pub paint_outer_area_m2: f64,
    /// 保温层外表面积（用于镀锌铁皮/铝皮外护层核算，m²）
    pub insulation_outer_area_m2: f64,
    /// 保温材料净体积（m³）
    pub insulation_volume_m3: f64,
    /// 保温材料估算重量（kg）
    pub insulation_weight_kg: f64,
    /// 估算油漆用量（kg，按两底两面约 0.45 kg/m² 估算）
    pub estimated_paint_kg: f64,
}

/// 直接基于 `PvDocument` 3D 参数化主壳体几何估算整机油漆面积、保温体积与保温重量
///
/// 优先消费 `pv-kernel` 写入 `doc` 的构件计算快照（`ComponentComputedSnapshot.outer_area_m2`）
/// 作为裸壳外表面积单一真源；未求值文档自动回退至解析公式。
#[must_use]
pub fn estimate_document_insulation_paint(
    doc: &PvDocument,
    insulation_thickness_mm: f64,
    insulation_density_kg_m3: f64,
) -> InsulationPaintEstimate {
    let t_ins = insulation_thickness_mm.max(0.0);
    let rho = insulation_density_kg_m3.max(0.0);
    let mut bare_area = 0.0_f64;
    let mut ins_area = 0.0_f64;
    let mut ins_vol = 0.0_f64;

    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            let snap_outer = doc
                .get_computed_snapshot(mc.id)
                .map(|s| s.outer_area_m2)
                .filter(|a| a.is_finite() && *a > 0.0);
            match mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let od = inner_diameter_mm + 2.0 * thickness_mm;
                    let od_ins = od + 2.0 * t_ins;
                    let l_m = length_mm / 1000.0;
                    let analytic_bare = PI * (od / 1000.0) * l_m;
                    let a_bare = snap_outer.unwrap_or(analytic_bare);
                    let a_ins_analytic = PI * (od_ins / 1000.0) * l_m;
                    let a_ins = if t_ins <= 0.0 {
                        a_bare
                    } else if analytic_bare > 1e-6 {
                        a_bare * (a_ins_analytic / analytic_bare)
                    } else {
                        a_ins_analytic
                    };
                    bare_area += a_bare;
                    ins_area += a_ins;
                    if t_ins > 0.0 {
                        let scale = if analytic_bare > 1e-6 {
                            a_bare / analytic_bare
                        } else {
                            1.0
                        };
                        ins_vol += scale
                            * std::f64::consts::FRAC_PI_4
                            * ((od_ins / 1000.0).powi(2) - (od / 1000.0).powi(2))
                            * l_m;
                    }
                }
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let od = inner_diameter_mm + 2.0 * thickness_mm;
                    let analytic_bare =
                        elliptical_head_2to1_surface_area_m2(od, straight_flange_mm);
                    let a_bare = snap_outer.unwrap_or(analytic_bare);
                    let a_ins_analytic =
                        elliptical_head_2to1_surface_area_m2(od + 2.0 * t_ins, straight_flange_mm);
                    let a_ins = if t_ins <= 0.0 {
                        a_bare
                    } else if analytic_bare > 1e-6 {
                        a_bare * (a_ins_analytic / analytic_bare)
                    } else {
                        a_ins_analytic
                    };
                    bare_area += a_bare;
                    ins_area += a_ins;
                    ins_vol += 0.5 * (a_bare + a_ins) * (t_ins / 1000.0);
                }
                MainComponentKind::SphericalDishedHead {
                    head_kind,
                    inner_diameter_mm,
                    thickness_mm,
                    crown_radius_mm,
                    knuckle_radius_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let r_bare = (inner_diameter_mm * 0.5 + thickness_mm) / 1000.0;
                    let dome_h_in = pv_model::spherical_head_dome_height_mm(
                        head_kind,
                        inner_diameter_mm,
                        crown_radius_mm,
                        knuckle_radius_mm,
                    );
                    let h_bare = (dome_h_in + thickness_mm).max(0.0) / 1000.0;
                    let sf_m = straight_flange_mm.max(0.0) / 1000.0;
                    let analytic_bare =
                        PI * (r_bare * r_bare + h_bare * h_bare) + 2.0 * PI * r_bare * sf_m;
                    let a_bare = snap_outer.unwrap_or(analytic_bare);
                    let r_ins = r_bare + t_ins / 1000.0;
                    let h_ins = h_bare + t_ins / 1000.0;
                    let a_ins_analytic =
                        PI * (r_ins * r_ins + h_ins * h_ins) + 2.0 * PI * r_ins * sf_m;
                    let a_ins = if t_ins <= 0.0 {
                        a_bare
                    } else if analytic_bare > 1e-6 {
                        a_bare * (a_ins_analytic / analytic_bare)
                    } else {
                        a_ins_analytic
                    };
                    bare_area += a_bare;
                    ins_area += a_ins;
                    ins_vol += 0.5 * (a_bare + a_ins) * (t_ins / 1000.0);
                }
                MainComponentKind::Cone {
                    d1_mm,
                    d2_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let (_, _, analytic_bare, _) =
                        cone_props(d1_mm, d2_mm, thickness_mm, length_mm);
                    let a_bare = snap_outer.unwrap_or(analytic_bare);
                    let (_, _, a_ins_analytic, _) = cone_props(
                        d1_mm + 2.0 * t_ins,
                        d2_mm + 2.0 * t_ins,
                        thickness_mm,
                        length_mm,
                    );
                    let a_ins = if t_ins <= 0.0 {
                        a_bare
                    } else if analytic_bare > 1e-6 {
                        a_bare * (a_ins_analytic / analytic_bare)
                    } else {
                        a_ins_analytic
                    };
                    bare_area += a_bare;
                    ins_area += a_ins;
                    ins_vol += 0.5 * (a_bare + a_ins) * (t_ins / 1000.0);
                }
                MainComponentKind::SphereShell {
                    inner_diameter_mm,
                    thickness_mm,
                    ..
                } => {
                    let r_bare = (inner_diameter_mm * 0.5 + thickness_mm) / 1000.0;
                    let r_ins = r_bare + t_ins / 1000.0;
                    let analytic_bare = 4.0 * PI * r_bare * r_bare;
                    let a_bare = snap_outer.unwrap_or(analytic_bare);
                    let a_ins_analytic = 4.0 * PI * r_ins * r_ins;
                    let a_ins = if t_ins <= 0.0 {
                        a_bare
                    } else if analytic_bare > 1e-6 {
                        a_bare * (a_ins_analytic / analytic_bare)
                    } else {
                        a_ins_analytic
                    };
                    bare_area += a_bare;
                    ins_area += a_ins;
                    if t_ins > 0.0 {
                        let scale = if analytic_bare > 1e-6 {
                            a_bare / analytic_bare
                        } else {
                            1.0
                        };
                        ins_vol += scale * (4.0 / 3.0) * PI * (r_ins.powi(3) - r_bare.powi(3));
                    }
                }
                _ => {}
            }
        }
    }

    let round2 = |v: f64| (v * 100.0).round() / 100.0;
    InsulationPaintEstimate {
        paint_outer_area_m2: round2(bare_area),
        insulation_outer_area_m2: round2(ins_area),
        insulation_volume_m3: (ins_vol * 1000.0).round() / 1000.0,
        insulation_weight_kg: round2(ins_vol * rho),
        estimated_paint_kg: round2(bare_area * 0.45),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::presets;

    #[test]
    fn gb150_thickness_grouping_reduces_allowable_stress_for_thicker_plate() {
        let thin = lookup_gb150_material("Q345R", 12.0, 200.0);
        let thick = lookup_gb150_material("Q345R", 48.0, 200.0);
        assert!(thin.exact_match);
        assert!(thick.exact_match);
        assert!(thin.sigma_t_mpa > thick.sigma_t_mpa);
        assert_eq!(thin.thickness_range_label, "≤16 mm");
        assert_eq!(thick.thickness_range_label, ">36~60 mm");
    }

    /// 审核 P0-1 回归：库内每个牌号都必须命中自身，且不被前缀相同的其他牌号截获
    #[test]
    fn every_gb150_grade_matches_itself_exactly() {
        for grade in list_gb150_materials() {
            let q = lookup_gb150_material(grade, 12.0, 100.0);
            assert!(q.exact_match, "{grade} 应精确命中");
            assert_eq!(q.grade, grade, "{grade} 被误匹配为 {}", q.grade);
        }
    }

    /// 审核 P0-1 回归：前缀/子串相近牌号、带后缀写法与别名的解析结果
    #[test]
    fn gb150_grade_matching_respects_token_boundaries() {
        let cases: &[(&str, &str)] = &[
            ("16MnIII", "16MnIII"),
            ("16MnIII 锻件", "16MnIII"),
            ("16MnII", "16MnII"),
            ("16MnDR", "16MnDR"),
            ("16Mn", "16MnII"),
            ("Q345R+PTFE", "Q345R"),
            ("Q345R GB/T 713", "Q345R"),
            ("20#+PTFE", "20#"),
            ("20", "20#"),
            ("304L", "S30403"),
            ("304", "S30408"),
            ("316L", "S31603"),
            ("321", "S32168"),
            // GB 713-2008 旧牌号对照
            ("16MnR", "Q345R"),
            ("16MnR+PTFE", "Q345R"),
            ("20R", "Q245R"),
            // 复合板 / 带标准号写法：优先取基层牌号
            ("Q235B/S30408", "Q235B"),
            ("Q345R+S30408", "Q345R"),
            ("16MnR+S30408", "Q345R"),
            ("GB/T 713-2023 Q345R", "Q345R"),
        ];
        for (input, expected) in cases {
            let q = lookup_gb150_material(input, 12.0, 100.0);
            assert!(q.exact_match, "{input} 应命中 {expected}");
            assert_eq!(
                &q.grade, expected,
                "{input} 应命中 {expected}，实际 {}",
                q.grade
            );
        }
    }

    /// 审核 P0-1 回归：不在库内的牌号必须 `exact_match = false`，不得被子串误认
    #[test]
    fn unknown_or_ambiguous_grades_are_not_matched() {
        for input in [
            "UNLISTED_EXOTIC_ALLOY_999",
            "S30408H",
            "316H",
            "DN20",
            "DN20R",
            "Q345",
        ] {
            let q = lookup_gb150_material(input, 12.0, 100.0);
            assert!(
                !q.exact_match,
                "{input} 不应命中任何库内牌号，实际命中 {}",
                q.grade
            );
        }
    }

    /// 审核 P0-2 回归：超出材料温度上限 / 本库温度表上限时给出越界说明
    #[test]
    fn over_temperature_lookup_reports_range_violation() {
        // Q345R 推荐上限 475℃，但本库温度表仅至 400℃ → 450℃ 越界
        let hot = lookup_gb150_material("Q345R", 12.0, 450.0);
        assert!(hot.exact_match);
        assert!(
            hot.range_violation
                .as_deref()
                .is_some_and(|r| r.contains("450"))
        );
        // 16MnDR 推荐上限 350℃ → 380℃ 越界，即使温度表有 400℃ 节点
        let dr = lookup_gb150_material("16MnDR", 12.0, 380.0);
        assert!(dr.range_violation.is_some());
        // 表内温度与 20℃ 以下均不算越界
        assert!(
            lookup_gb150_material("Q345R", 12.0, 400.0)
                .range_violation
                .is_none()
        );
        assert!(
            lookup_gb150_material("Q345R", 12.0, -10.0)
                .range_violation
                .is_none()
        );
    }

    /// 审核 P0-2 回归：名义厚度超出最后一档厚度分组时给出越界说明
    #[test]
    fn over_thickness_lookup_reports_range_violation() {
        // Q245R 最后一档至 60 mm
        let thick = lookup_gb150_material("Q245R", 80.0, 100.0);
        assert!(
            thick
                .range_violation
                .as_deref()
                .is_some_and(|r| r.contains("厚度"))
        );
        assert!(
            lookup_gb150_material("Q245R", 60.0, 100.0)
                .range_violation
                .is_none()
        );
    }

    /// 审核回归：NaN 温度、NaN/非正厚度必须触发越界，未命中牌号不借用回退牌号报越界
    #[test]
    fn invalid_lookup_inputs_and_unmatched_grade_range_behavior() {
        let nan_temp = lookup_gb150_material("Q345R", 12.0, f64::NAN);
        assert!(nan_temp.range_violation.is_some(), "NaN 温度必须报越界");
        assert!(nan_temp.sigma_t_mpa.is_finite());

        let nan_thk = lookup_gb150_material("Q345R", f64::NAN, 100.0);
        assert!(nan_thk.range_violation.is_some(), "NaN 厚度必须报越界");

        let zero_thk = lookup_gb150_material("Q345R", 0.0, 100.0);
        assert!(zero_thk.range_violation.is_some(), "非正厚度必须报越界");

        let neg_thk = lookup_gb150_material("Q345R", -5.0, 100.0);
        assert!(neg_thk.range_violation.is_some(), "负厚度必须报越界");

        let unknown_hot = lookup_gb150_material("UNLISTED_EXOTIC_ALLOY_999", 500.0, 900.0);
        assert!(!unknown_hot.exact_match);
        assert!(
            unknown_hot.range_violation.is_none(),
            "未命中牌号不应借用回退 Q345R 报越界"
        );
    }

    #[test]
    fn flange_mawp_and_pipe_schedule_lookup_work() -> Result<(), &'static str> {
        let p = lookup_pipe_schedule(100).ok_or("DN100 should exist")?;
        assert!((p.od_ia_mm - 114.3).abs() < 0.1);
        assert!((p.sch40_mm - 6.02).abs() < 0.1);

        let mawp20 = lookup_flange_mawp_20592(FlangeMatGroup::CarbonSteel3E0, 16, 20.0);
        let mawp300 = lookup_flange_mawp_20592(FlangeMatGroup::CarbonSteel3E0, 16, 300.0);
        assert!((mawp20 - 1.6).abs() < 1e-3);
        assert!(mawp300 < mawp20);

        let cl150 = lookup_flange_mawp_asme_class(FlangeMatGroup::CarbonSteel3E0, 150, 20.0)
            .ok_or("Class 150 exists")?;
        assert!((cl150 - 1.96).abs() < 1e-3);
        assert!(lookup_flange_mawp_asme_class(FlangeMatGroup::CarbonSteel3E0, 125, 20.0).is_none());
        assert!(
            lookup_flange_mawp_asme_class(FlangeMatGroup::CarbonSteel3E0, 150, 450.0).is_none(),
            "ASME Class 法兰超过 400℃ 上限不得静默钳位"
        );
        assert!(
            lookup_flange_mawp_20592_checked(FlangeMatGroup::CarbonSteel3E0, 16, 450.0).is_none(),
            "超过 400℃ 上限的法兰 MAWP 不得静默钳位"
        );
        assert!(
            (lookup_flange_mawp_20592(FlangeMatGroup::CarbonSteel3E0, 16, 450.0) - 0.0).abs()
                < 1e-6
        );
        Ok(())
    }

    #[test]
    fn document_flange_mawp_audit_and_bolt_torque_work() -> Result<(), &'static str> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let pass_items = audit_document_flange_mawp(&doc);
        assert!(!pass_items.is_empty());
        assert!(pass_items.iter().all(|i| i.passed));

        // 提高设计压力超过 PN16 法兰允许值 → 必须检出超压项
        doc.meta.design_pressure_a_mpa = 3.0;
        let fail_items = audit_document_flange_mawp(&doc);
        assert!(fail_items.iter().any(|i| !i.passed && i.margin_mpa < 0.0));

        // 温度超过 400℃ 上限时不得静默钳位放行
        doc.meta.design_pressure_a_mpa = 0.5;
        doc.meta.design_temp_a_c = 450.0;
        let over_temp_items = audit_document_flange_mawp(&doc);
        assert!(over_temp_items.iter().any(|i| !i.passed));

        let t24 = calc_flange_bolt_torque_nm(24.0, 280.0, 0.16).ok_or("M24 torque")?;
        assert!(t24.tensile_stress_area_mm2 > 340.0 && t24.tensile_stress_area_mm2 < 370.0);
        assert!(t24.tightening_torque_nm > 300.0);
        assert_eq!(t24.recommended_tool, "液压扭矩扳手");
        assert!(calc_flange_bolt_torque_nm(4.0, 280.0, 0.16).is_none());
        Ok(())
    }

    #[test]
    fn insulation_and_paint_estimate_is_positive_for_preset() {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let est = estimate_document_insulation_paint(&doc, 80.0, 120.0);
        assert!(est.paint_outer_area_m2 > 5.0);
        assert!(est.insulation_outer_area_m2 > est.paint_outer_area_m2);
        assert!(est.insulation_weight_kg > 50.0);
    }

    #[test]
    fn insulation_and_paint_prefers_computed_snapshot_ssot() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let mut shell_count = 0usize;
        let ids: Vec<NodeId> = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .filter(|mc| {
                matches!(
                    mc.kind,
                    MainComponentKind::Cylinder { .. }
                        | MainComponentKind::EllipticalHead { .. }
                        | MainComponentKind::SphericalDishedHead { .. }
                        | MainComponentKind::Cone { .. }
                        | MainComponentKind::SphereShell { .. }
                )
            })
            .map(|mc| {
                shell_count += 1;
                mc.id
            })
            .collect();
        for id in ids {
            doc.set_computed_snapshot(
                id,
                &pv_model::ComponentComputedSnapshot {
                    outer_area_m2: 2.0,
                    ..Default::default()
                },
            );
        }
        let est = estimate_document_insulation_paint(&doc, 0.0, 120.0);
        let expected = (shell_count as f64) * 2.0;
        assert!(
            (est.paint_outer_area_m2 - expected).abs() < 1e-6,
            "裸壳外表面积应优先消费模型快照（期望 {expected}，实际 {}）",
            est.paint_outer_area_m2
        );
        assert!((est.insulation_outer_area_m2 - expected).abs() < 1e-6);
    }

    #[test]
    fn test_material_handbook_yield_c1_and_skeleton_temp_grid() {
        assert_eq!(TEMP_GRID.len(), 13);
        assert_eq!(TEMP_GRID[12], 650.0);

        let q345 = lookup_gb150_material("Q345R", 24.0, 200.0);
        assert!(q345.exact_match);
        assert_eq!(q345.rel_mpa, Some(345.0));
        assert!(q345.rp02_mpa.is_none());
        assert!(q345.range_violation.is_none());

        let s304 = lookup_gb150_material("S30408", 60.0, 200.0);
        assert!(s304.exact_match);
        assert_eq!(s304.rp02_mpa, Some(220.0));
        assert!((s304.mill_tolerance_mm - 0.8).abs() < 1e-6);

        // 新增骨架牌号 15CrMoR 命中牌号但因无原表许用应力必须返回 range_violation 禁放行
        let cr_mo = lookup_gb150_material("15CrMoR", 20.0, 450.0);
        assert!(cr_mo.exact_match);
        assert!(cr_mo.range_violation.is_some());
    }
}
