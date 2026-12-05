//! 压力容器设备法兰专用垫片、美标/高压金属垫片与常用小附件标准表
//!
//! 覆盖标准：
//! - `NB/T 47024-2012` 《非金属软垫片》
//! - `NB/T 47025-2012` 《缠绕垫片》
//! - `NB/T 47026-2012` 《金属包垫片》
//! - `HG/T 20631-2009` 《钢制管法兰用缠绕式垫片（Class系列）》
//! - `HG/T 20611-2009` 《钢制管法兰用金属齿形组合垫片（PN系列）》
//! - `HG/T 20612-2009` 《钢制管法兰用金属环垫（PN/Class RTJ 八角/椭圆垫）》
//! - `HG/T 20583-2020` 《钢制化工容器结构设计规范》（铭牌座、静电接地极、防涡器）
//! - `SH/T 3098-2011` 《石油化工塔器设计规范》（保温支承圈、保温钉）

use serde::{Deserialize, Serialize};

/// 容器设备法兰垫片类型（NB/T 47024 ~ 47026-2012）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VesselGasketKind {
    /// 非金属软垫片（NB/T 47024-2012）
    NonMetallicSoft,
    /// 缠绕垫片（NB/T 47025-2012）
    SpiralWound,
    /// 金属包垫片（NB/T 47026-2012）
    MetalJacketed,
}

