# PVStudio 进化账本（LEDGER）

> 用途：每代闲时任务一节，含对账表、已完成项与证据、指标前后对比、教训、未完成及原因、规则提案、下一代任务书。
> 规则：只增不删（修订需注明）；每条结论附 `文件:行号` 或命令输出；中断时本文件必须仍完整可读。
> 第 1 代建立于 2026-11-24，工位 `feat/idle-gen1`。

---

## 第 1 代｜自改进机制 + AI 建模（2026-11-24）

### 0. 基线（开工时快照）

- main = `54d9803`（任务书撰写时为 `b68fefe`，其间他人合入 4 个提交：裙座螺栓座、弯头真源、吊耳校核、命令面板）
- 四件套基线（本工位同基 commit 实测）：`cargo check --workspace --all-targets` ✅ / `cargo xtask layers` ✅ / `cargo clippy --workspace --all-targets -- -D warnings` ✅ / `cargo test --workspace` ✅ **213 通过 0 失败**（输出存 `/tmp/idle_gen1_baseline.log`，已摘录本节）
- 并行占用：PR #17（feat/gaohui-fidelity）开放中，改 `docs/archive/GAOHUI_PV_RESEARCH_MATRIX.md`、`pv-storage/ghpv.rs`；feat/audit-p0-p1 的成果已以 squash 提交 `1d38a7a` 合入 main；TASK_BOARD 另有 skirt-chair 条目标"待审"（提交已在 main）。

### 1. 轨道 A 对账表（《优化方向》P0/P1 工作包 × main@54d9803 实况）

> 依据文档：`docs/huyang-pv_优化方向_20261123.md`（会话工作区）+ `审查报告/PVStudio_huyang-pv_代码库审查报告_20261123.md`。
> 修订注（2026-11-30）：上列两份依据文档为第 1 代开工时的会话工作区文件，未纳入仓库，跨机不可复核；本表结论以「证据」列的 `文件:行号` 与命令输出为准。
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
| 四件套 | 全绿 | **全绿** | 本节 §0 + 收尾实跑 |
| 测试总数 | 213 | **255**（+42） | `cargo test --workspace` / `xtask metrics` |
| 高危仍开放 | 0（H1-H6 均已修，见对账） | 0 | 对账表 |
| 中危仍开放（P1 范围工作包缺口） | 7 | **1**（仅 schema_version 文案层，P2 边缘） | 对账表 |
| 命令注册表覆盖 | 48 条/68 变体（漏 20） | **86 条，68 变体全覆盖**（exhaustive 测试锁死） | `xtask metrics` |
| csv_escape 定义数 | 3 | **1**（pv-model::policy） | `xtask metrics` |
| golden 算例 | 0 | **4**（crates/pv-calc/tests/golden/） | `xtask metrics` |
| ai-bench 用例数 / 成绩 | 0 / — | **13 例；双通道（手写规格基线 / 模板规划器）字段准确率与不变量通过率均 100%** | `pv-cli ai-bench run` + ai-bench/last_run_*.json |

### 4. 口径变化留痕（结果转保守）

| 变化 | 依据 | 影响面 |
|---|---|---|
| 外压稳定性由"最大外径单壳"改为"全部圆筒逐壳取最不利" | GB/T 150.3 外压初算本须逐壳校核 t/D、L/D（审查中危4） | 多壳体且薄壁小壳不是最大壳的设备，结论可能由"通过"转"失稳预警"（转保守） |
| 试验压力应力比由"最后遍历元件"改为"各受压元件 [σ]/[σ]^t 最小值" | GB/T 150.1 注2（仓库 handbook Q&A 亦声明该口径） | 混装低比值材料（如 Q345R 高温段与不锈钢混用）的设备 pT 计算值升高（转保守） |

### 5. 未完成项与阻塞原因

- `GAOHUI_PV_RESEARCH_MATRIX.md` AI 表述勘误：PR #17（feat/gaohui-fidelity）正在改该文件（实测 `git diff main --name-only` 命中），按任务书跳过。
- WP1.1 的 d_op 接管内径化：模型侧无接管内径字段（仅 DN），需数据模型决策，本代不动。
- CI 工具链固定 / is_sample_seed 旧文件语义：影响面涉及全员环境与存量数据，列入"需用户决定"。

### 5.5 本代总结（2026-11-24 收尾）

三轨道全部落地，20 个提交（b0f641e..fa5a2d8），65 文件 +7308/-347 行，四件套全绿 255 测试（基线 213）：

- **轨道 A**：对账表 23 项工作包核清（已修 11/部分修 4/仍开放 7/他人认领 1）；修 6 项（A-2~A-7）全部 TDD 带测试；两处口径转保守已留痕（§4）。
- **轨道 B**：DesignSpec(L1)→BuildPlan+run_plan(L4)→selfcheck 闭环全线打通；7 型式 round-trip diff=∅；命令注册表 exhaustive 门禁 + 补 38 条；MCP 新增 9 工具（含规格闭环 4 件与产品侧 4 件）+ path 白名单（覆盖 execute 旁路）；确定性模板规划器（同义词/数值抽取/CSV 两区/底模继承）+《建模技能说明》；ai-bench 13 例双通道基线。
- **轨道 C**：LEDGER/PLAYBOOK/xtask metrics（开发侧）+ 修正样本/参考底模（presets 自播种）/基准生长 promote（产品侧）全部落存储层并经 MCP 暴露。
- 设计文档 v1 经独立评审子智能体 13 项意见（9 个"与仓库现实不符"）全部处置后出 v2——评审结论存附录 A 对照表。

### 6. 教训（随做随记）

1. **对账要用消费侧关键词，不能用定义侧**：WP1.2 初判"部分修"是因为 grep `exact_match`，而调用侧把该 bool 解构成了 `mat_exact`——对账结论差点失真。复核任何"未消费"判断前先看解构名。
2. **测试期望的手算值也会错**：golden 测试两次失败都是我自己的算术错误（1313/17、CR 触发引号包裹），不是实现错。先验证期望值再怀疑实现。
3. **BSD sed 不支持 `+N` 相对行号**，zsh 里 `==` 未引用会被当 glob——PLAYBOOK 已记。
4. **集成测试（tests/ 目录）编译 lib 时不带 cfg(test)**，调试 eprintln 不生效，浪费一轮排查。
5. **独立评审是设计正确性的最强杠杆**：v1 有 9 处与仓库现实不符（dispatch 无失败信号/向导不 push_undo/裙座非附件/UpdateProjectMeta 全量覆盖等），全部靠"没看过设计过程的子智能体带行号核实"抓出——本代最高性价比的一步。
6. **自引用指标陷阱**：xtask metrics 扫描"fn csv_escape"数到了自己源码里的字符串；注释行也会虚增计数——指标扫描要排除自身与注释，并用夹具单测锁口径。
7. **基准首跑的双通道定标**：不变量阈值先按实测校准再入库（两通道统一口径），否则"拍脑袋阈值"会把构建正确的通道误判失败；本代用例偏易（显式数值），模板规划器即满分——区分度要靠下一代的隐含知识用例。

### 7. 规则提案（供用户裁决，未改 AGENTS.md）

1. **教训机制化的执行口径**：凡账本教训能写成测试/门禁的必须写（本代已示范：exhaustive 注册表测试、白名单测试、xtask 解析器夹具）。建议在 AGENTS.md 增补一句"新教训入库时同步评估可否转为测试/门禁"。
2. **MCP 落盘路径默认白名单**：pv-cli MCP 现默认限制在启动 cwd（PVSTUDIO_WORKSPACE 可扩）。建议桌面端集成 MCP 时沿用同一策略，写入 AGENTS.md 第 6 条沙盒纪律。
3. **ai-bench 期望值变更需双人复核**：防"改期望凑分"。建议 TASK_BOARD 约定：改 cases/ 期望值须在提交说明列出理由并由另一会话复核。

### 8. 下一代任务书（第 2 代草案）

前置：先跑 `cargo xtask metrics` + 对账本表重查 main 现状（本表基线：feat/idle-gen1@fa5a2d8）。

