//! 左侧扁平化结构树面板（紧凑 CAD 行样式、通栏高亮、悬停显隐眼睛与 3 层直达装配树）

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_model::{MfgStage, NodeId, PvDocument, WorkMode};
use pv_ui_kit::icons::{CadIcon, paint_icon};
use pv_ui_kit::theme;
use std::collections::{HashMap, HashSet};

mod sub_parts;
use sub_parts::{attachment_sub_parts, main_component_sub_parts};

/// 通栏树行渲染参数
struct TreeRowConfig<'a> {
    id_seed: egui::Id,
    level: u8,
    row_height: f32,
    font_size: f32,
    label: &'a str,
    tooltip: &'a str,
    selected: bool,
    visible: bool,
    has_children: bool,
    expanded: bool,
    /// `None` 表示不可独立切换显隐（如装配点或纯逻辑子件）；`Some(v)` 时悬停/隐藏状态显示眼睛开关
    eye_visible: Option<bool>,
    /// 车间模式下已完成标记
    completed_mark: bool,
}

/// 单行交互返回结果
struct TreeRowResult {
    label_resp: egui::Response,
    toggled_expand: bool,
    toggled_eye: bool,
}

/// 持久化读取并按 `expand_override` 同步折叠状态
fn load_fold_state(
    ui: &Ui,
    key: egui::Id,
    default_open: bool,
    expand_override: Option<bool>,
) -> bool {
    let mut open = ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(key))
        .unwrap_or(default_open);
    if let Some(ov) = expand_override {
        open = ov;
        ui.ctx().data_mut(|d| d.insert_temp(key, open));
    }
    open
}

fn toggle_fold_state(ui: &Ui, key: egui::Id, current_open: bool) {
    ui.ctx().data_mut(|d| d.insert_temp(key, !current_open));
}

/// 绘制整行通栏选中/悬停矩形、细箭头、单行截断文字与极简悬停显隐眼睛
fn paint_tree_row(ui: &mut Ui, cfg: &TreeRowConfig<'_>) -> TreeRowResult {
    let avail_w = ui.available_width().max(60.0);
    let (row_rect, row_resp) =
        ui.allocate_exact_size(egui::vec2(avail_w, cfg.row_height), egui::Sense::hover());
    if !ui.is_rect_visible(row_rect) {
        return TreeRowResult {
            label_resp: row_resp,
            toggled_expand: false,
            toggled_eye: false,
        };
    }

    let indent_w = f32::from(cfg.level) * 14.0;
    let arrow_w = 14.0_f32;
    let eye_w = if cfg.eye_visible.is_some() {
        18.0_f32
    } else {
        0.0
    };

    let arrow_rect = egui::Rect::from_min_max(
        egui::pos2(row_rect.left() + indent_w, row_rect.top()),
        egui::pos2(
            (row_rect.left() + indent_w + arrow_w).min(row_rect.right()),
            row_rect.bottom(),
        ),
    );
    let eye_rect = egui::Rect::from_min_max(
        egui::pos2(
            (row_rect.right() - eye_w).max(arrow_rect.right()),
            row_rect.top(),
        ),
        row_rect.right_bottom(),
    );
    let label_rect = egui::Rect::from_min_max(
        egui::pos2(arrow_rect.right(), row_rect.top()),
        egui::pos2(eye_rect.left(), row_rect.bottom()),
    );

    let arrow_resp = if cfg.has_children {
        ui.interact(arrow_rect, cfg.id_seed.with("arrow"), egui::Sense::click())
    } else {
        ui.interact(
            arrow_rect,
            cfg.id_seed.with("arrow_noop"),
            egui::Sense::hover(),
        )
    };
    let eye_resp = if cfg.eye_visible.is_some() {
        Some(ui.interact(eye_rect, cfg.id_seed.with("eye"), egui::Sense::click()))
    } else {
        None
    };
    let label_resp = ui.interact(label_rect, cfg.id_seed.with("lbl"), egui::Sense::click());

    let row_hovered = row_rect.width() > 0.0 && ui.rect_contains_pointer(row_rect)
        || arrow_resp.hovered()
        || label_resp.hovered()
        || eye_resp.as_ref().is_some_and(|r| r.hovered());

    if ui.is_rect_visible(row_rect) {
        let painter = ui.painter();
        if cfg.selected {
            painter.rect_filled(row_rect, CornerRadius::same(2), theme::ACCENT_FILL);
        } else if row_hovered {
            painter.rect_filled(row_rect, CornerRadius::same(2), theme::HOVER_FILL);
        }

        // 1. 精致细折线折叠箭头
        if cfg.has_children {
            let c = arrow_rect.center();
            let stroke = Stroke::new(1.2, theme::TEXT_MUTED);
            if cfg.expanded {
                painter.line_segment(
                    [egui::pos2(c.x - 3.0, c.y - 1.5), egui::pos2(c.x, c.y + 2.0)],
                    stroke,
                );
                painter.line_segment(
                    [egui::pos2(c.x, c.y + 2.0), egui::pos2(c.x + 3.0, c.y - 1.5)],
                    stroke,
                );
            } else {
                painter.line_segment(
                    [egui::pos2(c.x - 1.5, c.y - 3.0), egui::pos2(c.x + 2.0, c.y)],
                    stroke,
                );
                painter.line_segment(
                    [egui::pos2(c.x + 2.0, c.y), egui::pos2(c.x - 1.5, c.y + 3.0)],
                    stroke,
                );
            }
        }

        // 2. 标签文字（隐藏态半透+删除线，选中态使用中粗字重）
        let text_col = if !cfg.visible {
            theme::TEXT_MUTED
        } else if cfg.selected {
            theme::TEXT_PRIMARY
        } else if cfg.level >= 3 {
            theme::TEXT_SECONDARY
        } else {
            theme::TEXT_PRIMARY
        };
        let font = if cfg.selected {
            egui::FontId::new(cfg.font_size, theme::semibold_family())
        } else {
            egui::FontId::new(cfg.font_size, egui::FontFamily::Proportional)
        };
        let check_pad = if cfg.completed_mark { 12.0 } else { 0.0 };
        let text_max_w = (label_rect.width() - 4.0 - check_pad).max(12.0);
        let mut job = egui::text::LayoutJob::single_section(
            cfg.label.to_string(),
            egui::TextFormat {
                font_id: font,
                color: text_col,
                strikethrough: if cfg.visible {
                    Stroke::NONE
                } else {
                    Stroke::new(1.0, theme::TEXT_MUTED)
                },
                ..Default::default()
            },
        );
        job.wrap = egui::text::TextWrapping {
            max_width: text_max_w,
            max_rows: 1,
            break_anywhere: true,
            overflow_character: Some('…'),
        };
        let galley = painter.layout_job(job);
        let text_pos = egui::pos2(
            label_rect.left() + 2.0,
            label_rect.center().y - galley.size().y * 0.5,
        );
        painter.galley(text_pos, galley.clone(), text_col);

        if cfg.completed_mark {
            let ck_x = (text_pos.x + galley.size().x + 4.0).min(label_rect.right() - 8.0);
            let ck_y = label_rect.center().y;
            let ck_stroke = Stroke::new(1.4, theme::WORKSHOP_GREEN);
            painter.line_segment(
                [egui::pos2(ck_x, ck_y), egui::pos2(ck_x + 2.5, ck_y + 2.5)],
                ck_stroke,
            );
            painter.line_segment(
                [
                    egui::pos2(ck_x + 2.5, ck_y + 2.5),
                    egui::pos2(ck_x + 6.5, ck_y - 2.5),
                ],
                ck_stroke,
            );
        }

        // 3. 右侧极简矢量眼睛（可见件仅悬停显现，隐藏件常驻琥珀斜杠眼）
        if let Some(vis) = cfg.eye_visible {
            let show_eye = !vis || row_hovered;
            if show_eye {
                let c = eye_rect.center();
                let eye_col = if !vis {
                    Color32::from_rgb(217, 119, 6)
                } else if eye_resp.as_ref().is_some_and(|r| r.hovered()) {
                    theme::TEXT_PRIMARY
                } else {
                    theme::TEXT_MUTED
                };
                paint_eye_glyph(painter, c, vis, eye_col);
            }
        }
    }

    let label_resp = if cfg.tooltip.is_empty() {
        label_resp
    } else {
        label_resp.on_hover_text(cfg.tooltip)
    };
    if let Some(er) = &eye_resp {
        let tip = if cfg.eye_visible == Some(false) {
            "恢复在三维视口中显示"
        } else {
            "在三维视口中隐藏"
        };
        let _ = er.clone().on_hover_text(tip);
    }

    TreeRowResult {
        label_resp,
        toggled_expand: cfg.has_children && arrow_resp.clicked(),
        toggled_eye: eye_resp.is_some_and(|r| r.clicked()),
    }
}

