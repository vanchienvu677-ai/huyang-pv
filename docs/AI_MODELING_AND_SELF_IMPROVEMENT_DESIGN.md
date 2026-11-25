# AI 建模与自改进机制设计（第 1 代，v2 修订版）

> 状态：v2（2026-11-24）。v1 经独立评审子智能体按"哪里会坏/缺什么"核实源码后修订，评审要点与处置见附录 A。
> 范围：轨道 B（AI 建模第一个纵向闭环）与轨道 C（自改进两层机制）；轨道 A 见 `docs/evolution/LEDGER.md`。
> 硬性约束（任务书第四节）：AI 只产出 DesignSpec 不产出几何；数值带来源；L0-L4 无头纯净；本代不做 GUI 大改/识图/真实 LLM 联调/新导出格式。

---

## 1. 目标与非目标

**目标**：自然语言或 CSV 设计数据表 → DesignSpec → 计划-执行器经命令引擎建模 → 反提规格自检 → 差异回灌（≤3 轮），配可生长基准集与基线成绩。

**非目标（本代明确不做）**：识图、真实 LLM 联调、GUI 改动、新导出格式、球罐/料仓的规格化（见 §3.2 限制）、多装配点设备（首版单装配点）、CloseTab 入命令面（用引擎方法解决，见 §4.3）。

## 2. 架构与分层归属

数据流（所有模型写入仍经 `EngineCommand::dispatch`，不绕过 Undo 体系）：

```
[自然语言]（宿主 Agent 走 MCP + JSON Schema + 技能说明）   [CSV 设计数据表]
     └──────────────────┬────────────────────────┘
                        ▼
              DesignSpec（L1，含来源与待澄清）
                        ▼  plan_spec（L4 纯函数：spec → BuildPlan）
              BuildPlan（步骤序列：Dispatch(cmd) | LocateNode{kind,name} | ReadMeta）
                        ▼  run_plan（L4：对 &mut PvEngine 逐步执行，定位查询解析为真实 NodeId）
              PvDocument（新标签页） ──失败──▶ close_tab 整体丢弃，主会话无污染
                        ▼  extract_spec（L1：document → DesignSpec）
              diff_specs（L1，字段路径+容差）
                        ▼ 全空
              自检报告：diff=∅ + DRC + 不变量（净重/重心/容积/节点数，按型式选取）
```

| 组件 | 归属 | 关键理由（含评审修正） |
|---|---|---|
| DesignSpec 类型/校验/反提/差异 | **L1 `pv-model::spec`** | 反提读 PvDocument；全层可消费 |
| BuildPlan 计划生成 + 执行器 | **L4 `pv-engine::spec_builder`** | NodeId 在 dispatch 时才分配（评审 A4），编译期不可知——计划中用 `LocateNode{kind,name}` 查询，执行时解析 |
| 规划器 trait + 模板规划器 + CSV 解析 | **L4 `pv-engine::planner`** | 读 L3 模板库与 L0 标准表，纯函数 |
| BYOK trait | **L4 定义；实现属 L5（本代仅桩）** | 网络只在 L5 |
| 自检 | **L4 `pv-engine::selfcheck`** | 需引擎会话；DRC 走 `DocumentTab::validate_engineering_gates`（lib.rs:968）→ `DocumentValidator::validate` |
| 修正样本/底模存储 | **L3 `pv-storage`** | 持久化 |
| MCP 新工具、path 白名单、ai-bench | **L5 `apps/pv-cli`** | 宿主接口 |
| 基准数据 | `ai-bench/` | 可版本化 |

**不新建 crate**。

## 3. DesignSpec（L1）

### 3.1 结构

```rust
pub struct DesignSpec {
    pub spec_version: u32,                    // =1
    pub identity: EquipmentIdentity,          // 位号/名称/客户/设计规范（design_code 等，可选）
    pub kind: EquipmentKind,
    pub conditions: DesignConditions,         // p_a/p_b、t_a/t_b、腐蚀裕量、介质名+密度、焊缝系数、设计寿命——逐项 Sourced
    pub shell: ShellSpec,                     // Di/直段长/壁厚/材料（Sourced）
    pub heads: Vec<HeadSpec>,                 // ≤2：型式(EHA/平面盖等)/厚度/材料
    pub nozzles: Vec<NozzleSpec>,             // 对齐 BatchNozzleSpec 全字段（含法兰选型）
    pub supports: Option<SupportsSpec>,       // 型式：鞍座/耳座/支腿（附件类）；裙座走 kind=Tower/立式的向导支座
    pub lining: Option<LiningSpec>,           // 直接复用 pv-model 平结构（kind/thickness/spark/vent/extend），无"配方键"（评审 B1）
    pub hx: Option<HxSpec>,                   // 管型/管长/管数/折流板间距等；仅换热器型式
    pub template_ref: Option<String>,
    pub open_questions: Vec<String>,
}
pub struct Sourced<T> { pub value: T, pub provenance: Provenance }
pub enum Provenance { UserGiven, StandardLookup{std_id,table}, TemplateInherited{template_id}, EngineeringDefault{needs_confirm}, Tbd }
```