/// 容器设备法兰大口径垫片标准记录
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VesselGasketRecord {
    /// 垫片类型
    pub kind: VesselGasketKind,
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 适用公称压力上限 PN（bar）
    pub max_pn_bar: u32,
    /// 垫片内径 d1（mm）
    pub inner_dia_mm: f64,
    /// 垫片外径 d2（mm）
    pub outer_dia_mm: f64,
    /// 垫片厚度 δ（mm）
    pub thickness_mm: f64,
    /// 参考单重（kg）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 压力容器设备法兰专用垫片标准表（DN300 ~ DN3000）
pub const VESSEL_GASKET_STANDARDS: &[VesselGasketRecord] = &[
    // NB/T 47024-2012 非金属软垫片（PN ≤ 16 bar）
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 300,
        max_pn_bar: 16,
        inner_dia_mm: 325.0,
        outer_dia_mm: 365.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.14,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 350,
        max_pn_bar: 16,
        inner_dia_mm: 375.0,
        outer_dia_mm: 415.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.16,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 400,
        max_pn_bar: 16,
        inner_dia_mm: 425.0,
        outer_dia_mm: 465.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.18,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 450,
        max_pn_bar: 16,
        inner_dia_mm: 475.0,
        outer_dia_mm: 515.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.20,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 500,
        max_pn_bar: 16,
        inner_dia_mm: 525.0,
        outer_dia_mm: 565.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.22,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 600,
        max_pn_bar: 16,
        inner_dia_mm: 625.0,
        outer_dia_mm: 665.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.26,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 700,
        max_pn_bar: 16,
        inner_dia_mm: 728.0,
        outer_dia_mm: 770.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.32,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 800,
        max_pn_bar: 16,
        inner_dia_mm: 830.0,
        outer_dia_mm: 874.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.38,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 900,
        max_pn_bar: 16,
        inner_dia_mm: 930.0,
        outer_dia_mm: 976.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.44,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 1000,
        max_pn_bar: 16,
        inner_dia_mm: 1030.0,
        outer_dia_mm: 1078.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.50,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 1100,
        max_pn_bar: 16,
        inner_dia_mm: 1130.0,
        outer_dia_mm: 1180.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.58,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 1200,
        max_pn_bar: 16,
        inner_dia_mm: 1230.0,
        outer_dia_mm: 1282.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.66,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 1400,
        max_pn_bar: 16,
        inner_dia_mm: 1430.0,
        outer_dia_mm: 1484.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.80,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 1600,
        max_pn_bar: 16,
        inner_dia_mm: 1630.0,
        outer_dia_mm: 1686.0,
        thickness_mm: 3.0,
        unit_weight_kg: 0.94,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 1800,
        max_pn_bar: 16,
        inner_dia_mm: 1830.0,
        outer_dia_mm: 1888.0,
        thickness_mm: 3.0,
        unit_weight_kg: 1.10,
        standard: "NB/T 47024-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::NonMetallicSoft,
        dn_mm: 2000,
        max_pn_bar: 16,
        inner_dia_mm: 2030.0,
        outer_dia_mm: 2090.0,
        thickness_mm: 3.0,
        unit_weight_kg: 1.26,
        standard: "NB/T 47024-2012",
    },
    // NB/T 47025-2012 缠绕垫片（PN ≤ 40 bar）
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 300,
        max_pn_bar: 40,
        inner_dia_mm: 325.0,
        outer_dia_mm: 365.0,
        thickness_mm: 4.5,
        unit_weight_kg: 0.62,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 400,
        max_pn_bar: 40,
        inner_dia_mm: 425.0,
        outer_dia_mm: 465.0,
        thickness_mm: 4.5,
        unit_weight_kg: 0.80,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 500,
        max_pn_bar: 40,
        inner_dia_mm: 525.0,
        outer_dia_mm: 565.0,
        thickness_mm: 4.5,
        unit_weight_kg: 0.98,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 600,
        max_pn_bar: 40,
        inner_dia_mm: 625.0,
        outer_dia_mm: 665.0,
        thickness_mm: 4.5,
        unit_weight_kg: 1.16,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 700,
        max_pn_bar: 40,
        inner_dia_mm: 728.0,
        outer_dia_mm: 770.0,
        thickness_mm: 4.5,
        unit_weight_kg: 1.42,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 800,
        max_pn_bar: 40,
        inner_dia_mm: 830.0,
        outer_dia_mm: 874.0,
        thickness_mm: 4.5,
        unit_weight_kg: 1.68,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 900,
        max_pn_bar: 40,
        inner_dia_mm: 930.0,
        outer_dia_mm: 976.0,
        thickness_mm: 4.5,
        unit_weight_kg: 1.96,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 1000,
        max_pn_bar: 40,
        inner_dia_mm: 1030.0,
        outer_dia_mm: 1078.0,
        thickness_mm: 4.5,
        unit_weight_kg: 2.25,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 1200,
        max_pn_bar: 40,
        inner_dia_mm: 1230.0,
        outer_dia_mm: 1282.0,
        thickness_mm: 4.5,
        unit_weight_kg: 2.92,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 1400,
        max_pn_bar: 40,
        inner_dia_mm: 1430.0,
        outer_dia_mm: 1484.0,
        thickness_mm: 4.5,
        unit_weight_kg: 3.52,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 1600,
        max_pn_bar: 40,
        inner_dia_mm: 1630.0,
        outer_dia_mm: 1686.0,
        thickness_mm: 4.5,
        unit_weight_kg: 4.15,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 1800,
        max_pn_bar: 40,
        inner_dia_mm: 1830.0,
        outer_dia_mm: 1888.0,
        thickness_mm: 4.5,
        unit_weight_kg: 4.82,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 2000,
        max_pn_bar: 40,
        inner_dia_mm: 2030.0,
        outer_dia_mm: 2090.0,
        thickness_mm: 4.5,
        unit_weight_kg: 5.55,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 2200,
        max_pn_bar: 40,
        inner_dia_mm: 2230.0,
        outer_dia_mm: 2292.0,
        thickness_mm: 4.5,
        unit_weight_kg: 6.32,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 2400,
        max_pn_bar: 40,
        inner_dia_mm: 2430.0,
        outer_dia_mm: 2494.0,
        thickness_mm: 4.5,
        unit_weight_kg: 7.10,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 2600,
        max_pn_bar: 40,
        inner_dia_mm: 2630.0,
        outer_dia_mm: 2695.0,
        thickness_mm: 4.5,
        unit_weight_kg: 7.92,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 2800,
        max_pn_bar: 40,
        inner_dia_mm: 2830.0,
        outer_dia_mm: 2896.0,
        thickness_mm: 4.5,
        unit_weight_kg: 8.76,
        standard: "NB/T 47025-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::SpiralWound,
        dn_mm: 3000,
        max_pn_bar: 40,
        inner_dia_mm: 3030.0,
        outer_dia_mm: 3098.0,
        thickness_mm: 4.5,
        unit_weight_kg: 9.65,
        standard: "NB/T 47025-2012",
    },
    // NB/T 47026-2012 金属包垫片（PN ≤ 64 bar）
    VesselGasketRecord {
        kind: VesselGasketKind::MetalJacketed,
        dn_mm: 300,
        max_pn_bar: 64,
        inner_dia_mm: 325.0,
        outer_dia_mm: 365.0,
        thickness_mm: 3.2,
        unit_weight_kg: 0.50,
        standard: "NB/T 47026-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::MetalJacketed,
        dn_mm: 400,
        max_pn_bar: 64,
        inner_dia_mm: 425.0,
        outer_dia_mm: 465.0,
        thickness_mm: 3.2,
        unit_weight_kg: 0.64,
        standard: "NB/T 47026-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::MetalJacketed,
        dn_mm: 500,
        max_pn_bar: 64,
        inner_dia_mm: 525.0,
        outer_dia_mm: 565.0,
        thickness_mm: 3.2,
        unit_weight_kg: 0.80,
        standard: "NB/T 47026-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::MetalJacketed,
        dn_mm: 600,
        max_pn_bar: 64,
        inner_dia_mm: 625.0,
        outer_dia_mm: 665.0,
        thickness_mm: 3.2,
        unit_weight_kg: 0.95,
        standard: "NB/T 47026-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::MetalJacketed,
        dn_mm: 800,
        max_pn_bar: 64,
        inner_dia_mm: 830.0,
        outer_dia_mm: 874.0,
        thickness_mm: 3.2,
        unit_weight_kg: 1.38,
        standard: "NB/T 47026-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::MetalJacketed,
        dn_mm: 1000,
        max_pn_bar: 64,
        inner_dia_mm: 1030.0,
        outer_dia_mm: 1078.0,
        thickness_mm: 3.2,
        unit_weight_kg: 1.85,
        standard: "NB/T 47026-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::MetalJacketed,
        dn_mm: 1200,
        max_pn_bar: 64,
        inner_dia_mm: 1230.0,
        outer_dia_mm: 1282.0,
        thickness_mm: 3.2,
        unit_weight_kg: 2.40,
        standard: "NB/T 47026-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::MetalJacketed,
        dn_mm: 1400,
        max_pn_bar: 64,
        inner_dia_mm: 1430.0,
        outer_dia_mm: 1484.0,
        thickness_mm: 3.2,
        unit_weight_kg: 2.92,
        standard: "NB/T 47026-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::MetalJacketed,
        dn_mm: 1600,
        max_pn_bar: 64,
        inner_dia_mm: 1630.0,
        outer_dia_mm: 1686.0,
        thickness_mm: 3.2,
        unit_weight_kg: 3.45,
        standard: "NB/T 47026-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::MetalJacketed,
        dn_mm: 2000,
        max_pn_bar: 64,
        inner_dia_mm: 2030.0,
        outer_dia_mm: 2090.0,
        thickness_mm: 3.2,
        unit_weight_kg: 4.60,
        standard: "NB/T 47026-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::MetalJacketed,
        dn_mm: 2400,
        max_pn_bar: 64,
        inner_dia_mm: 2430.0,
        outer_dia_mm: 2494.0,
        thickness_mm: 3.2,
        unit_weight_kg: 5.85,
        standard: "NB/T 47026-2012",
    },
    VesselGasketRecord {
        kind: VesselGasketKind::MetalJacketed,
        dn_mm: 3000,
        max_pn_bar: 64,
        inner_dia_mm: 3030.0,
        outer_dia_mm: 3098.0,
        thickness_mm: 3.2,
        unit_weight_kg: 7.90,
        standard: "NB/T 47026-2012",
    },
];

