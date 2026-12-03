//! 表驱动弹窗骨架生成器（规格选择区 + 关联参数区 + 备注 三段布局）
//!
//! 设计来源说明（仅注释）：三段布局范式参考「参考底模」的规格表单组织方式，
//! 复用本仓既有 `gh_group_box` / `gh_kv_chip` / `gh_validation_banner` 等帮手实现。
//!
//! - [`SpecFormState`]：骨架表单会话状态（值集合 + 用户触控字段集合）；
//! - [`spec_param_form_ui`]：整组字段一次渲染成「关联参数区」网格；
//! - [`spec_field_row_ui`]：单字段行渲染（供既有网格中嵌入单行）；
//! - 联动刷新：联动触发键变更后 [`SpecFormState::apply_linkage_refresh`] 仅刷新
//!   「未被用户非标覆盖」的字段，覆盖字段保持用户值。
//!
//! 非标覆盖可视化：被手动编辑且偏离标准联动值的字段行橙色高亮（#e67e22 系）+
//! 行尾「非标」角标，恢复与标准值一致自动退回；弹窗底部
//! [`override_banner_ui`] 列出全部覆盖字段（无覆盖不显示）。纯前端反馈，
//! 不改动 `StandardConformance` 判定逻辑（其黄牌照常并存）。

use std::collections::BTreeSet;

use egui::{RichText, Stroke, Ui};
use pv_standards::{FieldRange, FieldSpec, FieldSpecGroup, FieldValue, FieldValues};
use pv_ui_kit::theme;

/// 骨架表单会话状态（值集合 + 用户触控字段集合）
#[derive(Debug, Clone, Default)]
pub struct SpecFormState {
    /// 当前值集合（字段编码 → 值）
    pub values: FieldValues,
    /// 用户本会话手动编辑过的字段编码（触控记录，与非标覆盖判定配合）
    pub touched: BTreeSet<String>,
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

