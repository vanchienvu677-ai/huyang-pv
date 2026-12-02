# PVStudio 并行任务板

> **规则**：① 开干前先认领（加一行）；② 撞车（同文件同目标）以认领人为准，未认领先加行；③ 完成改"待审"并 @审查方；④ 合入改"已合"。
>
> **门禁组合**（GitHub Pro 未开通，服务端无分支保护，2026-11-23 定）：
> 本地 `pre-push` 钩子禁直推 `main` + 一律走 PR + CI 双 check（编译/分层/clippy、单元测试）+ 审查方只审 PR（diff 冻结边界）。
> `--no-verify` 仅限用户明确要求；未经用户确认严禁 `git push`。

| 任务 | 负责会话/人 | worktree / 分支 | 状态 | 备注 |
|---|---|---|---|---|
| ai-worktree.sh + sccache + 守则真源切 AGENTS.md | Gemini 桌面 | 1a52d5b（直推 main，未走 PR） | 已合 | 软链已随提交拨正；`huyang.mdc` 过时文件由本 PR 删除 |
| TASK_BOARD 认领板 + PR 模板 + setup-hooks + mdc 去重 | ZCode | PR #9（abc702e） | 已合 | — |
| 4 页签工艺接管/人孔标杆弹窗深化 | Antigravity | main | 已合 | 4 页签完整布局 + 无法兰/管口用途/SCH/斜插角/转臂联动 |
| 视口滑杆毫米精确读出与 ViewCube 轴测快捷切换 | Antigravity | da0b4bb | 已合 | ViewCube ISO 按钮 + 三向剖切毫米输入 |
| GB/T 150.4-2024 表 4 细分钢号 PWHT 判定 | Antigravity | da0b4bb | 已合 | 铬钼钢 0mm、低合金 25/32mm、不锈钢免除 |
| PWHT 三处口径统一（引擎下沉 L0 pv-standards） | ZCode | PR #12（ae2a663） | 已合 | 阈值数值未改；表 4 预热放宽值与铁素体不锈钢待用户核对 |
| worktree 脚本 clean 两处缺陷修复 + 基准改 origin/main | ZCode | PR #13（a75696d） | 已合 | — |
| 合并门禁脚本 pr-merge-when-green + clean 目录校验 + clean-all 路径修复 | ZCode | PR #14（07448c8 / a505b8f） | 已合 | 由该脚本自己等 CI 绿后合并（自举验证），自测 26 例通过 |
| 弯头弯曲半径单一真源（标准表下沉 L0 pv-standards，内核 / BOM / 弹窗同源） | ZCode | PR #18（e7d685a） | 已合 | 36 行已对照 GB/T 12459-2017 表 2 / 表 5（公开转载全文，非官方发行渠道）；去掉 [60,450] 钳位；由门禁脚本等 CI 绿后合并 |
| 闲时任务第1代：P0/P1对账收尾 + AI建模闭环(DesignSpec/编译器/基准) + 进化账本 | ZCode 闲时 | PR #21（feat/idle-gen1） | 已合 | 20+提交；四件套绿255测试；证据链 docs/evolution/LEDGER.md |
| 闲时任务第1.5/2代：第1代交付物勘误(E1~E8) + 基准区分度(18例)+规划器隐含知识 + 白名单/面板接线门禁 | ZCode 闲时 | PR #23（feat/idle-gen1） | 已合 | 2026-11-24 合并（0a03e94，GitHub MERGED）；四件套绿292测试；E1~E8勘误+基准18例+斜率0.8854→1.0；账本第2代章节 |
| 工艺参数弹窗功能缺口第1批（管口−上游长度、塔盘起始编号/增加值、预焊件弹窗+角度表达式、吊耳获取已知量、布管CSV导入导出、BOM塔内件计价开关）+ 吊柱 HG/T 21639-2005 / 刚性环 NB/T 47065.5-2018 按原文重录 + 56张行业参数弹窗截图全量调研与规格勘误 | AWS Quick（沙盒，无法运行 cargo） | 3213ce5 / 8525f13 | 已合 | 本地四件套验证通过；已对照官方原版扫描件完成吊柱/刚性环全部9处待签核项核查并补全 H₀ 列（*_TRANSCRIPTION_REVIEWED=true）；锥壳H↔α原已有、翻转管板暂缓 |
| v2.3.0 原生 DWG / 独立部件图集 + AIStudio UI 渲染与 8 边平滑 LOD 三方合入 | Antigravity | PR #59 (`1ecd5f3`) / PR #60 (`b72a97c`) | 已合 | 2026-11-27 合并；全区测试与实机 4×MSAA 验证通过 |
| 对标 SolidCraft 跨层性能优化（BVH/并行软光栅/GPU拆分与多剖面/开孔水密/`tab_uid`）+ `safe_zip` / `xtask ci` / `solidcore_oracle` + 审核与架构定稿文档 | Antigravity | PR #61（`feat/solidcraft-phase1-hardening` → `ca81e99`） | 已合 | 2026-11-28 合并；GitHub CI 双绿；本地 `--release` 544 passed / 0 failed + 4 性能基准实测 + 实机截屏通过 |
| 全仓文档全面审核与 `ca81e99` 对齐修订（35 项 MCP 清单、路径纠错、归档 M1.4、清零本机绝对路径与跨文档状态同步） | Antigravity | PR #62（`def3252`） | 已合 | 2026-11-28 合并；纯文档修订，对齐 `main` @ `ca81e99` |
| 修复右侧栏溢出裁切、滑杆轨道隐身与多标签滚动 | 待补 | PR #63（`7823365`） | 已合 | 2026-11-28 合并 |
| v2.3.0 全量审核整改（P0×3 + 地基拆分 + P1 安全/渲染/UI + Phase 3 文档） | ZCode 闲时 | `feat/audit-v2-full`（工位 `huyang-pv-audit-v2-full`） | 待人工复核 | 23 个提交已备份推送远端（远端引用现已清理，见下方在途分支盘点）；P0-1/2/3 已由 PR #72 适配移植、P1-S2 已由 PR #71 另行实现合入，其余第二轮整改（剖视黄金图基建、S3/S4 护栏、弹窗/属性栏/AI 面板）仅在分支；账本 `docs/evolution/AUDIT_V2_PROGRESS.md` 与方案文集 `docs/AUDIT_V2_FOLLOWUP_PLANS.md` 未入主干；合入前须去重解冲突（审核报告两版正文一致，以主干头部为准） |
| 1:1 标准人孔启闭机构三维建模 + BOM 联动 + 可选部件详图（含人孔标准号/型式错位修正、PN1.6 默认 HG/T 21517-2014、`.sc` 导入 `ScZipBudget`） | 待补 | PR #65（`361a283`）/ #66（`6196053`）/ #67（`cf1614a`） | 已合 | 2026-11-28 ~ 11-29 合并 |
| 落地坡口 / 螺柱圆整 / 支座 / 吊耳官方标准原表（GB/T 985、HG/T 20613、NB/T 47065.2/.3、HG/T 21574） | 待补 | PR #68（`6311ba4`） | 已合 | 2026-11-29 合并 |
| 落地 HG/T 21526 长圆人孔并修复 SDF 网格水密（含全仓 `rustfmt` 统一格式） | 待补 | PR #69（`5235d50`） | 已合 | 2026-11-29 合并 |
| 统一通用工程密度常量 | 待补 | PR #70（`21c0fa8`） | 已合 | 2026-11-29 合并 |
| 审核整改 P1-S2：服务端 500 响应统一脱敏 | ZCode | PR #71（`712f347`，分支 `feat/p1-security`） | 已合 | 2026-11-29 UTC 合并；`feat/p1-security` 工位可清理 |
| 审核整改 P0-1 / P0-2 / P0-3（衬氟管件表软冻结 / PWHT 多态枚举 / 外压降级未校核） | ZCode | PR #72（`8d314cf`） | 已合 | 2026-11-29 UTC 合并；移植自 `feat/audit-v2-full` |
| 审核整改 S1：TSG 21 划类改官方图 A-1/A-2 查图判定 | 待补 | PR #73（`0825220`） | 已合 | 2026-11-29 UTC 合并；废除 pV 阈值口径 |
| 全仓文档同步至 `0825220`（CHANGELOG 补记 #62~#73 / 审核与对标进度对照 / 任务板补行 / 架构蓝图 CI 措辞 / CAD 方案落地标注 / 界面用词规范入守则） | ZCode | PR #74（`b20ecad`） | 已合 | CI 双绿合并；2026-11-30 翻状态 |
| audit-v2-full 8 项移植（黄金图基建 / XSS 锁定 / 水密自检 / AI 面板让位 / 弹窗钳位 / 示意图自适应 / 属性栏拖拽 / ai_prefs 持久化，按主干重写非 cherry-pick） | ZCode 闲时 | 等价提交入 main（`95a3644` / `c44bbcc` / `3fdb3ba` / `0140233` / `8480b90`） | 已合 | 原 `feat/audit-v2-port` 5 提交已整体入主干并随 605 测试基线验证，本地/远端分支已清理；实机人工目视项（拖拽分栏手感 / 弹窗 Footer / AI 面板发送按钮 / 示意图自适应 / 抽屉联动 / 黄金图 PNG）待使用中确认；persisted 未开 feature（会话内记忆）；ai_prefs 白名单剔除两个免审批开关（原提交违规项） |
| 模型唯一真源一期：几何完整性门禁（`integrity.rs` 四类自检 + `ModelingWarning` 告警码体系）+ 求值快照回写单一真源（风震质量/内容积/保温面积/BOM 快照优先、解析显式回退）+ 裙座螺栓座 qzlsz.dat M24~M90 / GB/T 151 拉杆 / NB/T 11025 补强圈标准表溯源收口 + perforated 对角歧义水密修复 + `xtask check-deps` 接通 | ZCode（代并行会话收尾提交，用户裁决） | PR #81（`512815c`，分支 `feat/model-ssot-phase1`） | 已合 | CI 双绿 rebase 合并（2026-11-30，`ac04c2c`）；四件套 605 passed（main 基线 584，+21）；补强圈贴合母壳扩锥壳/椭圆/碟形/球壳/球罐壳；业务提示：pV 划类改消费 3D 快照口径（含开孔切除），近阈值设备划类结论需复核 |
| 架构解耦 Phase 0：基线与门禁前置（打基线 tag + `ai-worktree.sh` 脏目录拒建 + `xtask` 升级 `cargo metadata` 传递依赖/棘轮门禁/feature 矩阵剪枝 + `windows-latest` CI） | 闲时任务-解耦施工 | PR #83（`3510895`） | 已合 | 2026-12-01 CI 三绿（含 Windows 首跑）rebase 合并；tag `v2.3.0` 落基线 `50c6a00`；Windows job 上线 |
| 架构解耦 Phase 1-1：2D 矢量 IR 下沉 L0（`CadLayer` + `LayerTable` + `pick_tag` + `DrawingSheet` → `pv-geom::drafting`）+ `f64` 视图变换 `pv-ui-kit::canvas_2d` + `drawing_2d_preview.rs` 复用 | 闲时任务-解耦施工D | PR #85（`72a6e9a`，5 提交） | 已合 | 2026-12-01 CI 三绿合并；`drafting.rs` 980 行（CadLayer/LayerId/LayerTable/pick_tag，serde 逐字节兼容）；sheet.rs 523→39 行转发层；preview 1126→612 行（-514）；616 测试（+10） |
| 架构解耦 Phase 1-2：纯文件存储跨平台加固与 L1 净化（`AppPaths` 标准目录 + `atomic_fs` 跨机名+Windows 退避 + `enterprise_db` I/O 迁 `pv-storage` 含损坏备份防覆写只读锁 + 桌面四处相对路径改 AppPaths 含旧数据迁移 + `GET /health` 轻量化） | 闲时任务-解耦续办 | PR #88（`3d1b2a2`） | 已合 | 2026-12-01 CI 双绿合并；**修复现实高危项**（打包 .app 启动 cwd=/ 静默丢配置/备份）；pv-model 零 std::fs（DoD grep 0 处）；迁移先备份失败回退绝不丢数据；636 测试（+7）；焊评审计迁 pv-calc 与 PvDocContainer 版本化随 pvdoc.rs 既有魔数分发保留 TODO |
| 架构解耦 Phase 1-3：L4 `EngineCommand` 剥离导出/AI + `try_dispatch` 强类型 `Result` + Copy-on-Write `BatchTransaction` 零副作用回滚 + 子树 `Arc` Undo | 闲时任务-解耦施工B（主会话接手收尾） | PR #84（`c21f7db`） | 已合 | 2026-11-30 CI 双绿合并；`ExportCommand` 19 变体切分 + `AppCommand` 三域穷尽路由 + `try_dispatch`/`EngineError` 强类型（旧 9 连中文子串判错废除，grep 清零）+ CoW 批量事务 + 撤销合并；606 测试（+6）；子树 `Arc` Undo 留注记（见方案文档解耦二） |
| 架构解耦 Phase 2-3：弹窗图纸预览三件套（`pv-export` 纯参数 `build_*_sheet` 六类弹窗入口 + `SheetPreviewCache` generation_id 防乱序（100ms 防抖/零磁盘写）+ 签发拦截门（未闭环 TBD 仅草稿水印导出/结构化工程豁免）+ 管板布管弹窗接线） | 闲时任务-解耦施工E（主会话接手收尾） | PR #86（`61f2652`） / PR #94 | 已合 | 2026-12-01 CI 三绿合并；门禁 5 测试 + 缓存 4 防乱序测试在册；其余五类弹窗（接管/人孔/管法兰/设备法兰/椭圆封头下料/鞍座）图纸预览随 PR #94 接通合并；629+ 测试 |

