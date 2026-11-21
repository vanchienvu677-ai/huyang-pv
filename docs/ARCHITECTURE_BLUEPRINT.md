# HuyangPV — 1:1 高惠PV Rust 原生桌面端 + 服务器端架构设计蓝图（V2.0）

> 状态：经 10 轮 `/grill-me` 访谈 + SolidCraft 源码级架构融合确认（2026-11-21）  
> 目标仓库：`/Users/apple/Desktop/开发工作区/压力容器/huyang-pv/`  
> 目标平台：**macOS (Apple Silicon 首跑)** + **Windows x64** + **Linux 无头服务器端**  
> 配套文档：[高惠全量调研矩阵](./GAOHUI_PV_RESEARCH_MATRIX.md) ｜ [SolidCraft 对标与 solidcore 评估](./SOLIDCRAFT_BENCHMARK_AND_SOLIDCORE_EVAL.md)

---

## 一、已锁定的 11 项核心架构决策

| # | 决策分支 | 锁定方案 |
|---|---|---|
| 1 | 仓库载体 | 在 `压力容器/huyang-pv/` 从零新建独立 Rust Workspace；保留 `vesselcad-rs` 作算法与标准表参考 |
| 2 | 桌面端技术栈 | **`egui` (`eframe` + `egui_dock`) + 原生 `wgpu`**，零 WebView 纯原生，GPU Instancing 支撑 2 万+ 换热管 |
| 3 | 3D 几何内核（双轨） | **主轨**：纯 Rust 专用参数化解析几何 + GPU Instancing（零 C++ 依赖、7 秒 2 万管、精确解析体积重心 + BVH 干涉）；**可选 B-Rep 轨**：按 `BrepBackend` trait 隔离评估 Apache-2.0 `solidcore`（`solidcore-ops`/`solidcore-ssi`/`solidcore-step`），服务复杂斜插相贯与工业级 STEP 读写 |
| 4 | 产品形态与融合 | **1:1 复刻 GHPV V2.1 桌面骨架**（9 大 Ribbon + 多文档 + 装配点树 + 三段式弹窗）+ **内置 GHPV View 制造看板** + **融合湖阳特种防腐内衬（PTFE/PFA/FEP/PO/衬胶/玻璃鳞片）与厂内报价体系** |
| 5 | 文档与存储 | 单设备独立文档包 `.pvdoc`（JSON/ZIP 开放格式，支持多标签随发随开与服务端协同）+ 本地/服务端 SQLite（标准库/材料库/自定义焊接节点/报价单价） |
| 6 | 分期策略 | UI 1:1 搭齐 9 大页签骨架；**Phase 1 深度打穿「立/卧容器 + 管壳换热器(万管实例化) + 湖阳内衬/报价 + 3D 干涉 + STEP/DXF + 制造报工 + 服务端基础 API」**；Phase 2~3 顺序实装梯子平台/储罐/球罐/料仓/绕管换热器 |
| 7 | 历史资产复用 | 从 `vesselcad-rs` **精选清洗移植**已核验标准原表/内衬/WPS/DXF/国标公式，彻底重写自由装配点模型与原生 GUI/3D 引擎 |
| 8 | 视觉风格 | **严格 1:1 GHPV 亮色浅蓝经典风格**（浅灰白 Ribbon + 上白下青蓝渐变 3D 视口 + 黑色工程边线 + 构件多色区分），不维护深色主题 |
| 9 | 命令与 AI 扩展 | 借鉴 SolidCraft **“Everything is a Command”**：在 `pv-engine` 建立带 `schemars` JSON Schema 的中央命令注册表，统一驱动 GUI、Undo/Redo、Server API、CLI 与 MCP（含 `screenshot/measure/check_clash` 自检闭环），首版桌面端不内嵌 LLM 密钥 |
| 10 | 视口与服务端无头出图 | 借鉴 SolidCraft 视口三层拆解：`pv-viewport`（含纯 Rust **CPU 软光栅化器**，支持 Linux 无显卡出图与视觉回归 `compare_picture`）+ `pv-viewport-gpu`（`wgpu`）+ `pv-viewport-egui` |
| 11 | 架构治理与工程红线 | 借鉴 SolidCraft **L0→L5 严格 6 层架构 + `cargo xtask layers` 自动化依赖门禁**；`L0~L4` 核心库强制 `unsafe_code = "forbid"` 与零 `unwrap/panic` |

