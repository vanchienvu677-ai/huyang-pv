//! 左侧扁平化结构树面板（紧凑 CAD 行样式、通栏高亮、悬停显隐眼睛与 3 层直达装配树）

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_model::NodeId;
use pv_ui_kit::icons::{CadIcon, paint_icon};
use pv_ui_kit::theme;

mod history_drawer;
mod naming_template;
mod sub_parts;
mod tree_actions;
mod view_cache;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use view_cache::{FlatRowKind, FlatTreeRow, TREE_ROW_H, TreeViewCache, fold_epoch_id};

/// 通栏树行渲染参数
struct TreeRowConfig<'a> {
    id_seed: egui::Id,
    level: u8,
    row_height: f32,
    font_size: f32,
    icon: Option<CadIcon>,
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

fn toggle_fold_state(ui: &Ui, key: egui::Id, current_open: bool) {
    ui.ctx().data_mut(|d| {
        d.insert_temp(key, !current_open);
        // 折叠状态变化推进树视图缓存代次，触发下一帧可见行列表重算
        let epoch_key = fold_epoch_id();
        let cur: u64 = d.get_temp(epoch_key).unwrap_or(0);
        d.insert_temp(epoch_key, cur.wrapping_add(1));
    });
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

        // 2. 构件类型图标 + 标签文字（隐藏态半透+删除线，选中态使用中粗字重）
        let mut text_left = label_rect.left() + 2.0;
        if let Some(icon) = cfg.icon {
            let icon_rect = egui::Rect::from_center_size(
                egui::pos2(label_rect.left() + 8.0, label_rect.center().y),
                egui::vec2(13.0, 13.0),
            );
            paint_icon(painter, icon_rect, icon, cfg.selected);
            text_left = label_rect.left() + 17.0;
        }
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
        let text_max_w = (label_rect.right() - text_left - 2.0 - check_pad).max(12.0);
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
        let text_pos = egui::pos2(text_left, label_rect.center().y - galley.size().y * 0.5);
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
                            .on_hover_text(format!(
                                "按各装配点最大包络直径与安全间距沿 Y 轴并排对齐标高（支持 {} 撤销）",
                                pv_engine::SHORTCUT_UNDO
                            ));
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
                        let undo_step_hint = app
                            .engine
                            .current()
                            .and_then(|t| t.last_undo_label())
                            .map(|lbl| format!("撤销：{lbl}"))
                            .unwrap_or_else(|| "撤销上一步建模/重排操作".to_string());
                        let undo_resp = ui
                            .add_enabled(
                                undo_depth > 0,
                                egui::Button::new(RichText::new(undo_lbl).size(11.0))
                                    .min_size(egui::vec2(undo_w, 22.0))
                                    .corner_radius(CornerRadius::same(2)),
                            )
                            .on_hover_text(format!("{undo_step_hint} ({})", pv_engine::SHORTCUT_UNDO));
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
    tree_actions::render_tree_rename_bar(app, ui);

    // 3. 扁平化虚拟化树区：按 `(tab_uid, scene_revision)` 缓存结构索引与可见行，
    //    `ScrollArea::show_rows` 只布局与绘制视口内的行（票4 T4-C 60fps 热路径优化）
    let mut actions = TreeRowActions::default();
    let query = app.ui.tree_search.trim().to_lowercase();
    let copied_available = app.engine.copied_visual.is_some();
    let expand_override = app.ui.tree_expand_override.take();
    let active_sub_part = app.ui.selected_sub_part.clone();
    let active_ap_idx = app.ui.selected_assembly_idx;
    // P1-3 修复：全局展开/收起覆盖时先把全部 AP/MC/Att 折叠键值持久化回 ctx.data 并推进折叠代次，
    // 防止用户后续单点节点或触发建模（revision 推进）时折叠状态回弹。
    if let Some(ov) = expand_override {
        if let Some(tab) = app.engine.current() {
            persist_expand_override_to_ctx(ui.ctx(), &tab.doc, ov);
        }
        bump_fold_epoch(ui.ctx());
    }
    let fold_epoch: u64 = ui.ctx().data(|d| d.get_temp(fold_epoch_id())).unwrap_or(0);

    let cache: Arc<TreeViewCache> = {
        let cache_id = egui::Id::NULL.with("pv_tree_view_cache");
        let prev = ui
            .ctx()
            .data(|d| d.get_temp::<Arc<TreeViewCache>>(cache_id));
        let (tab_uid, rev, doc_ref) = match app.engine.current() {
            Some(tab) => (tab.tab_uid, tab.scene.revision, Some(&tab.doc)),
            None => (0_u64, 0_u64, None),
        };
        let probe = fold_probe(ui.ctx());
        match prev
            .as_ref()
            .filter(|c| c.matches(tab_uid, rev, &query, fold_epoch))
        {
            Some(fresh) => Arc::clone(fresh),
            None => {
                // 仅键不匹配的低频路径收集场景子件索引与实例紧固件清单
                let (scene_keys, fastener_ids) = match app.engine.current() {
                    Some(tab) => (
                        view_cache::collect_scene_sub_keys(
                            tab.scene
                                .parts
                                .iter()
                                .map(|part| (part.node_id, part.sub_part_key.as_deref())),
                        ),
                        tab.scene
                            .instanced_fasteners
                            .iter()
                            .map(|batch| batch.node_id)
                            .collect::<HashSet<NodeId>>(),
                    ),
                    None => (HashMap::new(), HashSet::new()),
                };
                let rebuilt = TreeViewCache::refresh(
                    prev.as_ref().and_then(|c| {
                        (c.tab_uid == tab_uid && c.scene_revision == rev)
                            .then(|| c.clone_reusable())
                    }),
                    tab_uid,
                    rev,
                    &query,
                    doc_ref,
                    &scene_keys,
                    &fastener_ids,
                    &probe,
                    expand_override,
                    fold_epoch,
                );
                let arc = Arc::new(rebuilt);
                ui.ctx()
                    .data_mut(|d| d.insert_temp(cache_id, Arc::clone(&arc)));
                arc
            }
        }
    };

    ScrollArea::vertical()
        .id_salt("ghpv_tree_scroll")
        .max_height((ui.available_height() - 34.0).max(120.0))
        .auto_shrink([false, false])
        .show_rows(ui, TREE_ROW_H, cache.rows.len(), |ui, range| {
            // P2 修复：闭合内部与外部一致保持 0 纵向间距，消除长树滚动每行 1px 累计高度错位
            ui.spacing_mut().item_spacing.y = 0.0;
            let Some(tab) = app.engine.current() else {
                return;
            };
            let frame_ctx = TreeFrameCtx {
                selected: tab.selected_node,
                active_sub_part,
                active_ap_idx,
                copied_available,
            };
            for row_idx in range {
                let Some(row) = cache.rows.get(row_idx) else {
                    continue;
                };
                render_flat_tree_row(app, ui, row, tab, &frame_ctx, &mut actions);
            }
        });

    // 执行本帧收集的树操作命令
    if let Some(ap_idx) = actions.pending_select_ap {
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
    } else if let Some(id) = actions.pending_select {
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = Some(id);
        }
        app.ui.selected_assembly_idx = None;
        app.ui.selected_sub_part = actions.pending_select_sub;
        app.ui.active_field_hint = None;
        if app.ui.inspector_tab == crate::inspector_panel::InspectorTab::Properties {
            app.ui.prop_subtab = 0;
        }
    }
    if actions.pending_fit_node {
        app.engine.fit_selected_node();
    }
    if let Some(id) = actions.copy_visual_node
        && let Some(vis) = app.engine.current().and_then(|t| t.doc.get_visual(id))
    {
        app.engine.copied_visual = Some(vis);
        app.engine.status_message = "已吸取选中构件颜色与透明度（外观格式刷）".to_string();
    }
    if let Some(id) = actions.paste_visual_node
        && let Some(vis) = app.engine.copied_visual
    {
        actions.pending_cmds.push(EngineCommand::SetPartVisual {
            node_id: id,
            visual: vis,
        });
    }
    for cmd in actions.pending_cmds {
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
    if let Some((nid, cur_name)) = actions.rename_node {
        tree_actions::begin_tree_rename(ui.ctx(), nid, &cur_name);
    }
    if let Some((parent_id, att_id, move_up)) = actions.reorder_att {
        tree_actions::execute_reorder_sibling_attachment(app, parent_id, att_id, move_up);
    } else if let Some(parent_id) = actions.sort_parent_atts {
        tree_actions::execute_sort_sibling_attachments(app, parent_id);
    }
    if let Some((parent_id, dlg)) = actions.open_attach_dialog {
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = Some(parent_id);
        }
        app.open_new_dialog(dlg);
    } else if let Some((ap_idx, ins_idx, di)) = actions.open_insert_before {
        app.open_new_dialog(crate::dialogs::ActiveDialog::new_cylinder_insert_before(
            di, ap_idx, ins_idx,
        ));
    } else if let Some(ap_idx) = actions.open_ap_editor {
        if let Some(ap) = app
            .engine
            .current()
            .and_then(|t| t.doc.assemblies.get(ap_idx))
        {
            let (orientation_mode, yaw_deg, pitch_deg) =
                crate::dialogs::ApOrientationMode::from_orientation(ap.orientation);
            app.open_active_dialog(crate::dialogs::ActiveDialog::AssemblyPointEditor {
                assembly_index: ap_idx,
                name: ap.name.clone(),
                origin_mm: ap.origin_mm,
                orientation_mode,
                yaw_deg,
                pitch_deg,
                dup_offset_mm: [0.0, 0.0, 2600.0],
            });
        }
    } else if let Some((_id, sub_hint)) = actions.open_edit_node {
        app.open_edit_dialog_for_selected_with_sub_hint(sub_hint.as_deref());
    }
    history_drawer::render_history_drawer(app, ui);
}