/// 美标 Class 系列缠绕式垫片记录（HG/T 20631-2009 / ASME B16.20，D 型带内外环）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ClassSpiralGasketRecord {
    /// 磅级（150 / 300 / 600）
    pub class_rating: u16,
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 内环内径 d1（mm）
    pub inner_ring_id_mm: f64,
    /// 缠绕主体外径 d3（mm）
    pub winding_od_mm: f64,
    /// 外定位环外径 d4（mm）
    pub outer_ring_od_mm: f64,
    /// 厚度 δ（mm）
    pub thickness_mm: f64,
    /// 参考单重（kg）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// HG/T 20631-2009 Class 150 / 300 / 600 缠绕式垫片标准表
pub const CLASS_SPIRAL_GASKET_STANDARDS: &[ClassSpiralGasketRecord] = &[
    // Class 150
    ClassSpiralGasketRecord {
        class_rating: 150,
        dn_mm: 25,
        inner_ring_id_mm: 31.8,
        winding_od_mm: 47.8,
        outer_ring_od_mm: 66.8,
        thickness_mm: 4.5,
        unit_weight_kg: 0.08,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 150,
        dn_mm: 50,
        inner_ring_id_mm: 55.6,
        winding_od_mm: 85.9,
        outer_ring_od_mm: 104.9,
        thickness_mm: 4.5,
        unit_weight_kg: 0.16,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 150,
        dn_mm: 80,
        inner_ring_id_mm: 81.0,
        winding_od_mm: 120.7,
        outer_ring_od_mm: 136.7,
        thickness_mm: 4.5,
        unit_weight_kg: 0.24,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 150,
        dn_mm: 100,
        inner_ring_id_mm: 106.4,
        winding_od_mm: 149.4,
        outer_ring_od_mm: 174.8,
        thickness_mm: 4.5,
        unit_weight_kg: 0.34,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 150,
        dn_mm: 150,
        inner_ring_id_mm: 157.2,
        winding_od_mm: 209.6,
        outer_ring_od_mm: 222.3,
        thickness_mm: 4.5,
        unit_weight_kg: 0.46,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 150,
        dn_mm: 200,
        inner_ring_id_mm: 215.9,
        winding_od_mm: 263.7,
        outer_ring_od_mm: 279.4,
        thickness_mm: 4.5,
        unit_weight_kg: 0.62,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 150,
        dn_mm: 250,
        inner_ring_id_mm: 268.2,
        winding_od_mm: 317.5,
        outer_ring_od_mm: 339.9,
        thickness_mm: 4.5,
        unit_weight_kg: 0.82,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 150,
        dn_mm: 300,
        inner_ring_id_mm: 317.5,
        winding_od_mm: 374.7,
        outer_ring_od_mm: 409.7,
        thickness_mm: 4.5,
        unit_weight_kg: 1.08,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 150,
        dn_mm: 400,
        inner_ring_id_mm: 400.1,
        winding_od_mm: 463.6,
        outer_ring_od_mm: 514.4,
        thickness_mm: 4.5,
        unit_weight_kg: 1.62,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 150,
        dn_mm: 500,
        inner_ring_id_mm: 500.1,
        winding_od_mm: 577.9,
        outer_ring_od_mm: 606.6,
        thickness_mm: 4.5,
        unit_weight_kg: 2.28,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 150,
        dn_mm: 600,
        inner_ring_id_mm: 603.3,
        winding_od_mm: 685.8,
        outer_ring_od_mm: 717.6,
        thickness_mm: 4.5,
        unit_weight_kg: 3.12,
        standard: "HG/T 20631-2009",
    },
    // Class 300
    ClassSpiralGasketRecord {
        class_rating: 300,
        dn_mm: 50,
        inner_ring_id_mm: 55.6,
        winding_od_mm: 85.9,
        outer_ring_od_mm: 111.3,
        thickness_mm: 4.5,
        unit_weight_kg: 0.18,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 300,
        dn_mm: 100,
        inner_ring_id_mm: 106.4,
        winding_od_mm: 149.4,
        outer_ring_od_mm: 181.1,
        thickness_mm: 4.5,
        unit_weight_kg: 0.36,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 300,
        dn_mm: 150,
        inner_ring_id_mm: 157.2,
        winding_od_mm: 209.6,
        outer_ring_od_mm: 251.0,
        thickness_mm: 4.5,
        unit_weight_kg: 0.62,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 300,
        dn_mm: 200,
        inner_ring_id_mm: 215.9,
        winding_od_mm: 263.7,
        outer_ring_od_mm: 308.1,
        thickness_mm: 4.5,
        unit_weight_kg: 0.85,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 300,
        dn_mm: 300,
        inner_ring_id_mm: 317.5,
        winding_od_mm: 374.7,
        outer_ring_od_mm: 422.4,
        thickness_mm: 4.5,
        unit_weight_kg: 1.28,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 300,
        dn_mm: 400,
        inner_ring_id_mm: 400.1,
        winding_od_mm: 463.6,
        outer_ring_od_mm: 539.8,
        thickness_mm: 4.5,
        unit_weight_kg: 1.98,
        standard: "HG/T 20631-2009",
    },
    // Class 600
    ClassSpiralGasketRecord {
        class_rating: 600,
        dn_mm: 50,
        inner_ring_id_mm: 55.6,
        winding_od_mm: 85.9,
        outer_ring_od_mm: 111.3,
        thickness_mm: 4.5,
        unit_weight_kg: 0.19,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 600,
        dn_mm: 100,
        inner_ring_id_mm: 102.6,
        winding_od_mm: 149.4,
        outer_ring_od_mm: 193.8,
        thickness_mm: 4.5,
        unit_weight_kg: 0.44,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 600,
        dn_mm: 150,
        inner_ring_id_mm: 154.9,
        winding_od_mm: 209.6,
        outer_ring_od_mm: 266.7,
        thickness_mm: 4.5,
        unit_weight_kg: 0.78,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 600,
        dn_mm: 200,
        inner_ring_id_mm: 206.2,
        winding_od_mm: 263.7,
        outer_ring_od_mm: 320.8,
        thickness_mm: 4.5,
        unit_weight_kg: 1.05,
        standard: "HG/T 20631-2009",
    },
    ClassSpiralGasketRecord {
        class_rating: 600,
        dn_mm: 300,
        inner_ring_id_mm: 312.7,
        winding_od_mm: 374.7,
        outer_ring_od_mm: 457.2,
        thickness_mm: 4.5,
        unit_weight_kg: 1.72,
        standard: "HG/T 20631-2009",
    },
];