### 3.2 型式（按可 round-trip 能力收敛，评审 A5）

`EquipmentKind`：`VerticalVessel / HorizontalVessel / Tower / FixedHeatExchanger / UTubeHeatExchanger / AtmosphericStorageTank / SprayTower`（7 种，枚举名对齐向导 `WizardEquipmentType` 的 `FixedHeatExchanger`，评审 A9）。

**明确不支持（本代）**：`SphericalTank`（主构件为 SphereShell，ShellSpec 无球壳表达）、`Silo`（锥斗+罐顶不可表达）。`AtmosphericStorageTank/SprayTower` 只规格化圆筒直段，罐顶/内件不进 spec、自动列入 open_questions。编译器遇未支持型式返回 `SpecError::UnsupportedKind`，不降级。

### 3.3 版本与兼容

同 v1：spec_version 恒 1、只升不降；新增字段 `#[serde(default)]`；JSON 可人工编辑可 diff。

### 3.4 纯校验（L1，含评审 A2 的向导域检查）

`validate_spec -> Vec<SpecIssue>`：Di>0 等静态合法性 + **向导域硬约束**（Di∈[300,12000]、L∈[500,40000]、δ∈[4,150]，超出即 SpecIssue::OutOfRange——杜绝向导静默 clamp 后 diff 永不收敛）+ 管口位号唯一 + hx 一致性 + **TBD 项必须出现在 open_questions**。

## 4. 计划-执行器（L4，替代 v1 的纯命令批编译）

### 4.1 BuildPlan

```rust
pub enum BuildStep {
    Dispatch(EngineCommand),                    // 无 ID 依赖的命令（wizard/meta/lining/batch-nozzles 用定位后的 ID）
    LocateNode { kind: MainComponentKind 判据, name_hint: &str },  // 在当前文档解析 NodeId（按 kind+名称，结构化，不猜数值）
    ReadModifyMeta(Box<dyn Fn(ProjectMeta) -> ProjectMeta>),       // 读-改-写，保住向导已写 design_code 等（评审 A7）
    Seal,                                        // 收尾：标记计划完成
}
pub struct BuildReceipt { step_index: usize, kind: ReceiptKind }   // Dispatched{status_message} / Located{node_id} / MetaMerged
```

`plan_spec(&DesignSpec) -> Result<BuildPlan, SpecError>`（纯函数，可表驱动测试）；`run_plan(&mut PvEngine, BuildPlan) -> Result<Vec<BuildReceipt>, BuildFailure>`（逐步执行；每步 dispatch 前后记录 status_message 与节点数，任何 LocateNode 失败即 `BuildFailure{step, receipts}`——**结构化失败信号，不解析中文字符串**（评审 A1/B2）。

### 4.2 映射表（评审 A5/A6 修正）

| DesignSpec 片段 | BuildStep 序列 |
|---|---|
| kind ∈ {立/卧/塔/两类换热器} | `Dispatch(GenerateFromWizard{spec})`（支座含 include_supports；立式塔裙座由向导前置 AppendMainComponent(Skirt) 生成——裙座是主构件不是附件，评审 A6） |
| AtmosphericStorageTank/SprayTower | `Dispatch(NewEmptyDocument)` + 逐段 `Dispatch(AppendMainComponent(Cylinder→封头))`（不经向导，无 clamp 风险） |
| nozzles | `LocateNode{Cylinder, 主壳体}`（换热器取最大 Di 圆筒，容器取唯一/首个圆筒——与 extract_spec 同一约定）→ `Dispatch(BatchAttachNozzles{parent_main_id, nozzles})` |
| supports（鞍座/耳座/支腿附件类） | `LocateNode` → `Dispatch(AttachToMain{...})` |
| identity + conditions | `ReadModifyMeta`（只覆盖 spec 中带值的字段） |
| lining | `Dispatch(UpdateLining{LiningSpec})` |
| hx | 向导级参数（管长/管数入 wizard spec 已有字段；其余下一代） |

### 4.3 失败处置（评审 A3 修正）

