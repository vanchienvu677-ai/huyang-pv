# PVStudio — 压力容器 Rust 原生桌面端 + 无头服务器端架构设计蓝图（V2.2）

> 状态：已按 `v2.2.0` 工作区代码与 `xtask/src/main.rs` 实际门禁同步修订（2026-11-24，Rust Edition 2024）  
> 目标仓库：`/Users/apple/Desktop/开发工作区/压力容器/huyang-pv/`  
> 目标平台：**macOS (Apple Silicon 首跑)** + **Windows x64** + **Linux 无头服务器端**  
> 配套文档：[工业制造与交付设计](./M1.4_FAB_QUOTE_AND_EXPORT_DESIGN.md) ｜ [内核与命令架构对标评估](./SOLIDCRAFT_BENCHMARK_AND_SOLIDCORE_EVAL.md)

---

## 一、已锁定的 11 项核心架构决策

| # | 决策分支 | 锁定方案与当前实现状态 |
|---|---|---|
| 1 | 仓库载体 | 在 `压力容器/huyang-pv/` 独立维护纯 Rust Workspace（14 crates + 3 apps + `xtask`）；保留 `vesselcad-rs` 作历史算法与标准表参考 |
| 2 | 桌面端技术栈 | **`egui 0.37` (`eframe` + `egui-wgpu`) + 原生 `wgpu 30`**（未使用 `egui_dock`，采用原生多面板与标签页布局），零 WebView 纯原生，GPU Instancing 支撑 2 万+ 换热管 |
| 3 | 3D 几何内核（双轨） | **主轨**：纯 Rust 专用参数化解析几何 + GPU Instancing（零 C++ 依赖、精确解析体积重心 + 3D 干涉检测）；**可选 B-Rep 轨**：在 `pv-export::step::backend` 预留 `StepGeometryBackend` / `SolidcoreBrepBackend`（`feature = "solidcore-brep"`，当前仍回退至 `BuiltinStepBackend`，待实证门禁通过后接入） |
| 4 | 产品形态与融合 | **专业工业 CAD 桌面工作台骨架**（9 大 Ribbon + 多文档 + 装配点树 + 三段式弹窗）+ **内置车间制造进度看板** + **融合 8 大工业特种防腐内衬工艺（PTFE/PFA/FEP/PO/衬胶/玻璃鳞片）与 14 列精细化报价体系** |
| 5 | 文档与存储 | 单设备独立文档包 `.pvdoc`（JSON/ZIP 开放格式）与行业兼容 `.ghpv` 双向工程归档包；`pv-storage` 默认采用**纯 Rust 零 C 依赖原子 JSON 目录库**（含项目库、报工流水、`template_store` 参考底模库、`correction_store` 修正记录），`sqlite` feature 目前为空占位待按需启用 |
| 6 | 分期与演进 | `v2.2.0` 已打通立/卧/塔器、固定管板/U形管/浮头/绕管换热器、GB 50341 储罐、GB/T 12337 球罐、Janssen 料仓、批量塔器梯子平台、特种防腐内衬/14 列报价、CAPP、STEP/DXF/FEA/PDMS/SW6/离线 HTML 看图包、制造看板、MCP 自检闭环与 `plugins/` 双轨插件；下一阶段重点转向服务端异步化、插件隔离、核心大文件拆分与增量缓存 |
| 7 | 历史资产复用 | 从 `vesselcad-rs` **精选清洗移植**已核验标准原表/内衬/WPS/DXF/国标公式，彻底重写自由装配点模型与原生 GUI/3D 引擎 |
| 8 | 视觉风格 | **经典工业 CAD 亮色浅蓝专业风格**（浅灰白 Ribbon + 上白下青蓝渐变 3D 视口 + 黑色工程边线 + 构件多色区分），不维护深色主题 |
| 9 | 命令、AI 与插件扩展 | 借鉴 SolidCraft **“Everything is a Command”**：在 `pv-engine` 建立静态 `PvEngine::registered_commands()`（含 `palette_visible` 区分面板可见与 API-only 命令）与 `schemars` 强类型 `EngineCommand`，统一驱动 GUI、Undo/Redo、Server API、CLI/MCP（含 `build_from_spec / extract_spec / selfcheck / plan_from_template / screenshot / check_clash` 自检闭环）及 `plugins/` 双轨插件（JSON 单价数据包 + 子进程命令插件）；桌面端不内嵌 LLM 密钥 |
| 10 | 视口与服务端无头出图 | 视口三层拆解：`pv-viewport`（L3，含纯 Rust **CPU 软光栅化器**，支持 Linux 无显卡出图与视觉回归）+ `pv-viewport-gpu`（L5，`wgpu`）+ `pv-viewport-egui`（L5，`egui` 画布桥接） |
| 11 | 架构治理与工程红线 | **L0→L5 严格 6 层架构 + `cargo xtask layers` 自动化依赖门禁**（覆盖 `[dependencies]`/`[dev-dependencies]`/`[target.*.dependencies]` 与改名依赖、无头纯净覆盖 `L0~L4` 及 `pv-server`/`pv-cli`、并附带命令面板接线门禁）；**全 Workspace（含 L5 与 `xtask`）**强制 `unsafe_code = "forbid"` 与 `unwrap_used`/`expect_used`/`panic`/`todo`/`unimplemented`/`dbg_macro = "deny"` |

