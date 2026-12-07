//! 标准表驱动可搜索下拉框、GB/T 150 严格材料下拉、一次性级联刷新事务与非标覆写确认控件
//!
//! 职责：
//! - [`searchable_std_dropdown_ui`]：带搜索过滤的标准下拉框，优先替代自由文本和平铺按钮；
//! - [`gb150_material_dropdown_ui`]：耳座/腿座垫板等受控材质下拉，首项「随主体材质」，禁止自由输入；
//! - [`CascadeRefreshResult`] / [`apply_cascade_transaction_to_form`]：一次性级联刷新事务，
//!   自动刷新未覆盖字段、保留合法覆写、清除失效覆写并回报清单；
//! - [`override_confirm_panel_ui`]：非标覆写差异清单 + 一键恢复标准值 + 显式确认门禁；
//! - [`set_active_diagram_anchor`] / [`active_diagram_anchor`] / [`render_diagram_anchor_badge`]：
//!   左表单悬停/焦点字段与右栏 2D 示意图标注锚点联动高亮。

use std::collections::BTreeSet;

use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use pv_standards::{FieldRange, FieldSpecGroup, FieldValue};
use pv_ui_kit::theme;

use super::form_from_spec::{SpecFormState, field_value_eq};
use super::{MaterialCategory, material_quick_items_filtered};

/// 标准下拉框单条目描述
#[derive(Debug, Clone)]
pub struct DropdownOption<'a> {
    /// 持久化值编码
    pub code: &'a str,
    /// 主展示标签
    pub label: String,
    /// 附带规格摘要（载荷/尺寸/单重等，参与搜索）
    pub summary: String,
    /// 是否禁用
    pub disabled: bool,
    /// 禁用态悬停提示
    pub disabled_reason: &'a str,
}

/// 可搜索标准表下拉框：顶部搜索过滤 + 单层限高列表（不嵌套双纵向滚动条）。
///
/// 返回 `Some(selected_code)` 表示用户本帧选中了新项。
pub fn searchable_std_dropdown_ui(
    ui: &mut Ui,
    id_salt: &str,
    selected_text: &str,
    options: &[DropdownOption<'_>],
    current_code: &str,
    width: f32,
    editable: bool,
) -> Option<String> {
    let search_key = egui::Id::NULL.with(("pv_std_dd_search", id_salt));
    let mut query = ui
        .ctx()
        .data_mut(|d| d.get_temp::<String>(search_key))
        .unwrap_or_default();
    let mut picked: Option<String> = None;

    ui.add_enabled_ui(editable, |ui| {
        egui::ComboBox::from_id_salt(id_salt)
            .selected_text(selected_text)
            .width(width)
            .show_ui(ui, |ui| {
                if options.len() > 5 {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("筛选:").size(10.2).color(theme::TEXT_MUTED));
                        ui.add(
                            egui::TextEdit::singleline(&mut query)
                                .hint_text("输入型号/规格筛选…")
                                .desired_width((width - 42.0).max(110.0)),
                        );
                        if !query.is_empty() && ui.small_button("×").clicked() {
                            query.clear();
                        }
                    });
                    ui.separator();
                }
                let q_low = query.trim().to_ascii_lowercase();
                let mut shown = 0usize;
                for opt in options {
                    if !q_low.is_empty() {
                        let hay = format!("{} {} {}", opt.code, opt.label, opt.summary)
                            .to_ascii_lowercase();
                        if !hay.contains(&q_low) {
                            continue;
                        }
                    }
                    shown += 1;
                    let text = if opt.summary.is_empty() {
                        opt.label.clone()
                    } else {
                        format!("{}  —  {}", opt.label, opt.summary)
                    };
                    let is_sel = opt.code == current_code;
                    let resp = ui.add_enabled(
                        !opt.disabled,
                        egui::Button::selectable(is_sel, RichText::new(text).size(10.8)),
                    );
                    let resp = if opt.disabled && !opt.disabled_reason.is_empty() {
                        resp.on_disabled_hover_text(opt.disabled_reason)
                    } else {
                        resp
                    };
                    if resp.clicked() {
                        picked = Some(opt.code.to_string());
                    }
                }
                if shown == 0 {
                    ui.label(
                        RichText::new("无匹配标准项，请调整筛选词")
                            .size(10.2)
                            .color(theme::TEXT_MUTED),
                    );
                }
            });
    });

    ui.ctx().data_mut(|d| d.insert_temp(search_key, query));
    picked
}

