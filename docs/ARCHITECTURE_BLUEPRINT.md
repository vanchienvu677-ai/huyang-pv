# PVStudio (`huyang-pv`) 总体软件架构蓝图（V3.3 最终定稿）

- **版本基线**：`v2.3.0`（Rust 2024 Edition，`resolver = "3"`，现行 18 成员 → 解耦收口后约 20 成员）
- **修订日期**：2026-11-28（经三路多代理对抗审核，完成部门编制务实收口与长期升级接口定型）
- **目标平台**：macOS（Apple Silicon 优先）｜ Windows x64 ｜ Linux 无头服务器端
- **配套文档**：[文档总索引](./README.md) ｜ [深度解耦实施方案](./ARCHITECTURE_DECOUPLING_PLAN_2026-11-27.md) ｜ [代码与工程审核报告](./AUDIT_REPORT_2026-11-27.md) ｜ [API 与 MCP 契约](./API_AND_MCP.md) ｜ [高惠PV 对标矩阵](./GAOHUI_PV_RESEARCH_MATRIX.md)

## 一、15 项核心架构决策（唯一架构基准）

| # | 架构维度 | 锁定决策 |
| :---: | :--- | :--- |
| 1 | **工作区形态（外粗内细）** | 单仓库纯 Rust Workspace，严格执行 **L0 → L5 六层单向依赖**，由 `cargo xtask layers`（升级 `cargo metadata` 传递依赖图校验）自动守卫；避免 crate 过碎，仅新设 **`pv-ai`** 与 **`pv-ext`** 两个无头部门（内部按子目录严格隔离，预留未来裂变口） |
| 2 | **原生桌面栈** | `egui 0.37`（`eframe` + `egui-wgpu`）+ 原生 `wgpu 30`，零 WebView，支持 20,000+ 换热管 GPU Instancing 与 6 平面实时剖切 |
| 3 | **3D 几何与 B-Rep 边界** | **主轨**：纯 Rust 参数化解析几何 + `SharedMesh`/`SharedInstances` 零拷贝 COW + `Bvh` 拾取；**B-Rep 轨**：`SolidCore` 建模/布尔/三角化收口在 L2 `pv-kernel::brep`（最外层包 `catch_unwind` 防第三方 panic 杀进程），L3 `pv-export` 仅在 `solidcore-brep` feature 下保留 `solidcore-step` 写出胶水 |
| 4 | **2D 图元单真源** | L0 `pv-geom::drafting` 定义 `CadLayer { Builtin(BuiltinLayer), Custom(LayerId) }`（4 字节 `Copy` + `DrawingSheet.layer_table` 驻留表，原生 `Serialize/Deserialize` 且外部 DWG 无损往返）、`Entity2D`（含 `pick_tag: Option<u64>`）与 `LayerMask`；L5 `pv-ui-kit::canvas_2d` 在 `f64` 空间完成相机平移缩放再降 `f32` 绘制，消除大坐标抖动 |
| 5 | **存储策略（File-First）** | **桌面端无项目库、不引入数据库（零 SQLite / 零 C 库依赖）**：单台设备为独立 `.pvdoc` / `.ghpv` 文件；`pv-storage` 预埋容器魔数嗅探（`{` = v1 JSON，`PK\x03\x04` = v2+ ZIP 容器）、`major.minor` 版本与 `#[serde(flatten)] extra` 未知字段保活 |
| 6 | **安装目录与用户数据隔离** | 在 `pv-storage` 统一建立 `AppPaths` 模块，**严禁将配置、企业库、备份和日志写死在程序相对路径**；全部路由至系统标准用户目录（Windows `%APPDATA%`/`%LOCALAPPDATA%\PVStudio`、macOS `~/Library/Application Support/PVStudio`、Linux `$XDG_DATA_HOME/pvstudio`），确保 `.app` 与 `Program Files` 覆盖升级零数据丢失 |
| 7 | **跨机协作与崩溃恢复** | `atomic_fs` 使用 `{hostname_hash}_{pid}_{uuidv7}.tmp` + `sync_all()` + Windows 退避重试；`.pvdoc` 头部固化 `doc_uuid`，本地私有目录按停手 5~10 秒写一致态崩溃恢复快照；`.pvedb` 损坏先原样备份并锁定只读保护，未来多人共享 NAS 时再按需演进目录分片 + `blake3` 乐观并发 |
| 8 | **标准演进与历史可复现** | L0 `pv-standards` 保持编译期静态只读，预留三层只读叠加注册表接口（内置国标 < 企业扩展 < 单文件覆盖，显式标 `provenance`）；`.pvdoc` 固化 `baseline_snapshot`（`app_version`、`standards_bundle_sha256` 与关键查表/结果摘要），打开旧文件遇标准升级默认进**基线锁定预览态**，禁止静默漂移 |
| 9 | **L1 纯净与双语键名规范** | `pv-model` 仅承载纯领域数据结构（允许轻量查 L0 只读真值表，**严禁 `std::fs` I/O 与多构件合规审计**），`presets` 先以可选 feature 管理；`PvDocument` 按子树拆 `Arc`、固化 `coordinate_convention`（方位/标高基准）；**所有新增内部字段与扩展键名统一用稳定英文代号**，中英文仅在 UI 与出图渲染层映射（为双语/ASME 出口设备铺路） |
| 10 | **L4 纯文档原语 + CoW 事务** | L4 `EngineCommand` **只保留纯文档变更原语**（剥离导出与 AI 规划变体），通过强类型 `try_dispatch -> Result<CommandOutcome, EngineError>` 执行；`BatchTransaction` 采用 **Copy-on-Write 草稿提交**（隔离 `staged: PvDocument` 零副作用，全成功一次性提交并仅触发 1 次 `rebuild_scene`，滑块输入支持 Undo 合并） |
| 11 | **L5 无头双部 + 薄桌面壳** | L5 无头共享层精简收口为 **`pv-ai`**（内分 `planner/`、`runtime/`、`ingest/`）与 **`pv-ext`**（内分 `mcp/`、`plugins/`），纳入 `xtask::is_headless_critical` 禁 GUI/GPU，对外提供 `AppCommand` 统一封装；`pv-desktop` 拆为 5 个子状态顶层解构 + 自由函数最小借用传参 |
| 12 | **主线程 50ms 铁律与防乱序** | 凡耗时可能超 50ms 的重活（复杂 B-Rep 布尔、整套交付包导出、大图 DXF、大文件解析、AI 请求、定时备份）一律走带进度条与 `CancellationToken` 的后台管线（**Revision-Stamped Job Pipeline**），主线程严格丢弃 `result.revision < current_revision` 迟到结果 |
| 13 | **跨平台字体与签发拦截门** | 随包内置可商用开源工程字体栈，在 `pv-ui-kit` 与 `pv-export` 共享 `hztxt.shx (0.7)` 宽度系数表；DXF R12 严格转码 GBK 与 `%%c`/`%%p`/`%%d`；`pv-export` 前置**签发拦截门**（未闭合 `TBD`/`None` 仅允许带草稿水印导出，支持结构化工程豁免留痕） |
| 14 | **纵深安全与可观测性** | `pv-ext` 本地 MCP 优先使用 OS 命名 IPC（macOS/Linux `0700` UDS、Windows 绑定当前用户 SID DACL 的 Named Pipe）与 `ReadOnly` / `MutatingUndoable` / `SideEffect` 三级权限；子进程插件/ACP 强制 `env_clear()` + Windows Job Object / macOS `sandbox-exec`；全链路接入 `tracing` + `op_id` 滚动脱敏日志与“一键导出脱敏诊断包” |
| 15 | **视觉、红线与商业化演进** | 经典工业 CAD 亮色浅蓝风格；全仓 `unsafe_code = "forbid"`，clippy 零 `unwrap`/`expect`/`panic`/`todo`/`unimplemented`/`dbg_macro`；`pv-server` 仅在多工位报工/100+ 台台账阶段按需启用 SQLite WAL；商业内网发布预留独立 Ed25519 离线签名许可模块（`.pvlic`）并剥离 Release 调试符号 |

