//! 支座、吊耳与管口/人孔 7 个细部字段的标准选型与落位控件
//!
//! 严格对应《细部字段界面落位方案》：
//! 1. `sub_mode`：工艺接管 Tab 1「接管连接方式」下拉（普通工艺接管 / 外盘管配套接管，父件无盘管时禁用）；
//! 2. `std_model_code`：耳座 24 档（A1–C8）、腿座 13 档（含 B 组/角钢组 L1–L3、B1–B5、A1–A5）、SP 吊耳单一主下拉（SP-1-3 ~ SP-7-30）；
//! 3. `pad_material`：耳座/腿座 GB/T 150 标准材料严格下拉（首项「随主体材质」，禁止自由输入）；
//! 4. `insulation_gap_mm`：仅耳座 B 型显示的保温退让距（0–500 mm）；
//! 5. `mount_at_head_tangent`：侧壁板式/尾吊耳安装定位组复选框；
//! 6. `manhole_has_baffle_plate`：人孔/手孔 Tab 3 内部附件组复选框；
//! 7. `repad_tell_hole`：接管/人孔 Tab 0 补强组复选框（无补强圈时禁用）。

use egui::{Color32, RichText, Ui};
use pv_model::{AttachmentKind, LegType, LiftingLugKind, NodeId, PvDocument};
use pv_standards::{
    EAR_LUG_DETAIL_STANDARDS, EarLugDetailRecord, LEG_SUPPORT_STANDARDS, LIFTING_LUG_STANDARDS,
    LegSupportRecord, SP_LUG_COMBO_STANDARDS, SpLugComboRecord, StandardsCatalog,
    find_ear_lug_detail_by_code,
};
use pv_ui_kit::theme;

use super::std_dropdown::{DropdownOption, gb150_material_dropdown_ui, searchable_std_dropdown_ui};

// ---------------------------------------------------------------------------
// 1. 盘管配套接管 sub_mode（工艺接管 Tab 1 下拉）
// ---------------------------------------------------------------------------

/// 检测指定父主构件是否挂载了外盘管/夹套附件
#[must_use]
pub fn parent_main_has_coil(doc: &PvDocument, parent_main_id: NodeId) -> bool {
    doc.find_main(parent_main_id).is_some_and(|mc| {
        mc.attachments
            .iter()
            .any(|att| matches!(att.kind, AttachmentKind::ExternalJacketOrCoil { .. }))
    })
}

/// 工艺接管 Tab 1「接管连接方式」下拉（普通工艺接管 / 外盘管配套接管）
///
/// 父件无盘管时禁用「外盘管配套接管」选项。返回是否修改了 `sub_mode`。
pub fn render_nozzle_sub_mode_dropdown_ui(
    ui: &mut Ui,
    sub_mode: &mut String,
    parent_has_coil: bool,
) -> bool {
    let is_coil = sub_mode.trim().eq_ignore_ascii_case("coil_nozzle");
    let current_code = if is_coil { "coil_nozzle" } else { "" };
    let selected_lbl = if is_coil {
        "外盘管配套接管"
    } else {
        "普通工艺接管"
    };
    let options = [
        DropdownOption {
            code: "",
            label: "普通工艺接管".to_string(),
            summary: "常规壳体/封头开孔接管".to_string(),
            disabled: false,
            disabled_reason: "",
        },
        DropdownOption {
            code: "coil_nozzle",
            label: "外盘管配套接管".to_string(),
            summary: "与父件外盘管进出口对接（coil_nozzle）".to_string(),
            disabled: !parent_has_coil,
            disabled_reason: "当前父主构件未挂载外盘管/夹套，无法启用外盘管配套接管",
        },
    ];
    let mut changed = false;
    ui.label("接管连接方式:");
    ui.horizontal_wrapped(|ui| {
        if let Some(code) = searchable_std_dropdown_ui(
            ui,
            "noz_sub_mode_dd",
            selected_lbl,
            &options,
            current_code,
            180.0,
            true,
        ) {
            *sub_mode = code;
            changed = true;
        }
        if !parent_has_coil && is_coil {
            ui.label(
                RichText::new("⚠ 父件无盘管，建议切回普通工艺接管")
                    .size(10.0)
                    .color(Color32::from_rgb(196, 102, 16)),
            );
        } else if !parent_has_coil {
            ui.label(
                RichText::new("（父件无外盘管，配套项已禁用）")
                    .size(9.8)
                    .color(theme::TEXT_MUTED),
            );
        }
    });
    ui.end_row();
    changed
}

