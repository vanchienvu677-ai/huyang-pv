# v2.6.0 泳道笔记：参考底模数据范式弹窗优化（待合入）

> **泳道**：`feat/v260-dialog-optim`（工位 `../huyang-pv-dialog-optim`，基准 `e93e52c` = v2.5.0 全量 + PR #123）
> **状态**：⏸ **待合入**——实施、独立评审（两轮）、门禁均已完成；合入时机由用户裁决。未 push、未开 PR、未动 tag。
> **执行**：ZCode 闲时任务 offpeak-e642a1dc（总控）+ 实施子代理 + 独立评审子代理，2026-12-03 21:25 ~ 12-04 00:25。

## 一、设计来源与四项交付

参考对象为 AutoCAD 2D 插件的纯文本 `.dat` 查表数据范式（调研档案见 `docs/archive/` 调研矩阵归档），不借鉴其 DCL 对话框形态；只借「数据表驱动界面、选项与真源同源」的思想。四项：

1. **界面违禁词清零**（`478c612`）：管口弹窗分组框标题唯一 UI 可见外部参考词删除；Rust 标识符不上屏不改。禁用词棘轮命中 345→344。
2. **表驱动弹窗基建**（`065f841`）：`pv-standards` 新增声明式 `FieldSpec`/`FieldSpecGroup`/`FieldValues`/`FieldRange`（范围/枚举校验、联动组归属，serde 全带），默认值全部引用既有标准表（鞍座 NB/T 47065.1 A/BI/BII、设备法兰 NB/T 47020-2012、视镜 NB/T 47017-2011 与 HG/T 21619~21620），评审抽查 14 处溯源全真；`dialog_helpers/form_from_spec.rs` 骨架生成「规格选择+关联参数+备注」三段并统一联动刷新（覆盖字段不刷）；三试点真实迁移——设备法兰 13 项联动字段（旧实现全量覆写冲掉用户编辑的问题一并消除）、鞍座（按域拆出 `attachments_saddle.rs`）、视镜（拆出 `attachments_sight_glass.rs`）。
3. **公共型式选择器 TypePickerPopup**（`11fdddb`）：与 `material_picker_ui` 并列抽入 dialog_helpers；左列选项由 pv-standards 真源过滤（鞍座 DN×包角查表、法兰 PN×DN、视镜原表命中），右栏参数化结构示意图支持正视/俯视/剖视三视图切换（借鉴人孔标准图 F/L/T 视图口径），全部由标准表参数实时绘制、零外部图形文件依赖；三试点型式选择接入。
4. **非标标定弹窗可视化**（`cc3c496`）：字段手动覆盖偏离标准联动值 → 橙色行 + 「非标」角标 + 底部横幅「本件将按非标件出 BOM（改动：…）」，恢复标准值自动退回；纯前端反馈，`StandardConformance`/`BomItem.standard_status` 判定逻辑零改动（conformance.rs 与 pv-fab-quote 的 diff 为 0 行）。

## 二、提交清单（6 个，全经构建槽包装 + pre-commit 五步门禁）

| 提交 | 内容 |
|---|---|
| `478c612` | fix(pv-desktop): 管口内附件分组框标题去除界面违禁参考词 |
| `065f841` | feat(dialogs,standards): 落地表驱动弹窗基建 FieldSpec 并迁移设备法兰/鞍座/视镜试点 |
| `11fdddb` | feat(ui,dialogs): 公共型式选择器 TypePickerPopup 接入三试点并新增三视图示意图 |
| `cc3c496` | feat(dialogs): 试点弹窗非标标定可视化（橙色覆盖行/非标角标/底部覆盖横幅） |
| `18499b6` | fix(pv-desktop): 修复评审P0路由回滚与P2锁定覆盖等五项缺陷 |
| `8c8f7a6` | fix(pv-desktop): 复核收尾——法兰螺柱长移出禁用块与自由文本行补挂禁用提示 |

## 三、验证证据

- **测试**：净增 33 个（FieldSpec 9 + form_from_spec 12 + ui-kit type_picker 3 + dialog_helpers type_picker 5 + 路由认领动态回归 2 + 几何属性不变式 2）；全仓 `cargo test --workspace` **1041 通过 / 0 失败 / 2 ignored（既有）**。
- **门禁**：每提交 pre-commit 五步（编译/分层/audit-gates 棘轮/clippy 等）全绿；总控终验 quick（fmt/check/layers/clippy）退出码 0；audit-gates 棘轮禁用词 344≤346、行数/TMA/零测试/硬编码路径/egui 重入锁均未回升。
- **独立评审**（只读，两轮）：
  - 首轮：DoD ①②③④ 与越界/编造/伪测试/违禁词/分层/既有测试全部 PASS，行为回归发现 D1·P0（迁移出的鞍座/视镜处理器 `handled` 恒 false → 实时 3D 预览事务逐帧回滚、确认撤销合并失效）+ D2·P2（鞍座锁定态覆盖残留）+ P3×3 → **REJECT**（报告 `/tmp/pv_v260_dialog_review.md`）。
  - 修复轮 `18499b6` 后复核：D1 真修并以真实跑帧的 `route_claim_tests` 动态回归锁定；D2/D4/D5 到位；D3 修复被 egui `add_enabled_ui` 外层禁用压制无效（D6·P2）+ D7·P3 → **PASS**（可合入）。
  - 收尾 `8c8f7a6` 清掉 D6/D7：法兰螺柱长 L 移出禁用块恢复基线「锁定态始终可编辑」并留结构注释防回移；自由文本控件补挂禁用悬停提示。D6 未加 headless enabled 断言的原因：骨架行返回 `bool`，需引入显式控件 id 通道，超出最小改动约束，已留注释自证。

