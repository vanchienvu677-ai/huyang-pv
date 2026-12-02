# PVStudio 开发者快速上手指南

本指南帮助新加入的开发者与协作环境快速配置本地工具链、理解 L0–L5 架构红线并按规范扩展新功能。完整协作纪律以 [AGENTS.md](../AGENTS.md) 为唯一真源。

---

## 一、环境准备与首次初始化

1. **工具链要求**：支持 **Rust 2024 Edition** 的最新 `stable` 工具链（与 CI `dtolnay/rust-toolchain@stable` 对齐），确保 `~/.cargo/bin` 在 `PATH` 中。
2. **安装 Git 钩子**（`pre-commit` 自动执行分层、clippy 与编译检查；`pre-push` 防止误直推 `main`）：
   ```bash
   ./scripts/setup-hooks.sh
   ```
3. **可选：启用 `sccache` 共享编译缓存**（多 worktree 并行开发强烈推荐）：
   ```bash
   brew install sccache
   # 随后取消 .cargo/config.toml 中 rustc-wrapper = "sccache" 的注释
   ```

---

## 二、日常开发与提交四联检

新建任务统一通过隔离 worktree 开发，`main` 仅用于合并与发版：

```bash
# 1. 创建隔离工作区（同级目录 + feat/<name> 分支）
./scripts/ai-worktree.sh create <task-name>

# 2. 提交前运行完整四联检（任一项失败均不可提交）；最前补 fmt 与 pre-commit 首步对齐
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo run -p xtask -- layers
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

**常用运行命令**：

```bash
cargo run --release -p pv-desktop                 # 启动原生桌面端
cargo run --release -p pv-server -- --bind 127.0.0.1:8080  # 启动无头协同服务
cargo run -p pv-cli -- help                       # 查看 CLI / MCP 用法
cargo run -p xtask -- metrics                     # 采集命令数、测试数与代码指标
cargo run -p xtask -- ci --base origin/main --dry-run  # 按变更路径剪枝 CI 测试范围
```

---

## 三、架构红线速查

- **L0 → L5 严格单向分层**：`L0 (pv-geom, pv-standards, pv-text)` → `L1 (pv-model, pv-lining)` → `L2 (pv-kernel, pv-calc)` → `L3 (pv-viewport, pv-storage, pv-fab-quote, pv-export)` → `L4 (pv-engine)` → `L5 (pv-ui-kit, pv-viewport-gpu, pv-viewport-egui, pv-desktop, pv-server, pv-cli, pv-ai, pv-ext)`（`pv-ai` / `pv-ext` 为 L5 无头成员，与 `pv-server` / `pv-cli` 同列无头纯净名单）。
- **无头纯净**：`L0~L4` 及 `pv-server`、`pv-cli` 严禁引入 `egui`/`eframe`/`wgpu`/`winit`/`rfd` 等 GUI/GPU 依赖；`L3` 四个 crate 严禁同层互依。
- **零违禁项**：全仓强制 `unsafe_code = "forbid"`，生产代码禁止 `unwrap()`、`expect()`、`panic!()`、`todo!()`、`unimplemented!()`、`dbg!()`。
- **标准件数据可溯源**：国标/行标原表参数必须核对官方标准原文，禁止拍脑袋编造数值。

---

## 四、扩展新功能标准路径

### 1. 新增一条引擎命令（Everything is a Command）
1. 在 `crates/pv-engine/src/commands.rs` 的 `EngineCommand` 枚举添加变体（自动派生 `schemars::JsonSchema`）。
2. 在 `crates/pv-engine/src/registry.rs` 的 `registered_commands()` 登记命令元数据（用 `palette_visible` 区分是否暴露到桌面命令面板）。
3. 在 `crates/pv-engine/src/dispatch_modeling.rs` 或 `dispatch_export.rs` 实现分派逻辑，并确保修改文档类命令接入撤销快照。
4. 在 `crates/pv-engine/src/ai_tools/mod.rs` 的 `command_path_fields()` 穷举匹配中登记新变体（若携带文件路径，必须返回路径供白名单校验；否则归入无路径臂）。
5. 若 `palette_visible = true`，同步在 `apps/pv-desktop/src/app_commands.rs` 接线，然后跑 `cargo run -p xtask -- layers` 验证接线门禁。

### 2. 新增一个设备构件或附属件
1. **模型层（L1）**：在 `crates/pv-model/src/lib.rs` 或 `attachments.rs` 定义枚举变体与参数结构。
2. **几何内核（L2）**：在 `crates/pv-kernel/src/main_parts.rs` 或 `attachments/` 实现三维网格与解析重量/质心计算，并在 `crates/pv-kernel/src/tests/` 补充单测。
3. **工艺与交付（L3）**：按需补充 `pv-fab-quote` BOM/报价聚合与 `pv-export` STEP/DXF 投影。
4. **桌面交互（L5）**：在 `apps/pv-desktop/src/dialogs/` 与 `crates/pv-ui-kit/src/diagrams/` 补充参数表单与矢量示意图。

---

## 五、常见门禁报错排查

| 报错现象 | 常见原因与修复方式 |
|---|---|
| `xtask layers` 报跨层/同层依赖违规 | 检查改动 crate 的 `Cargo.toml`（含 `[dev-dependencies]`），确认未反向依赖高层或在 L3 内部互依；新增 crate 须注册到 `xtask/src/main.rs` 层表 |
| `xtask layers` 报命令面板接线缺失 | `registry.rs` 中标记 `palette_visible: true` 的命令未在 `apps/pv-desktop/src/` 中处理，或内部 API 命令误设为了 `true` |
| `error[E0761]` 同名模块冲突 | 将 `foo.rs` 拆分为目录 `foo/mod.rs` 后忘记删除原 `foo.rs` |
| `clippy` 报 `unwrap_used` / `expect_used` | 生产代码改用 `?`、`unwrap_or`、`unwrap_or_else` 或 `if let` 安全解包 |
| `crates/pv-engine/src/ai_tools/mod.rs` 编译报非穷举 match | 新增了 `EngineCommand` 变体，需在 `command_path_fields()` 中显式登记其路径字段 |