/// 用线条绘制紧凑 12×8 矢量眼睛/闭眼图标
fn paint_eye_glyph(painter: &egui::Painter, c: egui::Pos2, visible: bool, color: Color32) {
    let st = Stroke::new(1.1, color);
    // 上下眼睑弧线（四段折线拟合）
    painter.line_segment(
        [egui::pos2(c.x - 5.0, c.y), egui::pos2(c.x - 2.2, c.y - 2.8)],
        st,
    );
    painter.line_segment(
        [
            egui::pos2(c.x - 2.2, c.y - 2.8),
            egui::pos2(c.x + 2.2, c.y - 2.8),
        ],
        st,
    );
    painter.line_segment(
        [egui::pos2(c.x + 2.2, c.y - 2.8), egui::pos2(c.x + 5.0, c.y)],
        st,
    );
    painter.line_segment(
        [egui::pos2(c.x - 5.0, c.y), egui::pos2(c.x - 2.2, c.y + 2.8)],
        st,
    );
    painter.line_segment(
        [
            egui::pos2(c.x - 2.2, c.y + 2.8),
            egui::pos2(c.x + 2.2, c.y + 2.8),
        ],
        st,
    );
    painter.line_segment(
        [egui::pos2(c.x + 2.2, c.y + 2.8), egui::pos2(c.x + 5.0, c.y)],
        st,
    );
    if visible {
        painter.circle_filled(c, 1.4, color);
    } else {
        painter.line_segment(
            [
                egui::pos2(c.x - 4.5, c.y + 3.5),
                egui::pos2(c.x + 4.5, c.y - 3.5),
            ],
            Stroke::new(1.3, color),
        );
    }
}

