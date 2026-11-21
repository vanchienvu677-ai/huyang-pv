//! L4 中央引擎与统一命令注册表（Everything is a Command）
//!
//! 所有来自 GUI Ribbon、三段式弹窗、左侧树右键、命令面板 (`S`) 及未来 CLI/MCP/Server 的操作
//! 均通过 `EngineCommand` 进入单一事务通道，自动获得无限步 Undo/Redo、检查点与日志审计。

#![allow(clippy::collapsible_if)]

use pv_calc::{
    DocumentValidator, LadderPlatformPlanner, LiquidLevelResult, MediumHazardGroup, MediumPhase,
    PressureTestEngine, PressureTestResult, SiloDesignInput, SiloEngine, SphericalTankEngine,
    SphericalTankInput, StorageTankDesignInput, StorageTankEngine, TowerPlatformBatchConfig,
    Tsg21ClassificationResult, Tsg21Classifier, ValidationIssue, WoundTubeEngine, WoundTubeInput,
    build_document_lining_card, document_max_level_mm, evaluate_document_lining_area,
    liquid_level_for_document,
};
pub use pv_export::{
    DxfExportOptions, FeaExportOptions, PdmsExportOptions, StepExportMode, StepExportOptions,
};
use pv_export::{
    ExportBomRow, ExportBomTable, ExportTechSummary, export_dxf_r12, export_fea_inp_to_file,
    export_pdms_macro_to_file, export_step_ap214,
};
use pv_fab_quote::{
    CappEngine, FabQuoteError, PricingProfile, QuoteEngine, QuoteReport, WeldConsumableEngine,
};
use pv_storage::{load_pvdoc, save_pvdoc};
use pv_kernel::{EvaluatedScene, evaluate_document};
use pv_lining::{LiningFabricationCard, VesselLiningAreaSummary};
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, LiningSpec, MainComponent, MainComponentKind,
    MfgStage, MfgStatus, NamedCheckpoint, NodeId, Orientation, PartVisual, PvDocument, ReviewNote,
    WorkMode, presets,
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
}

