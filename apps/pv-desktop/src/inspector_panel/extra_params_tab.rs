//! 右侧属性栏「附加/用户」子页签（1:1 对齐高惠 `附加参数` 与 `用户数据` + 来源只读溯源）

use super::properties::{
    PROP_CUSTOM_ROW_H, cad_prop_grid, glossary_custom_row, glossary_prop_row, key_col_width,
    track_field_hover,
};
use crate::PvStudioApp;
use egui::{Color32, Frame, Margin, RichText, Ui};
use pv_engine::EngineCommand;
use pv_model::ProjectMeta;
use std::collections::BTreeMap;

/// 用户自定义属性键统一前缀（与内部 JSON 状态键 `__clad.*` / `__dcond.*` 等彻底隔离）
const USER_PARAM_PREFIX: &str = "__user.";

/// 附加/用户草稿态（挂于 `egui` 内存缓存，按文档页签与场景修订号自动失效）
#[derive(Clone, Debug, Default)]
struct ExtraUserDraft {
    tab_uid: u64,
    revision: u64,
    values: BTreeMap<String, String>,
    new_extra_key: String,
    new_extra_val: String,
    new_user_key: String,
    new_user_val: String,
}

fn is_internal_or_source_key(key: &str) -> bool {
    key.starts_with("__") || key.starts_with("GHPV.")
}

fn load_draft(
    ctx: &Ui,
    tab_uid: u64,
    rev: u64,
    source: &BTreeMap<String, String>,
) -> ExtraUserDraft {
    let id = egui::Id::NULL.with("pv_extra_user_tab_draft");
    ctx.ctx().data_mut(|d| {
        if let Some(existing) = d.get_temp::<ExtraUserDraft>(id)
            && existing.tab_uid == tab_uid
            && existing.revision == rev
        {
            return existing;
        }
        let fresh = ExtraUserDraft {
            tab_uid,
            revision: rev,
            values: source.clone(),
            ..Default::default()
        };
        d.insert_temp(id, fresh.clone());
        fresh
    })
}

fn store_draft(ui: &Ui, draft: ExtraUserDraft) {
    let id = egui::Id::NULL.with("pv_extra_user_tab_draft");
    ui.ctx().data_mut(|d| d.insert_temp(id, draft));
}

fn clear_draft(ui: &Ui) {
    let id = egui::Id::NULL.with("pv_extra_user_tab_draft");
    ui.ctx().data_mut(|d| d.remove::<ExtraUserDraft>(id));
}

