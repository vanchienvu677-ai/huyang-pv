# PVStudio (`huyang-pv`) 软件架构深度解耦与存储演进方案（v1.3 最终定稿）

- **编写日期**：2026-11-28（经三路多代理审核，并完成部门编制务实收口：仅新增 `pv-ai` + `pv-ext` 两个无头部门，补齐 `AppPaths` 升级隔离与后台重计算规矩）
- **适用基线**：`huyang-pv` v2.3.0（现行 18 成员 → 收口稳态约 20 成员，Rust 2024 Edition，`resolver = "3"`）
- **配套基线**：[ARCHITECTURE_BLUEPRINT.md](./ARCHITECTURE_BLUEPRINT.md)（V3.3）、[AUDIT_REPORT_2026-11-27.md](./AUDIT_REPORT_2026-11-27.md)、[AGENTS.md](../AGENTS.md)
- **施工前置门禁（P0）**：主工作区原有并行改动（`safe_zip.rs`、`bvh.rs`、`pv-viewport-gpu` 拆分等）**已于 2026-11-28 经 PR #61（`ca81e99`）整理合入 `main` 且工作区已干净**；推进 Phase 1~3 前仅余 Phase 0 收尾（打基线 tag、加固 `ai-worktree.sh` 对脏主目录拒建，并一律经 `./scripts/ai-worktree.sh create <名称>` 派生独立 worktree 施工）。

## 一、核心原则与“外粗内细”收口策略

1. **只增 2 个新部门，内部砌隔断墙**：将原计划的 6 个细碎 crate 收口合并为 **`pv-ai`**（内分 `planner/`、`runtime/`、`ingest/`）与 **`pv-ext`**（内分 `mcp/`、`plugins/`）；`presets` 先改为 `pv-model` 的可选 feature，交付包编排先保留为薄模块——既保证软件持续升级期迭代快、胶水少，又为未来体量增长预留半天级裂变口。
2. **桌面端坚持 File-First（无项目库、无 SQLite）+ `AppPaths` 升级隔离**：单台设备保持独立 `.pvdoc`/`.ghpv`；用户数据（配置、`.pvedb`、备份、日志）彻底脱离安装目录路由至系统标准用户目录，确保 macOS `.app` 与 Windows `Program Files` 覆盖升级零数据丢失。
3. **三条长期升级红线**：新增内部字段/参数键名统一用稳定英文代号（为双语/ASME 出口留口）；超 50ms 重计算一律进带进度条和取消令牌的后台管线；每阶段旧 API 标 `#[deprecated]` 并受 `xtask` **棘轮门禁**（旧调用只减不增）约束。

## 二、六大深度解耦设计（最终定稿版）

### 解耦一：2D 矢量 IR 下沉 L0 + `pv-ui-kit` 统一画布渲染器
1. **L0 `crates/pv-geom/src/drafting.rs`（新增）**：
   - 定义 `enum CadLayer { Builtin(BuiltinLayer), Custom(LayerId) }`（`LayerId(u16)` 索引 `DrawingSheet.layer_table` 驻留表），4 字节 `Copy + Eq + Hash`，原生 `Serialize/Deserialize` 且外部 DWG/客户非标图层无损往返；
   - 迁入 `BoundingBox2D`、`TextAlign`、`Entity2D`（预留 `pick_tag: Option<u64>`）、`DrawingSheet` 与 `LayerMask(u16)`。
2. **L3 `crates/pv-export/src/dxf/`**：
   - `sheet.rs` 瘦身为 `pub use pv_geom::drafting::*;`；
   - `details.rs` 为高频弹窗（管法兰、设备法兰、接管/人孔、椭圆封头、鞍座、管板）提供无文档纯参数入口 `build_*_sheet(&Params) -> DrawingSheet`；
   - 补齐 DXF R12 GBK + `%%c`/`%%p`/`%%d` 转码告警，并在 `pv-export` 入口前置**签发拦截门**（未闭环 `TBD`/`None` 仅允带草稿水印导出，支持结构化工程豁免）。
3. **L5 `crates/pv-ui-kit/src/canvas_2d.rs`（新增）**：
   - `pv-ui-kit/Cargo.toml` 仅增 `pv-geom = { workspace = true }`；
   - 视图变换先在 **`f64` 空间完成 `(world - camera_center_f64) * zoom_f64` 再降 `f32`**，消除大坐标局部放大抖动；
   - 共享开源工程字体栈与 `hztxt.shx (0.7)` 宽度系数表；`drawing_2d_preview.rs` 删去 300+ 行重复绘制直接复用；弹窗 `SheetPreviewCache` 绑定 `(tab_id, doc_revision, view_kind, layer_mask, theme)` + `generation_id` 防异步乱序覆盖（100ms 防抖、零磁盘写盘）。