---

## 二、L0 → L5 严格 6 层 Workspace 架构（由 `cargo xtask layers` 强制守卫）

> **硬性规则**：任何 Crate 只允许依赖**更低层（或同层显式允许的兄弟 Crate）**。`L0~L4` 绝对禁止引入 `egui`、`eframe`、`wgpu`、`winit` 等 GUI/GPU 依赖，确保 Linux 无头服务器单命令零污染编译。

```mermaid
flowchart TB
    subgraph L5["L5：应用宿主、GPU 渲染与集成层"]
        Desktop["apps/pv-desktop<br/>1:1 GHPV V2.1 原生桌面端"]
        Server["apps/pv-server<br/>Linux 无头协同/报工/计算服务器 (axum)"]
        Cli["apps/pv-cli<br/>工业流水线 CLI + MCP Server"]
        VpGpu["crates/pv-viewport-gpu<br/>wgpu 渲染管线 + 万管 Instancing + 剖切"]
        VpEgui["crates/pv-viewport-egui<br/>egui 视口画布 + ViewCube + 交互桥"]
        UiKit["crates/pv-ui-kit (Shared)<br/>GHPV 亮色 Ribbon/三段弹窗/属性表/72+图标"]
    end

    subgraph L4["L4：中央引擎与统一命令注册表（Everything is a Command）"]
        Engine["crates/pv-engine<br/>Session / CommandRegistry(schemars) / Undo-Redo / Batch / AI-MCP 动作面"]
    end

    subgraph L3["L3：数据交换、出图、报价与持久化层"]
        Export["crates/pv-export<br/>纯 Rust STEP AP214/AP242(中文树+精简模式) / AC1009 DXF / glTF / Excel"]
        FabQuote["crates/pv-fab-quote<br/>焊缝排版 / WPS-PQR / RT / PWHT / CAPP / 湖阳 14 列报价"]
        Storage["crates/pv-storage<br/>SQLite（材料/标准/焊接节点/自定义件/单价/报工）"]
    end

    subgraph L2["L2：文档拓扑、工程校验与特种内衬层"]
        Model["crates/pv-model<br/>PvDocument / 装配点图 / 主构件链 / 附属件寄生树 / .pvdoc 读写"]
        Calc["crates/pv-calc<br/>GB/T 150 / TSG 21 划类 / 水压静压 / 液位体积 / 规范查询 / 工程门禁"]
        Lining["crates/pv-lining<br/>湖阳 8 大特种内衬工艺 / 加长螺栓 / 玻璃鳞片红线"]
    end

    subgraph L1["L1：几何内核与无头视口核心层"]
        Kernel["crates/pv-kernel<br/>参数化解析内核 + BrepBackend(可选 solidcore) + 体积重心 + BVH 干涉"]
        Viewport["crates/pv-viewport<br/>相机/场景图/剖切爆炸状态 + 无头 CPU 软光栅化器 (screenshot/compare)"]
    end

    subgraph L0["L0：基础数学、单位与国标原表层（零内部依赖）"]
        Geom["crates/pv-geom<br/>双精度数学/坐标系/曲线曲面原语/网格数据结构/物理单位"]
        Standards["crates/pv-standards<br/>HG/T 20592 / NB/T 47021-23 / GB/T 25198 / NB/T 47065.1 官方原表"]
    end

    Desktop --> VpEgui & VpGpu & UiKit & Engine
    Server --> Engine & Viewport
    Cli --> Engine & Viewport
    VpEgui --> VpGpu & Viewport & UiKit
    VpGpu --> Viewport & Geom
    Engine --> Export & FabQuote & Storage & Model & Calc & Lining & Kernel & Viewport
    Export --> Model & Kernel & Standards & FabQuote
    FabQuote --> Model & Calc & Lining & Standards
    Model --> Geom & Standards & Lining
    Calc --> Model & Standards & Geom
    Lining --> Geom & Standards
    Kernel --> Geom & Standards
    Viewport --> Geom & Kernel
```

### 完整 Crate 目录规划（含 `xtask` 工程守卫）

