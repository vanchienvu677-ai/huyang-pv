//! 右侧属性面板「报价 / 制造 / 批注」三联页签

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Grid, Margin, RichText, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_model::{LiningKind, MfgStage, WorkMode};
use pv_ui_kit::{prop_row, theme};

/// 湖阳工业 8 大特种防腐内衬配方 + 14 列实时联动报价
pub(super) fn render_lining_quote_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    let Some(tab) = app.engine.current() else {
        return;
    };
    let mut lining = tab.doc.lining.clone();
    let orig = lining.clone();
    let s = tab.scene.summary.clone();

    ui.label(
        RichText::new("8 大特种防腐内衬配置")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.add_space(4.0);

    let panel_avail = ui.available_width();
    let combo_w = (panel_avail - 108.0).clamp(96.0, 142.0);
    Grid::new("lining_form_grid")
        .num_columns(2)
        .spacing([6.0, 4.0])
        .show(ui, |ui| {
            ui.label("防腐内衬工艺:");
            egui::ComboBox::from_id_salt("lining_kind_combo")
                .width(combo_w)
                .selected_text(lining.kind.label())
                .show_ui(ui, |ui| {
                    for k in LiningKind::ALL {
                        if ui
                            .selectable_value(&mut lining.kind, k, k.label())
                            .clicked()
                        {
                            if k == LiningKind::None {
                                lining.thickness_mm = 0.0;
                                lining.vent_hole = false;
                                lining.extend_bolts = false;
                            } else {
                                if lining.thickness_mm < 1.0 {
                                    lining.thickness_mm = 4.0;
                                    lining.spark_test_kv = 15.0;
                                    lining.extend_bolts = true;
                                }
                                if k == LiningKind::GlassFlake {
                                    lining.vent_hole = false;
                                }
                            }
                        }
                    }
                });
            ui.end_row();

            ui.label("内衬厚度 (mm):");
            ui.add(
                egui::DragValue::new(&mut lining.thickness_mm)
                    .range(0.0..=20.0)
                    .speed(0.5),
            );
            ui.end_row();

            ui.label("电火花电压 (kV):");
            ui.add(
                egui::DragValue::new(&mut lining.spark_test_kv)
                    .range(0.0..=30.0)
                    .speed(0.5),
            );
            ui.end_row();

            ui.label("通气检漏孔:");
            if lining.kind == LiningKind::GlassFlake {
                lining.vent_hole = false;
                ui.label(
                    RichText::new("红线禁开孔（玻璃鳞片免负压）")
                        .size(11.0)
                        .color(Color32::from_rgb(198, 52, 52)),
                );
            } else {
                ui.checkbox(&mut lining.vent_hole, "开设 Φ6 通气/检漏孔（选配）")
                    .on_hover_text(
                        "衬塑/衬氟管件按 HG/T 20538-2016 设置，设备壳体按设计条件或工艺要求选用",
                    );
            }
            ui.end_row();

            ui.label("法兰螺栓联动:");
            ui.checkbox(&mut lining.extend_bolts, "翻边自动加长螺栓");
            ui.end_row();
        });

    // 标准件查表代号与报价代号用途不同，统一取 LiningKind::standards_code()
    if let Some(code) = lining.kind.standards_code()
        && let Some(vb) = pv_standards::StandardsCatalog::find_vent_hole_boss(code)
    {
        ui.add_space(3.0);
        let (tip_color, tip_text) = if vb.vent_hole_allowed {
            (
                theme::TEXT_SECONDARY,
                format!(
                    "通气孔选配参考（管件见 HG/T 20538-2016）：{} | {}",
                    vb.boss_spec, vb.spacing_rule
                ),
            )
        } else {
            (
                Color32::from_rgb(198, 52, 52),
                format!("通气孔红线：{} | {}", vb.boss_spec, vb.spacing_rule),
            )
        };
        ui.label(RichText::new(tip_text).size(10.3).color(tip_color));
    }

    if lining != orig {
        app.engine.dispatch(EngineCommand::UpdateLining { lining });
    }

    let cached_quote = app.engine.current().and_then(|t| t.quote_cache.clone());
    let mut trigger_quote = false;

    ui.add_space(6.0);
    ui.separator();
    ui.add_space(3.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(if cached_quote.is_some() {
                "14 列精确联动报价"
            } else {
                "快速参考估价（未核算14列）"
            })
            .size(12.0)
            .strong()
            .color(if cached_quote.is_some() {
                theme::ACCENT_DARK
            } else {
                theme::TEXT_PRIMARY
            }),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("核算14列").clicked() {
                trigger_quote = true;
            }
        });
    });
    ui.add_space(3.0);

    Grid::new("quote_summary_grid")
        .num_columns(2)
        .striped(true)
        .spacing([6.0, 3.0])
        .min_col_width(92.0)
        .show(ui, |ui| {
            prop_row(
                ui,
                "金属净重 / 下料重",
                &format!("{:.1} / {:.1} kg", s.dry_weight_kg, s.dry_weight_kg / 0.85),
            );
            prop_row(
                ui,
                "内衬总面积",
                &format!("{:.2} m²", s.total_inner_area_m2),
            );
            prop_row(ui, "内衬估算重", &format!("{:.1} kg", s.lining_weight_kg));
            prop_row(
                ui,
                "外壁涂装面积",
                &format!("{:.2} m²", s.total_outer_area_m2),
            );
            if let Some(q) = &cached_quote {
                let c = &q.columns;
                prop_row(ui, "01列 主材费", &format!("¥{:.2}", c.col01_main_material));
                prop_row(
                    ui,
                    "03列 特种防腐费",
                    &format!("¥{:.2}", c.col03_lining_cost),
                );
                prop_row(
                    ui,
                    "09列 表面涂装费",
                    &format!("¥{:.2}", c.col09_surface_coating),
                );
                prop_row(
                    ui,
                    "12列 不含税成本",
                    &format!("¥{:.2}", c.col12_total_cost),
                );
                prop_row(
                    ui,
                    "14列 含税总报价",
                    &format!(
                        "¥{:.2} ({:.2} 万元)",
                        c.col14_display_cents(),
                        c.col14_display_cents() / 10_000.0
                    ),
                );
            } else {
                let steel_cost = (s.dry_weight_kg / 0.85) * 6.8;
                let lining_cost = s.total_inner_area_m2 * orig.kind.default_price_cny_m2();
                let paint_cost = s.total_outer_area_m2 * 50.0;
                prop_row(ui, "主材费参考估算", &format!("¥{steel_cost:.0}"));
                prop_row(ui, "防腐费参考估算", &format!("¥{lining_cost:.0}"));
                prop_row(ui, "涂装费参考估算", &format!("¥{paint_cost:.0}"));
                prop_row(
                    ui,
                    "参考估价(仅估算)",
                    &format!(
                        "¥{:.0} ({:.2} 万元)",
                        s.estimated_quote_cny,
                        s.estimated_quote_cny / 10_000.0
                    ),
                );
            }
        });

    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button("14 列报价单 & 单价表...").clicked() {
            app.open_quote14_dialog();
        }
        if ui.button("BOM 明细表...").clicked() {
            app.open_bom_dialog();
        }
    });

    if trigger_quote {
        app.engine.dispatch(EngineCommand::ComputeQuote {
            profile_override: None,
        });
    }
}