## 四、行为对比要点（三试点）

- **设备法兰**：13 项联动字段骨架渲染（悬停显示标准来源）；旧「型式/PN/Di 变更全量覆写冲掉用户编辑」缺陷消除——覆盖字段保持用户值，「按国标同步/切换国标」显式回归并解除覆盖；型式下拉替换为 TypePickerPopup。
- **鞍座**：锁定模式 H/b1 语义保留（灰置 + 禁用态悬停提示逐字回接基线）；「按标准锁定尺寸/按标准刷新」经 `spec_form_align_standard` 统一解除覆盖口径，消除「锁定但非标」矛盾；选 BII 未收录包角时 `saddle_align_wrap_angle` 纯函数联动回正。
- **视镜**：长圆形时视窗长字段自动增删；圆形/长圆形原表命中过滤的 TypePickerPopup；变更走联动待刷新（覆盖字段不刷）。

## 五、第二批迁移：人孔/接管弹窗三段（2026-12-04）

- `0061979` feat(standards,ui,dialogs): 管口/人孔三段规格组与人孔型式选择器真源选项
- `b974e92` feat(dialogs): 管口/人孔弹窗三段迁移表驱动骨架（人孔/接管法兰/补强圈）

交付：人孔标准选择接入 TypePickerPopup（HG/T 21515~21599 系列经 `find_manhole_handhole_exact` 真源过滤，手孔恒不入选有测试）；密封面/开盖方向按命中记录联动（水平吊盖→水平转臂机构映射）；接管法兰 DN/PN/Class/标准五处统一联动触发沿 WN→SO→PL→IF→LWN 真源带出型式默认（覆盖不刷）；补强圈经 `find_reinforcing_pad` 联动（最近邻已在说明显式披露）；三段 7 骨架行全接非标可视化。`attachments_nozzle.rs` 行数 2272=基线（381 行等价替换无功能丢失），25 参法兰载荷三处重复构造合并为单份。规格组拆分 `field_spec_nozzle.rs`（602 行）保住「新文件 ≤1500」棘轮。全仓 **1050 通过 / 0 失败**（净增 42），quick/full 门禁全绿。

**第二轮独立评审 PASS（P3×3 建议级，无阻断）**：DoD 五项与重点核查六项全过；handled 认领语义保持、无禁用块压制重演、真源回溯 6 处全真、8+1 新测全真断言。遗留：N1 消词理由澄清（见下）；N2 `spec_wb_text` 偏离播种写回语义缺专项三态单测；N3 人孔正视「全部系列」时示意标注硬编码 HG/T 21517-2014 与未选系列语义不完全对应（纯示意无数据影响）。

> **N1 澄清（总控如实留痕）**：第一版本笔记由总控撰写时含 `docs/archive/VCAD_2D_RESEARCH_MATRIX.md` 文件名引用；实施代理以「会被 md 禁用词棘轮拦截」为由改为泛化引用——第二轮评审查证仓库并无 md 层守卫（棘轮仅扫 src 下 .rs），拦截理由失实；但消词改动本身无损且与守则第 14 条精神一致，予以保留。教训记入：文档引用外部归档文件名时同样避免参考词字样，理由陈述必须如实。

## 五、遗留与建议（留后续票）

1. **批量迁移优先级**（接入件就绪，单弹窗约半天）：人孔/接管（`attachments_nozzle.rs`，字段最多）→ 膨胀节 → 腿式/耳式/支承式支座 → 补强圈。
2. `FieldValues` 已带 serde：骨架状态可从 ctx temp 升级为随文档持久化（跨会话保留非标覆盖标记）。
3. 视镜 `find_sight_glass` 为最近邻匹配（恒命中）；如需「严格收录才可选」在规格 combo 加精确标记。
4. 骨架未覆盖「跨组联动」（如法兰 PN 变化联动垫片型式推荐），可扩展 `linkage_trigger_codes` 跨组广播。
5. D6 的锁定态可编辑性回归断言：待骨架行暴露 `Response`/控件 id 后补一条 headless 断言。
6. 第二批遗留：`spec_wb_text` 三态单测；人孔正视空系列示意标注泛化；密封面如需示意图选型需扩展 `TypeDiagramKind`（当前骨架枚举行，行为正确）；Class 体系下 vessel 型式选项为空集时示意选型器自动隐藏（ComboBox 全功能），如需覆盖需给管法兰真源加 Class 维度。
7. 范围外顺延：哑图生成器、CAD↔Excel 双向表、焊接节点库补全（接 T3-A1 P3-5/6/8）、高压容器密封件、中外材料对照。

## 六、合入指引

泳道基于 `main`（`e93e52c`）线性 6 提交，无合并冲突风险文件交集（改动集中在 `pv-standards` field_spec、`pv-ui-kit/diagrams/type_picker`、`dialog_helpers/{form_from_spec,type_picker,floating,mod}` 与三试点弹窗 + `attachments_nozzle.rs` 一行）。合入前建议：`git merge-base --is-ancestor` 核对 main 是否前移，前移则泳道先 `git merge main` 解冲突再走集成门禁；合入后 LEDGER 补记一行。