// ---------------------------------------------------------------------------
// 2. 补强圈 M10 检漏信号孔 repad_tell_hole（Tab 0）与 人孔内部挡板（Tab 3）
// ---------------------------------------------------------------------------

/// Tab 0 补强组内渲染「补强圈检漏信号孔」复选框（无补强圈时禁用）
pub fn render_repad_tell_hole_row_ui(
    ui: &mut Ui,
    repad_tell_hole: &mut bool,
    repad_ring_enabled: bool,
) -> bool {
    ui.label("检漏信号孔:");
    let mut changed = false;
    let resp = ui.add_enabled(
        repad_ring_enabled,
        egui::Checkbox::new(repad_tell_hole, "补强圈外缘设 M10 检漏信号丝堵孔"),
    );
    if !repad_ring_enabled {
        resp.on_disabled_hover_text("未启用补强圈时不可配置 M10 检漏信号孔");
    } else if resp.changed() {
        changed = true;
    }
    ui.end_row();
    changed
}

/// Tab 3 人孔内部附件组渲染「人孔内部挡板」复选框（未开启成套人孔时禁用）
pub fn render_manhole_baffle_row_ui(
    ui: &mut Ui,
    manhole_has_baffle_plate: &mut bool,
    is_manhole: bool,
) -> bool {
    ui.label("内部附件:");
    let mut changed = false;
    let resp = ui.add_enabled(
        is_manhole,
        egui::Checkbox::new(manhole_has_baffle_plate, "配装人孔内部防料落挡板与定位挡块"),
    );
    if !is_manhole {
        resp.on_disabled_hover_text("请先勾选「按人孔/手孔成套标准件输出」后再启用内部挡板");
    } else if resp.changed() {
        changed = true;
    }
    ui.end_row();
    changed
}

// ---------------------------------------------------------------------------
// 3. 腿式支座（NB/T 47065.2-2018）：补齐 3 组全部 13 条记录（含 L1–L3 / B1–B5 / A1–A5）
// ---------------------------------------------------------------------------

/// `LegType` → `LEG_SUPPORT_STANDARDS.series_group` 映射
#[must_use]
pub const fn leg_type_series_group(leg_type: LegType) -> &'static str {
    match leg_type {
        LegType::TypeA => "A",
        LegType::TypeB => "B",
        LegType::TypeC => "C",
    }
}

/// 由标准型号代码反推 `LegType`（支持 `L1..L3` 角钢、`B1..B5` 钢管、`A1..A5` 槽钢）
#[must_use]
pub fn leg_type_from_model_code(model_code: &str) -> Option<LegType> {
    let key = model_code.trim().to_ascii_uppercase();
    if let Some(rec) = LEG_SUPPORT_STANDARDS
        .iter()
        .find(|r| r.model_code.eq_ignore_ascii_case(&key))
    {
        return match rec.series_group {
            "A" => Some(LegType::TypeA),
            "B" => Some(LegType::TypeB),
            "C" => Some(LegType::TypeC),
            _ => None,
        };
    }
    if key.starts_with('L') {
        Some(LegType::TypeA)
    } else if key.starts_with('B') {
        Some(LegType::TypeB)
    } else if key.starts_with('A') {
        Some(LegType::TypeC)
    } else {
        None
    }
}