轨道 B 纵深：
1. **基准拉开区分度**：新增 ≥8 条隐含知识用例——NL 里口语描述管口（"顶部DN100人孔，底部排净DN50"）、需要标准查表的默认（法兰 PN 配对、最小壁厚）、多段变壁厚壳体、立式含罐顶附件；模板规划器预计跌破 60%，由此获得真实改进斜率。
2. **refine 自动回灌**：把 SelfcheckReport.diffs 映射回 spec 字段（当前模板规划器 refine 恒 None）；外部智能体路径验证"3 轮收敛"真实发生。
3. **DesignSpec v2 扩型**：SphericalTank（ShellKind 枚举化）/Silo（锥斗段）、多装配点（assemblies: Vec）、换热器管束细节字段。
4. **CSV 全表协议扩展**：封头/支座/内衬分区。

轨道 A 收尾：
5. schema_version"文件较新请升级"可读提示层（中危 12 剩余缺口）；is_sample_seed 旧 .pvedb 迁移策略（需用户确认口径）。
6. CI 工具链固定（rust-toolchain.toml——需用户决定版本与全员影响）。
7. WP1.1 剩余：负压容器式(6-4)补强路径；d_op 接管内径化（需模型加字段）。

轨道 C：
8. 修正样本→模板参数自动沉淀（当前仅记录差异）；底模检索加入"型式+Di+厚度"三维。
9. `pv-cli ai-bench promote` 草稿的输入自动回填（当前需人工补全 nl/csv）。

---

## 第 2 代｜复核驱动的勘误 + 基准区分度与规划器隐含知识（2026-11-24）

> 起点复核：main 已前进（e4857a8 他人合入 AI 工艺建模面板等 5 提交，主题与本工位 AI 建模有重叠，合并时需人工审阅）；feat/idle-gen1 全绿 255 测试。

### 0. 第 1 代交付物勘误（本代核心——"复核上一代"先于"扩展下一功能"）

对第 1 代汇报与账本逐条取证复核，发现并修正：

| # | 勘误 | 定性 | 修正 |
|---|---|---|---|
| E-1 | 对账表"分组取值点统一=已修"的证据（rg 清零）不成立——实际存在 main.rs:297（infer_hazard_group 的无标签页兜底）与 project_dialogs.rs:1374（单选项文案） | **证据错、结论对** | 证据改写；结论维持 |
| E-2 | 对账表 WP1.6"划类文案✓"：相态在**全部 5 个调用点**硬编码 GasOrLiquefiedGas，工作压力位全部传设计压力（strength_report.rs:171-175、engine lib.rs:1109/1190/2623、fab-quote quote14.rs:185/capp.rs:91） | **判定偏宽** | 计算书与划类文案补如实说明（模型未单独录入工作压力/相态）；独立录入留待模型层扩字段 |
| E-3 | A-3 提交说明称"应力比取各受压元件最小值"——实现只遍历圆筒/球壳，注 2 原文含封头/接管/法兰/紧固件；且 4.7.3 的 σT 校核**前提**是"采用大于规定最低值的试验压力"，第 1 代在计算书无条件写"暂未完成该项校核，交付前须人工补核"系误导（原文核对：审查子报告 1-审阅者.md:12 + 抓取件 GB 150.1—2011 4.7.2.2/4.7.3） | **实现不完整+表述超报** | TestPressureRatio 覆盖圆筒/封头/锥壳/球壳/平盖/管板/设备法兰/膨胀节+接管，covered/uncovered 如实记录；紧固件（许用表未收录）显式列未计入；σT 改条件式陈述；golden 新夹具三档比值互不相同保证判别力 |
| E-4 | 注册表计数：基线实为 **49 条/68 变体（漏 19）**（曾误记 48/漏20、metrics 口径漂移 87→86）；MCP 新增实为 **8** 工具（曾报 9） | **计数错误** | 全部改程序化统计；metrics 扫描口径锁定 |
| E-5 | 注册表补录 37 条在命令面板成为"点了没反应"的死条目（面板仅 main.rs:992 `_ => {}` 兜底），且其中 1 条 description 含品牌名（面板悬浮提示展示 description+id，红线） | **真实缺陷+红线违规** | RegisteredCommand.palette_visible（49 可见/37 API-only）、export.ghpv→export.compatible_package、面板过滤、xtask layers 新增面板接线门禁（可见必须接线/隐藏不得接线，夹具单测） |
| E-6 | path 白名单两处真实漏洞：根内链接→根外目录且目标不存在时漏放（create_dir_all 顺链接外写）；macOS /var→/private/var 使根内绝对路径被误拒；execute 旁路靠 JSON 键名扫描可绕过 | **安全缺陷** | 白名单重写：最深存在祖先解析符号链接→真实位置判定根内（先解析后判定）；command_path_fields 穷举 match 点名 16 个路径字段（无通配臂，新增变体不入即编译失败） |
| E-7 | 换热器管口父构件错位：向导链序 左封头→前管箱筒体→管板→主壳体 且管箱与主壳同径，第 1 代"首个最大内径圆筒"把管口全挂到管箱（探针实证：前管箱 L400/主壳 L3000 同 Di） | **真实缺陷**（gen1 测试只断言反提值、不断言父构件，查不出） | primary_shell_id 单一约定（同径取最长）反提/构建共用；测试直接断言父构件名=主壳体筒体 |
| E-8 | DesignSpec 的 TBD→待澄清靠手工清单，泛泛待澄清即可绕过校验 | **校验可绕过** | tbd_paths 由来源标注自动派生路径全集；sync_open_questions 入口统一（parse_spec_json 自动同步）；校验按路径逐项点名 |

勘误提交：主壳体单一约定 / palette_visible+改名 / builder+refine+BYOK / 注2覆盖+划类文案 / 白名单重写 / 面板过滤+接线门禁（6 个 fix/feat 提交，追加在 feat/idle-gen1，不改写历史）。**对账表状态修订**：仍开放 7→新增 1（划类工作压力/相态独立录入，模型层字段）≈8；其余判定维持。

### 1. 第 2 代新增：基准区分度递进与规划器隐含知识

- 基准 13→**18 例**：新增 bench-014（NL 管口语义+两端封头）、015（人孔缺省 DN450）、016（材料别名 304→S30408）、017（CSV 法兰选型列 PL/FF——WN/RF 恰为模型默认值无判别力，改判别性期望）、018（塔器裙座）；不变量按实测定标（构建有效性口径，两通道统一）。
- 规划器第 2 代能力：NL 管口逐短句解析（位号 M/N 序、方位→角度映射标待确认）、封头解析、材料别名（与 handbook 同口径）、CSV 法兰列 10-12；修 unwrap_or 急切求值陷阱（缺省 DN 分支改 match，否则带 DN 的段被 continue 跳掉）。
- **改进斜率（本代核心指标，模板通道 18 例）**：字段 0.8854→**1.0000**，不变量 0.9091→**1.0000**；外部智能体通道恒 1.0/1.0；last_run_template_pre.json 留档改进前。
- **定性（如实）**：本批隐含知识为词表级（方位词/别名/缺省 DN），一次实现即满分，区分度再次抹平；**第 3 代需标准查表类用例**（最小壁厚、法兰 PN-压力-温度配对、开孔补强判据）——该层知识模板规划器无法靠词表达到满分，才是真实的长期区分度。

### 2. 第 2 代指标

| 指标 | 第 1 代收尾 | 第 2 代收尾 |
|---|---|---|
| 四件套 | 全绿 255 | **全绿 274**（+19） |
| ai-bench 用例 | 13 | **18** |
| 模板通道（18 例） | — | 改进前 0.8854/0.9091 → 改进后 **1.0/1.0** |
| 命令注册表 | 86 条全 68 变体 | 86 条 + **palette_visible 二分（49 可见/37 API-only）+ 接线门禁** |
| golden 算例 | 4 | **7**（注2 覆盖/划类文案/外压/σT） |
| 白名单测试 | 正反 3 路 | **符号链接三态+穷举点名+execute 多字段正反** |

### 3. 第 2 代教训

1. **汇报与账本的数字必须程序化统计**：49 vs 48 之差源于目测；metrics 漂移源于扫描口径未锁死。已固定：一切计数走 `cargo xtask metrics` 或脚本断言。
2. **"已修"结论的证据必须是可复现命令输出，且要构造反例**：E-1 的 rg 模式没包含 unwrap_or 兜底与文案形态；E-7 的测试只断言反提值不断言父构件——证明测试的判别力要看"它会不会在错误实现下失败"，管口父构件探针（三筒链序打印）是靠实证补的。
3. **修复类工作同样先写失败测试**：白名单两处漏洞都是"先写失败测试→确认 RED→重写"找到的（符号链接测试第一版夹具自身错误还暴露了 /var→/private/var 陷阱）。
4. **unwrap_or 的参数急切求值**：分支里写 continue/divergent 逻辑必须用 match——否则无条件执行。
5. **门禁插桩用括号配平定位函数边界**：正则找 `Ok(())` 会命中别的函数（本代实际覆盖了 bump 函数的返回）。
6. **期望值先自检**：golden 夹具的"手算前提"（三档比值互不相同）应在测试内运行时断言，判别力才可靠。