| 架构解耦 Phase 2-2：抽离 L5 无头 `pv-ai`（planner/runtime/ingest）与 `pv-ext`（mcp 三级权限 + plugins 零 unsafe 沙箱参数）双部门并入无头纯净名单 | 闲时任务-解耦施工C（主会话接手续完） | PR #87（`4f7e833`） | 已合 | 2026-12-01 CI 三绿合并；pv-ai 14 + pv-ext 5 测试在册；`command_path_fields` 归位 pv-engine（穷举门禁语义不变）；TODO：ingest/ 随 ai_file_ingest 瘦身迁入、AiCommand 变体承接待规划器产出定版、控制桥 egui::Context 唤醒闭包反转随 Phase 2-1 |
| 架构解耦 Phase 2-1：桌面 `PvStudioApp` 五子状态解构（WorkspaceUiState/DialogManager/IoCoordinator/AgentBridgeState/ReviewOverlayState + 自由函数面板 + Vec<UiAction> 单帧结算）+ 超 50ms 后台任务管线（doc_revision + CancellationToken）+ op_id 脱敏日志 + UI 心跳看门狗 + 一键脱敏诊断包 | Antigravity | PR #96（`feat/arch-desktop-state`） | 已合 | 2026-12-01 CI 三绿合并；五子状态 + `workspace_chrome.rs` + `background_tasks.rs` + `diagnostics.rs`，`main.rs` 2537→1741 行；66 桌面单测全过 |
| 修复 `.ghpv` 往返测试跨平台不稳定的归档长度断言 | Codex | PR #90（`feat/fix-ghpv-roundtrip-flake`） | 已合 | 改为校验 `save_document` 返回值与实际落盘文件长度一致；目标测试连续 10 次通过，四件套全绿 |
| 直梯安全标准、防坠器与梯间平台全闭环（`GB 4053.1-2025` / `HG/T 21543-2009` 口径对齐 + 界面/几何/校核/GHPV 往返） | Antigravity | PR #93（`feat/ladder-standard`） | 已合 | 2026-12-01 CI 三绿合并；梯段拆分、防坠导轨、平台错位与分段安全校核落地 |
| 补建 `HG/T 21543-2009` 独立平台标准表与原册待核定留痕 | Antigravity | PR #95（`feat/hgt21543-platform-std`） | 已合 | 2026-12-01 CI 三绿合并；解除仅含 SEI 单一条目局限，未持原册尺寸入 `todoFields` 显式标 TODO |
| UI 优化批次 A：文案与术语统一（品牌泄露 / 错别字 / 界面 TODO / 按钮词表 / 检查点→方案快照 / 中英文间距与单位 / ⌘ 快捷键） | CodeBuddy 主会话 | PR #99（`1bde974`） | 已合 | 2026-12-01 CI 三绿 rebase 合并；仅文案层，零业务逻辑改动 |
| UI 优化批次 B：弹窗骨架与 Esc 单层仲裁（脏数据拦截 / 标题栏拖动 / 错误横幅上移 / 审图只读门禁下沉 / 首字段聚焦 / 双滚动条与报价 Footer） | CodeBuddy 主会话 | PR #100（`9c5b754`，3 提交） | 已合 | 2026-12-01 CI 三绿合并；B-1 Esc/拖动/只读门禁，B-2 接管/人孔校验与聚焦，B-3 未保存修改确认；原未做的报价弹窗固定 Footer、双滚动条与示意图缩放已由 PR #104（2026-12-01）合入 |
| UI 优化批次 C：布局裁切修复与命令面板钳位（C-1 Ribbon 竖列溢出 / 文档标签截断 / 状态栏报价截断 / 三栏宽度常量统一 / 左栏宽度助手替换硬编码 + C-2 钳位） | CodeBuddy 主会话 | PR #101（原 `feat/ui-layout` 内容） | 已合 | 2026-12-01 合并（评审修复轮经 gh 实证补记）；工位与原分支已不存在（远端现仅存 main）；其待评估项（报价页脚 / 双滚动条 / 示意图缩放）已由 PR #104 合入（2026-12-01） |