---

## 二、L0 → L5 严格 6 层 Workspace 架构（由 `cargo xtask layers` 强制守卫）

> **硬性规则**：任何 Crate 只允许依赖**更低层**（仅 L5 中除 `pv-ui-kit` 外的成员允许同层协作）。`L0~L4` 以及 L5 中的无头服务端/CLI（`pv-server`、`pv-cli`）绝对禁止引入 `egui`、`eframe`、`egui-wgpu`、`wgpu`、`winit`、`rfd` 等桌面 GUI/GPU 依赖，确保 Linux 无头服务器单命令零污染编译。

```mermaid
flowchart TB
    subgraph L5["L5：应用宿主、GPU 渲染与共享 UI 层"]
        Desktop["apps/pv-desktop<br/>原生工业 CAD 桌面端"]
        Server["apps/pv-server<br/>Linux 无头协同/报工/出图服务 (当前同步 TcpListener，待迁 axum)"]
        Cli["apps/pv-cli<br/>工业流水线 CLI + MCP Server + AI Bench"]
        VpGpu["crates/pv-viewport-gpu<br/>wgpu 渲染管线 + 万管 Instancing + 剖切"]
        VpEgui["crates/pv-viewport-egui<br/>egui 视口画布 + ViewCube + 交互桥"]
        UiKit["crates/pv-ui-kit (Shared)<br/>工业亮色控件/SVG 图标/示意图（零业务依赖）"]
    end

    subgraph L4["L4：中央引擎与统一命令注册表（Everything is a Command）"]
        Engine["crates/pv-engine<br/>PvEngine / DocumentTab / EngineCommand(schemars) / 64步 Undo-Redo / 自检与规划"]
    end

    subgraph L3["L3：无头视口、持久化、工艺报价与交付导出层（严禁同层互依）"]
        Viewport["crates/pv-viewport<br/>相机/场景状态/剖切爆炸 + 纯 Rust CPU 软光栅化器"]
        Storage["crates/pv-storage<br/>.pvdoc/.ghpv 双向读写 + 原子 JSON 项目/报工/底模/修正库"]
        FabQuote["crates/pv-fab-quote<br/>焊缝提取 / 焊材 / PQR-RT-PWHT / CAPP / 标准化 BOM / 14 列报价"]
        Export["crates/pv-export<br/>STEP AP214 / AC1009 DXF(施工+制造排板) / FEA .inp / PDMS .mac / HTML 3D 看图包"]
    end

    subgraph L2["L2：参数化几何内核与工程规范校核层"]
        Kernel["crates/pv-kernel<br/>参数化解析建模 + 万管实例阵列 + 体积重心 + 3D 干涉与射线拾取"]
        Calc["crates/pv-calc<br/>GB/T 150 / TSG 21 划类 / 水压静压 / 液位 / 塔器风震 / 吊耳 / SW6 核对 / 工程门禁"]
    end

    subgraph L1["L1：领域文档模型与特种防腐内衬层"]
        Model["crates/pv-model<br/>PvDocument / 装配点主链 / 附属件寄生树 / DesignSpec / 预置设备模板"]
        Lining["crates/pv-lining<br/>8 大工业特种防腐内衬工艺 / 加长螺栓 / 衬里面积与通气孔红线"]
    end

    subgraph L0["L0：基础数学与国标原表层（零内部依赖）"]
        Geom["crates/pv-geom<br/>三维数学/坐标系/网格结构 CadMesh & InstanceBatch / AABB / STL-OBJ 底模读取"]
        Standards["crates/pv-standards<br/>HG/T 20592/20615/20623 / NB/T 47021-23 / GB/T 25198 / NB/T 47065.1 等官方原表"]
    end

    Desktop --> VpEgui & VpGpu & UiKit & Engine & Viewport & Kernel & Model & Standards & Geom
    Server --> Engine & Viewport & Storage & FabQuote & Export & Kernel & Model
    Cli --> Engine & Viewport & Storage & FabQuote & Export & Kernel & Model
    VpEgui --> VpGpu & UiKit & Viewport & Kernel & Model & Geom
    VpGpu --> Viewport & Kernel & Model & Geom
    Engine --> Viewport & Storage & FabQuote & Export & Kernel & Calc & Model & Lining & Geom
    Viewport --> Kernel & Model & Geom
    Storage --> Model
    FabQuote --> Kernel & Calc & Model & Lining & Standards & Geom
    Export --> Kernel & Calc & Model & Lining & Standards & Geom
    Kernel --> Model & Standards & Geom
    Calc --> Model & Lining & Standards & Geom
    Model --> Standards
    Lining --> Geom
```