### 4. 第 3 代任务书

1. **标准查表类基准**（≥6 例）：最小壁厚与 DN 刚度、法兰 PN-压力-温度配对、开孔补强是否需另补强判据——模板规划器预计无法满分，获得真实长期区分度；允许规划器输出 StandardLookup 引用仓库内标准表（pv-standards）来源。
2. refine 深化：diffs 字段路径→规划器修正（当前仅 DRC 驱动）；验证 3 轮收敛在标准查表场景真实发生。
3. 划类工作压力/相态独立录入：PvDocument.meta 扩字段（working_pressure_mpa、medium_phase），全部 5 个调用点切换，E-2 收口。
4. spec 入口收口：所有构造 DesignSpec 的路径（MCP/桌面弹窗/规划器）强制走 parse_spec_json。
5. 稳健性：ai-bench 期望值变更双人复核规则（LEDGER §7 提案 3）落地为 TASK_BOARD 约定。

### 5. 与 main 的同步（第 2 代收尾时实测）

复核发现**第 1 代 23 提交已被并行会话合入本地 main**（TASK_BOARD 标 PR #21 已合；origin/main 尚未推送）。按守则将本地 main（34995d6，含 lifting-lug-and-drc 收尾与"向导材质密度同步"a27fcde）merge 进本分支，冲突 3 处全解：

- spec_builder：main 侧已独立完成 E-7 同款修复（locate_shell_id 薄包装委托 primary_shell_id）——两侧意图一致，采用 main 侧包装；
- BatchTransaction 新变体接住三道穷举门禁：spec_registry exhaustive match（main 自动合并已带臂，删除我重复补的臂）、command_path_fields 补**递归内嵌命令**路径点名（BatchTransaction.commands 可能携带路径）、注册表 5 条新条目补 palette_visible；
- **门禁首战立功**：4 条 main 新命令（ai.modeling_panel/batch_material/batch_liquid_insulation/custom_formula）桌面已接线但初始标 API-only——接线门禁当场报"口径矛盾"，转可见后通过；edit.batch_transaction 确未接线保持 API-only；
- main 的材质密度同步未击穿 ai-bench 不变量阈值（构建有效性口径），双通道复跑仍 1.0/1.0，无需重定标。

### 6. 状态

- 分支 feat/idle-gen1 @ 合并 main 后 10 个本地提交（相对 main；第 1 代 23 提交已在 main），四件套全绿 **290 测试**，TASK_BOARD 第 1.5/2 代行待审（已更新）。
- 待用户裁决：推送（本分支 9+ 提交；本地 main 领先 origin/main 亦未推送）、规则提案、标准原文；以及 PR #17 作者知会（E-5 品牌名红线与其工作面相关）。

### 第 2 代追加：GB 150.1—2011 原文对照（用户指示"查看标准对照"，2026-11-24）

对照材料：审查时抓取的 GB 150.1—2011 全文（.zwork/runs/d9f3d9a1/fetch_content-call_f606b249b0a.md，含 GB 150.3—2010 全文）。条款号以 2011/2010 版核对——仓库标 2024 版，公式主体（内压式/等面积法/耐压试验系数）未变但 2024 条款号未核，声明此局限。

| 条款 | 原文要点 | 仓库实现 | 结论 |
|---|---|---|---|
| 4.7.2.2.1/4.7.2.2.2（式4-3/4-4） | 液压 pT=1.25p[σ]/[σ]t；气压 1.10p[σ]/[σ]t | compliance.rs:497=1.25、:508=1.10，乘应力比 | ✅ 一致 |
| 4.7.2.2 注 2 | 各元件（圆筒/封头/接管/法兰/紧固件）[σ]/[σ]t 取最小 | TestPressureRatio 全元件取小+covered/uncovered 如实（第 2 代修） | ✅（紧固件未计入已披露） |
| 4.7.3（式4-7/4-8） | σT≤0.9ReLφ（液压）/0.8（气压），条件=采用高于最低值的试验压力；ReL 三类材料定义不同；σT 公式圆筒/球壳两式 | 条件式陈述+三类定义已补；圆筒式纯函数已实现；**球壳式(4-8)未实现**（函数未覆盖、如实未宣称） | ✅ 陈述/⚠ 球壳未实现 |
| 4.7.1.6/4.7.2.3（式4-5/4-6） | 外压/真空容器以内压试验 1.25p/1.10p，不乘比值 | **原 p≤0 一律判常压充水试漏——真空容器试验压力错位（本次修）** | ❌→✅ 本次修复（golden 2 例） |
| 4.7.1.7 | 多腔容器各腔按各自设计压力并校核相邻壳壁稳定性 | A/B 腔压力字段有，试验压力仅输出 A 腔 | ⚠ 未实现（列账本） |
| 4.8/4.9 | 免除耐压试验的安全措施、泄漏试验 | 未实现 | ⚠ 未实现（列账本） |
| GB 150.3 内压圆筒式 | δ=p·Dc/(2[σ]tφ−p) | estimate_cylinder_thickness 同形态 | ✅ 一致 |
| GB 150.3 外压图算法 | A→B 曲线查图 | 弹性失稳解析近似（预警用）已补 TODO(溯源)；图算法未实现，计算书外压容器段已加"不作设计依据"声明 | ⚠ 未实现（已声明） |

新增提交 1 个（真空试验分支+对照勘误），四件套全绿 **292 测试**。未实现项转入第 3 代任务书候选：多腔试验压力、球壳 σT 式、外压图算法（需标准图表数字化）。
---

## 架构解耦 Phase 0~2 施工账（2026-11-30 ~ 12-01，闲时任务多代理）

### 1. 交付总账

| 阶段 | 分支 | PR | 合并 SHA | 测试数 | 施工方 |
|---|---|---|---|---|---|
| Phase 0 基线与门禁 | feat/baseline-and-gates | #83 | `3510895` | —（CI 三绿含 Windows 首跑） | 主会话 |
| Phase 1-3 命令域收口 | feat/arch-engine-result | #84 | `c21f7db` | 606（基线 605，+6） | 子代理 B 写盘 + 主会话接手修完 |
| Phase 1-1 2D IR 下沉 | feat/arch-drafting-ir | #85 | `72a6e9a` | 616（+10） | 子代理 D 全自主闭环 |
| Phase 2-3 弹窗预览 | feat/arch-dialog-sheet-preview | #86 | `61f2652` | 629（+13） | 子代理 E 半成品 + 主会话接手 |
| Phase 1-2 存储加固 | feat/storage-hardening | #88 | `3d1b2a2` | 636（+7） | 主会话从零实施 |
| Phase 2-2 双无头部门 | feat/arch-headless-ai-ext | #87 | `4f7e833` | 611（planner 12 随迁 pv-ai，pv-ai 14 + pv-ext 5 在册） | 子代理 C 半成品 + 主会话续完 |

DoD 达成：pv-model 零 `std::fs`（grep 0）；pv-engine 零中文子串判错（grep 0）；`CadLayer` 非标 DWG 图层无损 serde 往返；桌面零相对路径写用户数据 + 旧数据自动迁移（先备份失败回退）；pv-ai/pv-ext 无 GUI 环境测试通过；弹窗防乱序缓存 + TBD 签发拦截门。基线 tag `v2.3.0` @ `50c6a00`。

### 2. 踩坑与教训（本轮实证）