/// 严格按 GB/T 150 材料表筛选的标准材料下拉控件（首项为「随主体材质」对应空串，禁止自由输入任意牌号）。
///
/// 返回 `true` 表示本帧值发生变化。
pub fn gb150_material_dropdown_ui(
    ui: &mut Ui,
    id_salt: &str,
    pad_material: &mut String,
    shell_mat: Option<&str>,
    editable: bool,
    disabled_hover: &str,
    width: f32,
) -> bool {
    let trimmed = pad_material.trim().to_string();
    let quick_items = material_quick_items_filtered(None, &[]);
    let is_known_std = is_valid_gb150_pad_material(&trimmed);
    let follow_label = match shell_mat.filter(|s| !s.trim().is_empty()) {
        Some(sm) => format!("随主体材质 ({sm})"),
        None => "随主体材质".to_string(),
    };
    let selected_text = if trimmed.is_empty() {
        follow_label.clone()
    } else if is_known_std {
        trimmed.clone()
    } else {
        format!("{trimmed}（历史非标，建议切换）")
    };

    let mut options: Vec<DropdownOption<'_>> = Vec::with_capacity(quick_items.len() + 1);
    options.push(DropdownOption {
        code: "",
        label: follow_label,
        summary: "默认与主体材质一致".to_string(),
        disabled: false,
        disabled_reason: "",
    });
    for item in quick_items {
        if matches!(
            item.category,
            MaterialCategory::Plate
                | MaterialCategory::Forging
                | MaterialCategory::Structural
                | MaterialCategory::Pipe
        ) {
            options.push(DropdownOption {
                code: item.grade,
                label: item.grade.to_string(),
                summary: format!("{} · {}", item.category.label(), item.desc),
                disabled: false,
                disabled_reason: "",
            });
        }
    }

    let mut changed = false;
    let resp = ui.add_enabled_ui(editable, |ui| {
        if let Some(code) = searchable_std_dropdown_ui(
            ui,
            id_salt,
            &selected_text,
            &options,
            &trimmed,
            width,
            editable,
        ) {
            *pad_material = code;
            changed = true;
        }
    });
    if !editable && !disabled_hover.is_empty() {
        resp.response.on_disabled_hover_text(disabled_hover);
    }
    changed
}

/// 校验当前垫板材质是否为合法空串（随主体）或 GB/T 150 表内标准牌号
#[must_use]
pub fn is_valid_gb150_pad_material(pad_material: &str) -> bool {
    let trimmed = pad_material.trim();
    trimmed.is_empty()
        || material_quick_items_filtered(None, &[])
            .iter()
            .any(|item| item.grade.eq_ignore_ascii_case(trimmed))
}

/// 一次性级联刷新事务结果
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CascadeRefreshResult {
    /// 被刷新为新标准默认值的字段编码
    pub refreshed_codes: Vec<String>,
    /// 因旧用户覆写值在新规格组下非法而被自动清除的字段 `(字段标签, 旧值文案)`
    pub cleared_invalid_overrides: Vec<(String, String)>,
    /// 级联后依然合法并保留的用户覆写字段编码
    pub kept_valid_overrides: Vec<String>,
}

/// 判断给定值是否满足目标字段的校验规则（范围或枚举集）
#[must_use]
pub fn value_fits_range(range: &FieldRange, value: &FieldValue) -> bool {
    match (range, value) {
        (FieldRange::None, _) => true,
        (FieldRange::Range { min, max }, FieldValue::Num(n)) => (*min..=*max).contains(n),
        (FieldRange::EnumSet(items), FieldValue::Text(s)) => items.contains(s),
        _ => false,
    }
}

