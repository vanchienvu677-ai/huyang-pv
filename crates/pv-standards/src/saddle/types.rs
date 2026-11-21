use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SaddleType {
    /// A 型（120° 包角轻型带垫板，DN1000~2000）
    A,
    /// BI 型（120° 包角重型带垫板，DN300~4000）
    BI,
    /// BII 型（150° 包角重型带垫板，DN1000~4000）
    BII,
}

impl SaddleType {
    pub fn as_str(&self) -> &'static str {
        match self {
            SaddleType::A => "A",
            SaddleType::BI => "BI",
            SaddleType::BII => "BII",
        }
    }
}

/// NB/T 47065.1-2018 鞍座标准规格记录
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaddleStandardRecord {
    pub standard: &'static str,
    pub model_key: &'static str,
    pub saddle_type: SaddleType,
    pub wrap_angle_deg: f64,
    pub dn_mm: u32,
    /// 鞍式支座高度 h（筒体底面至底板底面净高，mm；对应中心标高 = Do/2 + h）
    pub axis_height_h: f64,
    /// 底板轴向宽度 b1 (mm)
    pub base_plate_len_b1: f64,
    /// 底板横向总长 l1 (mm)
    pub base_plate_width_b2: f64,
    /// 腹板厚度 δ2 (mm)
    pub web_thickness_s1: f64,
    /// 底板厚度 δ1 (mm)
    pub base_thickness_s2: f64,
    /// 筋板厚度 δ3 (mm)
    pub rib_thickness_s3: f64,
    /// 地脚螺栓规格 M（2 孔写 M20/M24/M30/M36，4 孔写 4-M36）
    pub bolt_spec: &'static str,
    /// 螺栓孔直径 d (mm)
    pub bolt_hole_dia: f64,
    /// 螺栓孔间距 l2 (mm)
    pub bolt_spacing_b: f64,
    /// 滑动端长圆孔长度 l (mm)
    pub slot_length_l: f64,
    /// 垫板轴向宽度 b4 (mm)
    pub repad_width: f64,
    /// 垫板厚度 δ4 (mm)
    pub repad_thickness: f64,
    /// 允许载荷 Q (kN)
    pub allowable_load_kn: f64,
    /// 鞍式支座带垫板单件参考质量 (kg)
    pub weight_kg: f64,
}

impl SaddleStandardRecord {
    /// 完整标准编号（含年号）与标准名称
    #[must_use]
    pub fn full_standard(&self) -> String {
        format!("{} 《容器支座 第1部分：鞍式支座》", self.standard)
    }
}

/// 鞍座多维哈希索引键
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SaddleIndexKey {
    pub saddle_type: String, // 统一规整化大写，如 "A", "BI", "BII"
    pub wrap_angle_deg: u32, // 120 或 150
    pub dn: u32,             // 300..=4000
}
