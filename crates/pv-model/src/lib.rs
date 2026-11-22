//! L1 压力容器三维装配点文档模型（Model + Data）
//!
//! 对齐 GHPV V2.1 的 `GHPV Document → 装配点(立/卧/斜) → 主构件链 → 附属件寄生树` 结构，
//! 并融合智能制造报工状态、特种防腐内衬工艺配方及 3D 检查点/批注能力。

pub mod presets;

/// PVStudio 统一版本号（继承自根目录 Cargo.toml）
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// 获取软件规范展示全称，例如 "PVStudio v2.1.0"
#[must_use]
pub fn app_full_title() -> String {
    format!("PVStudio v{VERSION}")
}

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 全局唯一节点标识
pub type NodeId = u64;

/// 工作模式（右上角一键切换）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum WorkMode {
    /// GHPV V2.1 建模设计模式
    #[default]
    Design,
    /// GHPV View 智能车间制造报工看板模式（完工构件变绿）
    Workshop,
}

/// 装配点空间姿态（决定主构件链的延伸方向）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum Orientation {
    /// 立式（沿 +Z 竖直向上生长）
    Vertical,
    /// 卧式（沿 +X 水平向右生长）
    Horizontal,
    /// 任意倾角（倾斜冷凝器 / 沉降罐）
    Tilted {
        /// 方位偏角（度）
        yaw_deg: f64,
        /// 仰角（度）
        pitch_deg: f64,
    },
}

impl Orientation {
    /// 中文标签（1:1 对齐 GHPV 树节点 `装配点1(X:0 Y:0 Z:0 卧)`）
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Vertical => "立".to_string(),
            Self::Horizontal => "卧".to_string(),
            Self::Tilted { pitch_deg, .. } => format!("斜{pitch_deg:.1}°"),
        }
    }
}

/// 构件外观（1:1 对齐 GHPV 属性栏的 RGBA 0..255 + 显隐）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PartVisual {
    /// 红通道 (0..255)
    pub r: u8,
    /// 绿通道 (0..255)
    pub g: u8,
    /// 蓝通道 (0..255)
    pub b: u8,
    /// 不透明度 Alpha (0..255，壳体设为 110~150 可透视内部管束)
    pub alpha: u8,
    /// 是否显示
    pub visible: bool,
}

impl PartVisual {
    /// 构造不透明颜色
    #[must_use]
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self {
            r,
            g,
            b,
            alpha: 255,
            visible: true,
        }
    }

    /// 构造带透明度的颜色
    #[must_use]
    pub const fn rgba(r: u8, g: u8, b: u8, alpha: u8) -> Self {
        Self {
            r,
            g,
            b,
            alpha,
            visible: true,
        }
    }

    /// 转换为归一化 RGBA 浮点数组
    #[must_use]
    pub fn to_f32_rgba(&self) -> [f32; 4] {
        [
            f32::from(self.r) / 255.0,
            f32::from(self.g) / 255.0,
            f32::from(self.b) / 255.0,
            f32::from(self.alpha) / 255.0,
        ]
    }
}

impl Default for PartVisual {
    fn default() -> Self {
        Self::rgb(96, 165, 220)
    }
}

/// 制造报工状态（对齐 GHPV View 智能车间制造模式）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum MfgStage {
    /// 未开工
    #[default]
    NotStarted,
    /// 已下料
    Blanked,
    /// 卷圆/组对中
    Formed,
    /// 焊接完成
    Welded,
    /// 探伤/热处理合格
    Inspected,
    /// 完工入库（3D 模型变翠绿色）
    Completed,
}

impl MfgStage {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NotStarted => "未开工",
            Self::Blanked => "已下料",
            Self::Formed => "卷圆组对",
            Self::Welded => "焊接完成",
            Self::Inspected => "探伤合格",
            Self::Completed => "完工（变绿）",
        }
    }

    /// 全部阶段列表
    pub const ALL: [Self; 6] = [
        Self::NotStarted,
        Self::Blanked,
        Self::Formed,
        Self::Welded,
        Self::Inspected,
        Self::Completed,
    ];
}

/// 构件制造报工元数据
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub struct MfgStatus {
    /// 当前工序阶段
    pub stage: MfgStage,
    /// 班组/责任人
    pub operator: String,
    /// 炉批号/检验单号
    pub heat_no: String,
    /// 报工备注
    pub remark: String,
}

/// 湖阳工业 8 大特种防腐内衬类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum LiningKind {
    /// 无内衬
    #[default]
    None,
    /// 衬四氟（PTFE 板衬 / 紧衬）
    Ptfe,
    /// 衬可熔性聚四氟乙烯（PFA）
    Pfa,
    /// 衬氟化乙丙烯（FEP）
    Fep,
    /// 滚衬聚烯烃（PO）
    Po,
    /// 衬 PP / PE
    PpPe,
    /// 单/双层天然硬胶 / 软胶
    Rubber,
    /// 衬丁基橡胶
    ButylRubber,
    /// 玻璃鳞片胶泥（红线：严禁开通过气孔、免负压试验）
    GlassFlake,
}

impl LiningKind {
    /// 中文说明
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "无内衬",
            Self::Ptfe => "衬四氟 (PTFE)",
            Self::Pfa => "衬 PFA",
            Self::Fep => "衬 FEP",
            Self::Po => "滚衬 PO",
            Self::PpPe => "衬 PP/PE",
            Self::Rubber => "衬天然橡胶",
            Self::ButylRubber => "衬丁基橡胶",
            Self::GlassFlake => "玻璃鳞片胶泥",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 9] = [
        Self::None,
        Self::Ptfe,
        Self::Pfa,
        Self::Fep,
        Self::Po,
        Self::PpPe,
        Self::Rubber,
        Self::ButylRubber,
        Self::GlassFlake,
    ];

    /// 衬里密度（kg/m³）
    #[must_use]
    pub const fn density_kg_m3(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Ptfe | Self::Pfa | Self::Fep => 2160.0,
            Self::Po | Self::PpPe => 940.0,
            Self::Rubber | Self::ButylRubber => 1250.0,
            Self::GlassFlake => 1600.0,
        }
    }

    /// 默认参考单价（元/m²，用于实时联动估价）
    #[must_use]
    pub const fn default_price_cny_m2(self) -> f64 {
        match self {
            Self::None => 0.0,
            Self::Ptfe => 420.0,
            Self::Pfa => 850.0,
            Self::Fep => 680.0,
            Self::Po => 135.0,
            Self::PpPe => 160.0,
            Self::Rubber => 240.0,
            Self::ButylRubber => 320.0,
            Self::GlassFlake => 195.0,
        }
    }
}

/// 湖阳特种防腐内衬配方配置
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct LiningSpec {
    /// 内衬类型
    pub kind: LiningKind,
    /// 内衬厚度（mm）
    pub thickness_mm: f64,
    /// 电火花检测电压（kV）
    pub spark_test_kv: f64,
    /// 是否开设通气检漏孔（玻璃鳞片强制 false）
    pub vent_hole: bool,
    /// 螺栓是否因翻边衬里自动加长
    pub extend_bolts: bool,
}

impl Default for LiningSpec {
    fn default() -> Self {
        Self {
            kind: LiningKind::None,
            thickness_mm: 0.0,
            spark_test_kv: 0.0,
            vent_hole: false,
            extend_bolts: false,
        }
    }
}

/// 设备主材预设（借鉴 VCAD `mainmt`：先设定主壳体/接管/锻件/紧固件/垫片/支座默认材质，后续所有新建弹窗自动继承）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct MaterialPreset {
    /// 主壳体、封头、锥壳、膨胀节默认钢板材质
    pub shell_plate: String,
    /// 工艺接管、排净口无缝钢管默认材质
    pub nozzle_pipe: String,
    /// 设备法兰、管法兰、固定管板默认锻件材质
    pub flange_forging: String,
    /// 法兰双头螺柱/紧固件默认材质
    pub fastener_bolt: String,
    /// 法兰密封垫片默认材质
    pub gasket: String,
    /// 鞍座、支腿、耳座、支承座、梯子平台等非受压结构钢默认材质
    pub support_steel: String,
    /// 塔内件、防冲板、视镜、液位计、安全阀等附件默认材质
    pub internal_part: String,
}

impl Default for MaterialPreset {
    fn default() -> Self {
        Self::carbon_steel_q345r()
    }
}

impl MaterialPreset {
    /// 碳钢/低合金常规体系（Q345R 主壳体 + 20# 接管 + 16MnII 锻件 + Q235B 支座）
    #[must_use]
    pub fn carbon_steel_q345r() -> Self {
        Self {
            shell_plate: "Q345R".to_string(),
            nozzle_pipe: "20#".to_string(),
            flange_forging: "16MnII".to_string(),
            fastener_bolt: "35CrMoA".to_string(),
            gasket: "金属缠绕垫".to_string(),
            support_steel: "Q235B".to_string(),
            internal_part: "S30408".to_string(),
        }
    }

    /// 304 奥氏体不锈钢体系（S30408 全不锈钢承压件）
    #[must_use]
    pub fn stainless_s30408() -> Self {
        Self {
            shell_plate: "S30408".to_string(),
            nozzle_pipe: "S30408".to_string(),
            flange_forging: "S30408".to_string(),
            fastener_bolt: "S30408".to_string(),
            gasket: "PTFE包覆垫".to_string(),
            support_steel: "Q235B".to_string(),
            internal_part: "S30408".to_string(),
        }
    }

    /// 316L 耐蚀不锈钢体系（S31603 全耐蚀承压件）
    #[must_use]
    pub fn stainless_s31603() -> Self {
        Self {
            shell_plate: "S31603".to_string(),
            nozzle_pipe: "S31603".to_string(),
            flange_forging: "S31603".to_string(),
            fastener_bolt: "35CrMoA".to_string(),
            gasket: "PTFE包覆垫".to_string(),
            support_steel: "Q235B".to_string(),
            internal_part: "S31603".to_string(),
        }
    }

    /// 低温容器体系（16MnDR -40℃）
    #[must_use]
    pub fn low_temp_16mndr() -> Self {
        Self {
            shell_plate: "16MnDR".to_string(),
            nozzle_pipe: "16MnDG".to_string(),
            flange_forging: "16MnDIII".to_string(),
            fastener_bolt: "35CrMoA".to_string(),
            gasket: "柔性石墨复合垫".to_string(),
            support_steel: "Q345D".to_string(),
            internal_part: "S30408".to_string(),
        }
    }

    /// 不锈钢复合板体系（Q345R+S31603）
    #[must_use]
    pub fn clad_q345r_s31603() -> Self {
        Self {
            shell_plate: "Q345R+S31603".to_string(),
            nozzle_pipe: "S31603".to_string(),
            flange_forging: "16MnII+S31603".to_string(),
            fastener_bolt: "35CrMoA".to_string(),
            gasket: "PTFE包覆垫".to_string(),
            support_steel: "Q235B".to_string(),
            internal_part: "S31603".to_string(),
        }
    }
}

