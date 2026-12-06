//! L1 压力容器三维装配点文档模型（Model + Data）
//!
//! 对齐 GHPV V2.1 的 `GHPV Document → 装配点(立/卧/斜) → 主构件链 → 附属件寄生树` 结构，
//! 并融合智能制造报工状态、特种防腐内衬工艺配方及 3D 检查点/批注能力。

mod attachment_std_fields;
mod attachments;
mod document;
pub mod enterprise_db;
pub mod policy;
pub mod presets;
pub mod skirt_chair;
pub mod spec;
mod specs;
pub mod tech_spec_access;
use attachments::default_true;
pub use attachments::{
    AttachmentKind, AxialDatum, CustomPartFeature, CustomPartShape, InternalBaffleKind, JacketKind,
    LegType, LiftingLugKind, SafetyReliefKind, SightGlassKind, TowerInternalKind, TubeBundleKind,
    TubeLayoutPattern, effective_tube_wall_thickness_mm, format_azimuth_expression,
    ladder_landing_levels, parse_azimuth_expression, tray_number,
};
pub use document::{
    AssemblyFrame, AssemblyPoint, Attachment, ComponentComputedSnapshot, MainComponent,
    NamedCheckpoint, PvDocument, ReviewNote, is_skirt_nested_bottom_head,
};
pub use pv_standards::{DimDeviation, StandardConformance, StandardDimOverride};
pub use specs::{
    AttachmentExtraSpec, CladSpec, ComponentDesignCondition, EnterpriseProfile, LadderDetailSpec,
    MainPartExtraMeta, MainPlacementOverride, NozzleFlangeSpec, PlatformDetailSpec,
    SaddleDetailSpec, SkirtChairSpec, StiffeningRingSection,
};
pub use tech_spec_access::{
    TechSpecKey, TechSpecMediumGroup, TechSpecMediumPhase, TechSpecValueError,
    parse_tech_spec_number,
};

pub use skirt_chair::{SkirtChairSteel, skirt_chair_steel, skirt_chair_steel_for_bolt};

pub use enterprise_db::{
    ComponentComplianceItem, EnterpriseAuditReport, EnterpriseDatabase, PVEDB_FORMAT_MAGIC,
    PVEDB_SCHEMA_VERSION, PersonnelCertRecord, ReusableAttachmentMember, ReusableComponentItem,
    ReusableComponentPayload, WeldingPqrRecord, current_ymd_string,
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

    /// 全系统统一内衬代号（PricingProfile 单价表键、报价明细、报表显示共用）
    ///
    /// 注意：标准件查表（如通气孔规格）使用 `standards_code()`，二者用途不同不可混用。
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::Ptfe => "PTFE",
            Self::Pfa => "PFA",
            Self::Fep => "FEP",
            Self::Po => "PO",
            Self::PpPe => "PP/PE",
            Self::Rubber => "Rubber",
            Self::ButylRubber => "ButylRubber",
            Self::GlassFlake => "GlassFlake",
        }
    }

    /// 标准件查表用代号（`pv-standards` 通气检漏孔规格表键）
    #[must_use]
    pub const fn standards_code(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Ptfe => Some("PTFE"),
            Self::Pfa => Some("PFA"),
            Self::Fep => Some("FEP"),
            Self::Po | Self::PpPe => Some("PO"),
            Self::Rubber | Self::ButylRubber => Some("RUBBER"),
            Self::GlassFlake => Some("GLASS_FLAKE"),
        }
    }

    /// 衬里密度（kg/m³）——委托 `pv-standards` 唯一真值表，禁止在本层另立数值
    ///
    /// `PpPe` 与 `pv_calc::lining_spec_to_system` 一致映射为 PP 档（910 kg/m³）。
    #[must_use]
    pub fn density_kg_m3(self) -> f64 {
        let code = match self {
            Self::None => "NONE",
            Self::Ptfe => "PTFE",
            Self::Pfa => "PFA",
            Self::Fep => "FEP",
            Self::Po => "PO",
            Self::PpPe => "PP",
            Self::Rubber => "RUBBER",
            Self::ButylRubber => "IIR",
            Self::GlassFlake => "GLASS_FLAKE",
        };
        pv_standards::lining_material_density_kg_m3(code).unwrap_or(0.0)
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

/// 设备主材预设（借鉴参考底模`mainmt`：先设定主壳体/接管/锻件/紧固件/垫片/支座默认材质，后续所有新建弹窗自动继承）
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
    /// 复合板覆层 / 堆焊耐蚀层默认材质（如 `S31603` / `S30408`；纯材设备为空）
    #[serde(default)]
    pub clad_layer: String,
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
            clad_layer: String::new(),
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
            clad_layer: String::new(),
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
            clad_layer: String::new(),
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
            clad_layer: String::new(),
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
            clad_layer: "S31603".to_string(),
        }
    }
}