> **在途分支盘点（2026-11-30，按本地引用）**：`feat/audit-legacy-closeout` 已经 PR #75（`79a96da`）合入主干（人孔/手孔查表静默降级收口 + audit-v2 UI 批次逐项评估 + 风震保守修复核查），远端分支随合并清理，工位可清理；`feat/audit-v2-full`（23 个提交，含审计第二轮 UI/安全批次与账本）已备份推送远端，其 8 项可移植内容由本表 `feat/audit-v2-port` 行承接；PR #64 `feat/cli-part-drawings` 已关闭未合入（内容与 PR #65 相近）。
>
> **在途分支盘点（2026-12-02 复核，票4 R 文档工位）**：远端当前仅存 `main`——票1 集成分支 `feat/v2.4.0` 已由 PR #105 合入 `main`（2026-12-02），票2 泳道分支 `feat/v240-techspec-*` 等已随 PR #107 / #112 / #116 合并删除，主干成果经 `997d336` 回汇集成分支；2026-11-30 盘点所述 `feat/audit-v2-full` 远端备份亦已不在远端引用列表。本地在途：`feat/v240-x12` / `x34` / `x5`（票4 X 施工中）、`feat/v240-rdocs`（票4 R 文档与打包）、`feat/v2.4.0`（集成，已合入 main，保留待用户裁决清理）、`feat/d-perf` 与 `t3/*`（他人工位，不碰）。