## 二、L0 → L5 总体分层架构图（20 Crate 目标稳态；虚线节点为 `[规划中]`）

```mermaid
flowchart TB
    classDef planned stroke-dasharray: 5 5,stroke:#64748b,fill:#f8fafc,color:#334155

    subgraph L5_APP["L5：薄应用壳层（桌面 / 服务端 / 命令行）"]
        Desktop["apps/pv-desktop<br/>eframe 原生工业 CAD 工作台<br/>5 子状态顶层解构 + 自由函数 + 后台任务 + 诊断包"]
        Server["apps/pv-server<br/>Linux 无头协同/报工/出图 HTTP 服务"]
        Cli["apps/pv-cli<br/>批处理流水线 / AI Bench / stdio MCP"]
    end

    subgraph L5_GUI["L5：桌面渲染与共享 UI"]
        VpEgui["crates/pv-viewport-egui<br/>egui 3D 视口画布 / ViewCube / 标注"]
        VpGpu["crates/pv-viewport-gpu<br/>wgpu 管线 / 万管 Instancing / 剖切"]
        UiKit["crates/pv-ui-kit (仅允许依赖 pv-geom)<br/>亮色主题 / 图标 / f64 Canvas2D 渲染器"]
    end

    subgraph L5_HEADLESS["L5：精简无头共享层 [规划中]（零 GUI/GPU，内部模块化预留裂变口）"]
        PvAi["[规划中] crates/pv-ai（合并原 planner + runtime）<br/>src/planner/ + src/runtime/ + src/ingest/"]:::planned
        PvExt["[规划中] crates/pv-ext（合并原 mcp + plugin）<br/>src/mcp/(UDS/NamedPipe) + src/plugins/(JobObject/沙箱)"]:::planned
    end

    subgraph L4["L4：纯文档中央引擎（单向无同层互依，只含文档变更原语）"]
        Engine["crates/pv-engine<br/>PvEngine / DocumentTab(doc_revision) / try_dispatch<br/>CoW BatchTransaction / 64步子树Arc Undo / 注册表"]
    end

    subgraph L3["L3：无头领域引擎（同层严格正交，禁止互依）"]
        Viewport["crates/pv-viewport<br/>轨道相机 / 剖切爆炸状态机 / CPU 软光栅"]
        Storage["crates/pv-storage<br/>AppPaths / atomic_fs / PvDocContainer / .pvedb / 崩溃恢复 / safe_zip"]
        FabQuote["crates/pv-fab-quote<br/>焊缝提取 / 焊材 / PQR-RT-PWHT / CAPP / BOM / 14 列报价"]
        Export["crates/pv-export<br/>STEP(+solidcore-step) / DXF R12 / DWG R2018 / FEA / PDMS / 交付包"]
    end

    subgraph L2["L2：参数化几何内核与规范校核"]
        Kernel["crates/pv-kernel<br/>参数化双表示 / 增量缓存 / SolidCore B-Rep(catch_unwind) / 拾取与干涉"]
        Calc["crates/pv-calc<br/>GB/T 150-2024 / TSG 21 / 储罐球罐料仓 / 塔器吊耳 / 焊评审计 / DRC"]
    end

    subgraph L1["L1：纯领域模型与特种防腐内衬（零磁盘 I/O）"]
        Model["crates/pv-model<br/>PvDocument(doc_uuid/datum/baseline_snapshot/子树Arc) / DesignSpec / presets(feature)"]
        Lining["crates/pv-lining<br/>8 大特种防腐内衬工艺 / 螺栓加长 / 衬里面积与禁开孔红线"]
    end

    subgraph L0["L0：基础数学、2D 矢量 IR 与国标原表（零内部依赖）"]
        Geom["crates/pv-geom<br/>单位制 / SharedMesh & Bvh / drafting(CadLayer + LayerTable + pick_tag)"]
        Standards["crates/pv-standards<br/>国标/行标/企标只读原表 + 未来三层叠加注册表接口"]
    end

    Desktop --> VpEgui & VpGpu & UiKit & PvAi & PvExt & Engine & Export
    Server --> Engine & Storage & FabQuote & Export & Viewport
    Cli --> Engine & PvAi & PvExt & Storage & Export & Viewport
    VpEgui --> VpGpu & UiKit & Viewport & Kernel & Model & Geom
    VpGpu --> Viewport & Kernel & Model & Geom
    UiKit --> Geom
    PvAi --> Engine & Storage & Calc & Model
    PvExt --> Engine & Storage
    Engine --> Viewport & Storage & Kernel & Calc & Model & Lining & Geom
    Viewport --> Kernel & Model & Geom
    Storage --> Model
    FabQuote --> Kernel & Calc & Model & Lining & Standards & Geom
    Export --> Kernel & Calc & Model & Lining & Standards & Geom
    Kernel --> Model & Standards & Geom
    Calc --> Model & Lining & Standards & Geom
    Model --> Standards
    Lining --> Geom
```

