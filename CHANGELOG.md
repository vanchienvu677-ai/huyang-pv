# 变更日志（Changelog）

本项目遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/) 与语义化版本规范，记录 **PVStudio** 各版本的核心演进、架构重构与缺陷修复。

## [Unreleased]

### 跨层性能优化、渲染拆分与水密/多剖面修复（PR #61）
- **内核空间索引与增量缓存加速**：在 `pv-geom` 新增 `Bvh`/`MeshBvh` 与多槽 `SharedInstances` 空间缓存；`clearance.rs` 接入 BVH 双树剪枝；`pv-kernel` 优化开孔依赖局部缓存签名与 BVH 射线拾取（`3E-128` 52 零件 / 13,999 管实测：冷建 `8.65 ms`、命中编辑 `0.17 ms`、100 射线 `6.05 ms`）。
- **开孔壳体与法兰环全水密闭合**：修复 `perforated.rs` 接缝同步与边界一致单列合并及 `primitives.rs` 桥接带法兰 `rad_segs` 径向分段，实现 `3E-128` 全部 52 零件 `is_closed_solid() == true` 且压低不必要高面数。
- **CPU/GPU 渲染模块拆解与性能提速**：从 `pv-viewport` 拆出 `raster.rs`/`raster_tri.rs` 并落地条带并行软光栅与管束 8 边 LOD（`960×600` 提速 `4.41×`、`1600×1000` 提速 `4.25×`）；从 `pv-viewport-gpu` 拆出 `buffers.rs`/`pipelines.rs`/`shaders/cad.wgsl`，采用单调 `uid` 消除 GPU 缓冲池 ABA 碰撞，新增 `fs_stencil_reset()` 与 `fs_section_fill` 的 `@builtin(frag_depth)` 修复多平面嵌套剖切缺口。
- **桌面端多标签 `tab_uid` 绑定与控制桥安全加固**：将 AI 撤销卡、属性草稿、控件 `id_salt`、工程弹窗缓存全面迁移至稳定 `DocumentTab::tab_uid`；`control_bridge.rs` 与 `pv-cli mcp` 落地 256-bit 随机 Bearer Token、Host 白名单与 Origin 校验。
- **安全边界、工程门禁与架构基线定稿**：`pv-storage` 新增 `safe_zip.rs` 防 Zip 炸弹配额并在 `.docx`/`.xlsx`/`.ghpv` 解析接入；`pv-export` DXF 增加几何合法性自检；`pv-kernel` 新增 `solidcore_oracle` 8 项 B-Rep 精度基准；`xtask` 新增按变更路径剪枝测试指令 `ci`；定稿全面审核报告 v2.0、总体架构蓝图 V3.3 与深度解耦演进方案 v1.3。