/// 工程设计总参数（1:1 对齐 GHPV View 右侧 `工程参数` 表）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
// 结构级 default：旧 `.pvdoc` / `.ghpv` 无 v2.4.0 新增字段时仍能加载
#[serde(default)]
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
    /// 最高工作压力（MPa）；未录入时由 `working_pressure_mpa()` 回退旧键
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_pressure_mpa: Option<f64>,
    /// 最高工作温度（℃）；未录入时由 `working_temp_c()` 回退旧键
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_temp_c: Option<f64>,
    /// TSG 21 介质相态；未录入时由 `medium_phase()` 回退旧键
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub medium_phase: Option<TechSpecMediumPhase>,
    /// TSG 21 介质分组；未录入时由 `tsg21_medium_group()` 回退旧键
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tsg21_medium_group: Option<TechSpecMediumGroup>,
    /// 气密性 / 泄漏试验要求
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub leak_test: Option<String>,
    /// 保温材料（如岩棉 / 硅酸铝）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub insulation_material: Option<String>,
    /// 设计年限备注（如「15年（不含衬里）」）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub design_life_note: Option<String>,
    /// 监检说明（如「按压力容器设计制造，但不属于压力容器」）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supervision_note: Option<String>,
    /// 填料信息（材质 / 型号 / 装填高度）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filler_info: Option<String>,
    /// 设备默认管法兰标准代号（如 `HG/T 20592-2009` / `HG/T 20615-2009`）
    #[serde(default = "default_flange_standard_owned")]
    pub default_flange_standard: String,
    /// 设备默认公称压力（MPa，常用 `1.6`）
    #[serde(default = "default_pn_mpa_val")]
    pub default_pn_mpa: f64,
    /// 设备默认接管无缝钢管标准（如 `GB/T 8163-2018` / `GB/T 14976-2012`）
    #[serde(default = "default_pipe_standard_owned")]
    pub default_pipe_standard: String,
    /// 标高零点基准（裙座底面 / 下封头切线 `T.L.` / 卧式中心线）
    #[serde(default = "default_elevation_datum_owned")]
    pub elevation_datum: String,
    /// 场地基本风压 w₀（kPa，如 `0.55`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site_wind_pressure_kpa: Option<f64>,
    /// 抗震设防烈度（6..=9 度）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seismic_intensity: Option<u8>,
    /// 建筑场地类别（如 `"I"` / `"II"` / `"III"` / `"IV"`）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site_soil_class: Option<String>,
    /// 最低设计金属温度 MDMT（℃）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mdmt_c: Option<f64>,
    /// 自定义扩展属性键值对（兼容旧中文键与 GHPV 英文键，统一走 typed accessor）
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
            working_pressure_mpa: None,
            working_temp_c: None,
            medium_phase: None,
            tsg21_medium_group: None,
            leak_test: None,
            insulation_material: None,
            design_life_note: None,
            supervision_note: None,
            filler_info: None,
            default_flange_standard: default_flange_standard_owned(),
            default_pn_mpa: default_pn_mpa_val(),
            default_pipe_standard: default_pipe_standard_owned(),
            elevation_datum: default_elevation_datum_owned(),
            site_wind_pressure_kpa: None,
            seismic_intensity: None,
            site_soil_class: None,
            mdmt_c: None,
            extra_params: Self::default_engineering_extra_params(),
        }
    }
}

impl ProjectMeta {
    /// 返回吸收自参考底模 V2.1 行业实践的标准制造检验与环境载荷默认参数（标准中文键）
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