/// 工程设计总参数（1:1 对齐 GHPV View 右侧 `工程参数` 表）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProjectMeta {
    /// 设备位号（如 `3E-128`、`V-1101`）
    pub equipment_tag: String,
    /// 设备名称
    pub equipment_name: String,
    /// 建设单位 / 客户
    pub client: String,
    /// 设计单位
    pub company_name: String,
    /// 设计规范（如 `GB/T 150`）
    pub design_code: String,
    /// 设计寿命（年）
    pub design_life_years: u32,
    /// 设备类型（如 `GB卧式容器`、`GB固定管板换热器`）
    pub equipment_type: String,
    /// 壳程/主腔设计压力（MPa）
    pub design_pressure_a_mpa: f64,
    /// 管程/夹套设计压力（MPa）
    pub design_pressure_b_mpa: f64,
    /// 壳程/主腔设计温度（℃）
    pub design_temp_a_c: f64,
    /// 管程/夹套设计温度（℃）
    pub design_temp_b_c: f64,
    /// 壳程腐蚀裕量（mm）
    pub corr_allow_a_mm: f64,
    /// 管程腐蚀裕量（mm）
    pub corr_allow_b_mm: f64,
    /// 介质密度（kg/m³）
    pub fluid_density_kg_m3: f64,
    /// 介质名称
    pub medium: String,
    /// 焊缝系数
    pub weld_joint_efficiency: f64,
    /// 设备主材预设（新建主构件/接管/法兰/支座时自动向下继承）
    #[serde(default)]
    pub material_preset: MaterialPreset,
    /// 自定义扩展属性键值对
    pub extra_params: BTreeMap<String, String>,
}

impl Default for ProjectMeta {
    fn default() -> Self {
        Self {
            equipment_tag: "V-101".to_string(),
            equipment_name: "压力容器".to_string(),
            client: String::new(),
            company_name: String::new(),
            design_code: "GB/T 150.1~150.4-2024 《压力容器》".to_string(),
            design_life_years: 20,
            equipment_type: "GB立式容器".to_string(),
            design_pressure_a_mpa: 0.6,
            design_pressure_b_mpa: 0.0,
            design_temp_a_c: 100.0,
            design_temp_b_c: 0.0,
            corr_allow_a_mm: 2.0,
            corr_allow_b_mm: 0.0,
            fluid_density_kg_m3: 1000.0,
            medium: "水/工艺介质".to_string(),
            weld_joint_efficiency: 0.85,
            material_preset: MaterialPreset::default(),
            extra_params: BTreeMap::new(),
        }
    }
}

/// 主构件类型（1:1 覆盖 GHPV V2.1 `主构件` Ribbon 与球罐/换热器核心主件）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum MainComponentKind {
    /// 圆筒体
    Cylinder {
        /// 内径 Di（mm）
        inner_diameter_mm: f64,
        /// 名义壁厚 δn（mm）
        thickness_mm: f64,
        /// 筒节长度 L（mm）
        length_mm: f64,
    },
    /// 2:1 标准椭圆封头（GB/T 25198-2023）
    EllipticalHead {
        /// 封头内径 Di（mm）
        inner_diameter_mm: f64,
        /// 名义厚度 δn（mm）
        thickness_mm: f64,
        /// 投料厚度（mm）
        blank_thickness_mm: f64,
        /// 最小成形厚度（mm）
        min_formed_thickness_mm: f64,
        /// 直边高度 h（mm）
        straight_flange_mm: f64,
        /// 是否翻转朝向（左/下封头为 true，右/上封头为 false）
        flipped: bool,
        /// 封头标准号
        standard: String,
    },
    /// 锥壳（变径段）
    Cone {
        /// 起始端内径 D1（mm）
        d1_mm: f64,
        /// 终止端内径 D2（mm）
        d2_mm: f64,
        /// 名义壁厚 δn（mm）
        thickness_mm: f64,
        /// 轴向长度 L（mm）
        length_mm: f64,
    },
    /// 设备法兰（含螺栓孔圈与颈部）
    EquipmentFlange {
        /// 公称内径 Di（mm）
        inner_diameter_mm: f64,
        /// 法兰外径 Do（mm）
        outer_diameter_mm: f64,
        /// 法兰总高 H（mm）
        height_mm: f64,
        /// 螺栓数
        bolt_count: u32,
        /// 密封面类型（RF / MFM / TG / RJ）
        facing: String,
        /// 公称压力（MPa）
        pn_mpa: f64,
    },
    /// 垫片（对齐 GHPV 树 `垫片1 / 垫片2`）
    Gasket {
        /// 内径（mm）
        inner_diameter_mm: f64,
        /// 外径（mm）
        outer_diameter_mm: f64,
        /// 厚度（mm）
        thickness_mm: f64,
    },
    /// 固定/浮头管板（对齐 GHPV 树 `固定管板1 / 2`）
    Tubesheet {
        /// 管板外径（mm）
        outer_diameter_mm: f64,
        /// 管板厚度（mm）
        thickness_mm: f64,
        /// 换热管外径（mm）
        tube_od_mm: f64,
        /// 管心距（mm）
        tube_pitch_mm: f64,
        /// 钻孔数量
        hole_count: u32,
    },
    /// 球形储罐球壳（瓜瓣分带示意，对应 V2.1 球罐页签）
    SphereShell {
        /// 球壳内径 Di（mm）
        inner_diameter_mm: f64,
        /// 球壳名义壁厚（mm）
        thickness_mm: f64,
        /// 瓜瓣分带数
        petal_bands: u32,
    },
    /// 平盖封头
    FlatCover {
        /// 外径（mm）
        outer_diameter_mm: f64,
        /// 厚度（mm）
        thickness_mm: f64,
    },
    /// 塔器裙座
    Skirt {
        /// 顶部直径（mm）
        top_diameter_mm: f64,
        /// 底部直径（mm）
        bottom_diameter_mm: f64,
        /// 壁厚（mm）
        thickness_mm: f64,
        /// 高度（mm）
        height_mm: f64,
        /// 下封头是否套入裙座顶部搭接焊（切线位于裙座顶部标高 EL=height_mm）
        #[serde(default)]
        overlap_bottom_head: bool,
        /// 基础环外径（mm，0 表示不单独建基础环）
        #[serde(default)]
        base_ring_od_mm: f64,
        /// 基础环厚度（mm）
        #[serde(default)]
        base_ring_thickness_mm: f64,
        /// 地脚螺栓数量（0 表示未配置）
        #[serde(default)]
        anchor_bolt_count: u32,
        /// 地脚螺栓规格（如 "M48" / "M36"）
        #[serde(default)]
        anchor_bolt_size: String,
        /// 地脚螺栓孔中心圆直径 BCD（mm）
        #[serde(default)]
        anchor_bolt_circle_mm: f64,
    },
    /// 立式常压储罐底板（GB 50341 中幅板 + 边缘弓形板）
    TankBottom {
        /// 罐底外径（mm）
        diameter_mm: f64,
        /// 中幅板厚度（mm）
        plate_thickness_mm: f64,
        /// 边缘板厚度（mm）
        annular_ring_thickness_mm: f64,
        /// 罐底坡度（如 0.015）
        slope_ratio: f64,
    },
    /// 立式常压储罐顶盖（GB 50341 自支撑拱顶 / 锥顶）
    TankRoof {
        /// 罐顶内径（mm）
        diameter_mm: f64,
        /// 顶板名义厚度（mm）
        thickness_mm: f64,
        /// 罐顶型式（拱顶 / 锥顶）
        roof_kind: TankRoofKind,
        /// 拱高或锥高（mm）
        rise_height_mm: f64,
    },
    /// 球形 / 碟形 / 球冠形封头（GB/T 25198-2023）
    SphericalDishedHead {
        /// 封头型式（半球 / 碟形 / 球冠）
        #[serde(default)]
        head_kind: SphericalHeadKind,
        /// 封头内径 Di（mm）
        inner_diameter_mm: f64,
        /// 名义壁厚 δn（mm）
        thickness_mm: f64,
        /// 球面内半径 Ri（mm，半球=Di/2，碟形常用 0.9*Di，球冠常用 Di）
        crown_radius_mm: f64,
        /// 过渡转角内半径 r（mm，碟形常用 0.1*Di~0.15*Di，半球/球冠为 0）
        knuckle_radius_mm: f64,
        /// 直边高度 h（mm）
        straight_flange_mm: f64,
        /// 是否翻转朝向（左/下封头为 true，右/上封头为 false）
        flipped: bool,
        /// 封头标准号
        standard: String,
    },
    /// 金属波纹管膨胀节（GB/T 16749-2018）
    ExpansionJoint {
        /// 公称内径 Di（mm）
        inner_diameter_mm: f64,
        /// 接管名义壁厚 δn（mm）
        thickness_mm: f64,
        /// 膨胀节总长 L（mm）
        length_mm: f64,
        /// 波纹波数
        wave_count: u32,
        /// 波高（mm）
        wave_height_mm: f64,
        /// 波距（mm）
        wave_pitch_mm: f64,
        /// 波纹管层数
        #[serde(default = "default_expansion_ply_count")]
        ply_count: u32,
        /// 执行标准
        standard: String,
    },
}

const fn default_expansion_ply_count() -> u32 {
    1
}

/// 球形/碟形/球冠形封头型式（GB/T 25198）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum SphericalHeadKind {
    /// 半球形封头（HHA）
    #[default]
    Hemispherical,
    /// 碟形封头（THA，标准球面半径 Ri=0.9Di，转角 r=0.1Di）
    Torispherical,
    /// 球冠形封头（SDH，无折边球面）
    SphericalCap,
}

impl SphericalHeadKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Hemispherical => "半球形封头",
            Self::Torispherical => "碟形封头",
            Self::SphericalCap => "球冠形封头",
        }
    }

    /// GB/T 25198 代号
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Hemispherical => "HHA",
            Self::Torispherical => "THA",
            Self::SphericalCap => "SDH",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 3] = [Self::Hemispherical, Self::Torispherical, Self::SphericalCap];
}

/// 计算球形/碟形/球冠形封头的曲面净高（不含直边，mm）
#[must_use]
pub fn spherical_head_dome_height_mm(
    head_kind: SphericalHeadKind,
    di: f64,
    crown_r: f64,
    knuckle_r: f64,
) -> f64 {
    let half_d = (di * 0.5).max(1.0);
    match head_kind {
        SphericalHeadKind::Hemispherical => half_d,
        SphericalHeadKind::Torispherical => {
            let ri = crown_r.max(di * 0.8);
            let r = knuckle_r.clamp(di * 0.06, half_d * 0.8);
            let dx = (half_d - r).max(0.0);
            let span = (ri - r).max(dx + 1.0);
            (ri - (span * span - dx * dx).max(0.0).sqrt()).max(di * 0.16)
        }
        SphericalHeadKind::SphericalCap => {
            let ri = crown_r.max(half_d + 1.0);
            (ri - (ri * ri - half_d * half_d).max(0.0).sqrt()).max(di * 0.12)
        }
    }
}

