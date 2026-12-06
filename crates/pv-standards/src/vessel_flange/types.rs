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
            VesselFlangeType::LongWeldNeck => {
                (self.thickness_c * 0.42 / 1000.0).clamp(0.022, 0.065)
            }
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
            total_height_h: Some(self.total_height_h),
        }
    }

    /// 依据螺栓孔直径 L 按 NB/T 47020~47023-2012 推导配对双头螺柱规格（如 `M20` / `M27` / `M36`）
    #[must_use]
    pub fn bolt_spec_label(&self) -> &'static str {
        let d = self.bolt_hole_dia;
        if d <= 18.5 {
            "M16"
        } else if d <= 22.5 {
            "M20"
        } else if d <= 26.5 {
            "M24"
        } else if d <= 30.5 {
            "M27"
        } else if d <= 33.5 {
            "M30"
        } else if d <= 36.5 {
            "M33"
        } else if d <= 40.5 {
            "M36"
        } else if d <= 43.5 {
            "M39"
        } else if d <= 46.5 {
            "M42"
        } else if d <= 49.5 {
            "M45"
        } else if d <= 53.5 {
            "M48"
        } else if d <= 57.5 {
            "M52"
        } else if d <= 63.0 {
            "M56"
        } else {
            "M64"
        }
    }

    /// 推导螺栓名义直径（mm）
    #[must_use]
    pub fn bolt_diameter_mm(&self) -> f64 {
        let digits: String = self
            .bolt_spec_label()
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        digits.parse::<f64>().unwrap_or(24.0)
    }

    /// 依据 NB/T 47020-2012 计算容器法兰全密封面接口尺寸（MFM 凹凸面 / TG 榫槽面，mm）
    /// 返回 `(d1 凹凸凸台/榫外径, d2 凹槽/榫内径, d3 凹面/槽外径, d4 槽内径, f2 凸台/榫高, f3 槽深)`
    #[must_use]
    pub fn mfm_tg_interface_dims(&self) -> (f64, f64, f64, f64, f64, f64) {
        let dn = f64::from(self.dn_mm);
        let d_rf = self.rf_dia_d;
        // 垫片压紧环带宽度按 DN 分级 (NB/T 47020 表2 梯级规律)
        let ring_w = if self.dn_mm <= 600 {
            16.0
        } else if self.dn_mm <= 1200 {
            20.0
        } else if self.dn_mm <= 2000 {
            24.0
        } else {
            28.0
        };
        let f2 = if self.dn_mm <= 800 { 5.0 } else { 6.0 };
        let f3 = f2 - 1.0;
        let tg_outer = (d_rf - 4.0).max(dn + ring_w * 2.0);
        let tg_inner = (tg_outer - ring_w * 2.0).max(dn + 10.0);
        let groove_outer = tg_outer + 2.0;
        let groove_inner = (tg_inner - 2.0).max(dn + 8.0);
        (tg_outer, tg_inner, groove_outer, groove_inner, f2, f3)
    }

    /// 联动 `NB/T 47027-2012` 计算配对等长双头螺柱规格、标准长度与单套理论重
    #[must_use]
    pub fn recommended_stud(
        &self,
        facing: &str,
        gasket_thk_mm: f64,
    ) -> crate::accessories::StudBoltCalcResult {
        let f = facing.trim().to_ascii_uppercase();
        let extra = match f.as_str() {
            "MFM" | "FM" | "M" => 4.0,
            "TG" | "T" | "G" => 6.0,
            _ => 0.0,
        };
        crate::accessories::calc_nbt47027_stud(
            self.bolt_diameter_mm(),
            self.thickness_c,
            gasket_thk_mm,
            extra,
        )
    }
}

/// 设备法兰索引键
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct VesselFlangeIndexKey {
    pub flange_type: VesselFlangeType,
    pub pn_bar: u32,
    pub dn_mm: u32,
}
