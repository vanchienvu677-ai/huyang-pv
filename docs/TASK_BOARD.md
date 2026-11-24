# HuyangPV 并行任务板

> **规则**：① 开干前先认领（加一行）；② 撞车（同文件同目标）以认领人为准，未认领先加行；③ 完成改"待审"并 @审查方；④ 合入改"已合"。
>
> **门禁组合**（GitHub Pro 未开通，服务端无分支保护，2026-11-23 定）：
> 本地 `pre-push` 钩子禁直推 `main` + 一律走 PR + CI 双 check（编译/分层/clippy、单元测试）+ 审查方只审 PR（diff 冻结边界）。
> `--no-verify` 仅限用户明确要求；未经用户确认严禁 `git push`。

| 任务 | 负责会话/人 | worktree / 分支 | 状态 | 备注 |
|---|---|---|---|---|
| ai-worktree.sh + sccache + 守则真源切 AGENTS.md | Gemini 桌面 | 1a52d5b（直推 main，未走 PR） | 已合 | 软链已随提交拨正；`huyang.mdc` 过时文件由本 PR 删除 |
| TASK_BOARD 认领板 + PR 模板 + setup-hooks + mdc 去重 | ZCode | PR #9（abc702e） | 已合 | — |
| 高惠 4 页签工艺接管/人孔标杆弹窗深化 | Antigravity | main | 已合 | 4 页签完整布局 + 无法兰/管口用途/SCH/斜插角/转臂联动 |
| 视口滑杆毫米精确读出与 ViewCube 轴测快捷切换 | Antigravity | da0b4bb | 已合 | ViewCube ISO 按钮 + 三向剖切毫米输入 |
| GB/T 150.4-2024 表 4 细分钢号 PWHT 判定 | Antigravity | da0b4bb | 已合 | 铬钼钢 0mm、低合金 25/32mm、不锈钢免除 |
| PWHT 三处口径统一（引擎下沉 L0 pv-standards） | ZCode | PR #12（ae2a663） | 已合 | 阈值数值未改；表 4 预热放宽值与铁素体不锈钢待用户核对 |
| worktree 脚本 clean 两处缺陷修复 + 基准改 origin/main | ZCode | PR #13（a75696d） | 已合 | — |
| 合并门禁脚本 pr-merge-when-green + clean 目录校验 + clean-all 路径修复 | ZCode | PR #14（07448c8 / a505b8f） | 已合 | 由该脚本自己等 CI 绿后合并（自举验证），自测 26 例通过 |
| 弯头弯曲半径单一真源（标准表下沉 L0 pv-standards，内核 / BOM / 弹窗同源） | ZCode | PR #18（e7d685a） | 已合 | 36 行已对照 GB/T 12459-2017 表 2 / 表 5（公开转载全文，非官方发行渠道）；去掉 [60,450] 钳位；由门禁脚本等 CI 绿后合并 |
| 闲时任务第1代：P0/P1对账收尾 + AI建模闭环(DesignSpec/编译器/基准) + 进化账本 | ZCode 闲时 | PR #21（feat/idle-gen1） | 已合 | 20+提交；四件套绿255测试；证据链 docs/evolution/LEDGER.md |
| 裙座螺栓座扣减口径一致化（筋板盖板钢材量下沉 pv-kernel 单一真源，BOM 按内核实际计入量扣减） | ZCode | PR #19（d8e7a58） | 已合 | 3D 几何不变；垫板仍为 BOM 估算并在备注注明；旧代码下新测试报“裙座行 1962.7 应为 2012.7”（红灯已验证） |
| HG/T 21574 吊耳校核 + 命令面板键盘直达 | 并行会话（feat/lifting-lug-and-drc） | PR #20（54d9803） | 已合 | 并行会话产物；pv-calc 新增 lifting_lug.rs、nozzle_drc / silo / validation 增强；按并行纪律未改其代码，仅登记 |
| 高惠资料审核失实修正（调研矩阵/弹窗规格/界面对照表）+ `.ghpv` 导入有损点修复 | AutoClaw | PR #17（feat/gaohui-fidelity） | 已合 | 依据《高惠PV资料全面审核报告_20261123》；ghpv.rs 新增导入审计报告与真实键回退（+2125 行，四件套本地通过）；遗留：PN换算近似、封头+2.0、罐顶厚度语义、equipment_tag 仍取文件名 |

## 历史认领（已合入，留存备查）

| 任务 | 负责 | 提交 | 状态 |
|---|---|---|---|
| GB/T 150.4-2024 PWHT 细分钢号判定与 ViewCube 轴测 | Antigravity | da0b4bb | 已合 |
| 企业数据库中心与元件库复用 | Gemini 桌面 | 52e8191 / 1d203c2 | 已合 |
| CSV 公式注入 + 介质分组 fail-safe | Gemini 桌面 | 1d203c2 | 已合 |
| 规则文件同源 + pre-push 钩子 + 沙盒纪律 | ZCode | 4c94750 / f196552 / 0984cdb | 已合 |
| 守则真源切 AGENTS.md（GEMINI.md 降为 Antigravity 入口） | Gemini 桌面 | 1a52d5b | 已合 | ⚠ 该提交未走 PR 直推 main；`core.hooksPath` 不随仓库分发，新环境需跑 `scripts/setup-hooks.sh` |