### 工程合规修复、标准件原表与人孔建模（PR #62 ~ #73，2026-11-28 ~ 11-29）
- **TSG 21 划类改为官方图查图判定**（PR #73）：废除按 pV 阈值套用的旧口径；`pv-standards` 新增 `tsg21_chart` 单一真源（TSG 21-2016 附件 A 图 A-1/A-2 分界折线，按官方 PDF 含 2021 年修改单 400 dpi 数字化定版），`pv-calc` 逐腔查图并在判定理由中附分界段溯源。旧口径系统性偏高划类（0.7 MPa×100 m³ 曾误判Ⅲ类，现判Ⅱ类）。
- **外压校核降级为未校核并阻断签发**（PR #72，审核 P0-3）：`VacuumStabilityResult` 新增 `normative_check`（旧工程文件默认兼容），GB/T 150.3 A→B 图算法接入前恒为未校核；计算书 Markdown/HTML 与桌面端四处渲染同步降级，物理稳定也不再签发「合规通过」。
- **PWHT 判定改多态枚举**（PR #72，审核 P0-2）：`gb150_pwht_rule` 取代 `gb150_pwht_threshold_mm`，32 mm 档改显式白名单，未收录牌号一律 `Unknown`（待人工核定）；报价引擎逐条登记待核定告警，企业库审计对未知牌号强制不通过。GB/T 150.4-2024 表 4 全表数值因原件为扫描件未录入，留待人工签核。
- **衬氟弯头/三通/四通矛盾表软冻结**（PR #72，审核 P0-1）：存在「总长小于中心高」几何矛盾的企标表标记为未核准，接管配置弹窗与规范速查表强制提示「待核准，禁止用于下料与出图」，回归测试要求修数据与翻旗同提交。
- **服务端 500 响应统一脱敏**（PR #71，审核 P1-S2）：新增 `respond_internal_error` 统一出口，客户端只收通用错误消息与 `req-` 请求追踪 ID，错误链与存储层绝对路径仅写服务端日志，替换导出 / CAPP / 预览图 / 项目列表 7 处泄露点。
- **标准人孔启闭机构三维建模与部件详图**（PR #65 / #66 / #67）：新增水平吊盖、垂直吊盖、回转盖、常压快开手轮与常压盲盖 5 类启闭机构水密实体；`NozzleFlangeSpec` 新增部件详图选配项，人孔/手孔 A3 部件详图按标准表与实际螺栓孔数联动生成并修正示意尺寸标注，制造 BOM 支持成套标准人孔查表计重。按 HG/T 21514~21527-2014 原文纠正 25 条记录的标准号与型式错位（带颈平焊=21517、带颈对焊=21518、垂直吊盖=21521、水平吊盖=21524），PN1.6 默认人孔标准对齐为 HG/T 21517-2014。
- **HG/T 21526-2014 长圆人孔**（PR #69）：补入 450×350、500×400 长圆形回转盖快开人孔与 250×150 手孔原表，内核生成跑道型筒节 / 法兰 / 垫片 / 盲盖 / 启闭机构网格并修复 SDF 生成器两类水密缺陷，2D 出图补长圆俯视图与螺孔分布；同一 PR 完成全仓 `rustfmt` 统一格式。
- **四类官方标准原表入库**（PR #68）：GB/T 985.1/985.2-2008 坡口参数（`assets/standards/gb985_grooves.json`）、HG/T 20613-2009 螺柱标准长度系列、NB/T 47065.2/.3-2018 腿式/耳式支座细部尺寸、HG/T 21574-2018 AX/TP/HP/AP 吊耳细部表，替换对应经验估算与 `TODO`。
- **`.sc` 工程包导入安全加固**（PR #67）：新增 `ScZipBudget` 读入预算（条目数、单条与总量、压缩比上限）并拦截路径穿越与符号链接条目，补齐 PR #61 `safe_zip` 未覆盖的导入面。
- **通用工程密度常量单一来源**（PR #70）：`pv-standards` 新增碳钢/奥氏体不锈钢密度常量，替换 6 个 crate 中 17 处散落字面量，数值口径不变；双相钢/镍基合金密度仍回退通用值并留 `TODO`。
- **桌面端**（PR #63）：修复右侧栏内容溢出裁切、滑杆轨道隐身与多标签滚动。
- **文档**（PR #62）：全仓文档对齐 `ca81e99` 基线，补齐 35 项 MCP 工具清单与 15 条服务端路由，归档 M1.4 设计稿，清零本机绝对路径与失效链接。

