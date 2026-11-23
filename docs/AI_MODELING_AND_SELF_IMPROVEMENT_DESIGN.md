# AI 建模与自改进机制设计（第 1 代）

> 状态：第 1 代闲时任务设计稿（2026-11-24，工位 feat/idle-gen1）。
> 范围声明：本文只覆盖轨道 B（AI 建模第一个纵向闭环）与轨道 C（自改进两层机制）的设计；轨道 A（P0/P1 对账收尾）不涉及架构变更，见 `docs/evolution/LEDGER.md` §1-2。
> 硬性约束（任务书第四节，本文遵守）：AI 只产出 DesignSpec 不产出几何；每个数值带来源；L0-L4 无头纯净；本代不做 GUI 大改/识图/真实 LLM 联调/新导出格式。

---

## 1. 目标与非目标

**目标**：打通第一条纵向闭环——自然语言或 CSV 设计数据表 → DesignSpec → 命令批 → 引擎建模 → 反提规格自检 → 差异回灌（≤3 轮），配可生长基准集与基线成绩。

**非目标（本代明确不做）**：识图建模、真实 LLM 联调、GUI 改动、新设备类型、新导出格式、多装配点复杂设备（叠换/夹套多腔）——首版 DesignSpec 只覆盖引擎现有向导与命令已支持的型式。

## 2. 架构与分层归属

数据流（单一主线，所有写入经命令引擎，不绕过 Undo 与 DRC）：

```
[自然语言]                              [CSV 设计数据表]
     │（外部智能体规划器，宿主 Agent 走 MCP + Schema + 技能说明）│（确定性模板规划器，零 LLM）
     └────────────────────┬──────────────────────┘
                            ▼
                    DesignSpec（L1 类型，含来源标注与待澄清）
                            ▼ 规格编译器（L4：spec → Vec<EngineCommand>）
                    PvEngine::dispatch（逐条执行，含 push_undo）
                            ▼
                    PvDocument（现行模型）
                            ▼ 反提（L1：extract_spec(document) → DesignSpec）
                    SpecDiff（结构化差异） ──不齐──▶ 回灌规划器（≤3 轮）
                            ▼ 齐了
                    自检报告：SpecDiff=∅ + DRC + 不变量（体积/净重/重心/实例数）
```

| 组件 | 归属 | 理由 |
|---|---|---|
| DesignSpec 类型、纯校验、反提 | **L1 `pv-model::spec`** | 反提要读 PvDocument（同层最自然）；MCP/桌面/引擎都能消费；任务书要求类型在 L1 |
| 规格编译器（DesignSpec→命令批） | **L4 `pv-engine::spec_compiler`** | 要构造 EngineCommand 并经引擎执行，任务书要求 L4 |
| 规划器 trait（`Planner`）+ 模板规划器 + CSV 解析 | **L4 `pv-engine::planner`** | 模板规划器要读底模库（L3 pv-storage）与标准默认值（L0），纯函数无网络；放 L4 邻近编译器 |
| BYOK 规划器 trait | **L4 接口 + L5 实现（本代仅假实现单测）** | 网络代码只允许 L5（任务书红线） |
| 自检（diff+不变量） | **L4 `pv-engine::selfcheck`** | 需引擎会话与 scene.summary |
| 修正样本/参考底模存储 | **L3 `pv-storage`** | 持久化层 |
| MCP 工具面、`path` 白名单、ai-bench 评分子命令 | **L5 `apps/pv-cli`** | 宿主接口层 |
| 基准集数据 | 仓库根 `ai-bench/`（数据非代码） | 可版本化、可生长 |
| 指标采集 | `xtask metrics` | 已有工程守卫工具 |

**不新建 crate**（取舍：新 crate 需注册层表、增加边界；本代全部嵌入现有成员，功能边界用模块表达）。

## 3. DesignSpec（L1）

### 3.1 结构（serde + schemars，全部工程数值带来源）

