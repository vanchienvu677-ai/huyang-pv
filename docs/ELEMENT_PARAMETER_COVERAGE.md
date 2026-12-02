# 元件参数覆盖总账（P0 参数缺口矩阵）

> 泳道：E0 往返门禁 + P0 参数缺口总账（v2.4.0 票 1 · G 泳道）
> 核实方式：全仓 grep 消费点（`crates/pv-kernel` = 3D 建模、`crates/pv-export` = 2D 出图/STEP、
> `crates/pv-fab-quote` = BOM/报价、`crates/pv-calc` = 强度计算书、`apps/pv-desktop` = 桌面端弹窗/属性栏、
> `crates/pv-storage` = GHPV 导入导出、`crates/pv-engine` = 命令与侧表读写）。
> 图例：`✓` 有读取点（消费）；`✗` 无读取点（写入侧有、消费侧无）；`△` 部分消费（仅部分字段或由 kind 几何重算）。

## 1. 总览：写入侧有、消费侧无的参数清单（重点缺口）

| # | 参数块（持久化位置） | 写入入口 | 建模 3D (`pv-kernel`) | 出图 (`pv-export`) | BOM/报价 (`pv-fab-quote`) | 计算 (`pv-calc`) | 结论 |
|---|---|---|---|---|---|---|---|
| G1 | `MainPartExtraMeta` 锥壳部分：`cone_kind` / `cone_r1_mm` / `cone_r2_mm` / `cone_h1_mm` / `cone_h2_mm`（`__main_extra.{id}`） | 锥壳弹窗提交 `main_parts_flange_cone.rs:275-285` | ✗（3D 锥壳只按 d1/d2/δn/L 直锥建模，无折边过渡段几何） | ✗ | ✗ | ✗ | **全消费侧无**：折边型式/半径/直边高仅存于侧表，3D、出图、BOM、计算均不读；且二次编辑恢复臂 `>0` 跳过 `0` 值（见 `roundtrip_cone_fold_height_zero_preserved`） |
| G2 | `MainPartExtraMeta` 法兰部分：`flange_type_label` / `flange_bcd_mm` / `flange_bolt_spec` / `flange_standard`（`__main_extra.{id}`） | 设备法兰弹窗提交 `main_parts_flange_cone.rs:833-842` | ✗（3D 法兰螺栓孔圈由 kind 的 bolt_count/Di/Do 推算） | ✗（基础图锚栓按 kind 字段） | ✗ | ✗ | **全消费侧无**：法兰型式/BCD/螺柱规格仅桌面侧表；二次编辑反推（`infer_vessel_flange_type`）不读侧表，非标尺寸或 PN0.4 等无表项时型式被改写（见 `roundtrip_equipment_flange_type_restored_from_meta`） |
| G3 | `MainPartExtraMeta` 封头/筒体部分：`head_type`(EHA/EHB) / `forming_method` / `thinning_pct` / `shell_kind`（`__main_extra.{id}`） | 封头/筒体弹窗提交 `main_parts.rs:879-887, 1241-1247` | ✗ | ✗ | ✗（BOM 用 kind 几何重算） | ✗ | **全消费侧无**：成形方法、减薄率、筒体制造分类不进任何计算书/下料表 |
| G4 | 吊耳校核输入 5 字段：吊索角 θ / 设备 DN / 封头厚度 δ / 销轴直径 d₁ / 封头型式（弹窗态，无持久化） | 吊耳弹窗（`attachments_process.rs` LiftingLug 段，仅参与即时校核提示） | ✗（kind 无这些字段） | ✗ | ✗ | ✗ | **未持久化**：提交时全部丢弃，二次编辑固定回填 `0/0/16/0/0`（`constructors_from_model.rs:129-133`，见 `roundtrip_att_lifting_lug`） |
| G5 | 垫片 pending `radial_expand_mm`（弹窗态） | 垫片弹窗「径向扩大」（`dialog_helpers/skirt_and_parts.rs`） | —（仅点击按钮时折叠进 inner/outer） | — | — | — | **pending 值提交即弃**：ConfirmClose 不折叠、不持久化，反建固定 `0`（`constructors_from_model.rs:846`，见 `roundtrip_gasket_pending_radial_expand_folds_on_submit`） |
| G6 | `PlatformDetailSpec` 平台细部（`__plat.{id}`）：共 20 字段（见 `crates/pv-model/src/specs.rs:370-430`） | 平台弹窗提交 `SetPlatformDetailSpec`（`dialog_helpers/supports_and_access.rs`） | △ 仅读卧式包络 5 字段（`horiz_*`）、塔顶环台 2 字段（`is_top_platform`/`top_inner_radius_mm`）与 `bracket_angles`（`pv-kernel/src/attachments/mod.rs:738-757, 868-870, 932-937`）；其余 12 字段（`platform_kind`/`insulation_thickness_mm`/`thermal_block_mm`/`deck_type`/`load_kn_m2`/`layout_scale`/`preweld_scale`/`pad_material`/`beam_material`/`bracket_step_deg`/`ladder_bracket_deg`/`channel_open_dirs`）✗ | ✗ | ✗（托架/铺板/梁材料不进 BOM） | ✗（`pv-calc/src/ladder_platform.rs` 不读平台细部载荷） | **部分消费**：3D 只消费 8 个定位/托架角度字段；其余 12 个载荷/材料/绝热/标注比例字段在建模、出图、BOM、计算四侧全无读取 |
| G7 | `LadderDetailSpec` 梯子细部（`__ladder.{id}`）：共 10 字段（`crates/pv-model/src/specs.rs:1143-1174`） | 梯子弹窗提交 `SetLadderDetailSpec` | △ 3D 读 9 字段：`is_horizontal_vessel`/`horiz_z_mm`/`horiz_y_mm`/`horiz_dir`/`start_shell_radius_mm`/`end_shell_radius_mm`/`end_angle_deg`/`has_custom_end_angle`/`ccw_spiral`（`pv-kernel/src/attachments/mod.rs:1075-1185`）；`slope_or_span_hint` ✗ | ✗（2D 梯子投影不读细部，按 kind 直梯/盘梯参数） | ✗ | ✗（`pv-calc/src/ladder_platform.rs` 不读） | **部分消费**：`slope_or_span_hint` 全消费侧无；2D/BOM/计算侧均不读细部 |
| G8 | `AttachmentExtraSpec`（`__att_extra.{id}`）：共 14 字段（`crates/pv-model/src/specs.rs:1194-1237`） | 工艺内件/外盘管/托架相关弹窗（`SetAttachmentExtraSpec`） | △ 3D 读取了 13 字段（`pv-kernel/src/attachments/process_ext.rs:50-802` 消费 `channel_width_mm`/`sub_mode`/`secondary_od_mm`/`secondary_radius_mm`/`pitch_mm`/`slope_deg`/`bracket_height_mm`/`bracket_y_mm`/`coil_radius_mm`/`coil_half_pipe`/`coil_inlet_angle_deg`/`coil_outlet_angle_deg`/`coil_inside`）；仅 `count_hint` ✗ | ✗ | ✗ | ✗ | **下游三侧缺失**：`count_hint` 全仓消费侧无；2D 出图、BOM/报价与强度计算均不读 `AttachmentExtraSpec` |
| G9 | 人孔瞬态 H1（`NozzleFlangeSpec.manhole_h1_mm`） | 人孔弹窗页签 3 | ✓ | ✓（`pv-export/src/dxf/details.rs`） | ✓ | ✗ | kind 已持久化且有消费；**原缺口在弹窗瞬态回填**——反建不携带、编辑确认曾用 `250.0` 默认值覆盖持久值（已由本泳道在 `attachments_nozzle.rs` 修复：打开编辑时按持久值回填，关闭时清理临时态防止多个人孔串值） |
| G10 | 构件级设计条件覆写 `ComponentDesignCondition`（`__dcond.{id}`） | 筒体/封头弹窗 + `SetNodeCladAndDesignCond` | —（几何不依赖设计条件） | ✗（标题栏/图面用项目总参数） | ✗ | ✗（计算书走项目总参数，不读构件级设计条件覆写） | **计算侧缺失**：`get_design_cond` 仅在 GHPV 导入导出（`pv-storage/src/ghpv/export_nodes.rs:138`）与桌面端读取，`pv-calc` 全仓 0 读取；同接口捆绑的 `CladSpec`（复层）在 3D/出图/BOM 已有消费 |

