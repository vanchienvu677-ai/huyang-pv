use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HeadStandardType {
    /// 2:1 椭圆形封头 (GB/T 25198-2023)
    EHA,
    /// 以外径为基准的 2:1 椭圆形封头 (GB/T 25198-2023)
    EHB,
    /// 标准碟形封头 (GB/T 25198-2023)
    THA,
    /// 以外径为基准的标准碟形封头 (GB/T 25198-2023)
    THB,
    /// 半球形封头 (GB/T 25198-2023)
    HHA,
    /// 球冠形封头 (GB/T 25198-2023)
    SDH,
}

/// GB/T 25198-2023 表 1 中封头型式所采用的直径基准。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HeadDiameterBasis {
    /// 以内径 `Di` 为基准。
    Inner,
    /// 以外径 `Do` 为基准。
    Outer,
}

impl HeadStandardType {
    /// 将标准型式代号解析为强类型键。
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim().to_ascii_uppercase().as_str() {
            "EHA" => Some(Self::EHA),
            "EHB" => Some(Self::EHB),
            "THA" => Some(Self::THA),
            "THB" => Some(Self::THB),
            "HHA" => Some(Self::HHA),
            "SDH" => Some(Self::SDH),
            _ => None,
        }
    }

    /// 标准型式代号。
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::EHA => "EHA",
            Self::EHB => "EHB",
            Self::THA => "THA",
            Self::THB => "THB",
            Self::HHA => "HHA",
            Self::SDH => "SDH",
        }
    }

    /// 表 1 指定的直径基准。HHA 使用半径定义，按内径键管理。
    #[must_use]
    pub const fn diameter_basis(self) -> HeadDiameterBasis {
        match self {
            Self::EHB | Self::THB => HeadDiameterBasis::Outer,
            Self::EHA | Self::THA | Self::HHA | Self::SDH => HeadDiameterBasis::Inner,
        }
    }
}

/// 封头标准规格记录
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeadSpecRecord {
    pub standard: &'static str,
    pub head_type: HeadStandardType,
    pub dn_mm: u32,
    pub inner_diameter_di: f64,
    pub inner_depth_hi: f64,
    pub straight_flange_h: f64,
    pub total_depth_h: f64,
    pub internal_surface_area_m2: f64,
    pub internal_volume_m3: f64,
    pub blank_diameter_d0: f64,
}

impl HeadSpecRecord {
    /// 完整标准编号（含年号）与标准名称
    #[must_use]
    pub fn full_standard(&self) -> String {
        format!("{} 《压力容器封头》", self.standard)
    }

    /// 计算给定壁厚与密度的理论重量 (kg)
    pub fn theoretical_weight_kg(&self, thickness_mm: f64, density_kg_m3: f64) -> f64 {
        self.internal_surface_area_m2 * (thickness_mm / 1000.0) * density_kg_m3
    }
}