## 三、Workspace 模块边界与职责矩阵（20 成员稳态）

> 口径说明：下表明确区分 **`现行`**（v2.3.0 已落地）与 **`[规划中]`**（待按解耦路线图施工或按业务信号按需启用的预留接口），防止多 AI 并行开发将规划接口误判为现行代码。

| 层级 | Crate / App | 当前状态 | 核心职责与禁止边界 |
| :---: | :--- | :---: | :--- |
| **Tool** | `xtask` | 现行（增强门禁 **`[规划中]`**） | 现行：`layers` / `ci` / `metrics` / `bump`；**`[规划中]`**：`cargo metadata` 传递依赖校验、旧 API 棘轮与 feature 矩阵检查 |
| **L0** | `pv-geom` | 现行（`drafting` **`[规划中]`**） | 现行：三维数学、`SharedMesh`/`SharedInstances`/`Bvh`、`mesh_io`；**`[规划中]`**：下沉 `drafting`（`CadLayer`/`LayerTable`/`Entity2D`/`DrawingSheet`/`LayerMask`/`pick_tag`）；零内部依赖 |
| **L0** | `pv-standards` | 现行（叠加注册表 **`[规划中]`**） | 现行：国标/行标/企标静态只读表（零内部依赖）；**`[规划中]`**：三层只读叠加注册表（`Overlay Registry`）与 `standards_bundle_sha256` 指纹接口 |
| **L1** | `pv-model` | 现行（净化与升级字段 **`[规划中]`**） | 现行：`PvDocument`、`DesignSpec`、`EnterpriseDatabase`、预置模板；**`[规划中]`**：剥离磁盘 I/O 与审计、`presets` feature 化、子树 `Arc`、`doc_uuid` / `coordinate_convention` / `baseline_snapshot` 与英文代号键名规范 |
| **L1** | `pv-lining` | 现行 | 8 大特种防腐内衬工艺、排板面积、翻边加长螺栓与检漏孔红线 |
| **L2** | `pv-kernel` | 现行（`catch_unwind` **`[规划中]`**） | 现行：参数化几何、节点增量缓存、`SolidCore` B-Rep、万管实例化、射线拾取与 3D 净距；**`[规划中]`**：`brep` 外层 `catch_unwind` 保活 |
| **L2** | `pv-calc` | 现行（迁入焊评审计 **`[规划中]`**） | 现行：GB/T 150-2024 / TSG 21 / 储罐球罐料仓 / 绕管 / 塔器风震 / 吊耳 / SW6 核对 / DRC；**`[规划中]`**：迁入企业焊评与持证审计 |
| **L3** | `pv-viewport` | 现行 | 轨道相机、7 视角、6 平面剖切/爆炸状态机、CPU 软光栅；严禁依赖同层 L3 |
| **L3** | `pv-storage` | 现行（目录隔离/容器/SQLite **`[规划中]`**） | 现行：`.pvdoc`/`.ghpv` 读写、`WorkspaceStore`、`template_store`、`correction_store`、`safe_zip`；**`[规划中]`**：`AppPaths` 用户目录隔离、`atomic_fs` 跨平台退避、`PvDocContainer` 魔数嗅探、`.pvedb` 迁入与损坏保护、崩溃恢复、按需分片与服务端 `sqlite` 轨道 |
| **L3** | `pv-fab-quote` | 现行 | A~E 类焊缝抽取、焊材定额、NDT/PWHT、CAPP、标准化 BOM、14 列报价（缺单价标 TBD） |
| **L3** | `pv-export` | 现行（feature 化与签发门 **`[规划中]`**） | 现行：STEP、DXF R12、DWG R2018、FEA、PDMS、HTML 3D；**`[规划中]`**：格式 feature 化、仅留 `solidcore-step`、纯参数详图入口、DXF GBK 严格转码与**签发拦截门**；严禁依赖同层 L3 |
| **L4** | `pv-engine` | 现行（强类型与 CoW **`[规划中]`**） | 现行：`PvEngine`、`DocumentTab`、64 步 Undo/Redo、`EngineCommand` 与注册表；**`[规划中]`**：剥离导出/AI 为纯文档原语、`try_dispatch -> Result`、CoW `BatchTransaction` 与滑块 Undo 合并 |
| **L5 (Headless)** | `pv-ai` | **`[规划中]`**（新增 1/2） | 无头 AI 建模与运行时（纳入 `is_headless_critical`）：内分 `planner/`、`runtime/`、`ingest/` 子模块，意图编译为 `Vec<EngineCommand>` 喂给 L4 |
| **L5 (Headless)** | `pv-ext` | **`[规划中]`**（新增 2/2） | 无头外部扩展与桥接（纳入 `is_headless_critical`）：内分 `mcp/`（OS 命名 IPC + 三级权限 + 唤醒闭包）与 `plugins/`（`env_clear` + Job Object / `sandbox-exec` 沙箱） |
| **L5 (Shared UI)** | `pv-ui-kit` | 现行（`canvas_2d` **`[规划中]`**） | 现行：亮色工业 CAD 主题、矢量图标、工程示意图；**`[规划中]`**：`f64` 视图变换 `canvas_2d` 统一渲染器与开源工程字体度量表；门禁仅允许依赖 `pv-geom` |
| **L5 (GPU/UI)** | `pv-viewport-gpu` / `pv-viewport-egui` | 现行 | `wgpu` 硬件管线（`buffers.rs`/`pipelines.rs`/`shaders/*.wgsl`）、4x MSAA、万管 Instancing、6 平面剖切与 egui ViewCube/标注桥 |
| **L5 (App)** | `pv-desktop` / `pv-server` / `pv-cli` | 现行（桌面减重 **`[规划中]`**） | 现行：桌面工作台、无头 HTTP 服务、CLI/MCP；**`[规划中]`**：桌面端 5 子状态顶层解构、自由函数面板、50ms 后台任务管线与 `tracing` 脱敏诊断包 |