1. **子代理 shell 故障（spawn /bin/zsh ENOENT）**：B 全程、E 中途（配额上限）、主会话一次（worktree cwd 自删）。B/E 均按守则如实声明停手，代码留盘；接手方先验编译再修，严禁把未验证代码当已验证。
2. **接手修复的四类通病**（B 产物）：workspace deny expect/expect_err 红线（测试也 deny，改 `ok_or(..)?`/`match`/`map_err` 惯例）；穷举门禁测试未适配新枚举（spec_registry 改双枚举映射）；进程级全局计数竞态（scene.revision "恰好+1" 断言在并行测试下不成立，改严格变化 + 撤销栈 +1）；漏改 `#[deprecated]` 调用点。
3. **构建位协议迭代**：标记文件 `/tmp/pv_build_slot_free` + `pgrep -x cargo/rustc` 双判据；持锁方异常退出会死锁（B 轮实测），需人工 `touch` 复位；全机单 cargo 红线成立（16GB）。
4. **GitHub API 瞬时 EOF**：#83/#84 合并调用两次 EOF，重跑脚本即成；#87 CI 事件从未触发（push→create 时序 + reopen 均无效），**rebase 解决冲突后 force push 的 synchronize 事件必触发**——rebase 解冲突是治本路径（还顺手消化了与 #88 的 Cargo.toml deps 冲突）。
5. **shell cwd 自删事故 ×2**：从 worktree 内部删自身目录 → cwd 失效全部 shell 报 ENOENT；恢复法 = Write 工具在该路径重建一个文件让 cwd 复活再切走。规矩：删 worktree 一律从主仓发起。
6. **Rust 2024 保留字**：`gen` 成为保留字（局部变量命名撞车）；`with_file_name`/`std::fs::read(impl AsRef)` 等值传递陷阱——`fs::read(PathBuf)` 会 move。
7. **遗留 TODO**：Phase 2-1 桌面解构（本轮余量不足，方案解耦五第 1/4 条，建议拆 2~3 PR）；子树 `Arc` Undo（解耦二注记）；4 类弹窗接线（已由 PR #94 完成合入，2026-12-02 勘误）；`ingest/` 迁入与 `AiCommand` 变体承接；控制桥唤醒闭包反转；enterprise 审计迁 pv-calc 与 PvDocContainer 版本化（本轮只落魔数分发既有能力）。

## v2.4.0 升级账（闲时多代理）

> 四张闲时票共享的进度账。任务书：`/Users/apple/Desktop/开发工作区/压力容器/PVStudio-v2.4.0-闲时任务书/`（00-总览 + 票1~票4）。
> 状态口径：待办 / 进行中 / 已合入 feat/v2.4.0 / 未验证 / 顺延。后票开工先读本节；主轨清空后接手前序票未完成的高优先级项。

### 工作包总表

| 编号 | 内容 | 状态 | 分支 | 提交 | 评审结论 | 测试数 |
|---|---|---|---|---|---|---|
| E0 | 全元件往返门禁（13+27 类字段级 diff=∅，穷举防漏） | 进行中（工位 4 个改动文件未提交，无提交） | feat/v240-e0gate | — | 未评审 | — |
| E1 | 编辑不再重置密度（UpdateMain/UpdateAttachment 查询点取实际厚度与设计温度） | 主构件侧已提交待评审；附属件侧进行中（未提交） | feat/v240-mainparts / feat/v240-nozzle-supports | d8e4154（主构件侧） | 未评审 | — |
| E2 | 垫片径向扩展、吊耳 5 个吊装细部落模型 | 吊耳侧已提交待评审；垫片侧进行中（未提交） | feat/v240-nozzle-supports / feat/v240-internal-parts | d6c7d14（吊耳） | 未评审 | — |
| E3 | SetPartVisual 颜色/显隐进撤销栈 | 已提交待评审 | feat/v240-wizard-entry | 32749a1 | 评审中断（磁盘满） | +2 |
| E4 | 装配点三姿态+自定义坐标基、参考底模位姿、主构件偏心覆写编辑入口 | 已提交待评审（底模位姿不进撤销栈，提交说明已注明） | feat/v240-wizard-entry | 4b20bae / 23d38ef / ef008dd | 评审中断 | +3 |
| E5 | 设备法兰反建还原扩展字段且提交不再覆写 MainPartExtraMeta | 已提交待评审 | feat/v240-mainparts | a795998 | 未评审 | — |
| E6 | 构造子件双击跳页签、就地修改扩面、命令面板注册编辑入口 | 已提交待评审 | feat/v240-wizard-entry | 9758736 / ae3c997 / 7ee8bf8 | 评审中断 | 0 |
| E7 | 锥壳折边 0 值往返、CustomPart 反建与更新回归 | 锥壳侧已提交待评审；CustomPart 回归进行中（未提交） | feat/v240-mainparts / feat/v240-internal-parts | efac379（锥壳） | 未评审 | — |
| P0 | 参数缺口总账 docs/ELEMENT_PARAMETER_COVERAGE.md | 进行中（未提交） | feat/v240-e0gate | — | — | — |
| P1 | 主构件细部字段（筒体削边/锥壳偏心翻转/法兰细部/垫片标准/管板连接/膨胀节代号/平盖型式） | 进行中（工位 10 个未提交文件） | feat/v240-mainparts | — | — | — |
| P2 | 附属件细部字段（接管 SCH/补强圈覆写、鞍座/支腿/耳座分项、塔内件/视镜/液位计等） | 进行中（接管支座 2 个 / 内件侧未提交） | feat/v240-nozzle-supports / feat/v240-internal-parts | — | — | — |
| P3 | 平台/梯子细部参数接入内核与出图 | 进行中（未提交） | feat/v240-internal-parts | — | — | — |
| P4 | 向导扩参 + clamp 单一真源 + 超限提示 + B 腔独立 | 已提交待评审 | feat/v240-wizard-entry | 9e8a459 | 评审中断 | +4 |
| T0~T6 | 技术特性表全链路（键名访问层/扩字段/划类收口/弹窗/图纸两区/导出/向导） | 已合入（经 PR #107/#112/#116 入 main，随集成汇入） | feat/v240-techspec-*（远端已随合并删除） | — | CI 三绿 | — |
| S0~S7 | 标准件数据补全（覆盖总账/企标/许用应力/PWHT/核准翻旗/复核/引用/原件清单） | 顺延（票3 因闲时配额未入队，标准数据补录留待后续，非本票范围） | （票3） | — | — | — |
| X1~X5 | 高影响修复（快捷计算假设/导入预检/命令 id/相对路径/审图门禁） | 已合入 feat/v2.4.0（评审 PASS） | feat/v240-x12 / x34 / x5 | e675708 / 132bf35 / 42d8cd2（X1/X2，小修 1924574）＋ b7f2738 / d9684dd / fabebc4 / 91839a6（X3/X4）＋ b35c635 / ded9d9c / bb7d3ee / a382c7d（X5+三杂项，docs e13bee0） | 独立评审 PASS（x5 7/7、x12 7/7+2 小修、x34 7/7） | +32（12+8+12，终态见总控回填） |
| R | 收口发版（集成/CHANGELOG/守则同步/打包脚本/版本/试用包） | 已完成（文档与打包脚本已合入，版本 2.4.0，试用包由总控产出） | feat/v240-rdocs（8 提交，经 64ab11c 合入） | f514680 / 146fb76 / 1b857e9 / a123daf / 4333323 / b383233 / dcbfd7a / 95e67b4；版本 bump 8032ae3 | 独立评审两轮：首轮 5/7 PASS，F1~F6 修复后复核全 PASS | — |

### 票1 开工快照（2026-12-02，总控）

- 基线 origin/main = `78cf82d`，主仓工作树干净；集成工位 `../huyang-pv-v2.4.0`（feat/v2.4.0 ← origin/main）由本票创建。
- 泳道工位：`../huyang-pv-v240-e0gate`（G：E0+P0）、`../huyang-pv-v240-mainparts`（A：E5/E7/E1/P1）、
  `../huyang-pv-v240-nozzle-supports`（B：E2 吊耳/E1/P2 接管支座）、`../huyang-pv-v240-internal-parts`（C：E2 垫片/CustomPart/P2 内件/P3）、
  `../huyang-pv-v240-wizard-entry`（D：E3/E4/E6/P4）。
- 纪律：多代理并行（每包独立评审）；构建位 `mkdir /tmp/pv_build_slot.lock` + pgrep 双判据，`CARGO_TARGET_DIR` 共用主仓 target；
  禁 push / PR / 合并 main / tag；main@78cf82d 已含示意图缩放与报价弹窗固定页脚，不重做。

### 票1 中断记录（2026-12-02 08:30，主会话核实；平台已把票1 标为 completed，但实际只完成一部分）