### 完整 Crate 目录规划（以 `xtask/src/main.rs` 层表为准）

| 层级 | 路径 | 实际内部依赖 | 核心职责 |
|---|---|---|---|
| **工具** | `xtask/` | 无内部业务依赖 | `cargo run -p xtask -- layers`（L0→L5 分层门禁 + 无头纯净 + 命令面板接线门禁）、`metrics`（机器可采指标）、`bump`（Conventional Commits 自动升版） |
| **L0** | `crates/pv-geom` | 无 | 物理单位、三维变换、回转/锥/椭球数学原语、`CadMesh` / `InstanceBatch`、`Aabb`、参考底模 `.stl`/`.obj` 读取 |
| **L0** | `crates/pv-standards` | 无 | 清洗移植的国标/行标官方原表与查询索引（法兰、封头、鞍座、设备法兰、锻件、型钢、吊耳、平台等） |
| **L1** | `crates/pv-model` | `pv-standards` | `PvDocument` 多装配点搭积木数据结构、四联属性、制造报工状态、`DesignSpec` 双向规格模型、预置设备模板 |
| **L1** | `crates/pv-lining` | `pv-geom` | 8 大工业特种防腐内衬工艺计算、加长螺栓、衬里排板面积与玻璃鳞片禁开孔红线 |
| **L2** | `crates/pv-kernel` | `pv-geom`, `pv-standards`, `pv-model` | 专用参数化几何生成、万管/螺栓实例阵列、解析体积/表面积/重心积分、3D 干涉与射线拾取 |
| **L2** | `crates/pv-calc` | `pv-geom`, `pv-standards`, `pv-model`, `pv-lining` | GB/T 150-2024 强度计算书、TSG 21 划类、水压静压叠加、液位体积、塔器风震、HG/T 21574 吊耳、储罐/球罐/料仓/绕管核算、SW6-2011 双向核对与工程门禁 |
| **L3** | `crates/pv-viewport` | `pv-geom`, `pv-model`, `pv-kernel` | 工业 CAD 相机控制（左旋/右缩/中移）、6+1 视角、剖切/爆炸/显隐状态机、纯 Rust **CPU 软光栅化器**（服务端无头出图） |
| **L3** | `crates/pv-storage` | `pv-model` | `.pvdoc` 原子读写、行业 `.ghpv` 双向兼容读写、纯 Rust 原子 JSON 目录库（项目/报工流水/参考底模/修正记录；预留 `sqlite` feature） |
| **L3** | `crates/pv-fab-quote` | L0~L2 全量 | A~E 类焊缝提取、非线性焊材、PQR/RT/PWHT、规则驱动 CAPP、三视图标准化 BOM、14 列精细化设备成本报价（缺单价严格标 TBD） |
| **L3** | `crates/pv-export` | L0~L2 全量（**严禁依赖同层 L3**） | 纯 Rust STEP AP214（中文属性树 + 万管复用/配管精简 + `solidcore-brep` 预留桩）、AC1009 DXF（施工图/独立制造排板图/可见投影）、ABAQUS `.inp`、PDMS/E3D `.mac`、离线 HTML 3D 看图包、SEI 门禁 |
| **L4** | `crates/pv-engine` | L0~L3（除 `pv-standards`） | `PvEngine` 多文档标签管理、`EngineCommand`（`schemars`）、静态命令注册表、64 步快照 `Undo/Redo` 与 `BatchTransaction`、管口表回写、`DesignSpec` 自检与模板规划、8 合 1 工程交付包打包 |
| **L5 (Shared)** | `crates/pv-ui-kit` | 无（仅 `egui` + `resvg`；门禁允许可选 `pv-geom`） | 经典工业 CAD 亮色浅蓝视觉系统：控件、矢量 SVG 图标集、三段式弹窗工程示意图（零业务依赖） |
| **L5** | `crates/pv-viewport-gpu` | `pv-geom`, `pv-model`, `pv-kernel`, `pv-viewport` | `wgpu` 硬件渲染管线：上白下青蓝渐变背景、CadMesh + 黑色工程边线双 Pass、万管 GPU Instancing、X/Y/Z 实时剖切、`scene.revision` 缓冲缓存 |
| **L5** | `crates/pv-viewport-egui` | `pv-viewport-gpu`, `pv-ui-kit`, `pv-viewport`, `pv-kernel`, `pv-model`, `pv-geom` | 将 `wgpu` 纹理嵌入 `egui` 中央画布、中文 ViewCube、3D 管口浮标投影、两点测量标注层 |
| **L5 (App)** | `apps/pv-desktop` | `pv-engine` + L5 UI/GPU + 下层模型/标准 | `eframe` 原生工业 CAD 桌面主程序（9 大 Ribbon + 多文档 + 车间制造看板 + 2D DXF 实时预览 + AI 工艺建模面板 + `plugins/` 双轨插件） |
| **L5 (App)** | `apps/pv-server` | `pv-engine` + `pv-viewport` + L1~L3 无头库 | Linux 无头协同服务：项目摘要、14 列报价、报工同步、STEP/DXF/FEA/PDMS/CAPP 导出与 CPU 无头 PNG 预览（当前为同步 `TcpListener`，规划迁至 `axum + tokio`） |
| **L5 (App)** | `apps/pv-cli` | `pv-engine` + `pv-viewport` + L1~L3 无头库 | 命令行批处理 + `ai-bench` 评测 + **JSON-RPC 2.0 stdio MCP Server**（内置穷举路径白名单与防符号链接逃逸校验） |