```rust
pub struct DesignSpec {
    pub spec_version: u32,                       // =1；兼容策略见 §3.3
    pub identity: EquipmentIdentity,             // 位号/名称/客户/规范（文本，无来源标注）
    pub kind: EquipmentKind,                     // 型式枚举（§3.2）
    pub conditions: DesignConditions,            // 设计条件（p/t/腐蚀裕量/介质/焊缝系数…，逐项 Sourced）
    pub shell: ShellSpec,                        // 主壳体（Di/直段长/壁厚/材料）
    pub heads: Vec<HeadSpec>,                    // 端部封头（型式/厚度/材料，≤2）
    pub nozzles: Vec<NozzleSpec>,                // 管口表（对齐 BatchNozzleSpec 字段）
    pub supports: Option<SupportsSpec>,          // 支座（型式/数量/材料）
    pub lining: Option<LiningSpecRef>,           // 内衬（引用 pv-lining 配方键+参数）
    pub hx: Option<HxSpec>,                      // 换热器结构（管型/管长/管数…，仅换热器型式）
    pub template_ref: Option<String>,            // 底模 ID（模板继承的出处）
    pub open_questions: Vec<String>,             // 待澄清问题（TBD 项的罗列）
}

pub struct Sourced<T> { pub value: T, pub provenance: Provenance }
pub enum Provenance {
    UserGiven,                                    // 用户原文给出
    StandardLookup { std_id: String, table: String },  // 标准查表（标准号+表号）
    TemplateInherited { template_id: String },   // 模板继承
    EngineeringDefault { needs_confirm: bool },  // 经验默认（待确认）
    Tbd,                                          // 拿不到——禁止静默猜值
}
```

### 3.2 型式枚举（只列引擎现有能力）

`EquipmentKind`：`VerticalVessel / HorizontalVessel / Tower / FixedTubeHeatExchanger / UTubeHeatExchanger / AtmosphericStorageTank / Silo / SphericalTank / SprayTower`。来源：向导 `WizardEquipmentType`（pv-engine lib.rs:131）+ 预置 9 型（presets.rs:14-3022）。编译器对未支持型式返回 `CompileError::UnsupportedKind`，不降级不猜。

### 3.3 版本与兼容

- `spec_version` 目前恒 1；解析侧接受 `spec_version <= CURRENT`，更高版本报"文件较新请升级"类错误（对齐 pvdoc 的 UnsupportedSchemaVersion 先例，pv-storage/pvdoc.rs:91）。
- 新增字段一律 `#[serde(default)]`（对齐审查中危 11 的教训：MaterialPreset 无 default 曾是兼容地雷）。
- DesignSpec 是**可人工编辑、可 diff 的 JSON**：字段名自描述、数值不编码单位（结构体文档统一 mm/MPa/℃）。

### 3.4 纯校验（L1）

`validate_spec(&DesignSpec) -> Vec<SpecIssue>`：型式与字段的静态合法性（Di>0、封头≤2、管口位号不重复、换热器型式必须有 hx、非换热器不得有 hx、TBD 项必须出现在 open_questions）。不重复 DRC 的几何干涉检查。

## 4. 规格编译器（L4）

`compile_spec(&DesignSpec) -> Result<Vec<EngineCommand>, CompileError>`

映射策略（全部走既有命令，零新改型命令）：

| DesignSpec 片段 | 命令 | 备注 |
|---|---|---|
| kind + shell + heads + supports(基础) | `GenerateFromWizard { EquipmentWizardSpec }` | 向导已产出筒体+封头+支座骨架（build_wizard_document, pv-engine lib.rs:3660） |
| 向导覆盖不到的型式（储罐/料仓/球罐/喷淋塔）或需要多段壳体 | `NewEmptyDocument` + `AppendMainComponent`(Cylinder→heads) 链 | 与向导同构，逐段顺接 |
| nozzles | `BatchAttachNozzles { Vec<BatchNozzleSpec> }` | 一次管口表全上（含法兰选型 NozzleFlangeSpec） |
| identity + conditions | `UpdateProjectMeta` | 一次写全 ProjectMeta |
| lining | `UpdateLining` | 引用 pv-lining 配方 |
| hx 细节 | 既有换热器命令（管束/折流板 toggle 类） | 首版仅向导级参数 |
| supports 精细参数 | `AttachToMain`（鞍座/耳座/裙座附件） | 向导 include_supports 之外的手动补 |