### 解耦二：净化 L1 `pv-model`、子树 `Arc` 与基线快照
1. **明确 L1 边界**：保留 `LiningKind::density_kg_m3` 对 L0 `pv-standards` 只读真值表的合法查询，**剥离全部 `std::fs` 磁盘 I/O 与多构件合规审计**；`presets/` 先改为 `pv-model` 可选 feature（默认开启保兼容，单测/精简构建可关闭）。
2. **I/O 归位 L3 `pv-storage` + 审计归位 L2 `pv-calc`**：
   - `crates/pv-storage/src/enterprise_store.rs` 承接 `.pvedb` 读写，损坏时先原样备份 `.corrupt-<ts>` 并锁定只读保护态，禁止种子库覆写原文件（未来多人共享 NAS 时再按需演进目录分片 + `blake3` 乐观并发）；
   - `crates/pv-calc/src/enterprise_audit.rs` 承接焊评与持证审计。
3. **文档升级能力预埋**：
   - `PvDocument` 内部按变更频率拆分子树 `Arc`（真结构共享）；
   - 增加 `doc_uuid`、`coordinate_convention`（0° 方位轴、旋向、标高零点）与 `baseline_snapshot`（`app_version`、`standards_bundle_sha256` 与关键结果摘要），标准升级时默认进基线锁定预览态并弹出差异对比；
   - 约定后续新增扩展属性一律采用稳定英文代号键名。
   - **【实现注记 2026-11-30 · Phase 1-3】**：子树 `Arc` Undo（如 `assemblies: Vec<Arc<AssemblyPoint>>`）经评估**本轮暂不落地**——`PvDocument.assemblies` 类型变更将波及 `pv-model`/`pv-calc`/`pv-kernel`/`pv-desktop` 全部迭代与 `&mut` 模式匹配站点（估 200+ 处），回归面过大；且快照撤销已由整档 `Arc<PvDocument>` 共享承担（`DocumentTab::push_undo` 仅一次 `doc.clone()` 入 `VecDeque<Arc<_>>`），批量场景的主要痛点已由 Phase 1-3 的 CoW `BatchTransaction`（staged 挂起重算 + 失败整体丢弃）消化。待「万管文档高频批量编辑」性能信号出现后，以独立分支 `feat/arch-doc-subtree-arc` 单独实施（serde 格式不变：`Arc<T>` 透明序列化为 `T`）。

### 解耦三：纯文件存储跨平台加固与 `AppPaths` 隔离
1. **新增 `crates/pv-storage/src/app_paths.rs`**：统一解析系统标准用户数据/缓存/日志目录，彻底消除 `config/`、`backups/`、`output/` 硬编码相对路径，保证 macOS `.app` 与 Windows `Program Files` 覆盖升级不丢数据、不报权限错误。
2. **新增 `crates/pv-storage/src/atomic_fs.rs`**：临时文件名使用 `{hostname_hash}_{pid}_{uuidv7}.tmp`，写后 `file.sync_all()`，Windows 下对 `fs::rename` 覆盖增加退避重试。
3. **`PvDocContainer` 与本地崩溃恢复**：预埋魔数嗅探（`{` = v1 JSON，`PK\x03\x04` = v2+ ZIP 容器）、`major.minor` 版本与 `#[serde(flatten)] extra` 未知字段保活；崩溃恢复按 `doc_uuid` 存本地私有目录（停手 5~10 秒一致态快照）。
4. **服务端轻量化与安全收口**：`GET /health` 取消全量反序列化 `list_projects()`；`sanitize_tag_for_filename` 加短哈希防碰撞；`docx_text`/`xlsx_text`/`ghpv` 统一走 `safe_zip.rs`。

### 解耦四：L4 纯文档原语 + CoW 事务（零依赖倒置）
1. **切分命令域**：L4 `EngineCommand` **只保留纯文档变更原语**，移出导出与 AI 规划变体；`try_dispatch(&mut self, EngineCommand) -> Result<CommandOutcome, EngineError>` 废除中文子串判错。
2. **Copy-on-Write `BatchTransaction`**：在隔离的 `staged: PvDocument` 上顺序执行纯内存变更（禁外部 I/O、不写 Undo、不触发重算），全部 `Ok` 后一次性提交并仅触发 1 次 `rebuild_scene`，任意失败直接丢弃 `staged` 零副作用；滑块微调支持 Undo 合并（Coalescing）。
3. **L5 统一封装 `AppCommand`**：上层通过薄枚举 `AppCommand { Core(EngineCommand), Export(ExportCommand), Ai(AiCommand) }` 统一路由，保持编译期 `match` 穷尽检查，零 L4↔L5 回调死锁。