---

## 三、核心数据模型与统一命令面（搭积木 + Everything is a Command）

```rust
/// 单台或组合设备文档（.pvdoc ZIP/JSON 包，支持多文档并行打开）
pub struct PvDocument {
    pub schema_version: u32,
    pub title: String,                   // 文件名/标签标题（如 3E-128.pvdoc）
    pub dirty: bool,                     // 是否有未保存修改
    pub work_mode: WorkMode,             // Design(建模设计) | Workshop(车间制造报工变绿)
    pub meta: ProjectMeta,               // 位号、客户、规范(GB/T 150)、温压、介质、主材预设与扩展参数
    pub lining: LiningSpec,              // 8 大工业特种防腐内衬配方
    pub assemblies: Vec<AssemblyPoint>,  // 多装配点（立/卧/任意倾角，支持重叠式换热器）
    pub notes: Vec<ReviewNote>,          // 3D 审图批注列表
    pub checkpoints: Vec<NamedCheckpoint>, // 命名检查点快照列表
    pub next_node_id: NodeId,            // 下一个分配的节点 ID
}
```

- **主构件链（`AssemblyPoint.main_chain`）**：筒体、封头、锥壳、设备法兰、垫片、管板、膨胀节、夹套、裙座、球壳、虚拟筒体按顺序首尾顺接，改前件长度/直径后全链自动推移重算。
- **附属件寄生树（`MainComponent.attachments`）**：接管、人孔、视镜、鞍座、耳座、支腿、吊耳、加强圈、管束、折流板、盘管、平台梯子、保温等通过相对坐标寄生于父主构件，父动子随。
- **命令注册表与事务机制**：
  - 所有建模、参数修改、管口表双向回写、报工变绿、导出操作统一定义为 `schemars::JsonSchema` 强类型 `EngineCommand`；
  - 静态注册表 `PvEngine::registered_commands()` 通过 `palette_visible` 明确区分“桌面命令面板可见项”与“仅 API/MCP 消费项”，并由 `xtask layers` 自动校验接线一致性；
  - `DocumentTab` 维护**上限 64 步**的全量 `PvDocument` 快照撤销/重做栈，支持 `BatchTransaction` 与 `UndoTransactionToken` 将多步操作合并为单次撤销，并对颜色/透明度/显隐/报工阶段提供原地 `sync_visuals_in_place` 快速同步以跳过整机网格重建。

