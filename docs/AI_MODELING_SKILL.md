# PVStudio 建模技能说明（外部智能体规划器操作书）

> 读者：宿主 Agent（Claude/Gemini/Codex 等）通过 pv-cli 的 stdio MCP Server 为 PVStudio 产出设备设计规格。
> 一句话：**你只产出 DesignSpec（设计意图），不产出几何；几何由 PVStudio 命令引擎构建，并经自检回灌。**

## 1. 前置：取契约

1. 启动 `pv-cli mcp`（stdio JSON-RPC 2.0，每行一个请求）。
2. `tools/call {name:"export_designspec_schema"}` → 拿到 DesignSpec JSON Schema（字段/单位/枚举的唯一真源）。
3. `tools/call {name:"list_commands"}` → 引擎命令面（如需精细修模再用 `execute`）。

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

## 6. 底模复用

`list_templates`（后续版本）可检索历史底模；`template_ref` 记录继承出处。
继承的数值标 `TemplateInherited`，不得改标 `UserGiven`。

## 7. 边界声明

- 多装配点组合设备、球罐、料仓、识图建模：当前版本不支持规格化，勿强行生成。
- 换热器管束细节（管数/管长）随向导默认，规格层不承载（v2 扩展）。
- `execute` 工具可用，但所有写盘命令的 path 同样受工作区白名单约束。