构建发生在**新标签页**：`run_plan` 开始记录起始标签数；失败或自检不收口时调用 `engine.close_tab`（引擎既有方法，lib.rs:1844）整体丢弃——**不再声称"Undo 可回退"**（向导 arm 不 push_undo，栈深 64 也不保证完整）。主会话既有标签页不受影响。

## 5. 反提与自检

- `extract_spec(&PvDocument) -> DesignSpec`（L1，**型式感知**）：主壳体=最大 (Di,长度) 圆筒（换热器）/唯一圆筒（容器），封头取壳体两端，管口/支座附件从对应字段，meta 直取；provenance=TemplateInherited{document}。球罐/料仓文档返回 `SpecError::UnsupportedKind`。
- `diff_specs`（L1）：字段路径级、长度 0.1mm/压力 0.001MPa 容差；`ignore_paths` 参数（如罐顶等已知不规格化字段）。
- `run_selfcheck(&mut PvEngine, &DesignSpec) -> SelfcheckReport`（L4）：①extract+diff；②`validate_engineering_gates`（DRC）；③不变量（**按型式**：容器→dry_weight_kg/total_internal_vol_m3/node_count；换热器→加 instance_count（仅 TubeBundle 计数，评审 A8））。④不齐→`Planner::refine` 回灌 ≤3 轮。

## 6. 规划器（trait，三种实现）

```rust
pub trait Planner {
    fn plan(&self, input: PlannerInput) -> Result<DesignSpec, PlannerError>;
    fn refine(&self, draft: DesignSpec, report: &SelfcheckReport) -> Result<DesignSpec, PlannerError>;
}
```

1. **外部智能体规划器（主路径）**：宿主 Agent 消费 `export_designspec_schema` + 《建模技能说明》（§9）产出 spec JSON → MCP `build_from_spec`。基线成绩由本会话手写 spec JSON 产生（ai-bench/baseline/，可复现）。
2. **模板规划器（确定性，零 LLM）**：同义词词典（中文工程口语→kind/材料/DN 正则）+ 设备模板 + 底模检索（型式+Di 接近度）。**底模库自播种**：template_store 首次初始化时从 pv-model presets 的 9 台设备提取规格化摘要入库（解决空库问题，评审 B4）——检索继承 provenance=TemplateInherited。
3. **BYOK（本代仅接口）**：trait + 假 key 桩单测；真实 HTTP 实现留 L5 下一代。

**CSV 设计数据表协议（v2 显式定义，评审 B3）**：单文件两区——`#` 注释与 `键=值` 头部区（型式/位号/Di/直段长/壁厚/压力/温度/材料/支座/介质…）+ 管口表区（沿用既有 13 列协议 pv-engine lib.rs:242-246）。表驱动测试覆盖中英文键别名。

## 7. 命令面补全

1. **exhaustive 注册表测试**：无通配 match 全部变体→registry id；断言无重复无多余；新增变体不入册→编译失败。变体数以该测试为准（评审 A9：文本计数 66/68 有出入）。
2. 补齐漏报变体的 registry 条目（中文 title/category/description）。
3. **MCP 新工具**：`build_from_spec{spec_json}`、`extract_spec{}`、`selfcheck{spec_json}`、`export_designspec_schema{}`、`plan_from_template{nl|csv}`、`record_correction{field_path,suggested,confirmed}`、`save_template{name}`、`list_templates{}`；`inspect_tree` 输出**增加节点 ID 清单**（id/name/kind，评审 A4：宿主 Agent 构造 AttachToMain 需要）。
4. **path 白名单（覆盖 `execute` 旁路）**：白名单根=进程 cwd（`PVSTUDIO_WORKSPACE` 可覆盖）；MCP 层拦截所有出口——export_step/export_dxf/export_fabrication_dxf/screenshot 的 path 参数，**以及 `execute` 工具 JSON 中递归出现的 path/output_dir/output_md_path 写类键**（只读键 sw6_json_path 放行但须存在）。规范化路径后 must start_with 根；拒绝 `..` 逃逸与符号链接逃逸（canonicalize 后复核）。测试：界内通过、`../` 拒、外部绝对拒、symlink 逃逸拒、execute 内嵌 path 拒。

## 8. 基准集 ai-bench/

- `ai-bench/cases/*.json` ≥12 条（合成数据）：7 种型式各 ≥1（7 条）+ CSV 输入 ≥2 + TBD 诱导（期望 open_questions 非空）≥2 + 边界变体（卧式大 DN/立式含人孔）≥2 = 13 条。
- 期望字段=字段路径→值（extract_spec 可取的路径）；不变量按型式（§5），**不含容器的 instance_count**（A8）。
- 评分器 `pv-cli ai-bench run [--planner template | --spec-file S]`：规划→validate→run_plan→selfcheck；输出字段级准确率、不变量通过率、逐例明细 JSON（写 ai-bench/last_run.json）。同输入同输出。
- 防作弊：期望值与输入同文件评审入库；评分器对 `--spec-file`（外部智能家手写产物）与 `--planner template` 两通道独立复跑交叉验证。