/// 立式常压储罐顶盖形式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum TankRoofKind {
    /// 自支撑球冠拱顶
    #[default]
    Dome,
    /// 自支撑锥顶
    Cone,
}

impl TankRoofKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dome => "拱顶",
            Self::Cone => "锥顶",
        }
    }
}

impl MainComponentKind {
    /// 中文元件类型名
    #[must_use]
    pub const fn type_label(&self) -> &'static str {
        match self {
            Self::Cylinder { .. } => "筒体",
            Self::EllipticalHead { .. } => "椭圆封头",
            Self::Cone { .. } => "锥壳",
            Self::EquipmentFlange { .. } => "设备法兰",
            Self::Gasket { .. } => "垫片",
            Self::Tubesheet { .. } => "固定管板",
            Self::SphereShell { .. } => "球壳板",
            Self::FlatCover { .. } => "平盖",
            Self::Skirt { .. } => "裙座",
            Self::TankBottom { .. } => "储罐罐底",
            Self::TankRoof { roof_kind: TankRoofKind::Dome, .. } => "储罐拱顶",
            Self::TankRoof { roof_kind: TankRoofKind::Cone, .. } => "储罐锥顶",
            Self::SphericalDishedHead { head_kind, .. } => head_kind.label(),
            Self::ExpansionJoint { .. } => "波纹膨胀节",
        }
    }

    /// 规格描述文本（1:1 对齐 GHPV 属性栏最后一行 `规格描述`）
    #[must_use]
    pub fn spec_description(&self) -> String {
        match self {
            Self::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            } => format!("DN{inner_diameter_mm:.0}×{thickness_mm:.0} L={length_mm:.0}"),
            Self::EllipticalHead {
                inner_diameter_mm,
                thickness_mm,
                min_formed_thickness_mm,
                ..
            } => format!(
                "EHA{inner_diameter_mm:.0}×{thickness_mm:.0}({min_formed_thickness_mm:.1})"
            ),
            Self::Cone {
                d1_mm,
                d2_mm,
                thickness_mm,
                length_mm,
            } => format!("CON{d1_mm:.0}/{d2_mm:.0}×{thickness_mm:.0} L={length_mm:.0}"),
            Self::EquipmentFlange {
                inner_diameter_mm,
                pn_mpa,
                facing,
                ..
            } => format!("DN{inner_diameter_mm:.0} PN{pn_mpa:.1} {facing}"),
            Self::Gasket {
                inner_diameter_mm,
                outer_diameter_mm,
                thickness_mm,
            } => format!("Φ{outer_diameter_mm:.0}/Φ{inner_diameter_mm:.0}×{thickness_mm:.1}"),
            Self::Tubesheet {
                outer_diameter_mm,
                thickness_mm,
                hole_count,
                ..
            } => format!("Φ{outer_diameter_mm:.0}×{thickness_mm:.0} ({hole_count}孔)"),
            Self::SphereShell {
                inner_diameter_mm,
                thickness_mm,
                petal_bands,
            } => format!("球罐 Φ{inner_diameter_mm:.0}×{thickness_mm:.0} ({petal_bands}带)"),
            Self::FlatCover {
                outer_diameter_mm,
                thickness_mm,
            } => format!("平盖 Φ{outer_diameter_mm:.0}×{thickness_mm:.0}"),
            Self::Skirt {
                top_diameter_mm,
                thickness_mm,
                height_mm,
                anchor_bolt_count,
                anchor_bolt_size,
                ..
            } => {
                if *anchor_bolt_count > 0 && !anchor_bolt_size.is_empty() {
                    format!(
                        "裙座 DN{top_diameter_mm:.0}×{thickness_mm:.0} H={height_mm:.0} ({anchor_bolt_count}-{anchor_bolt_size})"
                    )
                } else {
                    format!("裙座 DN{top_diameter_mm:.0}×{thickness_mm:.0} H={height_mm:.0}")
                }
            }
            Self::TankBottom {
                diameter_mm,
                plate_thickness_mm,
                annular_ring_thickness_mm,
                ..
            } => format!("罐底 Φ{diameter_mm:.0} 中幅{plate_thickness_mm:.0}/边缘{annular_ring_thickness_mm:.0}"),
            Self::TankRoof {
                diameter_mm,
                thickness_mm,
                roof_kind,
                rise_height_mm,
            } => format!("{} Φ{diameter_mm:.0}×{thickness_mm:.0} 高{rise_height_mm:.0}", roof_kind.label()),
            Self::SphericalDishedHead {
                head_kind,
                inner_diameter_mm,
                thickness_mm,
                crown_radius_mm,
                ..
            } => format!(
                "{}{inner_diameter_mm:.0}×{thickness_mm:.0} Ri={crown_radius_mm:.0}",
                head_kind.code()
            ),
            Self::ExpansionJoint {
                inner_diameter_mm,
                length_mm,
                wave_count,
                wave_height_mm,
                ply_count,
                ..
            } => format!(
                "膨胀节 DN{inner_diameter_mm:.0} {wave_count}波×{ply_count}层 H={wave_height_mm:.0} L={length_mm:.0}"
            ),
        }
    }

    /// 沿主轴所占长度（决定下一件主构件自动顺接位置）
    #[must_use]
    pub fn axial_advance_mm(&self) -> f64 {
        match self {
            Self::Cylinder { length_mm, .. }
            | Self::Cone { length_mm, .. }
            | Self::ExpansionJoint { length_mm, .. } => *length_mm,
            Self::EllipticalHead {
                inner_diameter_mm,
                straight_flange_mm,
                ..
            } => inner_diameter_mm * 0.25 + straight_flange_mm,
            Self::SphericalDishedHead {
                head_kind,
                inner_diameter_mm,
                crown_radius_mm,
                knuckle_radius_mm,
                straight_flange_mm,
                ..
            } => {
                spherical_head_dome_height_mm(
                    *head_kind,
                    *inner_diameter_mm,
                    *crown_radius_mm,
                    *knuckle_radius_mm,
                ) + *straight_flange_mm
            }
            Self::EquipmentFlange { height_mm, .. } | Self::Skirt { height_mm, .. } => *height_mm,
            Self::Gasket { thickness_mm, .. }
            | Self::Tubesheet { thickness_mm, .. }
            | Self::FlatCover { thickness_mm, .. } => *thickness_mm,
            Self::TankBottom { plate_thickness_mm, .. } => *plate_thickness_mm,
            Self::TankRoof { rise_height_mm, .. } => *rise_height_mm,
            Self::SphereShell {
                inner_diameter_mm, ..
            } => *inner_diameter_mm,
        }
    }

    /// 末端匹配内径（新增主构件时自动继承前件直径）
    #[must_use]
    pub fn end_diameter_mm(&self) -> f64 {
        match self {
            Self::Cylinder {
                inner_diameter_mm, ..
            }
            | Self::EllipticalHead {
                inner_diameter_mm, ..
            }
            | Self::SphericalDishedHead {
                inner_diameter_mm, ..
            }
            | Self::ExpansionJoint {
                inner_diameter_mm, ..
            }
            | Self::EquipmentFlange {
                inner_diameter_mm, ..
            }
            | Self::Gasket {
                inner_diameter_mm, ..
            }
            | Self::SphereShell {
                inner_diameter_mm, ..
            } => *inner_diameter_mm,
            Self::Cone { d2_mm, .. } => *d2_mm,
            Self::Tubesheet {
                outer_diameter_mm, ..
            }
            | Self::FlatCover {
                outer_diameter_mm, ..
            } => *outer_diameter_mm,
            Self::Skirt {
                top_diameter_mm, ..
            } => *top_diameter_mm,
            Self::TankBottom { diameter_mm, .. } | Self::TankRoof { diameter_mm, .. } => {
                *diameter_mm
            }
        }
    }

    /// 获取主要圆柱/封头内径（mm，用于改径全链自动联动判断）
    #[must_use]
    pub const fn primary_inner_diameter_mm(&self) -> Option<f64> {
        match self {
            Self::Cylinder {
                inner_diameter_mm, ..
            }
            | Self::EllipticalHead {
                inner_diameter_mm, ..
            }
            | Self::SphericalDishedHead {
                inner_diameter_mm, ..
            }
            | Self::EquipmentFlange {
                inner_diameter_mm, ..
            }
            | Self::Gasket {
                inner_diameter_mm, ..
            }
            | Self::SphereShell {
                inner_diameter_mm, ..
            }
            | Self::ExpansionJoint {
                inner_diameter_mm, ..
            } => Some(*inner_diameter_mm),
            Self::Skirt {
                top_diameter_mm, ..
            } => Some(*top_diameter_mm),
            _ => None,
        }
    }

    /// 是否为支持朝向翻转的封头构件（椭圆封头 / 球形 / 碟形 / 球冠形封头）
    #[must_use]
    pub const fn is_flippable_head(&self) -> bool {
        matches!(
            self,
            Self::EllipticalHead { .. } | Self::SphericalDishedHead { .. }
        )
    }

    /// 生成朝向翻转后的新主构件参数（非可翻转封头返回 `None`）
    #[must_use]
    pub fn with_flipped_head(&self) -> Option<Self> {
        let mut cloned = self.clone();
        match &mut cloned {
            Self::EllipticalHead { flipped, .. }
            | Self::SphericalDishedHead { flipped, .. } => {
                *flipped = !*flipped;
                Some(cloned)
            }
            _ => None,
        }
    }

    /// 若当前主构件的衔接内径与 `old_di` 一致（误差 `< 1.0mm`），返回联动更新为 `new_di` 的新类型
    #[must_use]
    pub fn with_linked_diameter(&self, old_di: f64, new_di: f64) -> Option<Self> {
        let diff = new_di - old_di;
        if diff.abs() <= 1e-3 || new_di <= 0.0 {
            return None;
        }
        let matches_old = |d: f64| (d - old_di).abs() < 1.0;
        let mut cloned = self.clone();
        let updated = match &mut cloned {
            Self::Cylinder {
                inner_diameter_mm, ..
            }
            | Self::EllipticalHead {
                inner_diameter_mm, ..
            }
            | Self::SphereShell {
                inner_diameter_mm, ..
            }
            | Self::ExpansionJoint {
                inner_diameter_mm, ..
            } if matches_old(*inner_diameter_mm) => {
                *inner_diameter_mm = new_di;
                true
            }
            Self::SphericalDishedHead {
                inner_diameter_mm,
                crown_radius_mm,
                knuckle_radius_mm,
                ..
            } if matches_old(*inner_diameter_mm) => {
                let ratio = new_di / (*inner_diameter_mm).max(1.0);
                *inner_diameter_mm = new_di;
                *crown_radius_mm *= ratio;
                *knuckle_radius_mm *= ratio;
                true
            }
            Self::EquipmentFlange {
                inner_diameter_mm,
                outer_diameter_mm,
                ..
            } if matches_old(*inner_diameter_mm) => {
                *inner_diameter_mm = new_di;
                *outer_diameter_mm = (*outer_diameter_mm + diff).max(new_di + 40.0);
                true
            }
            Self::Gasket {
                inner_diameter_mm,
                outer_diameter_mm,
                ..
            } if matches_old(*inner_diameter_mm) => {
                *inner_diameter_mm = new_di;
                *outer_diameter_mm = (*outer_diameter_mm + diff).max(new_di + 20.0);
                true
            }
            Self::Skirt {
                top_diameter_mm,
                bottom_diameter_mm,
                base_ring_od_mm,
                anchor_bolt_circle_mm,
                ..
            } if matches_old(*top_diameter_mm) => {
                *top_diameter_mm = new_di;
                *bottom_diameter_mm = (*bottom_diameter_mm + diff).max(new_di);
                if *base_ring_od_mm > 0.0 {
                    *base_ring_od_mm = (*base_ring_od_mm + diff).max(new_di + 80.0);
                }
                if *anchor_bolt_circle_mm > 0.0 {
                    *anchor_bolt_circle_mm = (*anchor_bolt_circle_mm + diff).max(new_di + 40.0);
                }
                true
            }
            Self::Cone { d1_mm, d2_mm, .. } => {
                let mut changed = false;
                if matches_old(*d1_mm) {
                    *d1_mm = new_di;
                    changed = true;
                }
                if matches_old(*d2_mm) {
                    *d2_mm = new_di;
                    changed = true;
                }
                changed
            }
            _ => false,
        };
        if updated { Some(cloned) } else { None }
    }
}