/// 金属齿形组合垫片记录（HG/T 20611-2009，适用高温高压或换热器）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KammprofileGasketRecord {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 公称压力 PN（bar）
    pub pn_bar: u32,
    /// 内径 d1（mm）
    pub inner_dia_mm: f64,
    /// 外环外径 d3（mm）
    pub outer_ring_od_mm: f64,
    /// 金属芯厚（mm，覆层后总厚约 4.0mm）
    pub core_thickness_mm: f64,
    /// 参考单重（kg）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// HG/T 20611-2009 金属齿形组合垫片表（DN50 ~ DN600）
pub const KAMMPROFILE_GASKET_STANDARDS: &[KammprofileGasketRecord] = &[
    KammprofileGasketRecord {
        dn_mm: 50,
        pn_bar: 40,
        inner_dia_mm: 61.0,
        outer_ring_od_mm: 107.0,
        core_thickness_mm: 3.0,
        unit_weight_kg: 0.14,
        standard: "HG/T 20611-2009",
    },
    KammprofileGasketRecord {
        dn_mm: 80,
        pn_bar: 40,
        inner_dia_mm: 90.0,
        outer_ring_od_mm: 142.0,
        core_thickness_mm: 3.0,
        unit_weight_kg: 0.22,
        standard: "HG/T 20611-2009",
    },
    KammprofileGasketRecord {
        dn_mm: 100,
        pn_bar: 40,
        inner_dia_mm: 115.0,
        outer_ring_od_mm: 168.0,
        core_thickness_mm: 3.0,
        unit_weight_kg: 0.29,
        standard: "HG/T 20611-2009",
    },
    KammprofileGasketRecord {
        dn_mm: 150,
        pn_bar: 40,
        inner_dia_mm: 169.0,
        outer_ring_od_mm: 224.0,
        core_thickness_mm: 3.0,
        unit_weight_kg: 0.42,
        standard: "HG/T 20611-2009",
    },
    KammprofileGasketRecord {
        dn_mm: 200,
        pn_bar: 40,
        inner_dia_mm: 220.0,
        outer_ring_od_mm: 291.0,
        core_thickness_mm: 3.0,
        unit_weight_kg: 0.68,
        standard: "HG/T 20611-2009",
    },
    KammprofileGasketRecord {
        dn_mm: 250,
        pn_bar: 40,
        inner_dia_mm: 274.0,
        outer_ring_od_mm: 353.0,
        core_thickness_mm: 3.0,
        unit_weight_kg: 0.94,
        standard: "HG/T 20611-2009",
    },
    KammprofileGasketRecord {
        dn_mm: 300,
        pn_bar: 40,
        inner_dia_mm: 325.0,
        outer_ring_od_mm: 418.0,
        core_thickness_mm: 3.0,
        unit_weight_kg: 1.28,
        standard: "HG/T 20611-2009",
    },
    KammprofileGasketRecord {
        dn_mm: 400,
        pn_bar: 40,
        inner_dia_mm: 408.0,
        outer_ring_od_mm: 546.0,
        core_thickness_mm: 4.0,
        unit_weight_kg: 2.65,
        standard: "HG/T 20611-2009",
    },
    KammprofileGasketRecord {
        dn_mm: 500,
        pn_bar: 40,
        inner_dia_mm: 510.0,
        outer_ring_od_mm: 628.0,
        core_thickness_mm: 4.0,
        unit_weight_kg: 3.10,
        standard: "HG/T 20611-2009",
    },
    KammprofileGasketRecord {
        dn_mm: 600,
        pn_bar: 40,
        inner_dia_mm: 612.0,
        outer_ring_od_mm: 747.0,
        core_thickness_mm: 4.0,
        unit_weight_kg: 4.25,
        standard: "HG/T 20611-2009",
    },
];

