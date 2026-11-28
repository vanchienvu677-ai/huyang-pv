# PVStudio 文档索引

本目录维护 **PVStudio**（压力容器三维参数化与数字化交付平台）的架构设计、接口契约、研发规范与演进记录。

## 一、核心架构与子系统设计

| 文档 | 内容说明 |
|---|---|
| [ARCHITECTURE_BLUEPRINT.md](./ARCHITECTURE_BLUEPRINT.md) | 总体架构蓝图（V3.3 最终定稿：20 成员稳态、`pv-ai`/`pv-ext` 收口、File-First + `AppPaths` 与 2D 单真源） |
| [ARCHITECTURE_DECOUPLING_PLAN_2026-11-27.md](./ARCHITECTURE_DECOUPLING_PLAN_2026-11-27.md) | 软件架构深度解耦与存储演进方案（v1.3 最终定稿：Phase 0–3 拆单路线、棘轮门禁与验收标准） |
| [M1.4_FAB_QUOTE_AND_EXPORT_DESIGN.md](./M1.4_FAB_QUOTE_AND_EXPORT_DESIGN.md) | 工艺制造、焊材定额、14 列精细化报价、STEP AP214 与 AC1009 DXF 导出设计 |
| [AI_MODELING_AND_SELF_IMPROVEMENT_DESIGN.md](./AI_MODELING_AND_SELF_IMPROVEMENT_DESIGN.md) | `DesignSpec` 双向规格模型、自检闭环、模板规划器与评测基准架构 |
| [AI_MODELING_SKILL.md](./AI_MODELING_SKILL.md) | 外部智能体调用 PVStudio 建模闭环的操作手册 |

## 二、开发者与集成手册

| 文档 | 内容说明 |
|---|---|
| [DEVELOPER_GUIDE.md](./DEVELOPER_GUIDE.md) | 开发环境搭建、Worktree 隔离流程、四联检门禁与新增构件/命令标准步骤 |
| [API_AND_MCP.md](./API_AND_MCP.md) | `pv-server` REST API 鉴权/并发/路由契约与 `pv-cli` JSON-RPC 2.0 MCP 工具清单 |
| [插件开发指南](../plugins/README.md) | JSON 单价数据包与跨语言子进程命令插件规范 |

## 三、研发协作与演进记录

| 文档 | 内容说明 |
|---|---|
| [开发守则](../AGENTS.md) | 多会话并行开发红线、提交规范、L0–L5 架构约束与零违禁 lint 要求（唯一真源） |
| [变更日志](../CHANGELOG.md) | 按版本记录架构重构、功能演进与缺陷修复 |
| [evolution/PLAYBOOK.md](./evolution/PLAYBOOK.md) | 仓库常规作业手册与维护流程 |
| [TASK_BOARD.md](./TASK_BOARD.md) | 并行任务认领与合入看板 |
| [GAOHUI_PV_RESEARCH_MATRIX.md](./GAOHUI_PV_RESEARCH_MATRIX.md) | 高惠PV（GHPV）全量技术调研与 1:1 功能对标矩阵（2026-11-27 复核更新版） |
| [evolution/LEDGER.md](./evolution/LEDGER.md) | 架构与评测演进账本（含基准数据与勘误证据链） |

## 四、历史调研与阶段归档（`archive/`）

早期行业调研、第三方内核评估与已合入阶段的临时审阅记录已统一收纳至 `docs/archive/`，仅供背景追溯，不作为现行产品边界约束：

- [archive/SOLIDCRAFT_BENCHMARK_AND_SOLIDCORE_EVAL.md](./archive/SOLIDCRAFT_BENCHMARK_AND_SOLIDCORE_EVAL.md) — 命令注册表与可选 B-Rep 后端评估报告
- [archive/P0_HARDENING_REVIEW.md](./archive/P0_HARDENING_REVIEW.md) — 已合入分支 `feat/p0-hardening` 的安全加固与模块化验收记录
- [archive/GAOHUI_PV_RESEARCH_MATRIX.md](./archive/GAOHUI_PV_RESEARCH_MATRIX.md) — 早期行业桌面软件能力调研矩阵（2026-11-23 历史归档）
- [archive/gaohui_dialogs/GAOHUI_DIALOG_RESEARCH.md](./archive/gaohui_dialogs/GAOHUI_DIALOG_RESEARCH.md) 与 [GAOHUI_DIALOG_SPEC.md](./archive/gaohui_dialogs/GAOHUI_DIALOG_SPEC.md) — 早期参数弹窗布局调研记录
