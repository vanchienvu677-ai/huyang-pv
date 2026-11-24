//! L4 中央引擎与统一命令注册表（Everything is a Command）
//!
//! 所有来自 GUI Ribbon、三段式弹窗、左侧树右键、命令面板 (`S`) 及未来 CLI/MCP/Server 的操作
//! 均通过 `EngineCommand` 进入单一事务通道，自动获得无限步 Undo/Redo、检查点与日志审计。

#![allow(clippy::collapsible_if)]

pub mod nozzle_schedule;
pub mod spec_builder;
pub mod selfcheck;
pub mod planner;

pub use pv_calc::{
    ChamberPlotPoint, CoilNozzleConflict, ComponentStrengthCheck, FlangeMatGroup, FormulaReport,
    FormulaSection, FormulaStep, InsulationPaintEstimate, IssueSeverity, LiftingLugCalcInput,
    LiftingLugCalcResult, LiftingLugEngine, LiftingLugGeometry, MAX_SLING_ANGLE_DEG,
    MaterialPropertyQueryResult,
    MediumHazardGroup, MediumPhase, NozzleReinforcementCheck, PIPE_SCHEDULE_TABLE,
    PipeScheduleRecord, SiloDesignInput, SiloDetailedInput, SiloDetailedResult, SiloEngine,
    StrengthCalcReport, StrengthEstimator, StrengthReportEngine, TowerWindSeismicEngine,
    TowerWindSeismicInput, TowerWindSeismicResult, check_coil_nozzle_avoidance,
    estimate_document_insulation_paint, list_gb150_materials, lookup_flange_mawp_20592,
    lookup_gb150_material, lookup_pipe_schedule, recommend_nozzle_projection_mm,
};
use pv_calc::{
    DocumentValidator, LadderPlatformPlanner, LiquidLevelResult, PressureTestEngine,
    PressureTestResult, SphericalTankEngine, SphericalTankInput, StorageTankDesignInput,
    StorageTankEngine, TowerPlatformBatchConfig, Tsg21ClassificationResult, Tsg21Classifier,
    ValidationIssue, WoundTubeEngine, WoundTubeInput, build_document_lining_card,
    document_max_level_mm, evaluate_document_lining_area, liquid_level_for_document,
};
pub use pv_export::dxf::sheet::{DrawingSheet, Entity2D, TextAlign};
pub use pv_export::{
    DrawingLanguage, DxfExportOptions, DxfTextEncoding, FabricationDxfOptions, FeaExportOptions,
    HtmlDeliveryOptions, PaperSize, PdmsExportOptions, ShellWeldSeamEntry, ShellWeldSeamReport,
    StepExportMode, StepExportOptions, StepUpAxis, analyze_shell_weld_seams,
};
use pv_export::{
    ExportBomRow, ExportBomTable, ExportTechSummary, export_dxf_r12, export_fabrication_dxf_r12,
    export_fea_inp_to_file, export_html_delivery_to_file, export_pdms_macro_to_file,
    export_step_ap214, export_visible_projection_dxf_r12,
};
pub use pv_fab_quote::{
    BomCategory, CappEngine, CappProcessCard, GrooveAreaBreakdown, GrooveParams, GrooveType,
    MaterialProcurementRow, NozzleGroupSummary, PricingProfile, QuoteEngine, QuoteReport,
    WeldClass, WeightSource, compute_groove_area, round_cent,
};
use pv_fab_quote::{FabQuoteError, WeldConsumableEngine};
use pv_storage::{load_pvdoc, save_ghpv, save_pvdoc};
pub use pv_kernel::{mesh_precision, set_mesh_precision};
use pv_kernel::{EvaluatedScene, evaluate_document};
use pv_lining::{LiningFabricationCard, VesselLiningAreaSummary};
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, CladSpec, ComponentDesignCondition,
    EnterpriseProfile, LiningSpec, MainComponent, MainComponentKind, MaterialPreset, MfgStage,
    MfgStatus, NamedCheckpoint, NodeId, Orientation, PartVisual, PlatformDetailSpec, ProjectMeta,
    PvDocument, ReviewNote, TubeBundleKind, TubeLayoutPattern, WorkMode, presets,
};
use pv_viewport::{DisplayMode, StandardView, ViewportState};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// 9 大 GHPV V2.1 Ribbon 主页签
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum RibbonTab {
    /// 开始
    Start,
    /// 主构件
    #[default]
    MainParts,
    /// 附属件
    Attachments,
    /// 换热器
    HeatExchanger,
    /// 梯子平台
    LadderPlatform,
    /// 料仓
    Silo,
    /// 储罐
    StorageTank,
    /// 球罐
    SphericalTank,
    /// 输出
    Export,
}

impl RibbonTab {
    /// 全部 9 大页签（严格 1:1 复刻 GHPV V2.1 截图顺序）
    pub const ALL: [Self; 9] = [
        Self::Start,
        Self::MainParts,
        Self::Attachments,
        Self::HeatExchanger,
        Self::LadderPlatform,
        Self::Silo,
        Self::StorageTank,
        Self::SphericalTank,
        Self::Export,
    ];

    /// 中文页签名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Start => "开始",
            Self::MainParts => "主构件",
            Self::Attachments => "附属件",
            Self::HeatExchanger => "换热器",
            Self::LadderPlatform => "梯子平台",
            Self::Silo => "料仓",
            Self::StorageTank => "储罐",
            Self::SphericalTank => "球罐",
            Self::Export => "输出",
        }
    }
}

/// 命令注册表条目（驱动 SolidCraft 式按 `S` 命令搜索面板与未来 MCP `list_commands`）
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RegisteredCommand {
    /// 规范命令 ID（如 `model.add_cylinder`）
    pub id: &'static str,
    /// 中文标题
    pub title: &'static str,
    /// 所属分组
    pub category: &'static str,
    /// 快捷键提示
    pub shortcut: &'static str,
    /// 简短说明
    pub description: &'static str,
    /// 是否出现在桌面命令面板。`false` = 仅供 API/MCP 消费的引擎级命令（面板未接线，进去就是死条目）
    #[serde(default = "palette_visible_default")]
    pub palette_visible: bool,
}

fn palette_visible_default() -> bool {
    true
}

/// 向导式建模设备类型（1:1 对齐高惠说明书 4.6 节）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum WizardEquipmentType {
    /// 立式压力容器（下封头 + 筒体 + 上封头 + 耳座）
    #[default]
    VerticalVessel,
    /// 卧式压力容器（左封头 + 筒体 + 右封头 + 双鞍座）
    HorizontalVessel,
    /// 塔式容器（裙座 + 下封头 + 多段筒体 + 上封头）
    Tower,
    /// 固定管板换热器 (BEM)
    FixedHeatExchanger,
    /// U 形管换热器 (BEU)
    UTubeHeatExchanger,
}

impl WizardEquipmentType {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::VerticalVessel => "立式容器",
            Self::HorizontalVessel => "卧式容器",
            Self::Tower => "塔式容器",
            Self::FixedHeatExchanger => "固定管板换热器 (BEM)",
            Self::UTubeHeatExchanger => "U形管换热器 (BEU)",
        }
    }

    /// 全部类型
    pub const ALL: [Self; 5] = [
        Self::VerticalVessel,
        Self::HorizontalVessel,
        Self::Tower,
        Self::FixedHeatExchanger,
        Self::UTubeHeatExchanger,
    ];
}

/// 向导式快速建模参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct EquipmentWizardSpec {
    /// 设备类型
    pub equipment_type: WizardEquipmentType,
    /// 设备位号（如 `V-201`、`E-102`、`T-301`）
    pub equipment_tag: String,
    /// 设备名称
    pub equipment_name: String,
    /// 主体材料牌号
    pub material: String,
    /// 主壳体内径 Di（mm）
    pub inner_diameter_mm: f64,
    /// 直筒总长 L（mm）
    pub shell_length_mm: f64,
    /// 主壳体壁厚 δn（mm）
    pub shell_thickness_mm: f64,
    /// 设计压力（MPa）
    pub design_pressure_mpa: f64,
    /// 设计温度（℃）
    pub design_temp_c: f64,
    /// 是否自动附带支座（鞍座/耳座/裙座）
    pub include_supports: bool,
}

impl Default for EquipmentWizardSpec {
    fn default() -> Self {
        Self {
            equipment_type: WizardEquipmentType::HorizontalVessel,
            equipment_tag: "V-201".to_string(),
            equipment_name: "卧式工艺储罐".to_string(),
            material: "Q345R".to_string(),
            inner_diameter_mm: 1600.0,
            shell_length_mm: 4000.0,
            shell_thickness_mm: 14.0,
            design_pressure_mpa: 1.0,
            design_temp_c: 120.0,
            include_supports: true,
        }
    }
}

/// 批量管口导入单行规格（对齐高惠说明书 4.6 节表格一次生成多个管口）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BatchNozzleSpec {
    /// 管口位号（如 `N1` / `M1`）
    pub name: String,
    /// 公称直径 DN（mm）
    pub dn_mm: f64,
    /// 外伸高度（mm，从壳体中心轴算起）
    pub projection_mm: f64,
    /// 接管壁厚（mm）
    pub wall_thickness_mm: f64,
    /// 轴向偏移（mm，距父主构件起点）
    pub axial_offset_mm: f64,
    /// 方位角（度）
    pub angle_deg: f64,
    /// 是否带补强圈
    pub has_repad: bool,
    /// 公称压力（MPa）
    pub pn_mpa: f64,
    /// 是否为人孔
    pub is_manhole: bool,
    /// 材料牌号
    pub material: String,
    /// 管法兰选型规格（标准/型式/密封面/Class等级）
    #[serde(default)]
    pub flange_spec: pv_model::NozzleFlangeSpec,
}

/// 智能解析管口表 CSV / Excel 制表符粘贴文本（自动跳过表头、支持中英文列、兼容 6~13 列）
///
/// 列顺序：`位号, DN, 外伸H, 壁厚, 轴向距, 方位角[, 补强1/0[, PN[, 材料[, 法兰标准[, 型式[, 密封面[, Class]]]]]]]`
#[must_use]
pub fn parse_nozzle_csv_text(
    text: &str,
    default_material: &str,
    default_proj_mm: f64,
) -> Vec<BatchNozzleSpec> {
    let mut out = Vec::new();
    let fallback_mat = if default_material.trim().is_empty() {
        "20#"
    } else {
        default_material.trim()
    };
    for raw_line in text.trim_start_matches('\u{feff}').lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let parts: Vec<&str> = line.split([',', '\t', ';']).map(str::trim).collect();
        if parts.len() < 2 || parts[0].is_empty() {
            continue;
        }
        // 自动跳过表头行（第 2 列无法解析为数字，如 "DN" / "公称直径"）
        let dn_raw = parts[1];
        let dn_clean = if dn_raw
            .get(..2)
            .is_some_and(|p| p.eq_ignore_ascii_case("dn"))
        {
            dn_raw[2..].trim()
        } else {
            dn_raw
        };
        let Ok(dn) = dn_clean.parse::<f64>() else {
            continue;
        };
        let proj = parts
            .get(2)
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(default_proj_mm);
        let wt = parts
            .get(3)
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(if dn >= 450.0 { 12.0 } else if dn >= 200.0 { 10.0 } else { 6.0 });
        let ax = parts
            .get(4)
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(500.0);
        let ang = parts
            .get(5)
            .and_then(|v| v.parse::<f64>().ok())
            .unwrap_or(0.0);
        let repad = parts.get(6).is_some_and(|v| {
            *v == "1" || *v == "是" || v.eq_ignore_ascii_case("true") || v.eq_ignore_ascii_case("y")
        });
        let pn = parts
            .get(7)
            .and_then(|v| {
                let cleaned = if v.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("pn")) {
                    v[2..].trim()
                } else {
                    *v
                };
                cleaned.parse::<f64>().ok()
            })
            .unwrap_or(1.6);
        let mat = parts
            .get(8)
            .filter(|s| !s.is_empty())
            .map(|s| (*s).to_string())
            .unwrap_or_else(|| fallback_mat.to_string());
        let mut flange_spec = pv_model::NozzleFlangeSpec::default();
        if let Some(std) = parts.get(9).filter(|s| !s.is_empty()) {
            flange_spec.standard = (*std).to_string();
        }
        if let Some(ft) = parts.get(10).filter(|s| !s.is_empty()) {
            flange_spec.flange_type = (*ft).to_string();
        }
        if let Some(fc) = parts.get(11).filter(|s| !s.is_empty()) {
            flange_spec.facing = (*fc).to_string();
        }
        if let Some(cl_raw) = parts.get(12).filter(|s| !s.is_empty()) {
            let cl_clean = cl_raw
                .trim_start_matches(|c: char| !c.is_ascii_digit())
                .trim();
            flange_spec.class_rating = cl_clean.parse::<u32>().ok();
        }
        let tag = parts[0].to_string();
        let is_mh = dn >= 450.0 || tag.starts_with('M') || tag.starts_with('m') || tag.contains("人孔");
        out.push(BatchNozzleSpec {
            name: tag,
            dn_mm: dn,
            projection_mm: proj,
            wall_thickness_mm: wt,
            axial_offset_mm: ax,
            angle_deg: ang,
            has_repad: repad || is_mh,
            pn_mpa: pn,
            is_manhole: is_mh,
            material: mat,
            flange_spec,
        });
    }
    out
}

/// 统一引擎动作（序列化兼容，为 CLI/MCP/Server 预留直通通道）
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub enum EngineCommand {
    /// 新建空白文档
    NewEmptyDocument,
    /// 加载预置设备文档
    OpenPreset {
        /// 模板键：`3e128` / `e205` / `aes` / `y101` / `v1101` / `tank` / `sphere` / `silo` / `wound`
        key: String,
    },
    /// 新增装配点（+ 加装配点）
    AddAssemblyPoint {
        /// 原点偏移（mm）
        origin_mm: [f64; 3],
        /// 姿态
        orientation: Orientation,
    },
    /// 切换装配点立/卧姿态
    ToggleOrientation {
        /// 装配点索引
        assembly_index: usize,
    },
    /// 向指定装配点末尾顺接主构件
    AppendMainComponent {
        /// 装配点索引
        assembly_index: usize,
        /// 构件名称
        name: String,
        /// 材料牌号
        material: String,
        /// 主构件参数
        kind: MainComponentKind,
        /// 视觉样式
        visual: PartVisual,
    },
    /// 更新已有主构件参数
    UpdateMainComponent {
        /// 目标节点 ID
        node_id: NodeId,
        /// 名称
        name: String,
        /// 材料
        material: String,
        /// 更新后的参数
        kind: MainComponentKind,
    },
    /// 向父主构件寄生挂载附属件
    AttachToMain {
        /// 父主构件节点 ID
        parent_main_id: NodeId,
        /// 名称/位号
        name: String,
        /// 材料
        material: String,
        /// 附属件参数
        kind: AttachmentKind,
        /// 视觉样式
        visual: PartVisual,
    },
    /// 删除节点
    DeleteNode {
        /// 节点 ID
        node_id: NodeId,
    },
    /// 翻转椭圆封头朝向
    FlipEllipticalHead {
        /// 节点 ID
        node_id: NodeId,
    },
    /// 更新构件显隐/配色/透明度
    SetPartVisual {
        /// 节点 ID
        node_id: NodeId,
        /// 新视觉配置
        visual: PartVisual,
    },
    /// 更新构件制造报工阶段（GHPV View 完工变绿）
    SetMfgStage {
        /// 节点 ID
        node_id: NodeId,
        /// 新工序状态
        stage: MfgStage,
    },
    /// 更新构件完整制造报工与质量追溯信息（工序/班组/炉批号/检验备注）
    UpdateMfgStatus {
        /// 节点 ID
        node_id: NodeId,
        /// 新制造报工记录
        mfg: MfgStatus,
    },
    /// 切换工作模式（设计 ↔ 智能车间制造）
    SetWorkMode {
        /// 目标工作模式
        mode: WorkMode,
    },
    /// 更新湖阳特种防腐内衬配方
    UpdateLining {
        /// 新内衬配置
        lining: LiningSpec,
    },
    /// 一键切换换热器 20,000 根万管压测模式
    ToggleStressTubeBundle,
    /// 添加 3D 审图批注
    AddReviewNote {
        /// 关联节点
        target_node: Option<NodeId>,
        /// 作者
        author: String,
        /// 批注正文
        content: String,
    },
    /// 切换批注销项状态
    ToggleNoteResolved {
        /// 批注 ID
        note_id: u64,
    },
    /// 保存命名检查点（SolidCraft `edit.checkpoint`）
    SaveCheckpoint {
        /// 快照标签
        label: String,
    },
    /// 恢复指定检查点
    RestoreCheckpoint {
        /// 检查点索引
        index: usize,
    },
    /// 全部构件恢复可见
    ShowAllParts,
    /// 仅隔离显示指定构件
    IsolatePart {
        /// 目标节点 ID
        node_id: NodeId,
    },
    /// 切换指定构件内部单个子零件的显隐状态
    ToggleSubPartVisible {
        /// 所属构件节点 ID
        node_id: NodeId,
        /// 子零件键名（如 `管法兰`/`垫片`/`垫板`）
        sub_key: String,
    },
    /// 单独隔离显示指定构件的单个子零件
    IsolateSubPart {
        /// 所属构件节点 ID
        node_id: NodeId,
        /// 目标子零件键名
        sub_key: String,
        /// 同构件下全部子零件键名（用于隐藏其余子零件）
        all_sub_keys: Vec<String>,
    },
    /// 更新任意主构件或附属件的执行标准
    SetComponentStandard {
        /// 目标节点 ID
        node_id: NodeId,
        /// 执行标准号（如 `GB/T 150.3-2024`）
        standard: String,
    },
    /// 一键随机高亮区分配色（GHPV V1.7 自动设置颜色）
    AutoAssignColors,
    /// 计算湖阳 14 列报价与焊材定额并写入文档报价缓存
    ComputeQuote {
        /// 可选临时覆写报价单价配置表（为空时使用文档当前配置表）
        profile_override: Option<PricingProfile>,
    },
    /// 更新文档当前生效的湖阳报价与焊材定额配置表
    UpdatePricingProfile {
        /// 新的厂内价格与焊材定额配置表
        profile: PricingProfile,
    },
    /// 检查并摘要汇报当前设备的 A/B/C/D/E 类焊缝总长与焊材消耗
    InspectWeldSummary,
    /// 导出 ISO 10303-21 STEP AP214 三维装配模型（支持中文属性树与万管复用/精简模式）
    ExportStep {
        /// 目标输出文件路径（如 `output/3E-128.stp`）
        path: String,
        /// STEP 导出配置
        options: StepExportOptions,
    },
    /// 导出 AutoCAD R12 (AC1009) 2D DXF 工程施工图
    ExportDxf {
        /// 目标输出文件路径（如 `output/3E-128.dxf`）
        path: String,
        /// DXF 导出配置
        options: DxfExportOptions,
    },
    /// 导出独立车间制造排板与开孔下料图 DXF（壳体/裙座按板宽分幅、纵环缝错缝、马鞍开孔与环板下料）
    ExportFabricationDxf {
        /// 目标输出文件路径（如 `output/Y-101_制造图.dxf`）
        path: String,
        /// 制造图导出配置
        options: FabricationDxfOptions,
    },
    /// 导出「当前可见构件」的正交投影轮廓 AC1009 DXF（对齐高惠手册 §3.9）
    ExportVisibleProjectionDxf {
        /// 目标输出文件路径（如 `output/3E-128_可见轮廓.dxf`）
        path: String,
        /// 字符编码策略
        encoding: DxfTextEncoding,
    },
    /// 将当前文档原子保存为 `.pvdoc` 或高惠 `.ghpv` 文件
    SaveDocument {
        /// 目标保存路径
        path: String,
    },
    /// 将当前文档导出为高惠 V2.1 兼容 `.ghpv` 工程归档包
    ExportGhpv {
        /// 目标 `.ghpv` 文件路径（如 `output/V-1101.ghpv`）
        path: String,
    },
    /// 从磁盘加载 `.pvdoc` 或高惠 `.ghpv` 文档并作为新标签页打开
    LoadDocument {
        /// 源 `.pvdoc` / `.ghpv` 文件路径
        path: String,
    },
    /// 批量生成多层塔器平台与交错直梯（HG/T 21543，10 秒批量 20 层）
    BatchAddTowerPlatforms {
        /// 父主构件节点 ID
        parent_main_id: NodeId,
        /// 层数（1..=24）
        levels: u32,
        /// 首层标高（mm）
        start_elevation_mm: f64,
        /// 层间距（mm）
        spacing_mm: f64,
        /// 平台走道宽度（mm）
        width_mm: f64,
    },
    /// 执行 GB 50341 常压储罐变壁厚与罐底排版快速校核
    RunStorageTankCalc {
        /// 储罐内径（mm）
        diameter_mm: f64,
        /// 罐壁总高（mm）
        total_height_mm: f64,
    },
    /// 执行 GB/T 12337 球形储罐壁厚与瓜瓣分带尺寸校核
    RunSphereTankCalc {
        /// 球壳内径（mm）
        inner_diameter_mm: f64,
        /// 设计压力（MPa）
        design_pressure_mpa: f64,
        /// 瓜瓣分带数（3 或 5）
        band_count: u32,
    },
    /// 执行工业料仓 Janssen 侧压力与仓壁厚度校核
    RunSiloCalc {
        /// 筒仓内径（mm）
        diameter_mm: f64,
        /// 直筒仓壁高（mm）
        cylinder_height_mm: f64,
        /// 卸料锥斗高（mm）
        hopper_height_mm: f64,
    },
    /// 导出有限元（FEA）中面壳单元前处理文件（ABAQUS `.inp` S4R）
    ExportFeaInp {
        /// 目标输出文件路径（如 `output/V-1101_midsurface.inp`）
        path: String,
        /// 抽中面网格划分配置
        options: FeaExportOptions,
    },
    /// SEC-27：导出 SW6-2011 结构化数据中转文件（JSON）
    ExportSw6Transfer {
        /// 目标输出文件路径（如 `output/V-1101_sw6_transfer.json`）
        path: String,
    },
    /// SEC-27：读入 SW6-2011 计算书输出（JSON）并与自研强度报告逐字段核对
    CrossCheckSw6 {
        /// SW6 计算书 JSON 文件路径
        sw6_json_path: String,
    },
    /// 导出 AVEVA PDMS / E3D 设备与管口配管提资宏脚本（`.mac`）
    ExportPdmsMacro {
        /// 目标输出文件路径（如 `output/3E-128.mac`）
        path: String,
        /// PDMS 导出配置
        options: PdmsExportOptions,
    },
    /// 导出配管专业管口提资表 CSV（供 SP3D / PDMS / 管道专业对接，对齐高惠手册 §3.9）
    ExportNozzleDataCsv {
        /// 目标输出文件路径（如 `output/3E-128_管口提资表.csv`）
        path: String,
    },
    /// 导出 GHPV View 风格零依赖离线 HTML 数字化交付看图包（`.html`）
    ExportHtmlDelivery {
        /// 目标输出文件路径（如 `output/3E-128_View.html`）
        path: String,
        /// HTML 交付包配置
        options: HtmlDeliveryOptions,
    },
    /// 一键打包导出全套工程与商务交付包（DXF + STEP + 强度计算书 + 14列报价 + 高惠BOM + CAPP工艺卡 + View看图包 + .pvdoc + 总目录 index.html）
    ExportDeliveryBundle {
        /// 目标交付目录（如 `output/3E-128_工程交付包`）
        output_dir: String,
        /// 2D DXF 导出选项
        dxf_opts: DxfExportOptions,
        /// STEP AP214 导出选项
        step_opts: StepExportOptions,
        /// 是否按第一组极度/高度危害或易爆介质划类（`false` 为第二组一般介质）
        high_hazard_medium: bool,
        /// 是否附加全负压 (-0.1 MPa) 外压稳定性校核
        check_full_vacuum: bool,
    },
    /// 生成规则驱动 CAPP 压力容器制造工艺过程卡（可选写出 Markdown 文件）
    GenerateCappCard {
        /// 可选输出 Markdown 路径
        output_md_path: Option<String>,
    },
    /// 执行绕管式换热器多层螺旋缠绕传热面积与管束重量计算
    RunWoundTubeCalc {
        /// 壳体内径（mm）
        shell_inner_diameter_mm: f64,
        /// 有效缠绕高度（mm）
        bundle_height_mm: f64,
    },
    /// 在指定主构件链的 `insert_index` 位置之前插入新主构件（对齐高惠说明书 3.10 插入主构件）
    InsertMainComponent {
        /// 装配点索引
        assembly_index: usize,
        /// 插入位置（0 为最前端，越界则顺接末尾）
        insert_index: usize,
        /// 构件名称
        name: String,
        /// 材料牌号
        material: String,
        /// 主构件参数
        kind: MainComponentKind,
        /// 视觉样式
        visual: PartVisual,
    },
    /// 在主构件链中上移或下移主构件顺序
    MoveMainComponent {
        /// 目标主构件节点 ID
        node_id: NodeId,
        /// `true` 向前（上）移一位，`false` 向后（下）移一位
        move_up: bool,
    },
    /// 复制任意主构件或附属件节点（主构件插于紧后方并连带复制附属件，附属件偏移挂载）
    DuplicateNode {
        /// 源节点 ID
        node_id: NodeId,
    },
    /// 更新已有附属件参数（支持接管/人孔/鞍座二次弹窗编辑）
    UpdateAttachment {
        /// 目标附属件节点 ID
        node_id: NodeId,
        /// 更新后的名称/位号
        name: String,
        /// 更新后的材料牌号
        material: String,
        /// 更新后的附属件参数
        kind: AttachmentKind,
    },
    /// 更新装配点名称、基准坐标与空间姿态（支持汽包/液包/多机组合定位）
    UpdateAssemblyPoint {
        /// 装配点索引
        assembly_index: usize,
        /// 装配点名称
        name: String,
        /// 世界坐标原点（mm）
        origin_mm: [f64; 3],
        /// 空间姿态
        orientation: Orientation,
    },
    /// 复制整条装配点并施加空间偏移（一键构建重叠式换热器 / 多机组合件）
    DuplicateAssemblyPoint {
        /// 源装配点索引
        assembly_index: usize,
        /// 相对源装配点的三维平移偏移（mm）
        offset_mm: [f64; 3],
    },
    /// 删除指定装配点（至少保留 1 个装配点）
    DeleteAssemblyPoint {
        /// 装配点索引
        assembly_index: usize,
    },
    /// 批量挂载管口清单至指定主构件（一次事务撤销，对齐高惠 4.6 节批量导入管口）
    BatchAttachNozzles {
        /// 父主构件节点 ID
        parent_main_id: NodeId,
        /// 批量管口规格列表
        nozzles: Vec<BatchNozzleSpec>,
    },
    /// SEC-21：将编辑后的管口表反向驱动回工程模型（按位号匹配，单事务撤销）
    ApplyNozzleSchedule {
        /// 编辑后的管口表行
        rows: Vec<nozzle_schedule::NozzleScheduleRow>,
    },
    /// 向导式一键生成完整设备新标签页（对齐高惠 4.6 节立/卧/塔/换热器向导）
    GenerateFromWizard {
        /// 向导参数
        spec: EquipmentWizardSpec,
    },
    /// 更新整机技术特性表与工况参数（对齐高惠 4.1 节）
    UpdateProjectMeta {
        /// 更新后的工程参数
        meta: ProjectMeta,
    },
    /// 更新整机设备主材预设（借鉴 VCAD `mainmt`，供后续新建元件自动继承）
    UpdateMaterialPreset {
        /// 新的设备主材预设
        preset: MaterialPreset,
    },
    /// 设置构件复合板/堆焊复层规格与单构件设计条件（node_id=0 时自动作用于当前选中构件）
    SetNodeCladAndDesignCond {
        /// 目标主构件节点 ID（0 表示作用于当前选中节点）
        node_id: NodeId,
        /// 复合板/堆焊复层配置
        clad: CladSpec,
        /// 单构件设计条件
        design_cond: ComponentDesignCondition,
    },
    /// 设置 HG/T 21543 平台托架角度、槽钢方向与绝热细部（node_id=0 时自动作用于当前选中构件）
    SetPlatformDetailSpec {
        /// 目标平台节点 ID（0 表示作用于当前选中节点）
        node_id: NodeId,
        /// 平台细部规格
        spec: PlatformDetailSpec,
    },
    /// 批量原子事务（将多条修改命令合并为单次 Undo 快照，避免逐件入栈导致撤销碎片化）
    BatchTransaction {
        /// 事务摘要标签（用于状态栏提示）
        label: String,
        /// 按顺序执行的子命令列表
        commands: Vec<EngineCommand>,
    },
    /// 更新企业基础数据与图纸/BOM 表头模板
    UpdateEnterpriseProfile {
        /// 企业配置
        profile: EnterpriseProfile,
    },
    /// 从企业自定义元件复用库 (.pvedb) 一键插入主构件或附属件（自动恢复复层、设计条件与平台细部）
    InsertReusableComponent {
        /// 复用库元件条目
        item: pv_model::ReusableComponentItem,
        /// 附属件挂载目标主构件 ID（为空时自动挂载至选中主构件或首个筒体）
        parent_main_id: Option<NodeId>,
    },
    /// 将材料库选定牌号与密度应用至单个主构件或附属件
    ApplyMaterialToNode {
        /// 目标节点 ID
        node_id: NodeId,
        /// 材料牌号
        material: String,
        /// 密度（kg/m³）
        density_kg_m3: f64,
    },
    /// 将材料库选定牌号与密度一键应用至全机所有主承压壳体
    ApplyMaterialToAllShells {
        /// 材料牌号
        material: String,
        /// 密度（kg/m³）
        density_kg_m3: f64,
    },
    /// 加载外部 `.stl` / `.obj` 为当前视口的只读参考底模叠加层（不计入设备重量/BOM）
    LoadReferenceMesh {
        /// 源 `.stl` 或 `.obj` 文件路径
        path: String,
        /// 统一缩放比例（1.0 = mm，1000.0 = m→mm）
        scale: f32,
    },
    /// 切换当前文档所有只读参考底模的显示/隐藏
    ToggleReferenceMeshesVisible,
    /// 清空当前文档加载的全部只读参考底模
    ClearReferenceMeshes,
    /// 撤销
    Undo,
    /// 重做
    Redo,
}

