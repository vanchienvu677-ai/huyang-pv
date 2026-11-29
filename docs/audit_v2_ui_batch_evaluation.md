# audit-v2-full UI/安全批次逐项评估报告（2026-11-30）

> 评估范围：`feat/audit-v2-full` 分支（23 提交，tip `04e7ebd`）中 P1 级 UI/渲染/安全批次。
> 判定口径：①「补丁级等价」= 同一提交以不同 SHA 已在 main；②「功能级等价」= main 用不同实现覆盖了同一需求；
> ③「独有」= main 无对应实现。评估方法：SHA 祖先判定 + `git cherry` 补丁等价 + main 代码 grep 实证。
> P0×3 与 P1-S2（服务端脱敏）已经 PR #72/#73 落地，本表不再列。

## 一、判定总表

| 提交 | 主题 | 判定 | 证据（main 现状） | 建议 |
|---|---|---|---|---|
| `7a1eac1` | viewport-gpu 剖视黄金图离屏回读基建与三态基线 | **独有** | main 的 `pv-viewport-gpu/src/tests.rs` 有 `readback_rgba` 测试工具，但无「三态基线机制」（bootstrap/PVSTUDIO_GOLDEN_UPDATE/逐像素容差比对）与 golden PNG 基线文件 | **高价值**：渲染回归防护的基建，建议整体移植（`lib.rs`+167 与 1 个 PNG，依赖少） |
| `31ae4c7` | 弹窗外壳 0.85 屏高钳位与分栏弹性（批次1） | **独有** | main `dialog_helpers/mod.rs:674` 仍是 `screen_rect.height()-108` 固定扣减；无 `×0.85` 比例钳位 | **可移植**：改动小（5 文件 8 行），Footer 可见性收益直接；批次2+（74 窗 StripBuilder）已被提交自身否决（新增依赖红线），不必跟进 |
| `d71f372` | 示意图自适应矩形 `adaptive_diagram_rect`（28 处迁移） | **独有** | main 的 `pv-ui-kit/diagrams/primitives.rs` 无此 API；`allocate_exact_size(Vec2::new(23x,..))` 固定分配点在 dialogs/dialog_helpers 仍有 28 处 | **可移植**：机械迁移但面广（11 文件），建议与 T11 黄金图批次合并做（同提交内的结论：滚轮缩放/拖拽平移需架构改动，留待后续） |
| `87f091f` | AI 消息区底部栈实测高度缓存防按钮顶出 | **独有（小）** | main 有 `stick_to_bottom(true)` 但无 `bottom_dock_h_id` 高度缓存让位机制；440 上限仍在 | **可移植**：+19 行单文件，收益明确（发送按钮不再被条件状态条顶出） |
| `f0738c2` | 属性栏左列可拖拽比例持久化与抽屉联动 | **独有** | main 的 `inspector_panel/properties.rs` 无拖拽分栏实现 | **可移植**：+84 行 4 文件；属体验增强，优先级中 |
| `c98ff61` | AI 非敏感偏好持久化 `ai_prefs.rs`（230 行新文件） | **独有** | main 无 `ai_prefs` 模块、无互斥视图持久化 | **可移植**：新文件为主冲突小；注意提交自述排除了 API Key 与 auto_approve_all（安全边界已内置） |
| `decfb55` | ACP 免审批三护栏防高危静默放行 [P1-S3] | **部分等价** | main 的 `acp_client.rs` 有权限审批选项与 deny 通道（:123/:354/:1114），但无「三护栏」完整语义（需对照提交细读缺口） | **需人工细比**：安全相关，移植前逐条核对 main 现有审批链是否已覆盖同三个高危面 |
| `baad0ae` | 本地控制桥 /rpc Host 回环与 Origin 同源校验 [P1-S4] | **功能级等价** | main `control_bridge.rs` 已有：仅绑 127.0.0.1（:3/:131）+ 256-bit Bearer + Host 头拒绝（:553）+ browser Origin 拒绝（:561） | **无需移植**（main 实现更完整：多了 Bearer 令牌） |
| `d24ddd7` | 构件拓扑闭合语义防非闭合薄片 Stencil 泄漏 [P1-渲染2] | **部分等价** | main 的 `pv-geom` 已有 `is_watertight_closed`（量化合并版，比提交里的 `is_watertight(tolerance)` 更严）；`pv-viewport-gpu/buffers.rs` 已有 `is_closed_solid` 字段参与过滤。**缺口**=kernel 构建侧未接水密自检（提交 +13 行 `is_watertight` 委托与附件构建点测试） | **可移植（收尾接线）**：把 main 已有的水密判定接到 kernel 构建点+30 行测试，零算法风险 |
| `dc127da` | 图元示意 80 处硬编码配色迁移语义化调色板 | **大部分等价** | main 的 `attachments.rs`/`special_parts.rs`/`auxiliary_parts.rs` 硬编码色已归零（`grep from_rgb` = 0）；残留 `main_parts.rs` 10 处（曲线深浅色） | **低优先**：残留 10 处仅观感统一问题，可顺手清或留 |
| `8027b3d` | 剖切方案补存封口开关与斜剖面溢出量暴露 [P1-预设] | **部分等价** | main 已有 `show_section_cap` 持久化（:222/:693/:978/:1129 含 serde default）与超 6 平面**显式报错**（:1075，比提交的「静默截断+溢出量可查」更严格）；**缺口**=提交的 `clip_plane_overflow_count()` API 与旧 JSON 兼容回归测试 | **低价值**：main 的显式报错语义优于静默截断；唯一缺口是溢出量查询 API（UI 想显示「另有 N 个未生效」才需要），暂缓 |
| `488c76e` | AI 撤销卡片绑定场景版本防误撤 [P1-撤销] | **功能级等价** | main `ai_modeling_panel.rs:81-82` 已有 `undoable_msg_revisions: HashMap<usize,(u64,u64)>` 绑定 `(tab_uid, scene_revision)`——同一机制更强实现 | **无需移植** |
| `caf11d6` | 锁定 HTML 导出三面 XSS 转义现状测试 [P1-S5] | **部分等价** | main 的 `html_viewer.rs` 转义已齐（escape_js/escape_html 全部插值点），且该文件自带 `mod tests`。**缺口**=提交的三面锁定测试（strength_report/quote14 的 XSS 注入面测试 +60 行）未入库 | **可移植（测试加固）**：纯测试增量，锁死现有转义不被未来改动破坏，零风险 |
| `1b2e7ee` | ZIP 解压综合护栏防炸弹与路径逃逸 [P1-S1] | **功能级等价** | main `pv-storage/src/safe_zip.rs` 已有 10 处炸弹/穿越/预算护栏（ca81e99/ad4a999 两轮落地） | **无需移植**（main 版本更全面） |