## 2. 元件 × 字段 × 消费方矩阵（kind 主字段）

> kind 主字段（`MainComponentKind` / `AttachmentKind`）普遍由 `pv-kernel` 3D、`pv-export` 出图、
> `pv-fab-quote` BOM 按几何重算消费，下表列出全部 13 主构件与 27 附属件的消费全景及已知缺口。

### 2.1 主构件（13 类）

| 元件 | 关键字段 | 建模 3D (`pv-kernel`) | 出图 (`pv-export`) | BOM/报价 (`pv-fab-quote`) | 计算 (`pv-calc`) | 备注 |
|---|---|---|---|---|---|---|
| 圆筒体 Cylinder | `inner_diameter_mm` / `thickness_mm` / `length_mm` | ✓ | ✓ | ✓ | ✓ | `shell_kind` 侧表见 G3 |
| 椭圆封头 EllipticalHead | `inner_diameter_mm` / `thickness_mm` / `blank_thickness_mm` / `min_formed_thickness_mm` / `straight_flange_mm` / `flipped` / `standard` | ✓ | ✓ | ✓ | ✓ | `head_type`/`forming_method`/`thinning_pct` 侧表见 G3 |
| 锥壳 Cone | `d1_mm` / `d2_mm` / `thickness_mm` / `length_mm` | ✓ | ✓ | ✓ | ✓ | 折边 `r1/r2/h1/h2` 与 `cone_kind` 见 G1 |
| 设备法兰 EquipmentFlange | `inner_diameter_mm` / `outer_diameter_mm` / `height_mm` / `bolt_count` / `facing` / `pn_mpa` / `flipped` | ✓ | ✓ | ✓ | ✗ | 型式/BCD/螺柱见 G2 |
| 垫片 Gasket | `inner_diameter_mm` / `outer_diameter_mm` / `thickness_mm` | ✓ | ✓ | ✓ | ✗ | `radial_expand_mm` 见 G5 |
| 固定管板 Tubesheet | `outer_diameter_mm` / `thickness_mm` / `tube_od_mm` / `tube_pitch_mm` / `hole_count` | ✓ | ✓ | ✓ | ✓（GB/T 151 校核） | — |
| 球壳 SphereShell | `inner_diameter_mm` / `thickness_mm` / `petal_bands` | ✓ | ✓ | ✓ | ✓（GB/T 12337） | — |
| 平盖 FlatCover | `outer_diameter_mm` / `thickness_mm` | ✓ | ✓ | ✓ | ✓（GB/T 150 平盖） | — |
| 裙座 Skirt | `top/bottom_diameter_mm` / `thickness_mm` / `height_mm` / `overlap_bottom_head` / 基础环 / 地脚螺栓 / `chair_spec` | ✓ | ✓（基础图，不含 `chair_spec`） | ✓ | ✓（NB/T 47041 风载） | `chair_spec` 细部见 §3 |
| 储罐底板 TankBottom | `diameter_mm` / `plate_thickness_mm` / `annular_ring_thickness_mm` / `slope_ratio` | ✓ | ✓ | ✓ | ✓（GB/T 50341） | — |
| 储罐顶盖 TankRoof | `diameter_mm` / `thickness_mm` / `roof_kind` / `rise_height_mm` | ✓ | ✓ | ✓ | ✓ | — |
| 球形/碟形/球冠封头 SphericalDishedHead | `head_kind` / `inner_diameter_mm` / `thickness_mm` / `crown_radius_mm` / `knuckle_radius_mm` / `straight_flange_mm` / `flipped` / `standard` | ✓ | ✓ | ✓ | ✓ | — |
| 膨胀节 ExpansionJoint | `inner_diameter_mm` / `thickness_mm` / `length_mm` / `wave_count` / `wave_height_mm` / `wave_pitch_mm` / `ply_count` / `standard` | ✓ | ✓ | ✓ | ✓ | — |