## 四、【规划中】未来升级预留接口总表

以下接口在架构层已完成边界定义与位置预留，当前处于 **`[规划中]`** 状态，按阶段或真实业务触发信号逐步落地，不在现行 v2.3.0 中提前过度实现：

| 预留接口 / 能力 | 归属模块 | 状态 | 触发条件 / 实施阶段 |
| :--- | :--- | :---: | :--- |
| **`CadLayer` + `LayerTable` + `pick_tag`** | `pv-geom::drafting` | `[规划中]` | Phase 1 落地，为外部 DWG 无损往返与未来 2D 交互拾取留口 |
| **`AppPaths` 系统用户目录隔离** | `pv-storage::app_paths` | `[规划中]` | Phase 1 落地，为 macOS `.app` 与 Windows `Program Files` 正式发版升级铺路 |
| **`PvDocContainer` 魔数嗅探与 `major.minor` 演进** | `pv-storage::pvdoc` | `[规划中]` | Phase 1 预埋嗅探与 `extra` 保活；未来内嵌大图/附件时平滑升 ZIP 容器 |
| **`Revision-Stamped` 后台重计算与取消管线** | `pv-engine` / `pv-desktop` | `[规划中]` | Phase 2 落地，保障复杂布尔、整套导出与定时备份不卡主线程 |
| **`tracing` 全链路日志 + 一键脱敏诊断包** | 全仓 + `pv-desktop` | `[规划中]` | Phase 2 落地，解决离线内网现场排障 |
| **出图签发拦截门 + 结构化工程豁免（Waiver）** | `pv-export` / `pv-model` | `[规划中]` | Phase 2 落地，阻断未闭环 `TBD` 流出正式图纸 |
| **`Overlay Registry`（国标/企标/单文件三层叠加）** | `pv-standards` / `pv-storage` | `[规划中]` | Phase 3 / 客户需无代码扩展自定义材料与企标件时启用 |
| **`.pvdoc` `baseline_snapshot` 标准指纹防漂移** | `pv-model` / `pv-calc` | `[规划中]` | Phase 3 落地，保障跨大版本升级老图纸结果可复现 |
| **内部字段英文代号键名 + 中英双语显示映射** | `pv-model` / `pv-ui-kit` / `pv-export` | `[规划中]` | 新字段即刻遵循；历史键名在出口/ASME 双语需求时平滑迁移 |
| **`.pvedb` 目录分片 + `blake3` 乐观并发（OCC）** | `pv-storage::enterprise_store` | `[规划中]` | 3~10 人小团队共用 NAS/群晖目录编辑企业库时触发 |
| **SQLite WAL 单文件服务端仓储（`sqlite` feature）** | `pv-storage::sqlite` | `[规划中]` | `pv-server` 上线多工位车间并发报工或 100+ 台项目台账时触发 |
| **Ed25519 离线签名许可（`.pvlic` / 加密狗）** | 独立薄授权模块（L5） | `[规划中]` | 商业正式对外发版与区分桌面/无头服务端许可时触发 |