const fn default_flange_standard_str() -> &'static str {
    "HG/T 20592-2009"
}

fn default_flange_standard() -> String {
    default_flange_standard_str().to_string()
}

fn default_flange_type() -> String {
    "WN".to_string()
}

fn default_flange_facing() -> String {
    "RF".to_string()
}

/// 工艺接管配对管法兰选型与复合附件规格（HG/T 20592 / 20615 / 20623，持久化至 .pvdoc 并驱动 3D / 2D 管口表与 BOM）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleFlangeSpec {
    /// 管法兰标准代号（如 `HG/T 20592-2009` / `HG/T 20615-2009` / `HG/T 20623A-2009` / `HG/T 20623B-2009`）
    #[serde(default = "default_flange_standard")]
    pub standard: String,
    /// 法兰结构型式代号（如 `WN` / `SO` / `PL` / `BL` / `IF` / `SW` / `Th` / `LWN`）
    #[serde(default = "default_flange_type")]
    pub flange_type: String,
    /// 密封面代号（如 `RF` / `MFM` / `TG` / `RJ` / `FF`）
    #[serde(default = "default_flange_facing")]
    pub facing: String,
    /// Class 美标压力等级（HG/T 20615 / 20623 时有效，如 `Some(150)` / `Some(300)`；PN 系列为 `None`）
    #[serde(default)]
    pub class_rating: Option<u32>,
    /// 法兰独立锻件材料（为空时沿用接管材质，如 `16MnIII` / `S30408`）
    #[serde(default)]
    pub flange_material: String,
    /// 补强圈独立板材材料（为空时沿用接管/壳体材质，如 `Q345R`）
    #[serde(default)]
    pub repad_material: String,
    /// 接管伸入壳体内腔长度 L2（mm，0 表示与内壁平齐）
    #[serde(default)]
    pub internal_projection_mm: f64,
    /// 接管切向偏心距 E（mm，0 表示径向对中）
    #[serde(default)]
    pub eccentricity_mm: f64,
    /// 是否配对法兰盖（盲板 BL）
    #[serde(default)]
    pub has_blind_flange: bool,
    /// 是否配对 90° 弯头（GB/T 12459-2017）
    #[serde(default)]
    pub has_elbow: bool,
}

impl Default for NozzleFlangeSpec {
    fn default() -> Self {
        Self {
            standard: default_flange_standard(),
            flange_type: default_flange_type(),
            facing: default_flange_facing(),
            class_rating: None,
            flange_material: String::new(),
            repad_material: String::new(),
            internal_projection_mm: 0.0,
            eccentricity_mm: 0.0,
            has_blind_flange: false,
            has_elbow: false,
        }
    }
}

impl NozzleFlangeSpec {
    /// 是否为 Class 美标系列管法兰（HG/T 20615 / 20623）
    #[must_use]
    pub fn is_class_series(&self) -> bool {
        self.standard.contains("20615") || self.standard.contains("20623")
    }

    /// 实际生效的管法兰材料（未单独指定时回落至接管材料）
    #[must_use]
    pub fn effective_flange_material<'a>(&'a self, fallback: &'a str) -> &'a str {
        let m = self.flange_material.trim();
        if m.is_empty() { fallback } else { m }
    }

    /// 实际生效的补强圈材料（未单独指定时回落至接管/壳体材料）
    #[must_use]
    pub fn effective_repad_material<'a>(&'a self, fallback: &'a str) -> &'a str {
        let m = self.repad_material.trim();
        if m.is_empty() { fallback } else { m }
    }

    /// 2D 管口表用精简标准 + 型式标签（如 `HG/T20592 WN` / `HG/T20615 WN`）
    #[must_use]
    pub fn short_standard_label(&self) -> String {
        let short_std = if self.standard.contains("20623A") {
            "HG/T20623A"
        } else if self.standard.contains("20623B") {
            "HG/T20623B"
        } else if self.standard.contains("20615") {
            "HG/T20615"
        } else {
            "HG/T20592"
        };
        let ft = if self.flange_type.trim().is_empty() {
            "WN"
        } else {
            self.flange_type.trim()
        };
        format!("{short_std} {ft}")
    }

    /// 技术要求 / BOM 用完整国家/行业标准引用（含年号与标准全称）
    #[must_use]
    pub fn full_standard_citation(&self) -> &'static str {
        if self.standard.contains("20623") {
            "HG/T 20623-2009 《大直径钢制管法兰（Class系列）》"
        } else if self.standard.contains("20615") {
            "HG/T 20615-2009 《钢制管法兰（Class系列）》"
        } else {
            "HG/T 20592-2009 《钢制管法兰（PN系列）》"
        }
    }

    /// 压力等级展示文本（Class 系列显示 `CL150`，PN 系列显示 `1.6`）
    #[must_use]
    pub fn pressure_display(&self, pn_mpa: f64) -> String {
        if self.is_class_series()
            && let Some(cl) = self.class_rating
        {
            return format!("CL{cl}");
        }
        if pn_mpa > 0.0 {
            format!("{pn_mpa:.1}")
        } else {
            "常压".to_string()
        }
    }
}