### 2.2 附属件（27 类）

| 元件 | 关键字段 / 有缺口字段 | 建模 3D (`pv-kernel`) | 出图 (`pv-export`) | BOM/报价 (`pv-fab-quote`) | 计算 (`pv-calc`) | 备注 |
|---|---|---|---|---|---|---|
| 接管/人孔 Nozzle | 全字段（`manhole_h1_mm` 弹窗回填已修复） | ✓ | ✓ | ✓ | ✓（开孔削弱） | `flange_spec` 其余字段 3D/2D/BOM 均有消费 |
| 鞍座 Saddle | 全字段 + `SaddleDetailSpec` | ✓ | ✓ | ✓ | △（校核走项目参数） | `SaddleDetailSpec` 在 3D/2D/BOM 均已消费，为细部规格范例 |
| 耳座 SupportLug | `axial_offset_mm` / `count` / `start_angle_deg` / `slotted_hole` | ✓ | ✓ | ✓ | ✗ | — |
| 换热管束 TubeBundle | `pass_partition_lanes`（U 形管强制 1，提交侧清洗）等 17 字段 | ✓ | ✓ | ✓ | ✓（GB/T 151） | `tube_wall_thickness_mm<=0` 时按 GB/T 151 自动推导（提交落定值） |
| 球罐支柱 SphereColumns | `count` / `column_od_mm` / `drop_height_mm` | ✓ | ✓ | ✓ | ✗ | — |
| 加强圈 StiffeningRing | `axial_offset_mm` / `height_mm` / `thickness_mm` / `section` | ✓ | ✓ | ✓ | ✓（外压加强圈校核） | `StiffeningRingSection` 由 3D/出图/BOM/计算共享单一真源 |
| 操作平台 Platform | `PlatformDetailSpec` 中 12 个载荷/材料/绝热字段 | △ | ✗ | ✗ | ✗ | 见 G6 |
| 梯子 Ladder | `LadderDetailSpec.slope_or_span_hint` 等 | △ | ✗ | ✗ | ✗ | 见 G7 |
| 预焊件 PreWeldClip | `count` / `latitude_deg` / `clip_width_mm` / `clip_height_mm` / `azimuths_deg` | ✓ | ✓ | ✓ | ✗ | — |
| 支腿 SupportLeg | `leg_type` / `count` / `leg_height_mm` / `section_size_mm` / `axial_offset_mm` / `start_angle_deg` / `has_repad` | ✓ | ✓ | ✓ | ✗ | — |
| 吊耳 LiftingLug | 校核输入 5 字段（未持久化） | ✓（kind 6 字段） | ✓ | ✓ | ✗ | 见 G4 |
| 视镜 SightGlass | `glass_kind` / `dn_mm` / `slot_length_mm` / `projection_mm` / `axial_offset_mm` / `angle_deg` / `pn_mpa` | ✓ | ✓ | ✓ | ✗ | — |
| 塔内件 TowerInternal | `internal_kind` / `axial_start_mm` / `layer_count` / `tray_spacing_mm` / `layer_thickness_mm` / `diameter_mm` / `tray_start_no` / `tray_no_step` | ✓ | ✓ | ✓ | ✗ | — |
| 铭牌/接地 NameplateAndGround | `axial_offset_mm` / `angle_deg` / `insulation_thickness_mm` / `has_ground_lug` | ✓（伸出长） | ✓ | ✓ | ✗ | — |
| 液位计 LevelGauge | `dn_mm` / `center_distance_mm` / `projection_mm` / `axial_offset_mm` / `angle_deg` / `pn_mpa` / `is_magnetic` | ✓ | ✓ | ✓ | ✗ | — |
| 手孔 Handhole | `dn_mm` / `projection_mm` / `axial_offset_mm` / `angle_deg` / `pn_mpa` / `is_quick_open` | ✓ | ✓ | ✓ | ✗ | — |
| 保温支承圈 InsulationSupportRing | `axial_start_mm` / `ring_count` / `ring_spacing_mm` / `ring_width_mm` / `ring_thickness_mm` | ✓ | ✓ | ✓ | ✗ | — |
| 螺旋破风板 HelicalStrake | `axial_start_mm` / `height_mm` / `pitch_mm` / `starts` / `width_mm` / `thickness_mm` / `start_angle_deg` | ✓ | ✓ | ✓ | ✓（风振） | — |
| 防冲板/破涡器 InternalBaffleOrPipe | `baffle_kind` / `axial_offset_mm` / `angle_deg` / `size_mm` / `thickness_mm` | ✓ | ✓ | ✓ | ✗ | 细部侧表见 G8 |
| 支承式支座 BracketSupport | `count` / `support_height_mm` / `base_width_mm` / `axial_offset_mm` / `start_angle_deg` / `has_repad` | ✓ | ✓ | ✓ | ✗ | 卧式托架侧表见 G8 |
| 安全阀/爆破片 SafetyReliefDevice | `device_kind` / `dn_mm` / `set_pressure_mpa` / `projection_mm` / `axial_offset_mm` / `angle_deg` | ✓ | ✓ | ✓ | ✓（泄放校核） | — |
| 夹套/盘管 ExternalJacketOrCoil | `AttachmentExtraSpec.count_hint`（3D/出图/BOM/计算全缺）等 | △ | ✗ | ✗ | ✗ | 见 G8 |
| 搅拌器 AgitatorAssembly | `shaft_diameter_mm` / `shaft_length_mm` / `impeller_diameter_mm` / `impeller_stages` / `motor_power_kw` / `axial_mount_mm` | ✓ | ✓ | ✓ | ✗ | — |
| 呼吸阀 BreatherAndArrestor | `dn_mm` / `projection_mm` / `axial_offset_mm` / `angle_deg` / `has_flame_arrestor` | ✓ | ✓ | ✓ | ✗ | — |
| 牺牲阳极 CathodicAnode | `count` / `anode_length_mm` / `unit_weight_kg` / `axial_start_mm` / `axial_spacing_mm` | ✓ | ✓（单重进 BOM） | ✓ | ✗ | — |
| 排净/放空 DrainAndVentSet | `dn_mm` / `projection_mm` / `axial_offset_mm` / `angle_deg` / `pn_mpa` / `has_siphon_or_elbow` | ✓ | ✓ | ✓ | ✗ | — |
| 自定义件 CustomPart | `part_no` / `shape`(Box/Cylinder/RevolvedProfile/ExternalMesh/ImportedBrep) / 定位 / `override_weight_kg` / `is_purchased` / `remark` | ✓ | ✓ | △（重量按几何或 `override_weight_kg`） | ✗ | 含 `ImportedBrep` 往返测试覆盖 |