## 五、核心质量保障、可观测性与升级演进

> 口径说明：本节描述的是**目标态**质量保障要求。截至 `origin/main@0825220`，现行落地项仅有根 `Cargo.toml` 红线、clippy 零违禁、`xtask layers`（手写解析器，已覆盖 `dev-dependencies` / `target.*` / `package` 改名三类绕过）与单平台 CI（`.github/workflows/ci.yml` 仅 `ubuntu-latest`，两个 job）；其余标注 **`[规划中]`** 的条目与 §三状态列一致，按解耦路线图分阶段落地。

1. **静态与自动化门禁**：
   - 根 `Cargo.toml` 强制 `unsafe_code = "forbid"`，clippy 零 `unwrap`/`expect`/`panic`/`todo`/`unimplemented`/`dbg_macro`（逐步治理 `indexing_slicing`）；
   - **`[规划中]`** `xtask layers` 升级为基于 `cargo metadata` 校验传递依赖与 `[dev-dependencies]`，并在重构过渡期启用旧 API 调用计数**棘轮门禁**；
   - **`[规划中]`** `xtask ci` 遇 `Cargo.toml` / `xtask` / `pub trait` / feature 定义改动强制全量测试 + `--no-default-features` 特征矩阵检查。
2. **跨平台测试与供应链护栏**：
   - **`[规划中]`** CI 由现行单平台扩展至 `macos` + `linux` + `windows-latest`（重点验证 `AppPaths`、`atomic_fs` 占用重试、Job Object、Named Pipe 与中文长路径；`windows-latest` 基础流水线为 Phase 0 的验收项）；
   - 建立 `insta` 命令注册表/MCP 契约快照、历史 `.pvdoc`/`.ghpv` 向前兼容样本库、2D IR / 3D 剖视黄金图、夜间畸形文件 Fuzz 语料库与 2 万管性能回归基准；
   - 为上游 `solidcore` 维护私有只读镜像并按需在 Release CI 执行 `cargo vendor` 与 `cargo deny`。
3. **运行期可观测性与商业发版**：
   - 全链路接入 `tracing` + `op_id` 滚动脱敏日志 + UI 心跳看门狗（>3s 记录卡顿）+ 桌面端“一键导出脱敏诊断包”；
   - Release 构建剥离调试符号；商业内网发布通过独立离线授权模块（Ed25519 `.pvlic` / 加密狗）解耦校验。
4. **落地路线**：具体 3 阶段拆单、独立 Worktree 施工纪律与验收标准（DoD）见 [ARCHITECTURE_DECOUPLING_PLAN_2026-11-27.md](./ARCHITECTURE_DECOUPLING_PLAN_2026-11-27.md)。