执行语义：编译器**只产命令序列**；调用方（引擎新公开方法 `build_from_spec`）逐条 `dispatch`，任何一条失败即停并返回已执行条数（Undo 栈完整，可一键回退）——保证"经命令注册表驱动、不绕过 Undo 与 DRC"。

## 5. 反提与自检（L1 + L4）

- `extract_spec(&PvDocument) -> DesignSpec`（L1）：从 main_chain 首个圆筒取壳体参数、两端封头、attachments 中的接管/支座、meta 直取；provenance 一律标 `TemplateInherited{document}`（模型即事实源）。
- `diff_specs(a, b) -> Vec<SpecDiffItem>`（L1）：字段路径级比较，数值带容差（长度 0.1mm、压力 0.001MPa 相对容差）。
- `run_selfcheck(&mut PvEngine, &DesignSpec) -> SelfcheckReport`（L4）：
  1. `extract_spec` 后 `diff_specs`（期望 vs 实际）；
  2. `DocumentValidator::validate`（DRC 门禁，pv-calc/validation.rs）；
  3. 不变量：`scene.summary` 的 dry_weight_kg / cg_world_mm / instance_count / 容积（对同一 spec 重复编译应稳定，且与 spec 期望一致——期望值来自基准用例标注）。
  4. 不一致 → `SelfcheckReport { diffs, drc_issues, invariant_failures, suggestion }` 回灌规划器（`Planner::refine(spec, report)`），最多 3 轮，仍不齐则带 open_questions 收场。

## 6. 规划器（trait，三种实现）

```rust
pub trait Planner {
    fn plan(&self, input: PlannerInput) -> Result<DesignSpec, PlannerError>;   // PlannerInput { nl: Option<String>, csv: Option<String>, templates: &[TemplateDigest] }
    fn refine(&self, draft: DesignSpec, report: SelfcheckReport) -> Result<DesignSpec, PlannerError>;
}
```

1. **外部智能体规划器（主路径）**：产品不调模型。宿主 Agent 依据 `pv-cli` 导出的 JSON Schema + 《建模技能说明》（docs/AI_MODELING_SKILL.md，§9）生成 DesignSpec JSON，走 MCP `build_from_spec`。本代基线成绩由本会话扮演该规划器手写 spec JSON 产生（产物入 ai-bench/baseline/，可复现）。
2. **确定性模板规划器（必须实现，零 LLM 兜底）**：`TemplatePlanner`——同义词词典（"卧式/卧式容器/horizontal"→HorizontalVessel 等，中文工程口语→枚举/材料牌号/DN 数值正则）+ 设备模板（向导默认参数集）+ 底模检索（按型式与 Di 接近度排序，从 L3 模板库取参数继承）；CSV 设计数据表直接转 DesignSpec（列协议对齐既有 `parse_nozzle_csv_text` 风格：位号/DN/外伸/壁厚/轴向/方位角/…）。
3. **BYOK 规划器（本代仅接口）**：`ByoRemotePlanner` trait 在 L4 定义；实现涉及网络只能 L5，feature `byok` 默认关闭。本代仅用假 key 的桩实现验证接口契约（不发起任何真实请求）。

## 7. 命令面补全

1. **注册表完整性测试**：pv-engine 新增测试——对 `EngineCommand` 做**无通配 exhaustive match**（68 变体逐一映射 registry id），并断言 `registered_commands()` 无重复、无多余。效果：新增变体不入册 → 编译失败（满足"未入册即测试失败"，零新依赖；曾评估 strum，弃）。
2. **补齐现有漏报**：exhaustive match 首跑会暴露 ~19 个漏报变体，逐条补入 registry（title/category/description 中文）。
3. **MCP 新工具**（pv-cli mcp.rs 集中分发处追加）：
   - `build_from_spec { spec_json }`：编译+执行+返回自检首报；
   - `extract_spec {}`：从当前文档反提 DesignSpec；
   - `selfcheck { spec_json }`：独立自检；
   - `export_designspec_schema {}`：吐 DesignSpec JSON Schema（宿主 Agent 消费）；
   - `plan_from_template { nl / csv }`：确定性模板规划器直达（零 LLM 路径）。
