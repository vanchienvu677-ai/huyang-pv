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
    pub kind: VesselGasketKind,
    pub dn_mm: u32,
    /// 公称压力精确键，2 对应 PN 0.25 MPa。
    pub pn_bar: u32,
    /// 软垫片表 2 粗线内且非分母的数据。
    pub type_a: bool,
    pub inner_dia_mm: f64,
    pub outer_dia_mm: f64,
    /// 缠绕本体的 D2、D3 与内环 D1、定位环 D4；非缠绕垫片仅有 d 和 D。
    pub inner_ring_id_mm: Option<f64>,
    pub centering_ring_od_mm: Option<f64>,
    pub thickness_mm: f64,
    pub standard: &'static str,
    pub source: &'static str,
}

impl VesselGasketRecord {
    /// 垫片总内外径。NB/T 47025 图 1（印刷 85 / PDF 78）。
    /// 平密封面默认取带内环和定位环的 D 型。
    #[must_use]
    pub fn diameters_for_facing(&self, facing: &str) -> Option<(f64, f64)> {
        if self.kind != VesselGasketKind::SpiralWound {
            return Some((self.inner_dia_mm, self.outer_dia_mm));
        }
        match facing.trim().to_ascii_uppercase().as_str() {
            "RF" | "FF" | "C-RF" => Some((self.inner_ring_id_mm?, self.centering_ring_od_mm?)),
            "MFM" | "M" | "FM" | "C-M" | "C-FM" => {
                Some((self.inner_ring_id_mm?, self.outer_dia_mm))
            }
            "TG" | "T" | "G" | "C-T" | "C-G" => Some((self.inner_dia_mm, self.outer_dia_mm)),
            _ => None,
        }
    }
}

mod metal;
mod soft;
mod spiral;

const fn gasket_row(
    kind: VesselGasketKind,
    dn_mm: u32,
    pn_bar: u32,
    dimensions: [u16; 4],
    type_a: bool,
    source: &'static str,
    thickness_mm: f64,
) -> VesselGasketRecord {
    let [outer, inner, ring_inner, ring_outer] = match kind {
        VesselGasketKind::SpiralWound => {
            [dimensions[1], dimensions[2], dimensions[3], dimensions[0]]
        }
        _ => dimensions,
    };
    VesselGasketRecord {
        kind,
        dn_mm,
        pn_bar,
        type_a,
        inner_dia_mm: inner as f64,
        outer_dia_mm: outer as f64,
        inner_ring_id_mm: if ring_inner != 0 {
            Some(ring_inner as f64)
        } else {
            None
        },
        centering_ring_od_mm: if ring_outer != 0 {
            Some(ring_outer as f64)
        } else {
            None
        },
        thickness_mm,
        standard: match kind {
            VesselGasketKind::NonMetallicSoft => "NB/T 47024-2012",
            VesselGasketKind::SpiralWound => "NB/T 47025-2012",
            VesselGasketKind::MetalJacketed => "NB/T 47026-2012",
        },
        source,
    }
}

const SERIES: [&[VesselGasketRecord]; 3] = [soft::ROWS, spiral::ROWS, metal::ROWS];
const COUNT: usize = SERIES[0].len() + SERIES[1].len() + SERIES[2].len();

pub const VESSEL_GASKET_STANDARDS: &[VesselGasketRecord] = &{
    let mut records = [SERIES[0][0]; COUNT];
    let mut dest = 0;
    let mut i = 0;
    while i < SERIES.len() {
        let mut j = 0;
        while j < SERIES[i].len() {
            records[dest] = SERIES[i][j];
            dest += 1;
            j += 1;
        }
        i += 1;
    }
    records
};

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

/// 压力、口径和法兰型式均已知时，选择原表的垫片尺寸行。
/// 缠绕垫片按图 1 选结构：平面 C/D、凹凸 B、榫槽 A。
#[must_use]
pub fn find_vessel_flange_gasket(
    kind: VesselGasketKind,
    flange: &crate::VesselFlangeRecord,
    facing: &str,
) -> Option<&'static VesselGasketRecord> {
    use crate::VesselFlangeType::TypeAFlatWeld;
    let type_a = flange.flange_type == TypeAFlatWeld;
    let flat_or_mf = matches!(
        facing,
        "FF" | "RF" | "MFM" | "FM" | "M" | "C-RF" | "C-M" | "C-FM"
    );
    let tg = matches!(facing, "TG" | "T" | "G" | "C-T" | "C-G");
    match kind {
        VesselGasketKind::NonMetallicSoft if flat_or_mf => {}
        VesselGasketKind::SpiralWound | VesselGasketKind::MetalJacketed
            if !type_a && (flat_or_mf || tg) => {}
        _ => return None,
    }
    VESSEL_GASKET_STANDARDS.iter().find(|row| {
        row.kind == kind
            && row.dn_mm == flange.dn_mm
            && row.pn_bar == flange.pn_bar
            && row.type_a == type_a
    })
}

/// 兼容只按 DN/PN 查找尺寸的调用，多个候选时要求提供法兰型式。
#[must_use]
pub fn find_vessel_gasket(
    kind: VesselGasketKind,
    dn_mm: u32,
    service_pn_bar: Option<u32>,
) -> Option<&'static VesselGasketRecord> {
    let pn = service_pn_bar?;
    let mut rows = VESSEL_GASKET_STANDARDS
        .iter()
        .filter(|row| row.kind == kind && row.dn_mm == dn_mm && row.pn_bar == pn);
    let first = rows.next()?;
    rows.next().is_none().then_some(first)
}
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
