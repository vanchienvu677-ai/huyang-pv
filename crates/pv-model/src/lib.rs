//! L1 压力容器三维装配点文档模型（Model + Data）
//!
//! 对齐 GHPV V2.1 的 `GHPV Document → 装配点(立/卧/斜) → 主构件链 → 附属件寄生树` 结构，
//! 并融合智能制造报工状态、特种防腐内衬工艺配方及 3D 检查点/批注能力。

pub mod policy;
pub mod spec;
pub mod enterprise_db;
pub mod presets;
pub mod skirt_chair;

pub use skirt_chair::{SkirtChairSteel, skirt_chair_steel};

pub use enterprise_db::{
    ComponentComplianceItem, DEFAULT_PVEDB_PATH, EnterpriseAuditReport, EnterpriseDatabase,
    PVEDB_FORMAT_MAGIC, PVEDB_SCHEMA_VERSION, PersonnelCertRecord, ReusableComponentItem,
    ReusableComponentPayload, WeldingPqrRecord,
};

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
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

#[derive(Deserialize)]
struct PartVisualHelper {
    #[serde(default)]
    r: Option<u8>,
    #[serde(default)]
    g: Option<u8>,
    #[serde(default)]
    b: Option<u8>,
    #[serde(default)]
    alpha: Option<u8>,
    #[serde(default = "default_visual_visible")]
    visible: bool,
    #[serde(default)]
    color_rgba: Option<[u8; 4]>,
}

const fn default_visual_visible() -> bool {
    true
}

impl<'de> Deserialize<'de> for PartVisual {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let helper = PartVisualHelper::deserialize(deserializer)?;
        if let Some([r, g, b, a]) = helper.color_rgba {
            Ok(Self {
                r,
                g,
                b,
                alpha: a,
                visible: helper.visible,
            })
        } else {
            Ok(Self {
                r: helper.r.unwrap_or(96),
                g: helper.g.unwrap_or(165),
                b: helper.b.unwrap_or(220),
                alpha: helper.alpha.unwrap_or(255),
                visible: helper.visible,
            })
        }
    }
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
    #[serde(alias = "Pending")]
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
#[serde(default)]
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
#[serde(default)]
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
    /// 塔内件（塔盘/填料/除沫器）是否计入 BOM 重量与报价（默认计入；甲供或另行采购时可关闭）
    #[serde(default = "default_true")]
    pub bom_include_tower_internals: bool,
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
            bom_include_tower_internals: true,
            extra_params: Self::default_engineering_extra_params(),
        }
    }
}

impl ProjectMeta {
    /// 返回吸收自高惠 V2.1 行业实践的标准制造检验与环境载荷默认参数（标准中文键）
    #[must_use]
    pub fn default_engineering_extra_params() -> BTreeMap<String, String> {
        let mut map = BTreeMap::new();
        map.insert("基本风压Po(Pa)".to_string(), "550".to_string());
        map.insert("地面粗糙度类别".to_string(), "B类".to_string());
        map.insert("抗震设防烈度".to_string(), "7度(0.10g)".to_string());
        map.insert("保温层厚度(mm)".to_string(), "0".to_string());
        map.insert("场地类别".to_string(), "Ⅱ类".to_string());
        map.insert("基本雪压(Pa)".to_string(), "450".to_string());
        map.insert("充装系数".to_string(), "0.9".to_string());
        map.insert("焊后热处理".to_string(), "不需要".to_string());
        map.insert("介质特性".to_string(), "无毒不易爆".to_string());
        map.insert(
            "安全技术规范".to_string(),
            "TSG 21-2016 《固定式压力容器安全技术监察规程》".to_string(),
        );
        map.insert("焊接规程".to_string(), "NB/T 47015-2023".to_string());
        map.insert("焊材标准".to_string(), "NB/T 47018".to_string());
        map.insert(
            "无损检测要求".to_string(),
            "RT 20% | NB/T 47013.2-2015 AB级 III级合格".to_string(),
        );
        map.insert("油漆包装运输".to_string(), "NB/T 10558-2021".to_string());
        map
    }

    /// 一键套用高惠 V2.1 工业项目高频推荐工程规范（C=3mm / φ=1.0 / 100% RT II级合格）
    pub fn apply_ghpv_industry_defaults(&mut self) {
        self.design_code = "GB/T 150.1~150.4-2024 《压力容器》".to_string();
        self.design_life_years = 20;
        self.corr_allow_a_mm = 3.0;
        self.weld_joint_efficiency = 1.0;
        self.extra_params
            .insert("焊接规程".to_string(), "NB/T 47015-2023".to_string());
        self.extra_params
            .insert("焊材标准".to_string(), "NB/T 47018".to_string());
        self.extra_params.insert(
            "无损检测要求".to_string(),
            "RT 100% | NB/T 47013.2-2015 AB级 II级合格".to_string(),
        );
        self.extra_params
            .insert("油漆包装运输".to_string(), "NB/T 10558-2021".to_string());
        for (k, v) in [
            ("基本风压Po(Pa)", "550"),
            ("地面粗糙度类别", "B类"),
            ("抗震设防烈度", "7度(0.10g)"),
            ("保温层厚度(mm)", "0"),
            ("场地类别", "Ⅱ类"),
            ("基本雪压(Pa)", "450"),
            ("充装系数", "0.9"),
            ("焊后热处理", "不需要"),
            ("介质特性", "无毒不易爆"),
            ("安全技术规范", "TSG 21-2016 《固定式压力容器安全技术监察规程》"),
        ] {
            self.extra_params
                .entry(k.to_string())
                .or_insert_with(|| v.to_string());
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
        /// 是否翻转朝向（配对法兰 `flange_overturn=1` 时为 true，法兰盘朝向终止端）
        #[serde(default)]
        flipped: bool,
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
        /// 螺栓座结构细部（NB/T 47041 / VCAD qzlsz.dat，持久化至 .pvdoc）
        #[serde(default)]
        chair_spec: SkirtChairSpec,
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

fn default_skirt_chair_type() -> String {
    "圈座".to_string()
}

const fn default_skirt_rib_thk_mm() -> f64 {
    16.0
}

const fn default_skirt_rib_height_mm() -> f64 {
    300.0
}

const fn default_skirt_cap_thk_mm() -> f64 {
    24.0
}

const fn default_skirt_pad_thk_mm() -> f64 {
    20.0
}

/// 塔器裙座螺栓座细部规格（NB/T 47041-2014 / VCAD `skirt/qzlsz.dat`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SkirtChairSpec {
    /// 螺栓座型式（"圈座" / "单环板" / "加筋座"）
    #[serde(default = "default_skirt_chair_type")]
    pub chair_type: String,
    /// 筋板厚度 δg（mm）
    #[serde(default = "default_skirt_rib_thk_mm")]
    pub rib_thickness_mm: f64,
    /// 筋板/螺栓座高度 A（mm）
    #[serde(default = "default_skirt_rib_height_mm")]
    pub rib_height_mm: f64,
    /// 盖板厚度 δc（mm）
    #[serde(default = "default_skirt_cap_thk_mm")]
    pub cap_thickness_mm: f64,
    /// 垫板厚度 δz（mm）
    #[serde(default = "default_skirt_pad_thk_mm")]
    pub pad_thickness_mm: f64,
    /// 盖板是否与基础环同宽
    #[serde(default = "default_true")]
    pub same_cap_width: bool,
    /// 顶部是否开设高温隔热槽（T > 300℃ 塔器推荐）
    #[serde(default)]
    pub has_thermal_slot: bool,
}

impl Default for SkirtChairSpec {
    fn default() -> Self {
        Self {
            chair_type: default_skirt_chair_type(),
            rib_thickness_mm: default_skirt_rib_thk_mm(),
            rib_height_mm: default_skirt_rib_height_mm(),
            cap_thickness_mm: default_skirt_cap_thk_mm(),
            pad_thickness_mm: default_skirt_pad_thk_mm(),
            same_cap_width: true,
            has_thermal_slot: false,
        }
    }
}

fn default_saddle_type() -> String {
    "BI".to_string()
}

fn default_saddle_repad_material() -> String {
    "Q345R".to_string()
}

const fn default_saddle_angle_deg() -> f64 {
    180.0
}

/// 卧式鞍座标准细部规格（NB/T 47065.1-2018，持久化并驱动 BOM/GHPV/二次编辑）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SaddleDetailSpec {
    /// 鞍座系列代号（"A" / "BI" / "BII"）
    #[serde(default = "default_saddle_type")]
    pub saddle_type: String,
    /// 是否为滑动端 S（false=固定端 F，true=滑动端 S 带长圆孔）
    #[serde(default)]
    pub is_sliding: bool,
    /// 腹板偏置方向（true=居左，false=居右）
    #[serde(default = "default_true")]
    pub web_on_left: bool,
    /// 垫板材质（通常与壳体相同，如 Q345R）
    #[serde(default = "default_saddle_repad_material")]
    pub repad_material: String,
    /// 是否为立式塔器卧放时的临时运输鞍座
    #[serde(default)]
    pub is_transport_saddle: bool,
    /// 鞍座安装方位角（度，默认 180.0 为常规底部承重鞍座；双层叠放卧式容器顶部鞍座为 0.0）
    #[serde(default = "default_saddle_angle_deg")]
    pub angle_deg: f64,
}

impl Default for SaddleDetailSpec {
    fn default() -> Self {
        Self {
            saddle_type: default_saddle_type(),
            is_sliding: false,
            web_on_left: true,
            repad_material: default_saddle_repad_material(),
            is_transport_saddle: false,
            angle_deg: default_saddle_angle_deg(),
        }
    }
}

fn default_clad_process_kind() -> String {
    "复合板".to_string()
}

fn default_clad_material() -> String {
    "S30408".to_string()
}

const fn default_clad_density() -> f64 {
    7930.0
}

fn default_clad_standard() -> String {
    "GB/T 713.7".to_string()
}

fn default_clad_supply_state() -> String {
    "固溶热处理".to_string()
}

/// 承压壳体/封头复合板与堆焊复(覆)层规格（对齐高惠 PV 复层设置、3D 双色内复层、属性栏与 BOM `S.S=` 覆层计重）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct CladSpec {
    /// 是否启用复合板或堆焊复层
    #[serde(default)]
    pub enabled: bool,
    /// 处理方式（"复合板" / "堆焊"）
    #[serde(default = "default_clad_process_kind")]
    pub process_kind: String,
    /// 复(覆)层厚度 δc（mm）
    #[serde(default)]
    pub clad_thickness_mm: f64,
    /// 复(覆)层材料牌号（如 "S30408" / "S31603" / "N08825"）
    #[serde(default = "default_clad_material")]
    pub clad_material: String,
    /// 复(覆)层材料密度（kg/m³，默认 7930）
    #[serde(default = "default_clad_density")]
    pub clad_density_kg_m3: f64,
    /// 复(覆)层材料规范（如 "GB/T 713.7"）
    #[serde(default = "default_clad_standard")]
    pub clad_standard: String,
    /// 复(覆)层供货状态（如 "固溶热处理"）
    #[serde(default = "default_clad_supply_state")]
    pub clad_supply_state: String,
}