## v2.5.0 升级认领（多代理并行，2026-12-03 回填）

> 集成分支 `feat/v2.5.0`（工位 `../huyang-pv-v2.5.0`）；票间锁 `/tmp/pv_v250_ticket.lock`；逐包评审结论/测试数详见 `docs/evolution/LEDGER.md`「v2.5.0 升级账」；任务书 `/Users/apple/Desktop/开发工作区/压力容器/PVStudio-v2.5.0-闲时任务书/`。

| 任务 | 负责会话/人 | worktree / 分支 | 状态 | 备注 |
|---|---|---|---|---|
| 票2 T2-0/A/B/C + 票3 T3-B/C/A1/A2 六包（契约标定/向导/消费/BOM、材料深化、报价内衬、2D 布局、部件图） | 闲时任务-v2.5.0 | 各 v250-t2-*/t3-* 泳道 → 集成 feat/v2.5.0 | 已合 | 逐包独立评审；T3-A1 PASS（P2×7 修复+NF-1 总控补修）、T3-A2 首轮 REJECT→修复→复核→总控补修 R-1 后放行；泳道工位与分支已全部清理 |
| 票4 T4-A/B/C/D 四泳道（Ribbon 减负/轻悬浮弹窗/异步化与 60fps/CI 棘轮与发版） | 闲时任务-v2.5.0 | huyang-pv-t4-chrome-ribbon / t4-dialog-float / t4-desktop-perf / t4-ci-gates | 进行中 | 基准 2754f04；合入顺序 A→B→C→D；T4-D 含 rust-toolchain（须 rustup 可解析）与 too_many_arguments/禁用词棘轮（以实测为基线） |