/// 按持久化 `std_model_code` 优先检索腿式支座记录，缺失时以 `(leg_type, section_size_mm)` 作为旧数据回退
#[must_use]
pub fn resolve_leg_support_record(
    std_model_code: &str,
    leg_type: LegType,
    section_size_mm: f64,
) -> Option<&'static LegSupportRecord> {
    let key = std_model_code.trim();
    if !key.is_empty()
        && let Some(exact) = LEG_SUPPORT_STANDARDS
            .iter()
            .find(|r| r.model_code.eq_ignore_ascii_case(key))
    {
        return Some(exact);
    }
    StandardsCatalog::find_leg_support(leg_type_series_group(leg_type), section_size_mm)
}

/// 列出指定腿座型式（或全部）可选标准记录（涵盖角钢 L1–L3、钢管 B1–B5、槽钢 A1–A5）
#[must_use]
pub fn leg_support_records_for_type(leg_type: LegType) -> Vec<&'static LegSupportRecord> {
    let grp = leg_type_series_group(leg_type);
    LEG_SUPPORT_STANDARDS
        .iter()
        .filter(|r| r.series_group == grp)
        .collect()
}

/// 腿座标准型号下拉与垫板材质选择（支持完整 A/B/C 三组含 L1–L3，写入 `std_model_code` 与 `pad_material`）
pub struct LegDetailUiArgs<'a> {
    pub leg_type: &'a mut LegType,
    pub std_model_code: &'a mut String,
    pub section_size_mm: &'a mut f64,
    pub leg_height_mm: &'a mut f64,
    pub count: u32,
    pub name: &'a mut String,
}

/// 渲染腿座型式单选 + 标准型号可搜索下拉（含 L1–L3 / B1–B5 / A1–A5）
pub fn render_leg_type_and_model_rows(ui: &mut Ui, args: &mut LegDetailUiArgs<'_>) -> bool {
    let mut changed = false;
    ui.label("支腿型式:");
    ui.horizontal_wrapped(|ui| {
        for (lt, short_lbl) in [
            (LegType::TypeA, "角钢组 (L1–L3)"),
            (LegType::TypeB, "钢管组 (B1–B5)"),
            (LegType::TypeC, "槽钢组 (A1–A5)"),
        ] {
            if ui.radio_value(args.leg_type, lt, short_lbl).clicked() {
                changed = true;
                if let Some(rec) = StandardsCatalog::find_leg_support(
                    leg_type_series_group(lt),
                    *args.section_size_mm,
                ) {
                    *args.std_model_code = rec.model_code.to_string();
                    *args.section_size_mm = rec.section_size_mm;
                    *args.leg_height_mm = rec.default_height_mm;
                }
            }
        }
    });
    ui.end_row();

    let records = leg_support_records_for_type(*args.leg_type);
    let current =
        resolve_leg_support_record(args.std_model_code, *args.leg_type, *args.section_size_mm);
    let current_code = current.map_or(args.std_model_code.as_str(), |r| r.model_code);
    let selected_lbl = current.map_or_else(
        || "选择 NB/T 47065.2 标准型号".to_string(),
        |l| {
            format!(
                "{} ({} | Q≤{:.0}kN | {:.1}kg)",
                l.model_code, l.section_spec, l.max_load_kn, l.unit_weight_kg
            )
        },
    );
    let opts: Vec<DropdownOption<'_>> = records
        .iter()
        .map(|l| DropdownOption {
            code: l.model_code,
            label: format!("{} ({})", l.model_code, l.section_spec),
            summary: format!(
                "Q≤{:.0}kN | H={:.0} | {} | {:.1}kg",
                l.max_load_kn, l.default_height_mm, l.anchor_bolt, l.unit_weight_kg
            ),
            disabled: false,
            disabled_reason: "",
        })
        .collect();

    ui.label("标准型号选型:");
    if let Some(code) = searchable_std_dropdown_ui(
        ui,
        "leg_std_model_dd",
        &selected_lbl,
        &opts,
        current_code,
        240.0,
        true,
    ) {
        if let Some(rec) = LEG_SUPPORT_STANDARDS
            .iter()
            .find(|r| r.model_code.eq_ignore_ascii_case(&code))
        {
            *args.std_model_code = rec.model_code.to_string();
            *args.section_size_mm = rec.section_size_mm;
            *args.leg_height_mm = rec.default_height_mm;
            *args.name = format!("腿式支座 {}×{}", rec.model_code, args.count);
            changed = true;
        }
    }
    ui.end_row();
    changed
}