/// 外部只读参考底模图层（如厂房钢结构、管道走廊 `.stl` / `.obj`）
#[derive(Debug, Clone)]
pub struct ReferenceMeshLayer {
    /// 显示名称（文件名）
    pub name: String,
    /// 源文件路径
    pub source_path: String,
    /// 原始网格（未缩放平移）
    pub raw_mesh: pv_geom::CadMesh,
    /// 缩放倍率（1.0 = mm，1000.0 = m→mm）
    pub scale: f32,
    /// 世界坐标偏移（mm）
    pub offset_mm: [f32; 3],
    /// 是否可见
    pub visible: bool,
    /// 不透明度（0..=255，默认半透明 135）
    pub alpha: u8,
}

/// 单个打开的文档会话（文档 + 缓存 3D 场景 + 报价缓存 + 视口状态 + 独立 Undo/Redo 栈）
#[derive(Debug, Clone)]
pub struct DocumentTab {
    /// 核心设备文档
    pub doc: PvDocument,
    /// 磁盘源文件路径（打开或保存后记录，用于重复打开去重与原位保存）
    pub source_path: Option<String>,
    /// 已求值的 3D 几何与物理属性缓存（Arc 共享，供视口零拷贝复用）
    pub scene: Arc<EvaluatedScene>,
    /// 该文档独立的 3D 视口状态与相机
    pub viewport: ViewportState,
    /// 当前选中节点 ID（树 ↔ 3D ↔ 右栏三向联动真源）
    pub selected_node: Option<NodeId>,
    /// 湖阳报价与焊材定额配置表（厂内单价默认 None+TBD，由用户或配置文件注入）
    pub pricing_profile: PricingProfile,
    /// 最近一次 14 列报价核算缓存（模型变更后自动失效，避免展示过期报价）
    pub quote_cache: Option<Arc<QuoteReport>>,
    /// 外部只读参考底模叠加层（不进入 PvDocument/BOM/强度计算）
    pub reference_meshes: Vec<ReferenceMeshLayer>,
    /// 撤销栈
    undo_stack: Vec<PvDocument>,
    /// 重做栈
    redo_stack: Vec<PvDocument>,
}

fn normalize_doc_path_key(path: &str) -> String {
    let trimmed = path.trim();
    std::fs::canonicalize(trimmed)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| trimmed.to_string())
}

