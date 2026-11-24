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
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
    /// 密封面外径 d (mm)
    pub rf_dia_d: f64,
    /// 突面高度 f1 (mm)
    pub rf_height_f1: f64,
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

    /// 按法兰环 + 颈部近似几何扣除螺栓孔计算的理论单重（kg，碳钢 ρ = 7850 kg/m³）
    #[must_use]
    pub fn estimated_mass_kg(&self) -> f64 {
        use std::f64::consts::PI;
        let r_out = self.flange_od * 0.5 / 1000.0;
        let r_in = f64::from(self.dn_mm) * 0.5 / 1000.0;
        let c_m = self.thickness_c / 1000.0;
        let h_m = self.total_height_h / 1000.0;
        let ring_vol = PI * (r_out * r_out - r_in * r_in).max(0.0) * c_m;
        let hole_r = self.bolt_hole_dia * 0.5 / 1000.0;
        let holes_vol = f64::from(self.bolt_count) * PI * hole_r * hole_r * c_m;
        let neck_h = (h_m - c_m).max(0.0);
        let neck_thk = match self.flange_type {
            VesselFlangeType::TypeAFlatWeld => 0.016,
            VesselFlangeType::TypeBFlatWeld => 0.024,
            VesselFlangeType::LongWeldNeck => (self.thickness_c * 0.42 / 1000.0).clamp(0.022, 0.065),
        };
        let neck_r_out = r_in + neck_thk;
        let neck_vol = PI * (neck_r_out * neck_r_out - r_in * r_in).max(0.0) * neck_h;
        let wt = ((ring_vol - holes_vol).max(0.0) + neck_vol) * 7850.0;
        (wt * 10.0).round() / 10.0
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
            total_height_h: self.total_height_h,
        }
    }
}

/// 设备法兰索引键
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VesselFlangeIndexKey {
    pub flange_type: VesselFlangeType,
    pub pn_bar: u32,
    pub dn_mm: u32,
}