**实况**：五泳道并行开工后磁盘两次写满（ENOSPC），G/A/B/C 四个实施代理与 D 泳道的评审代理全部中断；D 泳道先行完成。
**尚无任何工作包合入 `feat/v2.4.0`**（集成分支仅有本账的 docs 提交 `476bb18`）。各包真实状态见上表；接手要点：

- `feat/v240-wizard-entry`（D，工作区干净）：8 个提交已过四件套（自述），**独立评审未完成**——接手先评审，通过后合入。
- `feat/v240-mainparts`（A）：E5 / E7 / E1 三个提交已落；工作区另有 10 个未提交文件（P1 进行中）——先 `git diff` 看清再续，禁止丢弃。
- `feat/v240-nozzle-supports`（B）：E2 吊耳提交已落；2 个未提交文件（E1 附属件侧 / P2）。
- `feat/v240-e0gate`（G）：E0 门禁与 P0 文档均在未提交改动里（4 个文件）。
- `feat/v240-internal-parts`（C）：31 个未提交文件、尚无提交（E2 垫片 / CustomPart / P2 内件 / P3）——量最大、最需先保全：接手先 `cargo check -p …` 验编译，能过就按包拆成提交。

**根因与教训（后续票必须遵守）**：
1. **无人值守运行中总控不得在子代理还在运行时结束回合**——回合一结束平台即把该票标为 completed（本次实证）。派发子代理后必须用前台轮询保持回合存活（`until [ -f /tmp/pv_v240_done_<包> ]; do sleep 30; done`，单次 Bash 上限 10 分钟，超时续轮询），子代理结束时 `touch` 标记文件并把汇报写入 `/tmp/pv_v240_report_<包>.md`。
2. **磁盘**：开工前 `df -h /`，可用 < 20G 先清理（各工位本地 `target/`、主仓 `target/debug/incremental`；仍不足再清 `target/debug/build`，等同冷编译约 10 分钟）。本次主仓 target 涨到 29G（`debug/build` 21G：多工位各自一套产物长期累积）。
3. **共享 target 的跨工位增量缓存污染**：不同工位同 crate 定义不一致时出现「不可能的编译错误」，已清理 incremental；后续所有 cargo（含 `git commit` 触发的 pre-commit）统一 `export CARGO_TARGET_DIR=…/huyang-pv/target CARGO_INCREMENTAL=0`，遇到怪异编译错误先 touch 本工位改过的 crate 源文件再判断。
4. **构建位死锁**：代理被 ENOSPC 杀死后锁未释放（本次已复位）。取锁前判据照旧：锁存在、无 cargo/rustc、超 15 分钟即可 rmdir。
5. **闲时票配额**：票2、票3 创建时返回「idle-time task quota is used up」，尚未入队；票4 已入队。

### 票1 集成收口（2026-12-02，Provider 交接后续办）

> 首跑代理归属 provider 已因配额退出，原 SendMessage 唤醒路径不可用；由当前会话直接接手保全现场、解冲突并集成。上表状态为 08:30 快照，已被本节取代。

**现场保全**：C/B/D 三泳道未提交改动先核验编译再提交（C `c993583`、B `0bc4e42`、D `927a580`）；接手修复了 C 的缺失导入与 `assert!(false)`/clippy、B 的 `NozzleFlangeSpec` 新字段初始化点与 `large_enum_variant`、D 的跨工位 target 缓存污染（touch 后消失）。

**合入顺序与冲突处置**（按顺序 `--no-ff` 合入 `feat/v2.4.0`）：

| 泳道 | 合入提交 | 冲突与处置 |
|---|---|---|
| D 向导 | `016eb73` | 无冲突 |
| A 主构件 | `0095416` | `pv-engine/tests.rs`：两侧各插测试块，保留两侧补各自闭合 |
| B 接管支座 | `73d769d` | 无冲突 |
| C 内件 | `cc6e97f` | 4 文件冲突：`constructors_tests.rs`/`bom/tests.rs` 用 C 基（含新字段初始化）+ HEAD 专属测试重建；`document.rs` 保留两侧测试；`main_parts_flange_cone.rs` 取 C 侧配对垫片逻辑；补 `LiftingLug`/`Gasket` 枚举新字段 |
| G 门禁 | `c10f8b5` | `attachments_nozzle.rs`：合并 G 的人孔 H1 回填与 D 的页签种子逻辑 |

**E0 门禁**：4 个 `#[ignore]` 全部摘除并转绿。集成后修正 E0 测试随各泳道新字段（吊耳五校核输入、垫片径向扩展、内件/接管/排净细字段）；`submit` helper 改为透传新字段而非写死默认；垫片径向扩大按「独立持久化 `radial_expand_mm` + 有效直径 = 基础值 + ΔD」口径校验。最终 `cargo test -p pv-desktop --bin pv-desktop roundtrip` = **47 passed / 0 failed / 0 ignored**。另修 `pv-model` 垫片旧数据 JSON 缺枚举标签（`c5c9f9d`）。

**验收**：`feat/v2.4.0` @ `c5c9f9d` 四件套全绿（`cargo check --workspace --all-targets`、`cargo xtask layers`、`cargo clippy --workspace --all-targets -- -D warnings`、`cargo test --workspace`），共 **738 测试通过、0 失败**。全程持构建位锁、统一 `CARGO_TARGET_DIR` + `CARGO_INCREMENTAL=0`，未 push / 未开 PR / 未合并 main。

**未完成/顺延**：票1 工作包已全部合入集成分支；独立评审因原评审代理随 provider 退出未完成，改由集成方在冲突处置中静态核对（非等价独立评审，如实标注）。T0~T6/S0~S7/X1~X5/R 仍待票2~票4。集成分支与五泳道分支均保留，待用户裁决是否推送/开 PR。

### 票2 开工（2026-12-02，多代理）

> 集成分支 `feat/v2.4.0` 已推 origin 并开 PR #105（指向 main）；票1 工作包全部合入。按用户指示以多代理推进票2。

- 票间施工锁已取（`mkdir /tmp/pv_v240_ticket.lock`）；开工磁盘 38Gi 可用，构建位协议照旧。
- **票2-M**（模型与键名先行，T0+T1）：worktree 实施代理运行中，分支 `feat/v240-techspec-model`（基于 `feat/v2.4.0`），范围限 `pv-model/**` + `pv-storage/ghpv/**`；完成标记 `/tmp/pv_v240_done_M`。
- **票1 独立评审**（补账本缺口）：纯静态评审代理运行中，只读 `feat/v2.4.0` 相对 main 全量 diff，报告写 `/tmp/pv_v240_review_ticket1.md`。
- 待 M 合入后再并行派 U（弹窗）/D（图纸）/X（导出）/C（下游）/W（向导）五泳道。

### 票2 C 泳道业务影响（T2 下游收口，2026-12-02）

- 计算书、报价、CAPP 与 SW6 中转文件改从 `ProjectMeta` typed accessor 读取真实工作压力与介质相态；设计压力仅用于 TSG 21 图 A-1/A-2 查点，不再顶替工作压力，介质相态不再固定为气体/液化气体。
- **业务影响：设计压力 ≥ 0.1 MPa 而真实工作压力 < 0.1 MPa 的设备，会由原Ⅱ/Ⅲ类变为不属 TSG 21 管辖**，即通常备注「按压力容器设计制造，但不属于压力容器」。近阈值设备的划类结论、监检证书与制造许可要求须复核；0.099 MPa 与 0.100 MPa 的分界回归已覆盖。
- 真实工作压力或相态缺失/非法时，计算书与 SW6 显示 TBD，不输出免监检结论；报价第 11~14 列进入待核定；CAPP 生成带 TBD 停工复核项的草稿卡，明确不得按非监检设备签发。
- CAPP 与报价优先采信技术特性表 NDT/PWHT；未填写时明确标注「按规则推导」，显式要求无法解析时按 TBD 处理，不静默套用或免除。
- 实现证据：`crates/pv-calc/src/compliance.rs`、`crates/pv-calc/src/strength_report/{mod.rs,render.rs}`、`crates/pv-calc/src/sw6_bridge.rs`、`crates/pv-fab-quote/src/{capp.rs,ndt_pwht.rs,quote14.rs}`；交付包 `pv-engine/delivery_bundle.rs` 按分工归 X 泳道，本包未改。

### 票4 修复代理3（X5 + 三杂项收口，2026-12-02）