/// 八角形 / 椭圆形金属环垫（RTJ）记录（HG/T 20612-2009 / ASME B16.20）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RingJointGasketRecord {
    /// 环号（如 `"R23"`、`"R37"`、`"R45"`）
    pub ring_number: &'static str,
    /// 对应公称直径 DN（mm，Class 300/600 主用）
    pub dn_mm: u32,
    /// 适用磅级说明（如 `"CL300/600"`）
    pub class_scope: &'static str,
    /// 节圆平均直径 P（mm）
    pub pitch_dia_mm: f64,
    /// 环截面宽 A（mm）
    pub width_a_mm: f64,
    /// 八角环高 H（mm）
    pub height_h_mm: f64,
    /// 参考单重（kg）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// HG/T 20612-2009 / ASME B16.20 常用 RTJ 八角金属环垫表（R16 ~ R74）
pub const RING_JOINT_GASKET_STANDARDS: &[RingJointGasketRecord] = &[
    RingJointGasketRecord {
        ring_number: "R16",
        dn_mm: 25,
        class_scope: "CL300/600/900",
        pitch_dia_mm: 50.80,
        width_a_mm: 7.94,
        height_h_mm: 12.70,
        unit_weight_kg: 0.12,
        standard: "HG/T 20612-2009",
    },
    RingJointGasketRecord {
        ring_number: "R20",
        dn_mm: 40,
        class_scope: "CL300/600",
        pitch_dia_mm: 68.26,
        width_a_mm: 7.94,
        height_h_mm: 12.70,
        unit_weight_kg: 0.16,
        standard: "HG/T 20612-2009",
    },
    RingJointGasketRecord {
        ring_number: "R23",
        dn_mm: 50,
        class_scope: "CL300/600",
        pitch_dia_mm: 82.55,
        width_a_mm: 11.11,
        height_h_mm: 15.88,
        unit_weight_kg: 0.34,
        standard: "HG/T 20612-2009",
    },
    RingJointGasketRecord {
        ring_number: "R31",
        dn_mm: 80,
        class_scope: "CL300/600/900",
        pitch_dia_mm: 123.83,
        width_a_mm: 11.11,
        height_h_mm: 15.88,
        unit_weight_kg: 0.52,
        standard: "HG/T 20612-2009",
    },
    RingJointGasketRecord {
        ring_number: "R37",
        dn_mm: 100,
        class_scope: "CL300/600/900",
        pitch_dia_mm: 149.23,
        width_a_mm: 11.11,
        height_h_mm: 15.88,
        unit_weight_kg: 0.62,
        standard: "HG/T 20612-2009",
    },
    RingJointGasketRecord {
        ring_number: "R39",
        dn_mm: 100,
        class_scope: "CL1500",
        pitch_dia_mm: 161.93,
        width_a_mm: 11.11,
        height_h_mm: 15.88,
        unit_weight_kg: 0.68,
        standard: "HG/T 20612-2009",
    },
    RingJointGasketRecord {
        ring_number: "R45",
        dn_mm: 150,
        class_scope: "CL300/600/900",
        pitch_dia_mm: 211.14,
        width_a_mm: 11.11,
        height_h_mm: 15.88,
        unit_weight_kg: 0.88,
        standard: "HG/T 20612-2009",
    },
    RingJointGasketRecord {
        ring_number: "R46",
        dn_mm: 150,
        class_scope: "CL1500",
        pitch_dia_mm: 211.14,
        width_a_mm: 12.70,
        height_h_mm: 17.46,
        unit_weight_kg: 1.12,
        standard: "HG/T 20612-2009",
    },
    RingJointGasketRecord {
        ring_number: "R49",
        dn_mm: 200,
        class_scope: "CL300/600/900",
        pitch_dia_mm: 269.88,
        width_a_mm: 11.11,
        height_h_mm: 15.88,
        unit_weight_kg: 1.14,
        standard: "HG/T 20612-2009",
    },
    RingJointGasketRecord {
        ring_number: "R53",
        dn_mm: 250,
        class_scope: "CL300/600/900",
        pitch_dia_mm: 323.85,
        width_a_mm: 11.11,
        height_h_mm: 15.88,
        unit_weight_kg: 1.36,
        standard: "HG/T 20612-2009",
    },
    RingJointGasketRecord {
        ring_number: "R57",
        dn_mm: 300,
        class_scope: "CL300/600/900",
        pitch_dia_mm: 381.00,
        width_a_mm: 11.11,
        height_h_mm: 15.88,
        unit_weight_kg: 1.60,
        standard: "HG/T 20612-2009",
    },
    RingJointGasketRecord {
        ring_number: "R65",
        dn_mm: 400,
        class_scope: "CL300/600",
        pitch_dia_mm: 469.90,
        width_a_mm: 11.11,
        height_h_mm: 15.88,
        unit_weight_kg: 1.98,
        standard: "HG/T 20612-2009",
    },
    RingJointGasketRecord {
        ring_number: "R73",
        dn_mm: 500,
        class_scope: "CL300/600",
        pitch_dia_mm: 584.20,
        width_a_mm: 12.70,
        height_h_mm: 17.46,
        unit_weight_kg: 3.10,
        standard: "HG/T 20612-2009",
    },
    RingJointGasketRecord {
        ring_number: "R77",
        dn_mm: 600,
        class_scope: "CL300/600",
        pitch_dia_mm: 692.15,
        width_a_mm: 15.88,
        height_h_mm: 20.64,
        unit_weight_kg: 5.45,
        standard: "HG/T 20612-2009",
    },
];

