# PVStudio 进化账本（LEDGER）

> 用途：每代闲时任务一节，含对账表、已完成项与证据、指标前后对比、教训、未完成及原因、规则提案、下一代任务书。
> 规则：只增不删（修订需注明）；每条结论附 `文件:行号` 或命令输出；中断时本文件必须仍完整可读。
> 第 1 代建立于 2026-11-24，工位 `feat/idle-gen1`。

---

## 第 1 代｜自改进机制 + AI 建模（2026-11-24）

### 0. 基线（开工时快照）

- main = `54d9803`（任务书撰写时为 `b68fefe`，其间他人合入 4 个提交：裙座螺栓座、弯头真源、吊耳校核、命令面板）
- 四件套基线（本工位同基 commit 实测）：`cargo check --workspace --all-targets` ✅ / `cargo xtask layers` ✅ / `cargo clippy --workspace --all-targets -- -D warnings` ✅ / `cargo test --workspace` ✅ **213 通过 0 失败**（输出存 `/tmp/idle_gen1_baseline.log`，已摘录本节）
- 并行占用：PR #17（feat/gaohui-fidelity）开放中，改 `docs/GAOHUI_PV_RESEARCH_MATRIX.md`、`pv-storage/ghpv.rs`；feat/audit-p0-p1 的成果已以 squash 提交 `1d38a7a` 合入 main；TASK_BOARD 另有 skirt-chair 条目标"待审"（提交已在 main）。

### 1. 轨道 A 对账表（《优化方向》P0/P1 工作包 × main@54d9803 实况）

> 依据文档：`docs/huyang-pv_优化方向_20261123.md`（会话工作区）+ `审查报告/PVStudio_huyang-pv_代码库审查报告_20261123.md`。
> 状态口径：已修＝目标全部达成；部分修＝主口径已修但留有明确缺口；仍开放＝主体未动。证据均为本工位（=main 同基）实测。