/// 渲染腿座补强垫板材质行（紧邻「补强垫板」开关，未启用补强垫板时禁用）
pub fn render_leg_pad_material_row(
    ui: &mut Ui,
    pad_material: &mut String,
    has_repad: bool,
    shell_mat: Option<&str>,
) -> bool {
    ui.label("垫板材质:");
    let changed = gb150_material_dropdown_ui(
        ui,
        "leg_pad_mat_dd",
        pad_material,
        shell_mat,
        has_repad,
        "启用「附加支腿壳体补强垫板」后方可选择独立垫板材质",
        205.0,
    );
    ui.end_row();
    changed
}

// ---------------------------------------------------------------------------
// 4. 耳式支座（NB/T 47065.3-2018）：24 档 A1–C8 下拉 + B 型保温退让 + GB/T 150 垫板材质
// ---------------------------------------------------------------------------

/// 优先按持久化 `std_model_code` 查询耳座 24 档细部记录，旧文档空串时回退按名称匹配
#[must_use]
pub fn resolve_ear_lug_detail(
    std_model_code: &str,
    fallback_name: &str,
) -> Option<&'static EarLugDetailRecord> {
    if !std_model_code.trim().is_empty()
        && let Some(rec) = find_ear_lug_detail_by_code(std_model_code)
    {
        return Some(rec);
    }
    let name_up = fallback_name.to_ascii_uppercase();
    EAR_LUG_DETAIL_STANDARDS
        .iter()
        .find(|r| name_up.contains(r.model_code))
}

/// 判断耳座是否为 B 型（带保温长臂，仅 B 型显示 `insulation_gap_mm`）
#[must_use]
pub fn is_ear_lug_series_b(std_model_code: &str, fallback_name: &str) -> bool {
    resolve_ear_lug_detail(std_model_code, fallback_name).is_some_and(|r| r.series_prefix() == 'B')
}

/// 渲染耳座标准系列筛选 + 24 档型号下拉 + B 型保温退让 + GB/T 150 垫板材质
pub struct EarLugDetailUiArgs<'a> {
    pub std_model_code: &'a mut String,
    pub pad_material: &'a mut String,
    pub insulation_gap_mm: &'a mut f64,
    pub name: &'a mut String,
    pub shell_mat: Option<&'a str>,
}

