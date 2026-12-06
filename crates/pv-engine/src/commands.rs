//! L4 纯文档变更原语命令枚举（Everything is a Command · 解耦四第 1 条）
//!
//! 所有来自 GUI Ribbon、弹窗、树右键、命令面板、CLI/MCP 与 Server 的**纯内存
//! 文档变更**均序列化为 `EngineCommand` 并经由 `PvEngine::try_dispatch` /
//! `dispatch` 统一执行。导出与文档磁盘 I/O 命令已剥离至
//! [`crate::ExportCommand`]，AI 规划命令域预留为 [`AiCommand`]（Phase 2
//! `pv-ai` 落地后填充），三者经 [`AppCommand`] 统一路由。

use crate::nozzle_schedule;
use crate::wizard::{BatchNozzleSpec, EquipmentWizardSpec};
use pv_fab_quote::PricingProfile;
use pv_model::{
    AttachmentExtraSpec, AttachmentKind, CladSpec, ComponentDesignCondition, EnterpriseProfile,
    LiningSpec, MainComponentKind, MainPartExtraMeta, MainPlacementOverride, MaterialPreset,
    MfgStage, MfgStatus, NodeId, Orientation, PartVisual, PlatformDetailSpec, ProjectMeta,
    WorkMode,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 统一引擎动作：纯内存文档变更原语（序列化兼容，为 CLI/MCP/Server 预留直通通道）
///
/// 本枚举**不包含任何导出或文档文件 I/O 变体**——含磁盘路径的命令一律走
/// [`crate::ExportCommand`]；`BatchTransaction` 的子命令域因此天然禁入外部 I/O。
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
        /// 执行标准代号（HG/T 21543 / GB 4053.1 / SEI D-CV510901C）
        standard_code: String,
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
    /// SEC-27：读入 SW6-2011 计算书输出（JSON）并与自研强度报告逐字段核对
    CrossCheckSw6 {
        /// SW6 计算书 JSON 文件路径
        sw6_json_path: String,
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
    /// 设置主构件工艺扩展元数据（封头型式/成形方法/筒体类型/锥壳型式/设备法兰细部，node_id=0 时自动作用于当前选中构件）
    SetMainPartExtraMeta {
        /// 目标主构件节点 ID（0 表示作用于当前选中节点）
        node_id: NodeId,
        /// 主构件工艺扩展元数据
        meta: MainPartExtraMeta,
    },
    /// 设置主构件三维偏心与轴向跳变定位覆写（node_id=0 时自动作用于当前选中构件；全空时清除覆写）
    SetMainPlacementOverride {
        /// 目标主构件节点 ID（0 表示作用于当前选中节点）
        node_id: NodeId,
        /// 三维偏心与轴向跳变覆写
        placement: MainPlacementOverride,
    },
    /// 设置 HG/T 21543 平台托架角度、槽钢方向与绝热细部（node_id=0 时自动作用于当前选中构件）
    SetPlatformDetailSpec {
        /// 目标平台节点 ID（0 表示作用于当前选中节点）
        node_id: NodeId,
        /// 平台细部规格
        spec: PlatformDetailSpec,
    },
    /// 设置附属件国标型号、垫板分材、保温退让与细部构造参数（node_id=0 时自动作用于当前选中构件）
    SetAttachmentExtraSpec {
        /// 目标附属件节点 ID（0 表示作用于当前选中节点）
        node_id: NodeId,
        /// 附属件细部与国标扩展参数
        extra: AttachmentExtraSpec,
    },
    /// Copy-on-Write 批量原子事务（staged 文档上顺序执行，全部成功一次性提交仅 1 次 rebuild_scene，任一步失败整体丢弃零副作用）
    BatchTransaction {
        /// 事务摘要标签（用于状态栏提示）
        label: String,
        /// 按顺序执行的子命令列表（纯文档变更原语，类型系统层面禁止混入导出/文件 I/O）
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
    /// 调整指定只读参考底模的世界位姿（XYZ 偏移 mm 与统一缩放 1×=mm / 1000×=m→mm）
    UpdateReferenceMeshPose {
        /// 参考底模图层索引（`DocumentTab::reference_meshes` 下标）
        index: usize,
        /// 世界坐标偏移（mm）
        offset_mm: [f32; 3],
        /// 统一缩放倍率（1.0 = mm，1000.0 = m→mm）
        scale: f32,
    },
    /// 清空当前文档加载的全部只读参考底模
    ClearReferenceMeshes,
    /// 撤销
    Undo,
    /// 重做
    Redo,
}

/// AI 规划命令域预留位（解耦四第 3 条）
///
/// 现状核查结论：现行 `EngineCommand` 全量变体中不存在 AI 规划类变体——
/// AI 建模闭环（DesignSpec 规划、模板规划器、自检回灌）以函数入口
/// `spec_builder`/`planner`/`selfcheck` 输出 `Vec<EngineCommand>`，不占命令枚举。
/// Phase 2 抽离 L5 无头 `pv-ai` 后，此枚举承接规划指令变体；当前保持无变体
/// （不可构造），`AppCommand::Ai` 的 match 臂以编译期穷尽方式直接拒绝。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AiCommand {}

impl EngineCommand {
    /// 判断命令是否会修改文档模型或切换文档（无通配臂穷举，供审图只读闸口与权限分级消费）
    #[must_use]
    pub fn is_document_mutating(&self) -> bool {
        match self {
            Self::ShowAllParts
            | Self::IsolatePart { .. }
            | Self::ToggleSubPartVisible { .. }
            | Self::IsolateSubPart { .. }
            | Self::InspectWeldSummary
            | Self::ComputeQuote { .. }
            | Self::RunStorageTankCalc { .. }
            | Self::RunSphereTankCalc { .. }
            | Self::RunSiloCalc { .. }
            | Self::RunWoundTubeCalc { .. }
            | Self::CrossCheckSw6 { .. }
            | Self::LoadReferenceMesh { .. }
            | Self::ToggleReferenceMeshesVisible
            | Self::UpdateReferenceMeshPose { .. }
            | Self::ClearReferenceMeshes => false,
            Self::BatchTransaction { commands, .. } => {
                commands.iter().any(Self::is_document_mutating)
            }
            Self::NewEmptyDocument
            | Self::OpenPreset { .. }
            | Self::AddAssemblyPoint { .. }
            | Self::ToggleOrientation { .. }
            | Self::AppendMainComponent { .. }
            | Self::UpdateMainComponent { .. }
            | Self::AttachToMain { .. }
            | Self::DeleteNode { .. }
            | Self::FlipEllipticalHead { .. }
            | Self::SetPartVisual { .. }
            | Self::SetMfgStage { .. }
            | Self::UpdateMfgStatus { .. }
            | Self::SetWorkMode { .. }
            | Self::UpdateLining { .. }
            | Self::ToggleStressTubeBundle
            | Self::AddReviewNote { .. }
            | Self::ToggleNoteResolved { .. }
            | Self::SaveCheckpoint { .. }
            | Self::RestoreCheckpoint { .. }
            | Self::SetComponentStandard { .. }
            | Self::AutoAssignColors
            | Self::UpdatePricingProfile { .. }
            | Self::BatchAddTowerPlatforms { .. }
            | Self::InsertMainComponent { .. }
            | Self::MoveMainComponent { .. }
            | Self::DuplicateNode { .. }
            | Self::UpdateAttachment { .. }
            | Self::UpdateAssemblyPoint { .. }
            | Self::DuplicateAssemblyPoint { .. }
            | Self::DeleteAssemblyPoint { .. }
            | Self::BatchAttachNozzles { .. }
            | Self::ApplyNozzleSchedule { .. }
            | Self::GenerateFromWizard { .. }
            | Self::UpdateProjectMeta { .. }
            | Self::UpdateMaterialPreset { .. }
            | Self::SetNodeCladAndDesignCond { .. }
            | Self::SetMainPartExtraMeta { .. }
            | Self::SetPlatformDetailSpec { .. }
            | Self::SetAttachmentExtraSpec { .. }
            | Self::SetMainPlacementOverride { .. }
            | Self::UpdateEnterpriseProfile { .. }
            | Self::InsertReusableComponent { .. }
            | Self::ApplyMaterialToNode { .. }
            | Self::ApplyMaterialToAllShells { .. }
            | Self::Undo
            | Self::Redo => true,
        }
    }
}

/// L5 统一应用命令薄枚举（解耦四第 3 条：纯文档原语 / 导出文件 I/O / AI 规划三域统一路由）
///
/// 上层（桌面端 / CLI / MCP / Server）经 [`crate::PvEngine::dispatch_app`]
/// 统一分发，保持编译期 `match` 穷尽检查，零 L4↔L5 回调死锁。
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)] // 瞬态路由枚举：按值传递、随即分发销毁，不长期驻留内存
pub enum AppCommand {
    /// 纯文档变更原语（`EngineCommand` 命令域）
    Core(EngineCommand),
    /// 导出与文档文件 I/O（`ExportCommand` 命令域）
    Export(crate::ExportCommand),
    /// AI 规划命令域（当前无变体，Phase 2 `pv-ai` 落地后承接）
    Ai(AiCommand),
}

impl From<EngineCommand> for AppCommand {
    fn from(cmd: EngineCommand) -> Self {
        Self::Core(cmd)
    }
}

impl From<crate::ExportCommand> for AppCommand {
    fn from(cmd: crate::ExportCommand) -> Self {
        Self::Export(cmd)
    }
}