## 3. `SkirtChairSpec`（裙座螺栓座）消费明细

| 字段 | 建模 3D (`pv-kernel`) | 出图 (`pv-export`) | BOM/报价 (`pv-fab-quote`) | 计算 (`pv-calc`) |
|---|---|---|---|---|
| `chair_type` / `rib_thickness_mm` / `rib_height_mm` / `cap_thickness_mm` / `pad_thickness_mm` / `same_cap_width` / `has_thermal_slot` | ✓（`pv-kernel/src/skirt_chair.rs`、`main_parts.rs:872-901` 螺栓座 3D；垫板未建模） | ✗（基础图未绘螺栓座详图） | ✓（`pv-fab-quote/src/bom/builder.rs:367-438` 与 `helpers.rs:79-93` 经 `skirt_chair_steel_for_bolt` 计算筋板/盖板/垫板与热槽标记并单列螺栓座明细行） | ✓（`pv-calc/src/strength_report/tower_wind.rs:32-100` 风载螺栓座校核） |

## 4. 二次编辑往返（E0 门禁）覆盖结论

- 门禁测试：`apps/pv-desktop/src/dialogs/roundtrip_tests.rs`（对 `MainComponentKind` 13 类与 `AttachmentKind` 27 类及 `CustomPartShape` 5 形态做**无 `_ =>` 通配符穷举 match**，跑「模型 → 反建弹窗 + `hydrate_from_doc` → 提交载荷 → 应用到模型副本 → 再反建」两跳往返逐字段 diff）。
- 实跑结果（共 44 项门禁测试，**40 项通过 / 4 项 `#[ignore]`**）：
  - 主构件 13 类 kind 主字段往返：**13 / 13 全部通过**；
  - 附属件 27 类：**26 / 27 正常通过** + `CustomPart(ImportedBrep)` 扩展形态 **1 项通过**（合计 27 项附属件门禁通过）；
  - `#[ignore]` 登记 4 项**弹窗态/侧表层**已知缺口（实跑 `cargo test ... -- --ignored` 均精准复现预期失败，待对应泳道修复后转绿）：
    1. `roundtrip_att_lifting_lug`（B/E2）：吊耳 5 个校核输入未持久化，`from_attachment` 固定回填 `0/0/16/0/0`；
    2. `roundtrip_cone_fold_height_zero_preserved`（A/E7）：锥壳 `h1/h2=0` 时 `hydrate_from_doc` 恢复臂（`>0` 判断）跳过，反建默认 `25.0` 兜底改写用户值；
    3. `roundtrip_equipment_flange_type_restored_from_meta`（A/E5）：设备法兰 `hydrate_from_doc` 无恢复臂，型式经 `infer_vessel_flange_type` 反推（PN0.4 无表项即丢失）；
    4. `roundtrip_gasket_pending_radial_expand_folds_on_submit`（C/E2）：垫片 pending `radial_expand_mm` 提交时不折叠、反建固定 `0`，静默丢弃用户输入。