/// 容器常用小附件标准件（铭牌座、静电接地极、保温支承圈、保温钉）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SmallAccessoryRecord {
    /// 附件代号（如 `"NAMEPLATE_BRACKET"`、`"GROUND_LUG"`、`"INSUL_RING_60"`、`"INSUL_PIN"`）
    pub code: &'static str,
    /// 中文名称
    pub name: &'static str,
    /// 规格尺寸描述
    pub dimensions: &'static str,
    /// 推荐材质
    pub default_material: &'static str,
    /// 参考单重（kg）
    pub unit_weight_kg: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 常用压力容器小附件标准件表
pub const SMALL_ACCESSORY_STANDARDS: &[SmallAccessoryRecord] = &[
    SmallAccessoryRecord {
        code: "NAMEPLATE_BRACKET",
        name: "设备铭牌及铭牌座（带保温外伸）",
        dimensions: "210×140×δ1.5 铭牌 + 160×110 支架",
        default_material: "S30408/Q235B",
        unit_weight_kg: 2.6,
        standard: "HG/T 20583-2020",
    },
    SmallAccessoryRecord {
        code: "GROUND_LUG",
        name: "静电接地极（成套含 M10 不锈钢防松螺栓）",
        dimensions: "60/110×50×δ10 接地片 + M10×35",
        default_material: "S30408",
        unit_weight_kg: 0.45,
        standard: "SH/T 3097-2017 / HG/T 20583-2020",
    },
    SmallAccessoryRecord {
        code: "INSUL_PIN",
        name: "保温钉 / 绝热钩钉（每平方米约 8~12 个）",
        dimensions: "Φ6×120 焊钉 + 锁紧垫片",
        default_material: "Q235B/S30408",
        unit_weight_kg: 0.035,
        standard: "SH/T 3098-2011",
    },
    SmallAccessoryRecord {
        code: "INSUL_RING_60",
        name: "塔器保温支承圈（截面 60×6）",
        dimensions: "扁钢 -60×6 贴壁间断焊",
        default_material: "Q235B",
        unit_weight_kg: 2.83,
        standard: "SH/T 3098-2011",
    },
    SmallAccessoryRecord {
        code: "INSUL_RING_80",
        name: "塔器保温支承圈（截面 80×8）",
        dimensions: "扁钢 -80×8 贴壁间断焊",
        default_material: "Q235B",
        unit_weight_kg: 5.02,
        standard: "SH/T 3098-2011",
    },
    SmallAccessoryRecord {
        code: "VORTEX_BREAKER",
        name: "防涡器（十字挡板型，出液口防旋涡）",
        dimensions: "2DN×2DN×δ8 十字插焊板",
        default_material: "同壳体/S30408",
        unit_weight_kg: 4.5,
        standard: "HG/T 20583-2020",
    },
];

