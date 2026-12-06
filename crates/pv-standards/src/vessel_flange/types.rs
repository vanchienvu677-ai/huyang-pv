use crate::flange::FlangeSpec;
use serde::{Deserialize, Serialize};

/// 压力容器设备法兰标准类型 (NB/T 47021~47023-2012)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum VesselFlangeType {
    /// 甲型平焊法兰 (NB/T 47021-2012)
    TypeAFlatWeld,
    /// 乙型平焊法兰 (NB/T 47022-2012)
    TypeBFlatWeld,
    /// 长颈对焊法兰 (NB/T 47023-2012)
    LongWeldNeck,
}

impl VesselFlangeType {
    /// 读取已持久化的法兰型式或标准编号。
    #[must_use]
    pub fn from_designation(label: &str, standard: &str) -> Option<Self> {
        if standard.contains("47021") || label.contains("甲型") || label == "A" {
            Some(Self::TypeAFlatWeld)
        } else if standard.contains("47022") || label.contains("乙型") || label == "B" {
            Some(Self::TypeBFlatWeld)
        } else if standard.contains("47023") || label.contains("长颈") || label.contains("WN") {
            Some(Self::LongWeldNeck)
        } else {
            None
        }
    }

    /// 返回标准代号（`A` / `B` / `WN`）
    #[must_use]
    pub fn as_code(&self) -> &'static str {
        match self {
            Self::TypeAFlatWeld => "A",
            Self::TypeBFlatWeld => "B",
            Self::LongWeldNeck => "WN",
        }
    }

    /// 返回中文型式名称
    #[must_use]
    pub fn display_name(&self) -> &'static str {
        match self {
            Self::TypeAFlatWeld => "甲型平焊设备法兰",
            Self::TypeBFlatWeld => "乙型平焊设备法兰",
            Self::LongWeldNeck => "长颈对焊设备法兰",
        }
    }
}

/// 压力容器设备法兰标准规格记录
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VesselFlangeRecord {
    pub standard: &'static str,
    pub spec_key: &'static str,
    pub flange_type: VesselFlangeType,
    pub dn_mm: u32,
    pub pn_bar: u32,
    /// 法兰外径 D (mm)
    pub flange_od: f64,
    /// 螺栓孔中心圆直径 K (mm)
    pub bolt_circle: f64,
    /// 螺栓孔直径 L (mm)
    pub bolt_hole_dia: f64,
    /// 螺栓孔数量 n
    pub bolt_count: u32,
    /// 法兰厚度 C (mm)
    pub thickness_c: f64,
    /// 法兰总高 H (mm)
    pub total_height_h: f64,
    /// 原表 D3（平面密封带外径、凹面或槽面外径）。
    pub rf_dia_d: f64,
    /// 通用平面查表接口中的密封面高度。
    pub rf_height_f1: f64,
    /// 原表 D2，凹面/槽面外缘或衬环外径。
    pub concave_rim_od_mm: f64,
    /// 原表 D4，凸面或榫面外径。
    pub convex_od_mm: f64,
    pub stud_diameter_mm: u32,
    pub stud_thread: &'static str,
    pub neck: VesselFlangeNeck,
    /// 原表 a（槽宽）和 a1（榫宽）。
    pub tongue_groove_width_mm: Option<(u32, u32)>,
    /// 表 2，依次为平面、凸面、凹面、榫面、槽面。
    pub nominal_masses_kg: [Option<f64>; 5],
    /// 表 2，独立衬环质量，顺序同法兰质量。
    pub lining_ring_masses_kg: [Option<f64>; 5],
    pub source: &'static str,
}

impl VesselFlangeRecord {
    /// 完整标准编号（含年号）与标准名称
    #[must_use]
    pub fn full_standard(&self) -> String {
        let title = match self.flange_type {
            VesselFlangeType::TypeAFlatWeld => "甲型平焊法兰",
            VesselFlangeType::TypeBFlatWeld => "乙型平焊法兰",
            VesselFlangeType::LongWeldNeck => "长颈对焊法兰",
        };
        format!("{} 《{title}》", self.standard)
    }

    /// 公称压力标准标注（表内 `pn_bar == 2` 对应 `PN2.5` / 0.25 MPa）
    #[must_use]
    pub fn pn_label(&self) -> String {
        if self.pn_bar == 2 {
            "PN2.5".to_string()
        } else {
            format!("PN{}", self.pn_bar)
        }
    }

    /// 表 2 原列质量。需明确单侧密封面，表中疑值和缺项返回空。
    #[must_use]
    pub fn mass_kg(&self, facing: &str) -> Option<f64> {
        let column = match facing.trim().to_ascii_uppercase().as_str() {
            "RF" | "FF" => 0,
            "M" => 1,
            "FM" => 2,
            "T" => 3,
            "G" => 4,
            _ => return None,
        };
        self.nominal_masses_kg[column]
    }

    /// 转换为通用法兰几何规格结构
    #[must_use]
    pub fn to_flange_spec(&self) -> FlangeSpec {
        FlangeSpec {
            standard: self.standard.to_string(),
            flange_type: self.flange_type.as_code().to_string(),
            nominal_pressure: self.pn_label(),
            facing: "RF".to_string(),
            outer_diameter: self.flange_od,
            bolt_circle: self.bolt_circle,
            bolt_count: self.bolt_count,
            bolt_hole_dia: self.bolt_hole_dia,
            thickness_c: self.thickness_c,
            total_height_h: Some(self.total_height_h),
        }
    }

    /// 表 1 螺柱规格。
    #[must_use]
    pub fn bolt_spec_label(&self) -> &'static str {
        self.stud_thread
    }

    #[must_use]
    pub fn bolt_diameter_mm(&self) -> f64 {
        f64::from(self.stud_diameter_mm)
    }
}

/// 表 1 附表尺寸。乙型为焊接短节，长颈为与法兰环连成一体的锥颈。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VesselFlangeNeck {
    None,
    WeldedStub {
        wall_mm: u32,
    },
    Integral {
        taper_height_mm: u32,
        end_wall_mm: u32,
        base_wall_mm: u32,
        fillet_radius_mm: u32,
        min_shell_wall_mm: u32,
    },
}

/// 将精确 MPa 等级转换为容器法兰索引。0.25 MPa 沿用历史键 2。
#[must_use]
pub fn vessel_flange_pressure_key(pn_mpa: f64) -> Option<u32> {
    [
        (0.25, 2),
        (0.6, 6),
        (1.0, 10),
        (1.6, 16),
        (2.5, 25),
        (4.0, 40),
        (6.4, 64),
    ]
    .into_iter()
    .find_map(|(level, key)| ((pn_mpa - level).abs() < 1e-8).then_some(key))
}

/// 设备法兰索引键
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VesselFlangeIndexKey {
    pub flange_type: VesselFlangeType,
    pub pn_bar: u32,
    pub dn_mm: u32,
}