- 工位 `../huyang-pv-v240-x5`（分支 `feat/v240-x5`，基于集成分支 `feat/v2.4.0`@997d336）；构建位协议照旧（共享 target + CARGO_INCREMENTAL=0）；四件套全绿后逐条提交，未 push / 未开 PR / 未合并 main。
- **X5 现状核实**：`open_tech_spec_dialog` 审图门禁（can_mutate_geometry）与技术特性表弹窗脏数据确认（project_dialog_dirty + confirm_discard_dialog）已由票2 U 泳道 `b7f428d` 完成，本次核实未重做；`show_project_dialog` 的关闭确认当时仅覆盖 `TechSpecAndMaterial`，报价/主材预设弹窗为缺口。
- **X5-1 审图门禁补齐**：`open_material_preset_dialog` 接入 `can_mutate_geometry("编辑设备主材预设")`（审图模式拦截，状态栏提示与几何编辑同一闸口）；`open_quote14_dialog` 接入新报价闸口 `can_mutate_quote_pricing`（报价单价属商务数据而非几何，审图模式放行并提示确认口径，见下条）。
- **X5-2 报价单价口径（最终口径待用户裁决，先行按任务书执行）**：审图模式下「应用单价并重算 14 列报价」先弹「确认修改报价单价？」确认框（DialogManager.confirm_review_quote_apply 状态机），确认后才写入文档并重算，同时顶部常驻横幅注明「审图模式下已修改报价单价」（退出审图或点「知道了」清除）。裁决收敛点集中在 `review_mode::quote_apply_policy` 一处：改为禁止时把 ConfirmFirst 改为拒绝即可。
- **X5-3 脏数据确认补缺口**：关闭前丢弃确认从仅技术特性表扩展到 14 列报价单与设备主材预设（`project_dialog_needs_discard_confirm`）；报价「应用单价」成功后清除脏标记；主材预设「一键套用材料体系」等非文本编辑路径补脏标记（show_material_preset_window 新增 dirty 出参）。已知局限（沿票2 口径照抄）：DragValue 拖动等非文本输入不计脏。
- **杂项1 干涉检查两入口统一**：新统一入口 `PvStudioApp::open_clash_check_dialog`（开启 3D 干涉高亮 + 打开干涉检查报告弹窗，幂等不翻转；显隐开关仍由视图菜单复选项控制）。Ribbon「干涉净距」按钮与 `inspect.clash` 注册命令（菜单栏触发）均改为调用该入口，消除「Ribbon 只弹窗不点亮 / 命令翻转高亮」的行为分叉；pv-desktop 行为测试 + xtask 源扫描门禁（报告弹窗构造点全仓唯一）双锁定。
- **杂项2 撤销 64 步触顶提示**：`push_undo` / 批量事务合并 / `commit_undo_transaction` 三处触顶淘汰时置 `DocumentTab::undo_cap_dropped` 标记，`PvEngine::try_dispatch` 外层统一改写状态栏「撤销历史已达 64 步上限：最早的撤销步已自动移出；如需长期回溯请先保存「方案快照」」；批量事务嵌套派发（batch_dispatch_depth）期间只在最外层提示一次，子命令层标记在事务收口时作废。
- **杂项3 「一键交付包」称谓统一**：主称谓为「交付包/工程交付包」（全仓 60+ 处）；用户可见残留仅 2 处（Ribbon 按钮 + CadIcon::DeliveryBundle label）统一改为「工程交付包」；docs/CHANGELOG 无残留；xtask 新增命名门禁测试扫描 apps/crates 非注释行禁止变体回潮。
- 提交：`b35c635`（X5）/ `ded9d9c`（干涉检查统一）/ `bb7d3ee`（撤销触顶提示）/ `a382c7d`（交付包称谓）；新增测试 12 个：`clash_check_entry_enables_highlight_and_opens_report`、`inspect_clash_command_routes_to_shared_entry`、`clash_check_entries_must_share_single_implementation`（xtask 门禁）、`delivery_bundle_naming_must_use_unified_term`（xtask 门禁）、`delivery_bundle_icon_uses_unified_naming`、`undo_stack_cap_surfaces_status_hint_at_64_steps`、`batch_transaction_undo_cap_surfaces_status_hint`、`quote_pricing_gate_passes_with_review_hint`、`material_preset_dialog_blocked_in_review_mode`、`quote_apply_policy_requires_confirmation_in_review_mode`、`review_quote_price_banner_state_clears_when_leaving_review`、`discard_confirm_covers_quote_and_material_preset_dialogs`。
- 工作区测试总数：829 通过 / 0 失败（`cargo test --workspace` 四件套实测；期间出现共享 target 跨工位陈旧测试二进制污染——pv-desktop/pv-ui-kit 陈旧二进制混入他工位测试，touch 后复跑为准），本包新增 12。
- 未完成/待裁决：报价单价审图口径最终方案待用户裁决（当前实现为「可改但需确认并在横幅注明」）；X5 其余项与 X1~X4 由票4 其他代理负责，本包未涉及。

### 票4 开工快照（2026-12-02 晚，总控）

- 基线 origin/main@`60a88ef`；集成工位 merge `997d336`（票1 PR #105 + 票2 PR #107/#112/#116 + 换热器增强已汇入 `feat/v2.4.0`）。
- 四工位多代理并行：3 个 X 实施工位（`feat/v240-x12`：X1/X2、`feat/v240-x34`：X3/X4、`feat/v240-x5`：X5+三杂项）+ 1 个 R 文档工位（`feat/v240-rdocs`：CHANGELOG 2.4.0 段 / 守则同步 / 任务板 / 打包脚本 / DEVELOPER_GUIDE / LEDGER 勘误），各配独立评审代理。
- 构建位协议与共享缓存照旧（`mkdir /tmp/pv_build_slot.lock` + pgrep 双判据，`CARGO_TARGET_DIR` 共用主仓 target）。
- 终态验证（总控回填 2026-12-02）：`cargo test --workspace` 实跑 **849 passed / 0 failed**（metrics 代码计数 `test_total` 850，差 1 为特性门控口径）；`cargo xtask layers` 20 crate 全过（含本次新增「桌面引用命令 id 必须已注册」反向门禁）；metrics：`ai_bench_cases` 18、`ai_bench_template_field_accuracy` 1.0、`ai_bench_baseline_field_accuracy` 1.0、`registry_entries` 106、`engine_command_variants` 61、`golden_cases` 8、`csv_escape_definitions` 1；ai-bench 双通道（template / spec-dir）`field_accuracy` 1.0 / `invariant_rate` 1.0 不回退；版本 2.4.0（`8032ae3`，Cargo.lock `27fea7e`）；试用包已旁装 **`~/Applications/PVStudio-v2.4.0.app`**（release 增量构建 44.4s、ad-hoc 深签名回读校验过、`xattr -cr` 清理）；冒烟：打包脚本首跑 2 秒窗口超窗失败（GUI 冷启动时序），手工复验同二进制 1 秒即返回 `{"app":"pv-desktop","ok":true,"version":"2.4.0"}`，冒烟窗口放宽至 10 秒后脚本全流程复验 PASS（27888 端口 JSON 应答后进程退出），**未触碰 /Applications/PVStudio.app**。

### 票4 收尾总结（2026-12-02，R 文档工位代收尾记账）

**工作包终态**：

- X1~X5 全部合入 `feat/v2.4.0`：X1 `e675708`、X2 `132bf35` / `42d8cd2`、X3 `b7f2738` / `d9684dd`、X4 `fabebc4` / `91839a6`、X5+三杂项 `b35c635` / `ded9d9c` / `bb7d3ee` / `a382c7d`（docs `e13bee0`）；评审小修 `1924574`（hover 文案删票号、数量词空格）。三工位新增测试合计 32（x12 12 + x34 8 + x5 12）。
- R 文档与打包 8 提交（`f514680` / `146fb76` / `1b857e9` / `a123daf` / `4333323` / `b383233` / `dcbfd7a` / `95e67b4`）经 merge `64ab11c` 合入；版本 bump 2.4.0 落 `8032ae3`（不打 tag）。
- S0~S7 顺延（票3 因闲时配额未入队）。

**独立评审结论汇总**：

- rdocs 两轮：首轮 5/7 PASS（CHANGELOG 覆盖完整性、打包脚本红线两项 FAIL），按 F1~F6 修复后复核全 PASS（`/tmp/pv_v240_review_rdocs.md`）。
- x5：7/7 PASS（`/tmp/pv_v240_review_x5.md`）；x12：7/7 PASS 附 2 处小修（已由 `1924574` 落实）+1 条可选项（`/tmp/pv_v240_review_x12.md`）；x34：7/7 PASS（`/tmp/pv_v240_review_x34.md`）。