/// 按类型与公称直径查询设备法兰专用垫片（最近 DN 档）
///
/// `service_pn_bar` 传 `Some(pn)` 时过滤 `max_pn_bar` 不足的档位——修复前该字段存而不用，
/// DN700 非金属软垫（限 PN16）在 PN25 场景会被静默返回（审计 P1 修正，2026-12-04）；
/// 调用方暂无压力上下文时可传 `None`（保留最近 DN 语义，但应在后续迭代补传压力）。
#[must_use]
pub fn find_vessel_gasket(
    kind: VesselGasketKind,
    dn_mm: u32,
    service_pn_bar: Option<u32>,
) -> Option<&'static VesselGasketRecord> {
    VESSEL_GASKET_STANDARDS
        .iter()
        .filter(|r| r.kind == kind)
        .filter(|r| service_pn_bar.is_none_or(|pn| r.max_pn_bar >= pn))
        .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
}

/// 按磅级与公称直径查询 HG/T 20631 美标 Class 系列缠绕式垫片（超磅级上限返回 `None`，禁止静默降级至 Class 150）
#[must_use]
pub fn find_class_spiral_gasket(
    class_rating: u16,
    dn_mm: u32,
) -> Option<&'static ClassSpiralGasketRecord> {
    let matched_class = CLASS_SPIRAL_GASKET_STANDARDS
        .iter()
        .filter(|r| r.class_rating >= class_rating)
        .map(|r| r.class_rating)
        .min()?;
    CLASS_SPIRAL_GASKET_STANDARDS
        .iter()
        .filter(|r| r.class_rating == matched_class)
        .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
}

