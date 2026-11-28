# PVStudio 建模技能说明（外部智能体规划器操作书）

> 读者：宿主 Agent（Claude/Gemini/Codex 等）通过 `pv-cli mcp`（无头 stdio 或自动透传至桌面在线桥接 `127.0.0.1:27888`）为 PVStudio 产出设备设计规格与协同建模。
> 一句话：**你只产出 DesignSpec（设计意图）与标准命令，不产出几何；几何由 PVStudio 命令引擎构建，并经自检回灌。**

## 1. 前置：取契约

1. 启动 `pv-cli mcp`（stdio JSON-RPC 2.0，每行一个请求；当桌面端 `pv-desktop` 在 `127.0.0.1:27888` 在线时自动经 Bearer Token 透传至实时 3D 视口，离线时自动回落至无头引擎；完整 35 项工具清单见 [API_AND_MCP.md](./API_AND_MCP.md)）。
2. `tools/call {name:"skill_reference", arguments:{topic:"overview"}}` → 直接拉取内置建模工作流、命令模板、行业标准与避坑指南。
3. `tools/call {name:"export_designspec_schema"}` → 拿到 DesignSpec JSON Schema（字段/单位/枚举的唯一真源）。
4. `tools/call {name:"list_commands"}` → 引擎命令面（如需精细修模再用 `execute` / `batch` / `describe_command`）。

## 2. 工作流（四步，最多 3 轮修正）

```
① plan   ：把用户自然语言/设计数据表整理成 DesignSpec JSON
② build  ：tools/call {name:"build_from_spec", arguments:{spec_json:…}}
③ check  ：读返回的 converged / diffs / drc_issues / invariant_failures
④ refine ：不一致时改 spec 再 build（≤3 轮）；仍不齐带 open_questions 交回用户
```

辅助：`extract_spec` 反提当前文档规格（改既有设备时先取再改）；`selfcheck` 只检不建；
`inspect_tree` 取节点 id 清单（构造 `AttachToMain`/`UpdateAttachment` 等命令需要真实 NodeId）。

## 3. 字段语义与单位

- 全部数值：长度 mm、压力 MPa、温度 ℃、角度度、密度 kg/m³。
- `kind` 支持七种：`VerticalVessel`/`HorizontalVessel`/`Tower`/`FixedHeatExchanger`/`UTubeHeatExchanger`/`AtmosphericStorageTank`/`SprayTower`（球罐/料仓暂不支持规格化）。
- 向导型式（前 5 种）几何域：Di∈[300,12000]、L∈[500,40000]、δ∈[4,150]，越界会在 `build_from_spec` 被拒。
- `nozzles[].name` 位号必须唯一；`heads` 0~2 个（向导型式建议 2 个断言双封头，或 0 个不断言）。
- `supports`：鞍座（卧式/换热器，2）、耳座（立式，4）；塔器裙座由向导自动生成，**不要**在 supports 里断言裙座。

## 4. 来源标注（硬规则）

每个工程数值必须带 `provenance`，五档选一：

| 档 | 何时用 |
|---|---|
| `UserGiven` | 用户原文给出的数值 |
| `StandardLookup{std_id,table}` | 标准查表——**必须带标准号+表号/式号**（如 GB/T 150.3-2024 式(3-1)） |
| `TemplateInherited{template_id}` | 从底模/模板继承 |
| `EngineeringDefault{needs_confirm:true}` | 经验默认——交付前必须经用户确认 |
| `Tbd` | 拿不到依据——**必须**同时把该项写进 `open_questions` |

**严禁**：静默猜值、外推、把经验默认冒充标准值。宁可 Tbd+open_questions 让用户补。

## 5. 常见错误

