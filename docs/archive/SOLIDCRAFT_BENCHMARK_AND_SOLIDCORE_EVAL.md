# SolidCraft 架构深度对标与 `solidcore` (Apache-2.0) 融合评估报告

> 对标仓库：`https://github.com/tangency-labs/solidcraft`（MIT OR Apache-2.0）与独立镜像内核 `https://github.com/tangency-labs/solidcore`（Apache-2.0）  
> 调研时间：2026-11-21（基于一手 `Cargo.toml`、`solidcore/Cargo.toml` 及 `xtask/src/main.rs` 源码核验）

---

## 一、SolidCraft 实证架构拆解与可复用清单

| SolidCraft 设计 | 源码实证依据 | PVStudio 吸收方案 | 落地阶段 |
|---|---|---|---|
| **L0→L5 严格分层 + `xtask layers`** | `xtask/src/layers.rs` 自动校验跨层依赖，禁止低层引用 UI/GPU | 引入 `xtask` crate 实现 `cargo xtask layers`，锁死 Linux 无头服务器零 GPU 依赖边界 | Phase 1 (M1.1) |
| **视口三层解耦（含 CPU 软光栅）** | `viewport` (CPU rasterizer) + `viewport-gpu` (wgpu) + `viewport-egui` | 拆分为 `pv-viewport`（无头 CPU 出图/回归测试）+ `pv-viewport-gpu`（wgpu+Instancing）+ `pv-viewport-egui` | Phase 1 (M1.1) |
| **Everything is a Command** | `crates/engine` 统一命令面 + `schemars` JSON Schema 驱动 GUI/CLI/MCP | 设立 `pv-engine` 统一命令注册表，一次编码同时打通 Undo/Redo、GUI、Server API、CLI 与 MCP | Phase 1 (M1.1) |
| **共享 UI Kit 隔离** | `ui-kit / look / theme / panel-layout / ui-text` 零业务依赖独立测试 | 设立 `pv-ui-kit` 承载 经典工业 CAD 亮色 Ribbon、三段式弹窗、两列属性表、装配树与 72+ 图标 | Phase 1 (M1.1) |
| **零恐慌库级安全门禁** | `solidcore` 强制 `unsafe_code = "forbid"` + `unwrap_used/expect_used/panic = "deny"` | `L0~L4` 所有核心业务与几何库启用同等 lint 红线（测试代码豁免），防工业软件崩溃丢图 | Phase 1 (M1.1) |
| **视觉回归与 AI 自检闭环** | `screenshot` + `compare_picture` + `inspect_design` + `measure` | `pv-viewport` 无头渲染 + `pv-cli` MCP 暴露 `screenshot / measure / check_clash / inspect_tree` | Phase 1 (M1.4) |
| **STEP 遗留编码防乱码** | `chardetng` + `encoding_rs` 解码 GBK/Shift_JIS 外部 STEP | 在 `pv-export` 导入外部 STEP（如业主配管模型）时引入同套编码探测 | Phase 1 (M1.4) |
| **WASM 插件安全沙箱** | `craft-plugin-wasm` (Wasmtime + fuel/memory 限额 + 双哈希) | Phase 1 先落地 JSON 规则模板（自定义件/焊接节点），Phase 2 引入 Wasmtime 插件沙箱 | Phase 2 |

---

## 二、`solidcore`（Apache-2.0）纯 Rust B-Rep 内核评估

### 1. 一手源码核验结论
- **独立仓库**：`https://github.com/tangency-labs/solidcore`（已实测可访问），源自 NVIDIA USD BRep / SMLib 的纯 Rust 移植版。
- **许可合规**：**Apache-2.0**（商用友好，只需保留 `LICENSE`、`NOTICE` 与 `ATTRIBUTION.md`，**严禁**混用 SolidCraft 专属的 `LICENSE-BRAND` 品牌与主题资产）。
- **代码质量**：纯 Rust 无 C++ 依赖、支持跨平台与无头编译、`unsafe_code = "forbid"`、`unwrap_used = "deny"`。
- **子模块能力**：
  - `solidcore` + `solidcore-record` + `solidcore-ops`：真实拓扑 B-Rep 实体建模与布尔操作；
  - `solidcore-ssi`：精确曲面-曲面相贯线求解器（可精准处理斜插/偏心接管与筒体/椭圆封头/锥壳相贯）；
  - `solidcore-step`：ISO 10303 Part 21/Part 42 工业级 STEP 双向读写；
  - `solidcore-tess`：带 LOD 的 B-Rep 三角化剖分器。