impl Default for CladSpec {
    fn default() -> Self {
        Self {
            enabled: false,
            process_kind: default_clad_process_kind(),
            clad_thickness_mm: 3.0,
            clad_material: default_clad_material(),
            clad_density_kg_m3: default_clad_density(),
            clad_standard: default_clad_standard(),
            clad_supply_state: default_clad_supply_state(),
        }
    }
}

impl CladSpec {
    /// 复层是否有效启用
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.enabled && self.clad_thickness_mm > 0.05 && !self.clad_material.trim().is_empty()
    }

    /// 组合牌号（高惠属性栏风格：`S30408+Q345R`）
    #[must_use]
    pub fn combined_material(&self, base_material: &str) -> String {
        if self.is_active() {
            format!("{}+{base_material}", self.clad_material.trim())
        } else {
            base_material.to_string()
        }
    }

    /// 组合密度标签（高惠属性栏风格：`7.93+7.85`）
    #[must_use]
    pub fn combined_density_label(&self, base_rho_kg_m3: f64) -> String {
        if self.is_active() {
            format!("{:.2}+{:.2}", self.clad_density_kg_m3 / 1000.0, base_rho_kg_m3 / 1000.0)
        } else {
            format!("{:.2}", base_rho_kg_m3 / 1000.0)
        }
    }

    /// 依据内表面积（m²）计算复(覆)层金属净重（kg）
    #[must_use]
    pub fn clad_weight_kg(&self, inner_area_m2: f64) -> f64 {
        if !self.is_active() || inner_area_m2 <= 0.0 {
            return 0.0;
        }
        inner_area_m2 * (self.clad_thickness_mm / 1000.0) * self.clad_density_kg_m3.max(7000.0)
    }

    /// 高惠风格椭圆封头复合规格描述：`EHA2200×[3+48(42.42)],h=40`
    #[must_use]
    pub fn head_spec_description(
        &self,
        di_mm: f64,
        base_thk_mm: f64,
        min_formed_mm: f64,
        sf_mm: f64,
    ) -> String {
        if self.is_active() {
            format!(
                "EHA{di_mm:.0}×[{:.0}+{base_thk_mm:.0}({min_formed_mm:.2})],h={sf_mm:.0}",
                self.clad_thickness_mm
            )
        } else {
            format!("EHA{di_mm:.0}×{base_thk_mm:.0}({min_formed_mm:.2}),h={sf_mm:.0}")
        }
    }
}

fn default_mat_category() -> String {
    "板材".to_string()
}

fn default_mat_std() -> String {
    "GB/T 713.2".to_string()
}

fn default_supply_state() -> String {
    "正火".to_string()
}

const fn default_mill_tol() -> f64 {
    0.3
}

const fn default_weld_phi_one() -> f64 {
    1.0
}

/// 单构件设计条件（对齐高惠 PV 筒体/封头「设计条件」页签，支持覆盖项目总工况）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ComponentDesignCondition {
    /// 是否启用构件级自定义工况（false 时默认继承 ProjectMeta）
    #[serde(default)]
    pub override_enabled: bool,
    /// 材料种类（"板材" / "钢管" / "锻件"）
    #[serde(default = "default_mat_category")]
    pub material_category: String,
    /// 材料执行规范（如 "GB/T 713.2" / "GB/T 713.7"）
    #[serde(default = "default_mat_std")]
    pub material_standard: String,
    /// 供货状态（如 "正火" / "正火加回火" / "固溶热处理"）
    #[serde(default = "default_supply_state")]
    pub supply_state: String,
    /// 液柱静压力（MPa）
    #[serde(default)]
    pub liquid_head_mpa: f64,
    /// 钢板负偏差 C1（mm）
    #[serde(default = "default_mill_tol")]
    pub mill_tolerance_mm: f64,
    /// 纵缝焊缝系数 φ
    #[serde(default = "default_weld_phi_one")]
    pub long_weld_phi: f64,
    /// 环缝焊缝系数 φ
    #[serde(default = "default_weld_phi_one")]
    pub circ_weld_phi: f64,
    /// 设计内压（MPa）
    #[serde(default)]
    pub design_internal_p_mpa: f64,
    /// 设计外压（MPa）
    #[serde(default)]
    pub design_external_p_mpa: f64,
    /// 内压设计温度（℃）
    #[serde(default)]
    pub design_internal_t_c: f64,
    /// 外压设计温度（℃）
    #[serde(default)]
    pub design_external_t_c: f64,
    /// 内部腐蚀裕量 C2（mm）
    #[serde(default)]
    pub inner_corr_mm: f64,
    /// 外部腐蚀裕量（mm）
    #[serde(default)]
    pub outer_corr_mm: f64,
}

impl Default for ComponentDesignCondition {
    fn default() -> Self {
        Self {
            override_enabled: false,
            material_category: default_mat_category(),
            material_standard: default_mat_std(),
            supply_state: default_supply_state(),
            liquid_head_mpa: 0.0,
            mill_tolerance_mm: default_mill_tol(),
            long_weld_phi: default_weld_phi_one(),
            circ_weld_phi: default_weld_phi_one(),
            design_internal_p_mpa: 0.6,
            design_external_p_mpa: 0.0,
            design_internal_t_c: 100.0,
            design_external_t_c: 20.0,
            inner_corr_mm: 2.0,
            outer_corr_mm: 0.0,
        }
    }
}