4. **`path` 白名单**：MCP 现有 export_step/export_dxf/screenshot 的 `path` 直通 fs 写。加 `WorkspaceRoot` 校验：默认根 = 进程启动 cwd，可用 `PVSTUDIO_WORKSPACE` 环境变量显式指定；任何越界路径（`..` 逃逸、绝对路径不在根内、符号链接逃逸）拒绝并报错。测试：白名单内通过、`../` 逃逸拒绝、外部绝对路径拒绝、符号链接逃逸拒绝。

## 8. 基准集 ai-bench/ 与评分

- 目录：`ai-bench/cases/*.json`（≥12 条，合成/匿名数据，不含客户信息）。每条：
  ```json
  { "id":"bench-001", "kind":"HorizontalVessel",
    "input": { "nl":"…中文自然语言描述…", "csv": "…可选管口表…" },
    "expected_spec": { "shell.di_mm": 1600, "nozzles.length": 4, "…": "字段路径→期望值" },
    "invariants": { "nozzle_count": 4, "dry_weight_kg_range": [900, 1600], "instance_count_min": 10 } }
  ```
- 覆盖：9 种型式全覆盖（≥9 条）+ CSV 输入 ≥2 条 + 含 TBD 诱导（故意缺信息，期望 open_questions 非空）≥2 条 = ≥13 条。
- 评分器：`pv-cli ai-bench run`——对每例执行：规划器产出（`--planner template` 或 `--spec-file`）→ validate → compile → dispatch → selfcheck；输出**字段级准确率**（命中 expected_spec 路径数/总数）与**不变量通过率**（通过例数/总例数）、逐例明细 JSON。确定性：同输入同输出（模板规划器纯函数；dispatch 无随机）。
- 基线成绩：本会话手写每例 DesignSpec JSON（扮演外部智能体规划器）跑 `--spec-file` 模式，成绩记入账本 §3；模板规划器成绩一并记录作对照。

## 9. 《建模技能说明》（docs/AI_MODELING_SKILL.md）

给宿主 Agent 的操作说明（本文件是"外部智能体规划器"的规格书）：如何取 Schema（`export_designspec_schema`）、字段语义与单位、**来源标注规则**（用户给定/标准查表须标准号+表号/模板继承/经验默认待确认/拿不到写 Tbd 并列入 open_questions，严禁猜值）、建议工作流（plan→build→selfcheck→refine≤3 轮）、错误码语义。

## 10. 自改进（轨道 C）

**开发侧**：
- `docs/evolution/LEDGER.md`（已建）：每代一节；本设计落地的证据链随做随记。
- `docs/evolution/PLAYBOOK.md`（已建，≤150 行）：增量修订。
- `xtask metrics`：一条命令输出全部可机器采集指标——四件套逐项结果、测试总数、csv_escape 定义数（源扫描）、命令注册表覆盖率（源扫描：enum 变体数 vs registry 条目数）、golden 用例数、ai-bench 用例数与最近成绩（读 ai-bench/last_run.json）；采集不到的输出 `"manual"`。

**产品侧（最小切片，引擎与存储层，经命令与 MCP 暴露）**：
- 修正样本捕获（L3 `pv-storage::correction_store`）：`record_correction { field_path, suggested, confirmed }` 追加写 `corrections.jsonl`（仅本地，不入 .pvdoc、不外发）；MCP 工具 `record_correction`。
- 参考底模（L3 `pv-storage::template_store`）：`save_template { name, kind, from_document }` 把当前 .pvdoc 的规格化摘要+可参数化字段存为模板；`list_templates` 供模板规划器检索（继承时 provenance=TemplateInherited）。
- 基准可生长：`pv-cli ai-bench promote --correction <id>`——把用户确认过的修正样本生成基准用例草稿（`ai-bench/pending/`），人工审定后移入 cases/（防污染：草稿不直接计分）。