| 工作包 | 状态 | 证据（main@54d9803） | 备注 |
|---|---|---|---|
| WP1.1 开孔补强口径 | 部分修 | `pv-calc/src/strength_report.rs:507-519`：d_op=接管口径+2*C2 ✓、δet 有效厚度 ✓、B 名义厚度口径 ✓（`1d38a7a`）；内联测试 `h1_opening_reinforcement_uses_corroded_d_op_and_nominal_b_width`（:2029） | 缺口：①d_op 用 `dn_mm.max(15.0)` 近似接管内径（模型仅存 DN，无内径字段，属数据层限制）；②负压容器式(6-4)外压补强路径未实现；③golden 目录未建 |
| WP1.2 材料查表 fail-closed | 已修 | `pv-calc/src/handbook.rs:205-214,398-399`：S30403(304L) 独立条目 ✓；`strength_report.rs:483-488,539-553,1939`：`mat_exact=false` → 构件 TBD 告警且 `passed=false`（`1d38a7a`）；测试 `h2_unknown_material_and_s30403_are_strictly_handled`（:2043） | 初判"部分修"系 grep 关键词失误（bool 解构名为 mat_exact），复核实为已修——教训见 §6 |
| WP1.3 卧式静液柱 | 已修 | `strength_report.rs:190-264`：GB/T 150.1-2024 4.4.2 b) + NB/T 47003.1 计入卧式液柱；测试 `h3_horizontal_atmospheric_vessel_includes_hydrostatic_head`（:2075） | — |
| WP1.4 外压最不利壳体 | 仍开放 | `strength_report.rs:181,251-255`：仍按最大外径挑单一壳体；`:605` 外压 0.1 硬编码 | 本代修壳体遍历部分（A-2）；0.1 全负压假设值保留并显式标注（真实外压值需设计数据承载，列为待办） |
| WP1.5 试验应力 σT≤0.9Relφ | 仍开放 | `pv-calc/src/compliance.rs` 全文无 `0.9`/`Rel` 校核；`pv-standards/handbook_tables.rs` Q&A 已声称有此能力 | 本代修（A-3） |
| WP1.6 划类文案 + 塔器溯源 | 部分修 | 划类：`compliance.rs:144` 用 `working_pressure_mpa`（工作/设计压力已分离），phase 为入参（:679 起为测试代码）✓；塔器：`tower_wind.rs:214,246,254` βz/T1=0.015H√(λ/10)/0.67H 无 TODO(溯源) 标注 | 塔器 TODO 标注本代补（A-4）；系数本体换标准式留待有标准原文后做 |
| 方向一机制：golden 目录 | 仍开放 | `ls crates/pv-calc/tests/` 不存在 | 本代随 A-2/A-3 建立 `tests/golden/` 并迁移新算例 |
| WP2.1 交付包 hazard 推断 | 已修 | `apps/pv-desktop/src/main.rs:306,908` 从 `infer_hazard_group` 推导；`project_dialogs.rs:156,1660-1711` 弹窗预填+可覆盖 | 人工覆盖留痕未见专门记录，列入下一代观察 |
| WP2.2 TBD 33/33 + 列级输出 | 已修 | `pv-fab-quote/src/pricing.rs:329-371`：33 项全覆盖；`quote14.rs:683` 列级 `"TBD"`；`:667-671` 总额横幅 | — |
| WP2.3 证书 fail-closed | 已修 | `pv-model/src/enterprise_db.rs:214,244` 格式校验+fail-closed；测试 `h6_cert_expiry_is_fail_closed_and_m9_pqr_uses_exact_tokens`（:1036） | — |
| WP2.4 covers 精确匹配 | 已修 | `enterprise_db.rs:99-141`：分词全等 + 复合板双覆盖判定 | — |
| WP2.5 种子库保存确认 | 已修 | `apps/pv-desktop/src/enterprise_db_dialog.rs:44-45,176-187`：显式勾选确认后才解除标记 | — |
| 方向三：csv_escape 收敛 | 部分修 | `rg "fn csv_escape"` = 3 处（pv-calc/strength_report.rs、pv-desktop/enterprise_db_dialog.rs、pv-desktop/project_dialogs.rs）；目标 1 处（pv-model::policy） | 本代修（A-5）；pv-calc 是 L2 依赖 L1 pv-model，分层合法 |
| 方向三：分组取值点统一 | 已修 | main.rs:306/908、project_dialogs.rs:1660 均走推断；`rg "Group2General"` 硬编码取值点清零（弹窗内为可覆盖的预填初值，符合"预填+留痕"口径） | — |
| 方向三：命令注册表派生 | 仍开放 | `pv-engine/src/lib.rs:1474` `registered_commands()` 手写静态表（49 条）vs `EngineCommand` 68 变体（awk 实测），漏 ~19 条 | 本代修（并入轨道 B 命令面补全） |
| 方向三：escape_js 补 `<` | 已修 | `pv-export/src/html_viewer.rs:503` `.replace('<', "\\u003c")` | — |
| 方向四：MaterialPreset serde(default) | 已修 | `pv-model/src/lib.rs:343-345` 结构级 `#[serde(default)]` + `Default` impl，7 字段全兼容 | — |
| 方向四：schema_version 提示层 | 部分修 | `pv-storage/src/pvdoc.rs:91-92` 拒绝 schema_version=0 或 >MAX（`UnsupportedSchemaVersion`） | "文件较新请升级"文案层未见（错误可读性待改）；本代不扩（P2 边缘），记录留痕 |
| 方向四：is_sample_seed 旧文件语义 | 仍开放 | `enterprise_db.rs:494` serde 缺省 false → 旧 .pvedb（无该字段）加载即"正式库"，与"视为未验证"目标相反 | 需要 `#[serde(default = "default_true")]` 迁移策略 + 旧库识别，涉及存量数据判断，本代列为待办不盲改 |
| 方向四：xtask 解析加固 | 仍开放 | `xtask/src/main.rs:31-58` 手写解析仅认 `[dependencies]` 段；dev-deps / target.*.deps / package= 改名三类绕过 | 本代修（A-6，扩展解析器+夹具单测；不引入 cargo_metadata，等效加严） |
| 方向四：无头纯净扩 pv-server/pv-cli | 仍开放 | `xtask/src/main.rs:107-110` 规则 1 仅查 `layer <= 4`；:26 注释却声称"含无头服务端"——注释与实现不符 | 本代修（A-7，把 pv-server/pv-cli 纳入 GUI 依赖禁令并配测试） |
| 方向四：CI 固定工具链 | 仍开放 | `.github/workflows/ci.yml:28,55` `dtolnay/rust-toolchain@stable` 浮动；`Cargo.toml:29` 注明 rust-version 已移除 | 涉及全员工具链切换的副作用，本代不盲改，列入"需用户决定" |