impl ComponentDesignCondition {
    /// 用项目总工况初始化未覆写的默认构件设计条件
    #[must_use]
    pub fn from_project_meta(meta: &ProjectMeta) -> Self {
        Self {
            override_enabled: false,
            long_weld_phi: meta.weld_joint_efficiency.clamp(0.6, 1.0),
            circ_weld_phi: meta.weld_joint_efficiency.clamp(0.6, 1.0),
            design_internal_p_mpa: meta.design_pressure_a_mpa,
            design_internal_t_c: meta.design_temp_a_c,
            inner_corr_mm: meta.corr_allow_a_mm,
            ..Self::default()
        }
    }
}

fn default_platform_kind() -> String {
    "部分平台-左侧进".to_string()
}

fn default_deck_type() -> String {
    "6mm花纹钢板".to_string()
}

fn default_pad_mat() -> String {
    "Q345R".to_string()
}

fn default_beam_mat() -> String {
    "Q235B".to_string()
}

/// HG/T 21543 圆形塔平台细部配置（托架方位角、槽钢开口方向、绝热层与预焊件比例）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PlatformDetailSpec {
    /// 平台种类（"部分平台-左侧进" / "部分平台-右侧进" / "整圈平台" / "双侧进"）
    #[serde(default = "default_platform_kind")]
    pub platform_kind: String,
    /// 绝热层厚度（mm）
    #[serde(default)]
    pub insulation_thickness_mm: f64,
    /// 隔热块厚度（mm）
    #[serde(default)]
    pub thermal_block_mm: f64,
    /// 铺板类型（"6mm花纹钢板" / "钢格栅板(G325/30/100)"）
    #[serde(default = "default_deck_type")]
    pub deck_type: String,
    /// 平台活载荷（kN/m²，常用 2.0 / 4.0）
    #[serde(default = "default_plat_load")]
    pub load_kn_m2: f64,
    /// 布置图标注比例（如 20 / 50）
    #[serde(default = "default_plat_scale")]
    pub layout_scale: u32,
    /// 预焊件标注比例（如 20 / 25）
    #[serde(default = "default_plat_scale")]
    pub preweld_scale: u32,
    /// 垫板材料（如 Q345R）
    #[serde(default = "default_pad_mat")]
    pub pad_material: String,
    /// 梁材料（如 Q235B）
    #[serde(default = "default_beam_mat")]
    pub beam_material: String,
    /// 相邻托架方位线间夹角（度，常用 30 / 36）
    #[serde(default = "default_bracket_step")]
    pub bracket_step_deg: f64,
    /// 直梯与相邻托架方位线间夹角（度，常用 15 / 18）
    #[serde(default = "default_ladder_bracket_step")]
    pub ladder_bracket_deg: f64,
    /// 托架角度序列（`*` 分隔，如 `63*98*132*167*201*236*270`）
    #[serde(default)]
    pub bracket_angles: String,
    /// 槽钢开口方向序列（`*` 分隔，如 `顺*逆*逆*逆*逆*逆*逆`）
    #[serde(default)]
    pub channel_open_dirs: String,
}

const fn default_plat_load() -> f64 {
    2.0
}

const fn default_plat_scale() -> u32 {
    20
}

const fn default_bracket_step() -> f64 {
    36.0
}

const fn default_ladder_bracket_step() -> f64 {
    18.0
}

impl Default for PlatformDetailSpec {
    fn default() -> Self {
        Self {
            platform_kind: default_platform_kind(),
            insulation_thickness_mm: 100.0,
            thermal_block_mm: 0.0,
            deck_type: default_deck_type(),
            load_kn_m2: default_plat_load(),
            layout_scale: default_plat_scale(),
            preweld_scale: default_plat_scale(),
            pad_material: default_pad_mat(),
            beam_material: default_beam_mat(),
            bracket_step_deg: default_bracket_step(),
            ladder_bracket_deg: default_ladder_bracket_step(),
            bracket_angles: String::new(),
            channel_open_dirs: String::new(),
        }
    }
}

impl PlatformDetailSpec {
    /// 按 HG/T 21543-2009/2018 推荐相邻托架角度、槽钢开口方向与最大弦距（mm）
    #[must_use]
    pub fn recommend_brackets(
        &self,
        shell_outer_r_mm: f64,
        width_mm: f64,
        start_deg: f64,
        sweep_deg: f64,
    ) -> (String, String, f64) {
        let r_inner = shell_outer_r_mm + self.insulation_thickness_mm + 150.0;
        let r_outer = r_inner + width_mm.max(600.0);
        let step = self.bracket_step_deg.clamp(12.0, 60.0);
        let lead = self.ladder_bracket_deg.clamp(8.0, step);
        let span = sweep_deg.clamp(30.0, 360.0);
        let first = start_deg + lead;
        let end = start_deg + span;
        let usable = (end - first).max(0.0);
        let count = ((usable / step).ceil() as usize).clamp(1, 24);
        let actual_step = if count > 0 { usable / (count as f64) } else { step };
        let mut angles = Vec::with_capacity(count + 1);
        let mut dirs = Vec::with_capacity(count + 1);
        let is_right_in = self.platform_kind.contains("右侧进");
        for i in 0..=count {
            let a = (first + (i as f64) * actual_step).rem_euclid(360.0);
            angles.push(format!("{a:.0}"));
            let d = if is_right_in {
                if i == 0 { "逆" } else { "顺" }
            } else if i == 0 {
                "顺"
            } else {
                "逆"
            };
            dirs.push(d);
        }
        let max_chord_mm = 2.0 * r_outer * (actual_step.to_radians() * 0.5).sin();
        (angles.join("*"), dirs.join("*"), max_chord_mm)
    }
}

/// 企业基础数据与图纸/BOM 表头模板（全局持久化至本地 `enterprise_profile.json` 并可一键写入文档）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EnterpriseProfile {
    /// 公司名称（对应 BOM `$公司名称` 与图纸标题栏）
    #[serde(default)]
    pub company_name: String,
    /// 设计单位 / 制造资质编号（如 D1/D2 压力容器制造许可证号）
    #[serde(default)]
    pub design_unit: String,
    /// 特种设备制造/设计许可证号
    #[serde(default)]
    pub license_no: String,
    /// 项目名称（对应 BOM `$项目名称`）
    #[serde(default)]
    pub project_name: String,
    /// 装置或单元名称（对应 BOM `$装置或单元名称`）
    #[serde(default)]
    pub unit_name: String,
    /// 合同号（对应 BOM `$合同号`）
    #[serde(default)]
    pub contract_no: String,
    /// 图纸编号前缀/模板（对应 BOM `$图纸编号`）
    #[serde(default)]
    pub drawing_no: String,
    /// 默认图纸版本（如 `A` / `0`）
    #[serde(default)]
    pub revision: String,
    /// 默认编制人
    #[serde(default)]
    pub prepared_by: String,
    /// 默认校核人
    #[serde(default)]
    pub checked_by: String,
    /// 默认审核人
    #[serde(default)]
    pub reviewed_by: String,
    /// 默认审定人
    #[serde(default)]
    pub approved_by: String,
    /// 企业默认执行规范
    #[serde(default)]
    pub default_design_code: String,
    /// 企业默认腐蚀裕量（mm）
    #[serde(default = "default_ent_corr")]
    pub default_corrosion_mm: f64,
    /// 企业默认焊缝系数
    #[serde(default = "default_ent_phi")]
    pub default_weld_phi: f64,
}

const fn default_ent_corr() -> f64 {
    2.0
}

const fn default_ent_phi() -> f64 {
    0.85
}

impl Default for EnterpriseProfile {
    fn default() -> Self {
        Self {
            company_name: "新疆湖阳工业设备有限公司".to_string(),
            design_unit: "新疆湖阳工业设备有限公司压力容器技术部".to_string(),
            license_no: "TS2265000-2028 (D类压力容器)".to_string(),
            project_name: String::new(),
            unit_name: String::new(),
            contract_no: String::new(),
            drawing_no: String::new(),
            revision: "A".to_string(),
            prepared_by: String::new(),
            checked_by: String::new(),
            reviewed_by: String::new(),
            approved_by: String::new(),
            default_design_code: "GB/T 150.1~150.4-2024 《压力容器》".to_string(),
            default_corrosion_mm: 2.0,
            default_weld_phi: 0.85,
        }
    }
}

fn default_stiffening_profile_kind() -> String {
    "扁钢".to_string()
}