## 9. 《建模技能说明》（docs/AI_MODELING_SKILL.md）

宿主 Agent 规格书：取 Schema 方法、字段语义与单位、**来源标注五档规则**（缺依据写 Tbd+open_questions，严禁猜值）、工作流（plan→build→selfcheck→refine≤3）、错误码语义、inspect_tree 节点 ID 用法。

## 10. 自改进（轨道 C）

开发侧：LEDGER/PLAYBOOK（已建）+ `xtask metrics`（四件套逐项、测试总数、csv_escape 定义数、注册表覆盖率（enum 变体 vs registry 条数，源扫描）、golden 用例数、ai-bench 用例数与 last_run 成绩；采集不到标 `"manual"`）。

产品侧最小切片：
- 修正样本：L3 `correction_store.rs` 追加写 `corrections.jsonl`（field_path/suggested/confirmed/timestamp，仅本地）；MCP `record_correction`；`pv-cli ai-bench promote --correction <id>` 生成 `ai-bench/pending/` 草稿（人工审定后移入 cases，防污染）。
- 参考底模：L3 `template_store.rs`：`save_template`（当前文档→参数化模板：extract_spec 摘要+可参数化字段清单）、`list_templates`（型式+Di 接近度排序）、首次初始化自 presets 播种（§6.2）。

## 11. 错误处理

| 层 | 错误 | 行为 |
|---|---|---|
| L1 | SpecIssue（含向导域越界） | run_plan 前拦截，全量返回 |
| L4 计划 | SpecError::UnsupportedKind/MissingField | 拒绝；不降级不猜 |
| L4 执行 | BuildFailure{step, receipts} | 停止；close_tab 丢弃半成品标签页 |
| L4 自检 | diff/DRC/不变量不齐 | 结构化报告回灌 ≤3 轮；仍不齐带 open_questions 结束 |
| L5 MCP | path 越界/JSON 失败 | 错误码+中文说明；`execute` 内嵌 path 同拦 |

## 12. 测试策略

TDD 全覆盖：exhaustive 注册表、plan_spec 表驱动（7 型式×合法/越界/缺字段）、run_plan 成败两路（失败路径断言标签页被清理）、extract/diff round-trip（7 型式 diff=∅）、CSV 协议表驱动、白名单 5 例、模板库播种与检索、Sourced round-trip、旧版本 spec 兼容、BYOK 桩、ai-bench 评分器自测 1 例。

## 13. 备选与取舍（增量）

| 决策点 | 选 A | 弃 B | 理由 |
|---|---|---|---|
| 编译形态 | BuildPlan+run_plan（定位查询） | 纯 Vec<EngineCommand> | NodeId 运行期才分配（A4）；查询步骤可测试 |
| 失败信号 | BuildReceipt 结构化 | 解析 status_message 中文字符串 | 脆弱；评审 A1 |
| 失败回退 | close_tab 丢弃新标签页 | 依赖 Undo | 向导 arm 不 push_undo（A3） |
| 球罐/料仓 | 本代不入 spec 型式 | 强行 ShellSpec 表达 | round-trip 必挂（A5）；留给 v2 扩 ShellKind |
| meta 写入 | ReadModifyMeta 合并 | 整体 UpdateProjectMeta | 保住向导 design_code 等（A7） |
| 底模冷启动 | presets 自播种 | 空库 | 检索路径本代即有意义（B4） |

## 14. 风险与开放问题

1. 换热器 extract 的"最大圆筒"启发式在极端管箱大于主壳体场景会取错——基准不含此类，open_questions 提示约束。
2. refine 轮内模板规划器的修正能力有限（确定性规则），首轮成绩预期不高——这正是基线的意义。
3. 修正样本 field_path 与 DesignSpec 路径的对齐靠纪律，漂移则记 LEDGER 教训。
4. `execute` 白名单拦截靠 JSON 键扫描，新增带 path 的命令变体需同步清单——用 exhaustive 测试附带给 registry 的 path 字段标记来防漏（实现时若代价高，降级为清单注释+评审，如实记录）。

---

## 附录 A：v1 独立评审处置对照

