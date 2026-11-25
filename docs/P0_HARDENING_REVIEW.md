# HuyangPV `feat/p0-hardening` 变更审阅与本地验收清单

> 分支：`feat/p0-hardening`（隔离 worktree：`/Users/apple/Desktop/开发工作区/压力容器/huyang-pv-p0-hardening`）  
> 基线：`main`（`/Users/apple/Desktop/开发工作区/压力容器/huyang-pv`，保持 100% 干净未改动）  
> 变更规模：69 个文件（含本文档），全部改动**待本地 `cargo` 四联检验收**  
> 架构红线：`unsafe_code = "forbid"`、`unwrap_used`/`expect_used`/`panic`/`todo`/`unimplemented`/`dbg_macro = "deny"`、L0→L5 严格分层与无头纯净

---

## 一、P0 安全与并发加固

| 模块 | 文件 | 核心改造与参数契约 | 本地验收重点 |
|---|---|---|---|
| **服务端并发与鉴权** | `apps/pv-server/src/main.rs` | 升级为有界工作线程池（`--max-conns`，默认 32，满载返回 HTTP `503`）；`POST .../workshop-log` 加互斥写锁；10s 读 / 30s 写超时；HTTP/1.1 头/体限长解析（`16 KiB` / `2 MiB`）；可选常量时间 Bearer Token 鉴权（`--auth-token` / `PVSTUDIO_SERVER_TOKEN`） | 启动服务端验证正常路由、超并发 503、未带 Token 返回 401 及并发报工无覆盖 |
| **插件异步隔离** | `apps/pv-desktop/src/plugins.rs` | 插件改为后台线程非阻塞执行（每帧 `poll_pending_plugin` 轮询）；30s 超时强杀；双线程独立读取 stdout/stderr（上限 `4 MiB` 防管道死锁）；穷举命令路径白名单防符号链接逃逸；多命令输出统一包入 `BatchTransaction` 单次撤销 | 运行示例命令插件，确认 UI 不卡死、单次 `Ctrl+Z` 可整体撤销、越权路径被拒绝 |
| **存储原子写防冲突** | `crates/pv-storage/src/repository.rs` | `write_json_atomic` 改用 `PID + AtomicU64` 唯一临时文件名，消除多线程/多进程写 `.json.tmp` 覆盖竞争 | 并发保存与报工写入测试通过且无残留临时文件 |

---

## 二、P1 / P2 引擎、内核与门禁升级

| 项目 | 涉及文件 | 改造说明 |
|---|---|---|
| **O(1) Undo/Redo 栈** | `crates/pv-engine/src/lib.rs` | 撤销/重做栈升级为 `VecDeque<Arc<PvDocument>>`，64 步满载 O(1) 淘汰，Undo/Redo 零深拷贝交换 |
| **结构化命令返回** | `crates/pv-engine/src/lib.rs`、`apps/pv-cli`、`apps/pv-desktop` | 新增 `CommandOutcome` 与 `PvEngine::dispatch_with_outcome`，接入 MCP 与桌面拖放链路，替代对状态栏文案的脆弱文本猜测 |
| **L4/L5 边界净化** | `crates/pv-engine` → `apps/pv-desktop/src/ribbon.rs` | 将桌面专属 `RibbonTab` 枚举从 L4 `pv-engine` 下沉至 L5 `pv-desktop` |
| **节点级增量几何缓存** | `crates/pv-kernel/src/cache.rs`、`crates/pv-kernel/src/lib.rs`、`crates/pv-engine/src/lib.rs` | 零外部依赖 128-bit 指纹缓存（`GeometryCache` + `evaluate_document_cached`），接入 `DocumentTab::rebuild_scene`，局部改参跳过未变壳体与万管管束重建 |
| **工程门禁增强** | `xtask/src/main.rs` | 升级支持子目录递归扫描与 `crates/pv-engine/src/registry.rs` 优先接线校验 |
| **Clippy 2024 提前治理** | `project_dialogs/{mod,file_io}.rs`、`ribbon.rs`、`mesh_builders/primitives.rs` | 提前折叠 6 处嵌套 `if` 为 Rust 2024 let-chain，并补齐 `mesh_builders` 缺失的 `crate::mesh_precision` 导入 |

