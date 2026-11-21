use serde::{Deserialize, Serialize};

/// 通用法兰几何摘要（供建模、出图与报价模块解耦使用）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlangeSpec {
    pub standard: String,
    pub flange_type: String,
    pub nominal_pressure: String,
    pub facing: String,
    pub outer_diameter: f64,
    pub bolt_circle: f64,
    pub bolt_count: u32,
    pub bolt_hole_dia: f64,
    pub thickness_c: f64,
    pub total_height_h: f64,
}

#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlangeStandard {
    Hgt20592_2009,   // 欧标/公制 (PN 体系)
    Hgt20615_2009,   // 美标/英制 (Class 体系)
    Hgt20623A_2009,  // 大直径 A 系列 (ASME B16.47 Series A)
    Hgt20623B_2009,  // 大直径 B 系列 (ASME B16.47 Series B)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FlangeType {
    WeldNeck,        // WN 带颈对焊
    SlipOn,          // SO 带颈平焊
    PlateWeld,       // PL 板式平焊
    Blind,           // BL 法兰盖
    Integral,        // IF 整体法兰
    SocketWeld,      // SW 承插焊
    Threaded,        // Th 螺纹法兰
    LooseRingWelded, // LFSE 对焊环松套
    LooseRingFlat,   // PJ/SE 平焊环松套
    LongWeldNeck,    // LWN 长高颈法兰 (HG/T 20615 特有)
}

/// 全量统一法兰数据模型
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnifiedFlangeRecord {
    pub standard: FlangeStandard,
    pub flange_type: FlangeType,
    pub pressure_str: String,       // 如 "PN16" 或 "Class 300"
    pub pressure_value: f64,        // 16.0 或 300.0
    pub dn_mm: f64,                 // 公称通径 mm
    pub nps_inch: Option<f64>,      // 美标/大口径公称口径 inch
    pub pipe_od: f64,               // 钢管外径 A (mm)
    pub pipe_od_b: Option<f64>,     // 钢管外径 B（公制国标管径系列，HG/T 20592 适用）(mm)
    pub flange_od: f64,             // 法兰外径 D (mm)
    pub bolt_circle: f64,           // 螺栓孔中心圆直径 K (mm)
    pub bolt_count: u32,            // 螺栓孔数量 n
    pub bolt_hole_dia: f64,         // 螺栓孔直径 L (mm)
    pub bolt_spec: String,          // 螺栓规格，如 "M16", "M24x2"
    pub flange_thickness: f64,      // 法兰厚度 C (mm)
    pub total_height: f64,          // 法兰总高 H (mm)
    pub neck_diameter: Option<f64>, // 法兰颈大端直径 (mm)
    pub rf_diameter: Option<f64>,   // 突面密封面外径 d (mm)
    pub rf_height: Option<f64>,     // 突面高度 (mm)
    pub mass_kg: Option<f64>,       // 单件理论质量 (kg)
}

impl UnifiedFlangeRecord {
    pub fn to_flange_spec(&self) -> FlangeSpec {
        FlangeSpec {
            standard: match self.standard {
                FlangeStandard::Hgt20592_2009 => "HG/T 20592-2009".to_string(),
                FlangeStandard::Hgt20615_2009 => "HG/T 20615-2009".to_string(),
                FlangeStandard::Hgt20623A_2009 => "HG/T 20623A-2009".to_string(),
                FlangeStandard::Hgt20623B_2009 => "HG/T 20623B-2009".to_string(),
            },
            flange_type: match self.flange_type {
                FlangeType::WeldNeck => "WN".to_string(),
                FlangeType::SlipOn => "SO".to_string(),
                FlangeType::PlateWeld => "PL".to_string(),
                FlangeType::Blind => "BL".to_string(),
                FlangeType::Integral => "IF".to_string(),
                FlangeType::SocketWeld => "SW".to_string(),
                FlangeType::Threaded => "Th".to_string(),
                FlangeType::LooseRingWelded => "LFSE".to_string(),
                FlangeType::LooseRingFlat => "PJ/SE".to_string(),
                FlangeType::LongWeldNeck => "LWN".to_string(),
            },
            nominal_pressure: self.pressure_str.clone(),
            facing: "RF".to_string(),
            outer_diameter: self.flange_od,
            bolt_circle: self.bolt_circle,
            bolt_count: self.bolt_count,
            bolt_hole_dia: self.bolt_hole_dia,
            thickness_c: self.flange_thickness,
            total_height_h: self.total_height,
        }
    }

    // 向后兼容辅助字段访问器
    pub fn pn_bar(&self) -> f64 { self.pressure_value }
    pub fn pipe_od_a(&self) -> f64 { self.pipe_od }
    pub fn pipe_od_b(&self) -> Option<f64> { self.pipe_od_b }
    pub fn flange_od_d(&self) -> f64 { self.flange_od }
    pub fn bolt_circle_k(&self) -> f64 { self.bolt_circle }
    pub fn bolt_count_n(&self) -> u32 { self.bolt_count }
    pub fn bolt_hole_l(&self) -> f64 { self.bolt_hole_dia }
    pub fn thickness_c(&self) -> f64 { self.flange_thickness }
    pub fn total_height_h(&self) -> f64 { self.total_height }
    pub fn rf_dia_d(&self) -> f64 { self.rf_diameter.unwrap_or(0.0) }
}

/// 定点哈希索引键
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FlangeIndexKey {
    pub standard: FlangeStandard,
    pub flange_type: FlangeType,
    pub pressure_fixed: i64, // (pressure * 100.0).round() as i64
    pub dn_fixed: i64,       // dn.round() as i64
}

/// 向后兼容类型别名
pub type FlangeRecord = UnifiedFlangeRecord;