/// 单帧行渲染上下文（选中态与帧级开关，渲染阶段动态判定）
pub(super) struct TreeFrameCtx {
    pub(super) selected: Option<NodeId>,
    pub(super) active_sub_part: Option<(NodeId, String, String)>,
    pub(super) active_ap_idx: Option<usize>,
    pub(super) copied_available: bool,
}

/// 单帧行交互动作收集器（`show_rows` 闭包内填充，帧末统一结算，替代原零散 pending 变量）
#[derive(Default)]
pub(super) struct TreeRowActions {
    pub(super) pending_cmds: Vec<EngineCommand>,
    pub(super) pending_select: Option<NodeId>,
    pub(super) pending_select_sub: Option<(NodeId, String, String)>,
    pub(super) pending_select_ap: Option<usize>,
    pub(super) pending_fit_node: bool,
    pub(super) open_edit_node: Option<(NodeId, Option<String>)>,
    pub(super) open_insert_before: Option<(usize, usize, f64)>,
    pub(super) open_attach_dialog: Option<(NodeId, crate::dialogs::ActiveDialog)>,
    pub(super) open_ap_editor: Option<usize>,
    pub(super) copy_visual_node: Option<NodeId>,
    pub(super) paste_visual_node: Option<NodeId>,
    pub(super) rename_node: Option<(NodeId, String)>,
    pub(super) reorder_att: Option<(NodeId, NodeId, bool)>,
    pub(super) sort_parent_atts: Option<NodeId>,
}