/// 一次性级联刷新事务：
/// - 联动组内未覆写字段：同步新标准默认值；
/// - 联动组内已覆写但旧值在新规格组下已非法：清除覆写、回落新标准默认值并记录提示，绝不静默错位；
/// - 联动组内已覆写且仍合法：保留用户覆写值；
/// - 若本次清除了覆写或全部偏离已消失，自动复位非标确认勾选。
pub fn apply_cascade_transaction_to_form(
    form: &mut SpecFormState,
    group: &FieldSpecGroup,
) -> CascadeRefreshResult {
    let mut res = CascadeRefreshResult::default();
    let mut overridden_codes: BTreeSet<String> = BTreeSet::new();
    for diff in form.overrides(group) {
        overridden_codes.insert(diff.code);
    }

    for f in &group.fields {
        if f.linkage_group.is_empty() {
            continue;
        }
        if overridden_codes.contains(&f.code) {
            if let Some(cur) = form.values.0.get(&f.code).cloned() {
                if value_fits_range(&f.range, &cur) {
                    res.kept_valid_overrides.push(f.code.clone());
                } else {
                    res.cleared_invalid_overrides
                        .push((f.label.clone(), cur.render()));
                    form.values.0.insert(f.code.clone(), f.default.clone());
                    form.touched.remove(&f.code);
                    res.refreshed_codes.push(f.code.clone());
                }
            }
            continue;
        }
        let same = form
            .values
            .0
            .get(&f.code)
            .is_some_and(|v| field_value_eq(v, &f.default));
        if !same {
            form.values.0.insert(f.code.clone(), f.default.clone());
            res.refreshed_codes.push(f.code.clone());
        }
    }

    if !res.cleared_invalid_overrides.is_empty() {
        form.last_cleared_notes = res
            .cleared_invalid_overrides
            .iter()
            .map(|(lbl, old)| format!("{lbl} 原覆写值「{old}」在新标准下失效，已复位为标准值"))
            .collect();
        form.override_confirmed = false;
    } else if form.overrides(group).is_empty() {
        form.override_confirmed = false;
    }
    res
}

/// 非标覆写确认门禁状态
#[derive(Debug, Clone, Default)]
pub struct OverrideConfirmOutcome {
    /// 是否存在需要确认的非标覆写项
    pub has_overrides: bool,
    /// 当前是否允许保存（无覆写，或用户已勾选显式确认）
    pub allow_save: bool,
    /// 本帧点击「恢复标准值」被还原的字段编码列表
    pub restored_codes: Vec<String>,
}

/// 渲染非标覆写确认面板：
/// - 展示失效覆写自动清理提示（如有）；
/// - 列出全部偏离标准表的字段，提供逐项「↺ 恢复」与整体「全部恢复标准值」按钮；
/// - 存在需确认的非标偏离时，强制要求勾选确认复选框，未勾选时 `allow_save = false` 阻断保存。
pub fn override_confirm_panel_ui(
    ui: &mut Ui,
    group: &FieldSpecGroup,
    state: &mut SpecFormState,
) -> OverrideConfirmOutcome {
    let mut out = OverrideConfirmOutcome {
        has_overrides: false,
        allow_save: true,
        restored_codes: Vec::new(),
    };

    if !state.last_cleared_notes.is_empty() {
        Frame::new()
            .fill(Color32::from_rgb(235, 245, 255))
            .stroke(Stroke::new(1.0, theme::ACCENT_DARK))
            .corner_radius(CornerRadius::same(2))
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!("ℹ {}", state.last_cleared_notes.join("；")))
                            .size(10.3)
                            .color(theme::ACCENT_DARK),
                    );
                    if ui.small_button("知道了").clicked() {
                        state.last_cleared_notes.clear();
                    }
                });
            });
        ui.add_space(3.0);
    }

    let diffs = state.overrides(group);
    if diffs.is_empty() {
        state.override_confirmed = false;
        return out;
    }
    out.has_overrides = true;
    let needs_confirm = diffs.iter().any(|d| {
        group
            .spec(&d.code)
            .is_some_and(|s| s.requires_override_confirm || !s.linkage_group.is_empty())
    });

    let orange = Color32::from_rgb(230, 126, 34);
    Frame::new()
        .fill(Color32::from_rgb(255, 243, 232))
        .stroke(Stroke::new(1.0, orange))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "⚠ 检测到 {} 项参数偏离标准表（将按非标件出 BOM）",
                        diffs.len()
                    ))
                    .size(10.8)
                    .strong()
                    .color(Color32::from_rgb(178, 96, 18)),
                );
                if ui
                    .small_button("全部恢复标准值")
                    .on_hover_text("将本组所有非标覆写字段一键还原为标准表默认值")
                    .clicked()
                {
                    let codes = state.restore_all_to_standard(group);
                    out.restored_codes.extend(codes);
                }
            });
            ui.horizontal_wrapped(|ui| {
                for d in &diffs {
                    ui.label(
                        RichText::new(format!(
                            "{}: {} → {}",
                            d.label,
                            d.standard.render(),
                            d.current.render()
                        ))
                        .size(10.2)
                        .color(Color32::from_rgb(142, 74, 14)),
                    );
                    if ui
                        .small_button("↺")
                        .on_hover_text(format!(
                            "恢复「{}」为标准值 {}",
                            d.label,
                            d.standard.render()
                        ))
                        .clicked()
                    {
                        if state.restore_field_to_standard(group, &d.code) {
                            out.restored_codes.push(d.code.clone());
                        }
                    }
                }
            });
            if needs_confirm && out.restored_codes.len() < diffs.len() {
                ui.checkbox(
                    &mut state.override_confirmed,
                    RichText::new("我已核对并确认按上述非标偏离参数保存")
                        .size(10.5)
                        .strong()
                        .color(Color32::from_rgb(168, 62, 12)),
                );
            }
        });
    ui.add_space(3.0);

    let still_has_overrides = !state.overrides(group).is_empty();
    out.has_overrides = still_has_overrides;
    out.allow_save = !still_has_overrides || !needs_confirm || state.override_confirmed;
    out
}

