use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HeadStandardType {
    /// 2:1 椭圆形封头 (GB/T 25198-2023)
    EHA,
    /// 标准碟形封头 (GB/T 25198-2023)
    THA,
    /// 半球形封头 (GB/T 25198-2023)
    HHA,
    /// 球冠形封头 (GB/T 25198-2023)
    SDH,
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