/// 推进折叠状态代次（折叠交互 / 全局展开收起），驱动下一帧可见行列表重算
fn bump_fold_epoch(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        let key = fold_epoch_id();
        let cur: u64 = d.get_temp(key).unwrap_or(0);
        d.insert_temp(key, cur.wrapping_add(1));
    });
}

/// 将全局「全部展开 / 全部收起」落盘写入每个节点对应的折叠状态持久化键
fn persist_expand_override_to_ctx(ctx: &egui::Context, doc: &pv_model::PvDocument, open: bool) {
    ctx.data_mut(|d| {
        for ap in &doc.assemblies {
            d.insert_temp(egui::Id::NULL.with(("ap_fold", ap.id)), open);
            for mc in &ap.main_chain {
                d.insert_temp(egui::Id::NULL.with(("mc_fold", mc.id)), open);
                for att in &mc.attachments {
                    d.insert_temp(egui::Id::NULL.with(("att_sub", att.id)), open);
                }
            }
        }
    });
}

/// 构造折叠状态探针：视图缓存重建可见行列表时按行种类读取折叠持久化状态
/// （装配点/主构件默认展开，附属件默认收起，与旧 `load_fold_state` 默认口径一致）
fn fold_probe(ctx: &egui::Context) -> impl Fn(u8, NodeId) -> bool + '_ {
    move |tag, id| {
        let (key, default_open) = match tag {
            view_cache::FOLD_TAG_AP => (egui::Id::NULL.with(("ap_fold", id)), true),
            view_cache::FOLD_TAG_MC => (egui::Id::NULL.with(("mc_fold", id)), true),
            _ => (egui::Id::NULL.with(("att_sub", id)), false),
        };
        ctx.data(|d| d.get_temp::<bool>(key))
            .unwrap_or(default_open)
    }
}

