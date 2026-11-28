//! L4 统一引擎命令枚举（Everything is a Command）
//!
//! 所有来自 GUI Ribbon、弹窗、树右键、命令面板、CLI/MCP 与 Server 的写操作
//! 均序列化为 `EngineCommand` 并经由 `PvEngine::dispatch` 统一执行。

use crate::nozzle_schedule;
use crate::wizard::{BatchNozzleSpec, EquipmentWizardSpec};
use pv_export::{
    DwgExportOptions, DwgVersion, DxfExportOptions, DxfTextEncoding, FabricationDxfOptions,
    FeaExportOptions, HlrDxfOptions, HtmlDeliveryOptions, MeshExportOptions, PdmsExportOptions,
    StepExportOptions,
};
use pv_fab_quote::PricingProfile;
use pv_model::{
    AttachmentKind, CladSpec, ComponentDesignCondition, EnterpriseProfile, LiningSpec,
    MainComponentKind, MainPartExtraMeta, MaterialPreset, MfgStage, MfgStatus, NodeId,
    Orientation, PartVisual, PlatformDetailSpec, ProjectMeta, WorkMode,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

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
    /// 导出原生二进制 AutoCAD `.dwg` 2D 工程施工图（默认 AutoCAD 2018 AC1032）
    ExportDwg {
        /// 目标输出文件路径（如 `output/3E-128.dwg`）
        path: String,
        /// 原生 DWG 导出配置
        options: DwgExportOptions,
    },
    /// 批量导出 4 类高频独立部件图（管板/支座/法兰人孔/筒节封头下料图，支持 DXF + 原生 DWG）
    ExportPartDrawings {
        /// 目标输出目录（如 `output/3E-128_部件图集`）
        output_dir: String,
        /// DXF 字符编码策略
        encoding: DxfTextEncoding,
        /// 是否同步输出原生二进制 `.dwg`
        also_export_dwg: bool,
        /// 目标 DWG 版本
        dwg_version: DwgVersion,
        /// 可选：仅导出用户勾选的零件图号列表（`None` 时导出全部）
        #[serde(default)]
        selected_part_nos: Option<Vec<String>>,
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
    /// 导出高精度三维网格（STL / 3MF / GLB，支持 Standard / Fine / Finest 弦高档位）
    ExportMesh {
        /// 目标输出文件路径（扩展名自动识别或按 options 指定）
        path: String,
        /// 网格导出配置
        options: MeshExportOptions,
    },
    /// 基于 SolidCore `hlr` 导出真三维 B-Rep 精确消隐等轴测图 / 任意正交视图 AC1009 DXF
    ExportHlrIsometricDxf {
        /// 目标输出文件路径（如 `output/V-1101_HLR消隐轴测.dxf`）
        path: String,
        /// HLR 消隐投影配置
        options: HlrDxfOptions,
    },
    /// 导出土建基础提资包（地脚螺栓孔定位条件图 AC1009 DXF + 基础载荷参数表 CSV）
    ExportFoundationPackage {
        /// 地脚螺栓孔定位条件图 DXF 输出路径
        dxf_path: String,
        /// 土建基础载荷参数表 CSV 输出路径
        csv_path: String,
        /// DXF 字符编码策略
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
    /// 设置主构件工艺扩展元数据（封头型式/成形方法/筒体类型/锥壳型式/设备法兰细部，node_id=0 时自动作用于当前选中构件）
    SetMainPartExtraMeta {
        /// 目标主构件节点 ID（0 表示作用于当前选中节点）
        node_id: NodeId,
        /// 主构件工艺扩展元数据
        meta: MainPartExtraMeta,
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