/// 写入某弹窗当前悬停/聚焦字段对应的 2D 示意锚点
pub fn set_active_diagram_anchor(ctx: &egui::Context, dialog_id: &str, anchor: Option<&str>) {
    let key = egui::Id::NULL.with(("pv_diagram_anchor", dialog_id));
    match anchor.filter(|s| !s.trim().is_empty()) {
        Some(a) => ctx.data_mut(|d| {
            d.insert_temp(key, a.to_string());
        }),
        None => ctx.data_mut(|d| {
            let _ = d.remove_temp::<String>(key);
        }),
    }
}

/// 读取某弹窗当前高亮的 2D 示意锚点
#[must_use]
pub fn active_diagram_anchor(ctx: &egui::Context, dialog_id: &str) -> Option<String> {
    let key = egui::Id::NULL.with(("pv_diagram_anchor", dialog_id));
    ctx.data(|d| d.get_temp::<String>(key))
}

/// 在右侧 2D 示意画布顶/底角渲染当前锚点高亮条（左表单悬停/焦点联动）
pub fn render_diagram_anchor_badge(ui: &mut Ui, ctx: &egui::Context, dialog_id: &str) {
    let Some(anchor) = active_diagram_anchor(ctx, dialog_id) else {
        return;
    };
    let label = match anchor.as_str() {
        "D" => "当前定位标注：法兰外径 D",
        "H" => "当前定位标注：法兰总高 H",
        "C" => "当前定位标注：法兰盘厚 C",
        "K" => "当前定位标注：螺栓孔中心圆 K",
        "n" => "当前定位标注：螺栓孔数 n",
        "M" => "当前定位标注：螺柱规格 M",
        "d" => "当前定位标注：密封面外径 d",
        "f1" => "当前定位标注：密封面突台高 f1",
        "f2" => "当前定位标注：密封面台阶 f2",
        "f3" => "当前定位标注：密封面槽深 f3",
        "h1" => "当前定位标注：焊接直边高 h1",
        "h2" => "当前定位标注：锥颈高 h2",
        "R" => "当前定位标注：过渡圆角 R",
        "L" => "当前定位标注：螺柱长度 L",
        "flange_type" => "当前定位标注：法兰结构型式",
        "facing" => "当前定位标注：密封面型式",
        "pipe_od" => "当前定位标注：接管配管外径系列",
        "material" => "当前定位标注：元件材料",
        "repad_tell_hole" => "当前定位标注：补强圈 M10 检漏孔",
        "manhole_baffle" => "当前定位标注：人孔内部防料落挡板",
        "manhole_open_dir" => "当前定位标注：人孔开盖方向",
        other => {
            ui.label(
                RichText::new(format!("⌖ 定位标注：{other}"))
                    .size(10.0)
                    .strong()
                    .color(theme::ACCENT_DARK),
            );
            return;
        }
    };
    Frame::new()
        .fill(Color32::from_rgb(232, 244, 255))
        .stroke(Stroke::new(1.0, theme::ACCENT_DARK))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!("⌖ {label}"))
                    .size(10.0)
                    .strong()
                    .color(theme::ACCENT_DARK),
            );
        });
}