/// 按公称直径查询 HG/T 20611 金属齿形组合垫片
#[must_use]
pub fn find_kammprofile_gasket(dn_mm: u32) -> Option<&'static KammprofileGasketRecord> {
    KAMMPROFILE_GASKET_STANDARDS
        .iter()
        .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
}

/// 按环号（如 `"R37"`）或公称直径查询 HG/T 20612 RTJ 八角金属环垫
#[must_use]
pub fn find_ring_joint_gasket(ring_or_dn: &str) -> Option<&'static RingJointGasketRecord> {
    let key = ring_or_dn.trim().to_ascii_uppercase();
    if let Some(hit) = RING_JOINT_GASKET_STANDARDS
        .iter()
        .find(|r| r.ring_number == key)
    {
        return Some(hit);
    }
    let digits: String = key.chars().filter(char::is_ascii_digit).collect();
    let dn = digits.parse::<u32>().ok()?;
    RING_JOINT_GASKET_STANDARDS
        .iter()
        .min_by_key(|r| r.dn_mm.abs_diff(dn))
}

/// 按代号查询容器常用小附件标准件
#[must_use]
pub fn find_small_accessory(code: &str) -> Option<&'static SmallAccessoryRecord> {
    let key = code.trim().to_ascii_uppercase();
    SMALL_ACCESSORY_STANDARDS.iter().find(|r| {
        r.code == key
            || (key == "EARTHING" && r.code == "GROUND_LUG")
            || (key == "EARTH_LUG" && r.code == "GROUND_LUG")
    })
}