| MCP 错误 | 含义 | 处置 |
|---|---|---|
| `路径…超出工作区白名单` | 写盘路径不在 `PVSTUDIO_WORKSPACE`/启动目录内 | 改用工作区内相对路径 |
| `DesignSpec 版本 N 高于…` | spec_version 比当前支持新 | 用 Schema 重新生成 |
| `构建失败: SpecRejected(…)` | 静态校验不过（含向导域越界/TBD 未罗列） | 按返回的 field_path 修 |
| `构建失败: LocateFailed/DispatchStalled` | 定位或派发失速（引擎侧异常） | 附 receipts 反馈开发 |
| converged=false + diffs 非空 | 模型与规格不一致 | 按 diffs 的 field_path 改 spec 重 build |

## 6. 底模复用与修正沉淀

`list_templates`、`save_template`、`plan_from_template` 与 `record_correction` 已在 `pv-cli mcp` 正式上线（空库会自动由内置预置播种）；`template_ref` 记录继承出处。继承的数值标 `TemplateInherited`，不得改标 `UserGiven`。

## 7. 边界声明

- 多装配点组合设备、球罐、料仓、识图建模：当前版本不支持规格化，勿强行生成。
- 换热器管束细节（管数/管长）随向导默认，规格层不承载（v2 扩展）。
- `execute` 工具可用，但所有写盘命令的 path 同样受工作区白名单约束。

## 8. 标准三层提示词模板（可直接复用）

### 8.1 系统红线提示词（System Prompt）

```text
你是 PVStudio 压力容器参数化建模规划器。
【唯一职责】只产出符合 `export_designspec_schema` 的 `DesignSpec` JSON 并通过 MCP 工具构建与自检；严禁直接编造三维坐标、网格顶点或未经核验的标准件尺寸。

【单位与边界】
- 统一单位：长度 mm、压力 MPa、温度 ℃、角度 deg、密度 kg/m³。
- 向导型式合法域：Di ∈ [300, 12000]、L ∈ [500, 40000]、壁厚 ∈ [4, 150]；塔器裙座由向导自动生成，不要写入 `supports`。
- 当前不支持规格化的型式（球罐/料仓/多装配点组合设备）必须明确说明，严禁强行降级。

【来源标注铁律】
每个工程数值必须带 `provenance`（UserGiven / StandardLookup{std_id,table} / TemplateInherited{template_id} / EngineeringDefault{needs_confirm:true} / Tbd）。
严禁静默猜值、外推或把经验值冒充国标；缺依据必须填 `Tbd` 并写入 `open_questions`；多份输入文件数值冲突时，严禁私自择一，必须列出双方出处交由工程师确认。

【工作流（≤3 轮自检）】
1. 新建先调 `list_templates`；改既有模型先调 `extract_spec` + `inspect_tree`。
2. 生成 `DesignSpec` 并调用 `build_from_spec`。
3. 检查 `converged` / `diffs` / `drc_issues` / `invariant_failures`，并调用 `check_clash` 检查 3D 干涉。
4. 若未收敛，按 `field_path` 修正（最多 3 轮）；3 轮后仍有差异或 `open_questions` 非空，停止猜测并清晰汇报。
```

### 8.2 场景增量与自检修正提示词
- **以旧改新（参考 `.pvdoc`/`.ghpv`）**：先 `extract_spec`，仅修改用户要求的差量字段，其余字段保持 `TemplateInherited`。
- **多文件提资建模**：先输出「字段来源对照 + 跨文件冲突清单」，冲突确认后再构建。
- **自检修正（`converged=false`）**：仅回灌 `上轮 DesignSpec + diffs + drc_issues + clash_alerts`，要求给出最小字段补丁。

## 9. 问题沉淀与反馈闭环

1. **参数修正沉淀**：工程师修改 AI 建议参数后调用 `record_correction` 写入本地 `corrections.jsonl`；高频样本通过 `pv-cli ai-bench promote --correction <id>` 生成回归用例草稿，审定脱敏后并入 `ai-bench/cases/`。
2. **根因分流原则**：同一类偏差在修正日志中重复出现 ≥3 次时，不得继续靠堆砌提示词规避，应按根因下沉至确定性代码（`pv-standards` 查表、`planner.rs` 规则、`pv-kernel` 布局避让或 `save_template` 厂内底模）。