---

## 四、双轨内核与万管极速渲染设计

1. **主轨（默认极速）**：
   - `pv-kernel` 解析式计算回转壳体、管板孔阵、换热管、折流板、鞍座下料体积与质心；
   - `pv-viewport-gpu` 对换热管、螺栓螺母等启用 **`wgpu` GPU Instancing**，按 `EvaluatedScene::revision` 缓存 GPU 顶点/索引/实例缓冲，支持 **20,000+ 根换热管 60fps 剖切与抽芯爆炸**；
   - `pv-viewport` 的 **CPU 软光栅化器**让 Linux 无显卡服务器与 CLI/MCP 也能直接渲染高清设备 PNG 预览图。
2. **可选 B-Rep 轨（`pv-export` 的 `feature = "solidcore-brep"`）**：
   - 当前已在 `pv-export::step::backend` 预留 `StepGeometryBackend` trait 与 `SolidcoreBrepBackend` 适配桩（默认回退至 `BuiltinStepBackend`）；
   - 待外部几何内核通过斜接管精确布尔、主流 CAD 互操作与中文树三项实证门禁后，再按需接入全真 B-Rep 求解与 STEP AP242 导出，不拖慢日常万管交互。

---

## 五、经典工业 CAD 亮色桌面交互规范（不维护深色主题）

- **顶栏**：菜单栏（文件/编辑/视图/设置/插件/帮助）+ 快速访问栏 + 右上角 `建模设计 | 车间制造` 模式切换。
- **9 大 Ribbon 页签**：`开始 | 主构件 | 附属件 | 换热器 | 梯子平台 | 料仓 | 储罐 | 球罐 | 输出`。
- **视口快捷工具条**：缩放适配、7 视角、实体边线/线框/消隐、壳体半透明、X/Y/Z 剖切滑杆、爆炸图滑杆、两点测量、管口位号(TEXT)、重心/液位开关、3D 干涉红线。
- **左栏（元件树）**：`+ 加装配点` + 顶部搜索/计数 + 多级勾选显隐树（支持构件内子零件级独立显隐），与 3D 视口双向联动。
- **中栏（多文档标签 + 3D 视口 / 2D 矢量预览）**：上白下青蓝渐变背景 + 黑色工程轮廓边线 + 构件多色区分 + 右上角中文 ViewCube + 工业 CAD 鼠标习惯（左旋/右缩/中移/滚轮指针缩放）；支持切换所见即所得 2D DXF 实时矢量预览窗格。
- **右栏（模型数据 + 可停靠 AI 工艺建模面板）**：当前选中构件头区（颜色 + 透明度）+ 四联属性（`工程参数 / 内衬与附加 / 重量与物理 / 制造与报工`），改数即算；右侧支持停靠或悬浮打开「AI 工艺建模」面板。
- **三段式参数弹窗**：左表单 + 右实时矢量尺寸示意图 + 底部规范查询与计算结果。

