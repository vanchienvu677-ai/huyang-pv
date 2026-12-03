//! 多实体 `.step` / `.stp` 导入识别与批量收编模态弹窗

use crate::PvStudioApp;
use egui::{Color32, RichText, ScrollArea};
use pv_engine::step_adopt::{
    StepAdoptChoice, StepCandidateInfo, adopt_step_candidates, inspect_step_file_candidates,
};
use pv_model::NodeId;
use pv_ui_kit::theme;
use std::path::Path;

/// STEP 多体识别收编弹窗运行时状态
#[derive(Debug, Default)]
pub struct StepImportDialogState {
    pub open: bool,
    pub path: String,
    pub rows: Vec<(bool, f64, bool, StepCandidateInfo)>,
    pub failures: Vec<String>,
    pub parent_main_id: Option<NodeId>,
    pub error: Option<String>,
}

/// 打开并立即分析指定 `.step` / `.stp` 文件中的所有可编辑 B-Rep 实体
pub fn open_step_import_dialog(app: &mut PvStudioApp, raw_path: &str) {
    let trimmed = raw_path.trim().trim_matches('"').trim_matches('\'');
    if trimmed.is_empty() {
        return;
    }
    let default_parent = app.engine.current().and_then(|t| {
        t.selected_node
            .filter(|id| t.doc.find_main(*id).is_some())
            .or_else(|| {
                t.doc
                    .assemblies
                    .first()
                    .and_then(|a| a.main_chain.first().map(|m| m.id))
            })
    });

    let mut st = StepImportDialogState {
        open: true,
        path: trimmed.to_string(),
        rows: Vec::new(),
        failures: Vec::new(),
        parent_main_id: default_parent,
        error: None,
    };
    match inspect_step_file_candidates(Path::new(trimmed)) {
        Ok((cands, fails)) => {
            st.failures = fails;
            st.rows = cands.into_iter().map(|c| (true, 1.0, false, c)).collect();
            if st.rows.is_empty() {
                st.error =
                    Some("未在 STEP 文件中识别到有效的可编辑实体（SolidCore B-Rep）".to_string());
            }
        }
        Err(e) => {
            st.error = Some(e);
        }
    }
    app.dialogs.step_import = st;
}

