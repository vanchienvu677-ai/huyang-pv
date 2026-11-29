# PVStudio 文档索引

本目录维护 **PVStudio**（压力容器三维参数化与数字化交付平台）的架构设计、接口契约、研发规范与演进记录。

## 一、核心架构与子系统设计

| 文档 | 内容说明 |
|---|---|
| [ARCHITECTURE_BLUEPRINT.md](./ARCHITECTURE_BLUEPRINT.md) | 总体架构蓝图（V3.3 最终定稿：20 成员稳态、`pv-ai`/`pv-ext` 收口、File-First + `AppPaths` 与 2D 单真源） |
| [ARCHITECTURE_DECOUPLING_PLAN_2026-11-27.md](./ARCHITECTURE_DECOUPLING_PLAN_2026-11-27.md) | 软件架构深度解耦与存储演进方案（v1.3 最终定稿：Phase 0–3 拆单路线、棘轮门禁与验收标准） |
| [AUDIT_REPORT_2026-11-27.md](./AUDIT_REPORT_2026-11-27.md) | 全仓代码与工程审核报告（定稿 v2.0 + PR #61 / #62–#73 落地进度对照） |
| [CAD_UX_AND_MENU_OPTIMIZATION.md](./CAD_UX_AND_MENU_OPTIMIZATION.md) | 桌面端 CAD 交互、7 项菜单架构与审图联动优化设计方案（核心已落地，余项持续迭代；§5.8–5.11 落地状态对照见 §5.12） |
| [AI_MODELING_AND_SELF_IMPROVEMENT_DESIGN.md](./AI_MODELING_AND_SELF_IMPROVEMENT_DESIGN.md) | `DesignSpec` 双向规格模型、自检闭环、模板规划器与评测基准架构 |
| [AI_MODELING_SKILL.md](./AI_MODELING_SKILL.md) | 外部智能体调用 PVStudio 建模闭环的操作手册（含 `skill_reference` 与桌面桥接协同） |

## 二、开发者与集成手册

| 文档 | 内容说明 |
|---|---|
| [DEVELOPER_GUIDE.md](./DEVELOPER_GUIDE.md) | 开发环境搭建、Worktree 隔离流程、四联检门禁与新增构件/命令标准步骤 |
| [API_AND_MCP.md](./API_AND_MCP.md) | `pv-server` REST API 契约、`pv-cli` 流水线、35 项 MCP 工具清单与桌面在线控制桥 |
| [插件开发指南](../plugins/README.md) | JSON 单价数据包与跨语言子进程命令插件规范 |

## 三、研发协作与演进记录

| 文档 | 内容说明 |
|---|---|
| [开发守则](../AGENTS.md) | 多会话并行开发红线、提交规范、L0–L5 架构约束、零违禁 lint 要求与界面用词规范（唯一真源） |
| [变更日志](../CHANGELOG.md) | 按版本记录架构重构、功能演进与缺陷修复 |
| [evolution/PLAYBOOK.md](./evolution/PLAYBOOK.md) | 仓库常规作业手册与维护流程 |
| [TASK_BOARD.md](./TASK_BOARD.md) | 并行任务认领与合入看板 |
| [GAOHUI_PV_RESEARCH_MATRIX.md](./GAOHUI_PV_RESEARCH_MATRIX.md) | 高惠PV（GHPV）全量技术调研与 1:1 功能对标矩阵（2026-11-28 同步更新版，2026-11-30 局部修订 §四.9） |
| [evolution/LEDGER.md](./evolution/LEDGER.md) | 架构与评测演进账本（含基准数据与勘误证据链） |
| [standards/标准录入核对_吊柱_刚性环支座.xlsx](./standards/标准录入核对_吊柱_刚性环支座.xlsx) | 吊柱（HG/T 21639-2005）与刚性环支座（NB/T 47065.5-2018）标准录入核对表（原件签核记录） |

## 四、历史调研与阶段归档（`archive/`）

早期行业调研、第三方内核评估与已合入阶段的临时审阅记录已统一收纳至 `docs/archive/`，仅供背景追溯，不作为现行产品边界约束：

- [archive/M1.4_FAB_QUOTE_AND_EXPORT_DESIGN.md](./archive/M1.4_FAB_QUOTE_AND_EXPORT_DESIGN.md) — M1.4 工艺制造、焊材定额、14 列报价与 STEP/DXF 导出历史设计稿（已于 v2.2.0 落地，现网以源码为准）
- [archive/SOLIDCRAFT_BENCHMARK_AND_SOLIDCORE_EVAL.md](./archive/SOLIDCRAFT_BENCHMARK_AND_SOLIDCORE_EVAL.md) — 命令注册表与可选 B-Rep 后端评估报告
- [archive/P0_HARDENING_REVIEW.md](./archive/P0_HARDENING_REVIEW.md) — 已合入分支 `feat/p0-hardening` 的安全加固与模块化验收记录
- [archive/GAOHUI_PV_RESEARCH_MATRIX.md](./archive/GAOHUI_PV_RESEARCH_MATRIX.md) — 早期行业桌面软件能力调研矩阵（2026-11-23 历史归档）
- [archive/gaohui_dialogs/GAOHUI_DIALOG_RESEARCH.md](./archive/gaohui_dialogs/GAOHUI_DIALOG_RESEARCH.md) 与 [GAOHUI_DIALOG_SPEC.md](./archive/gaohui_dialogs/GAOHUI_DIALOG_SPEC.md) — 早期参数弹窗布局调研记录（配图素材见同目录 `01_主构件弹窗` ~ `05_通用工具与交付弹窗` 五个子目录，共 56 张截图）