### 解耦五：L5 桌面端减重 + 精简双无头部门（`pv-ai` / `pv-ext`）+ 可观测性
1. **`PvStudioApp` 顶层解构与后台重计算管线**：拆为 `WorkspaceUiState`、`DialogManager`、`IoCoordinator`、`AgentBridgeState`、`ReviewOverlayState` 5 个子状态；在 `eframe::App::ui` 顶层一次性解构并传给最小借用的**自由函数**，UI 动作经单帧 `Vec<UiAction>` 队列结算；所有超 50ms 重活（复杂布尔、整套导出、定时备份、大文件解析）走带 `doc_revision` + `CancellationToken` 的后台任务管线。
2. **新增 L5 无头 `crates/pv-ai`**（纳入 `is_headless_critical`）：内分 `planner/`（`DesignSpec` 规划、底模匹配、批量建机、自检）、`runtime/`（大模型对话/ACP）与 `ingest/`（无头文档解析）；仅向 L4 输出 `Vec<EngineCommand>`。
3. **新增 L5 无头 `crates/pv-ext`**（纳入 `is_headless_critical`）：内分 `mcp/`（唤醒闭包替代 `egui::Context`、OS 命名 IPC UDS/Named Pipe、三级权限校验）与 `plugins/`（坚持零 `unsafe` 外部进程插件、`env_clear()` + Windows Job Object / macOS `sandbox-exec`）。
4. **可观测性补齐**：全链路 `tracing` + `op_id` 滚动脱敏日志 + UI 心跳看门狗（>3s 记录卡顿）+ 桌面端“一键导出脱敏诊断包（`.zip`）”。

### 解耦六：B-Rep 保活、`pv-export` feature 化与 `xtask` 门禁升级
1. **B-Rep 精确边界与保活**：`pv-kernel::brep` 收口 `solidcore`/`solidcore-ops`/`solidcore-record`/`solidcore-tess` 并在调用最外层包 `std::panic::catch_unwind` 转 `BrepError::KernelPanic`；`pv-export` 移除 4 个重复依赖，仅在 `solidcore-brep` feature 下保留 `solidcore-step`，并为各导出格式建独立 feature。
2. **`xtask` 与 CI 升级**：`xtask layers` 改用 `cargo metadata` 校验传递依赖 + `[dev-dependencies]` + 旧 API 棘轮；`xtask ci` 对 `Cargo.toml`/`xtask`/`pub trait`/feature 变更强制全量 + `--no-default-features` 矩阵检查；CI 增配 `windows-latest`、`insta` 契约快照、夜间畸形文件 Fuzz 语料库与 2 万管性能基准；为 `solidcore` 建私有只读镜像。

## 三、分阶段实施路线图与验收标准（DoD）