pub fn render_ear_lug_detail_rows(ui: &mut Ui, args: &mut EarLugDetailUiArgs<'_>) -> bool {
    let mut changed = false;
    let current = resolve_ear_lug_detail(args.std_model_code, args.name);
    let series_key = egui::Id::NULL.with("pv_ear_lug_series_filter");
    let mut series_char: char = current.map(|r| r.series_prefix()).unwrap_or_else(|| {
        ui.ctx()
            .data_mut(|d| d.get_temp::<char>(series_key))
            .unwrap_or('A')
    });

    ui.label("耳座系列:");
    ui.horizontal(|ui| {
        for (ch, lbl) in [
            ('A', "A 型 (短臂)"),
            ('B', "B 型 (保温长臂)"),
            ('C', "C 型 (重型)"),
        ] {
            if ui.radio(series_char == ch, lbl).clicked() {
                series_char = ch;
                ui.ctx().data_mut(|d| d.insert_temp(series_key, ch));
                // 切换系列时同步到同序号型号（例如 A4 -> B4）
                let num_suffix = current.and_then(|r| r.model_code.get(1..)).unwrap_or("3");
                let candidate = format!("{ch}{num_suffix}");
                if let Some(rec) = find_ear_lug_detail_by_code(&candidate) {
                    *args.std_model_code = rec.model_code.to_string();
                    *args.name = format!("耳式支座 {}", rec.model_code);
                    if ch != 'B' {
                        *args.insulation_gap_mm = 0.0;
                    }
                    changed = true;
                }
            }
        }
    });
    ui.end_row();

    let current = resolve_ear_lug_detail(args.std_model_code, args.name);
    let list: Vec<&EarLugDetailRecord> = EAR_LUG_DETAIL_STANDARDS
        .iter()
        .filter(|r| r.series_prefix() == series_char)
        .collect();
    let opts: Vec<DropdownOption<'_>> = list
        .iter()
        .map(|e| DropdownOption {
            code: e.model_code,
            label: format!("{} (许用 {:.0}kN)", e.model_code, e.allow_load_i_kn),
            summary: format!(
                "底板{:.0}×{:.0} H={:.0} {} | 垫板{:.0}×{:.0}×{:.0} | {:.1}kg",
                e.base_l1_mm,
                e.base_b1_mm,
                e.height_mm,
                e.anchor_bolt,
                e.pad_l3_mm,
                e.pad_b3_mm,
                e.pad_thk_d3_mm,
                e.mass_kg
            ),
            disabled: false,
            disabled_reason: "",
        })
        .collect();
    let sel_lbl = current.map_or_else(
        || format!("选择 {series_char} 型耳座 (NB/T 47065.3)"),
        |e| {
            format!(
                "{} ({:.0}kN | {} | {:.1}kg)",
                e.model_code, e.allow_load_i_kn, e.anchor_bolt, e.mass_kg
            )
        },
    );
    ui.label("标准型号选型:");
    if let Some(code) = searchable_std_dropdown_ui(
        ui,
        "ear_lug_detail_dd",
        &sel_lbl,
        &opts,
        current.map_or("", |e| e.model_code),
        225.0,
        true,
    ) {
        *args.std_model_code = code.clone();
        *args.name = format!("耳式支座 {code}");
        if !code.starts_with('B') {
            *args.insulation_gap_mm = 0.0;
        }
        changed = true;
    }
    ui.end_row();

    // 保温退让距：仅 B 型显示，非 B 型隐藏（0–500 mm）
    if series_char == 'B' || is_ear_lug_series_b(args.std_model_code, args.name) {
        ui.label("保温退让距 (mm):");
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::DragValue::new(args.insulation_gap_mm)
                        .range(0.0..=500.0)
                        .speed(2.0)
                        .suffix(" mm"),
                )
                .on_hover_text(
                    "0 表示采用 NB/T 47065.3 B 型默认加长臂退让；正值按用户指定退让距外挑底板",
                )
                .changed()
            {
                changed = true;
            }
            if let Some(rec) = resolve_ear_lug_detail(args.std_model_code, args.name) {
                let (arm_gap, total_rib) = rec.arm_layout_mm(*args.insulation_gap_mm);
                ui.label(
                    RichText::new(format!("实退 {arm_gap:.0} / 筋总伸 {total_rib:.0} mm"))
                        .size(9.8)
                        .color(theme::TEXT_MUTED),
                );
            }
        });
        ui.end_row();
    }

    ui.label("垫板材质:");
    if gb150_material_dropdown_ui(
        ui,
        "ear_pad_mat_dd",
        args.pad_material,
        args.shell_mat,
        true,
        "",
        205.0,
    ) {
        changed = true;
    }
    ui.end_row();
    changed
}

// ---------------------------------------------------------------------------
// 5. 吊耳（HG/T 21574-2018）：SP 单一主下拉收敛 + 切线骑跨复选框
// ---------------------------------------------------------------------------

/// 判断是否为侧壁板式吊耳 / 尾吊耳（走 SP 组合表与切线骑跨路径）
#[must_use]
pub const fn is_sp_side_or_tail_lug(lug_kind: LiftingLugKind) -> bool {
    matches!(
        lug_kind,
        LiftingLugKind::PlateSide | LiftingLugKind::TailLug
    )
}

