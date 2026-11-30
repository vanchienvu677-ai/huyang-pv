# 变更日志（Changelog）

本项目遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/) 与语义化版本规范，记录 **PVStudio** 各版本的核心演进、架构重构与缺陷修复。

## [Unreleased]

## [Unreleased]

### 架构深度解耦 Phase 0~2 全量落地（PR #83 / #84 / #85 / #86 / #87 / #88，2026-11-30 ~ 12-01）
- **Phase 0 基线与门禁**（PR #83）：CI 接入 `windows-latest` 编译与测试 job（路径分隔符/行尾/文件锁三类平台差异覆盖）；基线 tag `v2.3.0` 落 `50c6a00`。拒建与 `xtask` 升级系 PR #61 已落。
- **Phase 1-3 命令域收口**（PR #84）：`EngineCommand` 收口 58 个纯文档变更原语，19 个导出/文件 I/O 变体迁新建 `ExportCommand`（穷举路径提取单一真源）；`AppCommand { Core, Export, Ai }` 三域薄枚举统一路由（`dispatch_app`，编译期穷尽）；`EngineError` 强类型 + `try_dispatch`（`dispatch_with_outcome` 标 `#[deprecated]`），旧中文子串判错块整体废除（pv-engine 判错站点 grep 清零）；CoW `BatchTransaction` 重写（staged 期间挂起重算零重建、失败整体丢弃零副作用、成功仅 1 次撤销快照 + 1 次 `rebuild_scene`）+ 滑块撤销合并 Coalescing；606 测试（+6）。
- **Phase 1-1 2D 矢量 IR 下沉**（PR #85）：`pv-geom::drafting`（980 行）承接 `CadLayer{Builtin,Custom(LayerId)}` / `LayerTable` 驻留表 / `pick_tag` 预埋 / `DrawingSheet` 全量 IR，serde 兼容逐字节一致；`pv-export/dxf/sheet.rs` 523→39 行转发层（对外 API 不变）；`pv-ui-kit::canvas_2d` f64 全程视图变换消除大坐标抖动 + 统一画布渲染器；`drawing_2d_preview.rs` 1126→612 行；616 测试（+10）。
- **Phase 1-2 存储加固**（PR #88）：`pv-storage` 新增 `app_paths`（三平台标准用户目录，零第三方依赖）、`atomic_fs`（跨机名临时名 + 落盘刷写 + Windows rename 退避）、`enterprise_store`（`.pvedb` 损坏先原样备份 `.corrupt-<ts>` 再回退种子库并只读锁定，禁止覆写原文件）；**修复现实高危项**——打包 `.app` 经 Finder/open 启动时 cwd=/ 导致配置与自动备份静默失败，桌面四处相对路径全部改 AppPaths 标准目录，旧数据启动迁移先复制后留 `.migrated-<ts>` 备份标记、失败回退绝不丢数据；pv-model L1 净化零 `std::fs`（DoD grep 0 处）；`GET /health` 目录计数替代全量反序列化（响应 JSON 不变）；636 测试（+7）。
- **Phase 2-2 双无头部门**（PR #87）：`pv-ai`（L5 无头纯净：`planner/` DesignSpec 模板规划器与批量建机、`runtime/` 统一 AI 工具面）与 `pv-ext`（`mcp/` 三级权限校验——高危域任何级别拒绝、未知代号拒绝不降级；`plugins/` 零 unsafe 插件启动参数封装——环境净化白名单 + macOS sandbox-exec）落地并纳入 `xtask` 无头纯净门禁；桌面/CLI/Server 10 处调用点重接；pv-ai 14 + pv-ext 5 测试在册。
- **Phase 2-3 弹窗图纸预览**（PR #86）：`pv-export/dxf/dialog_sheets.rs` 六类高频弹窗纯参数 `build_*_sheet` 入口（pick_tag 点选联动预埋）；`pv-ui-kit` `SheetPreviewCache` generation_id 防乱序 + 100ms 防抖（旧代/异键迟到 publish 一律拒绝）；`issue_gate` 签发拦截门（未闭环 TBD/待定/待补/待录仅允 `PV_DRAFT` 草稿水印导出，正式签发需结构化 `IssueExemption` 豁免，拒绝不落盘）；管板布管弹窗接线首批落地；629 测试（+13）。
- **遗留 TODO（Phase 2-1 桌面解构待认领）**：`PvStudioApp` 五子状态解构、超 50ms 后台任务管线、`tracing` 脱敏日志与诊断包（方案 v1.3 解耦五第 1/4 条；建议拆 2~3 个 PR）；子树 `Arc` Undo（解耦二注记）；其余 4 类弹窗接线；`ingest/` 迁入与 `AiCommand` 变体承接。

### 模型唯一真源一期与交付收敛（PR #74 / #75 / #80 / #81，2026-11-30）
- **模型唯一真源一期**（PR #81）：`pv-kernel` 新增建模几何完整性门禁 `integrity.rs`（退化尺寸 / 装配链对接口径错口 / 接管轴向越界 / 主受压壳体网格水密四类确定性自检）与 `ModelingWarning` 告警体系（稳定告警码 + Warning/Error 两级），经工程门禁校验合流进桌面端；求值后构件物理量（重量 / 体积 / 面积 / 重心 / 展开长）回写 `PvDocument` 计算快照，风震质量、内容积与最大内径、保温面积体积及制造 BOM 快照优先、解析公式显式回退，工程计算与三维模型单一真源一致。**既有文档数值口径有微调，接近 pV 阈值设备的划类结论需复核**。标准表溯源收口：裙座地脚螺栓座 `qzlsz.dat` M24~M90 十二档工程表、GB/T 151 拉杆最小数量表、NB/T 11025-2022 补强圈表接入三维建模，补强圈贴合母壳由仅圆筒扩展至锥壳 / 椭圆 / 碟形 / 球壳与球罐壳；perforated 板 marching squares 对角歧义（5/10 case）拆分修复非水密面。
- **报告导出收敛与交付安全**（PR #80）：移除报告 HTML 导出并统一确认流程；交付 HTML 补 CSP 与转义纵深（P1-S5）；ACP 免审批三护栏防高危操作静默放行（P1-S3）；发布包剥离符号、格式门禁与 HTML 转义单一真源。
- **人孔 / 手孔查表静默降级收口**（PR #75，审计④号项）：超表组合显式披露；附 audit-v2 UI 批次 14 项逐条评估与 A4 风震保守修复全链核查文档。
- **全仓文档同步**（PR #74）：文档对齐 `0825220` 并补记 PR #62~#73。
- **审计整改移植第二轮入库确认**：`feat/audit-v2-port` 全部提交已以等价提交入主干（`95a3644` / `c44bbcc` / `3fdb3ba` / `0140233` / `8480b90`），黄金图基线、HTML 三面转义锁定、弹窗钳位、属性栏拖拽分栏与 ai_prefs 均已随 605 测试基线验证；实机人工目视项（拖拽分栏手感、弹窗 Footer、AI 面板发送按钮、示意图自适应、抽屉联动）待使用中确认。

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

### 审计整改移植第二轮（已入主干，入库确认见上方 2026-11-30 节）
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