/// 渲染一行扁平化树行（按行种类分派，交互动作统一记入 `actions` 帧末结算）
fn render_flat_tree_row(
    app: &PvStudioApp,
    ui: &mut Ui,
    row: &FlatTreeRow,
    tab: &pv_engine::DocumentTab,
    ctx: &TreeFrameCtx,
    actions: &mut TreeRowActions,
) {
    match row.kind {
        FlatRowKind::AssemblyPoint => render_ap_row(ui, row, tab, ctx, actions),
        FlatRowKind::EmptyHint => render_hint_row(ui, row),
        FlatRowKind::Main => {
            render_main_row(app, ui, row, tab, ctx, actions);
        }
        FlatRowKind::Attachment => {
            render_attachment_row(ui, row, tab, ctx, actions);
        }
        FlatRowKind::SubPart { parent_is_main } => {
            render_sub_part_row(ui, row, ctx, actions, parent_is_main);
        }
    }
}

/// 装配点行：单击选中装配点 / 双击弹窗编辑 / 右键坐标姿态与复制删除
fn render_ap_row(
    ui: &mut Ui,
    row: &FlatTreeRow,
    tab: &pv_engine::DocumentTab,
    ctx: &TreeFrameCtx,
    actions: &mut TreeRowActions,
) {
    let is_ap_sel = ctx.selected.is_none() && ctx.active_ap_idx == Some(row.ap_idx);
    let ap_row = paint_tree_row(
        ui,
        &TreeRowConfig {
            id_seed: row.id_seed,
            level: row.level,
            row_height: row.row_height,
            font_size: row.font_size,
            icon: row.icon,
            label: &row.label,
            tooltip: &row.tip,
            selected: is_ap_sel,
            visible: true,
            has_children: true,
            expanded: row.expanded,
            eye_visible: None,
            completed_mark: false,
        },
    );
    if ap_row.toggled_expand {
        toggle_fold_state(ui, row.id_seed, row.expanded);
    }
    if ap_row.label_resp.clicked() {
        actions.pending_select_ap = Some(row.ap_idx);
    }
    if ap_row.label_resp.double_clicked() {
        actions.pending_select_ap = Some(row.ap_idx);
        actions.open_ap_editor = Some(row.ap_idx);
    }
    ap_row.label_resp.context_menu(|ui| {
        if ui.button("编辑装配点坐标/姿态...").clicked() {
            actions.open_ap_editor = Some(row.ap_idx);
            ui.close();
        }
        if ui.button("一键切换立/卧姿态").clicked() {
            actions.pending_cmds.push(EngineCommand::ToggleOrientation {
                assembly_index: row.ap_idx,
            });
            ui.close();
        }
        if ui.button("复制整条装配点（重叠式机组）").clicked() {
            actions
                .pending_cmds
                .push(EngineCommand::DuplicateAssemblyPoint {
                    assembly_index: row.ap_idx,
                    offset_mm: [0.0, 0.0, 2600.0],
                });
            ui.close();
        }
        if tab.doc.assemblies.len() > 1 && ui.button("删除装配点").clicked() {
            actions
                .pending_cmds
                .push(EngineCommand::DeleteAssemblyPoint {
                    assembly_index: row.ap_idx,
                });
            ui.close();
        }
    });
}

/// 空装配点占位提示行（不可交互，保持 20px 虚拟化行高节奏）
fn render_hint_row(ui: &mut Ui, row: &FlatTreeRow) {
    let avail_w = ui.available_width().max(60.0);
    let (rect, _) =
        ui.allocate_exact_size(egui::vec2(avail_w, row.row_height), egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        let pos = egui::pos2(rect.left() + 18.0, rect.center().y);
        ui.painter().text(
            pos,
            egui::Align2::LEFT_CENTER,
            &row.label,
            egui::FontId::proportional(row.font_size),
            theme::TEXT_MUTED,
        );
    }
}

