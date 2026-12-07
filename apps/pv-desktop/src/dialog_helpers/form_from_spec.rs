//! 表驱动弹窗骨架生成器（规格选择区 + 关联参数区 + 备注 三段布局）
//!
//! - [`SpecFormState`]：骨架表单会话状态（值集合 + 触控字段 + 非标确认态 + 2D 锚点）；
//! - [`spec_param_form_ui`]：整组字段一次渲染成「关联参数区」网格；
//! - [`spec_field_row_ui`]：单字段行渲染（布尔复选框 / 可搜索标准下拉 / 数值拖拽 / 一键恢复标准值）；
//! - 联动刷新：[`SpecFormState::apply_cascade_transaction`] 一次性刷新未覆盖字段、保留合法覆写、清除失效覆写。

use std::collections::BTreeSet;

use egui::{RichText, Stroke, Ui};
use pv_standards::field_spec::FieldControlKind;
use pv_standards::{FieldRange, FieldSpec, FieldSpecGroup, FieldValue, FieldValues};
use pv_ui_kit::theme;

use super::std_dropdown::{
    CascadeRefreshResult, DropdownOption, apply_cascade_transaction_to_form,
    searchable_std_dropdown_ui,
};

/// 骨架表单会话状态（值集合 + 用户触控字段集合 + 非标覆写确认态）
#[derive(Debug, Clone, Default)]
pub struct SpecFormState {
    /// 当前值集合（字段编码 → 值）
    pub values: FieldValues,
    /// 用户本会话手动编辑过的字段编码（触控记录，与非标覆盖判定配合）
    pub touched: BTreeSet<String>,
    /// 用户是否已勾选「确认按非标偏离参数保存」
    pub override_confirmed: bool,
    /// 最近一次级联事务自动清除的失效覆写提示
    pub last_cleared_notes: Vec<String>,
    /// 本帧悬停/聚焦字段对应的 2D 示意锚点（供右侧 2D 图高亮）
    pub active_anchor: Option<String>,
}

/// 单字段非标覆盖差异（标准联动值 → 用户当前值）
#[derive(Debug, Clone, PartialEq)]
pub struct OverrideDiff {
    /// 字段编码
    pub code: String,
    /// 显示名
    pub label: String,
    /// 标准联动值（当前规格组默认值）
    pub standard: FieldValue,
    /// 用户当前值
    pub current: FieldValue,
}

/// 骨架表单渲染结果
#[derive(Debug, Clone, Default)]
pub struct SpecFormOutcome {
    /// 本帧用户编辑过的字段编码
    pub changed_codes: Vec<String>,
}

impl SpecFormState {
    /// 由规格组默认值构建新状态
    #[must_use]
    pub fn new(group: &FieldSpecGroup) -> Self {
        let mut st = Self::default();
        for f in &group.fields {
            st.values.0.insert(f.code.clone(), f.default.clone());
        }
        st
    }

    /// 取数值
    #[must_use]
    pub fn num(&self, code: &str) -> Option<f64> {
        self.values.get_num(code)
    }

    /// 取文本
    #[must_use]
    pub fn text(&self, code: &str) -> Option<&str> {
        self.values.get_text(code)
    }

    /// 取布尔值
    #[must_use]
    pub fn bool_val(&self, code: &str) -> Option<bool> {
        self.values.get_bool(code)
    }

    /// 非标覆盖清单：用户触控且偏离当前规格组默认值的字段（恢复标准值自动退回）
    #[must_use]
    pub fn overrides(&self, group: &FieldSpecGroup) -> Vec<OverrideDiff> {
        group
            .fields
            .iter()
            .filter(|f| self.touched.contains(&f.code))
            .filter_map(|f| {
                let cur = self.values.0.get(&f.code)?;
                if field_value_eq(cur, &f.default) {
                    None
                } else {
                    Some(OverrideDiff {
                        code: f.code.clone(),
                        label: f.label.clone(),
                        standard: f.default.clone(),
                        current: cur.clone(),
                    })
                }
            })
            .collect()
    }