/// 精确解析 SP 组合规格（优先按持久化 `std_model_code`，其次按起重量精确匹配；超 30t 返回 None，不静默回退末档）
#[must_use]
pub fn resolve_sp_lug_combo_strict(
    std_model_code: &str,
    rated_load_ton: f64,
) -> Option<&'static SpLugComboRecord> {
    let key = std_model_code.trim();
    if !key.is_empty()
        && let Some(exact) = SP_LUG_COMBO_STANDARDS
            .iter()
            .find(|r| r.designation.eq_ignore_ascii_case(key))
    {
        return Some(exact);
    }
    SP_LUG_COMBO_STANDARDS
        .iter()
        .find(|r| (r.rated_load_ton - rated_load_ton).abs() < 0.05)
}

/// 吊耳标准型号单一主下拉：
/// - 侧壁板式 / 尾吊耳：由 `SP_LUG_COMBO_STANDARDS`（SP-1-3 ~ SP-7-30）驱动单一主下拉，退休旧 SP 重复支路；
/// - 轴耳 / 顶板吊耳：沿用 `LIFTING_LUG_STANDARDS` 规格下拉。
pub fn render_lifting_lug_std_model_row(
    ui: &mut Ui,
    lug_kind: LiftingLugKind,
    std_model_code: &mut String,
    rated_load_ton: &mut f64,
    projection_mm: &mut f64,
    name: &mut String,
) -> bool {
    let mut changed = false;
    ui.label("标准型号选型:");
    if is_sp_side_or_tail_lug(lug_kind) {
        let matched = resolve_sp_lug_combo_strict(std_model_code, *rated_load_ton);
        let opts: Vec<DropdownOption<'_>> = SP_LUG_COMBO_STANDARDS
            .iter()
            .map(|sp| DropdownOption {
                code: sp.designation,
                label: format!("{} ({:.0} t)", sp.designation, sp.rated_load_ton),
                summary: format!(
                    "S={:.0} Φ{:.0} | 垫板{:.0}×{:.0}×{:.0} | 单重{:.1}kg",
                    sp.plate_s_mm,
                    sp.pin_hole_dia_mm,
                    sp.pad_axial_len_mm,
                    sp.pad_tan_width_mm,
                    sp.pad_thk_mm,
                    sp.unit_weight_kg
                ),
                disabled: false,
                disabled_reason: "",
            })
            .collect();
        let sel_lbl = matched.map_or_else(
            || format!("未命中 SP 组合表（人工 {:.0} t）", *rated_load_ton),
            |sp| {
                format!(
                    "{} ({:.0}t | S={:.0} Φ{:.0} | {:.1}kg)",
                    sp.designation,
                    sp.rated_load_ton,
                    sp.plate_s_mm,
                    sp.pin_hole_dia_mm,
                    sp.unit_weight_kg
                )
            },
        );
        ui.vertical(|ui| {
            if let Some(code) = searchable_std_dropdown_ui(
                ui,
                "lift_sp_combo_dd",
                &sel_lbl,
                &opts,
                matched.map_or("", |sp| sp.designation),
                245.0,
                true,
            ) && let Some(sp) = SP_LUG_COMBO_STANDARDS
                .iter()
                .find(|r| r.designation.eq_ignore_ascii_case(&code))
            {
                *std_model_code = sp.designation.to_string();
                *rated_load_ton = sp.rated_load_ton;
                *projection_mm = sp.head_tangent_rise_mm;
                *name = format!("{} {}", lug_kind.label(), sp.designation);
                changed = true;
            }
            if let Some(sp) = matched {
                ui.label(
                    RichText::new(format!(
                        "载荷 {:.0}t | 切线高 {:.0} / 销孔高 {:.0} / 撑筋厚 {:.0} mm | 单重 {:.1} kg",
                        sp.rated_load_ton,
                        sp.head_tangent_rise_mm,
                        sp.pin_center_above_tan_mm,
                        sp.brace_thk_mm,
                        sp.unit_weight_kg
                    ))
                    .size(9.8)
                    .color(theme::WORKSHOP_GREEN),
                );
            } else {
                ui.label(
                    RichText::new("⚠ 当前起重量未命中 SP-1-3~SP-7-30 组合表，保留人工参数定位")
                        .size(9.8)
                        .color(Color32::from_rgb(196, 102, 16)),
                );
            }
        });
    } else {
        let lookup_code = match lug_kind {
            LiftingLugKind::TrunnionShaft => "AX",
            LiftingLugKind::TopPlate => "TP",
            LiftingLugKind::PlateSide | LiftingLugKind::TailLug => "SP",
        };
        let std_lug = StandardsCatalog::find_lifting_lug(lookup_code, *rated_load_ton);
        let records: Vec<_> = LIFTING_LUG_STANDARDS
            .iter()
            .filter(|r| r.lug_code == lookup_code)
            .collect();
        let mut codes_buf: Vec<String> = Vec::with_capacity(records.len());
        for l in &records {
            codes_buf.push(format!("{}-{:.0}t", l.lug_code, l.rated_load_ton));
        }
        let opts: Vec<DropdownOption<'_>> = records
            .iter()
            .enumerate()
            .map(|(idx, l)| {
                let hole_str = if l.pin_hole_dia_mm > 0.0 {
                    format!("销孔Φ{:.0}", l.pin_hole_dia_mm)
                } else {
                    format!("轴径Φ{:.0}", l.thickness_or_dia_mm)
                };
                DropdownOption {
                    code: codes_buf[idx].as_str(),
                    label: codes_buf[idx].clone(),
                    summary: format!(
                        "外伸{:.0} | {} | 单重{:.1}kg",
                        l.projection_mm, hole_str, l.unit_weight_kg
                    ),
                    disabled: false,
                    disabled_reason: "",
                }
            })
            .collect();
        let cur_code = std_lug
            .map(|l| format!("{}-{:.0}t", l.lug_code, l.rated_load_ton))
            .unwrap_or_default();
        let sel_lbl = std_lug.map_or_else(
            || "选择 HG/T 21574 型号".to_string(),
            |l| {
                format!(
                    "{}-{:.0}t (外伸{:.0} / {:.1}kg)",
                    l.lug_code, l.rated_load_ton, l.projection_mm, l.unit_weight_kg
                )
            },
        );
        if let Some(code) = searchable_std_dropdown_ui(
            ui,
            "lift_non_sp_dd",
            &sel_lbl,
            &opts,
            &cur_code,
            235.0,
            true,
        ) && let Some(idx) = codes_buf.iter().position(|c| c == &code)
        {
            let l = records[idx];
            *std_model_code = code;
            *rated_load_ton = l.rated_load_ton;
            *projection_mm = l.projection_mm;
            *name = format!(
                "{} {}-{:.0}t",
                lug_kind.label(),
                l.lug_code,
                l.rated_load_ton
            );
            changed = true;
        }
    }
    ui.end_row();
    changed
}