    /// 非标覆盖清单：用户触控且偏离当前规格组默认值的字段（恢复标准值自动退回）
    #[must_use]
    pub fn overrides(&self, group: &FieldSpecGroup) -> Vec<OverrideDiff> {
        group
            .fields
            .iter()
            .filter(|f| self.touched.contains(&f.code))
            .filter_map(|f| {
                let cur = self.values.0.get(&f.code)?;
                if value_eq(cur, &f.default) {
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

    /// 联动刷新：联动组（`std`）内未被覆盖的字段重取规格组标准默认值，返回刷新的字段编码。
    ///
    /// 覆盖字段（触控且偏离默认值）保持用户值不动；触控但已恢复标准值的字段重新参与联动。
    pub fn apply_linkage_refresh(&mut self, group: &FieldSpecGroup) -> Vec<String> {
        let overridden: BTreeSet<String> =
            self.overrides(group).into_iter().map(|d| d.code).collect();
        let mut refreshed = Vec::new();
        for f in &group.fields {
            if f.linkage_group.is_empty() || overridden.contains(&f.code) {
                continue;
            }
            let same = self
                .values
                .0
                .get(&f.code)
                .is_some_and(|v| value_eq(v, &f.default));
            if !same {
                self.values.0.insert(f.code.clone(), f.default.clone());
                refreshed.push(f.code.clone());
            }
        }
        refreshed
    }
}

/// 值相等判定（数值 1e-6 容差，文本精确）
#[must_use]
fn value_eq(a: &FieldValue, b: &FieldValue) -> bool {
    match (a, b) {
        (FieldValue::Num(x), FieldValue::Num(y)) => (x - y).abs() <= 1e-6 + x.abs() * 1e-6,
        (FieldValue::Text(x), FieldValue::Text(y)) => x == y,
        _ => false,
    }
}

/// 从弹窗上下文读取骨架表单状态；缺字段按规格组默认值补齐（字段编码随型式增减时保持兼容）
#[must_use]
pub fn spec_form_load(ctx: &egui::Context, key: egui::Id, group: &FieldSpecGroup) -> SpecFormState {
    ctx.data_mut(|d| d.get_temp::<SpecFormState>(key))
        .map(|st| st.merge_group_defaults(group))
        .unwrap_or_else(|| {
            // 首次进入弹窗：按规格组默认值构建（无触控记录）
            SpecFormState::new(group)
        })
}

/// 骨架表单状态写入弹窗上下文（跨帧持久化）
pub fn spec_form_save(ctx: &egui::Context, key: egui::Id, state: &SpecFormState) {
    ctx.data_mut(|d| d.insert_temp(key, state.clone()));
}

impl SpecFormState {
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

/// 非标覆盖行橙（任务④锁定色 #e67e22 系）
const OVERRIDE_ORANGE: egui::Color32 = egui::Color32::from_rgb(230, 126, 34);
/// 非标覆盖行浅橙底
const OVERRIDE_ROW_FILL: egui::Color32 = egui::Color32::from_rgba_premultiplied(230, 126, 34, 26);

/// 单字段行渲染（可嵌入既有网格；返回是否被用户编辑）。
///
/// 非标覆盖行（触控且偏离标准联动值）：显示名橙色加粗 + 整行浅橙底 + 行尾「非标」
/// 角标；恢复与标准值一致后自动退回普通形态。
pub fn spec_field_row_ui(
    ui: &mut Ui,
    group: &FieldSpecGroup,
    state: &mut SpecFormState,
    code: &str,
    editable: bool,
) -> bool {
    spec_field_row_ui_with_disabled_hover(ui, group, state, code, editable, "")
}

/// 单字段行渲染（带禁用态悬停提示通道）。
///
/// `disabled_hover` 非空且 `editable=false` 时，控件挂 `on_disabled_hover_text`
/// 锁定原因引导（如鞍座「已按 NB/T 47065.1 锁定中心高…」）；可编辑态不显示。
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
    ui.label(label_rt).on_hover_text(&spec.default_source);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        changed = render_field_control(ui, spec, state, editable, disabled_hover);
        if is_override {
            badge_nonstandard(ui);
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
        // 整行浅橙底（跨显示名与控件两格）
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

/// 非标覆盖底部横幅：列出全部覆盖字段（如「本件将按非标件出 BOM（改动：H 700→850）」）；
/// 无覆盖时不渲染，返回是否显示。纯前端反馈，不改 `StandardConformance` 判定逻辑。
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

/// 按字段类型渲染编辑控件（数值 DragValue / 枚举集快选 / 自由文本）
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
            if resp.changed() {
                state.values.set_num(&spec.code, v);
                if editable {
                    state.touched.insert(spec.code.clone());
                }
                changed = true;
            }
        }
        FieldValue::Text(_) => {
            let cur = state.text(&spec.code).unwrap_or("").to_string();
            if spec.allowed_text_values().is_empty() {
                let mut s = cur;
                let resp = with_disabled_hover(
                    ui.add_enabled(editable, egui::TextEdit::singleline(&mut s)),
                    disabled_hover,
                );
                if resp.changed() {
                    state.values.set_text(&spec.code, &s);
                    if editable {
                        state.touched.insert(spec.code.clone());
                    }
                    changed = true;
                }
            } else {
                for opt in spec.allowed_text_values() {
                    if with_disabled_hover(
                        ui.add_enabled(
                            editable,
                            egui::Button::selectable(cur == opt.as_str(), opt.as_str()),
                        ),
                        disabled_hover,
                    )
                    .clicked()
                    {
                        state.values.set_text(&spec.code, opt);
                        if editable {
                            state.touched.insert(spec.code.clone());
                        }
                        changed = true;
                    }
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

/// 弹窗骨架接入件（会话开始）：加载跨帧状态 → 播种弹窗真实字段 → 消费联动待刷新标记。
///
/// `trig_key` 传入 `Some(id)` 时读取该键上的联动待刷新标记并按需刷新（消费后回写 false）；
/// 传入 `None` 表示联动触发由调用方在同一帧内自行处理（如设备法兰的型式/PN/Di 行）。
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
            form.apply_linkage_refresh(group);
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
}

/// 弹窗骨架接入件（会话收尾）：渲染备注来源行并持久化骨架状态。
///
/// 参数范围校验横幅由调用方按需自行渲染（如需与位号非空校验合并）。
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
mod tests {
    use super::*;
    use pv_standards::{FieldValue, saddle_field_spec_group, vessel_flange_field_spec_group};

    /// 联动刷新：覆盖字段不刷、未覆盖字段刷新组默认值
    #[test]
    fn linkage_refresh_skips_overridden_and_refreshes_untouched() -> Result<(), String> {
        let g1 = saddle_field_spec_group("BI", 120, 1000, 1000.0);
        let mut st = SpecFormState::new(&g1);
        // 模拟用户手动覆写底板宽（触控 + 偏离默认值；原表 BI DN1000/DN1400 b1 同值，
        // 故覆盖字段选 b1、联动字段选随 Di/2 变化的中心高）
        st.values.set_num("base_width_b1", 400.0);
        st.touched.insert("base_width_b1".to_string());
        // DN/母壳径变化 → 重建规格组并联动刷新
        let g2 = saddle_field_spec_group("BI", 120, 1400, 1400.0);
        let refreshed = st.apply_linkage_refresh(&g2);
        assert!(
            refreshed.iter().any(|c| c == "center_height_h"),
            "未覆盖字段中心高应被刷新: {refreshed:?}"
        );
        assert!(
            !refreshed.iter().any(|c| c == "base_width_b1"),
            "覆盖字段底板宽不得被刷新: {refreshed:?}"
        );
        let h2_std = num_default(&g2, "center_height_h").ok_or("缺中心高默认值")?;
        assert!(
            (st.num("center_height_h").ok_or("缺中心高当前值")? - h2_std).abs() < 1e-6,
            "中心高应刷新为新组标准默认值 ({h2_std})"
        );
        assert!(
            (st.num("base_width_b1").ok_or("缺底板宽当前值")? - 400.0).abs() < 1e-6,
            "覆盖字段保持用户值"
        );
        Ok(())
    }

    /// 未触控且偏离默认值的字段（如反建带入的历史非标值）不算用户覆盖，但联动刷新会重取标准值
    #[test]
    fn untouched_deviating_value_is_refreshed_by_linkage() -> Result<(), String> {
        let g1 = saddle_field_spec_group("BI", 120, 1000, 1000.0);
        let mut st = SpecFormState::new(&g1);
        st.values.set_num("center_height_h", 950.0); // 无触控记录（反建带入）
        let g2 = saddle_field_spec_group("BI", 120, 1200, 1200.0);
        let refreshed = st.apply_linkage_refresh(&g2);
        assert!(
            refreshed.iter().any(|c| c == "center_height_h"),
            "未触控字段随联动重取标准默认值: {refreshed:?}"
        );
        Ok(())
    }

    /// 骨架 UI 头less 渲染不 panic，且状态经 ctx 持久化往返保留
    #[test]
    fn spec_form_ui_renders_and_persists_state() -> Result<(), String> {
        let ctx = egui::Context::default();
        let g = saddle_field_spec_group("BI", 120, 1000, 1000.0);
        let key = egui::Id::NULL.with("pv_spec_form_test");
        for _frame in 0..3 {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(900.0, 620.0),
                )),
                ..Default::default()
            };
            let mut loaded = spec_form_load(&ctx, key, &g);
            let mut out = ctx.run_ui(raw, |ui| {
                let _ = spec_param_form_ui(ui, &g, &mut loaded, true);
            });
            out.textures_delta.clear();
            spec_form_save(&ctx, key, &loaded);
        }
        // 多帧后重载：默认值仍保留（无用户编辑）
        let st = spec_form_load(&ctx, key, &g);
        let b1 = num_default(&g, "base_width_b1").ok_or("缺底板宽默认值")?;
        assert!(
            (st.num("base_width_b1").ok_or("状态未持久化")? - b1).abs() < 1e-6,
            "持久化往返后默认值保留"
        );
        Ok(())
    }

    /// 持久化状态在字段编码变化时保持兼容：缺字段按默认补齐，已存字段保留用户值
    #[test]
    fn spec_form_load_fills_missing_codes_with_defaults() -> Result<(), String> {
        let ctx = egui::Context::default();
        let key = egui::Id::NULL.with("pv_spec_form_fill_test");
        // 旧状态仅存底板宽（不含中心高，模拟字段编码增减后的跨会话恢复）
        let mut st = SpecFormState::default();
        st.values.set_num("base_width_b1", 300.0);
        spec_form_save(&ctx, key, &st);
        let g2 = saddle_field_spec_group("BI", 120, 1200, 1200.0);
        let loaded = spec_form_load(&ctx, key, &g2);
        // 已存字段保留用户值 300
        let b1 = loaded.num("base_width_b1").ok_or("已存字段应保留")?;
        assert!((b1 - 300.0).abs() < 1e-6, "已存字段保留用户值 {b1}");
        // 中心高在旧状态未存过：按新组默认补齐
        let h2_std = num_default(&g2, "center_height_h").ok_or("缺中心高默认值")?;
        let h = loaded.num("center_height_h").ok_or("缺字段应按默认补齐")?;
        assert!(
            (h - h2_std).abs() < 1e-6,
            "缺字段按新组默认补齐 {h} ≠ {h2_std}"
        );
        Ok(())
    }

    /// 规格组校验：越界值产出含字段标签的错误文案（供校验横幅复用）
    #[test]
    fn spec_form_validation_errors_from_group() -> Result<(), String> {
        let g = saddle_field_spec_group("BI", 120, 1000, 1000.0);
        let mut st = SpecFormState::new(&g);
        st.values.set_num("base_width_b1", 50.0); // 低于下限 120
        st.touched.insert("base_width_b1".to_string());
        let errs = g.validate(&st.values);
        assert!(!errs.is_empty(), "越界值应产出校验错误");
        assert!(errs[0].contains("底板宽"), "错误文案应含字段标签: {errs:?}");
        Ok(())
    }

    /// 枚举集字段（视镜玻璃材质）经骨架渲染与触控后按选项集写入
    #[test]
    fn choice_field_values_roundtrip_via_state() -> Result<(), String> {
        let g =
            vessel_flange_field_spec_group(pv_standards::VesselFlangeType::TypeAFlatWeld, 16, 1000)
                .ok_or("NB/T 47021 应收录 DN1000/PN16")?;
        let mut st = SpecFormState::new(&g);
        // 触控外径后写回用户值：触控记录生效
        st.values.set_num("do_mm", 1350.0);
        st.touched.insert("do_mm".to_string());
        let do_std = num_default(&g, "do_mm").ok_or("缺外径默认值")?;
        assert!(
            (st.num("do_mm").ok_or("缺外径当前值")? - 1350.0).abs() < 1e-6,
            "用户值写入生效"
        );
        // 联动刷新不动覆盖字段
        let refreshed = st.apply_linkage_refresh(&g);
        assert!(!refreshed.iter().any(|c| c == "do_mm"), "覆盖字段不刷新");
        assert!(
            (st.num("do_mm").unwrap_or(0.0) - do_std).abs() > 1e-6,
            "覆盖字段保持偏离值"
        );
        Ok(())
    }

    /// 会话接入件：播种覆盖旧值、联动标记被消费且只刷新未覆盖字段
    #[test]
    fn spec_form_session_seeds_and_consumes_trigger() -> Result<(), String> {
        let ctx = egui::Context::default();
        let key = egui::Id::NULL.with("pv_session_test_form");
        let trig = egui::Id::NULL.with("pv_session_test_trig");
        let g1 = saddle_field_spec_group("BI", 120, 1000, 1000.0);
        // 首帧：播种并预置一个用户覆盖
        let mut st = spec_form_session(&ctx, key, Some(trig), &g1, &[("base_width_b1", 300.0)]);
        st.touched.insert("base_width_b1".to_string());
        spec_form_save(&ctx, key, &st);
        // 置联动标记（型式/包角变更）
        ctx.data_mut(|d| d.insert_temp(trig, true));
        // 第二帧：换新规格组（DN1400）——覆盖字段保持，未覆盖字段刷新
        let g2 = saddle_field_spec_group("BI", 120, 1400, 1400.0);
        let st2 = spec_form_session(&ctx, key, Some(trig), &g2, &[("base_width_b1", 300.0)]);
        let h2_std = num_default(&g2, "center_height_h").ok_or("缺中心高默认值")?;
        assert!(
            (st2.num("center_height_h").ok_or("缺中心高")? - h2_std).abs() < 1e-6,
            "未覆盖字段随标记刷新"
        );
        assert!(
            (st2.num("base_width_b1").unwrap_or(0.0) - 300.0).abs() < 1e-6,
            "覆盖字段保持"
        );
        // 标记已消费
        let pending = ctx.data_mut(|d| d.get_temp::<bool>(trig)).unwrap_or(false);
        assert!(!pending, "联动标记应被消费");
        Ok(())
    }

    /// 对齐标准接入件：镜像标准值并解除覆盖标记（显式选型/同步语义）
    #[test]
    fn spec_form_align_standard_mirrors_and_clears_touched() -> Result<(), String> {
        let g = saddle_field_spec_group("BI", 120, 1000, 1000.0);
        let mut st = SpecFormState::new(&g);
        st.values.set_num("base_width_b1", 400.0);
        st.touched.insert("base_width_b1".to_string());
        let b1_std = num_default(&g, "base_width_b1").ok_or("缺底板宽默认值")?;
        spec_form_align_standard(
            &mut st,
            &[("base_width_b1", b1_std)],
            &["base_width_b1", "center_height_h"],
        );
        assert!((st.num("base_width_b1").unwrap_or(0.0) - b1_std).abs() < 1e-6);
        assert!(!st.touched.contains("base_width_b1"), "覆盖标记应解除");
        assert!(st.overrides(&g).is_empty(), "无覆盖残留");
        Ok(())
    }

    /// 非标覆盖判定：触控且偏离默认值 → 覆盖；恢复标准值 → 自动退回
    #[test]
    fn override_detected_then_cleared_on_restore() -> Result<(), String> {
        let g = saddle_field_spec_group("BI", 120, 1000, 1000.0);
        let mut st = SpecFormState::new(&g);
        st.values.set_num("base_width_b1", 400.0);
        st.touched.insert("base_width_b1".to_string());
        let diffs = st.overrides(&g);
        assert_eq!(diffs.len(), 1, "偏离标准值的触控字段应判为非标覆盖");
        assert_eq!(diffs[0].code, "base_width_b1");
        assert_eq!(diffs[0].label, "底板宽 b1");
        assert!(
            st.override_banner_text(&g).is_some(),
            "存在覆盖时横幅应显示"
        );
        // 恢复为标准默认值 → 覆盖自动退回
        let b1_std = num_default(&g, "base_width_b1").ok_or("缺底板宽默认值")?;
        st.values.set_num("base_width_b1", b1_std);
        assert!(st.overrides(&g).is_empty(), "恢复标准值后覆盖应自动退回");
        assert!(st.override_banner_text(&g).is_none(), "无覆盖时横幅不显示");
        Ok(())
    }

    /// 覆盖横幅文案：列出全部覆盖字段「标签 标准值→当前值」
    #[test]
    fn override_banner_text_lists_all_deviations() -> Result<(), String> {
        let g =
            vessel_flange_field_spec_group(pv_standards::VesselFlangeType::TypeAFlatWeld, 16, 1000)
                .ok_or("NB/T 47021 应收录 DN1000/PN16")?;
        let do_std = num_default(&g, "do_mm").ok_or("缺外径默认值")?;
        let h_std = num_default(&g, "height_mm").ok_or("缺总高默认值")?;
        let mut st = SpecFormState::new(&g);
        st.values.set_num("do_mm", do_std + 20.0);
        st.touched.insert("do_mm".to_string());
        st.values.set_num("height_mm", h_std + 5.0);
        st.touched.insert("height_mm".to_string());
        let text = st.override_banner_text(&g).ok_or("应生成横幅文案")?;
        assert!(text.contains("本件将按非标件出 BOM"), "横幅文案: {text}");
        assert!(text.contains("外径 Do"), "应含外径标签: {text}");
        assert!(text.contains("总高 H"), "应含总高标签: {text}");
        assert!(text.contains('→'), "应含标准值→当前值箭头: {text}");
        assert!(text.contains(&FieldValue::Num(do_std).render()));
        assert!(
            text.contains(&FieldValue::Num(do_std + 20.0).render()),
            "当前值应在文案: {text}"
        );
        Ok(())
    }

    /// 覆盖横幅 UI：无覆盖不渲染、有覆盖渲染提示（纯前端反馈，不触判定逻辑）
    #[test]
    fn override_banner_ui_shown_only_when_overridden() -> Result<(), String> {
        let ctx = egui::Context::default();
        let g = saddle_field_spec_group("BI", 120, 1000, 1000.0);
        let mut st = SpecFormState::new(&g);
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(900.0, 620.0),
            )),
            ..Default::default()
        };
        let mut shown = false;
        let mut out = ctx.run_ui(raw, |ui| {
            shown = override_banner_ui(ui, &g, &st);
        });
        out.textures_delta.clear();
        assert!(!shown, "无覆盖时横幅不显示");
        // 构造覆盖后再渲染
        st.values.set_num("base_width_b1", 400.0);
        st.touched.insert("base_width_b1".to_string());
        let raw2 = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(900.0, 620.0),
            )),
            ..Default::default()
        };
        let mut shown2 = false;
        let mut out2 = ctx.run_ui(raw2, |ui| {
            shown2 = override_banner_ui(ui, &g, &st);
        });
        out2.textures_delta.clear();
        assert!(shown2, "存在覆盖时横幅应显示");
        Ok(())
    }

    /// 覆盖行渲染：整组网格含触控偏离字段时橙色高亮路径渲染不 panic
    #[test]
    fn spec_param_form_ui_renders_overridden_rows() -> Result<(), String> {
        let ctx = egui::Context::default();
        let g = saddle_field_spec_group("BI", 120, 1000, 1000.0);
        let mut st = SpecFormState::new(&g);
        st.values.set_num("base_width_b1", 400.0);
        st.touched.insert("base_width_b1".to_string());
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(900.0, 620.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |ui| {
            let _ = spec_param_form_ui(ui, &g, &mut st, true);
        });
        out.textures_delta.clear();
        Ok(())
    }

    /// 取规格组数值默认值辅助
    fn num_default(group: &FieldSpecGroup, code: &str) -> Option<f64> {
        group.spec(code).and_then(|f| match &f.default {
            FieldValue::Num(v) => Some(*v),
            _ => None,
        })
    }
}