**汇总**：已修 11 ｜ 部分修 4 ｜ 仍开放 7 ｜ 已被他人认领 1（GAOHUI 矩阵勘误属 PR #17 范围，本工位跳过，见 §5）。

### 2. 本代修复清单（进行中，一条一提交）

| 编号 | 内容 | 状态 | 提交 |
|---|---|---|---|
| ~~A-1~~ | ~~WP1.2 缺口：exact_match 告警~~ 复核发现已修（见对账表勘误），撤销 | 无需修 | — |
| A-2 | WP1.4：外压校核遍历全部圆筒壳取最不利（替代最大外径单壳） | ✅ 已修+golden | fcb1bc4 |
| A-3 | WP1.5：试验压力应力比取全元件最小值 + σT≤0.9Relφ 纯函数与 TBD 显式化 | ✅ 已修+golden | dd58e9b |
| A-4 | WP1.6 塔器自创系数补 TODO(溯源) 标注 | ✅ 已修 | b9af8f1 |
| A-5 | 方向三：csv_escape 收敛 pv-model::policy 单一实现（3→1） | ✅ 已修+契约测试 | 78a17ea |
| A-6 | 方向四：xtask 依赖解析堵三类绕过（含夹具单测） | ✅ 已修 | c7a4eaa |
| A-7 | 方向四：无头纯净禁令覆盖 pv-server/pv-cli | ✅ 已修+单测 | b80ad6f |

修复后四件套全绿、测试 213→222。

### 3. 指标前后对比

| 指标 | 基线 | 收尾 | 采集方式 |
|---|---|---|---|
| 四件套 | 全绿 | 待测 | 本节 §0 |
| 测试总数 | 213 | 待测 | `cargo test --workspace` 汇总 |
| 高危仍开放 | 0（H1-H6 均已修，见对账） | 待测 | 对账表 |
| 中危仍开放（P1 范围） | 7 项工作包缺口 | 待测 | 对账表 |
| 命令注册表覆盖率 | 49/68 | 待测 | 轨道 B 实现 |
| csv_escape 定义数 | 3 | 待测 | `rg -c "fn csv_escape"` |
| ai-bench 用例数 / 基线成绩 | 0 / — | 待测 | 轨道 B |

### 4. 口径变化留痕（结果转保守）

| 变化 | 依据 | 影响面 |
|---|---|---|
| 外压稳定性由"最大外径单壳"改为"全部圆筒逐壳取最不利" | GB/T 150.3 外压初算本须逐壳校核 t/D、L/D（审查中危4） | 多壳体且薄壁小壳不是最大壳的设备，结论可能由"通过"转"失稳预警"（转保守） |
| 试验压力应力比由"最后遍历元件"改为"各受压元件 [σ]/[σ]^t 最小值" | GB/T 150.1 注2（仓库 handbook Q&A 亦声明该口径） | 混装低比值材料（如 Q345R 高温段与不锈钢混用）的设备 pT 计算值升高（转保守） |

### 5. 未完成项与阻塞原因

- `GAOHUI_PV_RESEARCH_MATRIX.md` AI 表述勘误：PR #17（feat/gaohui-fidelity）正在改该文件（实测 `git diff main --name-only` 命中），按任务书跳过。
- WP1.1 的 d_op 接管内径化：模型侧无接管内径字段（仅 DN），需数据模型决策，本代不动。
- CI 工具链固定 / is_sample_seed 旧文件语义：影响面涉及全员环境与存量数据，列入"需用户决定"。

### 6. 教训（随做随记）

1. **对账要用消费侧关键词，不能用定义侧**：WP1.2 初判"部分修"是因为 grep `exact_match`，而调用侧把该 bool 解构成了 `mat_exact`——对账结论差点失真。复核任何"未消费"判断前先看解构名。
2. **测试期望的手算值也会错**：golden 测试两次失败都是我自己的算术错误（1313/17、CR 触发引号包裹），不是实现错。先验证期望值再怀疑实现。
3. **BSD sed 不支持 `+N` 相对行号**，zsh 里 `==` 未引用会被当 glob——PLAYBOOK 已记。
4. **集成测试（tests/ 目录）编译 lib 时不带 cfg(test)**，调试 eprintln 不生效，浪费一轮排查。

### 7. 规则提案

（收尾时填写）

### 8. 下一代任务书

（收尾时填写）