/// 统一引擎动作（序列化兼容，为 CLI/MCP/Server 预留直通通道）
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub enum EngineCommand {
    /// 新建空白文档
    NewEmptyDocument,
    /// 加载预置设备文档
    OpenPreset {
        /// 模板键：`3e128` / `v1101` / `sphere`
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
    /// 将当前文档原子保存为 `.pvdoc` 文件
    SaveDocument {
        /// 目标保存路径
        path: String,
    },
    /// 从磁盘加载 `.pvdoc` 文档并作为新标签页打开
    LoadDocument {
        /// 源 `.pvdoc` 文件路径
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
    /// 导出 AVEVA PDMS / E3D 设备与管口配管提资宏脚本（`.mac`）
    ExportPdmsMacro {
        /// 目标输出文件路径（如 `output/3E-128.mac`）
        path: String,
        /// PDMS 导出配置
        options: PdmsExportOptions,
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
    /// 撤销
    Undo,
    /// 重做
    Redo,
}

/// 单个打开的文档会话（文档 + 缓存 3D 场景 + 报价缓存 + 视口状态 + 独立 Undo/Redo 栈）
#[derive(Debug, Clone)]
pub struct DocumentTab {
    /// 核心设备文档
    pub doc: PvDocument,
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
    /// 撤销栈
    undo_stack: Vec<PvDocument>,
    /// 重做栈
    redo_stack: Vec<PvDocument>,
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
            scene,
            viewport,
            selected_node: first_node,
            pricing_profile: PricingProfile::default(),
            quote_cache: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    /// 重新求值几何与重量统计（同时令旧报价缓存失效）
    pub fn rebuild_scene(&mut self) {
        self.scene = Arc::new(evaluate_document(&self.doc));
        self.quote_cache = None;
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
    /// 新建未命名文档自增计数
    untitled_counter: usize,
}

impl Default for PvEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl PvEngine {
    /// 初始化引擎并预加载 3 套高惠/湖阳经典演示文档（对应多文档标签）
    #[must_use]
    pub fn new() -> Self {
        let tabs = vec![
            DocumentTab::from_document(presets::preset_3e_128_kettle_exchanger()),
            DocumentTab::from_document(presets::preset_v1101_vertical_ptfe_tank()),
            DocumentTab::from_document(presets::preset_spherical_tank()),
        ];
        Self {
            tabs,
            active_tab: 0,
            copied_visual: None,
            status_message:
                "就绪：左键旋转 | 右键缩放 | 中键/Shift+左键平移 | 滚轮缩放 | 按 S 呼出命令面板"
                    .to_string(),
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
            },
            RegisteredCommand {
                id: "model.add_cylinder",
                title: "添加主构件：筒体",
                category: "主构件",
                shortcut: "",
                description: "打开三段式筒体参数弹窗并顺接至当前装配点",
            },
            RegisteredCommand {
                id: "model.add_elliptical_head",
                title: "添加主构件：椭圆封头 (GB/T 25198)",
                category: "主构件",
                shortcut: "",
                description: "打开三段式椭圆封头弹窗，实时计算减薄量与最小成形厚度",
            },
            RegisteredCommand {
                id: "model.add_cone",
                title: "添加主构件：锥壳变径段",
                category: "主构件",
                shortcut: "",
                description: "打开锥壳参数弹窗",
            },
            RegisteredCommand {
                id: "model.add_flange",
                title: "添加主构件：设备法兰",
                category: "主构件",
                shortcut: "",
                description: "打开设备法兰参数弹窗（自动配螺栓圈）",
            },
            RegisteredCommand {
                id: "attach.add_nozzle",
                title: "添加附属件：工艺接管 / 人孔",
                category: "附属件",
                shortcut: "",
                description: "挂载至选中主构件，自动生成补强圈与 3D 位号标注",
            },
            RegisteredCommand {
                id: "attach.add_saddle",
                title: "添加附属件：卧式容器鞍座",
                category: "附属件",
                shortcut: "",
                description: "按 NB/T 47065.1 挂载双腹板筋板鞍座",
            },
            RegisteredCommand {
                id: "hx.stress_20k_tubes",
                title: "换热器：切换 20,000 根万管 GPU 实例化压测",
                category: "换热器",
                shortcut: "",
                description: "验证高惠级万管 60fps 实例化渲染与抽芯爆炸",
            },
            RegisteredCommand {
                id: "lining.configure",
                title: "湖阳特种防腐内衬配方设置",
                category: "内衬/报价",
                shortcut: "",
                description: "配置 PTFE/PFA/FEP/PO/衬胶/玻璃鳞片工艺并联动重算报价",
            },
            RegisteredCommand {
                id: "view.fit",
                title: "视口：缩放适配全机",
                category: "视图",
                shortcut: "F",
                description: "自动调整相机居中显示全部构件",
            },
            RegisteredCommand {
                id: "view.xray",
                title: "视口：壳体半透明透视开关",
                category: "视图",
                shortcut: "X",
                description: "一键将主壳体切换为半透明观察内部管束/内件",
            },
            RegisteredCommand {
                id: "view.config_bg",
                title: "设置：视口背景渐变色 (Dlg_Config)",
                category: "设置",
                shortcut: "",
                description: "调整原版青蓝渐变或纯色背景",
            },
            RegisteredCommand {
                id: "mode.toggle_workshop",
                title: "模式：切换 建模设计 ↔ 智能车间制造看板",
                category: "GHPV View",
                shortcut: "W",
                description: "切换至制造报工模式，完工构件变翠绿并统计完工率",
            },
            RegisteredCommand {
                id: "edit.checkpoint",
                title: "检查点：保存当前模型命名快照",
                category: "版本",
                shortcut: "",
                description: "借鉴 SolidCraft Checkpoint，随时一键回退对比方案",
            },
            RegisteredCommand {
                id: "edit.undo",
                title: "编辑：撤销上一步操作",
                category: "编辑",
                shortcut: "Ctrl+Z",
                description: "回退一步命令事务",
            },
            RegisteredCommand {
                id: "edit.redo",
                title: "编辑：重做操作",
                category: "编辑",
                shortcut: "Ctrl+Y",
                description: "重做已撤销的命令事务",
            },
            RegisteredCommand {
                id: "inspect.clash",
                title: "检验：3D 干涉与 50mm 净距红线自检",
                category: "检验",
                shortcut: "",
                description: "检查管口与鞍座硬碰撞及安全净距告警",
            },
            RegisteredCommand {
                id: "quote.compute",
                title: "报价：核算湖阳 14 列设备报价与焊材定额",
                category: "内衬/报价",
                shortcut: "",
                description: "提取 BOM、焊缝与 NDT/PWHT 指标，核算 14 列报价并刷新状态栏",
            },
            RegisteredCommand {
                id: "quote.update_profile",
                title: "报价：更新厂内单价与焊材定额配置表",
                category: "内衬/报价",
                shortcut: "",
                description: "更新 PricingProfile（支持 JSON 导入厂内单价与熔敷定额）",
            },
            RegisteredCommand {
                id: "quote.inspect_welds",
                title: "焊接：检视 A/B/C/D/E 类焊缝总长与焊材定额",
                category: "内衬/报价",
                shortcut: "",
                description: "按 GB/T 150.4 分类汇总整机焊缝总长、焊材消耗与燃弧工时",
            },
            RegisteredCommand {
                id: "export.step",
                title: "导出：STEP AP214 三维装配模型（中文属性树）",
                category: "输出",
                shortcut: "",
                description: "导出 ISO 10303-21 AP214 模型（支持万管原型复用与配管提资精简模式）",
            },
            RegisteredCommand {
                id: "export.dxf",
                title: "导出：AutoCAD R12 (AC1009) 2D DXF 施工图",
                category: "输出",
                shortcut: "",
                description: "生成含主视图、管口方位图、展开排板与四大工程表的 R12 DXF 图纸",
            },
            RegisteredCommand {
                id: "file.save",
                title: "保存当前压力容器文档 (.pvdoc)",
                category: "文件",
                shortcut: "Ctrl+S",
                description: "将当前激活文档原子写入磁盘 .pvdoc 文件",
            },
            RegisteredCommand {
                id: "file.open",
                title: "打开本地压力容器文档 (.pvdoc)",
                category: "文件",
                shortcut: "Ctrl+O",
                description: "从磁盘加载 .pvdoc 文档并在新标签页打开",
            },
            RegisteredCommand {
                id: "sphere.calc",
                title: "球罐：GB/T 12337 壁厚与瓜瓣尺寸校核",
                category: "球罐",
                shortcut: "",
                description: "计算球壳壁厚、容积、各带瓜瓣弧长与单瓣重",
            },
            RegisteredCommand {
                id: "silo.calc",
                title: "料仓：Janssen 侧压力与仓壁厚度校核",
                category: "料仓",
                shortcut: "",
                description: "计算深仓水平侧压力、总容积与推荐仓壁厚度",
            },
            RegisteredCommand {
                id: "fea.export_inp",
                title: "导出：有限元 FEA 中面壳单元 (ABAQUS .inp)",
                category: "输出",
                shortcut: "",
                description: "沿壳体中面自动抽取 S4R 四节点薄壳网格与截面定义",
            },
            RegisteredCommand {
                id: "pdms.export_mac",
                title: "导出：AVEVA PDMS / E3D 配管宏脚本 (.mac)",
                category: "输出",
                shortcut: "",
                description: "导出设备主实体与全部工艺接管 NOZZ 坐标至 PDMS/E3D",
            },
            RegisteredCommand {
                id: "capp.generate",
                title: "工艺：生成规则驱动 CAPP 制造工艺过程卡",
                category: "工艺/输出",
                shortcut: "",
                description: "融合焊缝/NDT/PWHT/特种防腐内衬生成全流程 H/W/R 质控工艺卡",
            },
            RegisteredCommand {
                id: "hx.wound_calc",
                title: "换热器：绕管式换热器多层螺旋缠绕计算",
                category: "换热器",
                shortcut: "",
                description: "计算多层交替螺旋绕管层数、总管数、传热面积与管束净重",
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
                    "v1101" => presets::preset_v1101_vertical_ptfe_tank(),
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
                            main_chain: Vec::new(),
                        });
                    }
                    let target_idx = assembly_index.min(tab.doc.assemblies.len().saturating_sub(1));
                    if let Some(ap) = tab.doc.assemblies.get_mut(target_idx) {
                        ap.main_chain.push(MainComponent {
                            id,
                            name: name.clone(),
                            material,
                            density_kg_m3: 7850.0,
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
                    if let Some(mc) = tab.doc.find_main_mut(node_id) {
                        mc.name = name.clone();
                        mc.material = material;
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
                    if let Some(mc) = tab.doc.find_main_mut(parent_main_id) {
                        mc.attachments.push(Attachment {
                            id,
                            name: name.clone(),
                            material,
                            density_kg_m3: 7850.0,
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
                        tab.rebuild_scene();
                    }
                }
            }
            EngineCommand::SetMfgStage { node_id, stage } => {
                if let Some(tab) = self.current_mut() {
                    tab.push_undo();
                    if tab.doc.set_mfg_stage(node_id, stage) {
                        tab.rebuild_scene();
                        self.status_message = format!("已更新报工工序为「{}」", stage.label());
                    }
                }
            }
            EngineCommand::SetWorkMode { mode } => {
                if let Some(tab) = self.current_mut() {
                    tab.doc.work_mode = mode;
                    self.status_message = match mode {
                        WorkMode::Design => "已切换至「建模设计模式 (GHPV V2.1)」".to_string(),
                        WorkMode::Workshop => {
                            "已切换至「智能车间制造模式 (GHPV View)」：完工构件呈翠绿色".to_string()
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
                        "已更新湖阳防腐内衬为「{}」，重量与估算报价已同步刷新",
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
                    && let Some(n) = tab.doc.notes.iter_mut().find(|n| n.id == note_id)
                {
                    n.resolved = !n.resolved;
                    tab.doc.dirty = true;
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
                    tab.rebuild_scene();
                    self.status_message = "已恢复全部构件显示".to_string();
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
                    tab.rebuild_scene();
                    self.status_message = "已隔离显示选中构件（点击显示全部可恢复）".to_string();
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
                    tab.rebuild_scene();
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
                                    pv_fab_quote::WeldClass::ClassA => len_a += m,
                                    pv_fab_quote::WeldClass::ClassB => len_b += m,
                                    pv_fab_quote::WeldClass::ClassC => len_c += m,
                                    pv_fab_quote::WeldClass::ClassD => len_d += m,
                                    pv_fab_quote::WeldClass::ClassE => len_e += m,
                                    pv_fab_quote::WeldClass::TubeToTubesheet => len_tube += m,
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
                        MediumHazardGroup::Group2General,
                        MediumPhase::GasOrLiquefiedGas,
                    );
                    let ptest = tab.compute_pressure_test(0.0, 0.0);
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
                        MediumHazardGroup::Group2General,
                        MediumPhase::GasOrLiquefiedGas,
                    );
                    let ptest = tab.compute_pressure_test(0.0, 0.0);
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
                                        pv_fab_quote::WeightSource::StandardTable { standard } => {
                                            standard.clone()
                                        }
                                        pv_fab_quote::WeightSource::GeometricFallback => {
                                            item.spec.clone()
                                        }
                                    },
                                    name: item.name.clone(),
                                    quantity: item.quantity,
                                    material: item.material.clone(),
                                    unit_weight_kg: item.unit_weight_kg,
                                    total_weight_kg: item.total_weight_kg,
                                    remark: item.spec.clone(),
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
            EngineCommand::SaveDocument { path } => {
                if let Some(tab) = self.current_mut() {
                    match save_pvdoc(&path, &tab.doc) {
                        Ok(bytes) => {
                            tab.doc.dirty = false;
                            self.status_message =
                                format!("文档已保存至 {path}（{bytes} 字节）");
                        }
                        Err(err) => {
                            self.status_message = format!("保存文档失败：{err}");
                        }
                    }
                }
            }
            EngineCommand::LoadDocument { path } => match load_pvdoc(&path) {
                Ok(doc) => {
                    let title = doc.title.clone();
                    self.tabs.push(DocumentTab::from_document(doc));
                    self.active_tab = self.tabs.len().saturating_sub(1);
                    self.status_message = format!("已加载文档「{title}」（来自 {path}）");
                }
                Err(err) => {
                    self.status_message = format!("加载文档失败：{err}");
                }
            },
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