    /// 一键恢复单个字段为标准默认值并解除触控覆盖标记
    pub fn restore_field_to_standard(&mut self, group: &FieldSpecGroup, code: &str) -> bool {
        let Some(spec) = group.spec(code) else {
            return false;
        };
        self.values
            .0
            .insert(spec.code.clone(), spec.default.clone());
        self.touched.remove(code);
        if self.overrides(group).is_empty() {
            self.override_confirmed = false;
        }
        true
    }

    /// 一键恢复本组全部覆盖字段为标准默认值
    pub fn restore_all_to_standard(&mut self, group: &FieldSpecGroup) -> Vec<String> {
        let codes: Vec<String> = self.overrides(group).into_iter().map(|d| d.code).collect();
        for c in &codes {
            let _ = self.restore_field_to_standard(group, c);
        }
        self.override_confirmed = false;
        codes
    }

    /// 覆盖横幅文案：存在覆盖时返回「本件将按非标件出 BOM（改动：…）」
    #[must_use]
    pub fn override_banner_text(&self, group: &FieldSpecGroup) -> Option<String> {
        let diffs = self.overrides(group);
        if diffs.is_empty() {
            return None;
        }
        let items: Vec<String> = diffs
            .iter()
            .map(|d| format!("{} {}→{}", d.label, d.standard.render(), d.current.render()))
            .collect();
        Some(format!(
            "本件将按非标件出 BOM（改动：{}）",
            items.join("；")
        ))
    }

    /// 一次性级联刷新事务（完整结果版：刷新未覆盖 + 保留合法覆写 + 清除失效覆写）
    pub fn apply_cascade_transaction(&mut self, group: &FieldSpecGroup) -> CascadeRefreshResult {
        apply_cascade_transaction_to_form(self, group)
    }

    /// 联动刷新兼容入口：返回被刷新的字段编码列表
    #[cfg(test)]
    pub fn apply_linkage_refresh(&mut self, group: &FieldSpecGroup) -> Vec<String> {
        self.apply_cascade_transaction(group).refreshed_codes
    }

    /// 缺失字段编码按规格组默认值补齐（既有编码与用户值保持不动）
    #[must_use]
    fn merge_group_defaults(mut self, group: &FieldSpecGroup) -> Self {
        for f in &group.fields {
            self.values
                .0
                .entry(f.code.clone())
                .or_insert_with(|| f.default.clone());
        }
        self
    }
}

/// 值相等判定（数值 1e-6 容差，文本与布尔精确）
#[must_use]
pub(super) fn field_value_eq(a: &FieldValue, b: &FieldValue) -> bool {
    match (a, b) {
        (FieldValue::Num(x), FieldValue::Num(y)) => (x - y).abs() <= 1e-6 + x.abs() * 1e-6,
        (FieldValue::Text(x), FieldValue::Text(y)) => x == y,
        (FieldValue::Bool(x), FieldValue::Bool(y)) => x == y,
        _ => false,
    }
}

/// 从弹窗上下文读取骨架表单状态；缺字段按规格组默认值补齐
#[must_use]
pub fn spec_form_load(ctx: &egui::Context, key: egui::Id, group: &FieldSpecGroup) -> SpecFormState {
    ctx.data_mut(|d| d.get_temp::<SpecFormState>(key))
        .map(|mut st| {
            st.active_anchor = None;
            st.merge_group_defaults(group)
        })
        .unwrap_or_else(|| SpecFormState::new(group))
}

/// 骨架表单状态写入弹窗上下文（跨帧持久化）
pub fn spec_form_save(ctx: &egui::Context, key: egui::Id, state: &SpecFormState) {
    ctx.data_mut(|d| d.insert_temp(key, state.clone()));
}