/// 附属件类型（寄生于父主构件上，父动子随）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub enum AttachmentKind {
    /// 工艺接管 / 人孔（带法兰盘、补强圈与 3D 位号标注）
    Nozzle {
        /// 公称直径 DN（mm）
        dn_mm: f64,
        /// 接管外伸高度（mm，从壳体中心轴算起）
        projection_mm: f64,
        /// 接管壁厚（mm）
        wall_thickness_mm: f64,
        /// 轴向偏移（mm，距父主构件起点）
        axial_offset_mm: f64,
        /// 周向方位角（度，0°=正上方/+Z或+Y，顺时针）
        angle_deg: f64,
        /// 是否带补强圈
        has_repad: bool,
        /// 公称压力（MPa）
        pn_mpa: f64,
        /// 是否为人孔
        is_manhole: bool,
        /// 管法兰选型规格（标准/型式/密封面/Class等级，旧版 .pvdoc 自动回退 HG/T 20592-2009 WN RF）
        #[serde(default)]
        flange_spec: NozzleFlangeSpec,
    },
    /// 卧式容器鞍座（双腹板/底板/筋板/垫板）
    Saddle {
        /// 轴向位置（mm，距父主构件起点）
        axial_offset_mm: f64,
        /// 鞍座中心高（mm，容器中心到地脚底板）
        center_height_mm: f64,
        /// 包角（度，常用 120°）
        wrap_angle_deg: f64,
        /// 鞍座宽度（mm）
        width_mm: f64,
    },
    /// 立式耳座（成组均布）
    SupportLug {
        /// 轴向安装高度（mm）
        axial_offset_mm: f64,
        /// 耳座数量（通常 2 / 4）
        count: u32,
        /// 起始方位角（度）
        start_angle_deg: f64,
        /// 是否采用长圆孔（防附塔换热器热膨胀卡死）
        slotted_hole: bool,
    },
    /// 换热器管束阵列（支持固定管板 / U 形管，GPU Instancing 极速渲染与独立抽芯）
    TubeBundle {
        /// 管束类型（固定管板 / U 形管）
        #[serde(default)]
        bundle_kind: TubeBundleKind,
        /// 布管排列形式（30°正三角 / 60°转角三角 / 90°正方 / 45°转角正方）
        #[serde(default)]
        layout_pattern: TubeLayoutPattern,
        /// 换热管外径（mm，如 19 / 25）
        tube_od_mm: f64,
        /// 管心距（mm，如 25 / 32）
        pitch_mm: f64,
        /// 直管段长度（mm）
        length_mm: f64,
        /// 布管限定圆直径（mm）
        outer_limit_dia_mm: f64,
        /// 折流板数量
        baffle_count: u32,
        /// 弓形折流板缺口率（默认 0.25，GB/T 151 常用 0.20~0.35）
        #[serde(default = "default_baffle_cut_ratio")]
        baffle_cut_ratio: f64,
        /// 拉杆数量（默认 6）
        #[serde(default = "default_tie_rod_count")]
        tie_rod_count: u32,
        /// 拉杆直径（mm，默认 12.0）
        #[serde(default = "default_tie_rod_dia_mm")]
        tie_rod_dia_mm: f64,
        /// 管程分程隔板槽道数（0=单管程，1=双管程，2=四管程）
        #[serde(default)]
        pass_partition_lanes: u32,
        /// U 形管最小弯曲半径（mm，GB/T 151-2014 要求 >= 2 * d_o）
        #[serde(default)]
        u_bend_min_radius_mm: f64,
        /// 轴向起点偏移（mm）
        axial_start_mm: f64,
        /// 中心圆禁布直径（mm，0.0 表示不启用中心圆禁布）
        #[serde(default)]
        center_exclude_dia_mm: f64,
        /// 手动删除的换热管孔位索引（对应基础网格顺序，U 形管成对联动）
        #[serde(default)]
        disabled_tube_indices: Vec<usize>,
        /// 手动转为拉杆的孔位索引（非空时 3D 实体直接按指定孔位生成拉杆与定距管）
        #[serde(default)]
        tie_rod_tube_indices: Vec<usize>,
    },
    /// 球罐赤道支柱组
    SphereColumns {
        /// 支柱数量
        count: u32,
        /// 支柱外径（mm）
        column_od_mm: f64,
        /// 支柱底端距球心高度（mm）
        drop_height_mm: f64,
    },
    /// 外加强圈
    StiffeningRing {
        /// 轴向位置（mm）
        axial_offset_mm: f64,
        /// 圈高（mm）
        height_mm: f64,
        /// 圈厚（mm）
        thickness_mm: f64,
    },
    /// 塔器/卧式操作平台（HG/T 21543，含格栅走道、1050mm 护栏与支耳托架）
    Platform {
        /// 平台标高（mm，距父主构件起点）
        elevation_mm: f64,
        /// 起始方位角（度）
        start_angle_deg: f64,
        /// 平台包角（度，如 120°/180°/360°）
        sweep_angle_deg: f64,
        /// 走道净宽（mm，常用 900）
        width_mm: f64,
        /// 护栏高度（mm，常用 1050）
        guardrail_height_mm: f64,
        /// 是否为卧式容器顶部平台
        #[serde(default)]
        is_horizontal_vessel: bool,
    },
    /// 直梯 / 储罐螺旋盘梯（GB 4053.1 / HG/T 21543）
    Ladder {
        /// 起始标高（mm）
        start_elevation_mm: f64,
        /// 终止标高（mm）
        end_elevation_mm: f64,
        /// 安装方位角（度）
        angle_deg: f64,
        /// 梯宽（mm，直梯常用 450，盘梯常用 750）
        width_mm: f64,
        /// 是否为储罐外沿螺旋盘梯
        #[serde(default)]
        is_spiral: bool,
        /// 是否带安全护笼（直梯高 > 3000mm 强制）
        #[serde(default)]
        has_safety_cage: bool,
    },
    /// 球罐/容器外壁预焊件组（保温钉、平台支耳、吊耳等成组沿纬圈布置）
    PreWeldClip {
        /// 沿周向均布数量
        count: u32,
        /// 布置纬度角（度，赤道为 0°，正值偏上、负值偏下）
        latitude_deg: f64,
        /// 预焊件板宽（mm）
        clip_width_mm: f64,
        /// 预焊件板高（mm）
        clip_height_mm: f64,
    },
    /// 立式容器 A/C 型支腿（NB/T 47065.2，高惠 4.3g）
    SupportLeg {
        /// 支腿型式（A型角钢/钢管支腿 / C型槽钢重型支腿）
        #[serde(default)]
        leg_type: LegType,
        /// 支腿数量（常用 3 / 4）
        count: u32,
        /// 支腿总高度（mm，底板到安装基准）
        leg_height_mm: f64,
        /// 型材规格尺寸（钢管外径或槽钢高度 mm，如 114 / 140 / 168）
        section_size_mm: f64,
        /// 轴向安装位置（mm）
        axial_offset_mm: f64,
        /// 起始方位角（度）
        start_angle_deg: f64,
        /// 是否带补强垫板
        #[serde(default = "default_true")]
        has_repad: bool,
    },
    /// 吊耳 / 轴耳 / 顶板吊耳（HG/T 21574，高惠 4.3i / 4.4c-d）
    LiftingLug {
        /// 吊耳型式（板式侧吊耳 / 轴耳 / 塔顶吊耳）
        #[serde(default)]
        lug_kind: LiftingLugKind,
        /// 数量（通常 2 / 4）
        count: u32,
        /// 额定起重量（t）
        rated_load_ton: f64,
        /// 轴向安装位置（mm）
        axial_offset_mm: f64,
        /// 起始方位角（度）
        start_angle_deg: f64,
        /// 外伸长度（mm）
        projection_mm: f64,
    },
    /// 视镜（圆形带颈 / 长圆形液位视镜，HG/T 21619~21620）
    SightGlass {
        /// 视镜型式
        #[serde(default)]
        glass_kind: SightGlassKind,
        /// 公称通径 DN（mm，如 80 / 100 / 150）
        dn_mm: f64,
        /// 长圆形视窗有效长度（mm，圆形为 0）
        slot_length_mm: f64,
        /// 外伸高度（mm，从容器中心轴算起）
        projection_mm: f64,
        /// 轴向偏移（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
        /// 公称压力（MPa）
        pn_mpa: f64,
    },
    /// 塔盘 / 填料层 / 丝网除沫器（高惠 4.4e-g）
    TowerInternal {
        /// 塔内件类型
        #[serde(default)]
        internal_kind: TowerInternalKind,
        /// 起始标高（mm，距父主构件起点）
        axial_start_mm: f64,
        /// 层数或段数
        layer_count: u32,
        /// 板间距或分段间距（mm）
        tray_spacing_mm: f64,
        /// 单层厚度或填料床层高度（mm）
        layer_thickness_mm: f64,
        /// 塔内件外径（mm）
        diameter_mm: f64,
    },
    /// 铭牌座与静电接地极（TSG 21-2016 强制标配）
    NameplateAndGround {
        /// 轴向安装位置（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
        /// 保温层厚度（mm，决定铭牌支架外伸高度）
        insulation_thickness_mm: f64,
        /// 是否成套配静电接地极（M10 铜/不锈钢接地端子）
        #[serde(default = "default_true")]
        has_ground_lug: bool,
    },
    /// 磁翻板 / 玻璃板液位计（HG/T 21584-2016）
    LevelGauge {
        /// 上下引出管公称直径 DN（mm，常用 20 / 25）
        dn_mm: f64,
        /// 上下管口中心距 L（mm，常用 800 / 1200 / 1500）
        center_distance_mm: f64,
        /// 外伸距离（mm，从容器中心轴算起）
        projection_mm: f64,
        /// 下管口轴向标高（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
        /// 公称压力（MPa）
        pn_mpa: f64,
        /// true=磁翻板液位计，false=玻璃板液位计
        #[serde(default = "default_true")]
        is_magnetic: bool,
    },
    /// 手孔 / 回转盖快开手孔（HG/T 21514~21535）
    Handhole {
        /// 公称通径 DN（mm，常用 150 / 200 / 250）
        dn_mm: f64,
        /// 外伸高度（mm，从容器中心轴算起）
        projection_mm: f64,
        /// 轴向偏移（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
        /// 公称压力（MPa）
        pn_mpa: f64,
        /// 是否为回转盖快开结构
        #[serde(default = "default_true")]
        is_quick_open: bool,
    },
    /// 保温支承圈 / 保温钉组（HG/T 20583-2020）
    InsulationSupportRing {
        /// 首圈轴向起始位置（mm）
        axial_start_mm: f64,
        /// 支承圈数量
        ring_count: u32,
        /// 圈间距（mm，常用 2500~3000）
        ring_spacing_mm: f64,
        /// 支承圈外伸宽度（mm，常用 60~100）
        ring_width_mm: f64,
        /// 支承圈厚度（mm，常用 6~8）
        ring_thickness_mm: f64,
    },
    /// 塔器防风振螺旋破风板 / 三头螺旋抗风板（NB/T 47041）
    HelicalStrake {
        /// 螺旋起始轴向偏移（mm，相对所属筒节底端，可为负值以向下跨筒节）
        axial_start_mm: f64,
        /// 螺旋覆罩总高度（mm）
        height_mm: f64,
        /// 螺距（mm，单圈上升高度）
        pitch_mm: f64,
        /// 螺旋头数（常用 3 条，沿圆周 120° 均布）
        starts: u32,
        /// 破风板外伸宽度（mm，如 160）
        width_mm: f64,
        /// 破风板厚度（mm，如 10）
        thickness_mm: f64,
        /// 起始方位角（度）
        start_angle_deg: f64,
    },
    /// 入口防冲板 / 破涡器 / 液体分布管（GB/T 151 / HG/T 20583）
    InternalBaffleOrPipe {
        /// 内部防冲/导流件型式
        #[serde(default)]
        baffle_kind: InternalBaffleKind,
        /// 轴向安装位置（mm）
        axial_offset_mm: f64,
        /// 对应接管方位角（度）
        angle_deg: f64,
        /// 特征尺寸（防冲板边长/破涡器通径/分布管长，mm）
        size_mm: f64,
        /// 板厚或管壁厚（mm）
        thickness_mm: f64,
    },
    /// 支承式支座（NB/T 47065.4-2018，补齐 .1/.2/.3/.4 支座全族）
    BracketSupport {
        /// 支座数量（常用 3 / 4）
        count: u32,
        /// 支座高度（mm，底板到安装基准）
        support_height_mm: f64,
        /// 底板宽度（mm，常用 200~320）
        base_width_mm: f64,
        /// 轴向安装基准（mm）
        axial_offset_mm: f64,
        /// 起始方位角（度）
        start_angle_deg: f64,
        /// 是否带弧形补强垫板
        #[serde(default = "default_true")]
        has_repad: bool,
    },
    /// 安全阀 / 爆破片超压泄放装置（TSG 21-2016 / GB/T 12243 / GB/T 567）
    SafetyReliefDevice {
        /// 泄放装置型式
        #[serde(default)]
        device_kind: SafetyReliefKind,
        /// 进口公称通径 DN（mm，常用 25 / 50 / 80）
        dn_mm: f64,
        /// 整定压力 / 爆破压力（MPa）
        set_pressure_mpa: f64,
        /// 外伸高度（mm，从容器中心轴算起）
        projection_mm: f64,
        /// 轴向偏移（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
    },
    /// 整体夹套 / 外半管螺旋盘管 / 蜂窝夹套（NB/T 47003.1 / HG/T 20583）
    ExternalJacketOrCoil {
        /// 夹套/盘管型式
        #[serde(default)]
        jacket_kind: JacketKind,
        /// 起始轴向位置（mm）
        axial_start_mm: f64,
        /// 夹套/盘管覆盖总长（mm）
        jacket_length_mm: f64,
        /// 夹套间隙或半管公称直径（mm，如 50 / 80 / 100）
        gap_or_pipe_dn_mm: f64,
        /// 夹套或半管壁厚（mm）
        wall_thickness_mm: f64,
        /// 半管螺旋螺距（mm，整体夹套可忽略）
        coil_pitch_mm: f64,
    },
    /// 顶置搅拌器总成（机架 + 搅拌轴 + 多层桨叶，HG/T 20569-2013）
    AgitatorAssembly {
        /// 搅拌轴直径（mm，常用 50 / 65 / 80）
        shaft_diameter_mm: f64,
        /// 搅拌轴插入深度（mm）
        shaft_length_mm: f64,
        /// 桨叶外径（mm）
        impeller_diameter_mm: f64,
        /// 桨叶层数（1~4）
        impeller_stages: u32,
        /// 驱动电机功率（kW）
        motor_power_kw: f64,
        /// 安装法兰轴向位置（mm）
        axial_mount_mm: f64,
    },
    /// 呼吸阀 + 阻火器组件（SY/T 0511 / GB/T 13347-2010）
    BreatherAndArrestor {
        /// 公称通径 DN（mm，常用 100 / 150 / 200）
        dn_mm: f64,
        /// 外伸高度（mm，从容器中心轴算起）
        projection_mm: f64,
        /// 轴向偏移（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度）
        angle_deg: f64,
        /// 是否成套配阻火器
        #[serde(default = "default_true")]
        has_flame_arrestor: bool,
    },
    /// 牺牲阳极防腐块组（GB/T 4948-2002 / SY/T 0019）
    CathodicAnode {
        /// 阳极块总数
        count: u32,
        /// 单块阳极长度（mm，常用 500）
        anode_length_mm: f64,
        /// 单块阳极净重（kg，常用 12 / 16 / 22）
        unit_weight_kg: f64,
        /// 起始轴向位置（mm）
        axial_start_mm: f64,
        /// 轴向布设间距（mm）
        axial_spacing_mm: f64,
    },
    /// 排净口 / 放空口 / 虹吸取样口组件（HG/T 20583-2020）
    DrainAndVentSet {
        /// 公称通径 DN（mm，常用 25 / 40 / 50）
        dn_mm: f64,
        /// 外伸高度（mm，从容器中心轴算起）
        projection_mm: f64,
        /// 轴向偏移（mm）
        axial_offset_mm: f64,
        /// 周向方位角（度，底部排净常用 180°）
        angle_deg: f64,
        /// 公称压力（MPa）
        pn_mpa: f64,
        /// 是否带 90° 排净弯管 / 虹吸管
        #[serde(default = "default_true")]
        has_siphon_or_elbow: bool,
    },
}