/// GHPV View 智能车间制造报工面板
pub(super) fn render_workshop_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    let mut stage_cmd: Option<(u64, MfgStage)> = None;
    let mut mfg_update: Option<(u64, pv_model::MfgStatus)> = None;
    let mut toggle_mode = false;

    if let Some(tab) = app.engine.current() {
        let (done, total) = tab.doc.workshop_progress();
        let ratio = if total > 0 {
            done as f32 / total as f32
        } else {
            0.0
        };

        Frame::new()
            .fill(Color32::from_rgb(238, 250, 242))
            .stroke(Stroke::new(1.0, theme::WORKSHOP_GREEN))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "整机完工进度：{done} / {total} 件 ({:.1}%)",
                        ratio * 100.0
                    ))
                    .size(12.5)
                    .strong()
                    .color(Color32::from_rgb(16, 122, 54)),
                );
                ui.add(egui::ProgressBar::new(ratio).fill(theme::WORKSHOP_GREEN));
                if tab.doc.work_mode != WorkMode::Workshop
                    && ui.button("切换 3D 视口至车间变绿看板模式").clicked()
                {
                    toggle_mode = true;
                }
            });

        ui.add_space(8.0);
        if let Some(sel_id) = tab.selected_node {
            let cur = tab
                .doc
                .find_main(sel_id)
                .map(|m| (m.name.clone(), m.mfg.clone()))
                .or_else(|| {
                    tab.doc
                        .find_attachment(sel_id)
                        .map(|a| (a.name.clone(), a.mfg.clone()))
                });

            if let Some((name, mfg)) = cur {
                ui.label(
                    RichText::new(format!("当前报工构件：{name}"))
                        .size(12.0)
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                ui.add_space(4.0);
                let mut stage = mfg.stage;
                for st in MfgStage::ALL {
                    if ui.radio_value(&mut stage, st, st.label()).clicked() {
                        stage_cmd = Some((sel_id, st));
                    }
                }
                ui.add_space(6.0);
                if ui
                    .add_sized(
                        [ui.available_width(), 28.0],
                        egui::Button::new(
                            RichText::new("✓ 确认本构件完工（3D 变翠绿）")
                                .size(12.0)
                                .color(Color32::WHITE),
                        )
                        .fill(theme::WORKSHOP_GREEN),
                    )
                    .clicked()
                {
                    stage_cmd = Some((sel_id, MfgStage::Completed));
                }
                ui.add_space(6.0);
                let mut edit_mfg = mfg;
                let mut mfg_changed = false;
                let mfg_w = (ui.available_width() - 102.0).clamp(96.0, 260.0);
                Grid::new("mfg_meta_grid")
                    .num_columns(2)
                    .striped(true)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("负责班组")
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut edit_mfg.operator)
                                    .hint_text("输入班组/焊工号...")
                                    .desired_width(mfg_w),
                            )
                            .changed()
                        {
                            mfg_changed = true;
                        }
                        ui.end_row();

                        ui.label(
                            RichText::new("炉批号追溯")
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut edit_mfg.heat_no)
                                    .hint_text("输入钢板/锻件炉批号...")
                                    .desired_width(mfg_w),
                            )
                            .changed()
                        {
                            mfg_changed = true;
                        }
                        ui.end_row();

                        ui.label(
                            RichText::new("检验备注")
                                .size(12.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut edit_mfg.remark)
                                    .hint_text("RT/PT/水压检验记录...")
                                    .desired_width(mfg_w),
                            )
                            .changed()
                        {
                            mfg_changed = true;
                        }
                        ui.end_row();
                    });
                if mfg_changed {
                    mfg_update = Some((sel_id, edit_mfg));
                }
            }
        } else {
            ui.label(
                RichText::new("请在左侧元件树或 3D 视口单击任意零部件进行扫码/报工登记")
                    .size(11.5)
                    .color(theme::TEXT_MUTED),
            );
        }
    }

    if toggle_mode {
        app.engine.dispatch(EngineCommand::SetWorkMode {
            mode: WorkMode::Workshop,
        });
    }
    if let Some((id, stage)) = stage_cmd {
        app.engine
            .dispatch(EngineCommand::SetMfgStage { node_id: id, stage });
    }
    if let Some((id, mfg)) = mfg_update {
        app.engine
            .dispatch(EngineCommand::UpdateMfgStatus { node_id: id, mfg });
    }
}

