//! 左侧元件树面板（1:1 复刻 GHPV V2.1 `+ 加装配点` / 按名称搜索 / 多级装配树 / 右键菜单）

use crate::HuyangPvApp;
use egui::{Color32, Frame, Margin, RichText, ScrollArea, Ui};
use pv_engine::EngineCommand;
use pv_model::{MfgStage, NodeId, Orientation, WorkMode};
use pv_ui_kit::theme;

/// 绘制左侧元件树面板
pub fn show_tree_panel(app: &mut HuyangPvApp, ui: &mut Ui) {
    // 面板标题栏（含一键收起按钮）
    Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("元件树 / 模型结构")
                        .size(12.5)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                let node_cnt = app.engine.current().map(|t| t.doc.total_node_count());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("×").size(13.0).color(theme::TEXT_MUTED),
                            )
                            .frame(false),
                        )
                        .on_hover_text("收起元件树")
                        .clicked()
                    {
                        app.show_tree_panel = false;
                    }
                    if let Some(cnt) = node_cnt {
                        ui.label(
                            RichText::new(format!("{cnt} 项"))
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                    }
                });
            });
        });

    // `+ 加装配点` 按钮 + 按名称搜索框（完全对齐 GHPV V2.1 截图）
    Frame::new()
        .fill(theme::SURFACE_WHITE)
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                let add_btn = ui.add_sized(
                    [ui.available_width(), 26.0],
                    egui::Button::new(
                        RichText::new("⊕ 加装配点")
                            .size(12.0)
                            .color(theme::ACCENT_DARK),
                    )
                    .fill(theme::HOVER_FILL),
                );
                if add_btn.clicked() {
                    let count = app
                        .engine
                        .current()
                        .map(|t| t.doc.assemblies.len())
                        .unwrap_or(0);
                    app.engine.dispatch(EngineCommand::AddAssemblyPoint {
                        origin_mm: [0.0, (count as f64) * 2600.0, 0.0],
                        orientation: Orientation::Horizontal,
                    });
                }

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let extra = if app.tree_search.is_empty() { 72.0 } else { 94.0 };
                    ui.add(
                        egui::TextEdit::singleline(&mut app.tree_search)
                            .hint_text("按名称/规格搜索...")
                            .desired_width((ui.available_width() - extra).max(90.0)),
                    );
                    if !app.tree_search.is_empty() && ui.small_button("×").clicked() {
                        app.tree_search.clear();
                    }
                    if ui
                        .small_button("展开")
                        .on_hover_text("全部展开元件树节点（对齐 GHPV View）")
                        .clicked()
                    {
                        app.tree_expand_override = Some(true);
                    }
                    if ui
                        .small_button("收起")
                        .on_hover_text("全部收起元件树节点")
                        .clicked()
                    {
                        app.tree_expand_override = Some(false);
                    }
                });
            });
        });

    ui.separator();

    // 树状滚动区
    let mut pending_cmds: Vec<EngineCommand> = Vec::new();
    let mut pending_select: Option<NodeId> = None;
    let mut open_edit_node: Option<NodeId> = None;
    let mut open_insert_before: Option<(usize, usize, f64)> = None;
    let mut open_attach_dialog: Option<(NodeId, crate::dialogs::ActiveDialog)> = None;
    let mut open_ap_editor: Option<usize> = None;
    let mut copy_visual_node: Option<NodeId> = None;
    let mut paste_visual_node: Option<NodeId> = None;

    let query = app.tree_search.trim().to_lowercase();
    let copied_available = app.engine.copied_visual.is_some();
    let expand_override = app.tree_expand_override.take();

    ScrollArea::vertical()
        .id_salt("ghpv_tree_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let Some(tab) = app.engine.current() else {
                return;
            };
            let selected = tab.selected_node;
            let work_mode = tab.doc.work_mode;

            // 根节点：HuyangPV Document
            egui::CollapsingHeader::new(
                RichText::new(format!("■ HuyangPV Document ({})", tab.doc.meta.equipment_tag))
                    .size(12.0)
                    .strong()
                    .color(theme::ACCENT_DARK),
            )
            .default_open(true)
            .open(expand_override)
            .show(ui, |ui| {
                for (ap_idx, ap) in tab.doc.assemblies.iter().enumerate() {
                    let ap_title = ap.display_title();
                    let ap_header = egui::CollapsingHeader::new(
                        RichText::new(format!("◈ {ap_title}"))
                            .size(12.0)
                            .color(theme::TEXT_PRIMARY),
                    )
                    .id_salt(("ap", ap.id))
                    .default_open(true)
                    .open(expand_override)
                    .show(ui, |ui| {
                        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
                            let mc_matches = query.is_empty()
                                || mc.name.to_lowercase().contains(&query)
                                || mc.kind.spec_description().to_lowercase().contains(&query)
                                || mc.attachments.iter().any(|a| {
                                    a.name.to_lowercase().contains(&query)
                                        || a.kind.spec_description().to_lowercase().contains(&query)
                                });
                            if !mc_matches {
                                continue;
                            }

                            let is_sel = selected == Some(mc.id);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 5.0;
                                let swatch = if work_mode == WorkMode::Workshop
                                    && mc.mfg.stage == MfgStage::Completed
                                {
                                    theme::WORKSHOP_GREEN
                                } else {
                                    Color32::from_rgb(mc.visual.r, mc.visual.g, mc.visual.b)
                                };
                                // 精简二合一色块显隐开关（实心=显示，空心边框=隐藏，去除冗余圆点噪声）
                                let (sw_r, sw_resp) =
                                    ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::click());
                                if mc.visual.visible {
                                    ui.painter().rect_filled(sw_r, 2.0, swatch);
                                } else {
                                    ui.painter().rect_stroke(
                                        sw_r,
                                        2.0,
                                        egui::Stroke::new(1.2, theme::TEXT_MUTED),
                                        egui::StrokeKind::Inside,
                                    );
                                }
                                if sw_resp.on_hover_text("点击切换显示/隐藏该构件").clicked() {
                                    let mut vis = mc.visual;
                                    vis.visible = !vis.visible;
                                    pending_cmds.push(EngineCommand::SetPartVisual {
                                        node_id: mc.id,
                                        visual: vis,
                                    });
                                }

                                let resp = ui.selectable_label(
                                    is_sel,
                                    RichText::new(&mc.name).size(12.0).color(if mc.visual.visible {
                                        theme::TEXT_PRIMARY
                                    } else {
                                        theme::TEXT_MUTED
                                    }),
                                );
                                if resp.clicked() {
                                    pending_select = Some(mc.id);
                                }
                                if resp.double_clicked() {
                                    pending_select = Some(mc.id);
                                    open_edit_node = Some(mc.id);
                                }
                                resp.context_menu(|ui| {
                                    if ui.button("编辑详细参数...").clicked() {
                                        pending_select = Some(mc.id);
                                        open_edit_node = Some(mc.id);
                                        ui.close();
                                    }
                                    let mc_di = mc.kind.end_diameter_mm().max(300.0);
                                    ui.menu_button("在此构件上添加附属件", |ui| {
                                        if ui.button("工艺接管...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_nozzle(false)));
                                            ui.close();
                                        }
                                        if ui.button("法兰人孔...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_nozzle(true)));
                                            ui.close();
                                        }
                                        if ui.button("批量管口表...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_batch_nozzles(mc_di)));
                                            ui.close();
                                        }
                                        ui.separator();
                                        if ui.button("卧式鞍座...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_saddle(mc_di)));
                                            ui.close();
                                        }
                                        if ui.button("A/C 型支腿...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_support_leg()));
                                            ui.close();
                                        }
                                        if ui.button("吊耳/轴耳...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_lifting_lug()));
                                            ui.close();
                                        }
                                        if ui.button("视镜...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_sight_glass(mc_di)));
                                            ui.close();
                                        }
                                        if ui.button("塔盘/填料...").clicked() {
                                            open_attach_dialog = Some((mc.id, crate::dialogs::ActiveDialog::new_tower_internal(mc_di)));
                                            ui.close();
                                        }
                                    });
                                    if ui.button("在此之前插入筒节...").clicked() {
                                        open_insert_before = Some((
                                            ap_idx,
                                            mc_idx,
                                            mc.kind.end_diameter_mm(),
                                        ));
                                        ui.close();
                                    }
                                    if mc_idx > 0 && ui.button("前移一位 (↑)").clicked() {
                                        pending_cmds.push(EngineCommand::MoveMainComponent {
                                            node_id: mc.id,
                                            move_up: true,
                                        });
                                        ui.close();
                                    }
                                    if mc_idx + 1 < ap.main_chain.len() && ui.button("后移一位 (↓)").clicked() {
                                        pending_cmds.push(EngineCommand::MoveMainComponent {
                                            node_id: mc.id,
                                            move_up: false,
                                        });
                                        ui.close();
                                    }
                                    if ui.button("复制主构件").clicked() {
                                        pending_cmds.push(EngineCommand::DuplicateNode {
                                            node_id: mc.id,
                                        });
                                        ui.close();
                                    }
                                    if matches!(mc.kind, pv_model::MainComponentKind::EllipticalHead { .. })
                                        && ui.button("翻转封头朝向").clicked()
                                    {
                                        pending_cmds.push(EngineCommand::FlipEllipticalHead {
                                            node_id: mc.id,
                                        });
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("隔离仅显示此构件").clicked() {
                                        pending_cmds.push(EngineCommand::IsolatePart {
                                            node_id: mc.id,
                                        });
                                        ui.close();
                                    }
                                    if ui.button("复制外观颜色 (格式刷)").clicked() {
                                        copy_visual_node = Some(mc.id);
                                        ui.close();
                                    }
                                    if copied_available && ui.button("粘贴外观颜色").clicked() {
                                        paste_visual_node = Some(mc.id);
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("标记制造完工（变绿）").clicked() {
                                        pending_cmds.push(EngineCommand::SetMfgStage {
                                            node_id: mc.id,
                                            stage: MfgStage::Completed,
                                        });
                                        ui.close();
                                    }
                                    if ui.button("删除该构件").clicked() {
                                        pending_cmds.push(EngineCommand::DeleteNode {
                                            node_id: mc.id,
                                        });
                                        ui.close();
                                    }
                                });
                            });

                            // 挂载在此主构件下的附属件缩进列表
                            if !mc.attachments.is_empty() {
                                ui.indent(("mc_att", mc.id), |ui| {
                                    for att in &mc.attachments {
                                        if !query.is_empty()
                                            && !att.name.to_lowercase().contains(&query)
                                            && !att
                                                .kind
                                                .spec_description()
                                                .to_lowercase()
                                                .contains(&query)
                                        {
                                            continue;
                                        }
                                        let att_sel = selected == Some(att.id);
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 5.0;
                                            let swatch = if work_mode == WorkMode::Workshop
                                                && att.mfg.stage == MfgStage::Completed
                                            {
                                                theme::WORKSHOP_GREEN
                                            } else {
                                                Color32::from_rgb(att.visual.r, att.visual.g, att.visual.b)
                                            };
                                            let (sw_r, sw_resp) = ui.allocate_exact_size(
                                                egui::vec2(9.0, 9.0),
                                                egui::Sense::click(),
                                            );
                                            if att.visual.visible {
                                                ui.painter().circle_filled(sw_r.center(), 4.0, swatch);
                                            } else {
                                                ui.painter().circle_stroke(
                                                    sw_r.center(),
                                                    3.8,
                                                    egui::Stroke::new(1.1, theme::TEXT_MUTED),
                                                );
                                            }
                                            if sw_resp.on_hover_text("点击切换显示/隐藏该附属件").clicked() {
                                                let mut vis = att.visual;
                                                vis.visible = !vis.visible;
                                                pending_cmds.push(EngineCommand::SetPartVisual {
                                                    node_id: att.id,
                                                    visual: vis,
                                                });
                                            }

                                            let aresp = ui.selectable_label(
                                                att_sel,
                                                RichText::new(&att.name).size(11.5).color(
                                                    if att.visual.visible {
                                                        theme::TEXT_SECONDARY
                                                    } else {
                                                        theme::TEXT_MUTED
                                                    },
                                                ),
                                            );
                                            if aresp.clicked() {
                                                pending_select = Some(att.id);
                                            }
                                            if aresp.double_clicked() {
                                                pending_select = Some(att.id);
                                                open_edit_node = Some(att.id);
                                            }
                                            aresp.context_menu(|ui| {
                                                if ui.button("编辑详细参数...").clicked() {
                                                    pending_select = Some(att.id);
                                                    open_edit_node = Some(att.id);
                                                    ui.close();
                                                }
                                                if ui.button("复制附属件").clicked() {
                                                    pending_cmds.push(EngineCommand::DuplicateNode {
                                                        node_id: att.id,
                                                    });
                                                    ui.close();
                                                }
                                                if ui.button("隔离显示").clicked() {
                                                    pending_cmds.push(EngineCommand::IsolatePart {
                                                        node_id: att.id,
                                                    });
                                                    ui.close();
                                                }
                                                if ui.button("标记制造完工（变绿）").clicked() {
                                                    pending_cmds.push(EngineCommand::SetMfgStage {
                                                        node_id: att.id,
                                                        stage: MfgStage::Completed,
                                                    });
                                                    ui.close();
                                                }
                                                if ui.button("删除附属件").clicked() {
                                                    pending_cmds.push(EngineCommand::DeleteNode {
                                                        node_id: att.id,
                                                    });
                                                    ui.close();
                                                }
                                            });
                                        });
                                    }
                                });
                            }
                        }

                        if ap.main_chain.is_empty() {
                            ui.label(
                                RichText::new("（空装配点，点上方主构件开始搭积木）")
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                            );
                        }
                    });
                    ap_header.header_response.context_menu(|ui| {
                        if ui.button("编辑装配点坐标/姿态...").clicked() {
                            open_ap_editor = Some(ap_idx);
                            ui.close();
                        }
                        if ui.button("复制整条装配点（重叠式机组）").clicked() {
                            pending_cmds.push(EngineCommand::DuplicateAssemblyPoint {
                                assembly_index: ap_idx,
                                offset_mm: [0.0, 0.0, 2600.0],
                            });
                            ui.close();
                        }
                        if tab.doc.assemblies.len() > 1 && ui.button("删除装配点").clicked() {
                            pending_cmds.push(EngineCommand::DeleteAssemblyPoint {
                                assembly_index: ap_idx,
                            });
                            ui.close();
                        }
                    });
                }
            });
        });

    // 执行本帧收集的树操作命令
    if let Some(id) = pending_select
        && let Some(tab) = app.engine.current_mut()
    {
        tab.selected_node = Some(id);
    }
    if let Some(id) = copy_visual_node
        && let Some(vis) = app.engine.current().and_then(|t| t.doc.get_visual(id))
    {
        app.engine.copied_visual = Some(vis);
        app.engine.status_message = "已吸取选中构件颜色与透明度（外观格式刷）".to_string();
    }
    if let Some(id) = paste_visual_node
        && let Some(vis) = app.engine.copied_visual
    {
        pending_cmds.push(EngineCommand::SetPartVisual {
            node_id: id,
            visual: vis,
        });
    }
    for cmd in pending_cmds {
        app.engine.dispatch(cmd);
    }
    if let Some((parent_id, dlg)) = open_attach_dialog {
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = Some(parent_id);
        }
        app.active_dialog = Some(dlg);
    } else if let Some((ap_idx, ins_idx, di)) = open_insert_before {
        app.active_dialog = Some(crate::dialogs::ActiveDialog::new_cylinder_insert_before(
            di, ap_idx, ins_idx,
        ));
    } else if let Some(ap_idx) = open_ap_editor {
        if let Some(ap) = app.engine.current().and_then(|t| t.doc.assemblies.get(ap_idx)) {
            app.active_dialog = Some(crate::dialogs::ActiveDialog::AssemblyPointEditor {
                assembly_index: ap_idx,
                name: ap.name.clone(),
                origin_mm: ap.origin_mm,
                is_vertical: matches!(ap.orientation, Orientation::Vertical),
                dup_offset_mm: [0.0, 0.0, 2600.0],
            });
        }
    } else if open_edit_node.is_some() {
        app.open_edit_dialog_for_selected();
    }
}
