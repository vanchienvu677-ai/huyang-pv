# 变更日志（Changelog）

本项目遵循 [Keep a Changelog](https://keepachangelog.com/zh-CN/1.1.0/) 与语义化版本规范，记录 **PVStudio** 各版本的核心演进、架构重构与缺陷修复。

## [Unreleased]

### 文档体系升级与去局限化
- **统一通用工业产品定位**：将全部现行开发与架构文档统一为 `PVStudio` 通用压力容器数字化平台定位，消除特定厂商与历史迁移的局限性描述，仅保留 `.ghpv` 兼容格式后缀与模块路径。
- **建立分层文档导航**：新增 [docs/README.md](docs/README.md) 文档总索引、[docs/API_AND_MCP.md](docs/API_AND_MCP.md)（`pv-server` REST 接口与 `pv-cli mcp` 17 项工具契约）以及 [docs/DEVELOPER_GUIDE.md](docs/DEVELOPER_GUIDE.md)（工具链、四联检门禁与扩展指南）。
- **历史文档归档与路径清理**：将早期行业调研与已合入阶段验收清单统一归档至 `docs/archive/`，清除全仓文档中的本机绝对路径并校验零失效链接。

### 架构模块化与底座解耦（二期）
- **全仓单文件收敛至 1,500 行以下**：完成 `pv-ui-kit/diagrams`、`pv-desktop/{ribbon, main, inspector_panel, handbook_dialog, dialogs/*}`、`pv-export/dxf/{fabrication, projection, layout}`、`pv-engine/lib`、`pv-fab-quote/bom/builder`、`pv-kernel/{attachments, tests}`、`pv-calc/validation`、`pv-storage/ghpv/{import, import_attachments}`、`pv-model/presets/heat_exchangers` 的模块化拆分。
- **服务端三层解耦与存储抽象**：在 `pv-storage` 引入 `ProjectRepository` 统一存储 trait 并为 `WorkspaceStore` 实现；将 `apps/pv-server` 拆分为传输宿主 `main.rs`、HTTP/1.1 编解码与常时鉴权 `http.rs`、传输无关路由 `routes.rs`，为后续接入异步框架与 SQLite 后端做好接口契约。

## [2.2.0] - 2026-11-24

### 架构加固与性能提升
- **P0 安全与并发加固**：`pv-server` 升级为有界并发连接调度（`--max-conns` 默认 32、满载返回 `503`）、读写超时、HTTP 头/体限长、报工写锁串行化与可选常量时间 Bearer Token 鉴权；桌面端 `plugins.rs` 改为后台线程非阻塞执行、30s 超时强杀与穷举路径白名单隔离；`pv-storage` 原子写引入 `PID + AtomicU64` 唯一临时文件名消除并发冲突。
- **引擎与内核升级**：`Undo/Redo` 升级为 `VecDeque<Arc<PvDocument>>`（O(1) 淘汰 + 零深拷贝交换）；新增结构化 `CommandOutcome` 与 `dispatch_with_outcome`；`pv-kernel` 落地 128-bit 指纹构件节点级增量几何缓存（`GeometryCache`）；完成首轮超长文件模块化拆分（全仓实现零 2,000 行以上单文件）。

### 新增功能与工程标准深化
- **标准件与校核闭环**：补齐全套压力容器标准件库并打通计算、报价与桌面端选型；按 `HG/T 21574-2018` 附录 A 全公式链实现吊耳校核；依据官方原版完善吊柱 `HG/T 21639-2005` 与刚性环 `NB/T 47065.5-2018` 数据并完成签核；禁止标准件查表超上限时静默降级。
- **建模、交付与交互**：实现模型树子构件独立显隐与执行标准双向绑定；完成 12 列管口方位表重构与大通径人孔适配；升级精确 3D 碰撞裁剪与 9 类工程剖面示意图；原生文件选择异步化并补齐未保存关闭拦截。

### 缺陷修复
- 修复 TSG 21 介质分组误判、旧牌号映射与未校核项漏报问题。
- 修复主从构件编辑断链、吊耳校核吊索角截断及模型树无网格子项过滤异常。

## [2.1.0]

- 完成 L0–L5 严格 6 层纯 Rust 架构底座、`xtask layers` 依赖与无头纯净门禁、全仓零 `unsafe`/零 `panic` 红线。
- 打通立/卧/塔器、多型式换热器（万管 GPU Instancing）、储罐、球罐、料仓建模，8 大工业特种防腐内衬工艺、14 列成本报价、CAPP、STEP AP214 / AC1009 DXF / FEA / PDMS / 离线 HTML 交付以及 `pv-cli` JSON-RPC 2.0 MCP 自检闭环。