/// 侧壁板式/尾吊耳安装定位组内渲染「封头切线骑跨布置」复选框（非 SP/TL 型式隐藏）
pub fn render_lifting_lug_tangent_row(
    ui: &mut Ui,
    lug_kind: LiftingLugKind,
    mount_at_head_tangent: &mut bool,
    std_model_code: &str,
    rated_load_ton: f64,
) -> bool {
    if !is_sp_side_or_tail_lug(lug_kind) {
        return false;
    }
    let sp_hit = resolve_sp_lug_combo_strict(std_model_code, rated_load_ton);
    ui.label("切线骑跨定位:");
    let mut changed = false;
    ui.vertical(|ui| {
        if ui
            .checkbox(
                mount_at_head_tangent,
                "按上封头切线骑跨布置（装配封头水平撑筋板）",
            )
            .on_hover_text("勾选后在筒体上端切线位置骑跨布置侧壁吊耳并装配封头水平撑筋板")
            .changed()
        {
            changed = true;
        }
        if *mount_at_head_tangent && sp_hit.is_none() {
            ui.label(
                RichText::new("ℹ 当前未命中 SP 组合表，保留人工轴向定位参数")
                    .size(9.8)
                    .color(theme::TEXT_MUTED),
            );
        }
    });
    ui.end_row();
    changed
}