**勘误**：X5 包提交 `b35c635` 提交说明写「7 个测试」实为 5，分支合计 12 正确（12 个测试名见上文「票4 修复代理3」节，计数以该节与汇报为准）。

**已知漂移记录**：CHANGELOG 中 PR #61~#82 内容在 tag 语义上属 v2.3.0 周期但记在 [2.4.0] 段——继承自归并前既有漂移，总控裁决不动历史段落。

**顺延清单（留后续，只记账不实施）**：

- S0~S7 标准件数据补全（票3 顺延）。
- x34 评审 5 条非阻断观察：①合并前以干净重建复核测试总数（评审静态重建区间 816~827，+8 增量已精确验证，由具备构建条件的一方复核）；②「清空最近打开」未覆盖旧版相对 `config/recent_files.json` 兼容读场景，`normalize_export_root` 不迁移 `output/sub`、`./output` 类变体；③`export_prefs.json` 旧 cwd 文件不迁移（自定义导出目录的开发目录升级用户回落默认）；④门禁白名单 plugins.rs `output/safe_sw6.json` 一行属双保险冗余；⑤字面量门禁固有边界（变量间接引用 / `join("output")` / 原始串 / 动态拼接 id 可绕过或漏检，保留项已在提交与汇报中登记）。
- x12 评审可选建议：导入预览中被标注单元格修改后橙色来源标注不清除（语义为来源元数据可接受，如需更严谨可在编辑 changed() 时清除标注）。
- 打包脚本与开发者指南 3 条非阻断残留：①脚本守卫段 `mkdir -p "$out_dir"` 先于 /Applications 子树拒绝执行，被拒时可能留下空目录残骸（建议两条 /Applications 判断前移到 mkdir 之前）；②脚本消毒注释措辞过严（实现放行首字符之后的其他字符，因全程引号包裹无实际风险，建议对齐措辞）；③DEVELOPER_GUIDE「旁装原则」段口径窄于脚本现实现（现拒整个 /Applications 子树），建议同步。

**待用户裁决**：报价单价审图口径（现按「可改但需确认并在横幅注明」先行，收敛点 `review_mode::quote_apply_policy` 一处）；集成分支与各工位分支是否推送 / 开 PR / 清理；v2.4.0 是否补打 tag。

### 用户裁决落定（2026-12-02，四项）

1. **推送与 PR**：feat/v2.4.0 与四个工位分支（x12/x34/x5/rdocs）全部推送远端；集成 PR 正式开、四个包分支开 draft PR 供逐包追溯（内容已含于集成分支，集成合入后关闭）。
2. **tag**：集成 PR 经 `pr-merge-when-green.sh` 三 job 门禁合入 main 后，在 main 上打 `v2.4.0` tag 并推送。
3. **报价单价审图口径**：最终裁决维持「可改但需确认并在横幅注明」，不改 `review_mode::quote_apply_policy`。
4. **S0~S7**：立即建续办闲时票（票3 顺延内容，标准件数据补录）。
5. **执行记录**：集成 PR #118（feat/v2.4.0 → main，经 pr-merge-when-green.sh 门禁合并）；四个包分支 draft 追溯 PR：#119（x12）/ #120（x34）/ #121（x5）/ #122（rdocs），随 #118 合入后关闭。

**v2.5 任务书建议（照 00-总览顺延列表誊写 + S0~S7 并入）**：

1. 图纸预览第二批；
2. 标准驱动头部条扩面；
3. 3D 液位面 / 干涉红线；
4. 外压 A→B 图算法（需标准图表数字化）；
5. 自定义焊接节点编辑器；
6. 管件独立建模；
7. CustomPart 非标工作台；
8. AES/BES/BKU 向导；
9. 交付就绪清单；
10. 使用逻辑说明书；
11. S0~S7 标准件数据补全（覆盖总账 / 企标 / 许用应力 / PWHT / 核准翻旗 / 复核 / 引用 / 原件清单，票3 顺延并入）。


---

## v2.5.0 升级账（多代理并行）

> 任务书目录：`/Users/apple/Desktop/开发工作区/压力容器/PVStudio-v2.5.0-闲时任务书/`（`00-总览.md` + 票1~票4）。
> 基线：`origin/main = ddc555c`（`tag: v2.4.0`）；集成分支：本地 `feat/v2.5.0`（工位 `../huyang-pv-v2.5.0`）。
> 状态口径：待办 / 进行中 / 已合入 feat/v2.5.0 / 未验证 / 顺延。

| 编号 | 票 | 泳道分支 | 核心范围 | 状态 | 提交号 | 评审结论 | 测试数 |
|---|---|---|---|---|---|---|---|
| T1-A | 票1 | `feat/v250-t1-calc` | NDT解析/14列TBD/特种合金/开孔补强/封头轴耳/软冻结加锁 | 已合入 feat/v2.5.0 | `f14fe4c` | PASS | 230 (72+130+28) |
| T1-B | 票1 | `feat/v250-t1-sec-export` | ExternalMesh白名单/cadrum校验/STEP子件/签发门/pvedb/B-Rep混合/CLI报错 | 已合入 feat/v2.5.0 | `13692ad` | PASS | 275 (21+15+79+74+46+40) |
| T1-C | 票1 | `feat/v250-t1-kernel-gpu` | 侧表清删/B-Rep质心/缓存防级联/GPU法线透明/拾取过滤/egui建测 | 已合入 feat/v2.5.0 | `b2c9c52` | PASS | 147 (67+60+9+11) |
| T1-D | 票1 | `feat/v250-t1-desktop-p0` | 审图命令层只读/弹窗dirty修复/rfd文件框/相对路径清零/清品牌词 | 已合入 feat/v2.5.0 | `b4c26cf` | PASS | 153 (150+3) |
| T2-0 | 票2 | `feat/v250-t2-contract` | `StandardConformance` 13类比对 + `ProjectMeta` 前置 + `BomItem` 非标标定 | 已合入 feat/v2.5.0 | `8482ecf` | PASS | 151 (75+45+31) |
| T2-A | 票2 | `feat/v250-t2-wizard` | 双页签新建前置向导（外压/双腔/7主材/模板）+ 下游构造器自动继承 | 已合入 feat/v2.5.0 | `7d7bf8e` (merge `d6df859`) | PASS | 237 (76+161) |
| T2-B | 票2 | `feat/v250-t2-consume` | 修5空壳标准头/垫片锁/裙座原子新建/设备法兰成套/G1·G3·G6·G10消费 | 已合入 feat/v2.5.0 | `d962157` (merge `847f778`) | PASS | 370 (84+131+155) |
| T2-C | 票2 | `feat/v250-t2-vcad-bom` | 管口5内附件/人孔Tab3/对称双鞍座/BOM非标高亮与3D聚焦/消7双滚动条 | 已合入 feat/v2.5.0 | `dab6ffd` (merge `a394210`) | PASS | 160 (157+3) |
| T3-A1 | 票3 | `feat/v250-t3-2d-layout` | A0~A4横竖加长/4图框/双比例/断开画法/分层方位/多页续图/原生DWG/节点库 | 已合入 feat/v2.5.0 | `9720db4`+`d004464` (merge `8d5f63e`) | PASS（首轮 P2×7 全部修复并复核确认；P3-5/6/8 顺延；fabrication/render.rs 最小编译补丁已追认） | 930 (集成全量五步门禁) |
| T3-A2 | 票3 | `feat/v250-t3-part-drawings` | 8大类部件图按实汇总/总图件号绑定/非标自动A4·A3加工图/VCAD钣金展开 | 已合入 feat/v2.5.0 | `895c18f`+`41566c7`+`b33b378` (merge `2754f04`) | PASS（首轮 REJECT P1×3：伪造标准号/浮头盖虚报/伪密封面读取→修复轮 895c18f 真实修复并复验；复核遗留 R-1 两处 HG/T 21543-2014 无据年份由总控补修 41566c7 纠回有据 -2009；并入基线后目录图幅列对 A1 新增加长幅 E0004 编译缺口由总控补修 b33b378 改用 `PaperSize::label` 统一口径；P3-1 衬环透气孔法兰顺延） | 936 (集成全量五步门禁，较 T3-A1 +6) |
| T3-B | 票3 | `feat/v250-t3-calc-deep` | GB150.2材料库扩容/PWHT表4/NB47042鞍座Zick/多腔试压/外压框架 | 已合入 feat/v2.5.0 | `5fc5432`+`10b5ede` (merge `645a106`) | PASS（外部评审修复 P0/P1 后合入；ZCode 闲时复验必过测试 3 项全绿） | 211 (58+8+127+18) |
| T3-C | 票3 | `feat/v250-t3-quote-lining` | 浮头与侧表复合板焊缝CAPP/内衬球壳碟形面积与紧衬/报价第5列机加 | 已合入 feat/v2.5.0 | `fd61884` (merge `4f89b9b`) | PASS（ZCode 闲时独立评审：P0/P1/P2=0，P3 提示×6 已留痕评审报告） | 912 (集成全量五步门禁) |
| T4-A | 票4 | `feat/v250-t4-chrome-ribbon` | 右侧30px竖条/7页签Ribbon/输出减负/任意前插/镜像复制/面包屑/快捷键窗 | 已合入 feat/v2.5.0 | `ebfeeb4`+`f44ce95`+`9fe6f4e` (merge `ef83f70`) | PASS | 随集成门禁通过 |
| T4-B | 票4 | `feat/v250-t4-dialog-float` | 6组弹窗合并/轻悬浮实时3D预览弹窗/设备法兰平台瘦身/2D预览扩面 | 已合入 feat/v2.5.0 | `153edae`+`dc386b0` (merge `07714b9`) | PASS（修复 P1×3 / P2×1 后复审放行） | 264 (185+3+59+3+2+7+5) |
| T4-C | 票4 | `feat/v250-t4-desktop-perf` | 多槽位异步后台管线/元件树缓存与虚拟化/零每帧克隆/惰性tooltip/Galley | 已合入 feat/v2.5.0 | `d12d4db`+`ad6f621` (merge `555de96`) | PASS（修复 P1/P2 后复审放行） | 292 (191+3+22+61+3+2+7+5) |
| T4-D | 票4 | `feat/v250-t4-ci-gates` | `rust-toolchain`/macOS CI/`xtask audit-gates`棘轮/双平台打包/旁装v2.5.0 | 已合入 feat/v2.5.0 | `e31f886`+`82817e3` (merge `7319286`) | PASS（修复 P0×2 / P1×5 / P2×3 后复审放行） | 983 (全仓终验实测 + xtask 25) |