---

## 六、从 `vesselcad-rs` 精选清洗移植映射

| 源模块（`vesselcad-rs`） | 目标 Crate（`huyang-pv`） | 移植要求与现状 |
|---|---|---|
| `vessel-standards/src/*` | `crates/pv-standards` | 已移植并扩展官方原表（HG/T 20592/20615/20623、NB/T 47021~47023、GB/T 25198、NB/T 47065.1-2018、HG/T 21574、04-1484 等）且零 `unwrap` |
| `vessel-core/src/{compliance,liquid,validation}.rs` | `crates/pv-calc` | 已保留核准红线（`1.084*Di²`、气压 `1.10`、`NB/T 47013.2`、水压静压叠加、椭球缺液位、TG/热膨胀门禁）并扩展强度计算书与 SW6 核对 |
| `vessel-fabrication/src/lining_*` | `crates/pv-lining` | 已完整迁移 8 大内衬工艺、加长螺栓与玻璃鳞片禁开孔红线 |
| `vessel-fabrication/src/{weld,pwht,inspection,capp,cost/*}` | `crates/pv-fab-quote` | 已迁移非线性焊材、PQR、RT、PWHT、规则驱动 CAPP、14 列精细化成本与标准化 BOM |
| `vessel-layout/src/{dxf/*,unfold.rs,cam/*,drawing/*}` | `crates/pv-export` | 已迁移严格 AC1009 R12 DXF 写入器、施工图/制造排板图与开孔下料展开 |
| `vessel-core/src/{vessel,component}.rs` 与 `vessel-desktop/` | **弃用重写** | 已重构为自由装配点搭积木模型 + 纯原生 `egui/wgpu` |

---

## 七、演进里程碑与下一阶段架构清单

### 已闭环能力（`v2.2.0` 现状）
- **底座与门禁**：L0→L5 分层门禁、全仓零 `unsafe`/零 `panic`、无头纯净校验、面板接线门禁、354 项单元与集成测试。
- **全品系建模与校核**：立/卧/斜容器、塔器与批量 20 层梯子平台、固定管板/U形管/浮头/绕管换热器（万管 GPU Instancing）、GB 50341 常压储罐、GB/T 12337 球罐、Janssen 料仓、8 大工业特种防腐内衬、GB/T 150-2024 强度计算书、HG/T 21574 吊耳与 SW6-2011 双向核对。
- **数字化交付与扩展**：STEP AP214、AC1009 施工图与独立制造排板 DXF、ABAQUS `.inp`、PDMS/E3D `.mac`、离线 HTML 3D 看图包、8 合 1 工程交付包、`.pvdoc`/`.ghpv` 双向读写、车间制造报工看板、`pv-cli` MCP Server（含 `DesignSpec` 自检闭环与路径安全白名单）以及 `plugins/` 双轨插件（JSON 单价包 + 子进程命令插件）。