    /// 一键套用参考底模 V2.1 工业项目高频推荐工程规范（C=3mm / φ=1.0 / 100% RT II级合格）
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
            (
                "安全技术规范",
                "TSG 21-2016 《固定式压力容器安全技术监察规程》",
            ),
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
        /// 径向扩大 ΔD（mm）：内外径同时扩大的非标适配量，几何按扩径后内外径计算
        #[serde(default)]
        radial_expand_mm: f64,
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
        /// 螺栓座结构细部（NB/T 47041 / 参考底模 qzlsz.dat，持久化至 .pvdoc）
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

impl MainComponentKind {
    /// 构件名义壁厚 δn（mm），用于换材时按实际厚度查 GB/T 150.2 密度表；
    /// 无壁厚语义的构件（如设备法兰的总高为结构高度而非壁厚）返回 `None`
    #[must_use]
    pub fn nominal_thickness_mm(&self) -> Option<f64> {
        match self {
            Self::Cylinder { thickness_mm, .. }
            | Self::EllipticalHead { thickness_mm, .. }
            | Self::Cone { thickness_mm, .. }
            | Self::Gasket { thickness_mm, .. }
            | Self::Tubesheet { thickness_mm, .. }
            | Self::SphereShell { thickness_mm, .. }
            | Self::FlatCover { thickness_mm, .. }
            | Self::Skirt { thickness_mm, .. }
            | Self::TankRoof { thickness_mm, .. }
            | Self::SphericalDishedHead { thickness_mm, .. }
            | Self::ExpansionJoint { thickness_mm, .. } => Some(*thickness_mm),
            Self::TankBottom {
                plate_thickness_mm, ..
            } => Some(*plate_thickness_mm),
            Self::EquipmentFlange { .. } => None,
        }
    }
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
            Self::TankRoof {
                roof_kind: TankRoofKind::Dome,
                ..
            } => "储罐拱顶",
            Self::TankRoof {
                roof_kind: TankRoofKind::Cone,
                ..
            } => "储罐锥顶",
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
            } => {
                format!(
                    "椭圆封头 Di{inner_diameter_mm:.0}×{thickness_mm:.0}({min_formed_thickness_mm:.1})"
                )
            }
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
                radial_expand_mm,
            } => {
                if radial_expand_mm.abs() >= 0.05 {
                    format!(
                        "Φ{:.0}/Φ{:.0}×{thickness_mm:.1} ΔD{radial_expand_mm:+.0}",
                        outer_diameter_mm + radial_expand_mm,
                        inner_diameter_mm + radial_expand_mm
                    )
                } else {
                    format!("Φ{outer_diameter_mm:.0}/Φ{inner_diameter_mm:.0}×{thickness_mm:.1}")
                }
            }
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
            } => format!(
                "罐底 Φ{diameter_mm:.0} 中幅{plate_thickness_mm:.0}/边缘{annular_ring_thickness_mm:.0}"
            ),
            Self::TankRoof {
                diameter_mm,
                thickness_mm,
                roof_kind,
                rise_height_mm,
            } => format!(
                "{} Φ{diameter_mm:.0}×{thickness_mm:.0} 高{rise_height_mm:.0}",
                roof_kind.label()
            ),
            Self::SphericalDishedHead {
                head_kind,
                inner_diameter_mm,
                thickness_mm,
                crown_radius_mm,
                ..
            } => format!(
                "{}{inner_diameter_mm:.0}×{thickness_mm:.0} Ri={crown_radius_mm:.0}",
                head_kind.label()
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
            Self::TankBottom {
                plate_thickness_mm, ..
            } => *plate_thickness_mm,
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

    /// 垫片径向扩大后的有效内外径（`径扩后内外径`，供内核几何与 2D/BOM 消费；非垫片返回 `None`）
    #[must_use]
    pub fn gasket_effective_diameters_mm(&self) -> Option<(f64, f64)> {
        match self {
            Self::Gasket {
                inner_diameter_mm,
                outer_diameter_mm,
                radial_expand_mm,
                ..
            } => Some((
                inner_diameter_mm + radial_expand_mm,
                outer_diameter_mm + radial_expand_mm,
            )),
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
            Self::EllipticalHead { flipped, .. } | Self::SphericalDishedHead { flipped, .. } => {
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

fn default_flange_standard_owned() -> String {
    default_flange_standard_str().to_string()
}

const fn default_pn_mpa_val() -> f64 {
    1.6
}

fn default_pipe_standard_owned() -> String {
    "GB/T 8163-2018".to_string()
}

fn default_elevation_datum_owned() -> String {
    "下封头切线 T.L.".to_string()
}

impl PvDocument {
    /// 构件非标关键尺寸覆写侧表键前缀（存放在 `meta.extra_params` 下 `__std_ov.{id}`）
    pub const STANDARD_OVERRIDE_PREFIX: &'static str = "__std_ov.";

    /// 读取指定构件（主构件或附属件）的非标关键尺寸覆写与自定义图号
    #[must_use]
    pub fn get_standard_override(&self, id: NodeId) -> Option<StandardDimOverride> {
        self.meta
            .extra_params
            .get(&format!("{}{id}", Self::STANDARD_OVERRIDE_PREFIX))
            .and_then(|json| serde_json::from_str::<StandardDimOverride>(json).ok())
            .filter(|ov| !ov.is_empty())
    }

    /// 写入或清除指定构件的非标关键尺寸覆写（传入 `None` 或全空覆写将移除侧表键）
    pub fn set_standard_override(&mut self, id: NodeId, ov: Option<&StandardDimOverride>) {
        let key = format!("{}{id}", Self::STANDARD_OVERRIDE_PREFIX);
        match ov.filter(|o| !o.is_empty()) {
            Some(spec) => {
                if let Ok(json) = serde_json::to_string(spec) {
                    self.meta.extra_params.insert(key, json);
                }
            }
            None => {
                self.meta.extra_params.remove(&key);
            }
        }
        self.dirty = true;
    }

    /// 读取同一构件节点下特定子部件作用域（如 `"gasket"` / `"blind"` / `"elbow"`）的非标尺寸覆写，
    /// 避免管口下多个并存标准件误用主法兰覆写值
    #[must_use]
    pub fn get_sub_standard_override(
        &self,
        id: NodeId,
        scope: &str,
    ) -> Option<StandardDimOverride> {
        let sc = scope.trim();
        if sc.is_empty() {
            return self.get_standard_override(id);
        }
        self.meta
            .extra_params
            .get(&format!("{}{id}.{sc}", Self::STANDARD_OVERRIDE_PREFIX))
            .and_then(|json| serde_json::from_str::<StandardDimOverride>(json).ok())
            .filter(|ov| !ov.is_empty())
    }

    /// 写入或清除同一构件节点下特定子部件作用域（如 `"gasket"` / `"blind"` / `"elbow"`）的非标尺寸覆写
    pub fn set_sub_standard_override(
        &mut self,
        id: NodeId,
        scope: &str,
        ov: Option<&StandardDimOverride>,
    ) {
        let sc = scope.trim();
        if sc.is_empty() {
            self.set_standard_override(id, ov);
            return;
        }
        let key = format!("{}{id}.{sc}", Self::STANDARD_OVERRIDE_PREFIX);
        match ov.filter(|o| !o.is_empty()) {
            Some(spec) => {
                if let Ok(json) = serde_json::to_string(spec) {
                    self.meta.extra_params.insert(key, json);
                }
            }
            None => {
                self.meta.extra_params.remove(&key);
            }
        }
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// 参考底模「角度表达式」：`*`/逗号分隔、空串表示均布、越界/重复/非数值报错、可回写
    #[test]
    fn azimuth_expression_parses_validates_and_round_trips() {
        assert_eq!(
            parse_azimuth_expression("160*200*240*280"),
            Ok(vec![160.0, 200.0, 240.0, 280.0])
        );
        assert_eq!(
            parse_azimuth_expression(" 0, 90，180、270 "),
            Ok(vec![0.0, 90.0, 180.0, 270.0])
        );
        assert_eq!(parse_azimuth_expression(""), Ok(Vec::new()));
        assert!(parse_azimuth_expression("90*360").is_err());
        assert!(parse_azimuth_expression("-10").is_err());
        assert!(parse_azimuth_expression("90*90").is_err());
        assert!(parse_azimuth_expression("90*abc").is_err());
        assert_eq!(format_azimuth_expression(&[160.0, 200.5]), "160*200.5");
    }

    /// 参考底模「起始编号 + 编号增加值」：正向递增、反向递减与下限钳位
    #[test]
    fn tray_number_supports_ascending_descending_and_clamps_at_zero() {
        assert_eq!(tray_number(1, 1, 0), 1);
        assert_eq!(tray_number(1, 1, 9), 10);
        assert_eq!(tray_number(40, -1, 0), 40);
        assert_eq!(tray_number(40, -1, 39), 1);
        assert_eq!(tray_number(2, -1, 5), 0);
        assert_eq!(tray_number(1, 2, 3), 7);
    }

    /// E1 前置：名义壁厚提取覆盖带壁厚构件；设备法兰总高为结构高度，不得当作壁厚
    #[test]
    fn nominal_thickness_mm_extracts_wall_and_rejects_flange_height() {
        assert_eq!(
            MainComponentKind::Cylinder {
                inner_diameter_mm: 1000.0,
                thickness_mm: 34.0,
                length_mm: 2000.0,
            }
            .nominal_thickness_mm(),
            Some(34.0)
        );
        assert_eq!(
            MainComponentKind::TankBottom {
                diameter_mm: 8500.0,
                plate_thickness_mm: 8.0,
                annular_ring_thickness_mm: 10.0,
                slope_ratio: 0.015,
            }
            .nominal_thickness_mm(),
            Some(8.0)
        );
        assert_eq!(
            MainComponentKind::EquipmentFlange {
                inner_diameter_mm: 1000.0,
                outer_diameter_mm: 1140.0,
                height_mm: 130.0,
                bolt_count: 36,
                facing: "RF".to_string(),
                pn_mpa: 1.6,
                flipped: false,
            }
            .nominal_thickness_mm(),
            None,
            "设备法兰总高为结构高度，不得误作壁厚参与查表"
        );
    }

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

    /// E2 垫片径向扩展落模型：serde 往返保留 radial_expand_mm，旧数据缺省为 0
    #[test]
    fn gasket_radial_expand_round_trips_and_defaults_to_zero() -> Result<(), String> {
        let gasket = MainComponentKind::Gasket {
            inner_diameter_mm: 1010.0,
            outer_diameter_mm: 1080.0,
            thickness_mm: 6.0,
            radial_expand_mm: 8.0,
        };
        let json = serde_json::to_string(&gasket).map_err(|_| "序列化失败".to_string())?;
        assert!(
            json.contains("radial_expand_mm"),
            "序列化应携带径向扩大: {json}"
        );
        let back: MainComponentKind =
            serde_json::from_str(&json).map_err(|e| format!("反序列化失败: {e}"))?;
        let MainComponentKind::Gasket {
            radial_expand_mm, ..
        } = back
        else {
            return Err("应为垫片构件".to_string());
        };
        assert!((radial_expand_mm - 8.0).abs() < 1e-9);

        // 旧版 JSON 无该字段 → serde(default) 回退 0.0，有效直径等于基准直径
        let legacy = r#"{"Gasket": {"inner_diameter_mm": 600.0, "outer_diameter_mm": 660.0, "thickness_mm": 3.0}}"#;
        let legacy_kind: MainComponentKind =
            serde_json::from_str(legacy).map_err(|e| format!("旧数据反序列化失败: {e}"))?;
        let MainComponentKind::Gasket {
            radial_expand_mm, ..
        } = legacy_kind
        else {
            return Err("旧数据应为垫片构件".to_string());
        };
        assert!(radial_expand_mm.abs() < 1e-9);
        let Some((eff_in, eff_out)) = legacy_kind.gasket_effective_diameters_mm() else {
            return Err("有效直径应为 Some".to_string());
        };
        assert!((eff_in - 600.0).abs() < 1e-9);
        assert!((eff_out - 660.0).abs() < 1e-9);
        Ok(())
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
        let Some((
            cyl_id,
            MainComponentKind::Cylinder {
                thickness_mm,
                length_mm,
                ..
            },
        )) = cyl
        else {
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
        if let Ok(AttachmentKind::TubeBundle {
            tube_od_mm,
            tube_wall_thickness_mm,
            ..
        }) = parsed
        {
            assert_eq!(tube_wall_thickness_mm, 0.0);
            assert!(
                (effective_tube_wall_thickness_mm(tube_od_mm, tube_wall_thickness_mm) - 2.0).abs()
                    < 1e-9
            );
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
        // 第二阶段参考底模新增默认工程配置键完整到位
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

    /// E2 吊装细部：新字段序列化往返不丢值，旧版 JSON（无 5 字段）反序列化回退默认
    #[test]
    fn lifting_lug_detail_fields_round_trip_and_legacy_defaults() {
        let kind = AttachmentKind::LiftingLug {
            lug_kind: LiftingLugKind::PlateSide,
            count: 2,
            rated_load_ton: 10.0,
            axial_offset_mm: 1000.0,
            start_angle_deg: 45.0,
            projection_mm: 220.0,
            sling_angle_deg: 30.0,
            device_dn_mm: 2000.0,
            head_thk_mm: 18.0,
            pin_shaft_dia_mm: 72.0,
            head_kind_idx: 1,
        };
        let json = serde_json::to_string(&kind).unwrap_or_default();
        assert!(!json.is_empty(), "序列化不应失败");
        let back: Result<AttachmentKind, _> = serde_json::from_str(&json);
        assert!(
            back.as_ref().is_ok_and(|v| *v == kind),
            "吊装细部字段往返应保持一致"
        );

        // 旧版文档：5 字段缺失 → 反序列化回退（吊索角 0 / DN 0 / 封头厚 16 / 销轴 0 / 椭圆封头）
        let legacy_json = r#"{"LiftingLug":{"lug_kind":"PlateSide","count":2,"rated_load_ton":10.0,"axial_offset_mm":1000.0,"start_angle_deg":45.0,"projection_mm":220.0}}"#;
        let parsed: Result<AttachmentKind, _> = serde_json::from_str(legacy_json);
        assert!(parsed.is_ok(), "旧版吊耳 JSON 应可反序列化");
        if let Ok(AttachmentKind::LiftingLug {
            sling_angle_deg,
            device_dn_mm,
            head_thk_mm,
            pin_shaft_dia_mm,
            head_kind_idx,
            ..
        }) = parsed
        {
            assert!((sling_angle_deg - 0.0).abs() < 1e-9);
            assert!((device_dn_mm - 0.0).abs() < 1e-9);
            assert!((head_thk_mm - 16.0).abs() < 1e-9, "封头厚度旧档回退 16");
            assert!((pin_shaft_dia_mm - 0.0).abs() < 1e-9);
            assert_eq!(head_kind_idx, 0);
        }
    }

    /// 旧版 .pvdoc / ProjectMeta 缺省前置标准、标高基准与风震/MDMT字段时 100% 兼容反序列化
    #[test]
    fn test_legacy_pvdoc_deserializes_with_new_project_meta_defaults() -> Result<(), String> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let mut val = serde_json::to_value(&doc).map_err(|e| format!("序列化失败: {e}"))?;
        if let Some(meta_obj) = val.get_mut("meta").and_then(|m| m.as_object_mut()) {
            for key in [
                "default_flange_standard",
                "default_pn_mpa",
                "default_pipe_standard",
                "elevation_datum",
                "site_wind_pressure_kpa",
                "seismic_intensity",
                "site_soil_class",
                "mdmt_c",
            ] {
                meta_obj.remove(key);
            }
            if let Some(mp_obj) = meta_obj
                .get_mut("material_preset")
                .and_then(|p| p.as_object_mut())
            {
                mp_obj.remove("clad_layer");
            }
        }
        let json = serde_json::to_string(&val).map_err(|e| format!("转 JSON 失败: {e}"))?;
        let parsed: PvDocument =
            serde_json::from_str(&json).map_err(|e| format!("旧版 .pvdoc 反序列化失败: {e}"))?;
        assert_eq!(parsed.meta.default_flange_standard, "HG/T 20592-2009");
        assert!((parsed.meta.default_pn_mpa - 1.6).abs() < 1e-9);
        assert_eq!(parsed.meta.default_pipe_standard, "GB/T 8163-2018");
        assert_eq!(parsed.meta.elevation_datum, "下封头切线 T.L.");
        assert!(parsed.meta.site_wind_pressure_kpa.is_none());
        assert!(parsed.meta.seismic_intensity.is_none());
        assert!(parsed.meta.site_soil_class.is_none());
        assert!(parsed.meta.mdmt_c.is_none());
        assert!(parsed.meta.material_preset.clad_layer.is_empty());

        let node_id = doc.assemblies[0].main_chain[0].id;
        let ov = StandardDimOverride {
            outer_diameter_mm: Some(230.0),
            custom_drawing_no: Some("HY-FL-001".to_string()),
            ..Default::default()
        };
        doc.set_standard_override(node_id, Some(&ov));
        let got = doc
            .get_standard_override(node_id)
            .ok_or_else(|| "应可读回 StandardDimOverride".to_string())?;
        assert_eq!(got.outer_diameter_mm, Some(230.0));
        assert_eq!(got.custom_drawing_no.as_deref(), Some("HY-FL-001"));

        let gasket_ov = StandardDimOverride {
            outer_diameter_mm: Some(165.0),
            ..Default::default()
        };
        doc.set_sub_standard_override(node_id, "gasket", Some(&gasket_ov));
        assert_eq!(
            doc.get_sub_standard_override(node_id, "gasket")
                .and_then(|v| v.outer_diameter_mm),
            Some(165.0)
        );
        assert!(doc.get_sub_standard_override(node_id, "blind").is_none());
        assert_eq!(
            doc.get_standard_override(node_id)
                .and_then(|v| v.outer_diameter_mm),
            Some(230.0)
        );
        doc.set_sub_standard_override(node_id, "gasket", None);
        doc.set_standard_override(node_id, None);
        assert!(doc.get_standard_override(node_id).is_none());
        Ok(())
    }
}