| 层级 | 路径 | 依赖边界 | 核心职责 |
|---|---|---|---|
| **工具** | `xtask/` | 仅工具依赖 | `cargo xtask layers`（强制 L0→L5 依赖门禁）、`cargo xtask check`（全平台 lint + 测试）、`cargo xtask icons` |
| **L0** | `crates/pv-geom` | 无内部依赖 | 物理单位（mm/MPa/℃/kg）、三维变换、回转/锥/椭球数学解析、`CadMesh` 与 `InstanceBatch`、`Aabb` |
| **L0** | `crates/pv-standards` | 仅 `pv-geom` | 从 `vesselcad-rs` 清洗移植的国标/行标官方原表与查询索引（法兰、封头、鞍座 87 条、设备法兰、锻件、材料表） |
| **L1** | `crates/pv-kernel` | L0（可选 `solidcore-*`） | 专用参数化几何生成、万管/螺栓实例阵列生成、解析体积/表面积/重心积分、BVH 3D 干涉与射线拾取、`BrepBackend` trait（Phase 1 M1.4 接入 `solidcore` 评估） |
| **L1** | `crates/pv-viewport` | L0 + `pv-kernel` | 相机控制（高惠左旋/右缩/中移）、6+1 视角、剖切/爆炸/显隐状态机、纯 Rust **CPU 软光栅化器**（服务端无头出图 + `compare_picture` 回归基准） |
| **L2** | `crates/pv-lining` | L0 | 湖阳 8 大特种防腐内衬工艺计算、加长螺栓、衬里排板面积与通气孔红线 |
| **L2** | `crates/pv-model` | L0 + `pv-lining` | `PvDocument` 多装配点搭积木数据结构、四联属性、制造报工状态、`.pvdoc` ZIP/JSON 序列化 |
| **L2** | `crates/pv-calc` | L0 + `pv-model` | GB/T 150.3 初算、TSG 21 划类、水压试验静压叠加、椭球缺液位体积、高惠 9 大车间门禁校验、规范查询 |
| **L3** | `crates/pv-storage` | L0 + `pv-model` | `rusqlite`（bundled）统一存储：用户材料库、自定义焊接节点规则、自定义附属件 JSON 模板、报价单价、报工流水 |
| **L3** | `crates/pv-fab-quote` | L0~L2 | 筒体焊缝一键布置、GB/T 985 非线性焊材、PQR/RT/PWHT、规则驱动 CAPP、湖阳 14 列成本核算与报价模型 |
| **L3** | `crates/pv-export` | L0~L3 | 纯 Rust STEP AP214/AP242（中文 `\X2\...\X0\` + 配管精简模式 + `chardetng/encoding_rs` 防乱码读取）、AC1009 DXF 投影/展开图、glTF/OBJ/STL、Excel 导出 |
| **L4** | `crates/pv-engine` | L0~L3 | `Session` 多文档管理、`CommandRegistry`（`schemars` 自动生成 JSON Schema）、`execute/batch` 事务、无限步 `Undo/Redo` |
| **L5 (Shared)** | `crates/pv-ui-kit` | 仅 `egui`（零业务依赖） | 严格 1:1 GHPV 亮色浅蓝视觉系统：Ribbon 组件、三段式弹窗框架、装配树控件、Property/Value 双列表、中文工业字体与 SVG 图标集 |
| **L5** | `crates/pv-viewport-gpu` | `pv-viewport` + `wgpu` | `wgpu` 硬件渲染管线：上白下青蓝渐变背景、CadMesh + 黑色工程边线双 Pass、万管 GPU Instancing、X/Y/Z 实时剖切着色器 |
| **L5** | `crates/pv-viewport-egui` | `pv-viewport-gpu` + `pv-ui-kit` | 将 `wgpu` 纹理嵌入 `egui` 中央画布、中文 ViewCube 绘制与面点击、3D 管口浮标投影、两点测量标注层 |
| **L5 (App)** | `apps/pv-desktop` | L4 + L5 UI/GPU | `eframe + egui_dock` 1:1 GHPV V2.1 原生桌面主程序（9 大 Ribbon + 多文档 + GHPV View 制造看板） |
| **L5 (App)** | `apps/pv-server` | L4 + `pv-viewport` + `axum` | Linux 无头服务器端：`.pvdoc` 项目托管、无显卡 3D 预览图渲染、车间报工同步、服务端批量估重报价与出图 API |
| **L5 (App)** | `apps/pv-cli` | L4 + `pv-viewport` | 命令行批处理 + **MCP Server**（暴露 `list_commands / describe_command / execute / batch / inspect_tree / measure / check_clash / screenshot / export`） |

---

## 三、核心数据模型与统一命令面（搭积木 + Everything is a Command）

```rust
/// 单台或组合设备文档（.pvdoc ZIP/JSON 包，支持多文档并行打开）
pub struct PvDocument {
    pub schema_version: u32,
    pub id: DocumentId,
    pub meta: ProjectMeta,                // 位号、客户、规范(GB/T 150)、温压、介质、腐蚀裕量
    pub work_mode: WorkMode,              // Design(建模设计) | Workshop(GHPV View 制造报工变绿)
    pub assemblies: Vec<AssemblyPoint>,   // 多装配点（立/卧/任意倾角，支持重叠式换热器）
    pub weld_seams: Vec<WeldSeam>,        // 纵/环焊缝与焊接节点规则引用
    pub lining_spec: Option<LiningSpec>,  // 湖阳 8 大特种内衬配方
    pub custom_parts: Vec<CustomPartDef>, // 随文档携带的 JSON 自定义附属件模板
}
```

- **主构件链（`AssemblyPoint.main_chain`）**：筒体、封头、锥壳、设备法兰、垫片、管板、膨胀节、夹套、虚拟筒体按顺序首尾顺接，改前件长度/直径后全链自动推移重算。
- **附属件寄生树（`MainComponent.attachments`）**：接管、人孔、视镜、鞍座、耳座、支腿、裙座、吊耳、加强圈、管束、折流板、盘管、保温、自定义件全部通过相对坐标寄生于父主构件，父动子随。
- **命令注册表（`pv-engine::CommandRegistry`）**：所有建模、参数修改、批量管口导入、报工变绿、导出操作统一定义为强类型命令 + `schemars::JsonSchema`，自动驱动 GUI 按钮、Undo/Redo、HTTP API 与 MCP 工具面。

---

## 四、双轨内核与万管极速渲染设计

1. **主轨（默认极速）**：
   - 解析式计算所有回转壳体、管板孔阵、换热管、折流板、鞍座下料体积与质心；
   - `pv-viewport-gpu` 对换热管、螺栓螺母、塔盘浮阀启用 **`wgpu` GPU Instancing**（每实例 64B 矩阵 + 颜色/选态 ID），**20,000 根换热管一次 DrawCall，60fps 剖切与抽芯爆炸**；
   - `pv-viewport` 的 **CPU 软光栅化器**让 Linux 无显卡服务器也能在 100ms 内吐出高清设备 PNG 预览图，并支撑自动化视觉回归测试。
2. **可选 B-Rep 轨（`feature = "solidcore-brep"`）**：
   - 通过 `BrepBackend` trait 隔离评估 Apache-2.0 `solidcore`（`solidcore-ops` + `solidcore-ssi` + `solidcore-step`）；
   - 仅在复杂偏心/倾斜接管精确布尔、外部 STEP 导入（配合 `chardetng/encoding_rs` 防 GBK 乱码）及全真 B-Rep STEP AP242 交付时按需启用，不拖慢日常万管交互。

---

## 五、严格 1:1 GHPV V2.1 亮色桌面规范（不维护深色主题）

- **顶栏**：菜单栏（文件/编辑/视图/设置/帮助）+ 快速访问栏 + 右上角 `建模设计 | 车间制造` 模式切换。
- **9 大 Ribbon 页签**：`开始 | 主构件 | 附属件 | 换热器 | 梯子平台 | 料仓 | 储罐 | 球罐 | 输出`（Phase 1 深度打穿核心页签，Phase 2~3 页签以规范置灰/路标提示呈现，零空壳报错）。
- **视口快捷工具条**：缩放适配、7 视角、实体边线/线框/消隐、壳体半透明、X/Y/Z 剖切滑杆、爆炸图滑杆、两点测量、管口位号(TEXT)、重心/液位开关、3D 干涉红线。
- **左栏（元件树）**：`+ 加装配点` + 顶部搜索/计数 + 多级勾选显隐树，与 3D 视口双向联动。
- **中栏（多文档标签 + 3D 视口）**：上白下青蓝渐变背景 + 黑色工程轮廓边线 + 构件多色区分 + 右上角中文 ViewCube + 高惠鼠标习惯（左旋/右缩/中移/滚轮指针缩放）。
- **右栏（模型数据）**：当前选中构件头区（颜色 + 透明度）+ 四联属性（`工程参数 / 内衬与附加 / 重量与物理 / 制造与报工`），改数即算。
- **三段式参数弹窗**：左表单 + 右实时矢量尺寸示意图 + 底部规范查询与计算结果。

---

## 六、从 `vesselcad-rs` 精选清洗移植映射

| 源模块（`vesselcad-rs`） | 目标 Crate（`huyang-pv`） | 移植要求 |
|---|---|---|
| `vessel-standards/src/*` | `crates/pv-standards` | 移植官方原表（HG/T 20592/20615/20623、NB/T 47021~47023、GB/T 25198、NB/T 47065.1-2018 87 条、04-1484）并清零 `unwrap` |
| `vessel-core/src/{compliance,liquid,validation}.rs` | `crates/pv-calc` | 保留核准红线（`1.084*Di²`、气压 `1.10`、`NB/T 47013.2`、水压静压叠加、椭球缺液位、TG/热膨胀门禁） |
| `vessel-fabrication/src/lining_*` | `crates/pv-lining` | 完整迁移 8 大内衬工艺、加长螺栓与玻璃鳞片禁开孔红线 |
| `vessel-fabrication/src/{weld,pwht,inspection,capp,cost/*}` | `crates/pv-fab-quote` | 迁移非线性焊材、PQR、RT、PWHT、湖阳 14 列成本与 5-Sheet 报价数据结构 |
| `vessel-layout/src/{dxf/*,unfold.rs,cam/*,drawing/*}` | `crates/pv-export` | 迁移严格 AC1009 R12 DXF 写入器、展开排板与 MaxRects 套料 |
| `vessel-core/src/{vessel,component}.rs` 与 `vessel-desktop/` | **弃用重写** | 全面重构为自由装配点搭积木模型 + 纯原生 `egui/wgpu` |

---

## 七、Phase 1 ~ Phase 3 施工路线图

### Phase 1（首版深度闭环 MVP）
- **M1.1 底座与架构门禁**：建全 L0~L5 Workspace + `xtask layers` + 零恐慌 lint 配置；跑通 `pv-desktop` 1:1 GHPV V2.1 亮色原生窗口（9 大 Ribbon + 多文档 + 装配树 + 四联属性）与 `pv-viewport` / `pv-viewport-gpu` / `pv-viewport-egui`（青蓝渐变 wgpu 视口 + 黑色边线 + ViewCube + CPU 无头渲染）。
- **M1.2 资产清洗移植与搭积木内核**：移植标准表/公式/8 大内衬/WPS/DXF；打通立/卧/斜容器主构件串联与常用附属件的三段式弹窗建模与实时体积重心计算。
- **M1.3 管壳换热器与万管 GPU Instancing**：打通固定管板 / U 形管换热器向导、管板布管与限定圆校核、折流板/拉杆/防冲板建模、**2 万根换热管 60fps 渲染与抽芯爆炸**。
- **M1.4 工业交付闭环 + `solidcore` 评估 + 服务端/MCP**：打通 BVH 3D 干涉红线、纯 Rust STEP AP214（中文树+精简模式）、AC1009 DXF 出图、湖阳报价导出、GHPV View 制造报工变绿、完成 `solidcore` 3 项基准评估并挂载可选 `solidcore-brep` feature、跑通 `pv-server`（Axum 协同/无头出图/报工同步）与 `pv-cli` MCP Server。

### Phase 2（专项深化）
- 塔器与卧式梯子平台（HG/T 21543、支耳式、10 秒批量 20 层）；立式常压储罐（底板排版 + GB 50341）；自定义焊接节点规则库 + CAPP 工艺过程卡 + 盘管遇管口自动避让 + Wasmtime 插件沙箱。

### Phase 3（重型专项与仿真前处理）
- 球罐全模块（瓜瓣 Excel + 批量预焊件 + GB/T 12337）；料仓模块；绕管换热器；FEA 抽中面降维导出（ANSYS/ABAQUS）与 PDMS/E3D/SP3D 深度接口。