| 阶段 | 建议工期 | 独立 Worktree 分支与核心范围 | 量化验收标准（DoD） |
| :--- | :---: | :--- | :--- |
| **Phase 0：基线与门禁前置** | **1 人日** | `chore/baseline-and-gates`：合入主工作区现有改动并打基线 tag；`ai-worktree.sh` 脏目录拒建；`xtask` 升级 `cargo metadata` 传递依赖校验、棘轮框架与 feature 矩阵剪枝规则。 | 1. 主工作区 `git status` 干净并有基线 tag；<br>2. `xtask layers` 覆盖传递依赖与 `dev-dependencies`；<br>3. CI 接入 `windows-latest` 基础流水线。 |
| **Phase 1：纯内聚止血与 2D IR 下沉**（立刻高收益） | **3~4 人日** | 1. `feat/arch-drafting-ir`：`CadLayer` + `LayerTable` + `pick_tag` 下沉 `pv-geom::drafting` + `f64` `pv-ui-kit::canvas_2d` + `drawing_2d_preview.rs` 复用；<br>2. `feat/arch-storage-hardening`：`AppPaths` 目录隔离 + `atomic_fs`（跨机名+Windows 退避）+ `enterprise_db` I/O 迁 `pv-storage`（损坏备份防覆写）+ 审计迁 `pv-calc` + `PvDocContainer` 魔数预埋 + `GET /health` 轻量化；<br>3. `feat/arch-engine-result`：L4 `EngineCommand` 剥离导出/AI、引入 `try_dispatch` + CoW `BatchTransaction` + 子树 `Arc` Undo。 | 1. 桌面端不再向相对路径 `config/`/`backups/` 写用户数据；<br>2. `pv-model` 零 `std::fs`，`pv-engine` 零中文子串判错；<br>3. `CadLayer` 支持非标 DWG 图层无损 serde 往返；<br>4. 四联检 + `insta` 契约快照全绿。 |
| **Phase 2：桌面解构、双无头部门与可观测性** | **4~6 人日** | 1. `feat/arch-desktop-state`：`PvStudioApp` 5 子状态顶层解构 + 自由函数面板 + 后台任务管线（异步备份 + `doc_uuid` 崩溃恢复）+ `tracing` 诊断包；<br>2. `feat/arch-headless-ai-ext`：回调反转后抽离 L5 无头 `pv-ai` 与 `pv-ext`（OS IPC + 三级权限 + Job Object / `sandbox-exec`）并注册 `xtask`；<br>3. `feat/arch-dialog-sheet-preview`：`pv-export` 暴露纯参数 `build_*_sheet` + `generation_id` 防乱序 `SheetPreviewCache` 接入首批法兰/接管弹窗 + 签发拦截门。 | 1. `pv-ai` 与 `pv-ext` 在无 GUI 环境独立测试通过且 `xtask layers` 全绿；<br>2. Windows CI 验证 `AppPaths`、`atomic_fs` 与 Job Object 强杀进程树；<br>3. 弹窗拖动 60fps 无乱序回滚、未闭环 TBD 拦截正式出图。 |
| **Phase 3：【规划中】按需升级项（看业务信号触发）** | **规划中（按需）** | 1. `[规划中]` `feat/arch-export-features`：`pv-export` 格式 feature 化 + `solidcore` 边界收口（`catch_unwind` 保活）+ 开源工程字体与 DXF GBK 转码；<br>2. `[规划中]` `feat/arch-baseline-snapshot`：`.pvdoc` `baseline_snapshot` 标准指纹防漂移 + `pv-standards` `Overlay Registry` 预留 + `pv-model` `presets` feature 化；<br>3. `[规划中 · 按需触发]` 多人共享 NAS 时启 `.pvedb` 目录分片 + `blake3` OCC；`pv-server` 多工位报工时启 SQLite WAL 轨道；商业发版时启 Ed25519 离线许可模块。 | 1. `--no-default-features` 与全 feature 矩阵编译全绿；<br>2. 标准指纹变化时老 `.pvdoc` 自动进基线锁定预览态；<br>3. 四联检与 `xtask metrics` 基线全绿。 |

### 每阶段合并前强制四联检命令
```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo check --workspace --all-targets \
  && cargo xtask layers \
  && cargo clippy --workspace --all-targets -- -D warnings \
  && cargo test --workspace
```

## 四、附录：【规划中】未来 `pv-server` 多人协同阶段的 SQLite 演进基线

当前桌面端保持无数据库；仅当未来启用 `pv-server` 多工位车间报工、跨设备炉批号追溯或 100+ 台项目台账时，在 `crates/pv-storage` 的 `sqlite` feature 下引入 `rusqlite (bundled)`：

- **连接与并发基线**：`PRAGMA journal_mode = WAL`、`PRAGMA synchronous = NORMAL`、`PRAGMA foreign_keys = ON`、`PRAGMA busy_timeout = 5000`、`PRAGMA wal_autocheckpoint = 1000`；所有写事务使用 `BEGIN IMMEDIATE`；`pv-server` 采用“单写连接 + 只读连接池”。
- **核心 `STRICT` 表**：`schema_migrations`（配合 `PRAGMA user_version` 与升级前自动备份）、`projects`（元数据索引 + `revision` 乐观锁 + `doc_json`）、`workshop_logs`（`UNIQUE(equipment_tag, seq)` + `heat_no`/`stage`/`operator` 索引）、`pricing_profiles`、`templates`（`(equipment_kind, di_mm)` 索引）、`ai_corrections`、`enterprise_profile`、`welding_pqrs`、`personnel_certs`、`reusable_components`。
- **File-First 底线不变**：即便启用 SQLite，`.pvdoc` / `.ghpv` / `.pvedb` 仍作为开放单文件双向导入/导出格式，用户设备数据永不锁死在数据库内。