### 本分支已完成加固与收敛（`feat/p0-hardening`，待本地 `cargo` 全量验证）
- **服务端并发与安全加固（P0）**：`apps/pv-server` 已升级为有界工作线程池（`--max-conns` 默认 32、满载返回 `503`）、`POST .../workshop-log` 写入互斥锁、10s/30s 读写超时、完整 HTTP/1.1 头/体限长解析（`16 KiB`/`2 MiB`）及可选常量时间 Bearer Token 鉴权（`--auth-token` / `PVSTUDIO_SERVER_TOKEN`）。
- **插件异步运行与路径隔离（P0）**：`apps/pv-desktop/src/plugins.rs` 已改为后台线程非阻塞轮询（每帧 `poll_pending_plugin`）、30s 超时强杀、双线程管道限长读取（`4 MiB` 防死锁）、穷举命令路径白名单防符号链接逃逸，以及多命令 `BatchTransaction` 单次撤销包装。
- **存储原子写防冲突（P0）**：`pv-storage::repository::write_json_atomic` 已引入 `PID + AtomicU64` 唯一临时文件名，消除并发写 `.json.tmp` 覆盖冲突。
- **核心大文件模块化与引擎升级（P1/P2）**：
  - `pv-engine` 已拆出 `commands.rs`、`registry.rs`、`wizard.rs`、`delivery_bundle.rs`、`dispatch_export.rs` 与 `tests.rs`；`Undo/Redo` 栈升级为 `VecDeque<Arc<PvDocument>>`（O(1) 淘汰 + 零深拷贝交换）；新增结构化 `CommandOutcome` + `dispatch_with_outcome` 并接入 MCP 与桌面拖放；`RibbonTab` 已从 L4 `pv-engine` 移回 L5 `pv-desktop/src/ribbon.rs`。
  - `pv-kernel` 已拆分为 `main_parts.rs`、`attachments/{mod.rs, process.rs}`、`mesh_builders/{mod.rs, perforated.rs, primitives.rs}`、`raycast.rs`、`cache.rs`、`tests.rs` 与核心调度 `lib.rs`（795 行），并落地零依赖 128-bit 指纹的构件节点级增量几何缓存（`GeometryCache` + `evaluate_document_cached`），接入 `DocumentTab::rebuild_scene`。
  - `pv-storage/src/ghpv` 已拆分为 `mod.rs`、`audit.rs`、`import.rs`、`import_attachments.rs`、`export.rs`、`tests.rs`。
  - `pv-model` 已拆分为 `specs.rs`、`attachments.rs`、`document.rs`、`lib.rs` 及按设备品系分包的 `presets/{mod.rs, heat_exchangers.rs, vessels_and_towers.rs, tanks_and_silos.rs}`。
  - `pv-calc/src/strength_report` 已拆分为 `mod.rs`、`render.rs`、`tower_wind.rs`、`tests.rs`；`pv-fab-quote/src/bom` 已拆分为 `mod.rs`、`render.rs`、`builder.rs`、`helpers.rs`、`tests.rs`。
  - `pv-desktop` 已将主构件弹窗拆分为 `dialogs/{main_parts.rs, main_parts_ext.rs}`，将附属件弹窗拆分为 `dialogs/{attachments.rs, attachments_process.rs, attachments_special.rs}`，将弹窗构造与单测拆分为 `dialogs/{constructors.rs, constructors_tests.rs}`，将项目业务弹窗拆分为 `project_dialogs/{mod.rs, tech_quote_bom.rs, capp_strength.rs, file_io.rs}`，并将弹窗共享助手拆分为 `dialog_helpers/{mod.rs, skirt_and_parts.rs, supports_and_access.rs}`（**全仓已实现零 2,000 行以上单文件**）。
  - `xtask` 已同步升级支持全目录扫描与 `registry.rs` 优先接线门禁。