### v2.5.0 终验与收口总结（2026-12-03）

#### 1. 终验实测与指标前后对比

| 指标 | v2.4.0 收尾 | v2.5.0 终验 | 采集方式 / 备注 |
|---|---|---|---|
| 工作区版本 | `2.4.0` | **`2.5.0`** | `cargo run --locked -p xtask -- bump 2.5.0`（21 个包 + `Cargo.lock` 对齐） |
| 全量测试（`--workspace`） | 849 passed / 0 failed | **`983 passed / 0 failed / 6 ignored`** | `cargo test --locked --workspace`（+134 passed） |
| B-Rep 内核专项测试 | 未单列 | **`84 passed / 0 failed / 1 ignored`** | `cargo test --locked -p pv-kernel --features solidcore-brep`（lib 76 + oracle 8） |
| 代码静态测试计数（`test_total`） | 850 | **`984`** | `cargo run --locked -q -p xtask -- metrics` |
| 四道硬核棘轮门禁（`audit-gates`） | 未建立 | **4 道全部接入并全绿** | rs 346 行 / md 66 行 / >1500 行存量 54 文件 / TMA 160 / 20 crate 全有单测 / 桌面硬编码路径 2 处 |
| CI 与发版覆盖 | Linux + Windows | **Linux + macOS + Windows + 供应链审计** | `.github/workflows/ci.yml` + `release.yml` + `rust-toolchain.toml` (`1.100.0`) + `deny.toml` |
| AI 基准 / 注册 / 黄金案例 | 18 (1.0) / 106 / 8 | **18 (1.0) / 106 / 8** | `xtask metrics`（`engine_command_variants = 61`，`csv_escape_definitions = 1`） |

#### 2. 口径变化与收紧留痕（结果转保守）

- **多腔独立试压与夹套系数（T3-B / T3-C）**：双腔换热器 A/B 腔及夹套独立按 `1.25 × P_d × ([σ]/[σ]^t)` 核算，混装材质组合时试压校核结论转保守。
- **卧式鞍座 Zick 校核与特种合金查表（T3-B / T1-A）**：落地 `NB/T 47042` 鞍座包角与轴向/周向应力校核及特种合金许用应力边界，近临界设备结论转保守。
- **签发门槛与 TBD 强制阻断（T1-A / T1-B / T2-0）**：NDT、热处理、机加工定额与未闭环参数一律输出待核定，缺失必需依据时 `issue_gate` 拒绝签发正式交付物，不静默放行。
- **焊缝提取断言收紧（终验收口）**：`crates/pv-fab-quote/src/weld_extractor.rs` 修复 `test_clad_and_tubesheet_kind_weld_rules` 原有否定子串盲区，剔除垫片令法兰直连管板后验证螺栓夹持/兼作法兰接口零焊缝且壳体侧保留带注解 C 类环缝（总行数保持 `1635` 行不破棘轮）。

#### 3. 遗留处理与 v2.6.0 顺延清单（仅记账）

- **全临时工位清理**：票 1~票 4 全部泳道 worktree 与 `feat/v250-*` 分支均已合入 `feat/v2.5.0` 并清理完毕，仅保留 `../huyang-pv`（主工作区，未修改）、`../huyang-pv-v2.4.0` 与 `../huyang-pv-v2.5.0` 供抽检。
- **v2.6.0 顺延清单**：
  1. `T3-A1` 顺延项 `P3-5/6/8`（部分国标焊接节点详图扩展）；
  2. `T3-A2` 顺延项 `P3-1`（衬环透气孔及特殊法兰加工细部图）；
  3. 四道棘轮存量债务削减（按只降不升原则逐版压低 rs/md 禁用词、TMA 放行及拆分超 3000 行超大模块）；
  4. 子树级 `Arc` 撤销快照深化（接续原结构解耦遗留项）与跨页签异步作业多工况压测。
- **旁装试用交付**：`~/Applications/PVStudio-v2.5.0.app`（严格旁装，未触碰 `/Applications/PVStudio.app`）。

### v2.5.0 闲时复核留痕（2026-12-03 18:33，offpeak-a5870bc1）

收口后由闲时延续运行对集成工位当前 HEAD `2c882b5`（发布点 `9e660c4` 之后另有 8 个特性提交：
弹窗重入死锁修复、打包冒烟探测、部件图/BOM 异步化、AI 设置/时间线/导入底模扩展等）做再验证：

- **六步终验全绿**：fmt / check / layers / clippy / test / audit-gates 全部退出码 0；
  `cargo test --workspace` 实测 **1008 passed / 0 failed**（较发布点 +25，随发布后提交自然增长）。
- **audit-gates 棘轮**：禁用词 rs **345**（发布基线 346，降 1 行）/ md 66、超 1500 行存量 54、
  TMA 160、零测试 crate 20 全有单测、桌面硬编码路径 2——均未回升。
- **metrics**：`test_total 1009`（发布点 984）、`registry_entries 108`（106）、
  `variants 61`、AI 基准 18 例准确率 1.0。
- **遗留分支补清**：LEDGER 前文称「feat/v250-* 分支均已清理」，实查尚余 4 个 t1 泳道分支
  （`feat/v250-t1-calc/-desktop-p0/-kernel-gpu/-sec-export`），经 `merge-base --is-ancestor`
  验证均为 `feat/v2.5.0` 祖先后删除；至此 `feat/v250-*` 本地分支计数归零。
- **红线复核**：`/Applications/PVStudio.app` 与 `SolidCraft压力容器插件` 目录时间戳均早于本升级
  流水线，未触碰；旁装包 `~/Applications/PVStudio-v2.5.0.app` Info.plist 版本号 `2.5.0`。
- **发布后提交归属**：`1dd2d3a`~`2c882b5` 共 8 个提交为其他会话在集成工位上的续作
  （属 v2.5.0 发布后的增量演进），本复核只验不改；票间锁 `/tmp/pv_v250_ticket.lock` 由本运行
  接管并随复核完成释放。
