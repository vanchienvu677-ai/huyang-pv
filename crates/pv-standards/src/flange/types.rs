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
    pub total_height_h: Option<f64>,
}

#[allow(non_camel_case_types)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FlangeStandard {
    #[default]
    Hgt20592_2009, // 欧标/公制 (PN 体系)
    Hgt20615_2009,  // 美标/英制 (Class 体系)
    Hgt20623A_2009, // 大直径 A 系列 (ASME B16.47 Series A)
    Hgt20623B_2009, // 大直径 B 系列 (ASME B16.47 Series B)
    Gb9124_1_2019,  // 国标 PN 系列 (GB/T 9124.1-2019，DN10~4000)
    Gb9124_2_2019,  // 国标 Class 系列 (GB/T 9124.2-2019)
}

impl FlangeStandard {
    #[must_use]
    pub fn from_standard_name(standard_name: &str, class_series: bool) -> Option<Self> {
        let name = standard_name.trim().to_ascii_uppercase();
        if name.contains("20623A") {
            class_series.then_some(Self::Hgt20623A_2009)
        } else if name.contains("20623B") {
            class_series.then_some(Self::Hgt20623B_2009)
        } else if name.contains("9124.2") {
            class_series.then_some(Self::Gb9124_2_2019)
        } else if name.contains("20615") {
            class_series.then_some(Self::Hgt20615_2009)
        } else if name.contains("9124.1") {
            (!class_series).then_some(Self::Gb9124_1_2019)
        } else if name.contains("20592") {
            (!class_series).then_some(Self::Hgt20592_2009)
        } else if name.contains("3406") {
            Some(if class_series {
                Self::Hgt20615_2009
            } else {
                Self::Hgt20592_2009
            })
        } else if class_series && name.contains("B16.5") {
            Some(Self::Hgt20615_2009)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum FlangeType {
    #[default]
    WeldNeck, // WN 带颈对焊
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

impl FlangeType {
    #[must_use]
    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim().to_ascii_uppercase().as_str() {
            "WN" => Some(Self::WeldNeck),
            "SO" => Some(Self::SlipOn),
            "PL" => Some(Self::PlateWeld),
            "BL" => Some(Self::Blind),
            "IF" => Some(Self::Integral),
            "SW" => Some(Self::SocketWeld),
            "TH" => Some(Self::Threaded),
            "LFSE" => Some(Self::LooseRingWelded),
            "PJ/SE" | "PJ" | "SE" => Some(Self::LooseRingFlat),
            "LWN" => Some(Self::LongWeldNeck),
            _ => None,
        }
    }
}

/// 管法兰全密封面特征尺寸（RF / MFM / TG / RJ）
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FlangeFacingDims {
    /// MFM / TG 密封面过渡外径 d（mm，未提供时回落 RF 外径）
    pub mfmtg_dia_d: Option<f64>,
    /// 凹面/榫面尺寸 W（mm，榫面内径）
    pub w: Option<f64>,
    /// 凸面/榫面尺寸 X（mm，凸台或榫外径）
    pub x: Option<f64>,
    /// 凹面/槽面尺寸 Y（mm，凹槽外径）
    pub y: Option<f64>,
    /// 槽面内径尺寸 Z（mm）
    pub z: Option<f64>,
    /// 凸凹/榫槽凸高 f2（mm）
    pub f2: Option<f64>,
    /// 凹槽深度 f3（mm）
    pub f3: Option<f64>,
    /// RJ 环连接面八角/椭圆环号（如 `"R37"`）
    pub rj_ring_no: Option<String>,
    /// RJ 环槽最小基面外径 dmin / d（mm）
    pub rj_dmin: Option<f64>,
    /// RJ 环槽节径 P（mm）
    pub rj_p: Option<f64>,
    /// RJ 环槽深度 E（mm）
    pub rj_e: Option<f64>,
    /// RJ 环槽宽度 F（mm）
    pub rj_f: Option<f64>,
    /// RJ 环槽底角最大圆弧 Rmax（mm）
    pub rj_rmax: Option<f64>,
}

/// 不同密封面配置对应的标准螺柱/全螺纹螺柱长度（mm）
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FlangeStudLengths {
    /// RF 全螺纹双头螺柱标准长度 LSR（mm）
    pub lsr_mm: Option<f64>,
    /// RF 等长双头螺柱标准长度 LZR（mm）
    pub lzr_mm: Option<f64>,
    /// MFM 凹凸面对应标准螺柱长度 LZM（mm）
    pub lzm_mm: Option<f64>,
    /// TG / RJ 对应标准螺柱长度 LZJ（mm）
    pub lzj_mm: Option<f64>,
}

/// 全量统一法兰数据模型
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct UnifiedFlangeRecord {
    pub standard: FlangeStandard,
    pub flange_type: FlangeType,
    pub pressure_str: String,       // 如 "PN16" 或 "Class 300"
    pub pressure_value: f64,        // 16.0 或 300.0
    pub dn_mm: f64,                 // 公称通径 mm
    pub nps_inch: Option<f64>,      // 美标/大口径公称口径 inch
    pub pipe_od: Option<f64>,       // 钢管外径 A (mm)
    pub pipe_od_b: Option<f64>,     // 钢管外径 B（公制国标管径系列，HG/T 20592 适用）(mm)
    pub flange_od: f64,             // 法兰外径 D (mm)
    pub bolt_circle: f64,           // 螺栓孔中心圆直径 K (mm)
    pub bolt_count: u32,            // 螺栓孔数量 n
    pub bolt_hole_dia: f64,         // 螺栓孔直径 L (mm)
    pub bolt_spec: String,          // 螺栓规格，如 "M16", "M24x2"
    pub flange_thickness: f64,      // 法兰厚度 C (mm)
    pub total_height: Option<f64>,  // 法兰总高 H (mm)
    pub neck_diameter: Option<f64>, // 法兰颈大端直径 (mm)
    pub rf_diameter: Option<f64>,   // 突面密封面外径 d (mm)
    pub rf_height: Option<f64>,     // 突面高度 (mm)
    pub mass_kg: Option<f64>,       // 单件理论质量 (kg)
    /// 法兰内径 A 系列（英制，mm）
    pub bore_a: Option<f64>,
    /// 法兰内径 B 系列（公制/承插内径，mm）
    pub bore_b: Option<f64>,
    /// 颈部/焊环壁厚 S（mm）
    pub neck_wall_s: Option<f64>,
    /// 坡口宽度 b（mm）
    pub bevel_b: Option<f64>,
    /// 法兰颈倒圆弧 R（mm）
    pub neck_radius_r: Option<f64>,
    /// 配对金属缠绕垫片适用内/外径 D2/D3（mm）
    pub spiral_d2: Option<f64>,
    pub spiral_d3: Option<f64>,
    /// MFM / TG / RJ 密封面完整细部尺寸
    pub facing_dims: FlangeFacingDims,
    /// 各密封面下对应的标准螺柱长度（mm）
    pub stud_lengths: FlangeStudLengths,
}

impl UnifiedFlangeRecord {
    pub fn to_flange_spec(&self) -> FlangeSpec {
        FlangeSpec {
            standard: match self.standard {
                FlangeStandard::Hgt20592_2009 => "HG/T 20592-2009".to_string(),
                FlangeStandard::Hgt20615_2009 => "HG/T 20615-2009".to_string(),
                FlangeStandard::Hgt20623A_2009 => "HG/T 20623A-2009".to_string(),
                FlangeStandard::Hgt20623B_2009 => "HG/T 20623B-2009".to_string(),
                FlangeStandard::Gb9124_1_2019 => "GB/T 9124.1-2019".to_string(),
                FlangeStandard::Gb9124_2_2019 => "GB/T 9124.2-2019".to_string(),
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
    pub fn pn_bar(&self) -> f64 {
        self.pressure_value
    }
    pub fn pipe_od_a(&self) -> Option<f64> {
        self.pipe_od
    }
    pub fn pipe_od_b(&self) -> Option<f64> {
        self.pipe_od_b
    }
    pub fn flange_od_d(&self) -> f64 {
        self.flange_od
    }
    pub fn bolt_circle_k(&self) -> f64 {
        self.bolt_circle
    }
    pub fn bolt_count_n(&self) -> u32 {
        self.bolt_count
    }
    pub fn bolt_hole_l(&self) -> f64 {
        self.bolt_hole_dia
    }
    pub fn thickness_c(&self) -> f64 {
        self.flange_thickness
    }
    pub fn total_height_h(&self) -> Option<f64> {
        self.total_height
    }
    pub fn rf_dia_d(&self) -> f64 {
        self.rf_diameter.unwrap_or(0.0)
    }

    /// 优先返回标准法兰有效内径（bore_a -> bore_b -> dn_mm）
    #[must_use]
    pub fn effective_bore(&self) -> Option<f64> {
        self.bore_a.or(self.bore_b)
    }

    /// 按密封面代号（RF/FF/MFM/TG/RJ）直接从 JSON 真源查询对应标准螺柱长度（mm）
    #[must_use]
    pub fn stud_length_for_facing(&self, facing: &str) -> Option<f64> {
        match facing.trim().to_ascii_uppercase().as_str() {
            "MFM" | "FM" | "M" => self
                .stud_lengths
                .lzm_mm
                .or(self.stud_lengths.lzr_mm)
                .or(self.stud_lengths.lsr_mm),
            "TG" | "T" | "G" | "RJ" | "RTJ" => self
                .stud_lengths
                .lzj_mm
                .or(self.stud_lengths.lzr_mm)
                .or(self.stud_lengths.lsr_mm),
            _ => self.stud_lengths.lzr_mm.or(self.stud_lengths.lsr_mm),
        }
    }
}

/// 定点哈希索引键
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FlangeIndexKey {
    pub standard: FlangeStandard,
    pub flange_type: FlangeType,
    pub pressure: PressureDesignation,
    pub dn_fixed: i64, // dn.round() as i64
}

/// 管法兰压力等级的强类型键，隔离 PN 与 Class 数值空间。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PressureDesignation {
    /// PN 等级按 0.01 精度保存，例如 PN2.5 为 `Pn(250)`。
    Pn(i64),
    /// ASME Class 压力等级。
    Class(u32),
}

impl PressureDesignation {
    #[must_use]
    pub fn for_standard(standard: FlangeStandard, value: f64) -> Option<Self> {
        if !value.is_finite() {
            return None;
        }

        match standard {
            FlangeStandard::Hgt20592_2009 | FlangeStandard::Gb9124_1_2019 => {
                Some(Self::Pn((value * 100.0).round() as i64))
            }
            FlangeStandard::Hgt20615_2009
            | FlangeStandard::Hgt20623A_2009
            | FlangeStandard::Hgt20623B_2009
            | FlangeStandard::Gb9124_2_2019 => {
                let rounded = value.round();
                ((value - rounded).abs() <= 1e-6).then_some(Self::Class(rounded.max(0.0) as u32))
            }
        }
    }
}

/// 向后兼容类型别名
pub type FlangeRecord = UnifiedFlangeRecord;