### 2. 架构风险与“双轨内核”融合策略（避免踩坑）
| 维度 | 风险分析 | PVStudio 决策 |
|---|---|---|
| **编译体积与升级耦合** | `solidcore` 尚在快速演进期（`version = 0.1.0`），直接把全部建模逻辑强耦合进 `solidcore` 会导致编译耗时激增与 API 变动风险 | **隔离为可选后端 Trait (`BrepBackend`) + Feature Gate (`solidcore-brep`)**，放在 `L1/L3` 边界之后，业务层绝不直接引用 `solidcore` 内部类型（借鉴 SolidCraft `xtask/solidcore-paths.txt` 守卫） |
| **万根换热管与螺栓性能** | 通用 B-Rep 对 20,000 根管子逐根建模必然卡顿，无法满足“数秒内构建 2 万根换热管”的工业性能目标 | **强制双轨分流**：壳体/封头/常规接管/万管阵列/螺栓默认走**专用参数化解析几何 + GPU Instancing**；仅在**复杂偏心斜插相贯布尔、导入外部 STEP 零件、或需要全真 B-Rep STEP AP242 交付**时按需触发 `solidcore` 轨道 |
| **Phase 1 实证门禁** | 在 M1.4 阶段跑 3 个实机基准测试后再决定默认开启还是按需切换：①DN1200 筒体+偏心45°斜接管 B-Rep 布尔耗时与破面检测；②`solidcore-step` 导出文件在 FreeCAD/SolidWorks 中开箱验证；③中文零件名 `\X2\...\X0\` 兼容性 | 未通过三项门禁前，默认走自研解析式 `StepWriter`，确保 Phase 1 交付零阻塞 |

---

## 三、SolidCraft 产品功能全量盘点（49 功能域 / 825 条命令）与 PVStudio 吸收矩阵

> 基于一手拉取的 `tangency-labs/solidcraft` 官方 `docs/features.md`（1,073 行，49 个功能分区，共 825 条已注册命令）。

### 1. SolidCraft 全部 49 个功能域全景概览
- **通用造型类（238 条）**：`Sketch`（135）、`Solid modelling`（37）、`Surfaces`（19）、`Construction geometry`（24）、`Sheet metal`（16）、`Plastic parts`（7）
- **装配与运动类（94 条）**：`Components`（32）、`Assembly joints`（19）、`Motion`（11）、`Occurrence`（8）、`Contact`（7）、`Assembly/BOM`（6）、`Frame 型钢`（6）、`Standard Parts`（5）
- **参数化与版本类（50 条）**：`Timeline`（22）、`Parameters`（13）、`Configurations`（9）、`Edit/Checkpoint`（5）、`Expr`（1）
- **二维工程图类（125 条）**：`drawing.*`（多页签、图框/Logo 模板、自动球标件号、明细表、修订云/版本表、注释标注、矢量打印）
- **检验、测量与视觉渲染类（151 条）**：`render.*`（65）、`view.*`（46）、`Inspect`（21）、`appearance.*`（10）、`pointcloud.*`（6）、`explode.*`（4）
- **文档、生态与效率类（167 条）**：`Files`（26）、`panel.*`（25）、`browser.*`（12）、`tab.*`（10）、`plugin.*`（9）、`canvas.*`（8）、`material.*`（8）、`diagnostics.*`（8）、`settings.*`（7）、`storage.*`（7）、`select.*`（6）、`document.*`（6）、`layout.*`（5）、`model.*`（5）、`note.*`（4）、`doc.recovery`（4）、`ui.*`（4）、`library.*`（3）、`body.*`（3）、`engine.*`（2）、`selection.*`（2）、`face.*`（1）、`mesh.*`（1）

### 2. 最值得 PVStudio 直接吸收的 10 大“降维打击”级产品功能

| # | SolidCraft 标杆功能 | 对应压力容器制造真实场景 | PVStudio 吸收方案 | 排期 |
|---|---|---|---|---|
| 1 | **净距与可达性检查** (`inspect.clearance` / `accessibility`) | 不仅查“碰没碰到”，还查管口距焊缝是否 ≥50mm、法兰螺栓扳手拆装空间是否够 | 升级 3D 干涉模块：同时支持**硬碰撞红线 + 最小安全净距(Clearance)黄线 + 扳手/人孔检修包络** | **Phase 1 (M1.4)** |
| 2 | **自动崩溃恢复与命名检查点** (`doc.recover` / `edit.checkpoint`) | 工程师画复杂换热器/报价改方案最怕崩了丢图，或对比两套方案 | `.pvdoc` 自动定时暂存恢复 + 一键打检查点快照（如“初版报价方案”/“业主升压修改版”）随时回退 | **Phase 1 (M1.1)** |
| 3 | **快捷命令面板与外观格式刷** (`ui.palette` 按 `S` / `appearance.copy/paste` / `view.ambient_occlusion`) | 9 大 Ribbon 按钮极多，老手靠键盘搜命令效率翻倍；批量统一同类构件颜色；AO 让亮色模型极具实体层次感 | 桌面端内置按 `S` 呼出中文命令搜索板 + 构件颜色/透明度格式刷 + wgpu 屏幕空间环境光遮蔽(SSAO) | **Phase 1 (M1.1~1.2)** |
| 4 | **三维审图批注便签** (`note.add/list/update`) | 支持在 3D 元件上挂载图文/校审意见，厂内校核/业主提资直接钉在 3D 管口上 | 在 `.pvdoc` 节点增加空间批注锚点，支持桌面与 `pv-server` 协同查看/销项 | **Phase 1 (M1.4)** |
| 5 | **批量多视角高清出图** (`render.batch`) | 报价方案书/投标书需要自动生成设备等轴测+三视图+半剖+爆炸 4~6 张高清配图 | 基于 `pv-viewport` CPU/GPU 渲染器一键批量导出整套投标/交付高清视图 | **Phase 1 (M1.4)** |
| 6 | **内置 2D 工程图模型** (`drawing.*`：多页签/球标/明细表/修订栏/模板) | 传统只能瞎盲导 DXF 再去 AutoCAD 里看；内置图纸模型可所见即所得预览总图、管口表、技术特性表与球标件号 | 在 `pv-export` 升级内部 `DrawingSheet` 模型，桌面端实时预览图纸并一键同源导出 **AC1009 DXF + PDF** | **Phase 1.5~Phase 2** |
| 7 | **全局参数表达式 + 系列配置变体表** (`parameters.*` / `config.*` / `parameter_variants`) | 客户一次询价 5 台同结构不同直径储罐（DN800~DN2000）或联动修改设计压力重算全机 | 文档级变量表（如 `Di`, `Pd`, `CA`）+ 配置族表，一键切换规格并横向对比重量与 14 列报价 | **Phase 2** |
| 8 | **客户简图底图校准描图** (`canvas.insert` / `canvas.calibrate`) | 报价阶段客户只发来模糊 PDF/微信截图，需快速照图建 1:1 三维模型估重 | 在 3D 视口参考平面贴入客户图纸，标定两点实际尺寸后直接对照搭积木建模 | **Phase 2** |
| 9 | **型钢框架库 + 钣金展开规则** (`frame.*` / `sheet.*`) | 塔器/卧式梯子平台钢结构（槽钢/角钢/H型钢）、鞍座/支腿型钢、锥壳/肋板 K 因子精准展开 | 赋能 Phase 2 梯子平台模块（型钢库+端盖）与车间下料展开模块（折弯表 + DXF 展开） | **Phase 2** |
| 10 | **实体版本比对 + 点云质检偏差** (`inspect.compare` / `pointcloud.deviation`) | 对比前后两版图纸改动了哪几个管口；未来对接车间三维激光扫描做成品出厂形位公差检验 | 版本 3D 差异高亮（增绿/删红/改黄）与可选点云偏差色谱分析 | **Phase 3** |

---

## 四、坚决不抄袭 SolidCraft 的 3 条边界
1. **不抄草图+特征时间线**：坚持「装配点 → 主构件首尾顺接 → 附属件寄生树」压力容器领域建模范式，保证建模效率快于通用 CAD 10~100 倍。
2. **不把万级阵列塞进 B-Rep**：换热管、螺栓螺母、塔盘浮阀永远走解析参数 + GPU Instancing。
3. **不丢弃专用国标工程图引擎**：SolidCraft 的 `drawing.*` 很多标注项仍在规划中（planned），我们的 **AC1009 DXF 制造图、焊缝展开排板、管口表、法兰详图**坚持以 `vesselcad-rs` 清洗移植引擎为核心，吸收 SolidCraft 的多页签/球标/模板抽象模型。