/// 绘制左侧扁平化结构树面板
pub fn show_tree_panel(app: &mut PvStudioApp, ui: &mut Ui) {
    let prev_item_y = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;

    // 1. 极薄 22px 标题栏（对齐 aistudio-x `h-[22px]`）
    let hdr_frame = Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(Margin::symmetric(6, 0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(22.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("结构树")
                        .size(11.0)
                        .family(theme::semibold_family())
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
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("×").size(12.0).color(theme::TEXT_MUTED),
                            )
                            .frame(false),
                        )
                        .on_hover_text("收起结构树")
                        .clicked()
                    {
                        app.ui.show_tree_panel = false;
                    }
                    if small_svg_btn(ui, CadIcon::TreeCollapseAll, "全部收起").clicked() {
                        app.ui.tree_expand_override = Some(false);
                    }
                    if small_svg_btn(ui, CadIcon::TreeExpandAll, "全部展开").clicked() {
                        app.ui.tree_expand_override = Some(true);
                    }
                    // 按需搜索展开开关
                    let search_active = app.ui.tree_search_open || !app.ui.tree_search.is_empty();
                    let search_btn = ui
                        .add(
                            egui::Button::new(RichText::new("搜").size(10.0).color(
                                if search_active {
                                    theme::ACCENT_BLUE
                                } else {
                                    theme::TEXT_MUTED
                                },
                            ))
                            .fill(if search_active {
                                theme::ACCENT_FILL
                            } else {
                                Color32::TRANSPARENT
                            })
                            .stroke(if search_active {
                                Stroke::new(0.8, theme::HOVER_BORDER)
                            } else {
                                Stroke::NONE
                            })
                            .corner_radius(CornerRadius::same(2))
                            .min_size(egui::vec2(18.0, 17.0)),
                        )
                        .on_hover_text("展开/收起名称搜索框");
                    if search_btn.clicked() {
                        if app.ui.tree_search_open {
                            app.ui.tree_search_open = false;
                            app.ui.tree_search.clear();
                        } else {
                            app.ui.tree_search_open = true;
                        }
                    }

                    if let Some((ap_cnt, node_cnt, hidden_cnt)) = tree_stats {
                        if hidden_cnt > 0 {
                            let badge = ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("隐{hidden_cnt}"))
                                            .size(9.5)
                                            .family(theme::semibold_family())
                                            .color(Color32::from_rgb(180, 83, 9)),
                                    )
                                    .fill(Color32::from_rgb(254, 243, 199))
                                    .stroke(Stroke::new(0.8, Color32::from_rgb(253, 230, 138)))
                                    .corner_radius(CornerRadius::same(2)),
                                )
                                .on_hover_text(format!(
                                    "当前有 {hidden_cnt} 个构件处于隐藏状态，点击一键全显"
                                ));
                            if badge.clicked() {
                                app.dispatch_core_command(EngineCommand::ShowAllParts);
                            }
                        }
                        if ui.available_width() >= 66.0 {
                            ui.label(
                                RichText::new(format!("{ap_cnt}装·{node_cnt}项"))
                                    .size(10.0)
                                    .color(theme::TEXT_MUTED),
                            )
                            .on_hover_text(format!("共 {ap_cnt} 个装配点，合计 {node_cnt} 个构件"));
                        }
                    }
                });
            });
        });
    ui.painter().line_segment(
        [
            hdr_frame.response.rect.left_bottom(),
            hdr_frame.response.rect.right_bottom(),
        ],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );

    // 2. 紧凑操作栏（`+ 加装配点`，多装配点时紧贴 `自动重排 + 撤销`，搜索框按需展开）
    let action_frame = Frame::new()
        .fill(theme::SURFACE_WHITE)
        .inner_margin(Margin::symmetric(6, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                let btn_w = ui.available_width();
                let (add_rect, add_resp) =
                    ui.allocate_exact_size(egui::vec2(btn_w, 24.0), egui::Sense::click());
                if ui.is_rect_visible(add_rect) {
                    let bg = if add_resp.hovered() {
                        Color32::from_rgb(232, 241, 251)
                    } else {
                        Color32::from_rgb(248, 250, 252)
                    };
                    let stroke = Stroke::new(
                        1.0,
                        if add_resp.hovered() {
                            Color32::from_rgb(96, 165, 250)
                        } else {
                            theme::BORDER_LIGHT
                        },
                    );
                    ui.painter().rect(
                        add_rect,
                        CornerRadius::same(2),
                        bg,
                        stroke,
                        egui::StrokeKind::Inside,
                    );
                    let icon_sz = 13.0;
                    let text_galley = ui.painter().layout_no_wrap(
                        "加装配点".to_string(),
                        egui::FontId::proportional(11.5),
                        theme::TEXT_PRIMARY,
                    );
                    let total_w = icon_sz + 5.0 + text_galley.size().x;
                    let start_x = add_rect.center().x - total_w * 0.5;
                    let icon_rect = egui::Rect::from_center_size(
                        egui::pos2(start_x + icon_sz * 0.5, add_rect.center().y),
                        egui::vec2(icon_sz, icon_sz),
                    );
                    paint_icon(ui.painter(), icon_rect, CadIcon::AddAssembly, false);
                    ui.painter().galley(
                        egui::pos2(
                            start_x + icon_sz + 5.0,
                            add_rect.center().y - text_galley.size().y * 0.5,
                        ),
                        text_galley,
                        theme::TEXT_PRIMARY,
                    );
                }
                if add_resp.clicked() {
                    crate::app_overlays::open_new_assembly_point_modal(app, ui.ctx());
                }

                let (ap_count, undo_depth) = app
                    .engine
                    .current()
                    .map(|t| (t.doc.assemblies.len(), t.undo_depth()))
                    .unwrap_or((0, 0));
                if ap_count > 1 {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let undo_w = 50.0;
                        let arrange_w = (ui.available_width() - undo_w - 4.0).max(60.0);
                        let arrange_resp = ui
                            .add_sized(
                                [arrange_w, 22.0],
                                egui::Button::new(
                                    RichText::new("自动重排")
                                        .size(11.0)
                                        .color(theme::ACCENT_BLUE),
                                )
                                .fill(Color32::from_rgb(239, 246, 255))
                                .stroke(Stroke::new(0.9, Color32::from_rgb(191, 219, 254)))
                                .corner_radius(CornerRadius::same(2)),
                            )
                            .on_hover_text(
                                "按各装配点最大包络直径与安全间距沿 Y 轴并排对齐标高（支持 Ctrl+Z 撤销）",
                            );
                        if arrange_resp.clicked() && app.can_mutate_geometry("自动重排多装配点")
                        {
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
                                        .map(|((idx, ap), origin_mm)| {
                                            EngineCommand::UpdateAssemblyPoint {
                                                assembly_index: idx,
                                                name: ap.name.clone(),
                                                origin_mm,
                                                orientation: ap.orientation,
                                            }
                                        })
                                        .collect()
                                })
                                .unwrap_or_default();
                            if !cmds.is_empty() {
                                app.dispatch_core_command(EngineCommand::BatchTransaction {
                                    label: "自动排布多装配点".to_string(),
                                    commands: cmds,
                                });
                                app.engine.fit_current_view();
                            }
                        }

                        let undo_lbl = if undo_depth > 1 {
                            format!("撤销({undo_depth})")
                        } else {
                            "撤销".to_string()
                        };
                        let undo_resp = ui
                            .add_enabled(
                                undo_depth > 0,
                                egui::Button::new(RichText::new(undo_lbl).size(11.0))
                                    .min_size(egui::vec2(undo_w, 22.0))
                                    .corner_radius(CornerRadius::same(2)),
                            )
                            .on_hover_text("撤销上一步建模/重排操作 (Ctrl+Z)");
                        if undo_resp.clicked() {
                            app.dispatch_core_command(EngineCommand::Undo);
                        }
                    });
                }

                if app.ui.tree_search_open || !app.ui.tree_search.is_empty() {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        let clear_w = if app.ui.tree_search.is_empty() { 0.0 } else { 20.0 };
                        ui.add_sized(
                            [(ui.available_width() - clear_w).max(60.0), 21.0],
                            egui::TextEdit::singleline(&mut app.ui.tree_search)
                                .hint_text("按名称/规格/材料筛选..."),
                        );
                        if !app.ui.tree_search.is_empty() && ui.small_button("×").clicked() {
                            app.ui.tree_search.clear();
                        }
                    });
                }
            });
        });
    ui.painter().line_segment(
        [
            action_frame.response.rect.left_bottom(),
            action_frame.response.rect.right_bottom(),
        ],
        Stroke::new(1.0, theme::BORDER_SUBTLE),
    );

    // 3. 扁平化 3 层直达树区：装配点 -> 主构件 -> 直接平铺附属件/主构造子件 (-> 附属件子零件)
    let mut pending_cmds: Vec<EngineCommand> = Vec::new();
    let mut pending_select: Option<NodeId> = None;
    let mut pending_select_sub: Option<(NodeId, String, String)> = None;
    let mut pending_select_ap: Option<usize> = None;
    let mut pending_fit_node = false;
    let mut open_edit_node: Option<(NodeId, Option<String>)> = None;
    let mut open_insert_before: Option<(usize, usize, f64)> = None;
    let mut open_attach_dialog: Option<(NodeId, crate::dialogs::ActiveDialog)> = None;
    let mut open_ap_editor: Option<usize> = None;
    let mut copy_visual_node: Option<NodeId> = None;
    let mut paste_visual_node: Option<NodeId> = None;

    let query = app.ui.tree_search.trim().to_lowercase();
    // 进入树渲染前一次性构建检索索引与场景子件索引：
    // 检索为空时不构建小写文本索引（直接跳过全部匹配），避免空搜索也付出格式化代价。
    let (scene_sub_keys, fastener_node_ids, tree_index) = match app.engine.current() {
        Some(tab) => {
            let scene_sub_keys = collect_scene_sub_keys(
                tab.scene
                    .parts
                    .iter()
                    .map(|part| (part.node_id, part.sub_part_key.as_deref())),
            );
            let fastener_node_ids: HashSet<NodeId> = tab
                .scene
                .instanced_fasteners
                .iter()
                .map(|batch| batch.node_id)
                .collect();
            let tree_index =
                (!query.is_empty()).then(|| TreeSearchIndex::build(&tab.doc, &fastener_node_ids));
            (scene_sub_keys, fastener_node_ids, tree_index)
        }
        None => (HashMap::new(), HashSet::new(), None),
    };
    let copied_available = app.engine.copied_visual.is_some();
    let expand_override = app.ui.tree_expand_override.take();
    let active_sub_part = app.ui.selected_sub_part.clone();
    let active_ap_idx = app.ui.selected_assembly_idx;

    ScrollArea::vertical()
        .id_salt("ghpv_tree_scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            let _ = prev_item_y;
            let Some(tab) = app.engine.current() else {
                return;
            };
            let selected = tab.selected_node;
            let work_mode = tab.doc.work_mode;

            Frame::new()
                .inner_margin(Margin::symmetric(4, 4))
                .show(ui, |ui| {
                    for (ap_idx, ap) in tab.doc.assemblies.iter().enumerate() {
                        let ap_title = ap.display_title();
                        let ap_fold_key = ui.make_persistent_id(("ap_fold", ap.id));
                        let ap_open = load_fold_state(ui, ap_fold_key, true, expand_override);
                        let is_ap_sel = selected.is_none() && active_ap_idx == Some(ap_idx);
                        let ap_att_cnt: usize =
                            ap.main_chain.iter().map(|m| m.attachments.len()).sum();
                        let ap_tip = format!(
                            "{} — 主构件 {} 项 / 附属件 {} 项\n单击编辑装配点坐标/姿态 | 双击弹窗 | 右键更多操作",
                            ap_title,
                            ap.main_chain.len(),
                            ap_att_cnt
                        );

                        let ap_row = paint_tree_row(
                            ui,
                            &TreeRowConfig {
                                id_seed: ap_fold_key,
                                level: 0,
                                row_height: 21.0,
                                font_size: 11.5,
                                label: &ap_title,
                                tooltip: &ap_tip,
                                selected: is_ap_sel,
                                visible: true,
                                has_children: true,
                                expanded: ap_open,
                                eye_visible: None,
                                completed_mark: false,
                            },
                        );
                        if ap_row.toggled_expand {
                            toggle_fold_state(ui, ap_fold_key, ap_open);
                        }
                        if ap_row.label_resp.clicked() {
                            pending_select_ap = Some(ap_idx);
                        }
                        if ap_row.label_resp.double_clicked() {
                            pending_select_ap = Some(ap_idx);
                            open_ap_editor = Some(ap_idx);
                        }
                        ap_row.label_resp.context_menu(|ui| {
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

                        if !ap_open {
                            continue;
                        }

                        if ap.main_chain.is_empty() {
                            ui.label(
                                RichText::new("  (点击上方主构件添加)")
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                            );
                            continue;
                        }

                        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
                            let mc_has_fasteners = fastener_node_ids.contains(&mc.id);
                            let mc_sub_parts = main_component_sub_parts(mc, mc_has_fasteners);
                            if tree_index
                                .as_ref()
                                .is_some_and(|index| !index.main_matches(mc.id, &query))
                            {
                                continue;
                            }

                            let is_sel =
                                selected == Some(mc.id) && active_sub_part.as_ref().is_none_or(|(p, _, _)| *p != mc.id);
                            let mc_has_children =
                                !mc.attachments.is_empty() || !mc_sub_parts.is_empty();
                            let mc_fold_key = ui.make_persistent_id(("mc_fold", mc.id));
                            let mut mc_open =
                                load_fold_state(ui, mc_fold_key, true, expand_override);
                            if !query.is_empty() {
                                mc_open = true;
                            }
                            let mc_tip = format!(
                                "{} | {} — 双击打开详细参数",
                                mc.kind.spec_description(),
                                mc.material
                            );

                            let mc_row = paint_tree_row(
                                ui,
                                &TreeRowConfig {
                                    id_seed: mc_fold_key,
                                    level: 1,
                                    row_height: 20.0,
                                    font_size: 11.5,
                                    label: &mc.name,
                                    tooltip: &mc_tip,
                                    selected: is_sel,
                                    visible: mc.visual.visible,
                                    has_children: mc_has_children,
                                    expanded: mc_open,
                                    eye_visible: Some(mc.visual.visible),
                                    completed_mark: work_mode == WorkMode::Workshop
                                        && mc.mfg.stage == MfgStage::Completed,
                                },
                            );
                            if mc_row.toggled_expand {
                                toggle_fold_state(ui, mc_fold_key, mc_open);
                            }
                            if mc_row.toggled_eye {
                                let mut vis = mc.visual;
                                vis.visible = !vis.visible;
                                pending_cmds.push(EngineCommand::SetPartVisual {
                                    node_id: mc.id,
                                    visual: vis,
                                });
                            }
                            if mc_row.label_resp.clicked() {
                                pending_select = Some(mc.id);
                            }
                            if mc_row.label_resp.double_clicked() {
                                pending_select = Some(mc.id);
                                open_edit_node = Some((mc.id, None));
                            }
                            mc_row.label_resp.context_menu(|ui| {
                                if ui.button("编辑详细参数...").clicked() {
                                    pending_select = Some(mc.id);
                                    open_edit_node = Some((mc.id, None));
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
                                ui.menu_button("在此之前插入主构件 ▸", |ui| {
                                    match crate::app_overlays::render_insert_main_component_submenu(
                                        ui,
                                        ap_idx,
                                        mc_idx,
                                        mc.kind.end_diameter_mm(),
                                        &mc.material,
                                    ) {
                                        Some(crate::app_overlays::InsertBeforeAction::CylinderDialog(loc)) => {
                                            open_insert_before = Some(loc);
                                            ui.close();
                                        }
                                        Some(crate::app_overlays::InsertBeforeAction::Command(cmd)) => {
                                            pending_cmds.push(*cmd);
                                            ui.close();
                                        }
                                        None => {}
                                    }
                                });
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
                                if let Some((flip_label, flip_cmd)) =
                                    crate::app_overlays::flip_main_component_action(mc)
                                    && ui.button(flip_label).clicked()
                                {
                                    pending_cmds.push(flip_cmd);
                                    ui.close();
                                }
                                ui.separator();
                                if ui.button("隔离显示此构件").clicked() {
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

                            if !mc_open {
                                continue;
                            }

                            // 直接平铺主构件下挂附属件（去掉中间虚拟「附属件(N)」夹）
                            for att in &mc.attachments {
                                let sub_parts = attachment_sub_parts(att);
                                let att_matches = tree_index
                                    .as_ref()
                                    .is_none_or(|index| index.attachment_matches(att.id, &query));
                                if !att_matches {
                                    continue;
                                }

                                let att_sel = selected == Some(att.id)
                                    && active_sub_part.as_ref().is_none_or(|(p, _, _)| *p != att.id);
                                let att_has_subs = !sub_parts.is_empty();
                                let att_fold_key = ui.make_persistent_id(("att_sub", att.id));
                                let sub_hit = tree_index
                                    .as_ref()
                                    .is_some_and(|index| index.attachment_sub_matches(att.id, &query));
                                let att_sub_selected = active_sub_part
                                    .as_ref()
                                    .is_some_and(|(pid, _, _)| *pid == att.id);
                                let mut att_open = load_fold_state(
                                    ui,
                                    att_fold_key,
                                    att_sub_selected,
                                    expand_override,
                                );
                                if sub_hit {
                                    att_open = true;
                                }
                                let att_tip = format!(
                                    "{} | {} — 双击打开详细参数",
                                    att.kind.spec_description(),
                                    att.material
                                );

                                let att_row = paint_tree_row(
                                    ui,
                                    &TreeRowConfig {
                                        id_seed: att_fold_key,
                                        level: 2,
                                        row_height: 20.0,
                                        font_size: 11.5,
                                        label: &att.name,
                                        tooltip: &att_tip,
                                        selected: att_sel,
                                        visible: att.visual.visible,
                                        has_children: att_has_subs,
                                        expanded: att_open,
                                        eye_visible: Some(att.visual.visible),
                                        completed_mark: work_mode == WorkMode::Workshop
                                            && att.mfg.stage == MfgStage::Completed,
                                    },
                                );
                                if att_row.toggled_expand {
                                    toggle_fold_state(ui, att_fold_key, att_open);
                                }
                                if att_row.toggled_eye {
                                    let mut vis = att.visual;
                                    vis.visible = !vis.visible;
                                    pending_cmds.push(EngineCommand::SetPartVisual {
                                        node_id: att.id,
                                        visual: vis,
                                    });
                                }
                                if att_row.label_resp.clicked() {
                                    pending_select = Some(att.id);
                                }
                                if att_row.label_resp.double_clicked() {
                                    pending_select = Some(att.id);
                                    open_edit_node = Some((att.id, None));
                                }
                                att_row.label_resp.context_menu(|ui| {
                                    if ui.button("编辑详细参数...").clicked() {
                                        pending_select = Some(att.id);
                                        open_edit_node = Some((att.id, None));
                                        ui.close();
                                    }
                                    if ui.button("缩放到选中构件").clicked() {
                                        pending_select = Some(att.id);
                                        pending_fit_node = true;
                                        ui.close();
                                    }
                                    if ui.button("复制附属件").clicked() {
                                        pending_cmds.push(EngineCommand::DuplicateNode {
                                            node_id: att.id,
                                        });
                                        ui.close();
                                    }
                                    let circ_mirror = crate::app_overlays::derive_mirrored_attachment(
                                        att,
                                        mc.kind.axial_advance_mm(),
                                        crate::app_overlays::AttachmentMirrorMode::CircumferentialOpposite,
                                    );
                                    let axial_mirror = crate::app_overlays::derive_mirrored_attachment(
                                        att,
                                        mc.kind.axial_advance_mm(),
                                        crate::app_overlays::AttachmentMirrorMode::AxialOpposite,
                                    );
                                    if circ_mirror.is_some() || axial_mirror.is_some() {
                                        ui.menu_button("对称 / 镜像复制 ▸", |ui| {
                                            if let Some((new_name, new_kind)) = circ_mirror
                                                && ui.button("周向镜像 (+180°)").clicked()
                                            {
                                                pending_cmds.push(EngineCommand::AttachToMain {
                                                    parent_main_id: mc.id,
                                                    name: new_name,
                                                    material: att.material.clone(),
                                                    kind: new_kind,
                                                    visual: att.visual,
                                                });
                                                ui.close();
                                            }
                                            if let Some((new_name, new_kind)) = axial_mirror
                                                && ui.button("轴向镜像 (L - offset)").clicked()
                                            {
                                                pending_cmds.push(EngineCommand::AttachToMain {
                                                    parent_main_id: mc.id,
                                                    name: new_name,
                                                    material: att.material.clone(),
                                                    kind: new_kind,
                                                    visual: att.visual,
                                                });
                                                ui.close();
                                            }
                                        });
                                    }
                                    ui.separator();
                                    if ui.button("隐藏此构件 (H)").clicked() {
                                        let mut vis = att.visual;
                                        vis.visible = false;
                                        pending_cmds.push(EngineCommand::SetPartVisual {
                                            node_id: att.id,
                                            visual: vis,
                                        });
                                        ui.close();
                                    }
                                    if ui.button("隔离显示此构件").clicked() {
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
                                        copy_visual_node = Some(att.id);
                                        ui.close();
                                    }
                                    if copied_available && ui.button("粘贴外观颜色").clicked() {
                                        paste_visual_node = Some(att.id);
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

                                // 附属件 4 级子零件（仅显示简洁子件名，完整规格见 tooltip 与右侧详情卡）
                                if att_has_subs && att_open {
                                    let all_keys: Vec<String> = sub_parts
                                        .iter()
                                        .filter(|(k, _)| {
                                            scene_sub_keys
                                                .get(&att.id)
                                                .is_some_and(|keys| keys.contains(*k))
                                        })
                                        .map(|(k, _)| (*k).to_string())
                                        .collect();
                                    for (sub_idx, (sub_name, sub_spec)) in
                                        sub_parts.iter().enumerate()
                                    {
                                        let has_3d_subpart = scene_sub_keys
                                            .get(&att.id)
                                            .is_some_and(|keys| keys.contains(*sub_name));
                                        let sub_vis = att.visual.visible
                                            && (!has_3d_subpart
                                                || tab.doc.is_subpart_visible(att.id, sub_name));
                                        let is_sub_sel = active_sub_part
                                            .as_ref()
                                            .is_some_and(|(pid, sn, _)| {
                                                *pid == att.id && sn == sub_name
                                            });
                                        let tip = if sub_spec.is_empty() {
                                            (*sub_name).to_string()
                                        } else {
                                            format!("{sub_name} · {sub_spec}")
                                        };
                                        let sub_row = paint_tree_row(
                                            ui,
                                            &TreeRowConfig {
                                                id_seed: ui.make_persistent_id((
                                                    "att_sn", att.id, sub_idx,
                                                )),
                                                level: 3,
                                                row_height: 19.0,
                                                font_size: 10.5,
                                                label: sub_name,
                                                tooltip: &tip,
                                                selected: is_sub_sel,
                                                visible: sub_vis,
                                                has_children: false,
                                                expanded: false,
                                                eye_visible: has_3d_subpart.then_some(sub_vis),
                                                completed_mark: false,
                                            },
                                        );
                                        if sub_row.toggled_eye {
                                            pending_cmds.push(
                                                EngineCommand::ToggleSubPartVisible {
                                                    node_id: att.id,
                                                    sub_key: (*sub_name).to_string(),
                                                },
                                            );
                                        }
                                        if sub_row.label_resp.clicked() {
                                            pending_select = Some(att.id);
                                            pending_select_sub = Some((
                                                att.id,
                                                (*sub_name).to_string(),
                                                sub_spec.clone(),
                                            ));
                                        }
                                        if sub_row.label_resp.double_clicked() {
                                            pending_select = Some(att.id);
                                            pending_select_sub = Some((
                                                att.id,
                                                (*sub_name).to_string(),
                                                sub_spec.clone(),
                                            ));
                                            // 票1 E6①：双击构造子件打开父构件弹窗时携带子件名，用于播种初始页签
                                            open_edit_node =
                                                Some((att.id, Some((*sub_name).to_string())));
                                        }
                                        if has_3d_subpart {
                                            sub_row.label_resp.context_menu(|ui| {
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
                                                if ui.button("隔离显示此子零件").clicked() {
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
                                    }
                                }
                            }

                            // 主构件自身构造子件（无中间文件夹，直接平铺在主构件下）
                            if !mc_sub_parts.is_empty() {
                                let all_keys: Vec<String> = mc_sub_parts
                                    .iter()
                                    .filter(|(k, _)| {
                                        scene_sub_keys
                                            .get(&mc.id)
                                            .is_some_and(|keys| keys.contains(*k))
                                    })
                                    .map(|(k, _)| (*k).to_string())
                                    .collect();
                                for (sub_idx, (sub_name, sub_spec)) in
                                    mc_sub_parts.iter().enumerate()
                                {
                                    let sub_matches = tree_index.as_ref().is_none_or(|index| {
                                        index.main_sub_matches(mc.id, sub_idx, &query)
                                    });
                                    if !sub_matches {
                                        continue;
                                    }
                                    let has_3d_subpart = scene_sub_keys
                                        .get(&mc.id)
                                        .is_some_and(|keys| keys.contains(*sub_name));
                                    let sub_vis = mc.visual.visible
                                        && (!has_3d_subpart
                                            || tab.doc.is_subpart_visible(mc.id, sub_name));
                                    let is_sub_sel = active_sub_part
                                        .as_ref()
                                        .is_some_and(|(pid, sn, _)| *pid == mc.id && sn == sub_name);
                                    let tip = if sub_spec.is_empty() {
                                        (*sub_name).to_string()
                                    } else {
                                        format!("{sub_name} · {sub_spec}")
                                    };
                                    let sub_row = paint_tree_row(
                                        ui,
                                        &TreeRowConfig {
                                            id_seed: ui.make_persistent_id((
                                                "mc_sn", mc.id, sub_idx,
                                            )),
                                            level: 2,
                                            row_height: 19.0,
                                            font_size: 10.5,
                                            label: sub_name,
                                            tooltip: &tip,
                                            selected: is_sub_sel,
                                            visible: sub_vis,
                                            has_children: false,
                                            expanded: false,
                                            eye_visible: has_3d_subpart.then_some(sub_vis),
                                            completed_mark: false,
                                        },
                                    );
                                    if sub_row.toggled_eye {
                                        pending_cmds.push(EngineCommand::ToggleSubPartVisible {
                                            node_id: mc.id,
                                            sub_key: (*sub_name).to_string(),
                                        });
                                    }
                                    if sub_row.label_resp.clicked() {
                                        pending_select = Some(mc.id);
                                        pending_select_sub = Some((
                                            mc.id,
                                            (*sub_name).to_string(),
                                            sub_spec.clone(),
                                        ));
                                    }
                                    if sub_row.label_resp.double_clicked() {
                                        pending_select = Some(mc.id);
                                        pending_select_sub = Some((
                                            mc.id,
                                            (*sub_name).to_string(),
                                            sub_spec.clone(),
                                        ));
                                        // 票1 E6①：双击构造子件打开父构件弹窗时携带子件名，用于播种初始页签
                                        open_edit_node =
                                            Some((mc.id, Some((*sub_name).to_string())));
                                    }
                                    if has_3d_subpart {
                                        sub_row.label_resp.context_menu(|ui| {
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
                                            if ui.button("隔离显示此子零件").clicked() {
                                                pending_cmds.push(EngineCommand::IsolateSubPart {
                                                    node_id: mc.id,
                                                    sub_key: (*sub_name).to_string(),
                                                    all_sub_keys: all_keys.clone(),
                                                });
                                                ui.close();
                                            }
                                            if ui.button("恢复全部显示").clicked() {
                                                pending_cmds.push(EngineCommand::ShowAllParts);
                                                ui.close();
                                            }
                                        });
                                    }
                                }
                            }
                        }
                    }
                });
        });

    // 执行本帧收集的树操作命令
    if let Some(ap_idx) = pending_select_ap {
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = None;
        }
        app.ui.selected_sub_part = None;
        app.ui.selected_assembly_idx = Some(ap_idx);
        app.ui.active_field_hint = None;
        app.ui.inspector_assembly_draft = None;
        if app.ui.inspector_tab == crate::inspector_panel::InspectorTab::Properties {
            app.ui.prop_subtab = 0;
        }
    } else if let Some(id) = pending_select {
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = Some(id);
        }
        app.ui.selected_assembly_idx = None;
        app.ui.selected_sub_part = pending_select_sub;
        app.ui.active_field_hint = None;
        if app.ui.inspector_tab == crate::inspector_panel::InspectorTab::Properties {
            app.ui.prop_subtab = 0;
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
            other => {
                let mutates_geometry = !matches!(
                    other,
                    EngineCommand::IsolatePart { .. }
                        | EngineCommand::ShowAllParts
                        | EngineCommand::SetPartVisual { .. }
                        | EngineCommand::SetMfgStage { .. }
                );
                if !mutates_geometry || app.can_mutate_geometry("左树右键修改构件") {
                    app.dispatch_core_command(other);
                }
            }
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
        if let Some(ap) = app
            .engine
            .current()
            .and_then(|t| t.doc.assemblies.get(ap_idx))
        {
            let (orientation_mode, yaw_deg, pitch_deg) =
                crate::dialogs::ApOrientationMode::from_orientation(ap.orientation);
            app.dialogs.active_dialog = Some(crate::dialogs::ActiveDialog::AssemblyPointEditor {
                assembly_index: ap_idx,
                name: ap.name.clone(),
                origin_mm: ap.origin_mm,
                orientation_mode,
                yaw_deg,
                pitch_deg,
                dup_offset_mm: [0.0, 0.0, 2600.0],
            });
        }
    } else if let Some((_id, sub_hint)) = open_edit_node {
        app.open_edit_dialog_for_selected_with_sub_hint(sub_hint.as_deref());
    }
}

/// 在元件树标题栏渲染紧凑 18×18 SVG 图标按钮
fn small_svg_btn(ui: &mut Ui, icon: CadIcon, tooltip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::click());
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
        ui.painter().rect(
            rect,
            CornerRadius::same(2),
            bg,
            border,
            egui::StrokeKind::Inside,
        );
        paint_icon(ui.painter(), rect.shrink(2.0), icon, false);
    }
    resp.on_hover_text(tooltip)
}

/// 单个节点（主构件/附属件）的预计算小写检索文本
struct NodeSearchText {
    /// 节点名称小写（主构件子件行过滤沿用「名称命中即全显示」语义）
    name_lower: String,
    /// 名称/材料/规格拼接后的小写文本
    own_lower: String,
    /// 全部子零件「名称+规格」拼接后的小写文本
    subs_lower: String,
    /// 逐个子零件「名称+规格」小写文本（与子零件清单顺序一致）
    sub_texts_lower: Vec<String>,
}

impl NodeSearchText {
    fn new(name: &str, material: &str, spec: &str, sub_parts: &[(&'static str, String)]) -> Self {
        let mut own_lower = String::new();
        for field in [name, material, spec] {
            own_lower.push_str(&field.to_lowercase());
            own_lower.push('\n');
        }
        let mut subs_lower = String::new();
        let mut sub_texts_lower = Vec::with_capacity(sub_parts.len());
        for (sub_name, sub_spec) in sub_parts {
            let mut text = String::new();
            text.push_str(&sub_name.to_lowercase());
            text.push('\n');
            text.push_str(&sub_spec.to_lowercase());
            subs_lower.push_str(&text);
            subs_lower.push('\n');
            sub_texts_lower.push(text);
        }
        Self {
            name_lower: name.to_lowercase(),
            own_lower,
            subs_lower,
            sub_texts_lower,
        }
    }
}

/// 左侧结构树检索索引：进入树渲染前一次性构建，避免逐行 `to_lowercase` /
/// `spec_description` 与 O(行×零件) 场景子件扫描。
struct TreeSearchIndex {
    nodes: HashMap<NodeId, NodeSearchText>,
    /// 主构件整行命中文本 = 自身 + 构造子件 + 全部附属件（含附属件子件）
    main_rows: HashMap<NodeId, String>,
}

impl TreeSearchIndex {
    fn build(doc: &PvDocument, fastener_node_ids: &HashSet<NodeId>) -> Self {
        let mut nodes = HashMap::new();
        let mut main_rows = HashMap::new();
        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                let mc_subs = main_component_sub_parts(mc, fastener_node_ids.contains(&mc.id));
                let mc_text = NodeSearchText::new(
                    &mc.name,
                    &mc.material,
                    &mc.kind.spec_description(),
                    &mc_subs,
                );
                let mut row = String::new();
                row.push_str(&mc_text.own_lower);
                row.push_str(&mc_text.subs_lower);
                for att in &mc.attachments {
                    let att_subs = attachment_sub_parts(att);
                    let att_text = NodeSearchText::new(
                        &att.name,
                        &att.material,
                        &att.kind.spec_description(),
                        &att_subs,
                    );
                    row.push_str(&att_text.own_lower);
                    row.push_str(&att_text.subs_lower);
                    nodes.insert(att.id, att_text);
                }
                nodes.insert(mc.id, mc_text);
                main_rows.insert(mc.id, row);
            }
        }
        Self { nodes, main_rows }
    }

    fn main_matches(&self, mc_id: NodeId, query_lower: &str) -> bool {
        self.main_rows
            .get(&mc_id)
            .is_some_and(|row| row.contains(query_lower))
    }

    fn attachment_matches(&self, att_id: NodeId, query_lower: &str) -> bool {
        self.nodes.get(&att_id).is_some_and(|node| {
            node.own_lower.contains(query_lower) || node.subs_lower.contains(query_lower)
        })
    }

    fn attachment_sub_matches(&self, att_id: NodeId, query_lower: &str) -> bool {
        self.nodes
            .get(&att_id)
            .is_some_and(|node| node.subs_lower.contains(query_lower))
    }

    fn main_sub_matches(&self, mc_id: NodeId, sub_idx: usize, query_lower: &str) -> bool {
        self.nodes.get(&mc_id).is_some_and(|node| {
            node.name_lower.contains(query_lower)
                || node
                    .sub_texts_lower
                    .get(sub_idx)
                    .is_some_and(|text| text.contains(query_lower))
        })
    }
}

/// 构建 `NodeId → 三维场景实际存在的子零件 key 集合` 索引，
/// 替代子件行逐行扫描 `scene.parts` 的 O(行×零件) 判定。
fn collect_scene_sub_keys<'a>(
    parts: impl IntoIterator<Item = (NodeId, Option<&'a str>)>,
) -> HashMap<NodeId, HashSet<String>> {
    let mut out: HashMap<NodeId, HashSet<String>> = HashMap::new();
    for (node_id, key) in parts {
        if let Some(key) = key {
            out.entry(node_id).or_default().insert(key.to_string());
        }
    }
    out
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
    fn tree_search_index_matches_attachment_sub_parts() -> Result<(), &'static str> {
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
        let target_id = shell_with_att.id;
        let saddle_id = shell_with_att
            .attachments
            .iter()
            .find(|a| matches!(a.kind, AttachmentKind::Saddle { .. }))
            .map(|a| a.id)
            .ok_or("saddle attachment should exist")?;
        let index = TreeSearchIndex::build(&doc, &HashSet::new());

        assert!(
            index.main_matches(target_id, "垫板"),
            "搜索鞍座子零件「垫板」应命中父主构件"
        );
        assert!(
            index.main_matches(target_id, "腹板"),
            "搜索鞍座子零件「腹板」应命中父主构件"
        );
        assert!(
            index.attachment_sub_matches(saddle_id, "垫板"),
            "附属件自身应记录子零件命中（用于搜索时自动展开）"
        );
        assert!(
            !index.main_matches(target_id, "__不存在的关键字__"),
            "不相关关键字不应误命中"
        );
        assert!(
            !index.attachment_matches(saddle_id, "__不存在的关键字__"),
            "不相关关键字不应误命中附属件"
        );
        Ok(())
    }

    #[test]
    fn tree_search_index_matches_case_insensitive_text() {
        // 索引内所有可检索文本均已小写化，查询侧只需一次 to_lowercase。
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let index = TreeSearchIndex::build(&doc, &HashSet::new());
        let Some(mc) = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .next()
        else {
            return;
        };
        assert!(
            index.main_matches(mc.id, &mc.name.to_lowercase()),
            "主构件名称（小写）应命中自身"
        );
        assert!(
            index.main_matches(mc.id, &mc.material.to_lowercase()),
            "主构件材料（小写）应命中自身"
        );
    }

    #[test]
    fn scene_sub_key_index_groups_parts_by_node() {
        let index = collect_scene_sub_keys([
            (7_u64, Some("垫片")),
            (7_u64, Some("管法兰")),
            (8_u64, None),
            (9_u64, Some("垫板")),
        ]);
        assert_eq!(index.get(&7).map(HashSet::len), Some(2));
        assert!(index.get(&7).is_some_and(|keys| keys.contains("垫片")));
        assert!(!index.contains_key(&8), "无子件 key 的构件不入索引");
        assert!(index.get(&9).is_some_and(|keys| keys.contains("垫板")));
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