### 审计整改移植第二轮（`feat/audit-v2-port`，待人工复核）
- **剖视黄金图回归基建**（移植 7a1eac1）：`pv-viewport-gpu` 新增 `golden` feature 三态基线机制（bootstrap 提示 / `PVSTUDIO_GOLDEN_UPDATE=1` 重写 / 逐像素容差比对），自写零依赖 PNG 编解码（含往返与截断回归），入库首张 256×192 剖视黄金图基线（比对超容差像素 0）。
- **HTML 导出三面 XSS 转义锁定**（移植 caf11d6）：离线看图包 / 14 列报价单 / 强度计算书各补注入回归（`<script>` 与 `<img onerror>` 载荷不得以原文出现）。
- **kernel 构建侧水密自检接线**（移植 d24ddd7）：`SharedMesh::is_closed_solid()` 接入全部构建入口，实体判闭合、开口薄片判不闭合、缓存标记与即时重算一致。
- **AI 消息区底部栈实测让位**（移植 87f091f）：消息区高度按上帧实测输入栈高动态分配，条件状态条 / 权限卡出现时发送按钮不再被顶出，取消 440px 上限。
- **弹窗外壳比例钳位与分栏弹性**（移植 31ae4c7）：正文高度 `min(屏高×0.85, 屏高−108px)` 保底 220px；「左表单+右示意图」左栏改为 `(可用宽−245px)` 钳位 `[300,520]`。
- **元件示意图自适应矩形**（移植 d71f372）：`pv-ui-kit` 新增 `adaptive_diagram_rect`（宽随右栏 `[1×,2×]` 自适应、高按比例钳位 420px），28 处固定分配点机械迁移；`main_parts.rs` 残留硬编码配色顺手清理。
- **属性栏左列可拖拽分栏**（移植 f0738c2）：102px 死宽改 persisted 比例（默认 0.24，钳位 `[80px, 45% 行宽]`，7 处消费点同源）+ 不占布局的拖拽命中带；egui `persistence` feature 未开，比例会话内记忆、重启回落默认（真落盘列后续项）；右侧栏滚动条改 `AlwaysVisible` 防闪烁；工具抽屉展开自动收起释义条。
- **AI 非敏感偏好持久化**（移植 c98ff61，安全口径修正）：新增 `ai_prefs.rs`，白名单仅运行模式 / ACP 预设 / 自定义命令与参数 / MCP 挂载 5 项，复用 `recent_files_path` 平台目录原子写入；**`api_key` 与 `auto_approve_all` / `auto_approve_mcp_tools` 两个免审批开关严禁落盘**（原提交违规项已剔除，回归测试锁死），`acp_client.rs` 零改动。
- 另 5 项（ZIP / 控制桥 / 撤销版本 / 拓扑闭合 / 配色大部分）经逐项评估确认主干已有更强实现，未重复移植（证据：`docs/audit_v2_ui_batch_evaluation.md`）。测试 565→584（净增 19），三处布局公式按变异检验先红后绿。

## [2.3.0] - 2026-11-27

### 2D 工程图、原生 DWG 与独立部件图集
- **原生二进制 AutoCAD 2018 (`.dwg`) 导出**：引入 `acadrust` 纯 Rust DWG 写入器（AC1032），在总装施工图、独立部件图集与 10 合 1 交付包中支持一键导出原生 `.dwg`，同步打通 `pv-export`、`pv-engine`、`pv-cli`（含 MCP）与桌面端 Ribbon / 2D 预览 / 导出配置弹窗。
- **9 列工程明细表与 17 类参数化节点放大图**：重构 2D 图纸明细表为标准 9 列格式；实现 17 类节点放大图卡片（`I处放大`..`XVII处放大`），支持按壁厚（`δ > 16mm`）自动切换 V/X 坡口并在主视图联动绘制局部放大圆标号。
- **4 类独立部件图集（A2/A3 国标图框）**：新增管板、支座/裙座/支腿/耳座、法兰/人孔、筒节/封头下料独立部件图生成与批量 `.dxf` + `.dwg` 导出，桌面端 2D 预览弹窗升级为四模式（总装施工图 / 独立部件图 / 环纵焊缝展开图 / 3D 可见轮廓）并支持多图页签切换。
- **10 合 1 工程交付包**：`ExportDeliveryBundle` 同步输出总装 `.dxf` + `.dwg` 与独立部件图集目录。

### 桌面端弹窗交互体验加固
- **Esc 单一消费优先级链**：按「删除确认 → 关闭确认 → 关于弹窗 → 命令面板 → 视口右键菜单 → 业务弹窗 → 参数弹窗」统一收口，消除多层弹窗同帧连带关闭问题，并移除子弹窗重复的原始 `Esc` 监听。
- **窗口约束与路径统一**：为全部 7 个业务弹窗补齐 `.collapsible(false).constrain(true)`；为导出配置弹窗增加纵向滚动区以适配 1080×680 最小窗口；统一 CAPP / 强度计算书 / 技术特性表 / 报价单 / BOM / 公式计算书导出路径至 `export_file_path`（支持 `PVSTUDIO_EXPORT_DIR` 并同步更新状态栏目录快捷入口）；清理弹窗标题与按钮中的内部代号并更新「关于」说明。