const fn default_true() -> bool {
    true
}

/// 支腿结构型式（NB/T 47065.2）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum LegType {
    /// A 型支腿（钢管/角钢轻中型支腿）
    #[default]
    TypeA,
    /// C 型支腿（槽钢/工字钢重型支腿，带垫板）
    TypeC,
}

impl LegType {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::TypeA => "A型支腿",
            Self::TypeC => "C型支腿",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 2] = [Self::TypeA, Self::TypeC];
}

/// 吊耳 / 轴耳型式（HG/T 21574）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum LiftingLugKind {
    /// 板式侧吊耳（SP/TP）
    #[default]
    PlateSide,
    /// 轴式吊耳 / 吊轴（AX）
    TrunnionShaft,
    /// 塔顶板式吊耳
    TopPlate,
    /// 尾部翻转吊耳（TL，用于大型塔器吊装立起）
    TailLug,
}

impl LiftingLugKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::PlateSide => "板式侧吊耳",
            Self::TrunnionShaft => "轴耳(吊轴)",
            Self::TopPlate => "顶板吊耳",
            Self::TailLug => "尾吊耳(翻转)",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 4] = [
        Self::PlateSide,
        Self::TrunnionShaft,
        Self::TopPlate,
        Self::TailLug,
    ];
}

/// 视镜型式（HG/T 21619~21620）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum SightGlassKind {
    /// 圆形带颈视镜
    #[default]
    Circular,
    /// 长圆形视镜
    Oblong,
}

impl SightGlassKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Circular => "圆形视镜",
            Self::Oblong => "长圆形视镜",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 2] = [Self::Circular, Self::Oblong];
}

/// 塔内件类型
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum TowerInternalKind {
    /// 筛板 / 浮阀塔盘
    #[default]
    SieveTray,
    /// 规整 / 散堆填料层
    StructuredPacking,
    /// 丝网除沫器（HG/T 21618）
    MeshDemister,
}

impl TowerInternalKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SieveTray => "塔盘",
            Self::StructuredPacking => "填料层",
            Self::MeshDemister => "丝网除沫器",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 3] = [Self::SieveTray, Self::StructuredPacking, Self::MeshDemister];
}

/// 容器内部防冲 / 破涡 / 分布件型式（GB/T 151 / HG/T 20583）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum InternalBaffleKind {
    /// 入口防冲板（弧形/平板防冲挡板）
    #[default]
    ImpingementPlate,
    /// 出口防涡器 / 破涡十字板
    VortexBreaker,
    /// 内部多孔液体分布管
    DistributorPipe,
}

impl InternalBaffleKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ImpingementPlate => "入口防冲板",
            Self::VortexBreaker => "出口破涡器",
            Self::DistributorPipe => "液体分布管",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 3] = [
        Self::ImpingementPlate,
        Self::VortexBreaker,
        Self::DistributorPipe,
    ];
}

/// 安全泄放装置型式（TSG 21-2016 / GB/T 12243 / GB/T 567）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum SafetyReliefKind {
    /// 弹簧全启式安全阀
    #[default]
    SafetyValve,
    /// 爆破片装置
    RuptureDisc,
    /// 爆破片 + 安全阀串联组合
    ValveAndDisc,
}

impl SafetyReliefKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SafetyValve => "安全阀",
            Self::RuptureDisc => "爆破片装置",
            Self::ValveAndDisc => "安全阀+爆破片",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 3] = [Self::SafetyValve, Self::RuptureDisc, Self::ValveAndDisc];
}

/// 容器外夹套 / 盘管型式（NB/T 47003.1 / HG/T 20583）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum JacketKind {
    /// 整体圆筒夹套
    #[default]
    OverallJacket,
    /// 外半管螺旋盘管
    HalfPipeCoil,
    /// 蜂窝/弥勒板夹套
    DimpleJacket,
}

impl JacketKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OverallJacket => "整体夹套",
            Self::HalfPipeCoil => "外半管盘管",
            Self::DimpleJacket => "蜂窝夹套",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 3] = [Self::OverallJacket, Self::HalfPipeCoil, Self::DimpleJacket];
}

const fn default_baffle_cut_ratio() -> f64 {
    0.25
}

const fn default_tie_rod_count() -> u32 {
    6
}

const fn default_tie_rod_dia_mm() -> f64 {
    12.0
}

/// 换热器管束结构形式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum TubeBundleKind {
    /// 固定管板式直管管束
    #[default]
    FixedTubesheet,
    /// U 形管式可抽芯管束（含 180° 弯管段与中心分程槽道）
    UTube,
}

impl TubeBundleKind {
    /// 中文标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FixedTubesheet => "固定管板管束",
            Self::UTube => "U形管管束",
        }
    }
}

/// GB/T 151 换热管布管排列形式
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum TubeLayoutPattern {
    /// 30° 正三角形排列（紧凑，换热面积最大）
    #[default]
    Triangular30,
    /// 60° 转角正三角形排列
    RotatedTriangular60,
    /// 90° 正方形排列（便于机械清洗管间结垢）
    Square90,
    /// 45° 转角正方形排列
    RotatedSquare45,
}

impl TubeLayoutPattern {
    /// 中文标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Triangular30 => "30°正三角",
            Self::RotatedTriangular60 => "60°转角三角",
            Self::Square90 => "90°正方形",
            Self::RotatedSquare45 => "45°转角正方",
        }
    }
}

