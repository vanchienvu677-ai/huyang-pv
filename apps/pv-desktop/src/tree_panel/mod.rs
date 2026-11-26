//! 左侧元件树面板（1:1 复刻 GHPV V2.1 `+ 加装配点` / 按名称搜索 / 多级装配树 / 右键菜单）

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_model::{MainComponent, MainComponentKind, MfgStage, NodeId, Orientation, WorkMode};
use pv_ui_kit::icons::{CadIcon, paint_icon};
use pv_ui_kit::theme;


mod sub_parts;
use sub_parts::{attachment_sub_parts, main_component_sub_parts};

/// 绘制左侧元件树面板
pub fn show_tree_panel(app: &mut PvStudioApp, ui: &mut Ui) {
    let prev_item_y = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    // 面板标题栏（固定 28px 高度，与中央文档页签栏和右侧属性标题栏平齐）
    let hdr_frame = Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(Margin::symmetric(8, 0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(28.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("元件树")
                        .size(12.5)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                let tree_stats = app.engine.current().map(|t| {
                    (
                        t.doc.assemblies.len(),
                        t.doc.total_node_count(),
                        t.doc.hidden_node_count(),
                    )
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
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
                    if small_svg_btn(ui, CadIcon::TreeCollapseAll, "全部收起元件树").clicked() {
                        app.tree_expand_override = Some(false);
                    }
                    if small_svg_btn(ui, CadIcon::TreeExpandAll, "全部展开元件树").clicked() {
                        app.tree_expand_override = Some(true);
                    }
                    if let Some((ap_cnt, node_cnt, hidden_cnt)) = tree_stats {
                        if hidden_cnt > 0 {
                            let badge = ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("隐{hidden_cnt}"))
                                            .size(9.8)
                                            .strong()
                                            .color(Color32::from_rgb(180, 83, 9)),
                                    )
                                    .fill(Color32::from_rgb(254, 243, 199))
                                    .stroke(Stroke::new(0.8, Color32::from_rgb(245, 198, 102)))
                                    .corner_radius(CornerRadius::same(3)),
                                )
                                .on_hover_text(format!(
                                    "当前有 {hidden_cnt} 个构件/子件处于隐藏状态，点击一键恢复全部显示"
                                ));
                            if badge.clicked() {
                                app.engine.dispatch(EngineCommand::ShowAllParts);
                            }
                        }
                        if ui.available_width() >= 66.0 {
                            ui.label(
                                RichText::new(format!("{ap_cnt}装·{node_cnt}项"))
                                    .size(10.3)
                                    .color(theme::TEXT_MUTED),
                            )
                            .on_hover_text(format!(
                                "共 {ap_cnt} 个装配点，合计 {node_cnt} 个构件"
                            ));
                        }
                    }
                });
            });
        });
    ui.painter().line_segment(
        [hdr_frame.response.rect.left_bottom(), hdr_frame.response.rect.right_bottom()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );

    // `+ 加装配点` 原版白底圆角按钮 + 独占整行的搜索框（消除裁切）
    let action_frame = Frame::new()
        .fill(theme::SURFACE_WHITE)
        .inner_margin(Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.vertical(|ui| {
                let btn_w = ui.available_width();
                let (add_rect, add_resp) =
                    ui.allocate_exact_size(egui::vec2(btn_w, 26.0), egui::Sense::click());
                if ui.is_rect_visible(add_rect) {
                    let bg = if add_resp.hovered() {
                        theme::HOVER_FILL
                    } else {
                        theme::SURFACE_WHITE
                    };
                    let stroke = Stroke::new(
                        1.0,
                        if add_resp.hovered() {
                            theme::HOVER_BORDER
                        } else {
                            theme::BORDER_LIGHT
                        },
                    );
                    ui.painter().rect(
                        add_rect,
                        CornerRadius::same(4),
                        bg,
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                    let icon_sz = 15.0;
                    let text_galley = ui.painter().layout_no_wrap(
                        "加装配点".to_string(),
                        egui::FontId::proportional(12.0),
                        theme::TEXT_PRIMARY,
                    );
                    let total_w = icon_sz + 6.0 + text_galley.size().x;
                    let start_x = add_rect.center().x - total_w * 0.5;
                    let icon_rect = egui::Rect::from_center_size(
                        egui::pos2(start_x + icon_sz * 0.5, add_rect.center().y),
                        egui::vec2(icon_sz, icon_sz),
                    );
                    paint_icon(ui.painter(), icon_rect, CadIcon::AddAssembly, false);
                    ui.painter().galley(
                        egui::pos2(
                            start_x + icon_sz + 6.0,
                            add_rect.center().y - text_galley.size().y * 0.5,
                        ),
                        text_galley,
                        theme::TEXT_PRIMARY,
                    );
                }
                if add_resp.clicked() {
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

                let ap_count = app
                    .engine
                    .current()
                    .map(|t| t.doc.assemblies.len())
                    .unwrap_or(0);
                if ap_count > 1 {
                    ui.add_space(4.0);
                    let arrange_resp = ui
                        .add_sized(
                            [ui.available_width(), 22.0],
                            egui::Button::new(
                                RichText::new("自动排布多装配点")
                                    .size(11.0)
                                    .color(theme::ACCENT_DARK),
                            )
                            .fill(Color32::from_rgb(239, 246, 255))
                            .stroke(Stroke::new(0.8, Color32::from_rgb(166, 202, 244))),
                        )
                        .on_hover_text(
                            "按各装配点最大包络直径与安全间距沿 Y 轴并排对齐标高防重叠（支持 Ctrl+Z 一步撤销）",
                        );
                    if arrange_resp.clicked() && app.can_mutate_geometry("自动排布多装配点") {
                        let cmds: Vec<EngineCommand> = app
                            .engine
                            .current()
                            .map(|t| {
                                let origins = compute_auto_arrange_origins(&t.doc.assemblies);
                                t.doc
                                    .assemblies
                                    .iter()
                                    .enumerate()
                                    .zip(origins)
                                    .map(|((idx, ap), origin_mm)| EngineCommand::UpdateAssemblyPoint {
                                        assembly_index: idx,
                                        name: ap.name.clone(),
                                        origin_mm,
                                        orientation: ap.orientation,
                                    })
                                    .collect()
                            })
                            .unwrap_or_default();
                        if !cmds.is_empty() {
                            app.engine.dispatch(EngineCommand::BatchTransaction {
                                label: "自动排布多装配点".to_string(),
                                commands: cmds,
                            });
                            app.engine.fit_current_view();
                        }
                    }
                }

                ui.add_space(5.0);
                let has_hidden = app
                    .engine
                    .current()
                    .is_some_and(|t| t.doc.has_any_hidden());
                ui.horizontal(|ui| {
                    let clear_w = if app.tree_search.is_empty() { 0.0 } else { 22.0 };
                    let show_all_w = if has_hidden { 44.0 } else { 0.0 };
                    ui.add(
                        egui::TextEdit::singleline(&mut app.tree_search)
                            .hint_text("按名称/规格/材料搜索...")
                            .desired_width((ui.available_width() - clear_w - show_all_w).max(90.0)),
                    );
                    if !app.tree_search.is_empty() && ui.small_button("×").clicked() {
                        app.tree_search.clear();
                    }
                    if has_hidden
                        && ui
                            .small_button("全显")
                            .on_hover_text("恢复全部构件及子零件显示")
                            .clicked()
                    {
                        app.engine.dispatch(EngineCommand::ShowAllParts);
                    }
                });
            });
        });
    ui.painter().line_segment(
        [action_frame.response.rect.left_bottom(), action_frame.response.rect.right_bottom()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );

    // 树状滚动区
    let mut pending_cmds: Vec<EngineCommand> = Vec::new();
    let mut pending_select: Option<NodeId> = None;
    let mut pending_select_sub: Option<(NodeId, String, String)> = None;
    let mut pending_select_ap: Option<usize> = None;
    let mut pending_fit_node = false;
    let mut open_edit_node: Option<NodeId> = None;
    let mut open_insert_before: Option<(usize, usize, f64)> = None;
    let mut open_attach_dialog: Option<(NodeId, crate::dialogs::ActiveDialog)> = None;
    let mut open_ap_editor: Option<usize> = None;
    let mut copy_visual_node: Option<NodeId> = None;
    let mut paste_visual_node: Option<NodeId> = None;

    let query = app.tree_search.trim().to_lowercase();
    let copied_available = app.engine.copied_visual.is_some();
    let expand_override = app.tree_expand_override.take();
    let active_sub_part = app.selected_sub_part.clone();
    let active_ap_idx = app.selected_assembly_idx;

    ScrollArea::vertical()
        .id_salt("ghpv_tree_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let _ = prev_item_y;
            let Some(tab) = app.engine.current() else {
                return;
            };
            let selected = tab.selected_node;
            let work_mode = tab.doc.work_mode;

            // 根节点：HuyangPV Document（使用 SVG 矢量徽章替代脆弱符号字符）
            let mut root_state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                ui.make_persistent_id("ghpv_tree_root"),
                true,
            );
            if let Some(open) = expand_override {
                root_state.set_open(open);
            }
            root_state
                .show_header(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 5.0;
                        let (ir, _) =
                            ui.allocate_exact_size(egui::vec2(15.0, 15.0), egui::Sense::hover());
                        paint_icon(ui.painter(), ir, CadIcon::TreeDoc, false);
                        ui.label(
                            RichText::new(format!("PVStudio Document ({})", tab.doc.meta.equipment_tag))
                                .size(12.0)
                                .strong()
                                .color(theme::ACCENT_DARK),
                        );
                    });
                })
                .body(|ui| {
                    for (ap_idx, ap) in tab.doc.assemblies.iter().enumerate() {
                        let ap_title = ap.display_title();
                        let mut ap_state =
                            egui::collapsing_header::CollapsingState::load_with_default_open(
                                ui.ctx(),
                                ui.make_persistent_id(("ap", ap.id)),
                                true,
                            );
                        if let Some(open) = expand_override {
                            ap_state.set_open(open);
                        }
                        let is_ap_sel = selected.is_none() && active_ap_idx == Some(ap_idx);
                        let ap_att_cnt: usize =
                            ap.main_chain.iter().map(|m| m.attachments.len()).sum();
                        let (_, ap_hdr, _) = ap_state
                            .show_header(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 5.0;
                                    let (ir, _) = ui.allocate_exact_size(
                                        egui::vec2(14.0, 14.0),
                                        egui::Sense::hover(),
                                    );
                                    paint_icon(ui.painter(), ir, CadIcon::TreeAssembly, false);
                                    let ap_rt = RichText::new(&ap_title).size(12.0).color(
                                        if is_ap_sel {
                                            theme::ACCENT_DARK
                                        } else {
                                            theme::TEXT_PRIMARY
                                        },
                                    );
                                    let ap_resp = ui
                                        .selectable_label(
                                            is_ap_sel,
                                            if is_ap_sel { ap_rt.strong() } else { ap_rt },
                                        )
                                        .on_hover_text(format!(
                                            "{} — 主构件 {} 项 / 附属件 {} 项\n左键查看并编辑装配点属性 | 右键更多操作",
                                            ap_title,
                                            ap.main_chain.len(),
                                            ap_att_cnt
                                        ));
                                    if ap_resp.clicked() {
                                        pending_select_ap = Some(ap_idx);
                                    }
                                    if ap_resp.double_clicked() {
                                        pending_select_ap = Some(ap_idx);
                                        open_ap_editor = Some(ap_idx);
                                    }
                                    ap_resp
                                })
                                .inner
                            })
                            .body(|ui| {
                        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
                            let mc_sub_parts = main_component_sub_parts(mc);
                            if !main_component_matches_query(mc, &mc_sub_parts, &query) {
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
                                        Stroke::new(1.2, theme::TEXT_MUTED),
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

                                let mc_rt = RichText::new(&mc.name).size(11.8).color(if is_sel {
                                    theme::ACCENT_DARK
                                } else if mc.visual.visible {
                                    theme::TEXT_PRIMARY
                                } else {
                                    theme::TEXT_MUTED
                                });
                                let mc_rt = if mc.visual.visible {
                                    mc_rt
                                } else {
                                    mc_rt.strikethrough()
                                };
                                let resp = ui
                                    .selectable_label(
                                        is_sel,
                                        if is_sel { mc_rt.strong() } else { mc_rt },
                                    )
                                    .on_hover_text(format!("{} | {}", mc.kind.spec_description(), mc.material));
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
                                    if ui.button("缩放到选中构件").clicked() {
                                        pending_select = Some(mc.id);
                                        pending_fit_node = true;
                                        ui.close();
                                    }
                                    let mc_di = mc.kind.end_diameter_mm().max(300.0);
                                    ui.menu_button("在此构件上添加附属件", |ui| {
                                        if let Some(dlg) =
                                            crate::ribbon::menu_bar::render_shared_attachment_submenu(
                                                app, ui, mc_di,
                                            )
                                        {
                                            open_attach_dialog = Some((mc.id, dlg));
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
                                    if mc.kind.is_flippable_head() && ui.button("翻转封头朝向").clicked() {
                                        if matches!(mc.kind, MainComponentKind::EllipticalHead { .. }) {
                                            pending_cmds.push(EngineCommand::FlipEllipticalHead {
                                                node_id: mc.id,
                                            });
                                        } else if let Some(flipped_kind) = mc.kind.with_flipped_head() {
                                            pending_cmds.push(EngineCommand::UpdateMainComponent {
                                                node_id: mc.id,
                                                name: mc.name.clone(),
                                                material: mc.material.clone(),
                                                kind: flipped_kind,
                                            });
                                        }
                                        ui.close();
                                    }
                                    ui.separator();
                                    if ui.button("隔离仅显示此构件").clicked() {
                                        pending_cmds.push(EngineCommand::IsolatePart {
                                            node_id: mc.id,
                                        });
                                        ui.close();
                                    }
                                    if ui.button("恢复全部显示").clicked() {
                                        pending_cmds.push(EngineCommand::ShowAllParts);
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

                            // 高惠 PV 风格主构件内部构成子件展开（裙座螺栓座、设备法兰螺柱、管板孔群等）
                            if !mc_sub_parts.is_empty() {
                                let mut mc_sub_state = egui::collapsing_header::CollapsingState::load_with_default_open(
                                    ui.ctx(),
                                    ui.make_persistent_id(("mc_sub_fold", mc.id)),
                                    false,
                                );
                                if let Some(open) = expand_override {
                                    mc_sub_state.set_open(open);
                                }
                                mc_sub_state
                                    .show_header(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("构造子件 ({})", mc_sub_parts.len()))
                                                .size(10.6)
                                                .color(theme::TEXT_MUTED),
                                        );
                                    })
                                    .body(|ui| {
                                        let all_keys: Vec<String> = mc_sub_parts
                                            .iter()
                                            .filter(|(k, _)| {
                                                tab.scene.parts.iter().any(|p| {
                                                    p.node_id == mc.id
                                                        && p.sub_part_key.as_deref() == Some(*k)
                                                })
                                            })
                                            .map(|(k, _)| (*k).to_string())
                                            .collect();
                                        for (sub_name, sub_spec) in &mc_sub_parts {
                                            let has_3d_subpart = all_keys.iter().any(|k| k == sub_name);
                                            let sub_vis = mc.visual.visible
                                                && (!has_3d_subpart
                                                    || tab.doc.is_subpart_visible(mc.id, sub_name));
                                            ui.horizontal(|ui| {
                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                if has_3d_subpart {
                                                    let (sw_r, sw_resp) = ui.allocate_exact_size(
                                                        egui::vec2(8.0, 8.0),
                                                        egui::Sense::click(),
                                                    );
                                                    if sub_vis {
                                                        ui.painter().circle_filled(
                                                            sw_r.center(),
                                                            3.2,
                                                            theme::ACCENT_BLUE,
                                                        );
                                                    } else {
                                                        ui.painter().circle_stroke(
                                                            sw_r.center(),
                                                            3.0,
                                                            Stroke::new(1.0, theme::TEXT_MUTED),
                                                        );
                                                    }
                                                    if sw_resp
                                                        .on_hover_text("点击切换此子零件显示/隐藏")
                                                        .clicked()
                                                    {
                                                        pending_cmds.push(
                                                            EngineCommand::ToggleSubPartVisible {
                                                                node_id: mc.id,
                                                                sub_key: (*sub_name).to_string(),
                                                            },
                                                        );
                                                    }
                                                }
                                                let is_sub_sel = active_sub_part
                                                    .as_ref()
                                                    .is_some_and(|(pid, sn, _)| {
                                                        *pid == mc.id && sn == sub_name
                                                    });
                                                let lbl_text = if has_3d_subpart {
                                                    format!("{sub_name}  {sub_spec}")
                                                } else {
                                                    format!("· {sub_name}  {sub_spec}")
                                                };
                                                let sub_rt = RichText::new(lbl_text)
                                                    .size(10.6)
                                                    .color(if is_sub_sel {
                                                        theme::ACCENT_DARK
                                                    } else if sub_vis {
                                                        theme::TEXT_SECONDARY
                                                    } else {
                                                        theme::TEXT_MUTED
                                                    });
                                                let sub_rt = if sub_vis {
                                                    sub_rt
                                                } else {
                                                    sub_rt.strikethrough()
                                                };
                                                let sresp = ui
                                                    .selectable_label(
                                                        is_sub_sel,
                                                        if is_sub_sel { sub_rt.strong() } else { sub_rt },
                                                    )
                                                    .on_hover_text(if has_3d_subpart {
                                                        "左键选中查看子零件详情 | 双击编辑父构件 | 右键单独显示此子件"
                                                    } else {
                                                        "左键查看子零件工程详情 | 双击编辑父构件参数"
                                                    });
                                                if sresp.clicked() {
                                                    pending_select = Some(mc.id);
                                                    pending_select_sub = Some((
                                                        mc.id,
                                                        (*sub_name).to_string(),
                                                        sub_spec.clone(),
                                                    ));
                                                }
                                                if sresp.double_clicked() {
                                                    pending_select = Some(mc.id);
                                                    pending_select_sub = Some((
                                                        mc.id,
                                                        (*sub_name).to_string(),
                                                        sub_spec.clone(),
                                                    ));
                                                    open_edit_node = Some(mc.id);
                                                }
                                                if has_3d_subpart {
                                                    sresp.context_menu(|ui| {
                                                        if ui
                                                            .button(if sub_vis {
                                                                "隐藏此子零件"
                                                            } else {
                                                                "显示此子零件"
                                                            })
                                                            .clicked()
                                                        {
                                                            pending_cmds.push(
                                                                EngineCommand::ToggleSubPartVisible {
                                                                    node_id: mc.id,
                                                                    sub_key: (*sub_name).to_string(),
                                                                },
                                                            );
                                                            ui.close();
                                                        }
                                                        if ui.button("单独显示此子零件").clicked() {
                                                            pending_cmds.push(
                                                                EngineCommand::IsolateSubPart {
                                                                    node_id: mc.id,
                                                                    sub_key: (*sub_name).to_string(),
                                                                    all_sub_keys: all_keys.clone(),
                                                                },
                                                            );
                                                            ui.close();
                                                        }
                                                        if ui.button("恢复全部显示").clicked() {
                                                            pending_cmds.push(EngineCommand::ShowAllParts);
                                                            ui.close();
                                                        }
                                                    });
                                                }
                                            });
                                        }
                                    });
                            }

                            // 挂载在此主构件下的附属件（支持折叠及高惠 PV 风格 4 级细粒度子零件展开）
                            if !mc.attachments.is_empty() {
                                let mut mc_att_state = egui::collapsing_header::CollapsingState::load_with_default_open(
                                    ui.ctx(),
                                    ui.make_persistent_id(("mc_att_fold", mc.id)),
                                    mc.attachments.len() <= 10 || !query.is_empty(),
                                );
                                if let Some(open) = expand_override {
                                    mc_att_state.set_open(open);
                                }
                                mc_att_state
                                    .show_header(ui, |ui| {
                                        ui.label(
                                            RichText::new(format!("附属件 ({})", mc.attachments.len()))
                                                .size(10.8)
                                                .color(theme::TEXT_MUTED),
                                        );
                                    })
                                    .body(|ui| {
                                        for att in &mc.attachments {
                                            let sub_parts = attachment_sub_parts(att);
                                            let att_matches = query.is_empty()
                                                || att.name.to_lowercase().contains(&query)
                                                || att.material.to_lowercase().contains(&query)
                                                || att.kind.spec_description().to_lowercase().contains(&query)
                                                || sub_parts.iter().any(|(k, v)| {
                                                    k.to_lowercase().contains(&query)
                                                        || v.to_lowercase().contains(&query)
                                                });
                                            if !att_matches {
                                                continue;
                                            }
                                            let att_sel = selected == Some(att.id);
                                            let render_att_row = |ui: &mut Ui,
                                                                  pending_cmds: &mut Vec<EngineCommand>,
                                                                  pending_select: &mut Option<NodeId>,
                                                                  open_edit_node: &mut Option<NodeId>,
                                                                  copy_visual_node: &mut Option<NodeId>,
                                                                  paste_visual_node: &mut Option<NodeId>| {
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
                                                            Stroke::new(1.1, theme::TEXT_MUTED),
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

                                                    let att_rt = RichText::new(&att.name)
                                                        .size(11.5)
                                                        .color(if att_sel {
                                                            theme::ACCENT_DARK
                                                        } else if att.visual.visible {
                                                            theme::TEXT_SECONDARY
                                                        } else {
                                                            theme::TEXT_MUTED
                                                        });
                                                    let att_rt = if att.visual.visible {
                                                        att_rt
                                                    } else {
                                                        att_rt.strikethrough()
                                                    };
                                                    let aresp = ui
                                                        .selectable_label(
                                                            att_sel,
                                                            if att_sel { att_rt.strong() } else { att_rt },
                                                        )
                                                        .on_hover_text(format!("{} | {}", att.kind.spec_description(), att.material));
                                                    if aresp.clicked() {
                                                        *pending_select = Some(att.id);
                                                    }
                                                    if aresp.double_clicked() {
                                                        *pending_select = Some(att.id);
                                                        *open_edit_node = Some(att.id);
                                                    }

                                                    aresp.context_menu(|ui| {
                                                        if ui.button("编辑详细参数...").clicked() {
                                                            *pending_select = Some(att.id);
                                                            *open_edit_node = Some(att.id);
                                                            ui.close();
                                                        }
                                                        if ui.button("复制附属件").clicked() {
                                                            pending_cmds.push(EngineCommand::DuplicateNode {
                                                                node_id: att.id,
                                                            });
                                                            ui.close();
                                                        }
                                                        if ui.button("仅显示（隔离）").clicked() {
                                                            pending_cmds.push(EngineCommand::IsolatePart {
                                                                node_id: att.id,
                                                            });
                                                            ui.close();
                                                        }
                                                        if ui.button("恢复全部显示").clicked() {
                                                            pending_cmds.push(EngineCommand::ShowAllParts);
                                                            ui.close();
                                                        }
                                                        if ui.button("复制外观颜色 (格式刷)").clicked() {
                                                            *copy_visual_node = Some(att.id);
                                                            ui.close();
                                                        }
                                                        if copied_available && ui.button("粘贴外观颜色").clicked() {
                                                            *paste_visual_node = Some(att.id);
                                                            ui.close();
                                                        }
                                                        ui.separator();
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
                                            };

                                            if sub_parts.is_empty() {
                                                render_att_row(ui, &mut pending_cmds, &mut pending_select, &mut open_edit_node, &mut copy_visual_node, &mut paste_visual_node);
                                            } else {
                                                let sub_hit = !query.is_empty()
                                                    && sub_parts.iter().any(|(k, v)| {
                                                        k.to_lowercase().contains(&query)
                                                            || v.to_lowercase().contains(&query)
                                                    });
                                                let mut sub_state = egui::collapsing_header::CollapsingState::load_with_default_open(
                                                    ui.ctx(),
                                                    ui.make_persistent_id(("att_sub", att.id)),
                                                    sub_hit,
                                                );
                                                if let Some(open) = expand_override {
                                                    sub_state.set_open(open);
                                                } else if sub_hit {
                                                    sub_state.set_open(true);
                                                }
                                                sub_state
                                                    .show_header(ui, |ui| {
                                                        render_att_row(ui, &mut pending_cmds, &mut pending_select, &mut open_edit_node, &mut copy_visual_node, &mut paste_visual_node);
                                                    })
                                                    .body(|ui| {
                                                        let all_keys: Vec<String> = sub_parts
                                                            .iter()
                                                            .filter(|(k, _)| {
                                                                tab.scene.parts.iter().any(|p| {
                                                                    p.node_id == att.id
                                                                        && p.sub_part_key.as_deref() == Some(*k)
                                                                })
                                                            })
                                                            .map(|(k, _)| (*k).to_string())
                                                            .collect();
                                                        for (sub_name, sub_spec) in &sub_parts {
                                                            let has_3d_subpart = all_keys.iter().any(|k| k == sub_name);
                                                            let sub_vis = att.visual.visible
                                                                && (!has_3d_subpart
                                                                    || tab.doc.is_subpart_visible(att.id, sub_name));
                                                            ui.horizontal(|ui| {
                                                                ui.spacing_mut().item_spacing.x = 4.0;
                                                                if has_3d_subpart {
                                                                    let (sw_r, sw_resp) = ui.allocate_exact_size(
                                                                        egui::vec2(8.0, 8.0),
                                                                        egui::Sense::click(),
                                                                    );
                                                                    if sub_vis {
                                                                        ui.painter().circle_filled(
                                                                            sw_r.center(),
                                                                            3.2,
                                                                            theme::ACCENT_BLUE,
                                                                        );
                                                                    } else {
                                                                        ui.painter().circle_stroke(
                                                                            sw_r.center(),
                                                                            3.0,
                                                                            Stroke::new(1.0, theme::TEXT_MUTED),
                                                                        );
                                                                    }
                                                                    if sw_resp
                                                                        .on_hover_text("点击切换此子零件显示/隐藏")
                                                                        .clicked()
                                                                    {
                                                                        pending_cmds.push(
                                                                            EngineCommand::ToggleSubPartVisible {
                                                                                node_id: att.id,
                                                                                sub_key: (*sub_name).to_string(),
                                                                            },
                                                                        );
                                                                    }
                                                                }
                                                                let is_sub_sel = active_sub_part
                                                                    .as_ref()
                                                                    .is_some_and(|(pid, sn, _)| {
                                                                        *pid == att.id && sn == sub_name
                                                                    });
                                                                let lbl_text = if has_3d_subpart {
                                                                    format!("{sub_name}  {sub_spec}")
                                                                } else {
                                                                    format!("· {sub_name}  {sub_spec}")
                                                                };
                                                                let sub_rt = RichText::new(lbl_text)
                                                                    .size(10.6)
                                                                    .color(if is_sub_sel {
                                                                        theme::ACCENT_DARK
                                                                    } else if sub_vis {
                                                                        theme::TEXT_SECONDARY
                                                                    } else {
                                                                        theme::TEXT_MUTED
                                                                    });
                                                                let sub_rt = if sub_vis {
                                                                    sub_rt
                                                                } else {
                                                                    sub_rt.strikethrough()
                                                                };
                                                                let sresp = ui
                                                                    .selectable_label(
                                                                        is_sub_sel,
                                                                        if is_sub_sel { sub_rt.strong() } else { sub_rt },
                                                                    )
                                                                    .on_hover_text(if has_3d_subpart {
                                                                        "左键选中查看子零件详情 | 双击编辑父构件 | 右键单独显示此子件"
                                                                    } else {
                                                                        "左键查看子零件工程详情 | 双击编辑父构件参数"
                                                                    });
                                                                if sresp.clicked() {
                                                                    pending_select = Some(att.id);
                                                                    pending_select_sub = Some((
                                                                        att.id,
                                                                        (*sub_name).to_string(),
                                                                        sub_spec.clone(),
                                                                    ));
                                                                }
                                                                if sresp.double_clicked() {
                                                                    pending_select = Some(att.id);
                                                                    pending_select_sub = Some((
                                                                        att.id,
                                                                        (*sub_name).to_string(),
                                                                        sub_spec.clone(),
                                                                    ));
                                                                    open_edit_node = Some(att.id);
                                                                }
                                                                if has_3d_subpart {
                                                                    sresp.context_menu(|ui| {
                                                                        if ui
                                                                            .button(if sub_vis {
                                                                                "隐藏此子零件"
                                                                            } else {
                                                                                "显示此子零件"
                                                                            })
                                                                            .clicked()
                                                                        {
                                                                            pending_cmds.push(
                                                                                EngineCommand::ToggleSubPartVisible {
                                                                                    node_id: att.id,
                                                                                    sub_key: (*sub_name).to_string(),
                                                                                },
                                                                            );
                                                                            ui.close();
                                                                        }
                                                                        if ui.button("单独显示此子零件").clicked() {
                                                                            pending_cmds.push(
                                                                                EngineCommand::IsolateSubPart {
                                                                                    node_id: att.id,
                                                                                    sub_key: (*sub_name).to_string(),
                                                                                    all_sub_keys: all_keys.clone(),
                                                                                },
                                                                            );
                                                                            ui.close();
                                                                        }
                                                                        if ui.button("恢复全部显示").clicked() {
                                                                            pending_cmds.push(EngineCommand::ShowAllParts);
                                                                            ui.close();
                                                                        }
                                                                    });
                                                                }
                                                            });
                                                        }
                                                    });
                                            }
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
                    ap_hdr.response.context_menu(|ui| {
                        if ui.button("编辑装配点坐标/姿态...").clicked() {
                            open_ap_editor = Some(ap_idx);
                            ui.close();
                        }
                        if ui.button("一键切换立/卧姿态").clicked() {
                            pending_cmds.push(EngineCommand::ToggleOrientation {
                                assembly_index: ap_idx,
                            });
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
    if let Some(ap_idx) = pending_select_ap {
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = None;
        }
        app.selected_sub_part = None;
        app.selected_assembly_idx = Some(ap_idx);
        app.active_field_hint = None;
        app.inspector_assembly_draft = None;
        if app.inspector_tab == crate::inspector_panel::InspectorTab::Properties {
            app.prop_subtab = 0;
        }
    } else if let Some(id) = pending_select {
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = Some(id);
        }
        app.selected_assembly_idx = None;
        app.selected_sub_part = pending_select_sub;
        app.active_field_hint = None;
        if app.inspector_tab == crate::inspector_panel::InspectorTab::Properties {
            app.prop_subtab = 0;
        }
    }
    if pending_fit_node {
        app.engine.fit_selected_node();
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
        match cmd {
            EngineCommand::DeleteNode { node_id } => app.request_delete_node(node_id),
            EngineCommand::DeleteAssemblyPoint { assembly_index } => {
                app.request_delete_assembly(assembly_index);
            }
            other => app.engine.dispatch(other),
        }
    }
    if let Some((parent_id, dlg)) = open_attach_dialog {
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = Some(parent_id);
        }
        app.open_new_dialog(dlg);
    } else if let Some((ap_idx, ins_idx, di)) = open_insert_before {
        app.open_new_dialog(crate::dialogs::ActiveDialog::new_cylinder_insert_before(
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

/// 在元件树标题栏渲染紧凑 20×20 SVG 图标按钮
fn small_svg_btn(ui: &mut Ui, icon: CadIcon, tooltip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let bg = if resp.hovered() {
            theme::HOVER_FILL
        } else {
            Color32::TRANSPARENT
        };
        let border = if resp.hovered() {
            Stroke::new(1.0, theme::HOVER_BORDER)
        } else {
            Stroke::NONE
        };
        ui.painter()
            .rect(rect, CornerRadius::same(3), bg, border, egui::StrokeKind::Inside);
        paint_icon(ui.painter(), rect.shrink(2.5), icon, false);
    }
    resp.on_hover_text(tooltip)
}

/// 判断主构件节点在左侧元件树搜索过滤中是否应保留（含主构件子件与附属件 4 级细粒度子零件）
fn main_component_matches_query(
    mc: &MainComponent,
    mc_sub_parts: &[(&'static str, String)],
    query_lower: &str,
) -> bool {
    if query_lower.is_empty() {
        return true;
    }
    mc.name.to_lowercase().contains(query_lower)
        || mc.material.to_lowercase().contains(query_lower)
        || mc.kind.spec_description().to_lowercase().contains(query_lower)
        || mc_sub_parts.iter().any(|(k, v)| {
            k.to_lowercase().contains(query_lower) || v.to_lowercase().contains(query_lower)
        })
        || mc.attachments.iter().any(|a| {
            a.name.to_lowercase().contains(query_lower)
                || a.material.to_lowercase().contains(query_lower)
                || a.kind.spec_description().to_lowercase().contains(query_lower)
                || attachment_sub_parts(a).iter().any(|(k, v)| {
                    k.to_lowercase().contains(query_lower) || v.to_lowercase().contains(query_lower)
                })
        })
}

/// 计算多装配点防重叠自动排布坐标：以首装配点为基准，沿 Y 轴按各装配点包络直径与安全通道间距并排对齐标高
fn compute_auto_arrange_origins(assemblies: &[pv_model::AssemblyPoint]) -> Vec<[f64; 3]> {
    if assemblies.is_empty() {
        return Vec::new();
    }
    let diameters: Vec<f64> = assemblies
        .iter()
        .map(|ap| {
            ap.main_chain
                .iter()
                .map(|m| m.kind.end_diameter_mm())
                .fold(0.0_f64, f64::max)
                .max(1000.0)
        })
        .collect();

    let mut out = Vec::with_capacity(assemblies.len());
    let base_y = assemblies[0].origin_mm[1];
    let base_z = assemblies[0].origin_mm[2];
    let mut cursor_y = base_y;
    for (idx, ap) in assemblies.iter().enumerate() {
        if idx > 0 {
            let prev_d = diameters[idx - 1];
            let cur_d = diameters[idx];
            let gap = ((prev_d + cur_d) * 0.35).clamp(600.0, 2200.0);
            cursor_y += prev_d * 0.5 + cur_d * 0.5 + gap;
        }
        out.push([ap.origin_mm[0], cursor_y.round(), base_z]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::AttachmentKind;

    #[test]
    fn tree_search_matches_attachment_sub_parts() -> Result<(), &'static str> {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let shell_with_att = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .find(|mc| {
                mc.attachments
                    .iter()
                    .any(|a| matches!(a.kind, AttachmentKind::Saddle { .. }))
            })
            .ok_or("preset 3E-128 should have a main component with saddles")?;
        let mc_subs = main_component_sub_parts(shell_with_att);

        assert!(
            main_component_matches_query(shell_with_att, &mc_subs, "垫板"),
            "搜索鞍座子零件「垫板」应命中父主构件"
        );
        assert!(
            main_component_matches_query(shell_with_att, &mc_subs, "腹板"),
            "搜索鞍座子零件「腹板」应命中父主构件"
        );
        assert!(
            !main_component_matches_query(shell_with_att, &mc_subs, "__不存在的关键字__"),
            "不相关关键字不应误命中"
        );
        Ok(())
    }

    #[test]
    fn auto_arrange_origins_handles_empty_single_and_multi_assemblies() {
        assert!(compute_auto_arrange_origins(&[]).is_empty());

        let mut doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let single = compute_auto_arrange_origins(&doc.assemblies);
        assert_eq!(single.len(), 1);
        assert!((single[0][1] - 0.0).abs() < 1e-6);

        if let Some(first) = doc.assemblies.first_mut() {
            first.origin_mm = [100.0, 500.0, 300.0];
        }
        if let Some(first) = doc.assemblies.first().cloned() {
            let mut second = first;
            second.id = 99;
            second.origin_mm = [100.0, 500.0, 2900.0];
            doc.assemblies.push(second);
        }
        let multi = compute_auto_arrange_origins(&doc.assemblies);
        assert_eq!(multi.len(), 2);
        assert!(
            (multi[0][1] - 500.0).abs() < 1e-6,
            "首装配点 Y 基准应保持不变，实际={}",
            multi[0][1]
        );
        assert!(
            (multi[1][2] - 300.0).abs() < 1e-6,
            "多装配点并排时应统一对齐首装配点标高 Z=300，实际={}",
            multi[1][2]
        );
        assert!(
            multi[1][1] - multi[0][1] >= 1600.0,
            "相邻装配点应至少按包络外径与安全通道拉开间距，实际增量={}",
            multi[1][1] - multi[0][1]
        );
    }
}