/// 渲染整组「关联参数区」网格（每字段一行：显示名 + 控件 + 单位）
pub fn spec_param_form_ui(
    ui: &mut Ui,
    group: &FieldSpecGroup,
    state: &mut SpecFormState,
    editable: bool,
) -> SpecFormOutcome {
    let mut outcome = SpecFormOutcome::default();
    egui::Grid::new(egui::Id::NULL.with(("pv_spec_form", &group.name)))
        .num_columns(2)
        .spacing([8.0, 5.0])
        .show(ui, |ui| {
            for f in &group.fields {
                if spec_field_row_ui(ui, group, state, &f.code, editable) {
                    outcome.changed_codes.push(f.code.clone());
                }
            }
        });
    outcome
}

/// 非标覆盖行橙（#e67e22 系）
const OVERRIDE_ORANGE: egui::Color32 = egui::Color32::from_rgb(230, 126, 34);
/// 非标覆盖行浅橙底
const OVERRIDE_ROW_FILL: egui::Color32 = egui::Color32::from_rgba_premultiplied(230, 126, 34, 26);

/// 单字段行渲染（可嵌入既有网格；返回是否被用户编辑）
pub fn spec_field_row_ui(
    ui: &mut Ui,
    group: &FieldSpecGroup,
    state: &mut SpecFormState,
    code: &str,
    editable: bool,
) -> bool {
    spec_field_row_ui_with_disabled_hover(ui, group, state, code, editable, "")
}

/// 单字段行渲染（带禁用态悬停提示、非标行尾一键恢复按钮与 2D 锚点联动）
pub fn spec_field_row_ui_with_disabled_hover(
    ui: &mut Ui,
    group: &FieldSpecGroup,
    state: &mut SpecFormState,
    code: &str,
    editable: bool,
    disabled_hover: &str,
) -> bool {
    let Some(spec) = group.spec(code) else {
        return false;
    };
    let is_override = state.overrides(group).iter().any(|d| d.code == code);
    let row_top = ui.cursor().top();
    let label_rt = if is_override {
        RichText::new(format!("{}:", spec.label))
            .size(10.8)
            .strong()
            .color(OVERRIDE_ORANGE)
    } else {
        RichText::new(format!("{}:", spec.label))
            .size(10.8)
            .color(theme::TEXT_SECONDARY)
    };
    let lbl_resp = ui.label(label_rt).on_hover_text(&spec.default_source);
    if lbl_resp.hovered() && !spec.diagram_anchor.is_empty() {
        state.active_anchor = Some(spec.diagram_anchor.clone());
    }
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        changed = render_field_control(ui, spec, state, editable, disabled_hover);
        if is_override {
            badge_nonstandard(ui);
            if editable
                && ui
                    .small_button("↺")
                    .on_hover_text(format!("恢复标准默认值：{}", spec.default.render()))
                    .clicked()
                && state.restore_field_to_standard(group, code)
            {
                changed = true;
            }
        }
        if !spec.unit_label.is_empty() {
            ui.label(
                RichText::new(&spec.unit_label)
                    .size(10.2)
                    .color(theme::TEXT_MUTED),
            );
        }
    });
    if is_override {
        let row_rect = egui::Rect::from_min_max(
            egui::pos2(ui.cursor().left(), row_top),
            egui::pos2(ui.cursor().left() + ui.available_width(), ui.cursor().top()),
        );
        ui.painter().rect_filled(row_rect, 2.0, OVERRIDE_ROW_FILL);
    }
    changed
}

/// 「非标」角标（橙色描边小徽章）
fn badge_nonstandard(ui: &mut Ui) {
    egui::Frame::new()
        .fill(OVERRIDE_ROW_FILL)
        .stroke(Stroke::new(0.9, OVERRIDE_ORANGE))
        .corner_radius(egui::CornerRadius::same(3))
        .inner_margin(egui::Margin::symmetric(3, 0))
        .show(ui, |ui| {
            ui.label(
                RichText::new("非标")
                    .size(9.5)
                    .strong()
                    .color(OVERRIDE_ORANGE),
            );
        });
}