/// 主构件行：眼睛显隐 / 单击选中 / 双击编辑 / 右键完整构件菜单（与原逐帧树一致）
fn render_main_row(
    app: &PvStudioApp,
    ui: &mut Ui,
    row: &FlatTreeRow,
    tab: &pv_engine::DocumentTab,
    ctx: &TreeFrameCtx,
    actions: &mut TreeRowActions,
) {
    let Some(mc) = tab.doc.find_main(row.node_id) else {
        return;
    };
    let chain_len = tab
        .doc
        .assemblies
        .get(row.ap_idx)
        .map(|a| a.main_chain.len())
        .unwrap_or(0);
    let is_sel = ctx.selected == Some(row.node_id)
        && ctx
            .active_sub_part
            .as_ref()
            .is_none_or(|(p, _, _)| *p != row.node_id);
    let mc_row = paint_tree_row(
        ui,
        &TreeRowConfig {
            id_seed: row.id_seed,
            level: row.level,
            row_height: row.row_height,
            font_size: row.font_size,
            icon: row.icon,
            label: &row.label,
            tooltip: &row.tip,
            selected: is_sel,
            visible: row.visible,
            has_children: row.has_children,
            expanded: row.expanded,
            eye_visible: row.eye_visible,
            completed_mark: row.completed_mark,
        },
    );
    if mc_row.toggled_expand {
        toggle_fold_state(ui, row.id_seed, row.expanded);
    }
    if mc_row.toggled_eye {
        let mut vis = row.visual;
        vis.visible = !vis.visible;
        actions.pending_cmds.push(EngineCommand::SetPartVisual {
            node_id: row.node_id,
            visual: vis,
        });
    }
    if mc_row.label_resp.clicked() {
        actions.pending_select = Some(row.node_id);
    }
    if mc_row.label_resp.double_clicked() {
        actions.pending_select = Some(row.node_id);
        actions.open_edit_node = Some((row.node_id, None));
    }
    mc_row.label_resp.context_menu(|ui| {
        if ui.button("编辑详细参数...").clicked() {
            actions.pending_select = Some(row.node_id);
            actions.open_edit_node = Some((row.node_id, None));
            ui.close();
        }
        if ui.button("重命名 (位号/名称)...").clicked() {
            actions.pending_select = Some(row.node_id);
            actions.rename_node = Some((row.node_id, mc.name.clone()));
            ui.close();
        }
        if ui.button("缩放到选中构件").clicked() {
            actions.pending_select = Some(row.node_id);
            actions.pending_fit_node = true;
            ui.close();
        }
        let mc_di = mc.kind.end_diameter_mm().max(300.0);
        ui.menu_button("在此构件上添加附属件", |ui| {
            if let Some(dlg) =
                crate::ribbon::menu_bar::render_shared_attachment_submenu(app, ui, mc_di)
            {
                actions.open_attach_dialog = Some((row.node_id, dlg));
                ui.close();
            }
        });
        ui.menu_button("在此之前插入主构件 ▸", |ui| {
            match crate::app_overlays::render_insert_main_component_submenu(
                ui,
                row.ap_idx,
                row.mc_idx,
                mc.kind.end_diameter_mm(),
                &mc.material,
            ) {
                Some(crate::app_overlays::InsertBeforeAction::CylinderDialog(loc)) => {
                    actions.open_insert_before = Some(loc);
                    ui.close();
                }
                Some(crate::app_overlays::InsertBeforeAction::Command(cmd)) => {
                    actions.pending_cmds.push(*cmd);
                    ui.close();
                }
                None => {}
            }
        });
        if row.mc_idx > 0 && ui.button("前移一位 (↑)").clicked() {
            actions.pending_cmds.push(EngineCommand::MoveMainComponent {
                node_id: row.node_id,
                move_up: true,
            });
            ui.close();
        }
        if row.mc_idx + 1 < chain_len && ui.button("后移一位 (↓)").clicked() {
            actions.pending_cmds.push(EngineCommand::MoveMainComponent {
                node_id: row.node_id,
                move_up: false,
            });
            ui.close();
        }
        if ui.button("复制主构件").clicked() {
            actions.pending_cmds.push(EngineCommand::DuplicateNode {
                node_id: row.node_id,
            });
            ui.close();
        }
        if let Some((flip_label, flip_cmd)) = crate::app_overlays::flip_main_component_action(mc)
            && ui.button(flip_label).clicked()
        {
            actions.pending_cmds.push(flip_cmd);
            ui.close();
        }
        tree_actions::render_common_node_context_tail(
            ui,
            row.node_id,
            None,
            ctx,
            actions,
            "删除该构件",
        );
    });
}