### 二期模块化与底座解耦（`feat/phase2-modular-and-arch`，待本地 `cargo` 验证）
- **剩余超长文件与视图/图纸/引擎/弹窗模块拆分**：
  - `pv-ui-kit/src/diagrams.rs`（原 2,188 行）拆分为 `diagrams/{mod.rs, main_parts.rs, attachments.rs, special_parts.rs}`，全仓保持零 2,000 行以上单文件。
  - `pv-desktop/src/ribbon.rs`（原 1,965 行）拆分为 `ribbon/{mod.rs, tabs.rs, viewport_bar.rs}`。
  - `pv-export/src/dxf/fabrication.rs`（原 1,938 行）拆分为 `dxf/fabrication/{mod.rs, collect.rs, render.rs}`；`dxf/projection.rs`（原 1,924 行）拆分为 `dxf/projection/{mod.rs, front_view.rs, aux_views.rs}`。
  - `pv-engine/src/lib.rs`（原 1,984 行）拆出 `document_tab.rs` 与 `dispatch_modeling.rs`，主文件降至 1,177 行。
  - `pv-fab-quote/src/bom/builder.rs`（原 1,956 行）拆出 `builder_attachments.rs`（附属件 BOM 聚合器），主构建器降至 554 行。
  - `pv-desktop/src/dialogs/tools.rs`（原 1,889 行）拆分为 `dialogs/tools/{mod.rs, calc_tools.rs, expr_eval.rs}`；`pv-desktop/src/inspector_panel.rs`（原 1,778 行）拆分为 `inspector_panel/{mod.rs, properties.rs, tabs.rs}`；`pv-desktop/src/handbook_dialog.rs`（原 1,577 行）拆分为 `handbook_dialog/{mod.rs, tables.rs}`。
  - `pv-desktop/src/main.rs`（原 1,867 行）拆出 `app_commands.rs`（命令分发与快捷键）与 `app_overlays.rs`（3D 右键菜单、关闭确认与关于弹窗），主入口降至 1,134 行；`dialogs/attachments.rs`（原 1,718 行）拆出 `attachments_nozzle.rs`；`dialogs/constructors.rs`（原 1,711 行）拆出 `constructors_from_model.rs`；`dialogs/main_parts.rs`（原 1,654 行）拆出 `main_parts_flange_cone.rs`。
  - `pv-kernel/src/attachments/process.rs`（原 1,750 行）拆出 `process_ext.rs`，`attachments/mod.rs`（原 1,700 行）拆出 `nozzle.rs`，`tests.rs`（原 1,597 行）拆分为 `tests/{mod.rs, openings_and_clash.rs}`；`pv-calc/src/validation.rs`（原 1,652 行）拆分为 `validation/{mod.rs, tests.rs}`；`pv-storage/src/ghpv/import.rs`（原 1,634 行）拆出 `import_components.rs`，`import_attachments.rs`（原 1,590 行）拆出 `import_attachments_ext.rs`；`pv-model/src/presets/heat_exchangers.rs`（原 1,589 行）拆出 `heat_exchangers_ext.rs`；`pv-export/src/dxf/layout.rs`（原 1,624 行）拆分为 `dxf/layout/{mod.rs, nozzle_and_notes.rs}`，**全仓所有 `.rs` 源文件均已收敛至 1,500 行以下**。
- **服务端三层解耦与存储后端抽象**：
  - `pv-storage` 新增 `ProjectRepository` 统一存储抽象 trait 并为 `WorkspaceStore` 实现，解耦上层业务与 JSON 目录库，为 `rusqlite` SQLite 后端热插拔做好接口契约。
  - `apps/pv-server/src/` 拆分为传输宿主 `main.rs`、HTTP/1.1 编解码与常时鉴权 `http.rs`、传输层无关的 REST 路由 `routes.rs`（基于 `&impl ProjectRepository`），后续迁至 `axum` 仅需替换传输入口。

### 后续需联网依赖或专项实证的演进重点（待办）
1. **服务端异步框架升级**：联网引入 `axum` 替换 `apps/pv-server/src/main.rs` 的 `std::net` 监听层，直接复用 `routes.rs` 路由契约与 `ProjectRepository` 抽象，重计算走 `tokio::task::spawn_blocking`。
2. **存储 SQLite 底座落地**：联网启用 `pv-storage` 的 `rusqlite`（`sqlite` feature），实现 `ProjectRepository` trait 以支撑多用户高并发项目与报工事务查询。
3. **B-Rep 实证接入**：完成 `solidcore-brep` 三项实证门禁并接入实际 B-Rep 后端。