/// 非标覆盖底部横幅（只读展示版）
pub fn override_banner_ui(ui: &mut Ui, group: &FieldSpecGroup, state: &SpecFormState) -> bool {
    let Some(text) = state.override_banner_text(group) else {
        return false;
    };
    egui::Frame::new()
        .fill(egui::Color32::from_rgb(255, 243, 232))
        .stroke(Stroke::new(1.0, OVERRIDE_ORANGE))
        .corner_radius(egui::CornerRadius::same(2))
        .inner_margin(egui::Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(format!("⚠ {text}"))
                    .size(10.8)
                    .color(egui::Color32::from_rgb(178, 96, 18)),
            );
        });
    ui.add_space(3.0);
    true
}

/// 禁用态悬停提示挂载（锁定原因引导，空串不挂）
fn with_disabled_hover(resp: egui::Response, disabled_hover: &str) -> egui::Response {
    if !disabled_hover.is_empty() {
        resp.on_disabled_hover_text(disabled_hover)
    } else {
        resp
    }
}

/// 按字段类型渲染编辑控件（数值 DragValue / 布尔复选框 / 可搜索标准下拉 / 自由文本）
fn render_field_control(
    ui: &mut Ui,
    spec: &FieldSpec,
    state: &mut SpecFormState,
    editable: bool,
    disabled_hover: &str,
) -> bool {
    let mut changed = false;
    match &spec.default {
        FieldValue::Num(_) => {
            let mut v = state.num(&spec.code).unwrap_or(0.0);
            let mut dv = egui::DragValue::new(&mut v).speed(drag_speed(spec));
            if !spec.unit_label.is_empty() {
                dv = dv.suffix(spec.unit_label.as_str());
            }
            if let FieldRange::Range { min, max } = &spec.range {
                dv = dv.range(*min..=*max);
            }
            let resp = with_disabled_hover(ui.add_enabled(editable, dv), disabled_hover);
            if (resp.hovered() || resp.has_focus()) && !spec.diagram_anchor.is_empty() {
                state.active_anchor = Some(spec.diagram_anchor.clone());
            }
            if resp.changed() {
                state.values.set_num(&spec.code, v);
                if editable {
                    state.touched.insert(spec.code.clone());
                    state.override_confirmed = false;
                }
                changed = true;
            }
        }
        FieldValue::Bool(_) => {
            let mut b = state.bool_val(&spec.code).unwrap_or(false);
            let resp = with_disabled_hover(
                ui.add_enabled(editable, egui::Checkbox::without_text(&mut b)),
                disabled_hover,
            );
            if (resp.hovered() || resp.has_focus()) && !spec.diagram_anchor.is_empty() {
                state.active_anchor = Some(spec.diagram_anchor.clone());
            }
            if resp.changed() {
                state.values.set_bool(&spec.code, b);
                if editable {
                    state.touched.insert(spec.code.clone());
                    state.override_confirmed = false;
                }
                changed = true;
            }
        }
        FieldValue::Text(_) => {
            let cur = state.text(&spec.code).unwrap_or("").to_string();
            let allowed = spec.allowed_text_values();
            if allowed.is_empty() {
                let mut s = cur;
                let resp = with_disabled_hover(
                    ui.add_enabled(editable, egui::TextEdit::singleline(&mut s)),
                    disabled_hover,
                );
                if (resp.hovered() || resp.has_focus()) && !spec.diagram_anchor.is_empty() {
                    state.active_anchor = Some(spec.diagram_anchor.clone());
                }
                if resp.changed() {
                    state.values.set_text(&spec.code, &s);
                    if editable {
                        state.touched.insert(spec.code.clone());
                        state.override_confirmed = false;
                    }
                    changed = true;
                }
            } else if spec.control_kind == FieldControlKind::SegmentedButtons {
                for opt in allowed {
                    let resp = with_disabled_hover(
                        ui.add_enabled(
                            editable,
                            egui::Button::selectable(cur == opt.as_str(), opt.as_str()),
                        ),
                        disabled_hover,
                    );
                    if resp.hovered() && !spec.diagram_anchor.is_empty() {
                        state.active_anchor = Some(spec.diagram_anchor.clone());
                    }
                    if resp.clicked() {
                        state.values.set_text(&spec.code, opt);
                        if editable {
                            state.touched.insert(spec.code.clone());
                            state.override_confirmed = false;
                        }
                        changed = true;
                    }
                }
            } else {
                // 下拉优先：所有标准枚举默认渲染为可搜索下拉框
                let opts: Vec<DropdownOption<'_>> = allowed
                    .iter()
                    .map(|opt| DropdownOption {
                        code: opt.as_str(),
                        label: opt.clone(),
                        summary: String::new(),
                        disabled: false,
                        disabled_reason: "",
                    })
                    .collect();
                let selected_lbl = if cur.is_empty() {
                    "请选择…".to_string()
                } else {
                    cur.clone()
                };
                let dd_id = format!("spec_dd_{}", spec.code);
                let picked = searchable_std_dropdown_ui(
                    ui,
                    &dd_id,
                    &selected_lbl,
                    &opts,
                    &cur,
                    155.0,
                    editable,
                );
                if let Some(opt) = picked {
                    state.values.set_text(&spec.code, &opt);
                    if editable {
                        state.touched.insert(spec.code.clone());
                        state.override_confirmed = false;
                    }
                    changed = true;
                }
            }
        }
    }
    changed
}