## 11. 错误处理汇总

| 层 | 错误 | 行为 |
|---|---|---|
| L1 校验 | SpecIssue | 编译前拦截，返回全部问题（不首错截断） |
| L4 编译 | CompileError::UnsupportedKind/MissingField/InconsistentSpec | 拒绝编译；不降级、不猜 |
| L4 执行 | dispatch 失败 | 停止后续命令，返回已执行数；Undo 栈可整体回退 |
| L4 自检 | diff/DRC/不变量不齐 | 结构化报告回灌，≤3 轮后带 open_questions 结束 |
| L5 MCP | path 越界/JSON 解析失败 | 明确错误码+中文说明，不静默 |

## 12. 测试策略

- 全部新模块 TDD（先失败测试）；每片四件套全绿后本地提交。
- golden（crates/pv-calc/tests/golden/）已有 2 组 4 例，本代不回改。
- pv-engine：exhaustive 注册表测试、编译器逐型式至少 1 例（9 型式 × compile→dispatch→extract→diff=∅）、CSV 解析表驱动测试、白名单 4 例。
- pv-model：Sourced 序列化 round-trip、旧版本 spec（无新字段）兼容加载。
- ai-bench：评分器自身用 1 条合成用例做自测（防"改期望凑分"：期望值与用例输入一起评审提交）。
- BYOK：假 key 桩单测（trait 契约）。

## 13. 备选方案与取舍记录

| 决策点 | 选 A | 弃 B | 理由 |
|---|---|---|---|
| DesignSpec 归属 | L1 pv-model | 新建 pv-spec crate / L4 | 不新增层表成员；反提与类型同层；消费方全覆盖 |
| 注册表完整性 | exhaustive match 测试 | strum EnumIter | 零新依赖；编译期强制；不引入宏魔法 |
| CSV 解析 | 自写（对齐 parse_nozzle_csv_text 风格） | csv crate | 格式定制（中英文表头/单位后缀）；先例一致 |
| 编译器执行 | 逐条 dispatch | 批量事务命令 | 不新增命令语义；失败即停+Undo 天然可用 |
| 不变量来源 | scene.summary 既有聚合 | 新算 | 单一真源，避免第二套质量计算 |
| 基准评分 | 字段路径级准确率 | 整体 spec 全等 | 部分命中可度量进步，支持逐代对比 |
| ai-bench 放仓库根 | 数据目录 | crates 内 | 可版本化 diff、非代码资产、CLI 可发现 |

## 14. 风险与开放问题

1. `GenerateFromWizard` 对储罐/料仓/球罐/喷淋塔的覆盖度需实现期核实（不足则走 AppendMainComponent 链，映射表 §4 已备）。
2. 反提规格对多装配点文档只取主装配（首版限制，open_questions 提示）。
3. ai-bench 基线成绩由本会话手写 spec 产生——"运动员兼裁判"风险：用 `--spec-file` 与 `--planner template` 两条通道独立复跑交叉验证，评分逻辑不自见手写产物。
4. 修正样本的 field_path 语义与 DesignSpec 路径对齐依赖 Discipline（首次落地后如发现漂移，记 LEDGER 教训）。

---

### 自审记录（无人值守两道检查之一）

- 占位符：无 TODO/待定占位（§14 开放问题为显式风险管理，非占位）。
- 自相矛盾检查：§4 映射表与 §2 数据流一致；§8 评分口径与 §5 自检字段一致；无"本代不做 GUI"与"MCP 工具新增"矛盾（MCP 属 pv-cli CLI 面，非桌面 GUI）。
- 范围：与任务书第三节逐条对齐（DesignSpec/编译器/命令面/规划器三实现/自检/基准/产品侧切片/指标命令全覆盖）。
- 歧义：`path` 白名单根的确定规则（cwd + 环境变量覆盖）已唯一化；"9 型式"来自 presets+wizard 实数。