/// 外/内压加强圈型钢截面规格（GB/T 150.3-2024 / VCAD xg/*.dat，单一真源驱动 3D / 强度 / 投影 / 弹窗）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct StiffeningRingSection {
    /// 型钢类型（"扁钢" / "等边角钢" / "槽钢" / "工字钢" / "T型钢"）
    #[serde(default = "default_stiffening_profile_kind")]
    pub profile_kind: String,
    /// 型钢标准规格型号（如 "∠100×10" / "[12.6" / "I16" / "-120×14"）
    #[serde(default)]
    pub section_model: String,
    /// 翼缘宽度 b（mm，扁钢为 0）
    #[serde(default)]
    pub flange_width_mm: f64,
    /// 翼缘厚度 t（mm，扁钢为 0）
    #[serde(default)]
    pub flange_thickness_mm: f64,
    /// 国标理论线重（kg/m，0 时按截面面积实时计算）
    #[serde(default)]
    pub kg_per_m: f64,
    /// 是否安装在筒体内侧（false=外加强圈，true=内加强圈）
    #[serde(default)]
    pub on_inside: bool,
}

impl Default for StiffeningRingSection {
    fn default() -> Self {
        Self {
            profile_kind: default_stiffening_profile_kind(),
            section_model: String::new(),
            flange_width_mm: 0.0,
            flange_thickness_mm: 0.0,
            kg_per_m: 0.0,
            on_inside: false,
        }
    }
}

impl StiffeningRingSection {
    /// 计算加强圈型钢截面积 A（mm²）
    #[must_use]
    pub fn area_mm2(&self, height_mm: f64, thickness_mm: f64) -> f64 {
        let h = height_mm.max(10.0);
        let t = thickness_mm.max(3.0);
        match self.profile_kind.as_str() {
            "等边角钢" => {
                let b = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { h };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { t };
                h * t + (b - t).max(0.0) * tf
            }
            "槽钢" | "工字钢" => {
                let bf = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { (h * 0.48).max(40.0) };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { (t * 1.3).min(24.0) };
                (h - 2.0 * tf).max(10.0) * t + 2.0 * bf * tf
            }
            "T型钢" => {
                let bf = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { (h * 0.8).max(50.0) };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { (t * 1.2).min(24.0) };
                (h - tf).max(10.0) * t + bf * tf
            }
            _ => h * t,
        }
    }

    /// 计算截面形心距筒壁贴合面距离 C（mm）
    #[must_use]
    pub fn centroid_mm(&self, height_mm: f64, thickness_mm: f64) -> f64 {
        let h = height_mm.max(10.0);
        let t = thickness_mm.max(3.0);
        match self.profile_kind.as_str() {
            "等边角钢" => {
                let b = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { h };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { t };
                let a1 = h * t;
                let a2 = (b - t).max(0.0) * tf;
                let a = a1 + a2;
                if a > 0.0 { (a1 * (h * 0.5) + a2 * (tf * 0.5)) / a } else { h * 0.3 }
            }
            "T型钢" => {
                let bf = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { (h * 0.8).max(50.0) };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { (t * 1.2).min(24.0) };
                let wh = (h - tf).max(10.0);
                let a1 = wh * t;
                let a2 = bf * tf;
                let a = a1 + a2;
                if a > 0.0 { (a1 * (wh * 0.5) + a2 * (wh + tf * 0.5)) / a } else { h * 0.65 }
            }
            _ => h * 0.5,
        }
    }

    /// 计算加强圈自身截面惯性矩 I（mm⁴）
    #[must_use]
    pub fn moment_of_inertia_mm4(&self, height_mm: f64, thickness_mm: f64) -> f64 {
        let h = height_mm.max(10.0);
        let t = thickness_mm.max(3.0);
        let c = self.centroid_mm(h, t);
        match self.profile_kind.as_str() {
            "等边角钢" => {
                let b = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { h };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { t };
                let a1 = h * t;
                let a2 = (b - t).max(0.0) * tf;
                let i1 = t * h.powi(3) / 12.0 + a1 * (h * 0.5 - c).powi(2);
                let i2 = (b - t).max(0.0) * tf.powi(3) / 12.0 + a2 * (tf * 0.5 - c).powi(2);
                i1 + i2
            }
            "槽钢" | "工字钢" => {
                let bf = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { (h * 0.48).max(40.0) };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { (t * 1.3).min(24.0) };
                let wh = (h - 2.0 * tf).max(10.0);
                let i_web = t * wh.powi(3) / 12.0;
                let i_flange = 2.0 * (bf * tf.powi(3) / 12.0 + bf * tf * (0.5 * h - 0.5 * tf).powi(2));
                i_web + i_flange
            }
            "T型钢" => {
                let bf = if self.flange_width_mm > 1.0 { self.flange_width_mm } else { (h * 0.8).max(50.0) };
                let tf = if self.flange_thickness_mm > 0.5 { self.flange_thickness_mm } else { (t * 1.2).min(24.0) };
                let wh = (h - tf).max(10.0);
                let a1 = wh * t;
                let a2 = bf * tf;
                let i1 = t * wh.powi(3) / 12.0 + a1 * (wh * 0.5 - c).powi(2);
                let i2 = bf * tf.powi(3) / 12.0 + a2 * (wh + tf * 0.5 - c).powi(2);
                i1 + i2
            }
            _ => t * h.powi(3) / 12.0,
        }
    }

    /// 单圈理论净重（kg，优先采用国标型钢 kg/m 线重，否则由截面积与密度计算）
    #[must_use]
    pub fn ring_weight_kg(
        &self,
        parent_di_mm: f64,
        height_mm: f64,
        thickness_mm: f64,
        rho_kg_m3: f64,
    ) -> f64 {
        let c = self.centroid_mm(height_mm, thickness_mm);
        let mean_d_mm = if self.on_inside {
            (parent_di_mm - 2.0 * c).max(100.0)
        } else {
            parent_di_mm + 2.0 * c
        };
        let circumference_m = std::f64::consts::PI * (mean_d_mm / 1000.0);
        if self.kg_per_m > 0.0 {
            circumference_m * self.kg_per_m * (rho_kg_m3 / 7850.0)
        } else {
            let area_m2 = self.area_mm2(height_mm, thickness_mm) / 1_000_000.0;
            circumference_m * area_m2 * rho_kg_m3
        }
    }
}

const fn default_tilt_angle_deg() -> f64 {
    90.0
}

fn default_elbow_radius_kind() -> String {
    "LR".to_string()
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
    /// 管口工艺用途（如 "物料入口" / "气相出口" / "人孔"，驱动管口表用途列）
    #[serde(default)]
    pub service_purpose: String,
    /// 补强型式（"" / "补强圈" / "整体锻管"）
    #[serde(default)]
    pub reinforce_type: String,
    /// 接管与壳体中心线夹角 α（度，默认 90° 正交）
    #[serde(default = "default_tilt_angle_deg")]
    pub tilt_angle_deg: f64,
    /// 90° 弯头曲率半径型式（"LR"=1.5D 长半径 / "SR"=1.0D 短半径）
    #[serde(default = "default_elbow_radius_kind")]
    pub elbow_radius_kind: String,
    /// 90° 弯头出口转向方位角 U（度）
    #[serde(default)]
    pub elbow_orient_deg: f64,
    /// 人孔回转盖开盖方向（"垂直左开" / "垂直右开" / "水平转臂"）
    #[serde(default)]
    pub manhole_open_dir: String,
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
            service_purpose: String::new(),
            reinforce_type: String::new(),
            tilt_angle_deg: default_tilt_angle_deg(),
            elbow_radius_kind: default_elbow_radius_kind(),
            elbow_orient_deg: 0.0,
            manhole_open_dir: String::new(),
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
        /// NB/T 47065.1 鞍座系列、固定/滑动端与垫板材料细部
        #[serde(default)]
        spec: SaddleDetailSpec,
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
        /// 换热管壁厚（mm，如 2.0 / 2.5；<= 0 时按 GB/T 151 自动推导默认壁厚）
        #[serde(default)]
        tube_wall_thickness_mm: f64,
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
        /// 型钢截面、规格型号与内外侧安装配置
        #[serde(default)]
        section: StiffeningRingSection,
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
        /// 指定方位角列表（度，高惠「角度表达式」如 `160*200*240*280`）；为空时按 `count` 周向均布。
        /// 非空时 `count` 应等于本列表长度（弹窗提交时保证）
        #[serde(default)]
        azimuths_deg: Vec<f64>,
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
        /// 塔盘起始编号（高惠「起始编号」，第 1 层塔盘的图面编号）
        #[serde(default = "default_tray_start_no")]
        tray_start_no: u32,
        /// 塔盘编号增加值（高惠「编号增加值」，可为负表示自上而下递减编号）
        #[serde(default = "default_tray_no_step")]
        tray_no_step: i32,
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
    /// 内部竖直中心立管与顶部分配罩（如 Φ325×8 L=1593 + Φ480×8 顶罩）
    CenterStandpipe,
    /// 内部螺旋导流曲线叶片（3 瓣 120° 均布空间螺旋面导流板）
    HelicalGuideVane,
}