## 二、汇总

- **功能级等价（无需动作）**：`baad0ae`、`488c76e`、`1b2e7ee`（3 项）——main 均有更强实现
- **大部分等价（顺手项）**：`dc127da`（剩 10 处色值）、`8027b3d`（缺溢出量 API，暂缓）（2 项）
- **独有/缺口，建议移植**（按价值排序）：
  1. `7a1eac1` 剖视黄金图基建（渲染回归防护基建，+175 行+1 PNG）
  2. `caf11d6` XSS 转义锁定测试（纯测试 +60 行，零风险）
  3. `d24ddd7` kernel 水密自检接线（main 算法已在，仅接线 +30 行测试）
  4. `87f091f` AI 面板高度缓存（+19 行）
  5. `31ae4c7` 弹窗 0.85 钳位（8 行×5 文件）
  6. `d71f372` 示意图自适应矩形（11 文件 28 处机械迁移，建议与 ① 同批）
  7. `f0738c2` 属性栏拖拽（+84 行，体验增强）
  8. `c98ff61` AI 偏好持久化（+230 行新文件）
- **需人工细比**：`decfb55` ACP 三护栏（安全面，不能只看标题移植）

## 三、移植注意（留给后续会话）

1. 分支基线是 5235d50 之前的代码（含 11-28 旧布局），**不可 cherry-pick**——须按当前 main 代码重新实现语义（同 PR #72/#73 移植纪律）。
2. `docs/evolution/AUDIT_V2_PROGRESS.md` 在两线各有版本（分支内叫 `AUDIT_V2_PROGRESS.md`，main 无此文件），移植时不带账本，进度回写由本报告承担。
3. `31ae4c7` 批次2+ 需新增 egui_extras 依赖——仓库红线禁新增依赖，其自述的替代路径（egui Panel::bottom）已验证但未实施，移植批次1 即可，批次2+ 不跟进。
4. 移植后统一过四件套 + PR 流程（pre-push 钩子强制 feat 分支）。

## 四、附：A4 风震保守修复全链核查（任务D，2026-11-30）

**结论：A4 保守修复全链完好，无需代码改动。**

- **判定语义**：`tower_wind.rs` 全部六个判定字段（`passed`/`skirt_passed`/`skirt_top_passed`/`bolts_passed`/`foundation_passed`/`base_ring_passed`）恒置 `None`（:471~:486 无一处 `Some`），头部注释与字段文档双留痕「近似公式阶段不出具合格判定」。
- **all_passed 阻断**：`strength_report/mod.rs:985` `tw.passed == Some(true)`——None 永不通过。
- **五处渲染全部按 None 走中性色**：CSV「未校核」（render.rs:415）、HTML 徽章 warn「风震未校核（须人工复核）」（:738）、公式步骤 `status_ok: None`（:1204）、桌面端中性橙（capp_strength.rs:554）、Markdown 同口径。
- **自创公式清单（NB/T 47041-2014 原文录入后替换，TODO(溯源) 已在位）**：
  1. `tower_wind.rs:297` βz 简化式（自创经验式，非第 5 章逐段脉动增大系数法）
  2. `tower_wind.rs:325` T1=0.015H√(λ/10)（自创近似式，非式(6-XX) 振型分解法）
  3. `tower_wind.rs:340` 0.67H 等效重心（均布质量假设，标准要求按实际质量分布）
- NB/T 47041 引用共 85 处（34 文件），绝大多数为标准号标注/文档展示；出计算语义的集中在 `pv-calc/src/tower_wind.rs`（24 处）与 `strength_report`（9 处），均受上述 None 保守闸门保护。