## 历史认领（已合入，留存备查）

| 任务 | 负责 | 提交 | 状态 |
|---|---|---|---|
| GB/T 150.4-2024 PWHT 细分钢号判定与 ViewCube 轴测 | Antigravity | da0b4bb | 已合 |
| 企业数据库中心与元件库复用 | Gemini 桌面 | 52e8191 / 1d203c2 | 已合 |
| CSV 公式注入 + 介质分组 fail-safe | Gemini 桌面 | 1d203c2 | 已合 |
| 规则文件同源 + pre-push 钩子 + 沙盒纪律 | ZCode | 4c94750 / f196552 / 0984cdb | 已合 |
| 守则真源切 AGENTS.md（GEMINI.md 降为 Antigravity 入口） | Gemini 桌面 | 1a52d5b | 已合 | ⚠ 该提交未走 PR 直推 main；`core.hooksPath` 不随仓库分发，新环境需跑 `scripts/setup-hooks.sh` |
| v2.4.0 票1：E 全元件可编辑闭环（E0~E7）+ P 构件参数补全（P0~P4），多代理并行 | 闲时任务-v2.4.0 票1 | feat/v240-* 五工位 + 集成 feat/v2.4.0 | 已合 | 经 PR #105（feat/v2.4.0 → main，2026-12-02）合入 main；独立评审由集成方在冲突处置中静态核对（非等价独立评审，如实标注）；集成分支四件套全绿 738 测试；任务书 /Users/apple/Desktop/开发工作区/压力容器/PVStudio-v2.4.0-闲时任务书/；账本 docs/evolution/LEDGER.md「v2.4.0 升级账」 |
| v2.4.0 票4：X 高影响修复（X1~X5）+ R 收口发版 + 清扫（S0~S7 顺延） | 闲时任务-v2.4.0 票4 | feat/v240-x12 / x34 / x5 三工位 + feat/v240-rdocs 文档工位 + 集成 feat/v2.4.0 | 已合（收口定稿） | X 三包经 merge 6f50f52 / 3b1144a / 71129db 合入集成工位，R 文档与打包经 64ab11c 合入；版本 bump 2.4.0（8032ae3，不打 tag）；独立评审 rdocs 两轮 PASS、x5 / x12 / x34 均 PASS；终态全量验证由总控进行；S0~S7 顺延（票3 未入队）；任务书 /Users/apple/Desktop/开发工作区/压力容器/PVStudio-v2.4.0-闲时任务书/票4-高影响修复与收口发版.md；收尾账 docs/evolution/LEDGER.md「票4 收尾总结」 |
| v2.4.0 票4 修复代理3：X5 业务弹窗审图门禁与脏数据确认 + 干涉检查入口统一/撤销 64 步触顶提示/交付包称谓统一 | 闲时任务-v2.4.0 票4 | 工位 huyang-pv-v240-x5 / 分支 feat/v240-x5 | 已合入 feat/v2.4.0（71129db） | 5 提交（bb7d3ee/ded9d9c/a382c7d/b35c635/e13bee0）+12 测试、工作区 829/0；报价单价口径按「可改但需确认并在横幅注明」先行处理（最终口径待用户裁决，LEDGER 已记录）；独立评审 7/7 PASS（/tmp/pv_v240_review_x5.md） |
| v2.4.0 票4 修复代理1：X1 快捷计算预填确认弹窗 + X2 批量管口导入预检标注 | 闲时任务-v2.4.0 票4 | 工位 huyang-pv-v240-x12 / 分支 feat/v240-x12 | 已合入 feat/v2.4.0（6f50f52） | 3 提交（132bf35/e675708/42d8cd2）+12 测试（预填解析 7 + 引擎 outcome 4 + 预览回归 1）；评审 2 处小修（hover 票号删除、数量词空格）由 1924574 落实；独立评审 7/7 PASS（/tmp/pv_v240_review_x12.md） |
| v2.4.0 票4 修复代理2：X3 命令 id 补注册与反向门禁 + X4 相对路径残留清零与静态扫描门禁 | 闲时任务-v2.4.0 票4 | 工位 huyang-pv-v240-x34 / 分支 feat/v240-x34 | 已合入 feat/v2.4.0（3b1144a） | 4 提交（b7f2738/d9684dd/fabebc4/91839a6）+8 测试（含 relative_path_gate 静态门禁）；注册条目 103→106，旧管口 CSV 命令双名统一；独立评审 7/7 PASS（/tmp/pv_v240_review_x34.md） |