impl DocumentTab {
    /// 从 `PvDocument` 创建并求值文档标签页
    #[must_use]
    pub fn from_document(doc: PvDocument) -> Self {
        let scene = Arc::new(evaluate_document(&doc));
        let mut viewport = ViewportState::default();
        viewport.camera.fit_aabb(&scene.total_aabb);
        // 卧式换热器默认用高惠截图经典斜前方轴测角度
        if doc.title.starts_with("3E-128") {
            viewport.camera.yaw = -1.16;
            viewport.camera.pitch = 0.28;
            viewport.camera.distance *= 0.88;
        }
        let first_node = doc
            .assemblies
            .first()
            .and_then(|a| a.main_chain.first())
            .map(|m| m.id);
        Self {
            doc,
            source_path: None,
            scene,
            viewport,
            selected_node: first_node,
            pricing_profile: PricingProfile::default(),
            quote_cache: None,
            reference_meshes: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    /// 重新求值几何与重量统计（同时令旧报价缓存失效并重新叠加只读参考底模）
    pub fn rebuild_scene(&mut self) {
        let mut evaluated = evaluate_document(&self.doc);
        let snap_pairs: Vec<(NodeId, pv_model::ComponentComputedSnapshot)> = self
            .doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .filter_map(|mc| {
                evaluated.props_by_id.get(&mc.id).map(|p| {
                    (
                        mc.id,
                        pv_model::ComponentComputedSnapshot {
                            weight_kg: p.weight_kg,
                            internal_volume_m3: p.internal_volume_m3,
                            outer_area_m2: p.outer_area_m2,
                            inner_area_m2: p.inner_area_m2,
                            cg_offset_mm: p.cg_offset_mm,
                            unfold_length_mm: p.unfold_length_mm,
                        },
                    )
                })
            })
            .collect();
        for (id, snap) in snap_pairs {
            self.doc.set_computed_snapshot(id, &snap);
        }
        for (idx, layer) in self.reference_meshes.iter().enumerate() {
            let mesh = layer.raw_mesh.scaled_translated(layer.scale, layer.offset_mm);
            let part = pv_kernel::build_reference_render_part(
                idx,
                layer.name.clone(),
                mesh,
                layer.alpha,
                layer.visible,
            );
            if !evaluated.total_aabb.is_valid() {
                evaluated.total_aabb.union(&part.aabb);
            }
            evaluated.parts.push(part);
        }
        self.scene = Arc::new(evaluated);
        self.quote_cache = None;
    }

    /// 仅原地同步构件的颜色、透明度、显隐（含子零件级显隐）与制造报工阶段（跳过整机网格重建与 GPU 缓冲重传）
    pub fn sync_visuals_in_place(&mut self) {
        let scene = Arc::make_mut(&mut self.scene);
        for part in &mut scene.parts {
            let sub_vis = part
                .sub_part_key
                .as_deref()
                .is_none_or(|sk| self.doc.is_subpart_visible(part.node_id, sk));
            let keep_sub_rgb = matches!(
                part.sub_part_key.as_deref(),
                Some(
                    "管法兰"
                        | "垫片"
                        | "法兰盖(BL)"
                        | "螺柱/螺母组"
                        | "补强圈"
                        | "垫板"
                        | "腹板"
                        | "筋板"
                        | "底板"
                )
            );
            if let Some(mc) = self.doc.find_main(part.node_id) {
                if keep_sub_rgb {
                    part.visual.alpha = mc.visual.alpha;
                } else {
                    part.visual = mc.visual;
                }
                part.visual.visible = mc.visual.visible && sub_vis;
                part.mfg_stage = mc.mfg.stage;
            } else if let Some(att) = self.doc.find_attachment(part.node_id) {
                if keep_sub_rgb {
                    part.visual.alpha = att.visual.alpha;
                } else {
                    part.visual = att.visual;
                }
                part.visual.visible = att.visual.visible && sub_vis;
                part.mfg_stage = att.mfg.stage;
            }
        }
        for batch in &mut scene.instanced_batches {
            if let Some(att) = self.doc.find_attachment(batch.node_id) {
                batch.visible = att.visual.visible;
                batch.mfg_stage = att.mfg.stage;
            } else if let Some(mc) = self.doc.find_main(batch.node_id) {
                batch.visible = mc.visual.visible;
                batch.mfg_stage = mc.mfg.stage;
            }
        }
    }

    /// 按当前或覆写的报价配置表重算湖阳 14 列报价并刷新 `quote_cache`
    pub fn recompute_quote(
        &mut self,
        profile_override: Option<&PricingProfile>,
    ) -> Result<Arc<QuoteReport>, FabQuoteError> {
        let profile = profile_override.unwrap_or(&self.pricing_profile);
        let report = Arc::new(QuoteEngine::evaluate(&self.doc, &self.scene, profile)?);
        self.quote_cache = Some(Arc::clone(&report));
        Ok(report)
    }

    /// 记录撤销点
    fn push_undo(&mut self) {
        if self.undo_stack.len() >= 64 {
            self.undo_stack.remove(0);
        }
        self.undo_stack.push(self.doc.clone());
        self.redo_stack.clear();
    }

    /// 是否可撤销
    #[must_use]
    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    /// 是否可重做
    #[must_use]
    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    /// 执行当前文档的工程与内衬制造门禁校验
    #[must_use]
    pub fn validate_engineering_gates(&self) -> Vec<ValidationIssue> {
        DocumentValidator::validate(&self.doc)
    }

    /// SEC-27：生成当前文档的 GB/T 150 逐件强度校核报告（SW6 比对的自研侧基准）
    ///
    /// 介质组按第二组常规介质、不做全负压外压校核——与导出技术特性表的既有口径一致，
    /// 确保 CAD 侧数值和 SW6 比对时不会因口径漂移产生假阳性。
    /// 根据介质名称与附加参数自动推断 TSG 21-2016 介质分组（未知介质按 fail-safe 偏保守归入第一组）
    #[must_use]
    pub fn infer_hazard_group(&self) -> MediumHazardGroup {
        let m = self.doc.meta.medium.to_ascii_lowercase();
        let extra_grp = self
            .doc
            .meta
            .extra_params
            .get("介质分组")
            .or_else(|| self.doc.meta.extra_params.get("TSG21介质分组"))
            .map(String::as_str)
            .unwrap_or("");
        if extra_grp.contains("第一组") || extra_grp.contains('1') || m.contains("第一组") {
            return MediumHazardGroup::Group1ToxicOrExplosive;
        }
        if extra_grp.contains("第二组") || extra_grp.contains('2') || m.contains("第二组") {
            return MediumHazardGroup::Group2General;
        }
        if [
            "氯", "氨", "硫化氢", "h2s", "氢气", "h2", "苯", "一氧化碳", "甲醇", "丙烷",
            "液化石油气", "lpg", "盐酸", "hcl", "氰", "光气", "环氧乙烷", "乙烯", "天然气",
            "可燃", "易爆", "极度", "高度",
        ]
        .iter()
        .any(|kw| m.contains(kw))
        {
            return MediumHazardGroup::Group1ToxicOrExplosive;
        }
        // 仅明确属于常见无毒非易爆第二组介质白名单时放行至第二组，其余未知介质按 fail-safe 保守归入第一组
        if [
            "水", "蒸汽", "氮气", "空气", "烟气", "废气", "烧碱", "氢氧化钠", "盐水",
            "乙二醇", "导热油", "循环油", "润滑油", "二氧化碳", "co2", "n2", "air",
            "h2o", "脱硫", "浆液", "粉粒料",
        ]
        .iter()
        .any(|kw| m.contains(kw))
        {
            MediumHazardGroup::Group2General
        } else {
            MediumHazardGroup::Group1ToxicOrExplosive
        }
    }

    /// 提取主受压壳体（首段圆筒或球壳）在设计温度/常温下的许用应力 `([σ]^t, [σ]^20)`（MPa）
    #[must_use]
    pub fn primary_shell_stresses(&self) -> (f64, f64) {
        let temp_c = self.doc.meta.design_temp_a_c;
        for ap in &self.doc.assemblies {
            for mc in &ap.main_chain {
                let thk = match mc.kind {
                    MainComponentKind::Cylinder { thickness_mm, .. }
                    | MainComponentKind::SphereShell { thickness_mm, .. } => Some(thickness_mm),
                    _ => None,
                };
                if let Some(t) = thk {
                    let q = lookup_gb150_material(&mc.material, t, temp_c);
                    return (q.sigma_t_mpa, q.sigma_20_mpa);
                }
            }
        }
        (0.0, 0.0)
    }

    #[must_use]
    pub fn build_strength_report(&self) -> StrengthCalcReport {
        StrengthReportEngine::evaluate(&self.doc, self.infer_hazard_group(), false)
    }

    /// 执行当前文档的 TSG 21-2016 法定合规划类
    #[must_use]
    pub fn classify_tsg21(
        &self,
        working_pressure_mpa: f64,
        hazard_group: MediumHazardGroup,
        phase: MediumPhase,
    ) -> Tsg21ClassificationResult {
        Tsg21Classifier::classify_document(&self.doc, working_pressure_mpa, hazard_group, phase)
    }

    /// 核算当前文档的耐压试验压力（自动叠加设备总高液柱静压）
    #[must_use]
    pub fn compute_pressure_test(
        &self,
        allowed_stress_mpa: f64,
        base_stress_mpa: f64,
    ) -> PressureTestResult {
        let basis = PressureTestEngine::infer_basis(&self.doc.meta.equipment_name);
        let max_h_mm = document_max_level_mm(&self.doc);
        PressureTestEngine::calculate_with_static_head(
            self.doc.meta.design_pressure_a_mpa,
            allowed_stress_mpa,
            base_stress_mpa,
            basis,
            max_h_mm,
            1000.0,
        )
    }

    /// 返回当前文档的最大可充液高度（mm）
    #[must_use]
    pub fn max_liquid_level_mm(&self) -> f64 {
        document_max_level_mm(&self.doc)
    }

    /// 核算当前文档指定液位高度下的充液体积与质量
    #[must_use]
    pub fn compute_liquid_level(&self, level_mm: f64) -> LiquidLevelResult {
        liquid_level_for_document(&self.doc, level_mm, self.doc.meta.fluid_density_kg_m3)
    }

    /// 核算当前文档整机衬胶/衬氟内表面积与衬层重量
    #[must_use]
    pub fn evaluate_lining_area(&self) -> VesselLiningAreaSummary {
        evaluate_document_lining_area(&self.doc)
    }

    /// 生成当前文档的湖阳特种防腐内衬标准化制造工艺卡
    #[must_use]
    pub fn build_lining_card(&self) -> Option<LiningFabricationCard> {
        build_document_lining_card(&self.doc)
    }

    /// 生成用于桌面端所见即所得 2D 图纸实时预览的矢量 `DrawingSheet`
    pub fn build_dxf_preview_sheet(
        &self,
        options: &DxfExportOptions,
    ) -> Result<DrawingSheet, String> {
        let tsg = self.classify_tsg21(
            self.doc.meta.design_pressure_a_mpa,
            self.infer_hazard_group(),
            MediumPhase::GasOrLiquefiedGas,
        );
        let (st, s20) = self.primary_shell_stresses();
        let ptest = self.compute_pressure_test(st, s20);
        let tech = ExportTechSummary {
            tsg21_category: tsg.category_name,
            requires_gov_inspection: tsg.requires_gov_inspection,
            pressure_test_desc: ptest.describe(),
            ndt_requirement: format!("{:.0}% RT", tsg.recommended_ndt_ratio_pct),
            extra_tech_notes: Vec::new(),
        };
        let bom = ExportBomTable::from_document_and_scene(&self.doc, &self.scene);
        pv_export::dxf::layout::build_engineering_sheet(
            &self.doc,
            &self.scene,
            &bom,
            Some(&tech),
            options,
        )
        .map_err(|e| e.to_string())
    }

    /// 生成用于桌面端所见即所得 2D 制造排板与开孔下料图预览的矢量 `DrawingSheet`
    pub fn build_fabrication_dxf_preview_sheet(
        &self,
        options: &FabricationDxfOptions,
    ) -> Result<DrawingSheet, String> {
        pv_export::dxf::fabrication::build_fabrication_sheet(&self.doc, &self.scene, options)
            .map_err(|e| e.to_string())
    }

    /// 生成用于桌面端实时预览的「当前可见构件正交投影轮廓」矢量 `DrawingSheet`
    pub fn build_visible_projection_preview_sheet(&self) -> Result<DrawingSheet, String> {
        pv_export::dxf::build_visible_projection_sheet(&self.doc, &self.scene)
            .map_err(|e| e.to_string())
    }

    /// 分析当前 3D 设备的筒体环纵焊缝编号、长度与错缝校核报告
    #[must_use]
    pub fn analyze_shell_weld_seams(&self, options: &FabricationDxfOptions) -> ShellWeldSeamReport {
        analyze_shell_weld_seams(&self.doc, &self.scene, options)
    }

    /// 一键导出全套工程与商务交付包至目标目录，并生成离线可点击总目录 `index.html`
    pub fn export_delivery_bundle(
        &self,
        output_dir: &str,
        dxf_opts: &DxfExportOptions,
        step_opts: &StepExportOptions,
        hazard_group: MediumHazardGroup,
        check_full_vacuum: bool,
    ) -> Result<DeliveryBundleSummary, String> {
        let dir = std::path::Path::new(output_dir);
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("创建交付目录 {output_dir} 失败：{e}"))?;

        let safe_tag: String = self
            .doc
            .meta
            .equipment_tag
            .chars()
            .map(|c| {
                if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | ' ') {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let safe_tag = if safe_tag.is_empty() {
            "vessel".to_string()
        } else {
            safe_tag
        };
        let company = &self.doc.meta.company_name;
        let client = &self.doc.meta.client;
        let eq_name = &self.doc.meta.equipment_name;

        let tsg = self.classify_tsg21(
            self.doc.meta.design_pressure_a_mpa,
            hazard_group,
            MediumPhase::GasOrLiquefiedGas,
        );
        let (st, s20) = self.primary_shell_stresses();
        let ptest = self.compute_pressure_test(st, s20);
        let tech = ExportTechSummary {
            tsg21_category: tsg.category_name.clone(),
            requires_gov_inspection: tsg.requires_gov_inspection,
            pressure_test_desc: ptest.describe(),
            ndt_requirement: format!("{:.0}% RT", tsg.recommended_ndt_ratio_pct),
            extra_tech_notes: Vec::new(),
        };

        let quote_rep = QuoteEngine::evaluate(&self.doc, &self.scene, &self.pricing_profile)
            .map_err(|e| format!("生成 14 列报价与 BOM 失败：{e}"))?;
        let strength_rep =
            StrengthReportEngine::evaluate(&self.doc, hazard_group, check_full_vacuum);
        let capp_card = CappEngine::generate(&self.doc, &self.scene, &self.pricing_profile)
            .map_err(|e| format!("生成 CAPP 制造工艺过程卡失败：{e}"))?;

        let export_bom = ExportBomTable {
            rows: quote_rep
                .bom
                .items
                .iter()
                .enumerate()
                .map(|(idx, item)| ExportBomRow {
                    item_no: (idx + 1) as u32,
                    standard_or_drawing: match &item.weight_source {
                        WeightSource::StandardTable { standard } => standard.clone(),
                        WeightSource::GeometricFallback => item.spec.clone(),
                        WeightSource::Estimated { basis } => basis.clone(),
                    },
                    name: item.name.clone(),
                    quantity: item.quantity,
                    material: item.material.clone(),
                    unit_weight_kg: item.unit_weight_kg,
                    total_weight_kg: item.total_weight_kg,
                    remark: item.spec.clone(),
                    is_nozzle_part: matches!(
                        item.category,
                        BomCategory::NozzlePipe | BomCategory::StandardFlange
                    ),
                })
                .collect(),
            total_weight_kg: quote_rep.bom.total_net_weight_kg,
        };

        let mut entries: Vec<(&'static str, &'static str, String, usize, bool)> = Vec::with_capacity(9);
        let mut total_bytes = 0_usize;

        // 1. 2D DXF 工程施工图
        let dxf_name = format!("{safe_tag}_施工图.dxf");
        let dxf_path = dir.join(&dxf_name);
        let dxf_str = dxf_path.to_string_lossy().to_string();
        let dxf_rep = export_dxf_r12(
            &dxf_str,
            &self.doc,
            &self.scene,
            Some(&export_bom),
            Some(&tech),
            dxf_opts,
        )
        .map_err(|e| format!("导出 2D DXF 失败：{e}"))?;
        total_bytes += dxf_rep.stats.byte_len;
        entries.push((
            "2D 工程施工图 (DXF R12)",
            "AutoCAD AC1009 标准图框、主视图、管口方位图、展开排板与四大工程表",
            dxf_name,
            dxf_rep.stats.byte_len,
            false,
        ));

        // 1b. 独立车间制造排板与开孔下料图 (DXF R12)
        let fab_dxf_name = format!("{safe_tag}_制造图.dxf");
        let fab_dxf_path = dir.join(&fab_dxf_name);
        let fab_dxf_str = fab_dxf_path.to_string_lossy().to_string();
        let fab_opts = FabricationDxfOptions {
            encoding: dxf_opts.encoding,
            ..Default::default()
        };
        let fab_dxf_rep =
            export_fabrication_dxf_r12(&fab_dxf_str, &self.doc, &self.scene, &fab_opts)
                .map_err(|e| format!("导出制造排板 DXF 失败：{e}"))?;
        total_bytes += fab_dxf_rep.stats.byte_len;
        entries.push((
            "制造排板与开孔下料图 (DXF R12)",
            "筒体/裙座按板宽分幅排板、A/B类纵环缝错缝、马鞍相贯开孔曲线与封头/环板下料图",
            fab_dxf_name,
            fab_dxf_rep.stats.byte_len,
            false,
        ));

        // 2. STEP AP214 三维装配模型
        let step_name = format!("{safe_tag}_三维装配.stp");
        let step_path = dir.join(&step_name);
        let step_str = step_path.to_string_lossy().to_string();
        let step_rep = export_step_ap214(&step_str, &self.doc, &self.scene, Some(&tech), step_opts)
            .map_err(|e| format!("导出 STEP AP214 失败：{e}"))?;
        total_bytes += step_rep.stats.byte_len;
        entries.push((
            "3D 装配模型 (STEP AP214)",
            "ISO 10303-21 精确回转体与中文属性树，可直接导入 SolidWorks / Creo / PDMS",
            step_name,
            step_rep.stats.byte_len,
            false,
        ));

        // 3. GB/T 150-2024 强度设计计算书打印版 HTML
        let strength_name = format!("{safe_tag}_GB150强度计算书_打印版.html");
        let strength_html = StrengthReportEngine::to_printable_html(&strength_rep, company);
        std::fs::write(dir.join(&strength_name), strength_html.as_bytes())
            .map_err(|e| format!("写出强度计算书 HTML 失败：{e}"))?;
        total_bytes += strength_html.len();
        entries.push((
            "GB/T 150-2024 强度设计计算书",
            "A4 纵向打印版：含 TSG 21 划类、逐件壁厚/MAWP、等面积法开孔补强与四级签审",
            strength_name,
            strength_html.len(),
            true,
        ));

        // 4. 湖阳 14 列设备报价单打印版 HTML
        let quote_name = format!("{safe_tag}_14列报价单_打印版.html");
        let quote_html = quote_rep.to_printable_html(company, client);
        std::fs::write(dir.join(&quote_name), quote_html.as_bytes())
            .map_err(|e| format!("写出 14 列报价单 HTML 失败：{e}"))?;
        total_bytes += quote_html.len();
        entries.push((
            "压力容器 14 列设备报价单",
            "A4 纵向打印版：含 14 列费用拆解、单吨成本、焊缝指标、TBD 缺口提示与商务签审",
            quote_name,
            quote_html.len(),
            true,
        ));

        // 5. BOM 物料明细打印版 HTML
        let bom_name = format!("{safe_tag}_BOM明细表_打印版.html");
        let bom_html =
            quote_rep
                .bom
                .to_gaohui_printable_html(&self.doc.meta.equipment_tag, eq_name, company);
        std::fs::write(dir.join(&bom_name), bom_html.as_bytes())
            .map_err(|e| format!("写出 BOM 明细表 HTML 失败：{e}"))?;
        total_bytes += bom_html.len();
        entries.push((
            "压力容器 BOM 零部件与采购汇总表",
            "A4 横向打印版：含三大分组明细、工艺下料尺寸、材料采购汇总与管口成套明细",
            bom_name,
            bom_html.len(),
            true,
        ));

        // 6. CAPP 制造工艺过程卡打印版 HTML
        let capp_name = format!("{safe_tag}_CAPP工艺过程卡_打印版.html");
        let capp_html = CappEngine::to_printable_html(&capp_card, company);
        std::fs::write(dir.join(&capp_name), capp_html.as_bytes())
            .map_err(|e| format!("写出 CAPP 工艺卡 HTML 失败：{e}"))?;
        total_bytes += capp_html.len();
        entries.push((
            "CAPP 制造工艺过程卡",
            "A4 横向打印版：含 H/W/R 质控点徽章、全流程依据标准、车间检验员签字栏与四级签审",
            capp_name,
            capp_html.len(),
            true,
        ));

        // 7. 离线 3D 看图包 HTML
        let view_name = format!("{safe_tag}_View离线看图包.html");
        let view_path = dir.join(&view_name);
        let view_str = view_path.to_string_lossy().to_string();
        let view_rep = export_html_delivery_to_file(
            &view_str,
            &self.doc,
            &self.scene,
            Some(&export_bom),
            Some(&tech),
            &HtmlDeliveryOptions {
                default_workshop_mode: self.doc.work_mode == WorkMode::Workshop,
                ..Default::default()
            },
        )
        .map_err(|e| format!("导出 View 离线看图包失败：{e}"))?;
        total_bytes += view_rep.stats.byte_len;
        entries.push((
            "PVStudio 离线 3D 看图包",
            "零依赖浏览器三维交互看图与车间制造进度看板，可直接发给业主或车间班组",
            view_name,
            view_rep.stats.byte_len,
            true,
        ));

        // 8. 原生参数化项目归档文件 (.pvdoc)
        let pvdoc_name = format!("{safe_tag}.pvdoc");
        let pvdoc_path = dir.join(&pvdoc_name);
        let pvdoc_str = pvdoc_path.to_string_lossy().to_string();
        let pvdoc_bytes = save_pvdoc(&pvdoc_str, &self.doc)
            .map_err(|e| format!("归档 .pvdoc 文档失败：{e}"))?;
        total_bytes += pvdoc_bytes;
        entries.push((
            "PVStudio 参数化源文档 (.pvdoc)",
            "保留全部装配链、内衬配方、审图批注与检查点，支持后续二次改型",
            pvdoc_name,
            pvdoc_bytes,
            false,
        ));

        // 9. 生成总目录离线导航页 index.html
        let index_html = render_delivery_bundle_index_html(
            &self.doc,
            &self.scene,
            &tsg,
            &strength_rep,
            &quote_rep,
            &capp_card,
            &entries,
        );
        let index_path = dir.join("index.html");
        std::fs::write(&index_path, index_html.as_bytes())
            .map_err(|e| format!("写出交付目录索引 index.html 失败：{e}"))?;
        total_bytes += index_html.len();

        let mut exported_files: Vec<String> = entries.into_iter().map(|e| e.2).collect();
        exported_files.push("index.html".to_string());

        Ok(DeliveryBundleSummary {
            output_dir: output_dir.to_string(),
            index_html_path: index_path.to_string_lossy().to_string(),
            exported_files,
            total_bytes,
        })
    }
}

/// 一键全套工程与商务交付包导出汇总结果
#[derive(Debug, Clone)]
pub struct DeliveryBundleSummary {
    /// 交付目录路径
    pub output_dir: String,
    /// 离线总目录索引页路径 (`index.html`)
    pub index_html_path: String,
    /// 已生成的全部文件名清单
    pub exported_files: Vec<String>,
    /// 交付包总字节数
    pub total_bytes: usize,
}

/// 多步顺序修改的原子撤销事务令牌（由 `PvEngine::begin_undo_transaction` 创建并交由 `commit_undo_transaction` 提交）
pub struct UndoTransactionToken {
    tab_index: usize,
    pre_doc: PvDocument,
    saved_undo: Vec<PvDocument>,
}

/// 全局应用引擎状态（多文档 + 外观刷剪贴板 + 通知流）
pub struct PvEngine {
    /// 打开的多文档标签页列表
    pub tabs: Vec<DocumentTab>,
    /// 当前激活标签索引
    pub active_tab: usize,
    /// 外观格式刷剪贴板（借鉴 SolidCraft `appearance.copy/paste`）
    pub copied_visual: Option<PartVisual>,
    /// 最近状态提示文案
    pub status_message: String,
    /// SEC-27：最近一次 SW6-2011 计算书核对单（供图样附件与特检院提资复用）
    pub last_sw6_sheet: Option<pv_calc::sw6_bridge::CrossCheckSheet>,
    /// 新建未命名文档自增计数
    untitled_counter: usize,
}

impl Default for PvEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl PvEngine {
    /// 初始化引擎并预加载 4 套高惠/湖阳经典演示文档（对应多文档标签）
    #[must_use]
    pub fn new() -> Self {
        let tabs = vec![
            DocumentTab::from_document(presets::preset_3e_128_kettle_exchanger()),
            DocumentTab::from_document(presets::preset_v1101_vertical_ptfe_tank()),
            DocumentTab::from_document(presets::preset_spherical_tank()),
            DocumentTab::from_document(presets::preset_y101_spray_tower()),
        ];
        Self {
            tabs,
            active_tab: 0,
            copied_visual: None,
            status_message:
                "就绪：左键旋转 | 右键缩放 | 中键/Shift+左键平移 | 滚轮缩放 | 按 S 呼出命令面板"
                    .to_string(),
            last_sw6_sheet: None,
            untitled_counter: 1,
        }
    }

    /// 列出全部已注册命令（供命令面板搜索与未来 MCP `list_commands`）
    #[must_use]
    pub fn registered_commands() -> &'static [RegisteredCommand] {
        &[
            RegisteredCommand {
                id: "file.new",
                title: "新建空白压力容器文档",
                category: "文件",
                shortcut: "Ctrl+N",
                description: "新建未命名 .pvdoc 多文档标签页",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "model.add_cylinder",
                title: "添加主构件：筒体",
                category: "主构件",
                shortcut: "",
                description: "打开三段式筒体参数弹窗并顺接至当前装配点",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "model.add_elliptical_head",
                title: "添加主构件：椭圆封头 (GB/T 25198)",
                category: "主构件",
                shortcut: "",
                description: "打开三段式椭圆封头弹窗，实时计算减薄量与最小成形厚度",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "model.add_cone",
                title: "添加主构件：锥壳变径段",
                category: "主构件",
                shortcut: "",
                description: "打开锥壳参数弹窗",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "model.add_flange",
                title: "添加主构件：设备法兰",
                category: "主构件",
                shortcut: "",
                description: "打开设备法兰参数弹窗（自动配螺栓圈）",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "attach.add_nozzle",
                title: "添加附属件：工艺接管 / 人孔",
                category: "附属件",
                shortcut: "",
                description: "挂载至选中主构件，自动生成补强圈与 3D 位号标注",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "attach.add_saddle",
                title: "添加附属件：卧式容器鞍座",
                category: "附属件",
                shortcut: "",
                description: "按 NB/T 47065.1 挂载双腹板筋板鞍座",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "hx.stress_20k_tubes",
                title: "换热器：切换 20,000 根万管 GPU 实例化压测",
                category: "换热器",
                shortcut: "",
                description: "验证万管级 60fps 实例化渲染与抽芯爆炸",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "lining.configure",
                title: "特种防腐内衬配方设置",
                category: "内衬/报价",
                shortcut: "",
                description: "配置 PTFE/PFA/FEP/PO/衬胶/玻璃鳞片工艺并联动重算报价",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "view.fit",
                title: "视口：缩放适配全机",
                category: "视图",
                shortcut: "F",
                description: "自动调整相机居中显示全部构件",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "view.xray",
                title: "视口：壳体半透明透视开关",
                category: "视图",
                shortcut: "X",
                description: "一键将主壳体切换为半透明观察内部管束/内件",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "view.config_bg",
                title: "设置：视口背景渐变色 (Dlg_Config)",
                category: "设置",
                shortcut: "",
                description: "调整原版青蓝渐变或纯色背景",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "mode.toggle_workshop",
                title: "模式：切换 建模设计 ↔ 智能车间制造看板",
                category: "制造看板",
                shortcut: "W",
                description: "切换至制造报工模式，完工构件变翠绿并统计完工率",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "edit.checkpoint",
                title: "检查点：保存当前模型命名快照",
                category: "版本",
                shortcut: "",
                description: "借鉴 SolidCraft Checkpoint，随时一键回退对比方案",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "edit.undo",
                title: "编辑：撤销上一步操作",
                category: "编辑",
                shortcut: "Ctrl+Z",
                description: "回退一步命令事务",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "edit.redo",
                title: "编辑：重做操作",
                category: "编辑",
                shortcut: "Ctrl+Y",
                description: "重做已撤销的命令事务",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "inspect.clash",
                title: "检验：3D 干涉与 50mm 净距红线自检",
                category: "检验",
                shortcut: "",
                description: "检查管口与鞍座硬碰撞及安全净距告警",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "quote.compute",
                title: "报价：核算 14 列设备报价与焊材定额",
                category: "内衬/报价",
                shortcut: "",
                description: "提取 BOM、焊缝与 NDT/PWHT 指标，核算 14 列报价并刷新状态栏",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "quote.update_profile",
                title: "报价：更新厂内单价与焊材定额配置表",
                category: "内衬/报价",
                shortcut: "",
                description: "更新 PricingProfile（支持 JSON 导入厂内单价与熔敷定额）",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "quote.inspect_welds",
                title: "焊接：检视 A/B/C/D/E 类焊缝总长与焊材定额",
                category: "内衬/报价",
                shortcut: "",
                description: "按 GB/T 150.4 分类汇总整机焊缝总长、焊材消耗与燃弧工时",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "export.step",
                title: "导出：STEP AP214 三维装配模型（中文属性树）",
                category: "输出",
                shortcut: "",
                description: "导出 ISO 10303-21 AP214 模型（支持万管原型复用与配管提资精简模式）",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "export.dxf",
                title: "导出：AutoCAD R12 (AC1009) 2D DXF 施工图",
                category: "输出",
                shortcut: "",
                description: "生成含主视图、管口方位图、展开排板与四大工程表的 R12 DXF 图纸",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "export.fabrication_dxf",
                title: "导出：独立车间制造排板与开孔下料图 (DXF R12)",
                category: "输出",
                shortcut: "",
                description: "生成筒体/裙座按板宽分幅排板、纵环缝错缝、马鞍开孔曲线与封头/环板下料图",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "file.save",
                title: "保存当前压力容器文档 (.pvdoc)",
                category: "文件",
                shortcut: "Ctrl+S",
                description: "将当前激活文档原子写入磁盘 .pvdoc 文件",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "file.open",
                title: "打开本地压力容器文档 (.pvdoc)",
                category: "文件",
                shortcut: "Ctrl+O",
                description: "从磁盘加载 .pvdoc 文档并在新标签页打开",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "sphere.calc",
                title: "球罐：GB/T 12337 壁厚与瓜瓣尺寸校核",
                category: "球罐",
                shortcut: "",
                description: "计算球壳壁厚、容积、各带瓜瓣弧长与单瓣重",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "silo.calc",
                title: "料仓：Janssen 侧压力与仓壁厚度校核",
                category: "料仓",
                shortcut: "",
                description: "计算深仓水平侧压力、总容积与推荐仓壁厚度",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "fea.export_inp",
                title: "导出：有限元 FEA 中面壳单元 (ABAQUS .inp)",
                category: "输出",
                shortcut: "",
                description: "沿壳体中面自动抽取 S4R 四节点薄壳网格与截面定义",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "pdms.export_mac",
                title: "导出：AVEVA PDMS / E3D 配管宏脚本 (.mac)",
                category: "输出",
                shortcut: "",
                description: "导出设备主实体与全部工艺接管 NOZZ 坐标至 PDMS/E3D",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "export.html_delivery",
                title: "导出：PVStudio 离线 HTML 数字化交付看图包 (.html)",
                category: "输出",
                shortcut: "",
                description: "生成零依赖单文件浏览器 3D 交互看图包（含元件树、管口黄牌、BOM与车间进度）",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "export.delivery_bundle",
                title: "导出：一键打包全套工程与商务交付包 (8合1 + index.html)",
                category: "输出",
                shortcut: "",
                description: "单次导出 DXF、STEP、强度计算书、14列报价、BOM明细表、CAPP工艺卡、离线3D看图包与 .pvdoc",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "capp.generate",
                title: "工艺：生成规则驱动 CAPP 制造工艺过程卡",
                category: "工艺/输出",
                shortcut: "",
                description: "融合焊缝/NDT/PWHT/特种防腐内衬生成全流程 H/W/R 质控工艺卡",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "hx.wound_calc",
                title: "换热器：绕管式换热器多层螺旋缠绕计算",
                category: "换热器",
                shortcut: "",
                description: "计算多层交替螺旋绕管层数、总管数、传热面积与管束净重",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "model.wizard",
                title: "向导式建模：立/卧容器、塔器、换热器一键生成",
                category: "开始/向导",
                shortcut: "",
                description: "输入直径/筒长/温压一键生成完整带支座设备模型",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "attach.batch_nozzles",
                title: "附属件：批量管口表编辑与 CSV 一键导入",
                category: "附属件",
                shortcut: "",
                description: "批量编辑或粘贴管口表一次性挂载全部工艺管口",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "assembly.duplicate",
                title: "组合件：复制当前装配点（重叠式换热器/组合机组）",
                category: "组合件",
                shortcut: "",
                description: "复制整条装配点链并沿空间偏移，快速搭建组合设备",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "project.edit_meta",
                title: "项目：编辑技术特性表 & GB/T 150 材料库",
                category: "项目/规范",
                shortcut: "",
                description: "在线修改温压/腐蚀裕量/介质并从 GB/T 150 材料库一键换材",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "project.material_preset",
                title: "主材预设：配置壳体/接管/锻件/垫片/支座默认材质 (VCAD mainmt)",
                category: "项目/规范",
                shortcut: "",
                description: "预先设定设备主材体系，后续新建元件弹窗自动向下继承",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "project.enterprise_profile",
                title: "企业设置：企业数据与图纸/BOM 表头配置",
                category: "设置",
                shortcut: "",
                description: "配置公司名称、资质号、项目/装置/合同号、四级签审与默认设计规范",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "calc.code_handbook",
                title: "规范速查：GB/T 150.2 许用应力/弹模、SCH壁厚、法兰MAWP与保温油漆",
                category: "项目/规范",
                shortcut: "",
                description: "一键查询按厚度分组的 GB/T 150.2 材料特性、管子壁厚、管法兰 MAWP 与保温油漆工程量",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "quote.open_dialog",
                title: "报价：打开 14 列报价单与单价配置表 (PricingProfile)",
                category: "内衬/报价",
                shortcut: "",
                description: "可视化查看 14 列成本明细、在线配置厂内单价并导出 CSV",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "bom.open_dialog",
                title: "清单：打开标准化 BOM 物料与重量溯源表",
                category: "输出",
                shortcut: "",
                description: "核对每件材料、官标/实体重溯源与螺栓统计并导出 CSV",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "capp.open_dialog",
                title: "工艺：打开 CAPP 制造工艺过程卡与焊缝汇总",
                category: "工艺/输出",
                shortcut: "",
                description: "查看全流程 H/W/R 质控工艺路线、A~E 焊缝长度并导出 MD/CSV",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "calc.strength_report",
                title: "校核：打开 GB/T 150-2024 强度校核与设计计算书",
                category: "项目/规范",
                shortcut: "",
                description: "逐件校核壁厚、开孔补强与 MAWP、TSG 21 划类并导出计算书 MD/CSV",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "export.config_dialog",
                title: "导出：2D DXF 工程图 & STEP AP214 导出配置弹窗",
                category: "输出",
                shortcut: "",
                description: "在线配置图幅/比例/展开排板/配管提资精简模式并导出文件",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "export.dxf_preview",
                title: "视图/输出：2D 工程施工图实时矢量预览窗格",
                category: "输出",
                shortcut: "",
                description: "所见即所得预览主视图、管口方位图、展开排板与四大工程表，支持滚轮缩放与平移",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "hx.floating_head",
                title: "换热器：新建 AES 浮头式换热器模板 (GB/T 151-2014)",
                category: "换热器",
                shortcut: "",
                description: "打开 E-208 AES 浮头式换热器（含平盖/固定管板/可抽芯浮头管束/外头盖）",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "model.add_skirt",
                title: "添加主构件：塔器裙座 (NB/T 47041 5页签)",
                category: "主构件",
                shortcut: "",
                description: "打开 5 页签裙座参数弹窗（含螺栓座查表、检查孔、引出管与排气孔）",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "attach.nozzle_schedule",
                title: "管口表：既有管口表双向驱动编辑弹窗",
                category: "附属件",
                shortcut: "",
                description: "从当前 3D 模型提取全部管口在线批量修改并按位号回写模型",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "ai.modeling_panel",
                title: "AI 工艺建模：打开自然语言建模与条件表导入面板",
                category: "效率/AI",
                shortcut: "",
                description: "右侧停靠或独立悬浮 AI 建模助手，支持批量移动/旋转/增删构件与门禁核查",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "edit.batch_material",
                title: "批量操作：按构件类别一键批量修改材料",
                category: "编辑/批量",
                shortcut: "",
                description: "按主壳体、接管、法兰或支座分类一键批量换材并联动重算重量",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "edit.batch_liquid_insulation",
                title: "批量操作：3D 液位充液联动与保温涂装估算",
                category: "编辑/批量",
                shortcut: "",
                description: "实时拖动 3D 液位并核算充液体积/质量、保温体积/重与油漆用量",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "calc.custom_formula",
                title: "自定义计算：工程变量表达式求值与 Word/PDF 计算书",
                category: "计算",
                shortcut: "",
                description: "自定义工程公式变量并一键生成可导出 Word/PDF 的公式计算书",
                palette_visible: true,
            },
            RegisteredCommand {
                id: "file.open_preset",
                title: "打开预置设备模板",
                category: "文件",
                shortcut: "",
                description: "按 3e128/e205/aes/y101/v1101/tank/sphere/silo/wound 键加载内置设备文档",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "assembly.add",
                title: "新增装配点",
                category: "装配",
                shortcut: "",
                description: "在指定原点与姿态追加装配点（多机组合/重叠换热器）",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "assembly.update",
                title: "修改装配点",
                category: "装配",
                shortcut: "",
                description: "更新装配点名称/原点/姿态",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "assembly.delete",
                title: "删除装配点",
                category: "装配",
                shortcut: "",
                description: "移除装配点及其全部主构件链与附件",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "assembly.toggle_orientation",
                title: "切换装配点立/卧姿态",
                category: "装配",
                shortcut: "",
                description: "翻转装配点生长方向",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "model.append_main",
                title: "顺接添加主构件",
                category: "主构件",
                shortcut: "",
                description: "在装配点主链末尾顺接筒体/封头/锥壳/法兰等主构件",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "model.insert_main",
                title: "插入主构件",
                category: "主构件",
                shortcut: "",
                description: "在主链指定位置插入主构件并推移后段",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "model.move_main",
                title: "上移/下移主构件",
                category: "主构件",
                shortcut: "",
                description: "调整主构件在链中的次序",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "model.update_main",
                title: "修改主构件参数",
                category: "主构件",
                shortcut: "",
                description: "打开三段式弹窗修改主构件几何与材质",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "model.flip_head",
                title: "翻转椭圆封头",
                category: "主构件",
                shortcut: "",
                description: "封头凹凸朝向翻转",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "model.insert_reusable",
                title: "插入可复用元件",
                category: "主构件",
                shortcut: "",
                description: "从自定义元件库插入成组构件",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "model.apply_material_node",
                title: "指定构件应用材料",
                category: "主构件",
                shortcut: "",
                description: "对选中节点应用牌号并更新密度",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "model.apply_material_all",
                title: "全壳体应用材料",
                category: "主构件",
                shortcut: "",
                description: "对全部承压壳体统一应用牌号",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "model.set_clad_cond",
                title: "设置复合板与设计条件",
                category: "主构件",
                shortcut: "",
                description: "设定节点复层/设计条件分组",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "edit.delete_node",
                title: "删除节点",
                category: "编辑",
                shortcut: "",
                description: "删除主构件或附件节点（可撤销）",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "edit.duplicate_node",
                title: "复制节点",
                category: "编辑",
                shortcut: "",
                description: "复制选中节点并顺接",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "edit.restore_checkpoint",
                title: "恢复检查点",
                category: "编辑",
                shortcut: "",
                description: "回滚到已保存检查点",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "attach.attach_to_main",
                title: "挂接附属件",
                category: "附属件",
                shortcut: "",
                description: "在指定父主构件上挂接鞍座/耳座/管束等附件",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "attach.update",
                title: "修改附属件参数",
                category: "附属件",
                shortcut: "",
                description: "打开三段式弹窗修改附件几何与材质",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "attach.batch_platforms",
                title: "批量塔器平台",
                category: "附属件",
                shortcut: "",
                description: "按标高批量生成平台与梯子",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "attach.platform_detail",
                title: "平台明细规格",
                category: "附属件",
                shortcut: "",
                description: "设定平台格栅/扶梯细部",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "view.set_visual",
                title: "设置构件外观",
                category: "视图",
                shortcut: "",
                description: "颜色/透明度/显隐",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "view.show_all",
                title: "显示全部构件",
                category: "视图",
                shortcut: "",
                description: "解除隔离与隐藏",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "view.isolate_part",
                title: "隔离选中构件",
                category: "视图",
                shortcut: "",
                description: "仅显示选中构件",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "view.toggle_subpart",
                title: "切换子零件显隐",
                category: "视图",
                shortcut: "",
                description: "独立控制构件内部子零件显示或隐藏",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "view.isolate_subpart",
                title: "单独显示子零件",
                category: "视图",
                shortcut: "",
                description: "仅显示选中的单个子零件",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "model.set_standard",
                title: "设置构件执行标准",
                category: "建模",
                shortcut: "",
                description: "更新主构件或附属件的执行标准号",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "view.auto_colors",
                title: "自动配色",
                category: "视图",
                shortcut: "",
                description: "按构件类型自动分配配色",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "reference.load_mesh",
                title: "加载参考网格",
                category: "视图",
                shortcut: "",
                description: "载入 STEP/STL 参考底模比对",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "reference.toggle_visible",
                title: "切换参考网格可见性",
                category: "视图",
                shortcut: "",
                description: "显隐参考底模",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "reference.clear",
                title: "清空参考网格",
                category: "视图",
                shortcut: "",
                description: "移除全部参考底模",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "review.add_note",
                title: "添加审阅批注",
                category: "批注",
                shortcut: "",
                description: "在节点上挂技术审阅意见",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "review.toggle_resolved",
                title: "批注标记解决",
                category: "批注",
                shortcut: "",
                description: "切换批注解决状态",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "storage.calc",
                title: "储罐 GB 50341 核算",
                category: "计算",
                shortcut: "",
                description: "立式常压拱顶储罐排版与核算",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "calc.sw6_crosscheck",
                title: "SW6 计算书核对",
                category: "计算",
                shortcut: "",
                description: "对照 SW6-2011 输出交叉核对壁厚",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "export.nozzle_csv",
                title: "导出管口表 CSV",
                category: "输出",
                shortcut: "",
                description: "导出接管/人孔规格表",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "export.compatible_package",
                title: "导出兼容工程包",
                category: "输出",
                shortcut: "",
                description: "导出供第三方压力容器建模软件打开的兼容工程包",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "export.sw6",
                title: "导出 SW6 提资",
                category: "输出",
                shortcut: "",
                description: "生成 SW6 输入数据",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "mfg.set_stage",
                title: "设置制造阶段",
                category: "报工",
                shortcut: "",
                description: "节点制造阶段推进",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "mfg.update_status",
                title: "更新报工记录",
                category: "报工",
                shortcut: "",
                description: "更新班组/炉批号/备注",
                palette_visible: false,
            },
            RegisteredCommand {
                id: "edit.batch_transaction",
                title: "批量原子事务",
                category: "编辑",
                shortcut: "",
                description: "将多条修改命令合并为单次撤销快照执行",
                palette_visible: false,
            },
        ]
    }

    /// 获取当前激活文档标签（不可变）
    #[must_use]
    pub fn current(&self) -> Option<&DocumentTab> {
        self.tabs.get(self.active_tab)
    }

    /// 获取当前激活文档标签（可变）
    pub fn current_mut(&mut self) -> Option<&mut DocumentTab> {
        self.tabs.get_mut(self.active_tab)
    }

    /// 将当前激活文档静默备份为 `.pvdoc` 文件（不修改 dirty 标志，供自动备份目录使用）
    pub fn backup_current_to(&self, path: &str) -> Result<usize, String> {
        let tab = self.current().ok_or_else(|| "无激活文档".to_string())?;
        save_pvdoc(path, &tab.doc).map_err(|e| e.to_string())
    }

    /// 关闭标签页（至少保留 1 个标签）
    pub fn close_tab(&mut self, idx: usize) {
        if self.tabs.len() <= 1 || idx >= self.tabs.len() {
            return;
        }
        self.tabs.remove(idx);
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len().saturating_sub(1);
        }
    }

    /// 快捷切换视角
    pub fn apply_standard_view(&mut self, view: StandardView) {
        if let Some(tab) = self.current_mut() {
            tab.viewport.camera.set_standard_view(view);
            self.status_message = format!("已切换至「{}」", view.label());
        }
    }

    /// 快捷缩放适配全机
    pub fn fit_current_view(&mut self) {
        if let Some(tab) = self.current_mut() {
            let aabb = tab.scene.total_aabb;
            tab.viewport.camera.fit_aabb(&aabb);
            self.status_message = "已居中适配整机视口".to_string();
        }
    }

    /// 切换壳体半透明
    pub fn toggle_xray(&mut self) {
        if let Some(tab) = self.current_mut() {
            tab.viewport.display_mode = if tab.viewport.display_mode == DisplayMode::XrayShell {
                DisplayMode::ShadedWithEdges
            } else {
                DisplayMode::XrayShell
            };
            self.status_message = if tab.viewport.display_mode == DisplayMode::XrayShell {
                "已开启壳体半透明透视模式".to_string()
            } else {
                "已恢复实体边线着色模式".to_string()
            };
        }
    }

    /// 开启多步顺序修改的原子撤销事务（供多行 AI 指令等需逐行读取最新模型状态的场景使用）
    #[must_use]
    pub fn begin_undo_transaction(&mut self) -> Option<UndoTransactionToken> {
        let tab_index = self.active_tab;
        let tab = self.tabs.get_mut(tab_index)?;
        let pre_doc = tab.doc.clone();
        let saved_undo = std::mem::take(&mut tab.undo_stack);
        Some(UndoTransactionToken {
            tab_index,
            pre_doc,
            saved_undo,
        })
    }

    /// 提交原子撤销事务：仅在 `mutated == true` 时将事务前快照入栈 1 次，否则原样恢复历史撤销栈
    pub fn commit_undo_transaction(&mut self, token: UndoTransactionToken, mutated: bool) {
        let UndoTransactionToken {
            tab_index,
            pre_doc,
            mut saved_undo,
        } = token;
        if let Some(tab) = self.tabs.get_mut(tab_index) {
            if mutated {
                if saved_undo.len() >= 64 {
                    saved_undo.remove(0);
                }
                saved_undo.push(pre_doc);
                tab.redo_stack.clear();
            }
            tab.undo_stack = saved_undo;
        }
    }

    /// 统一命令执行入口
    pub fn dispatch(&mut self, cmd: EngineCommand) {
        match cmd {
            EngineCommand::NewEmptyDocument => {
                let doc = presets::empty_document(self.untitled_counter);
                self.untitled_counter += 1;
                let title = doc.title.clone();
                self.tabs.push(DocumentTab::from_document(doc));
                self.active_tab = self.tabs.len().saturating_sub(1);
                self.status_message = format!("已新建文档「{title}」");
            }
            EngineCommand::OpenPreset { key } => {
                let doc = match key.as_str() {
                    "3e128" => presets::preset_3e_128_kettle_exchanger(),
                    "e205" => presets::preset_u_tube_exchanger(),
                    "aes" | "floating" => presets::preset_aes_floating_head_exchanger(),
                    "y101" | "spray_tower" => presets::preset_y101_spray_tower(),
                    "v1101" => presets::preset_v1101_vertical_ptfe_tank(),
                    "ydt10" | "yasongtong" => presets::preset_pressure_transfer_drum_10m3(),
                    "tank" => presets::preset_t301_atmospheric_storage_tank(),
                    "silo" => presets::preset_s401_industrial_silo(),
                    "wound" => presets::preset_e301_spiral_wound_exchanger(),
                    _ => presets::preset_spherical_tank(),
                };
                let title = doc.title.clone();
                self.tabs.push(DocumentTab::from_document(doc));
                self.active_tab = self.tabs.len().saturating_sub(1);
                self.status_message = format!("已打开模板「{title}」");
            }
            EngineCommand::AddAssemblyPoint {
                origin_mm,
                orientation,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let id = tab.doc.alloc_id();
                    let idx = tab.doc.assemblies.len() + 1;
                    tab.doc.assemblies.push(AssemblyPoint {
                        id,
                        name: format!("装配点{idx}"),
                        origin_mm,
                        orientation,
                        custom_frame: None,
                        main_chain: Vec::new(),
                    });
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    self.status_message = format!("已新增装配点{idx}");
                }
            }
            EngineCommand::ToggleOrientation { assembly_index } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    if let Some(ap) = tab.doc.assemblies.get_mut(assembly_index) {
                        ap.orientation = match ap.orientation {
                            Orientation::Vertical => Orientation::Horizontal,
                            Orientation::Horizontal => Orientation::Vertical,
                            Orientation::Tilted { .. } => Orientation::Horizontal,
                        };
                        ap.custom_frame = None;
                        tab.doc.dirty = true;
                    }
                    tab.rebuild_scene();
                    let aabb = tab.scene.total_aabb;
                    tab.viewport.camera.fit_aabb(&aabb);
                    self.status_message = "已切换设备立/卧姿态并重算坐标系".to_string();
                }
            }
            EngineCommand::AppendMainComponent {
                assembly_index,
                name,
                material,
                kind,
                visual,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let id = tab.doc.alloc_id();
                    if tab.doc.assemblies.is_empty() {
                        let ap_id = tab.doc.alloc_id();
                        tab.doc.assemblies.push(AssemblyPoint {
                            id: ap_id,
                            name: "装配点1".to_string(),
                            origin_mm: [0.0; 3],
                            orientation: Orientation::Vertical,
                            custom_frame: None,
                            main_chain: Vec::new(),
                        });
                    }
                    let mat_density = lookup_gb150_material(&material, 16.0, 20.0).density_kg_m3;
                    let target_idx = assembly_index.min(tab.doc.assemblies.len().saturating_sub(1));
                    if let Some(ap) = tab.doc.assemblies.get_mut(target_idx) {
                        ap.main_chain.push(MainComponent {
                            id,
                            name: name.clone(),
                            material,
                            density_kg_m3: mat_density,
                            kind,
                            visual,
                            mfg: MfgStatus::default(),
                            attachments: Vec::new(),
                        });
                    }
                    tab.doc.dirty = true;
                    tab.selected_node = Some(id);
                    tab.rebuild_scene();
                    self.status_message = format!("已顺接添加主构件「{name}」");
                }
            }
            EngineCommand::UpdateMainComponent {
                node_id,
                name,
                material,
                kind,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mat_density = lookup_gb150_material(&material, 16.0, 20.0).density_kg_m3;
                    if let Some(mc) = tab.doc.find_main_mut(node_id) {
                        mc.name = name.clone();
                        mc.material = material;
                        mc.density_kg_m3 = mat_density;
                        mc.kind = kind;
                        tab.doc.dirty = true;
                    }
                    tab.rebuild_scene();
                    self.status_message = format!("已更新主构件「{name}」，全链坐标与重量已实时刷新");
                }
            }
            EngineCommand::AttachToMain {
                parent_main_id,
                name,
                material,
                kind,
                visual,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let id = tab.doc.alloc_id();
                    let mat_density = lookup_gb150_material(&material, 12.0, 20.0).density_kg_m3;
                    if let Some(mc) = tab.doc.find_main_mut(parent_main_id) {
                        mc.attachments.push(Attachment {
                            id,
                            name: name.clone(),
                            material,
                            density_kg_m3: mat_density,
                            kind,
                            visual,
                            mfg: MfgStatus::default(),
                        });
                        tab.doc.dirty = true;
                        tab.selected_node = Some(id);
                        tab.rebuild_scene();
                        self.status_message = format!("已挂载附属件「{name}」");
                    } else {
                        self.status_message = "请先在元件树或 3D 视口中选中一个主构件".to_string();
                    }
                }
            }
            EngineCommand::DeleteNode { node_id } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    if tab.doc.delete_node(node_id) {
                        if tab.selected_node == Some(node_id) {
                            tab.selected_node = None;
                        }
                        tab.rebuild_scene();
                        self.status_message = "已删除选中构件并更新装配链".to_string();
                    }
                }
            }
            EngineCommand::FlipEllipticalHead { node_id } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    if let Some(mc) = tab.doc.find_main_mut(node_id)
                        && let MainComponentKind::EllipticalHead { flipped, .. } = &mut mc.kind
                    {
                        *flipped = !*flipped;
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message = "已翻转椭圆封头朝向".to_string();
                    }
                }
            }
            EngineCommand::SetPartVisual { node_id, visual } => {
                if let Some(tab) = self.current_mut() {
                    if tab.doc.set_visual(node_id, visual) {
                        tab.sync_visuals_in_place();
                    }
                }
            }
            EngineCommand::SetMfgStage { node_id, stage } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    if tab.doc.set_mfg_stage(node_id, stage) {
                        tab.sync_visuals_in_place();
                        self.status_message = format!("已更新报工工序为「{}」", stage.label());
                    }
                }
            }
            EngineCommand::UpdateMfgStatus { node_id, mfg } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mut updated = false;
                    if let Some(mc) = tab.doc.find_main_mut(node_id) {
                        mc.mfg = mfg;
                        updated = true;
                    } else if let Some(att) = tab.doc.find_attachment_mut(node_id) {
                        att.mfg = mfg;
                        updated = true;
                    }
                    if updated {
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message = "已更新构件制造班组/炉批号与检验追溯信息".to_string();
                    }
                }
            }
            EngineCommand::SetWorkMode { mode } => {
                if let Some(tab) = self.current_mut() {
                    tab.doc.work_mode = mode;
                    self.status_message = match mode {
                        WorkMode::Design => "已切换至「三维建模设计模式」".to_string(),
                        WorkMode::Workshop => {
                            "已切换至「智能车间制造看板」：已折叠建模功能区，完工构件呈翠绿色".to_string()
                        }
                    };
                }
            }
            EngineCommand::UpdateLining { lining } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mut fixed = lining;
                    // 严格遵守湖阳工程红线：玻璃鳞片严禁开通过气孔
                    if fixed.kind == pv_model::LiningKind::GlassFlake {
                        fixed.vent_hole = false;
                    }
                    tab.doc.lining = fixed;
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    self.status_message = format!(
                        "已更新特种防腐内衬为「{}」，重量与估算报价已同步刷新",
                        tab.doc.lining.kind.label()
                    );
                }
            }
            EngineCommand::ToggleStressTubeBundle => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mut toggled = false;
                    let mut high_density = false;
                    for ap in &mut tab.doc.assemblies {
                        for mc in &mut ap.main_chain {
                            for att in &mut mc.attachments {
                                if let AttachmentKind::TubeBundle {
                                    tube_od_mm,
                                    pitch_mm,
                                    ..
                                } = &mut att.kind
                                {
                                    if *pitch_mm > 20.0 {
                                        *tube_od_mm = 7.0;
                                        *pitch_mm = 8.4; // 约 18,000 ~ 20,000 根！
                                        high_density = true;
                                    } else {
                                        *tube_od_mm = 25.0;
                                        *pitch_mm = 44.0;
                                        high_density = false;
                                    }
                                    toggled = true;
                                }
                            }
                        }
                    }
                    if toggled {
                        tab.rebuild_scene();
                        let count = tab.scene.summary.instance_count;
                        self.status_message = if high_density {
                            format!("万管 GPU Instancing 压测已开启：当前实例化渲染 {count} 根换热管")
                        } else {
                            format!("已恢复标准管束密度：{count} 根换热管")
                        };
                    } else {
                        self.status_message = "当前文档不含换热管束（请切至 3E-128.pvdoc 体验万管渲染）".to_string();
                    }
                }
            }
            EngineCommand::AddReviewNote {
                target_node,
                author,
                content,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let next_id = tab.doc.notes.iter().map(|n| n.id).max().unwrap_or(0) + 1;
                    tab.doc.notes.push(ReviewNote {
                        id: next_id,
                        target_node,
                        author,
                        content,
                        resolved: false,
                    });
                    tab.doc.dirty = true;
                    self.status_message = "已添加 3D 审图批注".to_string();
                }
            }
            EngineCommand::ToggleNoteResolved { note_id } => {
                if let Some(tab) = self.current_mut()
                    && tab.doc.notes.iter().any(|n| n.id == note_id)
                {
                    tab.push_undo();
                    if let Some(n) = tab.doc.notes.iter_mut().find(|n| n.id == note_id) {
                        n.resolved = !n.resolved;
                        tab.doc.dirty = true;
                    }
                }
            }
            EngineCommand::SaveCheckpoint { label } => {
                if let Some(tab) = self.current_mut()
                    && let Ok(json) = serde_json::to_string(&tab.doc.assemblies)
                {
                    tab.doc.checkpoints.push(NamedCheckpoint {
                        label: label.clone(),
                        assemblies_json: json,
                    });
                    self.status_message = format!("已保存命名检查点「{label}」");
                }
            }
            EngineCommand::RestoreCheckpoint { index } => {
                if let Some(tab) = self.current_mut()
                    && let Some(cp) = tab.doc.checkpoints.get(index).cloned()
                    && let Ok(restored) = serde_json::from_str::<Vec<AssemblyPoint>>(&cp.assemblies_json)
                {
                    tab.push_undo();
                    tab.doc.assemblies = restored;
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    self.status_message = format!("已恢复至检查点「{}」", cp.label);
                }
            }
            EngineCommand::ShowAllParts => {
                if let Some(tab) = self.current_mut() {
                    for ap in &mut tab.doc.assemblies {
                        for mc in &mut ap.main_chain {
                            mc.visual.visible = true;
                            for att in &mut mc.attachments {
                                att.visual.visible = true;
                            }
                        }
                    }
                    tab.doc.clear_all_hidden_subparts();
                    tab.sync_visuals_in_place();
                    self.status_message = "已恢复全部构件及子零件显示".to_string();
                }
            }
            EngineCommand::IsolatePart { node_id } => {
                if let Some(tab) = self.current_mut() {
                    for ap in &mut tab.doc.assemblies {
                        for mc in &mut ap.main_chain {
                            mc.visual.visible = mc.id == node_id;
                            for att in &mut mc.attachments {
                                att.visual.visible = att.id == node_id;
                            }
                        }
                    }
                    tab.doc.clear_hidden_subparts_for(node_id);
                    tab.sync_visuals_in_place();
                    self.status_message = "已单独显示选中构件（点击恢复全显可还原）".to_string();
                }
            }
            EngineCommand::ToggleSubPartVisible { node_id, sub_key } => {
                if let Some(tab) = self.current_mut() {
                    let parent_visible = tab
                        .doc
                        .find_main(node_id)
                        .map(|m| m.visual.visible)
                        .or_else(|| tab.doc.find_attachment(node_id).map(|a| a.visual.visible))
                        .unwrap_or(true);
                    let next_vis = if !parent_visible {
                        tab.doc.set_subpart_visible(node_id, &sub_key, true);
                        true
                    } else {
                        tab.doc.toggle_subpart_visible(node_id, &sub_key)
                    };
                    if next_vis {
                        for ap in &mut tab.doc.assemblies {
                            for mc in &mut ap.main_chain {
                                if mc.id == node_id {
                                    mc.visual.visible = true;
                                }
                                for att in &mut mc.attachments {
                                    if att.id == node_id {
                                        att.visual.visible = true;
                                    }
                                }
                            }
                        }
                    }
                    tab.sync_visuals_in_place();
                    self.status_message = if next_vis {
                        format!("已显示子零件：{sub_key}")
                    } else {
                        format!("已隐藏子零件：{sub_key}")
                    };
                }
            }
            EngineCommand::IsolateSubPart {
                node_id,
                sub_key,
                all_sub_keys,
            } => {
                if let Some(tab) = self.current_mut() {
                    for ap in &mut tab.doc.assemblies {
                        for mc in &mut ap.main_chain {
                            mc.visual.visible = mc.id == node_id;
                            for att in &mut mc.attachments {
                                att.visual.visible = att.id == node_id;
                            }
                        }
                    }
                    tab.doc.clear_hidden_subparts_for(node_id);
                    for k in &all_sub_keys {
                        if k != &sub_key {
                            tab.doc.set_subpart_visible(node_id, k, false);
                        }
                    }
                    tab.sync_visuals_in_place();
                    self.status_message = format!("已单独显示子零件：{sub_key}（点击恢复全显可还原）");
                }
            }
            EngineCommand::SetComponentStandard { node_id, standard } => {
                if let Some(tab) = self.current_mut() {
                    let prev_doc = tab.doc.clone();
                    if tab.doc.set_component_standard(node_id, &standard) {
                        if tab.undo_stack.len() >= 64 {
                            tab.undo_stack.remove(0);
                        }
                        tab.undo_stack.push(prev_doc);
                        tab.redo_stack.clear();
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message = format!("已更新执行标准：{standard}");
                    }
                }
            }
            EngineCommand::AutoAssignColors => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let palette = [
                        (78, 156, 218),
                        (226, 74, 152),
                        (64, 198, 146),
                        (186, 206, 52),
                        (156, 86, 214),
                        (232, 142, 54),
                        (68, 202, 216),
                    ];
                    let mut idx = 0usize;
                    for ap in &mut tab.doc.assemblies {
                        for mc in &mut ap.main_chain {
                            let (r, g, b) = palette[idx % palette.len()];
                            mc.visual.r = r;
                            mc.visual.g = g;
                            mc.visual.b = b;
                            idx += 1;
                            for att in &mut mc.attachments {
                                let (ar, ag, ab) = palette[idx % palette.len()];
                                att.visual.r = ar;
                                att.visual.g = ag;
                                att.visual.b = ab;
                                idx += 1;
                            }
                        }
                    }
                    tab.sync_visuals_in_place();
                    self.status_message = "已一键自动配色全部构件".to_string();
                }
            }
            EngineCommand::ComputeQuote { profile_override } => {
                if let Some(tab) = self.current_mut() {
                    match tab.recompute_quote(profile_override.as_ref()) {
                        Ok(report) => {
                            let total_cny = report.columns.col14_display_cents();
                            let tbd_cnt = report.missing_tbd_fields.len();
                            let seam_cnt = report.welds.seams.len();
                            let weld_m = report.welds.total_weld_length_m;
                            self.status_message = if tbd_cnt > 0 {
                                format!(
                                    "报价核算完成：含税总价 ¥{total_cny:.2}（{tbd_cnt} 项厂内单价/定额待录入 TBD）| 焊缝 {seam_cnt} 条 / {weld_m:.2} m"
                                )
                            } else {
                                format!(
                                    "报价核算完成：含税总价 ¥{total_cny:.2}（成本 ¥{:.2}）| 焊缝 {seam_cnt} 条 / {weld_m:.2} m",
                                    report.columns.col12_total_cost
                                )
                            };
                        }
                        Err(err) => {
                            self.status_message = format!("报价核算失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::UpdatePricingProfile { profile } => {
                if let Some(tab) = self.current_mut() {
                    let name = profile.profile_name.clone();
                    tab.pricing_profile = profile;
                    tab.quote_cache = None;
                    self.status_message = format!("已更新报价配置表「{name}」，请重新核算报价");
                }
            }
            EngineCommand::InspectWeldSummary => {
                if let Some(tab) = self.current() {
                    match WeldConsumableEngine::evaluate(&tab.doc, &tab.scene, &tab.pricing_profile) {
                        Ok(summary) => {
                            let mut len_a = 0.0;
                            let mut len_b = 0.0;
                            let mut len_c = 0.0;
                            let mut len_d = 0.0;
                            let mut len_e = 0.0;
                            let mut len_tube = 0.0;
                            for s in &summary.seams {
                                let m = s.length_mm / 1000.0;
                                match s.weld_class {
                                    WeldClass::ClassA => len_a += m,
                                    WeldClass::ClassB => len_b += m,
                                    WeldClass::ClassC => len_c += m,
                                    WeldClass::ClassD => len_d += m,
                                    WeldClass::ClassE => len_e += m,
                                    WeldClass::TubeToTubesheet => len_tube += m,
                                }
                            }
                            let total_consumable_kg = summary.carbon_consumable_kg
                                + summary.stainless_consumable_kg
                                + summary.transition_consumable_kg;
                            self.status_message = format!(
                                "焊缝汇总：共 {} 条，总长 {:.2} m（A:{len_a:.1}m B:{len_b:.1}m C:{len_c:.1}m D:{len_d:.1}m E:{len_e:.1}m 管头:{len_tube:.1}m）| 焊材 {total_consumable_kg:.1} kg",
                                summary.seams.len(),
                                summary.total_weld_length_m,
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("焊缝汇总失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::ExportStep { path, options } => {
                if let Some(tab) = self.current() {
                    let tsg = tab.classify_tsg21(
                        tab.doc.meta.design_pressure_a_mpa,
                        tab.infer_hazard_group(),
                        MediumPhase::GasOrLiquefiedGas,
                    );
                    let (st, s20) = tab.primary_shell_stresses();
                    let ptest = tab.compute_pressure_test(st, s20);
                    let tech = ExportTechSummary {
                        tsg21_category: tsg.category_name,
                        requires_gov_inspection: tsg.requires_gov_inspection,
                        pressure_test_desc: ptest.describe(),
                        ndt_requirement: format!("{:.0}% RT", tsg.recommended_ndt_ratio_pct),
                        extra_tech_notes: Vec::new(),
                    };
                    match export_step_ap214(&path, &tab.doc, &tab.scene, Some(&tech), &options) {
                        Ok(report) => {
                            self.status_message = format!(
                                "STEP AP214 已导出至 {}（{} 实体，{} 字节，复用管束 {} 根/{} 原型）",
                                path,
                                report.stats.entity_count,
                                report.stats.byte_len,
                                report.stats.instanced_tube_count,
                                report.stats.tube_prototype_count,
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("STEP 导出失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::ExportDxf { path, options } => {
                if let Some(tab) = self.current() {
                    let tsg = tab.classify_tsg21(
                        tab.doc.meta.design_pressure_a_mpa,
                        tab.infer_hazard_group(),
                        MediumPhase::GasOrLiquefiedGas,
                    );
                    let (st, s20) = tab.primary_shell_stresses();
                    let ptest = tab.compute_pressure_test(st, s20);
                    let tech = ExportTechSummary {
                        tsg21_category: tsg.category_name,
                        requires_gov_inspection: tsg.requires_gov_inspection,
                        pressure_test_desc: ptest.describe(),
                        ndt_requirement: format!("{:.0}% RT", tsg.recommended_ndt_ratio_pct),
                        extra_tech_notes: Vec::new(),
                    };
                    let bom = if let Some(q) = &tab.quote_cache {
                        ExportBomTable {
                            rows: q
                                .bom
                                .items
                                .iter()
                                .enumerate()
                                .map(|(idx, item)| ExportBomRow {
                                    item_no: (idx + 1) as u32,
                                    standard_or_drawing: match &item.weight_source {
                                        WeightSource::StandardTable { standard } => {
                                            standard.clone()
                                        }
                                        WeightSource::GeometricFallback => {
                                            item.spec.clone()
                                        }
                                        WeightSource::Estimated { basis } => basis.clone(),
                                    },
                                    name: item.name.clone(),
                                    quantity: item.quantity,
                                    material: item.material.clone(),
                                    unit_weight_kg: item.unit_weight_kg,
                                    total_weight_kg: item.total_weight_kg,
                                    remark: item.spec.clone(),
                                    is_nozzle_part: matches!(
                                        item.category,
                                        BomCategory::NozzlePipe | BomCategory::StandardFlange
                                    ),
                                })
                                .collect(),
                            total_weight_kg: q.bom.total_net_weight_kg,
                        }
                    } else {
                        ExportBomTable::from_document_and_scene(&tab.doc, &tab.scene)
                    };
                    match export_dxf_r12(
                        &path,
                        &tab.doc,
                        &tab.scene,
                        Some(&bom),
                        Some(&tech),
                        &options,
                    ) {
                        Ok(report) => {
                            self.status_message = format!(
                                "AC1009 DXF 工程图已导出至 {}（{} 图元，{} 字节）",
                                path, report.stats.entity_count, report.stats.byte_len,
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("DXF 导出失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::ExportFabricationDxf { path, options } => {
                if let Some(tab) = self.current() {
                    match export_fabrication_dxf_r12(&path, &tab.doc, &tab.scene, &options) {
                        Ok(report) => {
                            self.status_message = format!(
                                "AC1009 制造排板与开孔下料图 DXF 已导出至 {}（{} 图元，{} 字节）",
                                path, report.stats.entity_count, report.stats.byte_len,
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("制造图 DXF 导出失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::ExportVisibleProjectionDxf { path, encoding } => {
                if let Some(tab) = self.current() {
                    match export_visible_projection_dxf_r12(&path, &tab.doc, &tab.scene, encoding) {
                        Ok(report) => {
                            self.status_message = format!(
                                "当前可见模型投影轮廓 DXF 已导出至 {}（{} 图元，{} 字节）",
                                path, report.stats.entity_count, report.stats.byte_len,
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("可见模型投影 DXF 导出失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::SaveDocument { path } => {
                if let Some(tab) = self.current_mut() {
                    match save_pvdoc(&path, &tab.doc) {
                        Ok(bytes) => {
                            tab.doc.dirty = false;
                            tab.source_path = Some(path.clone());
                            self.status_message =
                                format!("文档已保存至 {path}（{bytes} 字节）");
                        }
                        Err(err) => {
                            self.status_message = format!("保存文档失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::ExportGhpv { path } => {
                if let Some(tab) = self.current() {
                    match save_ghpv(&path, &tab.doc) {
                        Ok(bytes) => {
                            self.status_message = format!(
                                "兼容工程模型 (.ghpv) 已导出至 {path}（{bytes} 字节，支持双向重新导入）"
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("导出 .ghpv 兼容模型失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::LoadDocument { path } => {
                let req_key = normalize_doc_path_key(&path);
                if let Some(existing_idx) = self.tabs.iter().position(|t| {
                    t.source_path
                        .as_deref()
                        .is_some_and(|sp| normalize_doc_path_key(sp) == req_key)
                }) {
                    self.active_tab = existing_idx;
                    let title = self.tabs[existing_idx].doc.title.clone();
                    self.status_message = format!("文档「{title}」已打开，已切换至对应标签页");
                } else {
                    match load_pvdoc(&path) {
                        Ok(doc) => {
                            let title = doc.title.clone();
                            let mut tab = DocumentTab::from_document(doc);
                            tab.source_path = Some(path.clone());
                            self.tabs.push(tab);
                            self.active_tab = self.tabs.len().saturating_sub(1);
                            self.status_message = format!("已加载文档「{title}」（来自 {path}）");
                        }
                        Err(err) => {
                            self.status_message = format!("加载文档失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::BatchAddTowerPlatforms {
                parent_main_id,
                levels,
                start_elevation_mm,
                spacing_mm,
                width_mm,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let plan = LadderPlatformPlanner::batch_generate_tower_platforms(
                        &TowerPlatformBatchConfig {
                            levels,
                            start_elevation_mm,
                            level_spacing_mm: spacing_mm,
                            platform_width_mm: width_mm,
                            ..Default::default()
                        },
                    );
                    let mut new_atts = Vec::with_capacity(plan.platforms.len() + plan.ladders.len());
                    for p in plan.platforms {
                        let id = tab.doc.alloc_id();
                        new_atts.push(Attachment {
                            id,
                            name: p.name,
                            material: "Q235B".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Platform {
                                elevation_mm: p.elevation_mm,
                                start_angle_deg: p.start_angle_deg,
                                sweep_angle_deg: p.sweep_angle_deg,
                                width_mm: p.width_mm,
                                guardrail_height_mm: p.guardrail_height_mm,
                                is_horizontal_vessel: false,
                            },
                            visual: PartVisual::rgb(172, 198, 56),
                            mfg: MfgStatus::default(),
                        });
                    }
                    for l in plan.ladders {
                        let id = tab.doc.alloc_id();
                        new_atts.push(Attachment {
                            id,
                            name: l.name,
                            material: "Q235B".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Ladder {
                                start_elevation_mm: l.start_elevation_mm,
                                end_elevation_mm: l.end_elevation_mm,
                                angle_deg: l.angle_deg,
                                width_mm: l.width_mm,
                                is_spiral: false,
                                has_safety_cage: l.has_safety_cage,
                            },
                            visual: PartVisual::rgb(232, 178, 48),
                            mfg: MfgStatus::default(),
                        });
                    }
                    let added = new_atts.len();
                    if let Some(mc) = tab.doc.find_main_mut(parent_main_id) {
                        mc.attachments.extend(new_atts);
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message = format!(
                            "已按 HG/T 21543 批量挂载 {levels} 层塔器平台与交错直梯（共 {added} 件）"
                        );
                    } else {
                        self.status_message = "请先选中一个主筒体再批量生成梯子平台".to_string();
                    }
                }
            }
            EngineCommand::RunStorageTankCalc {
                diameter_mm,
                total_height_mm,
            } => {
                let res = StorageTankEngine::calculate(&StorageTankDesignInput {
                    diameter_mm,
                    total_height_mm,
                    ..Default::default()
                });
                let thks: Vec<String> = res
                    .courses
                    .iter()
                    .map(|c| format!("{:.0}", c.nominal_thickness_mm))
                    .collect();
                self.status_message = format!(
                    "GB 50341 核算：容积 {:.0}m³ | {}圈壁厚 [{}]mm | 罐底 {:.0}kg | 总重 {:.0}kg",
                    res.nominal_volume_m3,
                    res.courses.len(),
                    thks.join("/"),
                    res.bottom.total_weight_kg,
                    res.total_steel_weight_kg,
                );
            }
            EngineCommand::RunSphereTankCalc {
                inner_diameter_mm,
                design_pressure_mpa,
                band_count,
            } => {
                let res = SphericalTankEngine::calculate(&SphericalTankInput {
                    inner_diameter_mm,
                    design_pressure_mpa,
                    band_count,
                    ..Default::default()
                });
                self.status_message = format!(
                    "GB/T 12337 球罐核算：容积 {:.0}m³ | 计厚 {:.1}mm → 推荐壁厚 {:.0}mm | {}带共{}瓣 | 球壳重 {:.0}kg",
                    res.volume_m3,
                    res.calculated_thickness_mm,
                    res.nominal_thickness_mm,
                    res.bands.len(),
                    res.total_petals,
                    res.shell_weight_kg,
                );
            }
            EngineCommand::RunSiloCalc {
                diameter_mm,
                cylinder_height_mm,
                hopper_height_mm,
            } => {
                let res = SiloEngine::calculate(&SiloDesignInput {
                    diameter_mm,
                    cylinder_height_mm,
                    hopper_height_mm,
                    ..Default::default()
                });
                self.status_message = format!(
                    "Janssen 料仓核算：容积 {:.1}m³ | 满料 {:.1}t | 最大侧压 {:.1}kPa | 推荐壁厚 {:.0}mm | 锥斗半角 {:.1}°",
                    res.total_volume_m3,
                    res.max_stored_mass_kg / 1000.0,
                    res.max_horizontal_pressure_kpa,
                    res.recommended_shell_thickness_mm,
                    res.hopper_half_angle_deg,
                );
            }
            EngineCommand::ExportSw6Transfer { path } => {
                if let Some(tab) = self.current() {
                    let report = tab.build_strength_report();
                    let transfer = pv_calc::sw6_bridge::export_sw6_transfer(&tab.doc, &report);
                    match transfer.to_json() {
                        Ok(json) => match std::fs::write(&path, json.as_bytes()) {
                            Ok(()) => {
                                self.status_message = format!(
                                    "已导出 SW6-2011 中转文件至 {path}（{} 个受压构件 / {} 个开孔）",
                                    transfer.components.len(),
                                    transfer.nozzles.len()
                                );
                            }
                            Err(e) => {
                                self.status_message = format!("写入 {path} 失败：{e}");
                            }
                        },
                        Err(e) => {
                            self.status_message = format!("SW6 中转文件序列化失败：{e}");
                        }
                    }
                }
            }
            EngineCommand::CrossCheckSw6 { sw6_json_path } => {
                if let Some(tab) = self.current() {
                    match std::fs::read_to_string(sw6_json_path.trim()) {
                        Ok(json) => {
                            let report = tab.build_strength_report();
                            match pv_calc::sw6_bridge::cross_check_from_json(&report, &json) {
                                Ok(sheet) => {
                                    let verdict = if sheet.all_aligned {
                                        "全部对齐，可通过特检院图审"
                                    } else {
                                        "存在不一致项，禁止签发图纸"
                                    };
                                    let bad = sheet.rows.iter().filter(|r| !r.aligned).count();
                                    self.status_message = format!(
                                        "SW6 核对单：{}（{} 行 / 不一致 {} 项 / CAD缺构件 {} / SW6缺构件 {}）",
                                        verdict,
                                        sheet.rows.len(),
                                        bad,
                                        sheet.missing_in_sw6.len(),
                                        sheet.missing_in_cad.len()
                                    );
                                    self.last_sw6_sheet = Some(sheet);
                                }
                                Err(e) => {
                                    self.status_message =
                                        format!("SW6 计算书核对失败：{e}");
                                }
                            }
                        }
                        Err(e) => {
                            self.status_message =
                                format!("读取 {sw6_json_path} 失败：{e}");
                        }
                    }
                }
            }
            EngineCommand::ExportFeaInp { path, options } => {
                if let Some(tab) = self.current() {
                    match export_fea_inp_to_file(&path, &tab.doc, &options) {
                        Ok(report) => {
                            self.status_message = format!(
                                "FEA 中面壳单元已导出至 {}（{} 个 S4R 单元，{} 字节）",
                                path, report.stats.entity_count, report.stats.byte_len
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("FEA 导出失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::ExportPdmsMacro { path, options } => {
                if let Some(tab) = self.current() {
                    match export_pdms_macro_to_file(&path, &tab.doc, &options) {
                        Ok(report) => {
                            self.status_message = format!(
                                "PDMS/E3D 宏脚本已导出至 {}（{} 个实体/管口，{} 字节）",
                                path, report.stats.entity_count, report.stats.byte_len
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("PDMS/E3D 导出失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::ExportNozzleDataCsv { path } => {
                if let Some(tab) = self.current() {
                    use std::fmt::Write as _;
                    let mut csv = String::from(
                        "\u{feff}位号,所在主构件,DN(mm),PN(MPa),壁厚(mm),外伸H(mm),内伸L2(mm),偏心E(mm),轴向偏移(mm),方位角(deg),法兰标准,法兰型式,密封面,接管材料,法兰材料,补强圈,盲板BL,90度弯头\n",
                    );
                    let mut count = 0_usize;
                    for ap in &tab.doc.assemblies {
                        for mc in &ap.main_chain {
                            for att in &mc.attachments {
                                if let AttachmentKind::Nozzle {
                                    dn_mm,
                                    projection_mm,
                                    wall_thickness_mm,
                                    axial_offset_mm,
                                    angle_deg,
                                    has_repad,
                                    pn_mpa,
                                    flange_spec,
                                    ..
                                } = &att.kind
                                {
                                    let flg_mat = if flange_spec.flange_material.is_empty() {
                                        att.material.as_str()
                                    } else {
                                        flange_spec.flange_material.as_str()
                                    };
                                    let csv_esc = |s: &str| -> String {
                                        let starts_formula = match s.as_bytes().first() {
                                            Some(b'=' | b'+' | b'@' | b'\t' | b'\r') => true,
                                            Some(b'-') => s.len() > 1 && s.trim().parse::<f64>().is_err(),
                                            _ => false,
                                        };
                                        let safe: std::borrow::Cow<'_, str> = if starts_formula {
                                            std::borrow::Cow::Owned(format!("'{s}"))
                                        } else {
                                            std::borrow::Cow::Borrowed(s)
                                        };
                                        if safe.contains([',', '"', '\n', '\r']) {
                                            format!("\"{}\"", safe.replace('"', "\"\""))
                                        } else {
                                            safe.into_owned()
                                        }
                                    };
                                    let _ = writeln!(
                                        csv,
                                        "{},{},{:.0},{:.2},{:.1},{:.1},{:.1},{:.1},{:.1},{:.1},{},{},{},{},{},{},{},{}",
                                        csv_esc(&att.name),
                                        csv_esc(&mc.name),
                                        dn_mm,
                                        pn_mpa,
                                        wall_thickness_mm,
                                        projection_mm,
                                        flange_spec.internal_projection_mm,
                                        flange_spec.eccentricity_mm,
                                        axial_offset_mm,
                                        angle_deg,
                                        csv_esc(&flange_spec.standard),
                                        csv_esc(&flange_spec.flange_type),
                                        csv_esc(&flange_spec.facing),
                                        csv_esc(&att.material),
                                        csv_esc(flg_mat),
                                        if *has_repad { "是" } else { "否" },
                                        if flange_spec.has_blind_flange { "是" } else { "否" },
                                        if flange_spec.has_elbow { "是" } else { "否" },
                                    );
                                    count += 1;
                                }
                            }
                        }
                    }
                    let p = std::path::Path::new(&path);
                    if let Some(par) = p.parent() && !par.as_os_str().is_empty() {
                        let _ = std::fs::create_dir_all(par);
                    }
                    match std::fs::write(p, csv.as_bytes()) {
                        Ok(()) => {
                            self.status_message = format!(
                                "配管专业管口提资表 CSV 已导出至 {path}（共 {count} 个管口，兼容 SP3D/PDMS 提资）"
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("导出管口提资表失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::ExportHtmlDelivery { path, options } => {
                if let Some(tab) = self.current() {
                    let tsg = tab.classify_tsg21(
                        tab.doc.meta.design_pressure_a_mpa,
                        tab.infer_hazard_group(),
                        MediumPhase::GasOrLiquefiedGas,
                    );
                    let (st, s20) = tab.primary_shell_stresses();
                    let ptest = tab.compute_pressure_test(st, s20);
                    let tech = ExportTechSummary {
                        tsg21_category: tsg.category_name,
                        requires_gov_inspection: tsg.requires_gov_inspection,
                        pressure_test_desc: ptest.describe(),
                        ndt_requirement: format!("{:.0}% RT", tsg.recommended_ndt_ratio_pct),
                        extra_tech_notes: Vec::new(),
                    };
                    let bom = ExportBomTable::from_document_and_scene(&tab.doc, &tab.scene);
                    match export_html_delivery_to_file(
                        &path,
                        &tab.doc,
                        &tab.scene,
                        Some(&bom),
                        Some(&tech),
                        &options,
                    ) {
                        Ok(report) => {
                            self.status_message = format!(
                                "离线 3D 数字化交付包已导出至 {}（{} 条 3D 轮廓线，{} 字节，浏览器直接打开）",
                                path, report.stats.entity_count, report.stats.byte_len
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("HTML 交付包导出失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::ExportDeliveryBundle {
                output_dir,
                dxf_opts,
                step_opts,
                high_hazard_medium,
                check_full_vacuum,
            } => {
                if let Some(tab) = self.current() {
                    let hazard = if high_hazard_medium {
                        MediumHazardGroup::Group1ToxicOrExplosive
                    } else {
                        MediumHazardGroup::Group2General
                    };
                    match tab.export_delivery_bundle(
                        &output_dir,
                        &dxf_opts,
                        &step_opts,
                        hazard,
                        check_full_vacuum,
                    ) {
                        Ok(sum) => {
                            self.status_message = format!(
                                "一键全套工程交付包已归档至 {}（共 {} 个文件，{:.1} KB），双击 index.html 总览并打印 PDF",
                                sum.output_dir,
                                sum.exported_files.len(),
                                sum.total_bytes as f64 / 1024.0,
                            );
                        }
                        Err(err) => {
                            self.status_message = format!("一键导出工程交付包失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::GenerateCappCard { output_md_path } => {
                if let Some(tab) = self.current() {
                    match CappEngine::generate(&tab.doc, &tab.scene, &tab.pricing_profile) {
                        Ok(card) => {
                            let md = CappEngine::to_markdown(&card);
                            if let Some(path) = output_md_path {
                                if let Some(parent) = std::path::Path::new(&path).parent()
                                    && !parent.as_os_str().is_empty()
                                {
                                    let _ = std::fs::create_dir_all(parent);
                                }
                                match std::fs::write(&path, md.as_bytes()) {
                                    Ok(()) => {
                                        self.status_message = format!(
                                            "CAPP 工艺过程卡已生成 {} 道工序并保存至 {path}（PWHT: {}）",
                                            card.steps.len(),
                                            if card.requires_pwht { "需要" } else { "免除" }
                                        );
                                    }
                                    Err(err) => {
                                        self.status_message = format!("写出 CAPP 文件失败：{err}");
                                    }
                                }
                            } else {
                                self.status_message = format!(
                                    "CAPP 工艺过程卡生成完成：共 {} 道工序 | 焊缝 {:.2}m | PWHT: {}",
                                    card.steps.len(),
                                    card.total_weld_length_m,
                                    if card.requires_pwht { "需要" } else { "免除" }
                                );
                            }
                        }
                        Err(err) => {
                            self.status_message = format!("CAPP 工艺卡生成失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::RunWoundTubeCalc {
                shell_inner_diameter_mm,
                bundle_height_mm,
            } => {
                let res = WoundTubeEngine::calculate(&WoundTubeInput {
                    shell_inner_diameter_mm,
                    bundle_height_mm,
                    ..Default::default()
                });
                self.status_message = format!(
                    "绕管换热器核算：{}层交替缠绕 | 共{}根管 | 总管长 {:.0}m | 传热面积 {:.1}m² | 管束重 {:.0}kg",
                    res.layer_count,
                    res.total_tube_count,
                    res.total_tube_length_m,
                    res.total_heat_transfer_area_m2,
                    res.tube_bundle_weight_kg,
                );
            }
            EngineCommand::InsertMainComponent {
                assembly_index,
                insert_index,
                name,
                material,
                kind,
                visual,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let id = tab.doc.alloc_id();
                    if tab.doc.assemblies.is_empty() {
                        let ap_id = tab.doc.alloc_id();
                        tab.doc.assemblies.push(AssemblyPoint {
                            id: ap_id,
                            name: "装配点1".to_string(),
                            origin_mm: [0.0; 3],
                            orientation: Orientation::Vertical,
                            custom_frame: None,
                            main_chain: Vec::new(),
                        });
                    }
                    let mat_density = lookup_gb150_material(&material, 16.0, 20.0).density_kg_m3;
                    let target_idx = assembly_index.min(tab.doc.assemblies.len().saturating_sub(1));
                    if let Some(ap) = tab.doc.assemblies.get_mut(target_idx) {
                        let pos = insert_index.min(ap.main_chain.len());
                        ap.main_chain.insert(
                            pos,
                            MainComponent {
                                id,
                                name: name.clone(),
                                material,
                                density_kg_m3: mat_density,
                                kind,
                                visual,
                                mfg: MfgStatus::default(),
                                attachments: Vec::new(),
                            },
                        );
                    }
                    tab.doc.dirty = true;
                    tab.selected_node = Some(id);
                    tab.rebuild_scene();
                    self.status_message = format!("已在指定位置之前插入主构件「{name}」，后续构件已自动顺推");
                }
            }
            EngineCommand::MoveMainComponent { node_id, move_up } => {
                if let Some(tab) = self.current_mut() {
                    let loc = tab.doc.assemblies.iter().enumerate().find_map(|(ai, ap)| {
                        ap.main_chain.iter().position(|m| m.id == node_id).and_then(|idx| {
                            let dst = if move_up {
                                idx.checked_sub(1)
                            } else if idx + 1 < ap.main_chain.len() {
                                Some(idx + 1)
                            } else {
                                None
                            };
                            dst.map(|d| (ai, idx, d))
                        })
                    });
                    if let Some((ai, src, dst)) = loc {
                        tab.push_undo();
                        let mut moved_name = String::new();
                        if let Some(ap) = tab.doc.assemblies.get_mut(ai) {
                            ap.main_chain.swap(src, dst);
                            moved_name = ap.main_chain[dst].name.clone();
                        }
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        let dir_lbl = if move_up { "前移" } else { "后移" };
                        self.status_message = format!("已将主构件「{moved_name}」{dir_lbl}一位并重算全链坐标");
                    }
                }
            }
            EngineCommand::DuplicateNode { node_id } => {
                if let Some(tab) = self.current_mut() {
                    let main_loc = tab.doc.assemblies.iter().enumerate().find_map(|(ai, ap)| {
                        ap.main_chain
                            .iter()
                            .position(|m| m.id == node_id)
                            .map(|mi| (ai, mi, ap.main_chain[mi].clone()))
                    });
                    if let Some((ai, mi, mut cloned)) = main_loc {
                        tab.push_undo();
                        let new_id = tab.doc.alloc_id();
                        cloned.id = new_id;
                        cloned.name = next_unique_node_name(&tab.doc, &cloned.name);
                        for att in &mut cloned.attachments {
                            att.id = tab.doc.alloc_id();
                        }
                        let new_name = cloned.name.clone();
                        if let Some(ap) = tab.doc.assemblies.get_mut(ai) {
                            ap.main_chain.insert(mi + 1, cloned);
                        }
                        tab.doc.dirty = true;
                        tab.selected_node = Some(new_id);
                        tab.rebuild_scene();
                        self.status_message = format!("已复制主构件「{new_name}」并顺接至后方");
                    } else {
                        let att_loc = tab.doc.assemblies.iter().enumerate().find_map(|(ai, ap)| {
                            ap.main_chain.iter().enumerate().find_map(|(mi, mc)| {
                                mc.attachments
                                    .iter()
                                    .find(|a| a.id == node_id)
                                    .map(|a| (ai, mi, a.clone()))
                            })
                        });
                        if let Some((ai, mi, mut cloned)) = att_loc {
                            tab.push_undo();
                            let new_id = tab.doc.alloc_id();
                            cloned.id = new_id;
                            cloned.name = next_unique_node_name(&tab.doc, &cloned.name);
                            match &mut cloned.kind {
                                AttachmentKind::Nozzle { axial_offset_mm, .. }
                                | AttachmentKind::Saddle { axial_offset_mm, .. }
                                | AttachmentKind::SupportLug { axial_offset_mm, .. }
                                | AttachmentKind::StiffeningRing { axial_offset_mm, .. }
                                | AttachmentKind::NameplateAndGround { axial_offset_mm, .. }
                                | AttachmentKind::LevelGauge { axial_offset_mm, .. }
                                | AttachmentKind::Handhole { axial_offset_mm, .. }
                                | AttachmentKind::InternalBaffleOrPipe { axial_offset_mm, .. }
                                | AttachmentKind::BracketSupport { axial_offset_mm, .. }
                                | AttachmentKind::SafetyReliefDevice { axial_offset_mm, .. }
                                | AttachmentKind::BreatherAndArrestor { axial_offset_mm, .. }
                                | AttachmentKind::DrainAndVentSet { axial_offset_mm, .. } => {
                                    *axial_offset_mm += 300.0;
                                }
                                AttachmentKind::InsulationSupportRing { axial_start_mm, .. }
                                | AttachmentKind::ExternalJacketOrCoil { axial_start_mm, .. }
                                | AttachmentKind::CathodicAnode { axial_start_mm, .. } => {
                                    *axial_start_mm += 300.0;
                                }
                                AttachmentKind::Platform { elevation_mm, .. } => {
                                    *elevation_mm += 1500.0;
                                }
                                _ => {}
                            }
                            let new_name = cloned.name.clone();
                            if let Some(mc) = tab
                                .doc
                                .assemblies
                                .get_mut(ai)
                                .and_then(|ap| ap.main_chain.get_mut(mi))
                            {
                                mc.attachments.push(cloned);
                            }
                            tab.doc.dirty = true;
                            tab.selected_node = Some(new_id);
                            tab.rebuild_scene();
                            self.status_message = format!("已复制附属件「{new_name}」（已自动错位 300mm）");
                        }
                    }
                }
            }
            EngineCommand::UpdateAttachment {
                node_id,
                name,
                material,
                kind,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mat_density = lookup_gb150_material(&material, 12.0, 20.0).density_kg_m3;
                    if let Some(att) = tab.doc.find_attachment_mut(node_id) {
                        att.name = name.clone();
                        att.material = material;
                        att.density_kg_m3 = mat_density;
                        att.kind = kind;
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message = format!("已更新附属件「{name}」参数与三维定位");
                    }
                }
            }
            EngineCommand::UpdateAssemblyPoint {
                assembly_index,
                name,
                origin_mm,
                orientation,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    if let Some(ap) = tab.doc.assemblies.get_mut(assembly_index) {
                        ap.name = name.clone();
                        ap.origin_mm = origin_mm;
                        if ap.orientation != orientation {
                            ap.custom_frame = None;
                        }
                        ap.orientation = orientation;
                        tab.doc.dirty = true;
                    }
                    tab.rebuild_scene();
                    self.status_message = format!(
                        "已更新装配点「{name}」坐标 ({:.0}, {:.0}, {:.0})",
                        origin_mm[0], origin_mm[1], origin_mm[2]
                    );
                }
            }
            EngineCommand::DuplicateAssemblyPoint {
                assembly_index,
                offset_mm,
            } => {
                if let Some(tab) = self.current_mut()
                    && let Some(mut cloned_ap) = tab.doc.assemblies.get(assembly_index).cloned()
                {
                    tab.push_undo();
                    let idx = tab.doc.assemblies.len() + 1;
                    cloned_ap.id = tab.doc.alloc_id();
                    cloned_ap.name = format!("装配点{idx}(组合副本)");
                    cloned_ap.origin_mm[0] += offset_mm[0];
                    cloned_ap.origin_mm[1] += offset_mm[1];
                    cloned_ap.origin_mm[2] += offset_mm[2];
                    for mc in &mut cloned_ap.main_chain {
                        mc.id = tab.doc.alloc_id();
                        for att in &mut mc.attachments {
                            att.id = tab.doc.alloc_id();
                        }
                    }
                    let ap_name = cloned_ap.name.clone();
                    tab.doc.assemblies.push(cloned_ap);
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    let aabb = tab.scene.total_aabb;
                    tab.viewport.camera.fit_aabb(&aabb);
                    self.status_message = format!("已复制组合装配点「{ap_name}」并居中适配视口");
                }
            }
            EngineCommand::DeleteAssemblyPoint { assembly_index } => {
                if let Some(tab) = self.current_mut() {
                    if tab.doc.assemblies.len() <= 1 {
                        self.status_message = "至少保留 1 个装配点，无法删除".to_string();
                    } else if assembly_index < tab.doc.assemblies.len() {
                        tab.push_undo();
                        let removed = tab.doc.assemblies.remove(assembly_index);
                        tab.doc.dirty = true;
                        tab.selected_node = None;
                        tab.rebuild_scene();
                        self.status_message = format!("已删除装配点「{}」", removed.name);
                    }
                }
            }
            EngineCommand::BatchAttachNozzles {
                parent_main_id,
                nozzles,
            } => {
                if let Some(tab) = self.current_mut() {
                    if nozzles.is_empty() {
                        self.status_message = "批量管口列表为空，未添加管口".to_string();
                    } else if tab.doc.find_main(parent_main_id).is_some() {
                        tab.push_undo();
                        let palette = [
                            (46, 198, 92),
                            (228, 134, 52),
                            (68, 198, 214),
                            (172, 102, 224),
                            (218, 86, 86),
                            (168, 212, 42),
                        ];
                        let mut added_atts = Vec::with_capacity(nozzles.len());
                        for (i, nz) in nozzles.into_iter().enumerate() {
                            let id = tab.doc.alloc_id();
                            let (r, g, b) = palette[i % palette.len()];
                            let mat_density =
                                lookup_gb150_material(&nz.material, nz.wall_thickness_mm, 20.0)
                                    .density_kg_m3;
                            added_atts.push(Attachment {
                                id,
                                name: nz.name,
                                material: nz.material,
                                density_kg_m3: mat_density,
                                kind: AttachmentKind::Nozzle {
                                    dn_mm: nz.dn_mm,
                                    projection_mm: nz.projection_mm,
                                    wall_thickness_mm: nz.wall_thickness_mm,
                                    axial_offset_mm: nz.axial_offset_mm,
                                    angle_deg: nz.angle_deg,
                                    has_repad: nz.has_repad,
                                    pn_mpa: nz.pn_mpa,
                                    is_manhole: nz.is_manhole,
                                    flange_spec: nz.flange_spec,
                                },
                                visual: PartVisual::rgb(r, g, b),
                                mfg: MfgStatus::default(),
                            });
                        }
                        let count = added_atts.len();
                        if let Some(mc) = tab.doc.find_main_mut(parent_main_id) {
                            mc.attachments.extend(added_atts);
                        }
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message = format!("已一次性批量挂载 {count} 个工艺管口并完成干涉检查");
                    } else {
                        self.status_message = "请先选中一个主构件后再批量导入管口".to_string();
                    }
                }
            }
            EngineCommand::ApplyNozzleSchedule { rows } => {
                if let Some(tab) = self.current_mut() {
                    if rows.is_empty() {
                        self.status_message = "管口表为空，未执行回写".to_string();
                    } else {
                        // 先在克隆上试算：确认无拒绝/无未匹配且确有变更后，
                        // 才对真文档应用并推撤销栈。
                        // （push_undo 快照的是调用时的文档，若先改后推，撤销将退化为空操作）
                        let mut probe = tab.doc.clone();
                        let outcome =
                            nozzle_schedule::apply_nozzle_schedule(&mut probe, &rows);
                        if !outcome.rejected.is_empty() || !outcome.unmatched.is_empty() {
                            // 真文档未被触碰，不推撤销栈
                            self.status_message = outcome.summary();
                        } else if outcome.updated.is_empty() {
                            self.status_message =
                                "管口表回写完成：所有指定参数与模型一致，无变更".to_string();
                        } else {
                            tab.push_undo();
                            let applied =
                                nozzle_schedule::apply_nozzle_schedule(&mut tab.doc, &rows);
                            debug_assert_eq!(
                                applied.updated,
                                outcome.updated,
                                "试算与实盘结果必须一致"
                            );
                            tab.rebuild_scene();
                            self.status_message = applied.summary();
                        }
                    }
                }
            }
            EngineCommand::GenerateFromWizard { spec } => {
                let doc = build_wizard_document(&spec);
                let title = doc.title.clone();
                self.tabs.push(DocumentTab::from_document(doc));
                self.active_tab = self.tabs.len().saturating_sub(1);
                self.status_message = format!(
                    "向导式建模完成：已生成「{title}」（{}，DN{:.0}×L{:.0}）",
                    spec.equipment_type.label(),
                    spec.inner_diameter_mm,
                    spec.shell_length_mm
                );
            }
            EngineCommand::UpdateProjectMeta { meta } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let tag = meta.equipment_tag.clone();
                    tab.doc.meta = meta;
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    self.status_message = format!("已更新「{tag}」技术特性表并同步重算三态重量与划类");
                }
            }
            EngineCommand::UpdateMaterialPreset { preset } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let summary = format!(
                        "壳体 {} / 接管 {} / 锻件 {} / 支座 {}",
                        preset.shell_plate, preset.nozzle_pipe, preset.flange_forging, preset.support_steel
                    );
                    tab.doc.meta.material_preset = preset;
                    tab.doc.dirty = true;
                    self.status_message = format!("已更新设备主材预设（{summary}），后续新建元件将自动继承");
                }
            }
            EngineCommand::SetNodeCladAndDesignCond {
                node_id,
                clad,
                design_cond,
            } => {
                if let Some(tab) = self.current_mut() {
                    let target_id = if node_id == 0 {
                        tab.selected_node
                    } else {
                        Some(node_id)
                    };
                    if let Some(nid) = target_id {
                        tab.push_undo();
                        tab.doc.set_clad(nid, &clad);
                        tab.doc.set_design_cond(nid, &design_cond);
                        tab.rebuild_scene();
                        if clad.is_active() {
                            self.status_message = format!(
                                "已同步复(覆)层配置（{}+{} δc={:.1}mm）与构件设计条件",
                                clad.clad_material, clad.process_kind, clad.clad_thickness_mm
                            );
                        }
                    }
                }
            }
            EngineCommand::SetPlatformDetailSpec { node_id, spec } => {
                if let Some(tab) = self.current_mut() {
                    let target_id = if node_id == 0 {
                        tab.selected_node
                    } else {
                        Some(node_id)
                    };
                    if let Some(nid) = target_id {
                        tab.push_undo();
                        tab.doc.set_platform_spec(nid, &spec);
                        self.status_message = format!(
                            "已保存 HG/T 21543 平台细部（{}，{}）",
                            spec.platform_kind, spec.deck_type
                        );
                    }
                }
            }
            EngineCommand::BatchTransaction { label, commands } => {
                if commands.is_empty() {
                    return;
                }
                let saved = self.current_mut().map(|tab| {
                    let pre_doc = tab.doc.clone();
                    let saved_undo = std::mem::take(&mut tab.undo_stack);
                    (pre_doc, saved_undo)
                });
                let count = commands.len();
                for sub in commands {
                    self.dispatch(sub);
                }
                if let (Some(tab), Some((pre_doc, mut saved_undo))) = (self.current_mut(), saved) {
                    if saved_undo.len() >= 64 {
                        saved_undo.remove(0);
                    }
                    saved_undo.push(pre_doc);
                    tab.undo_stack = saved_undo;
                    tab.redo_stack.clear();
                }
                self.status_message = if label.trim().is_empty() {
                    format!("已原子执行 {count} 项批量操作（支持单次 Ctrl+Z 撤销）")
                } else {
                    format!("{label}（共 {count} 项，支持单次 Ctrl+Z 撤销）")
                };
            }
            EngineCommand::UpdateEnterpriseProfile { profile } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let co = profile.company_name.clone();
                    tab.doc.set_enterprise_profile(&profile);
                    self.status_message = format!("已更新企业数据与图纸/BOM 表头配置（{co}）");
                }
            }
            EngineCommand::InsertReusableComponent { item, parent_main_id } => {
                if let Some(tab) = self.current_mut() {
                    match item.payload {
                        pv_model::ReusableComponentPayload::Main {
                            name,
                            material,
                            density_kg_m3,
                            kind,
                            visual,
                            clad,
                            design_cond,
                        } => {
                            tab.push_undo();
                            let id = tab.doc.alloc_id();
                            if tab.doc.assemblies.is_empty() {
                                let ap_id = tab.doc.alloc_id();
                                tab.doc.assemblies.push(AssemblyPoint {
                                    id: ap_id,
                                    name: "装配点1".to_string(),
                                    origin_mm: [0.0; 3],
                                    orientation: Orientation::Vertical,
                                    custom_frame: None,
                                    main_chain: Vec::new(),
                                });
                            }
                            let density = if density_kg_m3 > 0.0 {
                                density_kg_m3
                            } else {
                                7850.0
                            };
                            // 优先插入当前选中节点所在的装配点，未选中则顺接至首个装配点
                            let target_ap_idx = tab
                                .selected_node
                                .and_then(|sel| {
                                    tab.doc.assemblies.iter().position(|ap| {
                                        ap.main_chain.iter().any(|m| {
                                            m.id == sel
                                                || m.attachments.iter().any(|a| a.id == sel)
                                        })
                                    })
                                })
                                .unwrap_or(0);
                            if let Some(ap) = tab.doc.assemblies.get_mut(target_ap_idx) {
                                ap.main_chain.push(MainComponent {
                                    id,
                                    name: name.clone(),
                                    material,
                                    density_kg_m3: density,
                                    kind,
                                    visual,
                                    mfg: MfgStatus::default(),
                                    attachments: Vec::new(),
                                });
                            }
                            if let Some(c) = clad {
                                tab.doc.set_clad(id, &c);
                            }
                            if let Some(dc) = design_cond {
                                tab.doc.set_design_cond(id, &dc);
                            }
                            tab.doc.dirty = true;
                            tab.selected_node = Some(id);
                            tab.rebuild_scene();
                            self.status_message = format!(
                                "已从企业复用库插入主构件「{name}」（编码 {}）",
                                item.code
                            );
                        }
                        pv_model::ReusableComponentPayload::Attachment {
                            name,
                            material,
                            density_kg_m3,
                            kind,
                            visual,
                            platform_spec,
                        } => {
                            let resolved_parent = parent_main_id
                                .filter(|pid| tab.doc.find_main(*pid).is_some())
                                .or_else(|| {
                                    tab.selected_node
                                        .filter(|sid| tab.doc.find_main(*sid).is_some())
                                })
                                .or_else(|| {
                                    tab.doc.assemblies.first().and_then(|a| {
                                        a.main_chain
                                            .iter()
                                            .find(|m| {
                                                matches!(
                                                    m.kind,
                                                    MainComponentKind::Cylinder { .. }
                                                )
                                            })
                                            .or_else(|| a.main_chain.first())
                                            .map(|m| m.id)
                                    })
                                });
                            if let Some(pid) = resolved_parent {
                                tab.push_undo();
                                let id = tab.doc.alloc_id();
                                let density = if density_kg_m3 > 0.0 {
                                    density_kg_m3
                                } else {
                                    7850.0
                                };
                                if let Some(mc) = tab.doc.find_main_mut(pid) {
                                    mc.attachments.push(Attachment {
                                        id,
                                        name: name.clone(),
                                        material,
                                        density_kg_m3: density,
                                        kind,
                                        visual,
                                        mfg: MfgStatus::default(),
                                    });
                                }
                                if let Some(ps) = platform_spec {
                                    tab.doc.set_platform_spec(id, &ps);
                                }
                                tab.doc.dirty = true;
                                tab.selected_node = Some(id);
                                tab.rebuild_scene();
                                self.status_message = format!(
                                    "已从企业复用库挂载附属件「{name}」（编码 {}）",
                                    item.code
                                );
                            } else {
                                self.status_message =
                                    "当前设备无可用主构件，请先添加筒体后再插入附属件".to_string();
                            }
                        }
                    }
                }
            }
            EngineCommand::ApplyMaterialToNode {
                node_id,
                material,
                density_kg_m3,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mut updated = None;
                    if let Some(mc) = tab.doc.find_main_mut(node_id) {
                        mc.material = material.clone();
                        mc.density_kg_m3 = density_kg_m3;
                        updated = Some(mc.name.clone());
                    } else if let Some(att) = tab.doc.find_attachment_mut(node_id) {
                        att.material = material.clone();
                        att.density_kg_m3 = density_kg_m3;
                        updated = Some(att.name.clone());
                    }
                    if let Some(name) = updated {
                        tab.doc.dirty = true;
                        tab.rebuild_scene();
                        self.status_message = format!("已将「{name}」材料更新为 {material}（ρ={density_kg_m3:.0}）");
                    }
                }
            }
            EngineCommand::ApplyMaterialToAllShells {
                material,
                density_kg_m3,
            } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    let mut count = 0_usize;
                    for ap in &mut tab.doc.assemblies {
                        for mc in &mut ap.main_chain {
                            if matches!(
                                mc.kind,
                                MainComponentKind::Cylinder { .. }
                                    | MainComponentKind::EllipticalHead { .. }
                                    | MainComponentKind::SphericalDishedHead { .. }
                                    | MainComponentKind::Cone { .. }
                                    | MainComponentKind::SphereShell { .. }
                                    | MainComponentKind::ExpansionJoint { .. }
                            ) {
                                mc.material = material.clone();
                                mc.density_kg_m3 = density_kg_m3;
                                count += 1;
                            }
                        }
                    }
                    tab.doc.dirty = true;
                    tab.rebuild_scene();
                    self.status_message = format!("已将全机 {count} 件主承压壳体统一换材为 {material}（ρ={density_kg_m3:.0}）");
                }
            }
            EngineCommand::LoadReferenceMesh { path, scale } => {
                let p = std::path::Path::new(&path);
                match pv_geom::load_reference_mesh_file(p) {
                    Ok(raw_mesh) => {
                        let tri_cnt = raw_mesh.indices.len() / 3;
                        let name = p
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("参考底模")
                            .to_string();
                        if let Some(tab) = self.current_mut() {
                            let had_valid_aabb = tab.scene.total_aabb.is_valid();
                            tab.reference_meshes.push(ReferenceMeshLayer {
                                name: name.clone(),
                                source_path: path.clone(),
                                raw_mesh,
                                scale,
                                offset_mm: [0.0, 0.0, 0.0],
                                visible: true,
                                alpha: 135,
                            });
                            tab.rebuild_scene();
                            if !had_valid_aabb {
                                let aabb = tab.scene.total_aabb;
                                tab.viewport.camera.fit_aabb(&aabb);
                            }
                            self.status_message = format!(
                                "已叠加只读参考底模「{name}」（{tri_cnt} 三角面，比例 {scale}×，不计入设备重量与 BOM）"
                            );
                        }
                    }
                    Err(err) => {
                        self.status_message = format!("加载参考底模失败：{err}");
                    }
                }
            }
            EngineCommand::ToggleReferenceMeshesVisible => {
                if let Some(tab) = self.current_mut() {
                    if tab.reference_meshes.is_empty() {
                        self.status_message = "当前文档未加载参考底模".to_string();
                    } else {
                        let next = !tab.reference_meshes.iter().any(|r| r.visible);
                        for r in &mut tab.reference_meshes {
                            r.visible = next;
                        }
                        tab.rebuild_scene();
                        self.status_message = if next {
                            format!("已显示 {} 个只读参考底模", tab.reference_meshes.len())
                        } else {
                            "已隐藏全部只读参考底模".to_string()
                        };
                    }
                }
            }
            EngineCommand::ClearReferenceMeshes => {
                if let Some(tab) = self.current_mut() {
                    let cnt = tab.reference_meshes.len();
                    tab.reference_meshes.clear();
                    tab.rebuild_scene();
                    self.status_message = format!("已清空 {cnt} 个只读参考底模");
                }
            }
            EngineCommand::Undo => {
                if let Some(tab) = self.current_mut()
                    && let Some(prev) = tab.undo_stack.pop()
                {
                    tab.redo_stack.push(tab.doc.clone());
                    tab.doc = prev;
                    tab.rebuild_scene();
                    self.status_message = "已撤销上一步操作".to_string();
                }
            }
            EngineCommand::Redo => {
                if let Some(tab) = self.current_mut()
                    && let Some(next) = tab.redo_stack.pop()
                {
                    tab.undo_stack.push(tab.doc.clone());
                    tab.doc = next;
                    tab.rebuild_scene();
                    self.status_message = "已重做操作".to_string();
                }
            }
        }
    }
}

/// 根据向导参数构建完整参数化设备文档（支持立/卧容器、塔器、固定管板/U形管换热器）
fn build_wizard_document(spec: &EquipmentWizardSpec) -> PvDocument {
    let di = spec.inner_diameter_mm.clamp(300.0, 12000.0);
    let len = spec.shell_length_mm.clamp(500.0, 40000.0);
    let thk = spec.shell_thickness_mm.clamp(4.0, 150.0);
    let wizard_density = lookup_gb150_material(&spec.material, thk, spec.design_temp_c).density_kg_m3;
    let support_density = lookup_gb150_material("Q235B", 12.0, 20.0).density_kg_m3;
    let tubesheet_density =
        lookup_gb150_material("16MnIII", (thk * 4.5).clamp(45.0, 120.0), 20.0).density_kg_m3;
    let orientation = match spec.equipment_type {
        WizardEquipmentType::VerticalVessel | WizardEquipmentType::Tower => Orientation::Vertical,
        WizardEquipmentType::HorizontalVessel
        | WizardEquipmentType::FixedHeatExchanger
        | WizardEquipmentType::UTubeHeatExchanger => Orientation::Horizontal,
    };
    let is_hx = matches!(
        spec.equipment_type,
        WizardEquipmentType::FixedHeatExchanger | WizardEquipmentType::UTubeHeatExchanger
    );

    let mut doc = PvDocument {
        schema_version: 1,
        title: format!("{}_{}.pvdoc", spec.equipment_tag, spec.equipment_type.label()),
        dirty: true,
        work_mode: WorkMode::Design,
        meta: ProjectMeta {
            equipment_tag: spec.equipment_tag.clone(),
            equipment_name: spec.equipment_name.clone(),
            equipment_type: spec.equipment_type.label().to_string(),
            design_code: if is_hx {
                "GB/T 150.1~150.4-2024 《压力容器》 / GB/T 151-2014 《热交换器》".to_string()
            } else {
                "GB/T 150.1~150.4-2024 《压力容器》".to_string()
            },
            design_pressure_a_mpa: spec.design_pressure_mpa,
            design_pressure_b_mpa: if is_hx { spec.design_pressure_mpa } else { 0.0 },
            design_temp_a_c: spec.design_temp_c,
            design_temp_b_c: if is_hx { spec.design_temp_c } else { 0.0 },
            ..ProjectMeta::default()
        },
        lining: LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: 100,
    };

    let ap_id = doc.alloc_id();
    let mut chain = Vec::new();

    if spec.equipment_type == WizardEquipmentType::Tower && spec.include_supports {
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "塔器裙座".to_string(),
            material: spec.material.clone(),
            density_kg_m3: wizard_density,
            kind: MainComponentKind::Skirt {
                top_diameter_mm: di,
                bottom_diameter_mm: di + 160.0,
                thickness_mm: (thk + 2.0).max(12.0),
                height_mm: 2400.0,
                overlap_bottom_head: true,
                base_ring_od_mm: di + 320.0,
                base_ring_thickness_mm: 24.0,
                anchor_bolt_count: 16,
                anchor_bolt_size: "M36".to_string(),
                anchor_bolt_circle_mm: di + 200.0,
                chair_spec: Default::default(),
            },
            visual: PartVisual::rgb(112, 134, 158),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
    }

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: if orientation == Orientation::Vertical {
            "下椭圆封头".to_string()
        } else {
            "左椭圆封头".to_string()
        },
        material: spec.material.clone(),
        density_kg_m3: wizard_density,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: di,
            thickness_mm: thk,
            blank_thickness_mm: thk + 2.0,
            min_formed_thickness_mm: thk * 0.85,
            straight_flange_mm: if di >= 2000.0 { 40.0 } else { 25.0 },
            flipped: true,
            standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
        },
        visual: PartVisual::rgb(78, 152, 218),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    if is_hx {
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "前管箱筒体".to_string(),
            material: spec.material.clone(),
            density_kg_m3: wizard_density,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: di,
                thickness_mm: thk,
                length_mm: (di * 0.55).clamp(400.0, 900.0),
            },
            visual: PartVisual::rgba(86, 178, 218, 190),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "主管板1".to_string(),
            material: "16MnIII".to_string(),
            density_kg_m3: tubesheet_density,
            kind: MainComponentKind::Tubesheet {
                outer_diameter_mm: di + 160.0,
                thickness_mm: (thk * 4.5).clamp(45.0, 120.0),
                tube_od_mm: 25.0,
                tube_pitch_mm: 32.0,
                hole_count: ((di / 42.0).powi(2) * 0.72).round().max(36.0) as u32,
            },
            visual: PartVisual::rgb(214, 58, 98),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
    }

    let mut shell_atts = Vec::new();
    if spec.include_supports {
        match spec.equipment_type {
            WizardEquipmentType::HorizontalVessel
            | WizardEquipmentType::FixedHeatExchanger
            | WizardEquipmentType::UTubeHeatExchanger => {
                let h_center = di * 0.65 + 220.0;
                for (lbl, pos) in [("鞍座1(固定)", len * 0.2), ("鞍座2(滑动)", len * 0.8)] {
                    shell_atts.push(Attachment {
                        id: doc.alloc_id(),
                        name: lbl.to_string(),
                        material: "Q235B".to_string(),
                        density_kg_m3: support_density,
                        kind: AttachmentKind::Saddle {
                            axial_offset_mm: pos,
                            center_height_mm: h_center,
                            wrap_angle_deg: 120.0,
                            width_mm: 240.0,
                            spec: Default::default(),
                        },
                        visual: PartVisual::rgb(138, 184, 52),
                        mfg: MfgStatus::default(),
                    });
                }
            }
            WizardEquipmentType::VerticalVessel => {
                shell_atts.push(Attachment {
                    id: doc.alloc_id(),
                    name: "耳座×4".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: support_density,
                    kind: AttachmentKind::SupportLug {
                        axial_offset_mm: len * 0.55,
                        count: 4,
                        start_angle_deg: 45.0,
                        slotted_hole: true,
                    },
                    visual: PartVisual::rgb(166, 186, 56),
                    mfg: MfgStatus::default(),
                });
            }
            WizardEquipmentType::Tower => {}
        }
    }

    if is_hx {
        let is_u = spec.equipment_type == WizardEquipmentType::UTubeHeatExchanger;
        shell_atts.push(Attachment {
            id: doc.alloc_id(),
            name: if is_u { "U形管束".to_string() } else { "固定管板管束".to_string() },
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: AttachmentKind::TubeBundle {
                bundle_kind: if is_u {
                    TubeBundleKind::UTube
                } else {
                    TubeBundleKind::FixedTubesheet
                },
                layout_pattern: TubeLayoutPattern::Triangular30,
                tube_od_mm: 25.0,
                tube_wall_thickness_mm: 2.0,
                pitch_mm: 34.0,
                length_mm: if is_u { len * 0.86 } else { len },
                outer_limit_dia_mm: (di - 80.0).max(200.0),
                baffle_count: ((len / 550.0).round() as u32).clamp(3, 18),
                baffle_cut_ratio: 0.25,
                tie_rod_count: 6,
                tie_rod_dia_mm: 12.0,
                pass_partition_lanes: if is_u { 1 } else { 0 },
                u_bend_min_radius_mm: if is_u { 50.0 } else { 0.0 },
                axial_start_mm: 0.0,
                center_exclude_dia_mm: 0.0,
                disabled_tube_indices: Vec::new(),
                tie_rod_tube_indices: Vec::new(),
            },
            visual: PartVisual::rgb(208, 148, 86),
            mfg: MfgStatus::default(),
        });
    }

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: "主壳体筒体".to_string(),
        material: spec.material.clone(),
        density_kg_m3: wizard_density,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: di,
            thickness_mm: thk,
            length_mm: len,
        },
        visual: if is_hx {
            PartVisual::rgba(222, 84, 152, 118)
        } else {
            PartVisual::rgba(82, 178, 224, 215)
        },
        mfg: MfgStatus::default(),
        attachments: shell_atts,
    });

    if spec.equipment_type == WizardEquipmentType::FixedHeatExchanger {
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "主管板2".to_string(),
            material: "16MnIII".to_string(),
            density_kg_m3: tubesheet_density,
            kind: MainComponentKind::Tubesheet {
                outer_diameter_mm: di + 160.0,
                thickness_mm: (thk * 4.5).clamp(45.0, 120.0),
                tube_od_mm: 25.0,
                tube_pitch_mm: 32.0,
                hole_count: ((di / 42.0).powi(2) * 0.72).round().max(36.0) as u32,
            },
            visual: PartVisual::rgb(44, 188, 128),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
        chain.push(MainComponent {
            id: doc.alloc_id(),
            name: "后管箱筒体".to_string(),
            material: spec.material.clone(),
            density_kg_m3: wizard_density,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: di,
                thickness_mm: thk,
                length_mm: (di * 0.55).clamp(400.0, 900.0),
            },
            visual: PartVisual::rgba(142, 196, 86, 185),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        });
    }

    chain.push(MainComponent {
        id: doc.alloc_id(),
        name: if orientation == Orientation::Vertical {
            "上椭圆封头".to_string()
        } else {
            "右椭圆封头".to_string()
        },
        material: spec.material.clone(),
        density_kg_m3: wizard_density,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: di,
            thickness_mm: thk,
            blank_thickness_mm: thk + 2.0,
            min_formed_thickness_mm: thk * 0.85,
            straight_flange_mm: if di >= 2000.0 { 40.0 } else { 25.0 },
            flipped: false,
            standard: "GB/T 25198-2023 《压力容器封头》".to_string(),
        },
        visual: PartVisual::rgb(78, 152, 218),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    });

    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation,
        custom_frame: None,
        main_chain: chain,
    });
    doc
}

fn bundle_html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn render_delivery_bundle_index_html(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tsg: &Tsg21ClassificationResult,
    strength: &StrengthCalcReport,
    quote: &QuoteReport,
    capp: &CappProcessCard,
    entries: &[(&'static str, &'static str, String, usize, bool)],
) -> String {
    use std::fmt::Write as _;
    let company = if doc.meta.company_name.trim().is_empty() {
        "PVStudio"
    } else {
        doc.meta.company_name.trim()
    };
    let total_cny = quote.columns.col14_display_cents();
    let quote_note = if quote.missing_tbd_fields.is_empty() {
        format!("¥{total_cny:.2}")
    } else {
        format!("¥{total_cny:.2}（含 {} 项待录单价 TBD）", quote.missing_tbd_fields.len())
    };
    let unchecked_n = strength.unchecked_components.len();
    let strength_badge = if !strength.all_passed {
        if unchecked_n > 0 {
            format!(
                "<span class=\"badge fail\">存在不合格项，另有 {unchecked_n} 个未校核</span>"
            )
        } else {
            "<span class=\"badge fail\">存在不合格项</span>".to_string()
        }
    } else if unchecked_n == 0 {
        "<span class=\"badge ok\">全部合格</span>".to_string()
    } else if strength.components.is_empty() {
        format!(
            "<span class=\"badge warn\">无已校核受压主件，{unchecked_n} 个受压元件未校核</span>"
        )
    } else {
        format!(
            "<span class=\"badge warn\">已校核项合格，{unchecked_n} 个受压元件未校核</span>"
        )
    };

    let mut out = String::with_capacity(6144);
    let _ = writeln!(
        out,
        "<!DOCTYPE html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"UTF-8\">\n<title>{} 全套工程与商务交付包</title>\n<style>",
        bundle_html_escape(&doc.meta.equipment_tag)
    );
    out.push_str(
        "body{font-family:'PingFang SC','Microsoft YaHei',sans-serif;background:#f3f6fb;color:#1a2533;margin:0;padding:24px;}\n\
         .wrap{max-width:1080px;margin:0 auto;}\n\
         .hero{background:linear-gradient(135deg,#164680,#2166b8);color:#fff;border-radius:10px;padding:20px 24px;box-shadow:0 4px 16px rgba(20,56,104,.16);margin-bottom:18px;}\n\
         .hero .co{font-size:13px;opacity:.9;margin-bottom:4px;}\n\
         .hero h1{margin:0 0 8px 0;font-size:22px;letter-spacing:.5px;}\n\
         .hero .meta{font-size:13px;opacity:.95;display:flex;flex-wrap:wrap;gap:14px;}\n\
         .kpi-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:12px;margin-bottom:18px;}\n\
         .kpi{background:#fff;border:1px solid #d7e2f0;border-radius:8px;padding:12px 14px;}\n\
         .kpi .lbl{font-size:12px;color:#5a6b80;margin-bottom:4px;}\n\
         .kpi .val{font-size:16px;font-weight:700;color:#143866;}\n\
         .badge{display:inline-block;padding:2px 8px;border-radius:10px;font-size:12px;font-weight:700;}\n\
         .badge.ok{background:#e3f6ea;color:#117a3c;}\n\
         .badge.fail{background:#fdeaea;color:#b82525;}\n\
         .badge.warn{background:#fef7e0;color:#8a5300;}\n\
         .cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(310px,1fr));gap:12px;}\n\
         .card{background:#fff;border:1px solid #d5e0ee;border-radius:8px;padding:14px 16px;display:flex;flex-direction:column;justify-content:space-between;}\n\
         .card h3{margin:0 0 6px 0;font-size:15px;color:#153b6e;}\n\
         .card p{margin:0 0 12px 0;font-size:12.5px;color:#4a5c72;line-height:1.5;}\n\
         .card .foot{display:flex;justify-content:space-between;align-items:center;font-size:12px;color:#6c7d91;}\n\
         .btn{display:inline-block;background:#1e62b5;color:#fff;text-decoration:none;padding:5px 12px;border-radius:5px;font-weight:600;font-size:12px;}\n\
         .btn:hover{background:#164d91;}\n\
         .btn.sec{background:#eef4fc;color:#1a4f94;border:1px solid #c3d6ef;}\n\
         .footer{margin-top:18px;font-size:12px;color:#6c7d91;text-align:center;}\n",
    );
    out.push_str("</style>\n</head>\n<body>\n<div class=\"wrap\">\n");
    let _ = writeln!(
        out,
        "<div class=\"hero\">\n  <div class=\"co\">{}</div>\n  <h1>{}（{}）— 全套工程与商务交付包</h1>\n  <div class=\"meta\"><span>设计规范：{}</span><span>划类：{}</span><span>介质：{}</span></div>\n</div>",
        bundle_html_escape(company),
        bundle_html_escape(&doc.meta.equipment_tag),
        bundle_html_escape(&doc.meta.equipment_name),
        bundle_html_escape(&doc.meta.design_code),
        bundle_html_escape(&tsg.category_name),
        bundle_html_escape(&doc.meta.medium),
    );
    let _ = writeln!(
        out,
        "<div class=\"kpi-grid\">\n  <div class=\"kpi\"><div class=\"lbl\">GB/T 150 强度校核结论</div><div class=\"val\">{}</div></div>\n  <div class=\"kpi\"><div class=\"lbl\">设备净重 / 操作重 / 试压重</div><div class=\"val\">{:.0} / {:.0} / {:.0} kg</div></div>\n  <div class=\"kpi\"><div class=\"lbl\">焊缝总长 / CAPP 工序</div><div class=\"val\">{:.2} m / {} 道</div></div>\n  <div class=\"kpi\"><div class=\"lbl\">14 列含税报价汇总</div><div class=\"val\">{}</div></div>\n</div>\n<div class=\"cards\">",
        strength_badge,
        scene.summary.dry_weight_kg,
        scene.summary.operating_weight_kg,
        scene.summary.hydro_test_weight_kg,
        capp.total_weld_length_m,
        capp.steps.len(),
        bundle_html_escape(&quote_note),
    );
    for (title, desc, filename, byte_len, is_html) in entries {
        let kb = (*byte_len as f64) / 1024.0;
        let (btn_cls, btn_txt, target) = if *is_html {
            ("btn", "打开预览 / 打印 PDF", " target=\"_blank\"")
        } else {
            ("btn sec", "打开 / 下载文件", "")
        };
        let _ = writeln!(
            out,
            "<div class=\"card\">\n  <div><h3>{}</h3><p>{}</p></div>\n  <div class=\"foot\"><span>{} ({:.1} KB)</span><a class=\"{}\" href=\"./{}\"{}>{}</a></div>\n</div>",
            bundle_html_escape(title),
            bundle_html_escape(desc),
            bundle_html_escape(filename),
            kb,
            btn_cls,
            bundle_html_escape(filename),
            target,
            btn_txt,
        );
    }
    out.push_str(&format!(
        "</div>\n<div class=\"footer\">由 PVStudio v{} 压力容器三维参数化与数字化交付平台离线生成 · 全部打印版 HTML 支持浏览器 Cmd+P / Ctrl+P 另存为 PDF</div>\n</div>\n</body>\n</html>\n",
        env!("CARGO_PKG_VERSION")
    ));
    out
}

/// 生成防重名的递增节点名称（例如：`筒体1` → `筒体2`，`N1` → `N2`，`鞍座` → `鞍座2`）
fn next_unique_node_name(doc: &PvDocument, current: &str) -> String {
    let mut existing = std::collections::HashSet::new();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            existing.insert(mc.name.as_str());
            for att in &mc.attachments {
                existing.insert(att.name.as_str());
            }
        }
    }
    let trimmed = current.trim();
    let prefix = trimmed.trim_end_matches(|c: char| c.is_ascii_digit());
    if !prefix.is_empty() && !prefix.contains('×') {
        let start_idx: u32 = trimmed[prefix.len()..].parse::<u32>().unwrap_or(1) + 1;
        let mut idx = start_idx;
        loop {
            let cand = format!("{prefix}{idx}");
            if !existing.contains(cand.as_str()) {
                return cand;
            }
            idx += 1;
        }
    }
    let mut idx = 2_u32;
    loop {
        let cand = format!("{trimmed}#{idx}");
        if !existing.contains(cand.as_str()) {
            return cand;
        }
        idx += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_delivery_bundle_creates_complete_archive() -> Result<(), String> {
        let engine = PvEngine::new();
        let tab = engine.current().ok_or("expected default tab")?;
        let dir = std::env::temp_dir().join("pvstudio_delivery_bundle_test");
        let dir_str = dir.to_string_lossy().to_string();
        let _ = std::fs::remove_dir_all(&dir);

        let summary = tab.export_delivery_bundle(
            &dir_str,
            &DxfExportOptions::default(),
            &StepExportOptions::default(),
            MediumHazardGroup::Group2General,
            false,
        )?;
        assert_eq!(summary.exported_files.len(), 10);
        assert!(summary.total_bytes > 5000);
        let index_content = std::fs::read_to_string(&summary.index_html_path)
            .map_err(|e| format!("read index.html failed: {e}"))?;
        assert!(index_content.contains("_GB150强度计算书_打印版.html"));
        assert!(index_content.contains("_14列报价单_打印版.html"));
        assert!(index_content.contains("_BOM明细表_打印版.html"));
        assert!(index_content.contains("_CAPP工艺过程卡_打印版.html"));
        assert!(index_content.contains("_施工图.dxf"));
        assert!(index_content.contains("_制造图.dxf"));
        assert!(index_content.contains("_三维装配.stp"));
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn insert_move_duplicate_assembly_batch_nozzles_and_wizard_work() -> Result<(), &'static str> {
        let mut engine = PvEngine::new();
        engine.dispatch(EngineCommand::GenerateFromWizard {
            spec: EquipmentWizardSpec::default(),
        });
        let tab = engine.current().ok_or("wizard should open a tab")?;
        assert_eq!(tab.doc.assemblies[0].main_chain.len(), 3);
        let cyl_id = tab.doc.assemblies[0].main_chain[1].id;

        engine.dispatch(EngineCommand::InsertMainComponent {
            assembly_index: 0,
            insert_index: 1,
            name: "插入锥壳".to_string(),
            material: "Q345R".to_string(),
            kind: MainComponentKind::Cone {
                d1_mm: 1600.0,
                d2_mm: 1600.0,
                thickness_mm: 14.0,
                length_mm: 500.0,
            },
            visual: PartVisual::rgb(180, 120, 210),
        });
        assert_eq!(engine.current().map(|t| t.doc.assemblies[0].main_chain.len()), Some(4));
        assert_eq!(
            engine.current().map(|t| t.doc.assemblies[0].main_chain[1].name.as_str()),
            Some("插入锥壳")
        );

        engine.dispatch(EngineCommand::BatchAttachNozzles {
            parent_main_id: cyl_id,
            nozzles: vec![
                BatchNozzleSpec {
                    name: "N1".to_string(),
                    dn_mm: 150.0,
                    projection_mm: 1100.0,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 800.0,
                    angle_deg: 0.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    material: "Q345R".to_string(),
                    flange_spec: Default::default(),
                },
                BatchNozzleSpec {
                    name: "N2".to_string(),
                    dn_mm: 100.0,
                    projection_mm: 1050.0,
                    wall_thickness_mm: 6.0,
                    axial_offset_mm: 2400.0,
                    angle_deg: 180.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    material: "20#".to_string(),
                    flange_spec: Default::default(),
                },
            ],
        });
        let att_cnt = engine
            .current()
            .and_then(|t| t.doc.find_main(cyl_id))
            .map(|m| m.attachments.len());
        assert_eq!(att_cnt, Some(4));

        engine.dispatch(EngineCommand::DuplicateAssemblyPoint {
            assembly_index: 0,
            offset_mm: [0.0, 0.0, 2600.0],
        });
        assert_eq!(engine.current().map(|t| t.doc.assemblies.len()), Some(2));
        Ok(())
    }

    #[test]
    fn parse_nozzle_csv_preserves_empty_columns_and_prefixes() {
        let csv = "位号,公称直径,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料\n\
                   N1,DN 150,220,8,600,90,,PN 2.5,S30408\n\
                   M1,dn450,,12,1200,180,0,1.6,\n";
        let rows = parse_nozzle_csv_text(csv, "20#", 180.0);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].name, "N1");
        assert!((rows[0].dn_mm - 150.0).abs() < 1e-6);
        assert!(!rows[0].has_repad);
        assert!((rows[0].pn_mpa - 2.5).abs() < 1e-6);
        assert_eq!(rows[0].material, "S30408");
        assert_eq!(rows[1].name, "M1");
        assert!((rows[1].projection_mm - 180.0).abs() < 1e-6);
        assert!(rows[1].is_manhole);
        assert!(rows[1].has_repad);
        assert_eq!(rows[1].material, "20#");
    }

    /// SEC-21 端到端：经 EngineCommand 回写管口表，验证
    /// ① 模型被真正驱动；② 撤销/重做语义正确（push_undo 快照时序无错）；
    /// ③ 被拒绝的批次不得推入撤销栈、不得改动模型。
    #[test]
    fn sec21_apply_nozzle_schedule_via_engine_command_and_undo() -> Result<(), &'static str> {
        use crate::nozzle_schedule::{NozzleScheduleRow, extract_nozzle_schedule};

        let mut engine = PvEngine::default();
        engine.dispatch(EngineCommand::GenerateFromWizard {
            spec: EquipmentWizardSpec::default(),
        });

        // 向导默认设备可能无管口，先确保至少挂载一个
        let has_nozzle = engine
            .current()
            .map(|t| !extract_nozzle_schedule(&t.doc).is_empty())
            .unwrap_or(false);
        if !has_nozzle {
            let cyl_id = {
                let tab = engine.current().ok_or("tab")?;
                tab.doc.assemblies[0]
                    .main_chain
                    .iter()
                    .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
                    .map(|m| m.id)
                    .ok_or("no cylinder in wizard doc")?
            };
            engine.dispatch(EngineCommand::BatchAttachNozzles {
                parent_main_id: cyl_id,
                nozzles: vec![BatchNozzleSpec {
                    name: "N1".to_string(),
                    dn_mm: 150.0,
                    projection_mm: 1100.0,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 800.0,
                    angle_deg: 0.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    material: "Q345R".to_string(),
                    flange_spec: Default::default(),
                }],
            });
        }

        let snapshot =
            |engine: &PvEngine| -> Result<Vec<NozzleScheduleRow>, &'static str> {
                let tab = engine.current().ok_or("no active tab")?;
                Ok(extract_nozzle_schedule(&tab.doc))
            };

        let tag = snapshot(&engine)?
            .first()
            .and_then(|r| r.tag.clone())
            .ok_or("no nozzle tag")?;
        let angle_of = |engine: &PvEngine| -> Result<f64, &'static str> {
            snapshot(engine)?
                .into_iter()
                .find(|r| r.tag.as_deref() == Some(tag.as_str()))
                .and_then(|r| r.angle_deg)
                .ok_or("tag not found")
        };

        let angle_before = angle_of(&engine)?;

        // ① 回写：方位角改 137°、DN 改 321
        let mut rows = snapshot(&engine)?;
        for r in &mut rows {
            if r.tag.as_deref() == Some(tag.as_str()) {
                r.angle_deg = Some(137.0);
                r.dn_mm = Some(321.0);
            }
        }
        engine.dispatch(EngineCommand::ApplyNozzleSchedule { rows });

        assert!((angle_of(&engine)? - 137.0).abs() < 1e-6, "方位角应被驱动为 137°");
        let dn_after = snapshot(&engine)?
            .into_iter()
            .find(|r| r.tag.as_deref() == Some(tag.as_str()))
            .and_then(|r| r.dn_mm)
            .ok_or("no dn")?;
        assert!((dn_after - 321.0).abs() < 1e-6, "DN 应被驱动为 321");

        // ② 撤销必须回到回写前状态（验证 push_undo 快照时序正确）
        engine.dispatch(EngineCommand::Undo);
        assert!(
            (angle_of(&engine)? - angle_before).abs() < 1e-6,
            "撤销后应回到 {angle_before}°"
        );

        // ③ 重做应再次回到 137°
        engine.dispatch(EngineCommand::Redo);
        assert!((angle_of(&engine)? - 137.0).abs() < 1e-6, "重做后应回到 137°");

        // ④ 非法批次：整体拒绝、不入撤销栈、模型不变
        let undo_depth_before = engine.current().map(|t| t.undo_stack.len()).unwrap_or(0);
        let mut bad = snapshot(&engine)?;
        bad[0].dn_mm = Some(-1.0);
        engine.dispatch(EngineCommand::ApplyNozzleSchedule { rows: bad });
        let undo_depth_after = engine.current().map(|t| t.undo_stack.len()).unwrap_or(0);
        assert_eq!(undo_depth_before, undo_depth_after, "被拒批次不得推入撤销栈");
        assert!((angle_of(&engine)? - 137.0).abs() < 1e-6, "拒绝后模型应不变");
        Ok(())
    }

    /// SEC-27 端到端：导出 SW6 中转文件 → 以同值构造计算书回读 → 核对单必须全对齐。
    ///
    /// 这是"CAD 技术特性表与 SW6 计算书零笔误对齐"的闭环验证：
    /// 中转文件能无损往返，且六大参数的比对口径与自研报告一致。
    #[test]
    fn sec27_sw6_bridge_end_to_end_alignment() -> Result<(), &'static str> {
        use pv_calc::sw6_bridge::{
            SW6_CALC_RESULT_SCHEMA, Sw6CalcResult, Sw6ComponentResult, build_cross_check_sheet,
            export_sw6_transfer, mirror_as_sw6,
        };

        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let report = StrengthReportEngine::evaluate(
            &doc,
            MediumHazardGroup::Group2General,
            false,
        );
        assert!(!report.components.is_empty(), "V1101 应有受压构件");

        // ① 导出中转文件并 JSON 往返（证明 schema 自洽、可入库）
        let transfer = export_sw6_transfer(&doc, &report);
        let json = transfer.to_json().map_err(|_| "序列化失败")?;
        let back = pv_calc::sw6_bridge::Sw6TransferDocument::from_json(&json)
            .map_err(|_| "往返解析失败")?;
        assert_eq!(transfer, back, "中转文件 JSON 往返必须无损");
        assert!(
            json.contains("\"schema\""),
            "中转文件应显式携带 schema 版本"
        );

        // ② 以同值构造 SW6 计算书（模拟 SW6 输出与 CAD 完全一致）
        let hydro = report.pressure_test.hydraulic_bottom_mpa;
        let sw6 = Sw6CalcResult {
            schema: SW6_CALC_RESULT_SCHEMA.to_string(),
            equipment_tag: report.equipment_tag.clone(),
            sw6_version: "SW6-2011".to_string(),
            components: report
                .components
                .iter()
                .map(|c| mirror_as_sw6(c, hydro))
                .collect(),
        };

        // ③ 核对单必须全对齐
        let sheet = build_cross_check_sheet(&report, &sw6);
        assert!(sheet.all_aligned, "同值应对齐：{}", sheet.to_text());
        assert_eq!(sheet.rows.len(), report.components.len() * 6);

        // ④ 注入一处转录笔误必须被捕获
        let mut tampered = sw6.clone();
        tampered.components[0].mawp_mpa += 0.05;
        let bad_sheet = build_cross_check_sheet(&report, &tampered);
        assert!(!bad_sheet.all_aligned, "0.05MPa 笔误必须被捕获");
        assert!(
            bad_sheet
                .rows
                .iter()
                .any(|r| r.field == "mawp_mpa" && !r.aligned),
            "不一致行应定位到 mawp_mpa 字段"
        );

        // ⑤ 经 EngineCommand 分发不应 panic，且状态栏给出结论
        let mut engine = PvEngine::default();
        engine.dispatch(EngineCommand::CrossCheckSw6 {
            sw6_json_path: "output/__nonexistent__.json".to_string(),
        });
        assert!(
            engine.status_message.contains("失败") || engine.status_message.contains("读取"),
            "文件不存在时应给出可读错误，实际：{}",
            engine.status_message
        );
        let _ = Sw6ComponentResult {
            name: "x".to_string(),
            calculated_thickness_mm: 0.0,
            design_thickness_mm: 0.0,
            effective_thickness_mm: 0.0,
            nominal_thickness_mm: 0.0,
            mawp_mpa: 0.0,
            hydro_test_mpa: 0.0,
        };
        Ok(())
    }

    #[test]
    fn batch_transaction_and_undo_token_collapse_into_single_undo_step() -> Result<(), &'static str> {
        let mut engine = PvEngine::new();
        let tab = engine.current().ok_or("no active tab")?;
        let main_ids: Vec<(NodeId, String, MainComponentKind, String)> = tab.doc.assemblies[0]
            .main_chain
            .iter()
            .take(3)
            .map(|m| (m.id, m.name.clone(), m.kind.clone(), m.material.clone()))
            .collect();
        assert!(main_ids.len() >= 2, "默认模板应至少有 2 个主构件");
        let undo_before = tab.undo_stack.len();

        // 1. BatchTransaction 合并多条更新为单次撤销
        let cmds: Vec<EngineCommand> = main_ids
            .iter()
            .map(|(id, name, kind, _)| EngineCommand::UpdateMainComponent {
                node_id: *id,
                name: name.clone(),
                material: "S31603".to_string(),
                kind: kind.clone(),
            })
            .collect();
        engine.dispatch(EngineCommand::BatchTransaction {
            label: "测试批量换材".to_string(),
            commands: cmds,
        });
        let tab_after = engine.current().ok_or("no tab")?;
        assert_eq!(tab_after.undo_stack.len(), undo_before + 1, "批量事务应只增加 1 步撤销");
        for (id, _, _, _) in &main_ids {
            assert_eq!(
                tab_after.doc.find_main(*id).map(|m| m.material.as_str()),
                Some("S31603")
            );
        }

        // 单次 Undo 全部还原
        engine.dispatch(EngineCommand::Undo);
        let tab_undone = engine.current().ok_or("no tab")?;
        for (id, _, _, orig_mat) in &main_ids {
            assert_eq!(
                tab_undone.doc.find_main(*id).map(|m| m.material.as_str()),
                Some(orig_mat.as_str())
            );
        }

        // 2. begin_undo_transaction / commit_undo_transaction 在 mutated=false 时不污染撤销栈
        let depth_pre = tab_undone.undo_stack.len();
        if let Some(tok) = engine.begin_undo_transaction() {
            engine.commit_undo_transaction(tok, false);
        }
        assert_eq!(
            engine.current().map(|t| t.undo_stack.len()),
            Some(depth_pre),
            "无变更事务不得新增撤销栈条目"
        );

        // 3. SetWorkMode 不得覆写用户的管口标牌偏好
        if let Some(t) = engine.current_mut() {
            t.viewport.nozzle_label_pill = false;
        }
        engine.dispatch(EngineCommand::SetWorkMode {
            mode: WorkMode::Workshop,
        });
        assert_eq!(
            engine.current().map(|t| t.viewport.nozzle_label_pill),
            Some(false),
            "切换车间模式应保留用户管口标牌设置"
        );
        Ok(())
    }

    #[test]
    fn update_attachment_and_wizard_sync_material_density() -> Result<(), &'static str> {
        let mut engine = PvEngine::new();
        let spec = EquipmentWizardSpec {
            material: "S30408".to_string(),
            ..Default::default()
        };
        engine.dispatch(EngineCommand::GenerateFromWizard { spec });

        let tab = engine.current().ok_or("wizard tab")?;
        let chain = &tab.doc.assemblies[0].main_chain;
        let s304_rho = lookup_gb150_material("S30408", 14.0, 120.0).density_kg_m3;
        let q235_rho = lookup_gb150_material("Q235B", 12.0, 20.0).density_kg_m3;
        // 左/右双封头与主筒体均应按 S30408 密度赋值，Q235B 鞍座保持碳钢密度
        for mc in chain {
            assert!(
                (mc.density_kg_m3 - s304_rho).abs() < 1e-6,
                "主构件 {} 密度应与 S30408 一致，实际 {}",
                mc.name,
                mc.density_kg_m3
            );
        }
        let saddle = chain[1]
            .attachments
            .first()
            .ok_or("expected wizard saddle")?;
        assert!(
            (saddle.density_kg_m3 - q235_rho).abs() < 1e-6,
            "Q235B 鞍座应保持碳钢密度"
        );
        let saddle_id = saddle.id;
        let saddle_name = saddle.name.clone();
        let saddle_kind = saddle.kind.clone();
        let dry_before = tab.scene.summary.dry_weight_kg;

        // UpdateAttachment 将鞍座换为 S31603 不锈钢后，密度与整机净重必须同步更新
        let s316_rho = lookup_gb150_material("S31603", 12.0, 20.0).density_kg_m3;
        engine.dispatch(EngineCommand::UpdateAttachment {
            node_id: saddle_id,
            name: saddle_name,
            material: "S31603".to_string(),
            kind: saddle_kind,
        });
        let tab_after = engine.current().ok_or("tab after update")?;
        let updated = tab_after
            .doc
            .find_attachment(saddle_id)
            .ok_or("saddle not found")?;
        assert!(
            (updated.density_kg_m3 - s316_rho).abs() < 1e-6,
            "UpdateAttachment 应同步更新附属件密度"
        );
        assert!(
            tab_after.scene.summary.dry_weight_kg > dry_before,
            "换为高密度 S31603 后整机净重应同步升高"
        );
        Ok(())
    }
}