| 评审项 | 处置 |
|---|---|
| A1 dispatch 无失败信号 | §4.1 BuildReceipt 结构化 receipts；§11 |
| A2 向导静默 clamp | §3.4 向导域硬校验（越界=SpecIssue） |
| A3 向导不 push_undo/栈限 64 | §4.3 改 close_tab 丢弃标签页，撤回 Undo 声明 |
| A4 parent_main_id 编译期不可知 | §4.1 LocateNode 查询；§7.3 inspect_tree 补节点 ID |
| A5 换热器/球罐/料仓 extract 取错或无圆筒 | §3.2 收敛到 7 型式+球罐料仓显式不支持；§5 型式感知 extract |
| A6 裙座非附件 | §4.2 裙座走向导主构件路径 |
| A7 UpdateProjectMeta 覆盖 | §4.2 ReadModifyMeta；§3.1 identity 补 design_code/company/寿命/密度 |
| A8 instance_count 仅管束 | §5/§8 不变量按型式 |
| A9 变体计数/枚举名 | §7.1 以 exhaustive 测试为准；FixedHeatExchanger 更名 |
| B1 无 lining 配方键 | §3.1 直接复用 LiningSpec 平结构 |
| B2 缺执行反馈通道 | 同 A1 |
| B3 CSV 协议无对齐对象 | §6 显式定义两区协议 |
| B4 模板库空转 | §6.2 presets 自播种 |

### 自审记录（v2）

占位符无；与 v1 冲突处均已撤回声明（Undo/纯编译/9 型式）；范围与任务书第三节对齐；歧义点（换热器壳体定位约定、CSV 协议、白名单键清单）已唯一化并记录取舍。
---

## 15. 下一代演进：多源工程文件摄入（EvidenceBundle）与问题沉淀飞轮

为支持真实化工提资中的多文件协同建模并持续提升软件准确率，后续迭代按以下两项机制扩展：

### 15.1 四梯队多源文件读取与统一证据层

在 L3/L4 无头层引入 `EvidenceBundle` 中间层，所有输入文件先抽取为带出处（文件名、Sheet/页码/行号）与置信度的字段候选，经冲突仲裁后合成 `DesignSpec`：

1. **结构化工程文件（纯 Rust 确定性解析，优先落地）**：Excel 多 Sheet 条件表（`.xlsx`）、既有工程文件参考改型（`.pvdoc`/`.ghpv` → `extract_spec`）、强度计算书互导文件（SW6 JSON / PV Elite XML）以及企业 `PricingProfile` 偏好配置。
2. **半结构化文档与 2D 矢量图纸**：Word 工艺条件书（`.docx`，复用 `zip` 零重依赖抽取段落与表格）、既有 2D 图纸（`.dxf` 直接解析 `TEXT`/`MTEXT`/表格线框提取设计特性表与管口表）、矢量 PDF 数据表。
3. **三维与配管上下文**：外部参考模型（`.stl`/`.obj`/`.step`）与 PDMS/E3D `.mac` 接口坐标，用于反推接管方位标高并在 `selfcheck` 中做外部空间干涉避让。
4. **扫描件与草图（严格限于 L5 / 外部多模态 Agent）**：识别字段强制标 `EngineeringDefault{needs_confirm: true}`，模糊项入 `open_questions`，必须经 `validate_spec` + `selfcheck` 复核。

跨文件数值冲突（如条件书与计算书设计压力不一致）严禁静默覆盖，必须保留双方出处并写入 `open_questions` 交由工程师确认。

### 15.2 四步问题沉淀飞轮（防止靠堆提示词掩盖软件缺陷）

1. **无感捕获**：工程师修改 AI 生成的参数时自动调用 `record_correction` 写入本地 `corrections.jsonl`；构建失败、3 轮未收敛或触发硬碰撞时记录脱敏轨迹至本地 `ai_failures.jsonl`（输入类型、错误码、`diffs`、`clash_alerts`）。
2. **根因分流**：定期按 4 类归因处置——口语映射错误归词典/提示词；默认值不贴合归 `save_template` 厂内底模；3D 布局干涉归 `pv-kernel` 默认避让策略；缺失型式或字段归 `docs/TASK_BOARD.md` 排期改代码。**同一偏差反复出现 ≥3 次时，必须下沉为确定性代码而非继续加长提示词**。
3. **转正回归**：通过 `pv-cli ai-bench promote --correction <id>` 将高频修正与典型故障转为 `ai-bench/pending_<id>.json`，审定脱敏后并入 `ai-bench/cases/`，每次迭代用 `pv-cli ai-bench run` 量化追踪字段准确率、首轮收敛率与零干涉率。
4. **成熟底模沉淀**：经审核交付的设备通过 `save_template` 沉淀进本地 `template_store`，让后续建模自动继承厂内常用材料、法兰标准与管口布局。