- 已知清单之外发现并当场修复 1 处 kind 层丢失：人孔瞬态 H1 回填（G9，`attachments_nozzle.rs` 打开编辑时按持久值回填 `noz_ui.manhole_h1_mm`，关闭时清理 `noz_ui_id` 临时态防串值）。

## 5. 附录：grep 证据（关键行号）

| 断言 | 证据 |
|---|---|
| `PlatformDetailSpec` pv-export/pv-fab-quote/pv-calc 零读取 | `rg -n "PlatformDetailSpec\|get_platform_spec" crates/pv-export/src crates/pv-fab-quote/src crates/pv-calc/src` → 0 条 |
| `PlatformDetailSpec` pv-kernel 仅消费 8 字段 | `crates/pv-kernel/src/attachments/mod.rs:743-757`（`horiz_*` 5 字段）、`:868-870`（`is_top_platform`/`top_inner_radius_mm`）、`:932-937`（`bracket_angles`） |
| `LadderDetailSpec` pv-export/pv-fab-quote/pv-calc 零读取 | `rg -n "LadderDetailSpec\|get_ladder_spec" crates/pv-export/src crates/pv-fab-quote/src crates/pv-calc/src` → 0 条 |
| `LadderDetailSpec` pv-kernel 消费 9 字段（仅 `slope_or_span_hint` 无读） | `crates/pv-kernel/src/attachments/mod.rs:1079-1185` |
| `AttachmentExtraSpec` 下游 3 crate 零读取 & `count_hint` 全仓零消费 | `crates/pv-kernel/src/attachments/process_ext.rs:50-802` 消费其余 13 字段；`rg -n "count_hint" crates/pv-kernel/src crates/pv-export/src crates/pv-fab-quote/src crates/pv-calc/src` → 0 条 |
| `MainPartExtraMeta` 无下游消费 | `rg -n "get_main_extra_meta\|MainPartExtraMeta" crates/pv-kernel/src crates/pv-export/src crates/pv-fab-quote/src crates/pv-calc/src` → 0 条 |
| 吊耳 5 校核输入未持久化 | `rg -n "sling_angle_deg" crates/pv-model/src/` → 0 条；`constructors_from_model.rs:129-133` 固定回填 |
| 构件级设计条件 pv-calc 无读取 | `rg -n "get_design_cond" crates/pv-calc/src/` → 0 条；消费在 `pv-storage/src/ghpv/export_nodes.rs:138` 与桌面端 |
| 锥壳 3D 无折边几何 | `crates/pv-kernel/src/brep/primitives.rs:77`（锥台仅 `cone_height`），kernel 无 `cone_h1/h2/r1/r2` 读取 |
| 人孔 H1 编辑覆盖风险（已修复） | `apps/pv-desktop/src/dialogs/attachments_nozzle.rs:108-128, 1619-1626` |