---

## 三、全仓大文件模块化拆分（已实现零 2,000 行以上单文件）

| 原超大单文件 | 拆分后目录/模块结构 | 备注 |
|---|---|---|
| `crates/pv-engine/src/lib.rs` | `lib.rs` (1,984) + `commands.rs` (488) + `registry.rs` + `wizard.rs` + `delivery_bundle.rs` + `dispatch_export.rs` + `tests.rs` (473) | 72 个 `EngineCommand` 变体 `xtask metrics` 全识别 |
| `crates/pv-kernel/src/lib.rs` | `lib.rs` (795) + `main_parts.rs` + `attachments/{mod.rs, process.rs}` + `mesh_builders/{mod.rs, perforated.rs, primitives.rs}` + `raycast.rs` + `cache.rs` + `tests.rs` (1,595) | 核心调度文件降至 795 行 |
| `crates/pv-storage/src/ghpv.rs` | `ghpv/{mod.rs, audit.rs, import.rs, import_attachments.rs, export.rs, tests.rs}` | 双向 `.ghpv` 逻辑按读写与审计解耦 |
| `crates/pv-model/src/lib.rs` & `presets.rs` | `lib.rs` + `specs.rs` + `attachments.rs` + `document.rs` + `presets/{mod.rs, heat_exchangers.rs, vessels_and_towers.rs, tanks_and_silos.rs}` | 预置设备模板按品系分包 |
| `crates/pv-calc/src/strength_report.rs` | `strength_report/{mod.rs, render.rs, tower_wind.rs, tests.rs}` | 报告计算、渲染、塔器风震与单测分离 |
| `crates/pv-fab-quote/src/bom.rs` | `bom/{mod.rs, render.rs, builder.rs, helpers.rs, tests.rs}` | 下料/工艺辅助函数独立至 `helpers.rs` |
| `apps/pv-desktop/src/dialogs/*` | `main_parts.rs` + `main_parts_ext.rs`；`attachments.rs` + `attachments_process.rs` + `attachments_special.rs`；`constructors.rs` + `constructors_tests.rs` | 全部弹窗与单测文件 < 1,710 行 |
| `apps/pv-desktop/src/project_dialogs.rs` | `project_dialogs/{mod.rs, tech_quote_bom.rs, capp_strength.rs, file_io.rs}` | 项目级业务弹窗按职能拆解 |
| `apps/pv-desktop/src/dialog_helpers.rs` | `dialog_helpers/{mod.rs, skirt_and_parts.rs, supports_and_access.rs}` | 共享控件与 8 大专属弹窗分离，对外签名零破坏 |

---

## 四、离线静态预检记录

- `E0761` 同名文件/目录模块冲突：**0**
- 缺失 `mod` 文件：**0**
- 词法级（跳过字符串/注释）大括号配平异常：**0**（62 个修改/新增 `.rs` 文件全通过）
- 生产代码禁用 lint（`unsafe`/`unwrap`/`expect`/`panic!`/`todo!`/`unimplemented!`/`dbg!`）：**0**
- 模拟 `xtask layers`（17 个 crate L0→L5 分层、无头纯净、`pv-ui-kit` 隔离、命令面板接线）：**0 违规**

---

## 五、本机验收与合入 `main` 操作步骤

### 1. 在隔离 worktree 执行四联检并提交（自动过 `pre-commit`）
```bash
cd "/Users/apple/Desktop/开发工作区/压力容器/huyang-pv-p0-hardening" && \
cargo run -p xtask -- layers && \
cargo clippy --workspace --all-targets -- -D warnings && \
cargo test --workspace && \
cargo run -p xtask -- metrics && \
git commit -m "refactor(workspace): P0安全并发加固、增量几何缓存与全仓模块化拆分"
```

### 2. 全绿后再合入主仓库 `main` 并清理 worktree
```bash
cd "/Users/apple/Desktop/开发工作区/压力容器/huyang-pv" && \
git merge --no-ff feat/p0-hardening -m "merge: 合入 P0 安全并发加固、增量几何缓存与全仓模块化拆分" && \
git worktree remove "/Users/apple/Desktop/开发工作区/压力容器/huyang-pv-p0-hardening" && \
git branch -d feat/p0-hardening
```