/// 附属件行：眼睛显隐 / 单击选中 / 双击编辑 / 右键复制与显隐菜单
fn render_attachment_row(
    ui: &mut Ui,
    row: &FlatTreeRow,
    tab: &pv_engine::DocumentTab,
    ctx: &TreeFrameCtx,
    actions: &mut TreeRowActions,
) {
    let Some(att) = tab.doc.find_attachment(row.node_id) else {
        return;
    };
    let parent_main = tab
        .doc
        .assemblies
        .get(row.ap_idx)
        .and_then(|ap| {
            ap.main_chain
                .iter()
                .find(|mc| mc.attachments.iter().any(|a| a.id == att.id))
        })
        .or_else(|| {
            tab.doc
                .assemblies
                .iter()
                .flat_map(|ap| ap.main_chain.iter())
                .find(|mc| mc.attachments.iter().any(|a| a.id == att.id))
        });
    let att_sel = ctx.selected == Some(row.node_id)
        && ctx
            .active_sub_part
            .as_ref()
            .is_none_or(|(p, _, _)| *p != row.node_id);
    let att_row = paint_tree_row(
        ui,
        &TreeRowConfig {
            id_seed: row.id_seed,
            level: row.level,
            row_height: row.row_height,
            font_size: row.font_size,
            icon: row.icon,
            label: &row.label,
            tooltip: &row.tip,
            selected: att_sel,
            visible: row.visible,
            has_children: row.has_children,
            expanded: row.expanded,
            eye_visible: row.eye_visible,
            completed_mark: row.completed_mark,
        },
    );
    if att_row.toggled_expand {
        toggle_fold_state(ui, row.id_seed, row.expanded);
    }
    if att_row.toggled_eye {
        let mut vis = row.visual;
        vis.visible = !vis.visible;
        actions.pending_cmds.push(EngineCommand::SetPartVisual {
            node_id: row.node_id,
            visual: vis,
        });
    }
    if att_row.label_resp.clicked() {
        actions.pending_select = Some(row.node_id);
    }
    if att_row.label_resp.double_clicked() {
        actions.pending_select = Some(row.node_id);
        actions.open_edit_node = Some((row.node_id, None));
    }
    att_row.label_resp.context_menu(|ui| {
        if ui.button("编辑详细参数...").clicked() {
            actions.pending_select = Some(row.node_id);
            actions.open_edit_node = Some((row.node_id, None));
            ui.close();
        }
        if ui.button("重命名 (位号/名称)...").clicked() {
            actions.pending_select = Some(row.node_id);
            actions.rename_node = Some((row.node_id, att.name.clone()));
            ui.close();
        }
        if ui.button("缩放到选中构件").clicked() {
            actions.pending_select = Some(row.node_id);
            actions.pending_fit_node = true;
            ui.close();
        }
        if row.att_idx > 0 && ui.button("上移一位 (↑)").clicked() {
            actions.reorder_att = Some((row.parent_main_id, row.node_id, true));
            ui.close();
        }
        if row.att_idx + 1 < row.att_sibling_count && ui.button("下移一位 (↓)").clicked() {
            actions.reorder_att = Some((row.parent_main_id, row.node_id, false));
            ui.close();
        }
        if row.att_sibling_count > 1 && ui.button("同父附件按类别与位号排序").clicked()
        {
            actions.sort_parent_atts = Some(row.parent_main_id);
            ui.close();
        }
        if ui.button("复制附属件").clicked() {
            actions.pending_cmds.push(EngineCommand::DuplicateNode {
                node_id: row.node_id,
            });
            ui.close();
        }
        if let Some(mc) = parent_main {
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
                        actions.pending_cmds.push(EngineCommand::AttachToMain {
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
                        actions.pending_cmds.push(EngineCommand::AttachToMain {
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
        }
        tree_actions::render_common_node_context_tail(
            ui,
            row.node_id,
            Some(att.visual),
            ctx,
            actions,
            "删除附属件",
        );
    });
}

/// 构造子件行（附属件子零件或主构件构造子件）：眼睛显隐 / 单双击选中 / 右键隔离菜单
fn render_sub_part_row(
    ui: &mut Ui,
    row: &FlatTreeRow,
    ctx: &TreeFrameCtx,
    actions: &mut TreeRowActions,
    parent_is_main: bool,
) {
    let is_sub_sel = ctx
        .active_sub_part
        .as_ref()
        .is_some_and(|(pid, sn, _)| *pid == row.node_id && sn == row.sub_name);
    let sub_row = paint_tree_row(
        ui,
        &TreeRowConfig {
            id_seed: row.id_seed,
            level: row.level,
            row_height: row.row_height,
            font_size: row.font_size,
            icon: row.icon,
            label: &row.label,
            tooltip: &row.tip,
            selected: is_sub_sel,
            visible: row.visible,
            has_children: false,
            expanded: false,
            eye_visible: row.eye_visible,
            completed_mark: false,
        },
    );
    if sub_row.toggled_eye {
        actions
            .pending_cmds
            .push(EngineCommand::ToggleSubPartVisible {
                node_id: row.node_id,
                sub_key: row.sub_name.to_string(),
            });
    }
    if sub_row.label_resp.clicked() {
        actions.pending_select = Some(row.node_id);
        actions.pending_select_sub =
            Some((row.node_id, row.sub_name.to_string(), row.sub_spec.clone()));
    }
    if sub_row.label_resp.double_clicked() {
        actions.pending_select = Some(row.node_id);
        actions.pending_select_sub =
            Some((row.node_id, row.sub_name.to_string(), row.sub_spec.clone()));
        // 票1 E6①：双击构造子件打开父构件弹窗时携带子件名，用于播种初始页签
        actions.open_edit_node = Some((row.node_id, Some(row.sub_name.to_string())));
    }
    if row.has_3d_subpart {
        sub_row.label_resp.context_menu(|ui| {
            if ui
                .button(if row.visible {
                    "隐藏此子零件"
                } else {
                    "显示此子零件"
                })
                .clicked()
            {
                actions
                    .pending_cmds
                    .push(EngineCommand::ToggleSubPartVisible {
                        node_id: row.node_id,
                        sub_key: row.sub_name.to_string(),
                    });
                ui.close();
            }
            if ui.button("隔离显示此子零件").clicked() {
                actions.pending_cmds.push(EngineCommand::IsolateSubPart {
                    node_id: row.node_id,
                    sub_key: row.sub_name.to_string(),
                    all_sub_keys: (*row.sub_keys_all).clone(),
                });
                ui.close();
            }
            if ui.button("恢复全部显示").clicked() {
                actions.pending_cmds.push(EngineCommand::ShowAllParts);
                ui.close();
            }
        });
    }
    let _ = parent_is_main;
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

    #[test]
    fn persist_expand_override_survives_subsequent_probe() {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let ctx = egui::Context::default();
        persist_expand_override_to_ctx(&ctx, &doc, false);
        let probe = fold_probe(&ctx);
        for ap in &doc.assemblies {
            assert!(!probe(view_cache::FOLD_TAG_AP, ap.id));
            for mc in &ap.main_chain {
                assert!(!probe(view_cache::FOLD_TAG_MC, mc.id));
                for att in &mc.attachments {
                    assert!(!probe(view_cache::FOLD_TAG_ATT, att.id));
                }
            }
        }
        persist_expand_override_to_ctx(&ctx, &doc, true);
        let probe_open = fold_probe(&ctx);
        for ap in &doc.assemblies {
            assert!(probe_open(view_cache::FOLD_TAG_AP, ap.id));
            for mc in &ap.main_chain {
                assert!(probe_open(view_cache::FOLD_TAG_MC, mc.id));
                for att in &mc.attachments {
                    assert!(probe_open(view_cache::FOLD_TAG_ATT, att.id));
                }
            }
        }
    }
}