impl AttachmentKind {
    /// 中文类型名称
    #[must_use]
    pub fn type_label(&self) -> &'static str {
        match self {
            Self::Nozzle { is_manhole: true, .. } => "法兰人孔",
            Self::Nozzle {
                is_manhole: false,
                pn_mpa,
                ..
            } if *pn_mpa <= 0.0 => "无焊法兰套管",
            Self::Nozzle {
                is_manhole: false, ..
            } => "接管法兰",
            Self::Saddle { .. } => "鞍座",
            Self::SupportLug { .. } => "耳座",
            Self::TubeBundle {
                bundle_kind: TubeBundleKind::UTube,
                ..
            } => "U形管管束",
            Self::TubeBundle { .. } => "换热管束",
            Self::SphereColumns { .. } => "球罐支柱",
            Self::StiffeningRing { .. } => "加强圈",
            Self::Platform { is_horizontal_vessel: true, .. } => "卧式平台",
            Self::Platform { is_horizontal_vessel: false, .. } => "塔器平台",
            Self::Ladder { is_spiral: true, .. } => "螺旋盘梯",
            Self::Ladder { is_spiral: false, .. } => "直梯",
            Self::PreWeldClip { .. } => "预焊件组",
            Self::SupportLeg { leg_type, .. } => leg_type.label(),
            Self::LiftingLug { lug_kind, .. } => lug_kind.label(),
            Self::SightGlass { glass_kind, .. } => glass_kind.label(),
            Self::TowerInternal { internal_kind, .. } => internal_kind.label(),
            Self::NameplateAndGround { .. } => "铭牌座/接地极",
            Self::LevelGauge { is_magnetic: true, .. } => "磁翻板液位计",
            Self::LevelGauge { is_magnetic: false, .. } => "玻璃板液位计",
            Self::Handhole { is_quick_open: true, .. } => "快开手孔",
            Self::Handhole { is_quick_open: false, .. } => "法兰手孔",
            Self::InsulationSupportRing { .. } => "保温支承圈",
            Self::HelicalStrake { .. } => "螺旋破风板",
            Self::InternalBaffleOrPipe { baffle_kind, .. } => baffle_kind.label(),
            Self::BracketSupport { .. } => "支承式支座",
            Self::SafetyReliefDevice { device_kind, .. } => device_kind.label(),
            Self::ExternalJacketOrCoil { jacket_kind, .. } => jacket_kind.label(),
            Self::AgitatorAssembly { .. } => "顶置搅拌器",
            Self::BreatherAndArrestor { has_flame_arrestor: true, .. } => "呼吸阀+阻火器",
            Self::BreatherAndArrestor { has_flame_arrestor: false, .. } => "呼吸阀",
            Self::CathodicAnode { .. } => "牺牲阳极块组",
            Self::DrainAndVentSet { has_siphon_or_elbow: true, .. } => "排净弯管口",
            Self::DrainAndVentSet { has_siphon_or_elbow: false, .. } => "排净/放空口",
        }
    }

    /// 规格描述
    #[must_use]
    pub fn spec_description(&self) -> String {
        match self {
            Self::Nozzle {
                dn_mm,
                pn_mpa,
                angle_deg,
                flange_spec,
                ..
            } => {
                let mut base = if *pn_mpa <= 0.0 && !flange_spec.is_class_series() {
                    format!("DN{dn_mm:.0} 无焊法兰 @{angle_deg:.0}°")
                } else if flange_spec.is_class_series() {
                    let cl = flange_spec.class_rating.unwrap_or(150);
                    format!(
                        "DN{dn_mm:.0} CL{cl} {} {} @{angle_deg:.0}°",
                        flange_spec.flange_type, flange_spec.facing
                    )
                } else {
                    format!(
                        "DN{dn_mm:.0} PN{pn_mpa:.1} {} {} @{angle_deg:.0}°",
                        flange_spec.flange_type, flange_spec.facing
                    )
                };
                if !flange_spec.flange_material.trim().is_empty() {
                    base.push_str(&format!(" [法兰:{}]", flange_spec.flange_material.trim()));
                }
                if flange_spec.internal_projection_mm > 1.0 {
                    base.push_str(&format!(" 内伸L2={:.0}", flange_spec.internal_projection_mm));
                }
                if flange_spec.eccentricity_mm.abs() > 1.0 {
                    base.push_str(&format!(" 偏心E={:.0}", flange_spec.eccentricity_mm));
                }
                if flange_spec.has_blind_flange {
                    base.push_str(" +BL");
                }
                if flange_spec.has_elbow {
                    base.push_str(" +90°弯头");
                }
                base
            }
            Self::Saddle {
                center_height_mm,
                wrap_angle_deg,
                ..
            } => format!("NB/T 47065.1-2018 H={center_height_mm:.0} {wrap_angle_deg:.0}°"),
            Self::SupportLug {
                count,
                slotted_hole,
                ..
            } => format!(
                "耳座 ×{count} ({})",
                if *slotted_hole { "长圆孔防热胀" } else { "标准圆孔" }
            ),
            Self::TubeBundle {
                bundle_kind,
                layout_pattern,
                tube_od_mm,
                pitch_mm,
                length_mm,
                baffle_count,
                tie_rod_count,
                ..
            } => format!(
                "{}({}) Φ{tube_od_mm:.0}×L{length_mm:.0} P={pitch_mm:.0} {baffle_count}折流板 {tie_rod_count}拉杆",
                bundle_kind.label(),
                layout_pattern.label()
            ),
            Self::SphereColumns {
                count,
                column_od_mm,
                ..
            } => format!("赤道支柱 Φ{column_od_mm:.0} ×{count}"),
            Self::StiffeningRing {
                height_mm,
                thickness_mm,
                ..
            } => format!("加强圈 {height_mm:.0}×{thickness_mm:.0}"),
            Self::Platform {
                elevation_mm,
                sweep_angle_deg,
                width_mm,
                ..
            } => format!("HG/T 21543-2018 EL+{elevation_mm:.0} 宽{width_mm:.0} {sweep_angle_deg:.0}°"),
            Self::Ladder {
                start_elevation_mm,
                end_elevation_mm,
                is_spiral,
                has_safety_cage,
                ..
            } => format!(
                "{} EL{start_elevation_mm:.0}~{end_elevation_mm:.0}{}",
                if *is_spiral { "盘梯" } else { "直梯" },
                if *has_safety_cage { "(带护笼)" } else { "" }
            ),
            Self::PreWeldClip {
                count,
                latitude_deg,
                clip_width_mm,
                clip_height_mm,
            } => format!(
                "预焊件 {clip_width_mm:.0}×{clip_height_mm:.0} ×{count} @{latitude_deg:+.0}°"
            ),
            Self::SupportLeg {
                leg_type,
                count,
                leg_height_mm,
                section_size_mm,
                ..
            } => format!(
                "{} ×{count} 规格{section_size_mm:.0} H={leg_height_mm:.0}",
                leg_type.label()
            ),
            Self::LiftingLug {
                lug_kind,
                count,
                rated_load_ton,
                ..
            } => format!("{} ×{count} Q={rated_load_ton:.1}t", lug_kind.label()),
            Self::SightGlass {
                glass_kind,
                dn_mm,
                slot_length_mm,
                pn_mpa,
                angle_deg,
                ..
            } => {
                if *glass_kind == SightGlassKind::Oblong && *slot_length_mm > 0.0 {
                    format!("长圆视镜 DN{dn_mm:.0}×L{slot_length_mm:.0} PN{pn_mpa:.1} @{angle_deg:.0}°")
                } else {
                    format!("圆形视镜 DN{dn_mm:.0} PN{pn_mpa:.1} @{angle_deg:.0}°")
                }
            }
            Self::TowerInternal {
                internal_kind,
                layer_count,
                tray_spacing_mm,
                layer_thickness_mm,
                diameter_mm,
                ..
            } => format!(
                "{} Φ{diameter_mm:.0} ×{layer_count}层 间距{tray_spacing_mm:.0} 厚{layer_thickness_mm:.0}",
                internal_kind.label()
            ),
            Self::NameplateAndGround {
                insulation_thickness_mm,
                has_ground_lug,
                angle_deg,
                ..
            } => format!(
                "TSG 21 铭牌座(保温{insulation_thickness_mm:.0}mm){} @{angle_deg:.0}°",
                if *has_ground_lug { "+接地极" } else { "" }
            ),
            Self::LevelGauge {
                dn_mm,
                center_distance_mm,
                pn_mpa,
                angle_deg,
                is_magnetic,
                ..
            } => format!(
                "{} DN{dn_mm:.0} L={center_distance_mm:.0} PN{pn_mpa:.1} @{angle_deg:.0}°",
                if *is_magnetic { "磁翻板液位计" } else { "玻璃板液位计" }
            ),
            Self::Handhole {
                dn_mm,
                pn_mpa,
                angle_deg,
                is_quick_open,
                ..
            } => format!(
                "{} DN{dn_mm:.0} PN{pn_mpa:.1} @{angle_deg:.0}°",
                if *is_quick_open { "回转盖快开手孔" } else { "法兰手孔" }
            ),
            Self::InsulationSupportRing {
                ring_count,
                ring_spacing_mm,
                ring_width_mm,
                ring_thickness_mm,
                ..
            } => format!(
                "保温支承圈 {ring_width_mm:.0}×{ring_thickness_mm:.0} ×{ring_count}圈 间距{ring_spacing_mm:.0}"
            ),
            Self::HelicalStrake {
                height_mm,
                pitch_mm,
                starts,
                width_mm,
                thickness_mm,
                ..
            } => format!(
                "{starts}头螺旋破风板 {width_mm:.0}×{thickness_mm:.0} H={height_mm:.0} 螺距{pitch_mm:.0}"
            ),
            Self::InternalBaffleOrPipe {
                baffle_kind,
                size_mm,
                thickness_mm,
                angle_deg,
                ..
            } => format!(
                "{} 规格{size_mm:.0}×{thickness_mm:.0} @{angle_deg:.0}°",
                baffle_kind.label()
            ),
            Self::BracketSupport {
                count,
                support_height_mm,
                base_width_mm,
                has_repad,
                ..
            } => format!(
                "NB/T 47065.4 支承式支座 ×{count} H={support_height_mm:.0} 宽{base_width_mm:.0}{}",
                if *has_repad { "(带垫板)" } else { "" }
            ),
            Self::SafetyReliefDevice {
                device_kind,
                dn_mm,
                set_pressure_mpa,
                angle_deg,
                ..
            } => format!(
                "{} DN{dn_mm:.0} Pset={set_pressure_mpa:.2}MPa @{angle_deg:.0}°",
                device_kind.label()
            ),
            Self::ExternalJacketOrCoil {
                jacket_kind,
                jacket_length_mm,
                gap_or_pipe_dn_mm,
                wall_thickness_mm,
                ..
            } => format!(
                "{} L={jacket_length_mm:.0} 规格{gap_or_pipe_dn_mm:.0}×{wall_thickness_mm:.0}",
                jacket_kind.label()
            ),
            Self::AgitatorAssembly {
                shaft_diameter_mm,
                shaft_length_mm,
                impeller_diameter_mm,
                impeller_stages,
                motor_power_kw,
                ..
            } => format!(
                "搅拌器 {motor_power_kw:.1}kW 轴Φ{shaft_diameter_mm:.0}×L{shaft_length_mm:.0} 桨Φ{impeller_diameter_mm:.0}×{impeller_stages}层"
            ),
            Self::BreatherAndArrestor {
                dn_mm,
                has_flame_arrestor,
                angle_deg,
                ..
            } => format!(
                "{} DN{dn_mm:.0} @{angle_deg:.0}°",
                if *has_flame_arrestor { "呼吸阀+阻火器" } else { "呼吸阀" }
            ),
            Self::CathodicAnode {
                count,
                anode_length_mm,
                unit_weight_kg,
                ..
            } => format!(
                "牺牲阳极块 L={anode_length_mm:.0} ×{count}块 ({unit_weight_kg:.1}kg/块)"
            ),
            Self::DrainAndVentSet {
                dn_mm,
                pn_mpa,
                angle_deg,
                has_siphon_or_elbow,
                ..
            } => format!(
                "{} DN{dn_mm:.0} PN{pn_mpa:.1} @{angle_deg:.0}°",
                if *has_siphon_or_elbow { "排净弯管/虹吸口" } else { "排净/放空口" }
            ),
        }
    }

    /// 当父主构件内径从 `old_di` 变更为 `new_di` 时，同步补偿附属件外伸高度、鞍座中心高与内件直径
    #[must_use]
    pub fn with_parent_diameter_change(&self, old_di: f64, new_di: f64) -> Option<Self> {
        let diff = new_di - old_di;
        let delta_r = diff * 0.5;
        if delta_r.abs() < 1e-3 || new_di <= 0.0 {
            return None;
        }
        let mut cloned = self.clone();
        let min_proj = new_di * 0.5 + 100.0;
        let updated = match &mut cloned {
            Self::Nozzle { projection_mm, .. }
            | Self::SightGlass { projection_mm, .. }
            | Self::LevelGauge { projection_mm, .. }
            | Self::Handhole { projection_mm, .. }
            | Self::SafetyReliefDevice { projection_mm, .. }
            | Self::BreatherAndArrestor { projection_mm, .. }
            | Self::DrainAndVentSet { projection_mm, .. } => {
                *projection_mm = (*projection_mm + delta_r).max(min_proj);
                true
            }
            Self::Saddle {
                center_height_mm, ..
            } => {
                *center_height_mm = (*center_height_mm + delta_r).max(new_di * 0.5 + 150.0);
                true
            }
            Self::TowerInternal { diameter_mm, .. } => {
                *diameter_mm = (*diameter_mm + diff).max(200.0);
                true
            }
            Self::TubeBundle {
                outer_limit_dia_mm, ..
            } => {
                *outer_limit_dia_mm = (*outer_limit_dia_mm + diff).max(150.0);
                true
            }
            _ => false,
        };
        if updated { Some(cloned) } else { None }
    }
}

/// 寄生附属件节点
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Attachment {
    /// 节点 ID
    pub id: NodeId,
    /// 位号/名称（如 `V1`、`D1`、`C1`、`鞍座1`）
    pub name: String,
    /// 材料牌号
    pub material: String,
    /// 材料密度（kg/m³）
    pub density_kg_m3: f64,
    /// 附属件参数
    pub kind: AttachmentKind,
    /// 颜色与显隐
    pub visual: PartVisual,
    /// 车间制造报工状态
    pub mfg: MfgStatus,
}

/// 主构件节点
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MainComponent {
    /// 节点 ID
    pub id: NodeId,
    /// 名称（如 `设备法兰1`、`锥壳1`、`筒体2`）
    pub name: String,
    /// 材料牌号
    pub material: String,
    /// 材料密度（kg/m³）
    pub density_kg_m3: f64,
    /// 主构件参数
    pub kind: MainComponentKind,
    /// 颜色与显隐
    pub visual: PartVisual,
    /// 车间制造报工状态
    pub mfg: MfgStatus,
    /// 挂载在此主构件上的全部附属件
    pub attachments: Vec<Attachment>,
}