/// 3D 审图批注 + SolidCraft 命名检查点快照
pub(super) fn render_notes_checkpoints_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    let mut cmds = Vec::new();
    ui.label(
        RichText::new("命名方案快照")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.checkpoint_draft)
                .desired_width(ui.available_width() - 78.0),
        );
        if ui.button("保存快照").clicked() && !app.checkpoint_draft.trim().is_empty() {
            cmds.push(EngineCommand::SaveCheckpoint {
                label: app.checkpoint_draft.trim().to_string(),
            });
        }
    });
    if let Some(tab) = app.engine.current() {
        for (idx, cp) in tab.doc.checkpoints.iter().enumerate() {
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("★ {}", cp.label)).size(11.5));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("恢复").clicked() {
                        cmds.push(EngineCommand::RestoreCheckpoint { index: idx });
                    }
                });
            });
        }
        if tab.doc.checkpoints.is_empty() {
            ui.label(
                RichText::new("暂无快照，改方案前可随时一键留档对比")
                    .size(11.0)
                    .color(theme::TEXT_MUTED),
            );
        }
    }

    ui.add_space(10.0);
    ui.separator();
    ui.add_space(4.0);
    ui.label(
        RichText::new("三维审图批注便签")
            .size(12.0)
            .strong()
            .color(theme::TEXT_PRIMARY),
    );
    if let Some(tab) = app.engine.current_mut() {
        ui.checkbox(
            &mut tab.viewport.show_review_notes,
            "在 3D 视口叠加显示审图批注气泡",
        );
    }
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.note_draft)
                .hint_text("输入校核意见或工艺要求...")
                .desired_width(ui.available_width() - 56.0),
        );
        if ui.button("添加").clicked() && !app.note_draft.trim().is_empty() {
            let target = app.engine.current().and_then(|t| t.selected_node);
            cmds.push(EngineCommand::AddReviewNote {
                target_node: target,
                author: "设计师".to_string(),
                content: app.note_draft.trim().to_string(),
            });
            app.note_draft.clear();
        }
    });
    ui.add_space(4.0);
    let mut focus_node: Option<u64> = None;
    let mut trial_req: Option<(u64, Option<u64>, String)> = None;
    if let Some(tab) = app.engine.current() {
        for note in &tab.doc.notes {
            Frame::new()
                .fill(if note.resolved {
                    Color32::from_rgb(242, 249, 244)
                } else {
                    Color32::from_rgb(255, 251, 240)
                })
                .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("#{} {}", note.id, note.author))
                                .size(11.0)
                                .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button(if note.resolved {
                                    "已销项"
                                } else {
                                    "待处理"
                                })
                                .clicked()
                            {
                                cmds.push(EngineCommand::ToggleNoteResolved { note_id: note.id });
                            }
                            if !note.resolved
                                && ui
                                    .small_button("AI 试改")
                                    .on_hover_text(
                                        "自动打改前快照并带入 AI 面板试改，满意后可采纳或一键还原",
                                    )
                                    .clicked()
                            {
                                trial_req = Some((note.id, note.target_node, note.content.clone()));
                            }
                            if let Some(tid) = note.target_node
                                && ui
                                    .small_button("定位")
                                    .on_hover_text("在树与3D视口选中并聚焦关联构件")
                                    .clicked()
                            {
                                focus_node = Some(tid);
                            }
                        });
                    });
                    ui.label(
                        RichText::new(&note.content)
                            .size(11.5)
                            .color(theme::TEXT_SECONDARY),
                    );
                });
            ui.add_space(3.0);
        }
    }

    if let Some(tid) = focus_node {
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = Some(tid);
        }
        app.engine.fit_selected_node();
    }
    for c in cmds {
        app.engine.dispatch(c);
    }
    if let Some((nid, tid, content)) = trial_req {
        app.begin_ai_trial_for_note(Some(nid), tid, content);
    }
}