impl InternalBaffleKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ImpingementPlate => "入口防冲板",
            Self::VortexBreaker => "出口破涡器",
            Self::DistributorPipe => "液体分布管",
            Self::CenterStandpipe => "中心立管与顶罩",
            Self::HelicalGuideVane => "螺旋导流曲线叶片",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 5] = [
        Self::ImpingementPlate,
        Self::VortexBreaker,
        Self::DistributorPipe,
        Self::CenterStandpipe,
        Self::HelicalGuideVane,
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

/// 解析高惠「角度表达式」：方位角以 `*` 分隔（也接受 `,` `，` `、` 与空白），如 `160*200*240*280`。
///
/// 空串返回空列表（表示按数量均布）；每个角度须为 [0, 360) 内的有限数且互不重复，最多 360 个。
pub fn parse_azimuth_expression(expr: &str) -> Result<Vec<f64>, String> {
    let mut out: Vec<f64> = Vec::new();
    for tok in expr
        .split(|c: char| c == '*' || c == ',' || c == '，' || c == '、' || c.is_whitespace())
        .filter(|s| !s.is_empty())
    {
        let a: f64 = tok
            .parse()
            .map_err(|_| format!("「{tok}」不是有效的角度数值"))?;
        if !a.is_finite() || !(0.0..360.0).contains(&a) {
            return Err(format!("方位角 {tok}° 须在 0~360°（不含 360°）范围内"));
        }
        if out.iter().any(|b| (b - a).abs() < 0.01) {
            return Err(format!("方位角 {tok}° 重复"));
        }
        out.push(a);
        if out.len() > 360 {
            return Err("方位角数量不得超过 360 个".to_string());
        }
    }
    Ok(out)
}

/// 把方位角列表格式化回高惠「角度表达式」（`*` 分隔，整数不带小数）
#[must_use]
pub fn format_azimuth_expression(azimuths_deg: &[f64]) -> String {
    azimuths_deg
        .iter()
        .map(|a| {
            if (a - a.round()).abs() < 1e-9 {
                format!("{a:.0}")
            } else {
                format!("{a}")
            }
        })
        .collect::<Vec<_>>()
        .join("*")
}

const fn default_tray_start_no() -> u32 {
    1
}

const fn default_tray_no_step() -> i32 {
    1
}

/// 第 `layer_index` 层（0 起）塔盘的图面编号：`start + index × step`，结果不小于 0
#[must_use]
pub fn tray_number(start_no: u32, step: i32, layer_index: u32) -> i64 {
    (i64::from(start_no) + i64::from(layer_index) * i64::from(step)).max(0)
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

/// 按 GB/T 151-2014 推导换热管有效壁厚（mm）
///
/// 当 `wall_thickness_mm > 0.0` 时采用用户指定壁厚并限制在 `[0.5, tube_od_mm * 0.4]`；
/// 当 `wall_thickness_mm <= 0.0`（如旧版 `.pvdoc` 未记录该字段）时自动回退默认壁厚：
/// Φ19 及以上常用规格默认 2.0 mm（如 Φ19×2、Φ25×2），细径管按 ~10% 外径缩放并保底 0.8 mm。
#[must_use]
pub fn effective_tube_wall_thickness_mm(tube_od_mm: f64, wall_thickness_mm: f64) -> f64 {
    let od = tube_od_mm.max(2.0);
    let max_wall = (od * 0.4).max(0.5);
    if wall_thickness_mm > 0.0 && wall_thickness_mm.is_finite() {
        wall_thickness_mm.clamp(0.5, max_wall)
    } else if od >= 19.0 {
        2.0_f64.min(max_wall)
    } else {
        (od * 0.1).clamp(0.8, 2.0).min(max_wall)
    }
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
                spec,
                ..
            } => {
                let st = if spec.saddle_type.trim().is_empty() { "BI" } else { spec.saddle_type.trim() };
                let end = if spec.is_sliding { "S" } else { "F" };
                let tr = if spec.is_transport_saddle { " [运输鞍座]" } else { "" };
                format!("NB/T 47065.1-2018 {st}-{end} H={center_height_mm:.0} {wrap_angle_deg:.0}°{tr}")
            }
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
                tube_wall_thickness_mm,
                pitch_mm,
                length_mm,
                baffle_count,
                tie_rod_count,
                ..
            } => {
                let wt = effective_tube_wall_thickness_mm(*tube_od_mm, *tube_wall_thickness_mm);
                format!(
                    "{}({}) Φ{tube_od_mm:.0}×{wt:.1}×L{length_mm:.0} P={pitch_mm:.0} {baffle_count}折流板 {tie_rod_count}拉杆",
                    bundle_kind.label(),
                    layout_pattern.label()
                )
            }
            Self::SphereColumns {
                count,
                column_od_mm,
                ..
            } => format!("赤道支柱 Φ{column_od_mm:.0} ×{count}"),
            Self::StiffeningRing {
                height_mm,
                thickness_mm,
                section,
                ..
            } => {
                let model = if section.section_model.trim().is_empty() {
                    format!("-{height_mm:.0}×{thickness_mm:.0}")
                } else {
                    section.section_model.trim().to_string()
                };
                let side = if section.on_inside { "内" } else { "外" };
                format!("加强圈 {model} ({side})")
            }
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
                azimuths_deg,
            } => {
                if azimuths_deg.is_empty() {
                    format!("预焊件 {clip_width_mm:.0}×{clip_height_mm:.0} ×{count} @{latitude_deg:+.0}°")
                } else {
                    format!(
                        "预焊件 {clip_width_mm:.0}×{clip_height_mm:.0} ×{count} @{latitude_deg:+.0}° 方位 {}",
                        format_azimuth_expression(azimuths_deg)
                    )
                }
            }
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

/// 装配点自定义右手局部坐标基（1:1 承接高惠 GHPV `ax3_Dir` / `ax3_XDir` 等任意空间方向）
///
/// 约定：
/// - `axis_dir` 为主构件链生长方向（局部 `+Z`）；
/// - `zero_angle_dir` 为接管/附件 0° 基准方向（局部 `+X`，与 `axis_dir` 正交）；
/// - 局部 `+Y`（90° 方向）由右手定则 `axis_dir × zero_angle_dir` 确定。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AssemblyFrame {
    /// 主轴延伸方向向量（局部 +Z）
    pub axis_dir: [f64; 3],
    /// 周向 0° 基准方向向量（局部 +X）
    pub zero_angle_dir: [f64; 3],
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
    /// 可选自定义右手局部坐标基（非标准立/卧姿态如反向立式 -Z、水平偏角卧式等）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_frame: Option<AssemblyFrame>,
    /// 首尾顺接的主构件链
    pub main_chain: Vec<MainComponent>,
}

fn vec3_normalize(v: [f64; 3]) -> Option<[f64; 3]> {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len.is_finite() && len > 1e-9 {
        Some([v[0] / len, v[1] / len, v[2] / len])
    } else {
        None
    }
}