/// DragValue 拖拽步长：按范围宽度取千分之一并钳位
#[must_use]
fn drag_speed(spec: &FieldSpec) -> f64 {
    match &spec.range {
        FieldRange::Range { min, max } => ((max - min) / 200.0).clamp(0.05, 10.0),
        _ => 1.0,
    }
}

/// 弹窗骨架接入件（会话开始）：加载跨帧状态 → 播种弹窗真实字段 → 消费联动待刷新标记
pub fn spec_form_session(
    ctx: &egui::Context,
    spec_key: egui::Id,
    trig_key: Option<egui::Id>,
    group: &FieldSpecGroup,
    seed_nums: &[(&str, f64)],
) -> SpecFormState {
    let mut form = spec_form_load(ctx, spec_key, group);
    for (code, v) in seed_nums {
        form.values.set_num(code, *v);
    }
    if let Some(tk) = trig_key {
        let pending = ctx.data_mut(|d| d.get_temp::<bool>(tk)).unwrap_or(false);
        if pending {
            let _ = form.apply_cascade_transaction(group);
            ctx.data_mut(|d| d.insert_temp(tk, false));
        }
    }
    form
}

/// 弹窗骨架接入件（显式选型 / 按国标同步 = 回归标准）：镜像标准值进骨架并解除覆盖标记
pub fn spec_form_align_standard(
    form: &mut SpecFormState,
    seed_nums: &[(&str, f64)],
    clear_touched: &[&str],
) {
    for (code, v) in seed_nums {
        form.values.set_num(code, *v);
    }
    for code in clear_touched {
        form.touched.remove(*code);
    }
    form.override_confirmed = false;
}

/// 弹窗骨架接入件（会话收尾）：渲染备注来源行并持久化骨架状态
pub fn spec_form_notes_save(
    ui: &mut Ui,
    ctx: &egui::Context,
    spec_key: egui::Id,
    group: &FieldSpecGroup,
    form: &SpecFormState,
) {
    ui.add_space(2.0);
    ui.label(
        RichText::new(format!(
            "备注：{} 默认值联动 {} 原表，悬停字段名可查来源",
            group.name, group.standard_code
        ))
        .size(10.2)
        .color(theme::TEXT_MUTED),
    );
    spec_form_save(ctx, spec_key, form);
}

#[cfg(test)]
#[path = "form_from_spec_tests.rs"]
mod tests;