/// 渲染「附加/用户」子页签，支持标准 14 项工程附加参数、任意新增扩展参数及用户自定义数据管理
pub(super) fn render_extra_user_tab(
    app: &mut PvStudioApp,
    ui: &mut Ui,
    active_hint_key: Option<&str>,
    hovered_hint: &mut Option<(String, String)>,
) {
    let Some(tab) = app.engine.current() else {
        return;
    };
    let tab_uid = tab.tab_uid;
    let rev = tab.scene.revision;
    let original_meta = tab.doc.meta.clone();
    let mut draft = load_draft(ui, tab_uid, rev, &original_meta.extra_params);
    let mut commit_meta = false;

    let input_w = (ui.available_width() - key_col_width(ui.available_width(), ui.ctx()) - 36.0)
        .clamp(80.0, 175.0);

    // 1. 工程附加参数区
    Frame::new()
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("工程附加参数 (载荷 / 焊接 / 检验)")
                        .size(11.0)
                        .family(theme_semibold())
                        .color(pv_ui_kit::theme::TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .small_button("补全默认14项")
                        .on_hover_text(
                            "将缺失的标准工程载荷/焊检参数按行业默认模板一键补齐（不覆盖已有值）",
                        )
                        .clicked()
                    {
                        for (k, v) in ProjectMeta::default_engineering_extra_params() {
                            draft.values.entry(k).or_insert(v);
                        }
                        commit_meta = true;
                    }
                });
            });
        });

    let eng_keys: Vec<String> = draft
        .values
        .keys()
        .filter(|k| !is_internal_or_source_key(k))
        .cloned()
        .collect();

    if eng_keys.is_empty() {
        Frame::new()
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("暂无公开工程附加参数，可点击右侧「补全默认14项」或下方新增。")
                        .size(10.5)
                        .color(pv_ui_kit::theme::TEXT_MUTED),
                );
            });
    } else {
        cad_prop_grid(ui, ("pv_extra_eng_grid", tab_uid), |ui| {
            for k in &eng_keys {
                let mut val = draft.values.get(k).cloned().unwrap_or_default();
                let mut remove_key = false;
                glossary_custom_row(
                    ui,
                    k,
                    PROP_CUSTOM_ROW_H,
                    active_hint_key,
                    hovered_hint,
                    |ui, hovered_hint| {
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut val)
                                .desired_width((input_w - 22.0).max(60.0)),
                        );
                        track_field_hover(&r, k, hovered_hint);
                        if r.changed() {
                            draft.values.insert(k.clone(), val.clone());
                        }
                        if r.lost_focus() {
                            commit_meta = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("×")
                                        .size(10.5)
                                        .color(Color32::from_rgb(180, 62, 62)),
                                )
                                .frame(false),
                            )
                            .on_hover_text("移除此附加参数")
                            .clicked()
                        {
                            remove_key = true;
                        }
                    },
                );
                if remove_key {
                    draft.values.remove(k);
                    commit_meta = true;
                }
            }
        });
    }

    // 新增工程附加键工具条
    Frame::new()
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut draft.new_extra_key)
                        .hint_text("新附加键名")
                        .desired_width(82.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut draft.new_extra_val)
                        .hint_text("参数值")
                        .desired_width((ui.available_width() - 52.0).max(60.0)),
                );
                if ui.small_button("添加").clicked() {
                    let nk = draft.new_extra_key.trim().to_string();
                    if !nk.is_empty() && !is_internal_or_source_key(&nk) {
                        draft
                            .values
                            .insert(nk, draft.new_extra_val.trim().to_string());
                        draft.new_extra_key.clear();
                        draft.new_extra_val.clear();
                        commit_meta = true;
                    }
                }
            });
        });

    ui.add_space(6.0);

    // 2. 用户自定义数据区（1:1 对齐高惠 `用户数据` 页签）
    Frame::new()
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.label(
                RichText::new("用户自定义数据 (图号 / 合同 / 特殊要求)")
                    .size(11.0)
                    .family(theme_semibold())
                    .color(pv_ui_kit::theme::TEXT_PRIMARY),
            );
        });

    let user_keys: Vec<String> = draft
        .values
        .keys()
        .filter(|k| k.starts_with(USER_PARAM_PREFIX))
        .cloned()
        .collect();

    if user_keys.is_empty() {
        Frame::new()
            .inner_margin(Margin::symmetric(8, 2))
            .show(ui, |ui| {
                ui.label(
                    RichText::new("暂无用户自定义条目，可在下方输入自定义属性名与内容添加。")
                        .size(10.5)
                        .color(pv_ui_kit::theme::TEXT_MUTED),
                );
            });
    } else {
        cad_prop_grid(ui, ("pv_user_custom_grid", tab_uid), |ui| {
            for full_key in &user_keys {
                let short_key = full_key
                    .strip_prefix(USER_PARAM_PREFIX)
                    .unwrap_or(full_key.as_str());
                let mut val = draft.values.get(full_key).cloned().unwrap_or_default();
                let mut remove_key = false;
                glossary_custom_row(
                    ui,
                    short_key,
                    PROP_CUSTOM_ROW_H,
                    active_hint_key,
                    hovered_hint,
                    |ui, hovered_hint| {
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut val)
                                .desired_width((input_w - 22.0).max(60.0)),
                        );
                        track_field_hover(&r, short_key, hovered_hint);
                        if r.changed() {
                            draft.values.insert(full_key.clone(), val.clone());
                        }
                        if r.lost_focus() {
                            commit_meta = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("×")
                                        .size(10.5)
                                        .color(Color32::from_rgb(180, 62, 62)),
                                )
                                .frame(false),
                            )
                            .on_hover_text("删除此用户自定义数据")
                            .clicked()
                        {
                            remove_key = true;
                        }
                    },
                );
                if remove_key {
                    draft.values.remove(full_key);
                    commit_meta = true;
                }
            }
        });
    }

    Frame::new()
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut draft.new_user_key)
                        .hint_text("自定义字段名")
                        .desired_width(82.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut draft.new_user_val)
                        .hint_text("自定义值")
                        .desired_width((ui.available_width() - 52.0).max(60.0)),
                );
                if ui.small_button("新增").clicked() {
                    let uk = draft.new_user_key.trim();
                    if !uk.is_empty() {
                        draft.values.insert(
                            format!("{USER_PARAM_PREFIX}{uk}"),
                            draft.new_user_val.trim().to_string(),
                        );
                        draft.new_user_key.clear();
                        draft.new_user_val.clear();
                        commit_meta = true;
                    }
                }
            });
        });

    // 3. `.ghpv` 来源元数据只读溯源区（若有）
    let source_keys: Vec<(String, String)> = draft
        .values
        .iter()
        .filter(|(k, _)| k.starts_with("GHPV."))
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    if !source_keys.is_empty() {
        ui.add_space(6.0);
        Frame::new()
            .inner_margin(Margin::symmetric(8, 2))
            .show(ui, |ui| {
                egui::CollapsingHeader::new(
                    RichText::new(format!("工程包来源追溯信息 ({})", source_keys.len()))
                        .size(10.8)
                        .color(pv_ui_kit::theme::TEXT_SECONDARY),
                )
                .id_salt(("pv_ghpv_trace_hdr", tab_uid))
                .default_open(false)
                .show(ui, |ui| {
                    cad_prop_grid(ui, ("pv_ghpv_trace_grid", tab_uid), |ui| {
                        for (k, v) in &source_keys {
                            let label = k.strip_prefix("GHPV.").unwrap_or(k.as_str());
                            glossary_prop_row(ui, label, v, active_hint_key, hovered_hint);
                        }
                    });
                });
            });
    }

    // 统一落盘提交或保留草稿
    if commit_meta && draft.values != original_meta.extra_params {
        if app.can_mutate_geometry("修改工程附加参数或用户数据") {
            let mut next_meta = original_meta;
            next_meta.extra_params = draft.values;
            app.engine
                .dispatch(EngineCommand::UpdateProjectMeta { meta: next_meta });
            clear_draft(ui);
        }
    } else {
        store_draft(ui, draft);
    }
}

fn theme_semibold() -> egui::FontFamily {
    pv_ui_kit::theme::semibold_family()
}