/// 装配点节点（对应 GHPV 树 `装配点1(X:0 Y:0 Z:0 卧)`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AssemblyPoint {
    /// 装配点 ID
    pub id: NodeId,
    /// 名称
    pub name: String,
    /// 起点坐标（mm）
    pub origin_mm: [f64; 3],
    /// 姿态（立/卧/斜）
    pub orientation: Orientation,
    /// 首尾顺接的主构件链
    pub main_chain: Vec<MainComponent>,
}

impl AssemblyPoint {
    /// 树状展示标题
    #[must_use]
    pub fn display_title(&self) -> String {
        format!(
            "{}(X:{:.0} Y:{:.0} Z:{:.0} {})",
            self.name,
            self.origin_mm[0],
            self.origin_mm[1],
            self.origin_mm[2],
            self.orientation.label()
        )
    }
}

/// 三维审图批注便签（借鉴 SolidCraft `note.*` 与 GHPV View 元件记录）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewNote {
    /// 批注 ID
    pub id: u64,
    /// 关联构件 ID（可选）
    pub target_node: Option<NodeId>,
    /// 提出人
    pub author: String,
    /// 批注内容
    pub content: String,
    /// 是否已销项
    pub resolved: bool,
}

/// 命名检查点快照（借鉴 SolidCraft `edit.checkpoint`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NamedCheckpoint {
    /// 快照名称
    pub label: String,
    /// 序列化后的装配点 JSON 快照
    pub assemblies_json: String,
}

/// 单台/组合设备顶层文档（对应一个 `.pvdoc` 文件与一个多文档标签页）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PvDocument {
    /// 文档模式版本号
    pub schema_version: u32,
    /// 文件名/标签标题（如 `3E-128.pvdoc`）
    pub title: String,
    /// 是否有未保存修改
    pub dirty: bool,
    /// 当前工作模式（建模设计 vs 车间制造）
    pub work_mode: WorkMode,
    /// 工程设计总参数
    pub meta: ProjectMeta,
    /// 湖阳特种防腐内衬配方
    pub lining: LiningSpec,
    /// 全部装配点列表
    pub assemblies: Vec<AssemblyPoint>,
    /// 3D 审图批注列表
    pub notes: Vec<ReviewNote>,
    /// 命名检查点列表
    pub checkpoints: Vec<NamedCheckpoint>,
    /// 下一个分配的节点 ID
    pub next_node_id: NodeId,
}

impl PvDocument {
    /// 分配新的节点 ID
    pub fn alloc_id(&mut self) -> NodeId {
        let id = self.next_node_id;
        self.next_node_id += 1;
        id
    }

    /// 统计节点总数（对齐 GHPV 左侧树右上角节点计数）
    #[must_use]
    pub fn total_node_count(&self) -> usize {
        let mut count = self.assemblies.len();
        for ap in &self.assemblies {
            count += ap.main_chain.len();
            for mc in &ap.main_chain {
                count += mc.attachments.len();
            }
        }
        count
    }

    /// 统计制造完工率（已完工节点 / 总零部件节点）
    #[must_use]
    pub fn workshop_progress(&self) -> (usize, usize) {
        let mut done = 0usize;
        let mut total = 0usize;
        for ap in &self.assemblies {
            for mc in &ap.main_chain {
                total += 1;
                if mc.mfg.stage == MfgStage::Completed {
                    done += 1;
                }
                for att in &mc.attachments {
                    total += 1;
                    if att.mfg.stage == MfgStage::Completed {
                        done += 1;
                    }
                }
            }
        }
        (done, total)
    }

    /// 按 ID 查找主构件（不可变）
    #[must_use]
    pub fn find_main(&self, id: NodeId) -> Option<&MainComponent> {
        self.assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .find(|m| m.id == id)
    }

    /// 按 ID 查找主构件（可变）
    pub fn find_main_mut(&mut self, id: NodeId) -> Option<&mut MainComponent> {
        self.assemblies
            .iter_mut()
            .flat_map(|a| a.main_chain.iter_mut())
            .find(|m| m.id == id)
    }

    /// 按 ID 查找附属件（不可变）
    #[must_use]
    pub fn find_attachment(&self, id: NodeId) -> Option<&Attachment> {
        self.assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .flat_map(|m| m.attachments.iter())
            .find(|att| att.id == id)
    }

    /// 按 ID 查找附属件（可变）
    pub fn find_attachment_mut(&mut self, id: NodeId) -> Option<&mut Attachment> {
        self.assemblies
            .iter_mut()
            .flat_map(|a| a.main_chain.iter_mut())
            .flat_map(|m| m.attachments.iter_mut())
            .find(|att| att.id == id)
    }

    /// 获取任意构件的视觉样式
    #[must_use]
    pub fn get_visual(&self, id: NodeId) -> Option<PartVisual> {
        if let Some(m) = self.find_main(id) {
            return Some(m.visual);
        }
        self.find_attachment(id).map(|a| a.visual)
    }

    /// 修改任意构件的视觉样式
    pub fn set_visual(&mut self, id: NodeId, visual: PartVisual) -> bool {
        if let Some(m) = self.find_main_mut(id) {
            m.visual = visual;
            self.dirty = true;
            return true;
        }
        if let Some(a) = self.find_attachment_mut(id) {
            a.visual = visual;
            self.dirty = true;
            return true;
        }
        false
    }

    /// 设置任意构件的制造报工阶段
    pub fn set_mfg_stage(&mut self, id: NodeId, stage: MfgStage) -> bool {
        if let Some(m) = self.find_main_mut(id) {
            m.mfg.stage = stage;
            self.dirty = true;
            return true;
        }
        if let Some(a) = self.find_attachment_mut(id) {
            a.mfg.stage = stage;
            self.dirty = true;
            return true;
        }
        false
    }

    /// 删除指定构件节点（主构件或附属件）
    pub fn delete_node(&mut self, id: NodeId) -> bool {
        for ap in &mut self.assemblies {
            let before = ap.main_chain.len();
            ap.main_chain.retain(|m| m.id != id);
            if ap.main_chain.len() != before {
                self.dirty = true;
                return true;
            }
            for mc in &mut ap.main_chain {
                let abefore = mc.attachments.len();
                mc.attachments.retain(|a| a.id != id);
                if mc.attachments.len() != abefore {
                    self.dirty = true;
                    return true;
                }
            }
        }
        false
    }

    /// 规划主构件改径后的全链联动更新（返回需同步更新的其他同径主构件与附属件列表）
    #[must_use]
    #[allow(clippy::type_complexity)]
    pub fn plan_diameter_cascade(
        &self,
        edited_main_id: NodeId,
        new_kind: &MainComponentKind,
    ) -> (
        Vec<(NodeId, String, String, MainComponentKind)>,
        Vec<(NodeId, String, String, AttachmentKind)>,
    ) {
        let mut main_updates = Vec::new();
        let mut att_updates = Vec::new();
        let Some(new_di) = new_kind.primary_inner_diameter_mm() else {
            return (main_updates, att_updates);
        };
        for ap in &self.assemblies {
            let Some(old_mc) = ap.main_chain.iter().find(|m| m.id == edited_main_id) else {
                continue;
            };
            let Some(old_di) = old_mc.kind.primary_inner_diameter_mm() else {
                return (main_updates, att_updates);
            };
            if (new_di - old_di).abs() <= 1e-3 {
                return (main_updates, att_updates);
            }
            for mc in &ap.main_chain {
                let mc_affected = if mc.id == edited_main_id {
                    true
                } else if let Some(linked_kind) = mc.kind.with_linked_diameter(old_di, new_di) {
                    main_updates.push((mc.id, mc.name.clone(), mc.material.clone(), linked_kind));
                    true
                } else {
                    false
                };
                if mc_affected {
                    for att in &mc.attachments {
                        if let Some(updated_att) =
                            att.kind.with_parent_diameter_change(old_di, new_di)
                        {
                            att_updates.push((
                                att.id,
                                att.name.clone(),
                                att.material.clone(),
                                updated_att,
                            ));
                        }
                    }
                }
            }
            break;
        }
        (main_updates, att_updates)
    }
}

/// 判断当前主构件是否为套入前一件裙座顶部搭接焊的下封头（切线位于裙座顶标高）
#[must_use]
pub fn is_skirt_nested_bottom_head(prev: Option<&MainComponent>, curr: &MainComponent) -> bool {
    let prev_is_overlap_skirt = matches!(
        prev.map(|m| &m.kind),
        Some(MainComponentKind::Skirt {
            overlap_bottom_head: true,
            ..
        })
    );
    let curr_is_bottom_head = matches!(
        curr.kind,
        MainComponentKind::EllipticalHead { flipped: true, .. }
            | MainComponentKind::SphericalDishedHead { flipped: true, .. }
    );
    prev_is_overlap_skirt && curr_is_bottom_head
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diameter_cascade_links_heads_flanges_and_nozzles() {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let cyl = doc
            .assemblies
            .first()
            .and_then(|ap| {
                ap.main_chain
                    .iter()
                    .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
            })
            .map(|m| (m.id, m.kind.clone()));
        let Some((cyl_id, MainComponentKind::Cylinder { thickness_mm, length_mm, .. })) = cyl else {
            return;
        };
        let new_cyl_kind = MainComponentKind::Cylinder {
            inner_diameter_mm: 1600.0,
            thickness_mm,
            length_mm,
        };
        let (main_updates, att_updates) = doc.plan_diameter_cascade(cyl_id, &new_cyl_kind);
        assert!(
            !main_updates.is_empty(),
            "筒体扩径后应联动同装配点内的同径封头/法兰"
        );
        for (_, _, _, k) in &main_updates {
            if let Some(d) = k.primary_inner_diameter_mm() {
                assert!((d - 1600.0).abs() < 1e-6);
            }
        }
        assert!(
            !att_updates.is_empty(),
            "筒体扩径后应补偿接管外伸/鞍座中心高等寄生附属件尺寸"
        );
    }

    #[test]
    fn flippable_head_supports_elliptical_and_spherical_dished() {
        let sdh = MainComponentKind::SphericalDishedHead {
            head_kind: SphericalHeadKind::Torispherical,
            inner_diameter_mm: 1200.0,
            thickness_mm: 12.0,
            crown_radius_mm: 1080.0,
            knuckle_radius_mm: 120.0,
            straight_flange_mm: 40.0,
            flipped: false,
            standard: "GB/T 25198-2023".to_string(),
        };
        assert!(sdh.is_flippable_head());
        let flipped = sdh.with_flipped_head();
        assert!(matches!(
            flipped,
            Some(MainComponentKind::SphericalDishedHead { flipped: true, .. })
        ));
    }
}