/// 渲染「多体 STEP 识别与收编」弹窗
pub fn show_step_import_modal(app: &mut PvStudioApp, ctx: &egui::Context) {
    if !app.dialogs.step_import.open {
        return;
    }
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        app.dialogs.step_import.open = false;
        return;
    }

    let main_options: Vec<(NodeId, String)> = app
        .engine
        .current()
        .map(|t| {
            t.doc
                .assemblies
                .iter()
                .flat_map(|a| a.main_chain.iter().map(|m| (m.id, m.name.clone())))
                .collect()
        })
        .unwrap_or_default();

    let mut keep_open = true;
    let mut trigger_adopt = false;
    let mut trigger_cancel = false;
    let mut st = std::mem::take(&mut app.dialogs.step_import);
    let footer_stats = std::cell::Cell::new((0_usize, false));

    crate::dialog_helpers::cad_modal_dialog(
        ctx,
        "pv_dlg_step_import_adopt",
        "STEP 装配体识别与结构收编",
        [590.0, 440.0],
        &mut keep_open,
        |ui| {
            ui.label(
                RichText::new(format!("源文件：{}", st.path))
                    .size(10.5)
                    .color(theme::TEXT_SECONDARY),
            );
            if let Some(err) = &st.error {
                ui.add_space(6.0);
                ui.label(RichText::new(err).color(Color32::from_rgb(186, 54, 48)));
                return;
            }
            if !st.failures.is_empty() {
                ui.add_space(3.0);
                ui.label(
                    RichText::new(format!(
                        "提示：有 {} 个原始实体未通过 B-Rep 拓扑校验：{}",
                        st.failures.len(),
                        st.failures.first().map(String::as_str).unwrap_or("")
                    ))
                    .size(9.8)
                    .color(Color32::from_rgb(168, 92, 16)),
                );
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("收编挂载目标主件:");
                let sel_txt = st
                    .parent_main_id
                    .and_then(|pid| main_options.iter().find(|(id, _)| *id == pid))
                    .map_or("请选择主壳体", |(_, n)| n.as_str());
                egui::ComboBox::from_id_salt("pv_step_parent_main_cb")
                    .selected_text(sel_txt)
                    .width(220.0)
                    .show_ui(ui, |ui| {
                        for (id, name) in &main_options {
                            ui.selectable_value(&mut st.parent_main_id, Some(*id), name);
                        }
                    });
                if ui.small_button("全选").clicked() {
                    for (chk, _, _, _) in &mut st.rows {
                        *chk = true;
                    }
                }
                if ui.small_button("全不选").clicked() {
                    for (chk, _, _, _) in &mut st.rows {
                        *chk = false;
                    }
                }
            });
            ui.add_space(6.0);

            ScrollArea::vertical()
                .max_height(260.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    for (idx, (checked, scale, purchased, cand)) in st.rows.iter_mut().enumerate() {
                        ui.horizontal(|ui| {
                            ui.checkbox(checked, "");
                            ui.label(
                                RichText::new(format!("#{} {}", idx + 1, cand.name))
                                    .strong()
                                    .size(10.8),
                            );
                            ui.label(
                                RichText::new(format!("[{}]", cand.role.label()))
                                    .size(10.0)
                                    .color(theme::ACCENT_BLUE),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{:.0}×{:.0}×{:.0} mm · {} 面",
                                    cand.size_mm[0],
                                    cand.size_mm[1],
                                    cand.size_mm[2],
                                    cand.face_count
                                ))
                                .size(9.8)
                                .color(theme::TEXT_MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    ui.checkbox(purchased, "外购");
                                    ui.add(
                                        egui::DragValue::new(scale)
                                            .range(0.001..=1000.0)
                                            .speed(0.5)
                                            .suffix("×"),
                                    );
                                },
                            );
                        });
                        ui.separator();
                    }
                });
            let checked_cnt = st.rows.iter().filter(|(c, ..)| *c).count();
            footer_stats.set((checked_cnt, st.parent_main_id.is_some()));
        },
        |ui| {
            let (checked_cnt, parent_ready) = footer_stats.get();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "已勾选 {checked_cnt} 个实体（单事务入库，支持 Ctrl+Z 撤销）"
                    ))
                    .size(10.0)
                    .color(theme::TEXT_MUTED),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("取消").clicked() {
                        trigger_cancel = true;
                    }
                    let can_ok = checked_cnt > 0 && parent_ready;
                    if ui
                        .add_enabled(
                            can_ok,
                            egui::Button::new(RichText::new("批量收编入模").color(Color32::WHITE))
                                .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        trigger_adopt = true;
                    }
                });
            });
            false
        },
    );
    app.dialogs.step_import = st;

    if !keep_open || trigger_cancel {
        app.dialogs.step_import.open = false;
        return;
    }
    if trigger_adopt {
        if !app.can_mutate_geometry("收编 STEP 装配体") {
            return;
        }
        let parent_id = match app.dialogs.step_import.parent_main_id {
            Some(id) => id,
            None => return,
        };
        let src = app.dialogs.step_import.path.clone();
        let choices: Vec<StepAdoptChoice> = app
            .dialogs
            .step_import
            .rows
            .iter()
            .filter(|(c, ..)| *c)
            .map(|(_, scale, purchased, info)| StepAdoptChoice {
                name: info.name.clone(),
                brep_record_json: info.brep_record_json.clone(),
                source_file: src.clone(),
                scale: *scale,
                is_purchased: *purchased,
            })
            .collect();
        match adopt_step_candidates(&mut app.engine, parent_id, &choices) {
            Ok(cnt) => {
                app.engine.status_message = format!("已成功收编 {cnt} 个 STEP 实体进入结构树");
                app.dialogs.step_import.open = false;
            }
            Err(e) => {
                app.dialogs.step_import.error = Some(e);
            }
        }
    }
}