### 文档体系升级与去局限化
- **统一通用工业产品定位**：将全部现行开发与架构文档统一为 `PVStudio` 通用压力容器数字化平台定位，消除特定厂商与历史迁移的局限性描述，仅保留 `.ghpv` 兼容格式后缀与模块路径。
- **建立分层文档导航**：新增 [docs/README.md](docs/README.md) 文档总索引、[docs/API_AND_MCP.md](docs/API_AND_MCP.md)（`pv-server` REST 接口与 `pv-cli mcp` 完整工具契约，现已扩展至 35 项）以及 [docs/DEVELOPER_GUIDE.md](docs/DEVELOPER_GUIDE.md)（工具链、四联检门禁与扩展指南）。
- **历史文档归档与路径清理**：将早期行业调研与已合入阶段验收清单统一归档至 `docs/archive/`，并持续校验全仓文档零本机绝对路径与零失效链接。

### 架构模块化与底座解耦（二期）
- **核心模块定向拆分**：完成 `pv-ui-kit/diagrams`、`pv-desktop/{ribbon, main, inspector_panel, handbook_dialog, dialogs/*}`、`pv-export/dxf/{fabrication, projection, layout}`、`pv-engine/lib`、`pv-fab-quote/bom/builder`、`pv-kernel/{attachments, tests}`、`pv-calc/validation`、`pv-storage/ghpv/{import, import_attachments}`、`pv-model/presets/heat_exchangers` 的模块化拆分（部分后续持续演进的桌面端大文件如 `inspector_panel/properties.rs`、`ai_modeling_panel.rs`、`main.rs`、`file_io.rs` 已纳入深度解耦方案 Phase 2 治理）。
- **服务端三层解耦与存储抽象**：在 `pv-storage` 引入 `ProjectRepository` 统一存储 trait 并为 `WorkspaceStore` 实现；将 `apps/pv-server` 拆分为传输宿主 `main.rs`、HTTP/1.1 编解码与常时鉴权 `http.rs`、传输无关路由 `routes.rs`，为后续接入异步框架与 SQLite 后端做好接口契约。

## [2.2.0] - 2026-11-24

### 架构加固与性能提升
- **P0 安全与并发加固**：`pv-server` 升级为有界并发连接调度（`--max-conns` 默认 32、满载返回 `503`）、读写超时、HTTP 头/体限长、报工写锁串行化与可选常量时间 Bearer Token 鉴权；桌面端 `plugins.rs` 改为后台线程非阻塞执行、30s 超时强杀与穷举路径白名单隔离；`pv-storage` 原子写引入 `PID + AtomicU64` 唯一临时文件名消除并发冲突。
- **引擎与内核升级**：`Undo/Redo` 升级为 `VecDeque<Arc<PvDocument>>`（O(1) 淘汰 + 零深拷贝交换）；新增结构化 `CommandOutcome` 与 `dispatch_with_outcome`；`pv-kernel` 落地 128-bit 指纹构件节点级增量几何缓存（`GeometryCache`）；完成首轮超长文件模块化拆分。

### 新增功能与工程标准深化
- **标准件与校核闭环**：补齐全套压力容器标准件库并打通计算、报价与桌面端选型；按 `HG/T 21574-2018` 附录 A 全公式链实现吊耳校核；依据官方原版完善吊柱 `HG/T 21639-2005` 与刚性环 `NB/T 47065.5-2018` 数据并完成签核；禁止标准件查表超上限时静默降级。
- **建模、交付与交互**：实现模型树子构件独立显隐与执行标准双向绑定；完成 12 列管口方位表重构与大通径人孔适配；升级精确 3D 碰撞裁剪与 9 类工程剖面示意图；原生文件选择异步化并补齐未保存关闭拦截。

### 缺陷修复
- 修复 TSG 21 介质分组误判、旧牌号映射与未校核项漏报问题。
- 修复主从构件编辑断链、吊耳校核吊索角截断及模型树无网格子项过滤异常。

## [2.1.0]

- 完成 L0–L5 严格 6 层纯 Rust 架构底座、`xtask layers` 依赖与无头纯净门禁、全仓零 `unsafe`/零 `panic` 红线。
- 打通立/卧/塔器、多型式换热器（万管 GPU Instancing）、储罐、球罐、料仓建模，8 大工业特种防腐内衬工艺、14 列成本报价、CAPP、STEP AP214 / AC1009 DXF / FEA / PDMS / 离线 HTML 交付以及 `pv-cli` JSON-RPC 2.0 MCP 自检闭环。