fn vec3_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vec3_cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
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

    /// 计算装配点在世界坐标系下的右手正交基 `(local_x_0deg, local_y_90deg, local_z_axis)`
    ///
    /// - 标准立式：`X=(1,0,0), Y=(0,1,0), Z=(0,0,1)`
    /// - 标准卧式：`X=(0,0,1)[正上方0°], Y=(0,-1,0)[前侧90°], Z=(1,0,0)[向右轴向]`
    /// - 若存在有效 `custom_frame`，按 Gram-Schmidt 正交化并由右手定则 `Y = Z × X` 构成严格正交基。
    #[must_use]
    pub fn world_axes(&self) -> ([f64; 3], [f64; 3], [f64; 3]) {
        if let Some(frame) = self.custom_frame
            && let Some(z) = vec3_normalize(frame.axis_dir)
        {
            let proj = vec3_dot(frame.zero_angle_dir, z);
            let x_orth = [
                frame.zero_angle_dir[0] - proj * z[0],
                frame.zero_angle_dir[1] - proj * z[1],
                frame.zero_angle_dir[2] - proj * z[2],
            ];
            let x = vec3_normalize(x_orth).unwrap_or_else(|| {
                let fallback = if z[2].abs() < 0.9 {
                    [0.0, 0.0, 1.0]
                } else {
                    [1.0, 0.0, 0.0]
                };
                let p = vec3_dot(fallback, z);
                vec3_normalize([
                    fallback[0] - p * z[0],
                    fallback[1] - p * z[1],
                    fallback[2] - p * z[2],
                ])
                .unwrap_or([1.0, 0.0, 0.0])
            });
            let y = vec3_cross(z, x);
            return (x, y, z);
        }
        match self.orientation {
            Orientation::Vertical => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            Orientation::Horizontal => ([0.0, 0.0, 1.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
            Orientation::Tilted { yaw_deg, pitch_deg } => {
                let (sy, cy) = yaw_deg.to_radians().sin_cos();
                let (sp, cp) = pitch_deg.to_radians().sin_cos();
                // 等价于 Rz(yaw) * Ry(pitch) 的三列
                let x = [cy * cp, sy * cp, -sp];
                let y = [-sy, cy, 0.0];
                let z = [cy * sp, sy * sp, cp];
                (x, y, z)
            }
        }
    }

    /// 导出至高惠 GHPV `document.json` 所需的 `(ax3_Dir, ax3_XDir)` 向量对
    ///
    /// 对齐高惠实测约定：
    /// - 立式（`|dir.z| > 0.7`）：`ax3_Dir = local_z`，`ax3_XDir = local_x`（0° 方向）
    /// - 卧式/水平面（`|dir.z| <= 0.7`）：`ax3_Dir = local_z`，`ax3_XDir = -local_y`（270°/+Y，使得 `ax3_Dir × ax3_XDir = local_x` 指向正上方 0°）
    #[must_use]
    pub fn ghpv_ax3_vectors(&self) -> ([f64; 3], [f64; 3]) {
        let (x, y, z) = self.world_axes();
        if z[2].abs() > 0.7 {
            (z, x)
        } else {
            (z, [-y[0], -y[1], -y[2]])
        }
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

/// 主构件工程计算几何与统计快照（单重、容积、内外表面积、质心偏移、下料展开长）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
pub struct ComponentComputedSnapshot {
    /// 净重/单重（kg）
    #[serde(default)]
    pub weight_kg: f64,
    /// 内部容积（m³）
    #[serde(default)]
    pub internal_volume_m3: f64,
    /// 外表面积（m²）
    #[serde(default)]
    pub outer_area_m2: f64,
    /// 内表面积（m²）
    #[serde(default)]
    pub inner_area_m2: f64,
    /// 质心距起始截面偏移（mm）
    #[serde(default)]
    pub cg_offset_mm: f64,
    /// 筒节/板材下料展开长度（mm）
    #[serde(default)]
    pub unfold_length_mm: f64,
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

    /// 删除指定构件节点（主构件或附属件，同时清理关联复层/设计条件/平台细部元数据）
    pub fn delete_node(&mut self, id: NodeId) -> bool {
        for ap in &mut self.assemblies {
            let before = ap.main_chain.len();
            ap.main_chain.retain(|m| m.id != id);
            if ap.main_chain.len() != before {
                self.clear_node_extra_specs(id);
                self.dirty = true;
                return true;
            }
            for mc in &mut ap.main_chain {
                let abefore = mc.attachments.len();
                mc.attachments.retain(|a| a.id != id);
                if mc.attachments.len() != abefore {
                    self.clear_node_extra_specs(id);
                    self.dirty = true;
                    return true;
                }
            }
        }
        false
    }

    fn clear_node_extra_specs(&mut self, id: NodeId) {
        self.meta.extra_params.remove(&format!("__clad.{id}"));
        self.meta.extra_params.remove(&format!("__dcond.{id}"));
        self.meta.extra_params.remove(&format!("__plat.{id}"));
        self.meta.extra_params.remove(&format!("__subhide.{id}"));
        self.meta.extra_params.remove(&format!("__std.{id}"));
    }

    /// 读取构件当前隐藏的子零件键列表（例如接管的 `管法兰`、`垫片`、`螺柱/螺母组`、`补强圈`）
    #[must_use]
    pub fn hidden_subparts_for(&self, node_id: NodeId) -> Vec<String> {
        self.meta
            .extra_params
            .get(&format!("__subhide.{node_id}"))
            .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
            .unwrap_or_default()
    }

    /// 判断某构件的指定子零件是否处于可见状态
    #[must_use]
    pub fn is_subpart_visible(&self, node_id: NodeId, sub_key: &str) -> bool {
        !self
            .hidden_subparts_for(node_id)
            .iter()
            .any(|k| k == sub_key)
    }

    /// 设置某构件指定子零件的显隐状态
    pub fn set_subpart_visible(&mut self, node_id: NodeId, sub_key: &str, visible: bool) {
        let key = format!("__subhide.{node_id}");
        let mut hidden = self.hidden_subparts_for(node_id);
        if visible {
            hidden.retain(|k| k != sub_key);
        } else if !hidden.iter().any(|k| k == sub_key) {
            hidden.push(sub_key.to_string());
        }
        if hidden.is_empty() {
            self.meta.extra_params.remove(&key);
        } else if let Ok(json) = serde_json::to_string(&hidden) {
            self.meta.extra_params.insert(key, json);
        }
        self.dirty = true;
    }

    /// 切换某构件指定子零件的显隐状态，返回切换后的可见性
    pub fn toggle_subpart_visible(&mut self, node_id: NodeId, sub_key: &str) -> bool {
        let next = !self.is_subpart_visible(node_id, sub_key);
        self.set_subpart_visible(node_id, sub_key, next);
        next
    }

    /// 清空指定构件的所有子零件隐藏标记
    pub fn clear_hidden_subparts_for(&mut self, node_id: NodeId) {
        if self
            .meta
            .extra_params
            .remove(&format!("__subhide.{node_id}"))
            .is_some()
        {
            self.dirty = true;
        }
    }

    /// 清空全部构件的子零件隐藏标记
    pub fn clear_all_hidden_subparts(&mut self) {
        let keys: Vec<String> = self
            .meta
            .extra_params
            .keys()
            .filter(|k| k.starts_with("__subhide."))
            .cloned()
            .collect();
        if !keys.is_empty() {
            for k in keys {
                self.meta.extra_params.remove(&k);
            }
            self.dirty = true;
        }
    }

    /// 判断文档中是否存在任意被隐藏的主构件、附属件或子零件
    #[must_use]
    pub fn has_any_hidden(&self) -> bool {
        for ap in &self.assemblies {
            for mc in &ap.main_chain {
                if !mc.visual.visible {
                    return true;
                }
                for att in &mc.attachments {
                    if !att.visual.visible {
                        return true;
                    }
                }
            }
        }
        self.meta
            .extra_params
            .keys()
            .any(|k| k.starts_with("__subhide."))
    }

    /// 获取主构件类型的默认执行标准
    #[must_use]
    pub fn default_standard_for_main(kind: &MainComponentKind) -> String {
        match kind {
            MainComponentKind::Cylinder { .. }
            | MainComponentKind::Cone { .. }
            | MainComponentKind::FlatCover { .. } => "GB/T 150.3-2024".to_string(),
            MainComponentKind::EllipticalHead { standard, .. }
            | MainComponentKind::SphericalDishedHead { standard, .. } => {
                if standard.trim().is_empty() {
                    "GB/T 25198-2023".to_string()
                } else {
                    standard.clone()
                }
            }
            MainComponentKind::EquipmentFlange { .. } => "NB/T 47021-2012".to_string(),
            MainComponentKind::Gasket { .. } => "NB/T 47024-2012".to_string(),
            MainComponentKind::Tubesheet { .. } => "GB/T 151-2014".to_string(),
            MainComponentKind::SphereShell { .. } => "GB/T 12337-2014".to_string(),
            MainComponentKind::Skirt { .. } => "NB/T 47041-2014".to_string(),
            MainComponentKind::TankBottom { .. } | MainComponentKind::TankRoof { .. } => {
                "NB/T 47003.1-2022".to_string()
            }
            MainComponentKind::ExpansionJoint { standard, .. } => {
                if standard.trim().is_empty() {
                    "GB/T 16749-2018".to_string()
                } else {
                    standard.clone()
                }
            }
        }
    }

    /// 获取附属件类型的默认执行标准
    #[must_use]
    pub fn default_standard_for_attachment(kind: &AttachmentKind) -> String {
        match kind {
            AttachmentKind::Nozzle {
                is_manhole,
                flange_spec,
                ..
            } => {
                if !flange_spec.standard.trim().is_empty() {
                    flange_spec.standard.clone()
                } else if *is_manhole {
                    "HG/T 21515-2014".to_string()
                } else {
                    "HG/T 20592-2009".to_string()
                }
            }
            AttachmentKind::Saddle { .. } => "NB/T 47065.1-2018".to_string(),
            AttachmentKind::SupportLeg { .. } => "NB/T 47065.2-2018".to_string(),
            AttachmentKind::SupportLug { .. } => "NB/T 47065.3-2018".to_string(),
            AttachmentKind::BracketSupport { .. } => "NB/T 47065.4-2018".to_string(),
            AttachmentKind::TubeBundle { .. } => "GB/T 151-2014".to_string(),
            AttachmentKind::SphereColumns { .. } => "GB/T 12337-2014".to_string(),
            AttachmentKind::StiffeningRing { .. } => "GB/T 150.3-2024".to_string(),
            AttachmentKind::Platform { .. } => "HG/T 21543-2018".to_string(),
            AttachmentKind::Ladder { is_spiral, .. } => {
                if *is_spiral {
                    "HG/T 21543-2018".to_string()
                } else {
                    "GB 4053.1-2009".to_string()
                }
            }
            AttachmentKind::PreWeldClip { .. } => "HG/T 21574-2018".to_string(),
            AttachmentKind::LiftingLug { .. } => "HG/T 21574-2018".to_string(),
            AttachmentKind::SightGlass { .. } => "NB/T 47017-2011".to_string(),
            AttachmentKind::TowerInternal { .. } => "NB/T 47041-2014".to_string(),
            AttachmentKind::NameplateAndGround { .. } => "TSG 21-2016".to_string(),
            AttachmentKind::LevelGauge { .. } => "HG/T 21584-2016".to_string(),
            AttachmentKind::Handhole { .. } => "HG/T 21529-2014".to_string(),
            AttachmentKind::InsulationSupportRing { .. } => "SH/T 3098-2011".to_string(),
            AttachmentKind::HelicalStrake { .. } => "NB/T 47041-2014".to_string(),
            AttachmentKind::InternalBaffleOrPipe { .. } => "HG/T 20583-2020".to_string(),
            AttachmentKind::SafetyReliefDevice { .. } => "GB/T 12243-2021".to_string(),
            AttachmentKind::ExternalJacketOrCoil { .. } => "HG/T 20582-2020".to_string(),
            AttachmentKind::AgitatorAssembly { .. } => "HG/T 20569-2013".to_string(),
            AttachmentKind::BreatherAndArrestor { .. } => "SY/T 0511.1-2010".to_string(),
            AttachmentKind::CathodicAnode { .. } => "GB/T 4948-2002".to_string(),
            AttachmentKind::DrainAndVentSet { .. } => "HG/T 20592-2009".to_string(),
        }
    }

    /// 读取任意主构件或附属件的有效执行标准（优先取用户自定义覆盖，否则取原生/默认标准）
    #[must_use]
    pub fn effective_standard(&self, node_id: NodeId) -> String {
        if let Some(custom) = self.meta.extra_params.get(&format!("__std.{node_id}"))
            && !custom.trim().is_empty()
        {
            return custom.clone();
        }
        for ap in &self.assemblies {
            for mc in &ap.main_chain {
                if mc.id == node_id {
                    return Self::default_standard_for_main(&mc.kind);
                }
                for att in &mc.attachments {
                    if att.id == node_id {
                        return Self::default_standard_for_attachment(&att.kind);
                    }
                }
            }
        }
        String::new()
    }

    /// 设置任意主构件或附属件的执行标准（并同步写入原生 `standard` 字段）
    pub fn set_component_standard(&mut self, node_id: NodeId, standard: &str) -> bool {
        let trimmed = standard.trim();
        let mut found = false;
        for ap in &mut self.assemblies {
            for mc in &mut ap.main_chain {
                if mc.id == node_id {
                    found = true;
                    match &mut mc.kind {
                        MainComponentKind::EllipticalHead { standard: cur_std, .. }
                        | MainComponentKind::SphericalDishedHead { standard: cur_std, .. }
                        | MainComponentKind::ExpansionJoint { standard: cur_std, .. } => {
                            cur_std.clear();
                            cur_std.push_str(trimmed);
                        }
                        _ => {}
                    }
                    break;
                }
                for att in &mut mc.attachments {
                    if att.id == node_id {
                        found = true;
                        if let AttachmentKind::Nozzle { flange_spec, .. } = &mut att.kind
                            && (trimmed.contains("20592")
                                || trimmed.contains("20615")
                                || trimmed.contains("20623")
                                || trimmed.contains("B16.5")
                                || trimmed.contains("47021")
                                || trimmed.contains("47022")
                                || trimmed.contains("47023"))
                        {
                            flange_spec.standard = trimmed.to_string();
                        }
                        break;
                    }
                }
                if found {
                    break;
                }
            }
            if found {
                break;
            }
        }
        if !found {
            return false;
        }
        let key = format!("__std.{node_id}");
        if trimmed.is_empty() {
            self.meta.extra_params.remove(&key);
        } else {
            self.meta.extra_params.insert(key, trimmed.to_string());
        }
        self.dirty = true;
        true
    }

    /// 读取构件复合板/堆焊复层规格（未设置时返回默认禁用）
    #[must_use]
    pub fn get_clad(&self, node_id: NodeId) -> CladSpec {
        self.meta
            .extra_params
            .get(&format!("__clad.{node_id}"))
            .and_then(|s| serde_json::from_str::<CladSpec>(s).ok())
            .unwrap_or_default()
    }

    /// 写入构件复合板/堆焊复层规格
    pub fn set_clad(&mut self, node_id: NodeId, spec: &CladSpec) {
        let key = format!("__clad.{node_id}");
        if !spec.enabled {
            self.meta.extra_params.remove(&key);
        } else if let Ok(json) = serde_json::to_string(spec) {
            self.meta.extra_params.insert(key, json);
        }
        self.dirty = true;
    }

    /// 读取主构件的只读工程汇总快照（单重、容积、内外表面积、距起始焊缝线质心、下料展开长）
    #[must_use]
    pub fn get_computed_snapshot(&self, node_id: NodeId) -> Option<ComponentComputedSnapshot> {
        self.meta
            .extra_params
            .get(&format!("__snap.{node_id}"))
            .and_then(|s| serde_json::from_str::<ComponentComputedSnapshot>(s).ok())
    }

    /// 写入主构件的工程汇总快照（用于快速汇总与历史重量偏差对比）
    pub fn set_computed_snapshot(&mut self, node_id: NodeId, snap: &ComponentComputedSnapshot) {
        if let Ok(json) = serde_json::to_string(snap) {
            self.meta.extra_params.insert(format!("__snap.{node_id}"), json);
        }
    }

    /// 读取构件级设计条件（未设置时自动继承项目总工况）
    #[must_use]
    pub fn get_design_cond(&self, node_id: NodeId) -> ComponentDesignCondition {
        self.meta
            .extra_params
            .get(&format!("__dcond.{node_id}"))
            .and_then(|s| serde_json::from_str::<ComponentDesignCondition>(s).ok())
            .unwrap_or_else(|| ComponentDesignCondition::from_project_meta(&self.meta))
    }

    /// 写入构件级设计条件
    pub fn set_design_cond(&mut self, node_id: NodeId, cond: &ComponentDesignCondition) {
        let key = format!("__dcond.{node_id}");
        if !cond.override_enabled {
            self.meta.extra_params.remove(&key);
        } else if let Ok(json) = serde_json::to_string(cond) {
            self.meta.extra_params.insert(key, json);
        }
        self.dirty = true;
    }

    /// 读取 HG/T 21543 平台托架与绝热细部规格
    #[must_use]
    pub fn get_platform_spec(&self, node_id: NodeId) -> PlatformDetailSpec {
        self.meta
            .extra_params
            .get(&format!("__plat.{node_id}"))
            .and_then(|s| serde_json::from_str::<PlatformDetailSpec>(s).ok())
            .unwrap_or_default()
    }

    /// 写入 HG/T 21543 平台托架与绝热细部规格
    pub fn set_platform_spec(&mut self, node_id: NodeId, spec: &PlatformDetailSpec) {
        let key = format!("__plat.{node_id}");
        if let Ok(json) = serde_json::to_string(spec) {
            self.meta.extra_params.insert(key, json);
        }
        self.dirty = true;
    }

    /// 读取当前文档的企业数据配置（优先取文档内保存值，缺失字段回退默认企业配置）
    #[must_use]
    pub fn enterprise_profile(&self) -> EnterpriseProfile {
        let mut prof = self
            .meta
            .extra_params
            .get("__enterprise")
            .and_then(|s| serde_json::from_str::<EnterpriseProfile>(s).ok())
            .unwrap_or_default();
        if !self.meta.company_name.trim().is_empty() && prof.company_name.trim().is_empty() {
            prof.company_name = self.meta.company_name.clone();
        }
        prof
    }

    /// 将企业数据配置写入当前文档并同步 `company_name` / `design_code`
    pub fn set_enterprise_profile(&mut self, prof: &EnterpriseProfile) {
        if let Ok(json) = serde_json::to_string(prof) {
            self.meta.extra_params.insert("__enterprise".to_string(), json);
        }
        if !prof.company_name.trim().is_empty() {
            self.meta.company_name = prof.company_name.trim().to_string();
        }
        if !prof.default_design_code.trim().is_empty() && self.meta.design_code.trim().is_empty() {
            self.meta.design_code = prof.default_design_code.trim().to_string();
        }
        self.dirty = true;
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
    /// 高惠「角度表达式」：`*`/逗号分隔、空串表示均布、越界/重复/非数值报错、可回写
    #[test]
    fn azimuth_expression_parses_validates_and_round_trips() {
        assert_eq!(parse_azimuth_expression("160*200*240*280"), Ok(vec![160.0, 200.0, 240.0, 280.0]));
        assert_eq!(parse_azimuth_expression(" 0, 90，180、270 "), Ok(vec![0.0, 90.0, 180.0, 270.0]));
        assert_eq!(parse_azimuth_expression(""), Ok(Vec::new()));
        assert!(parse_azimuth_expression("90*360").is_err());
        assert!(parse_azimuth_expression("-10").is_err());
        assert!(parse_azimuth_expression("90*90").is_err());
        assert!(parse_azimuth_expression("90*abc").is_err());
        assert_eq!(format_azimuth_expression(&[160.0, 200.5]), "160*200.5");
    }

    /// 高惠「起始编号 + 编号增加值」：正向递增、反向递减与下限钳位
    #[test]
    fn tray_number_supports_ascending_descending_and_clamps_at_zero() {
        assert_eq!(tray_number(1, 1, 0), 1);
        assert_eq!(tray_number(1, 1, 9), 10);
        assert_eq!(tray_number(40, -1, 0), 40);
        assert_eq!(tray_number(40, -1, 39), 1);
        assert_eq!(tray_number(2, -1, 5), 0);
        assert_eq!(tray_number(1, 2, 3), 7);
    }

    use super::*;

    #[test]
    fn backward_compatible_deserialization_handles_color_rgba_and_pending_stage() {
        let json_part = r#"{"color_rgba": [198, 206, 214, 255], "visible": true}"#;
        let vis: Result<PartVisual, _> = serde_json::from_str(json_part);
        assert!(vis.is_ok());
        if let Ok(v) = vis {
            assert_eq!(v.r, 198);
            assert_eq!(v.g, 206);
            assert_eq!(v.b, 214);
            assert_eq!(v.alpha, 255);
            assert!(v.visible);
        }

        let json_stage = r#""Pending""#;
        let st: Result<MfgStage, _> = serde_json::from_str(json_stage);
        assert!(st.is_ok());
        if let Ok(s) = st {
            assert_eq!(s, MfgStage::NotStarted);
        }

        let json_lining = r#"{"kind": "None", "thickness_mm": 0.0, "spark_test_kv": 0.0}"#;
        let lining: Result<LiningSpec, _> = serde_json::from_str(json_lining);
        assert!(lining.is_ok());
        if let Ok(l) = lining {
            assert!(!l.vent_hole);
            assert!(!l.extend_bolts);
        }
    }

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

    #[test]
    fn tube_wall_thickness_effective_and_serde_default() {
        assert!((effective_tube_wall_thickness_mm(25.0, 0.0) - 2.0).abs() < 1e-9);
        assert!((effective_tube_wall_thickness_mm(14.0, 0.0) - 1.4).abs() < 1e-9);
        assert!((effective_tube_wall_thickness_mm(25.0, 3.0) - 3.0).abs() < 1e-9);
        assert!((effective_tube_wall_thickness_mm(25.0, 20.0) - 10.0).abs() < 1e-9);

        let legacy_json = r#"{"TubeBundle":{"tube_od_mm":25.0,"pitch_mm":32.0,"length_mm":4000.0,"outer_limit_dia_mm":900.0,"baffle_count":6,"axial_start_mm":0.0}}"#;
        let parsed: Result<AttachmentKind, _> = serde_json::from_str(legacy_json);
        assert!(parsed.is_ok());
        if let Ok(AttachmentKind::TubeBundle { tube_od_mm, tube_wall_thickness_mm, .. }) = parsed {
            assert_eq!(tube_wall_thickness_mm, 0.0);
            assert!((effective_tube_wall_thickness_mm(tube_od_mm, tube_wall_thickness_mm) - 2.0).abs() < 1e-9);
        }
    }

    #[test]
    fn project_meta_default_and_ghpv_industry_defaults_populate_standards() {
        let mut meta = ProjectMeta::default();
        assert_eq!(
            meta.extra_params.get("焊接规程").map(String::as_str),
            Some("NB/T 47015-2023")
        );
        assert_eq!(
            meta.extra_params.get("油漆包装运输").map(String::as_str),
            Some("NB/T 10558-2021")
        );
        meta.extra_params
            .insert("基本风压Po(Pa)".to_string(), "850".to_string());
        meta.apply_ghpv_industry_defaults();
        assert_eq!(meta.corr_allow_a_mm, 3.0);
        assert_eq!(meta.weld_joint_efficiency, 1.0);
        assert_eq!(
            meta.extra_params.get("无损检测要求").map(String::as_str),
            Some("RT 100% | NB/T 47013.2-2015 AB级 II级合格")
        );
        // 既有风压设定不被覆盖
        assert_eq!(
            meta.extra_params.get("基本风压Po(Pa)").map(String::as_str),
            Some("850")
        );
        // 第二阶段高惠新增默认工程配置键完整到位
        assert_eq!(
            meta.extra_params.get("场地类别").map(String::as_str),
            Some("Ⅱ类")
        );
        assert_eq!(
            meta.extra_params.get("基本雪压(Pa)").map(String::as_str),
            Some("450")
        );
        assert_eq!(
            meta.extra_params.get("充装系数").map(String::as_str),
            Some("0.9")
        );
        assert_eq!(
            meta.extra_params.get("焊后热处理").map(String::as_str),
            Some("不需要")
        );
        assert_eq!(
            meta.extra_params.get("介质特性").map(String::as_str),
            Some("无毒不易爆")
        );
        assert!(
            meta.extra_params
                .get("安全技术规范")
                .is_some_and(|v| v.contains("TSG 21"))
        );
    }

    #[test]
    fn saddle_detail_spec_angle_deg_defaults_to_bottom_180_and_deserializes() {
        let def = SaddleDetailSpec::default();
        assert!((def.angle_deg - 180.0).abs() < 1e-9);
        let legacy_json = r#"{"saddle_type":"BI","is_sliding":true,"web_on_left":true,"repad_material":"Q345R","is_transport_saddle":false}"#;
        let parsed: Result<SaddleDetailSpec, _> = serde_json::from_str(legacy_json);
        assert!(parsed.is_ok());
        if let Ok(spec) = parsed {
            assert!((spec.angle_deg - 180.0).abs() < 1e-9);
        }
    }
}