## 6. 对标行业规范的待补参数缺口清单（模型/弹窗/消费均未建，对应 P1/P2 泳道）

> 区别于第 1 节「写入侧有、消费侧无」的参数，下表记录当前连模型/弹窗尚未提供的领域关键参数（来源：`票1-全元件可编辑与构件参数.md` 第 1、4 节）：

| 所属泳道 | 元件类别 | 待补全参数项（模型字段 + 弹窗 + 内核/BOM 消费） |
|---|---|---|
| P1 主构件 | 圆筒体 Cylinder | 端部削边参数 `L1 / δ1 / L2 / δ2` |
| P1 主构件 | 锥壳 Cone | 偏心方位角、上下翻转开关 |
| P1 主构件 | 设备法兰 EquipmentFlange | 法兰环壁厚 `δ`、锥颈高 `h2`、直边高 `h1`、过渡圆弧 `R`、密封面细部尺寸、螺柱标准/长度 |
| P1 主构件 | 垫片 Gasket | 标准下拉（NB/T 47024~47026）、垫片种类、`D1~D4` 尺寸 |
| P1 主构件 | 管板 Tubesheet | 管板型式、密封面凸台、管子-管板连接形式 |
| P1 主构件 | 膨胀节 ExpansionJoint | 结构代号、使用代号、波纹代号 |
| P1 主构件 | 平盖 FlatCover | 平盖结构型式 |
| P2 附属件 | 接管/弯头 Nozzle | SCH 壁厚查表、A/B 管系列、补强圈外径/厚度显式覆写、弯头材料与执行标准 |
| P2 附属件 | 鞍座 / 支腿 / 耳座 / 支承式支座 | 各构件分项尺寸与地脚螺栓细部（规格/数量/螺孔） |
| P2 附属件 | 塔内件 TowerInternal | 支撑圈、降液板细部尺寸、填料材质与堆积密度 |
