//! 双轨 2D 单一矢量 IR 左侧全品类导航、跨页件号/焊缝高亮与画布联动子模块

use crate::drawing_2d_preview::Drawing2DPreviewState;
use crate::drawing_2d_preview::view_cache::{
    HIT_TEST_TOLERANCE_PX, ViewCacheKey, ViewCacheKeyContext,
};
use egui::{Color32, CornerRadius, Pos2, Rect, RichText, Stroke, Ui};
use pv_engine::DrawingSheet;
use pv_export::layout_ir::{CrossRefKind, DrawingTrack, DualTrackBundle, DualTrackSheet};
use pv_ui_kit::canvas_2d::{self, CanvasTransform2D, DrawingCanvasOptions};
use pv_ui_kit::theme;

/// 渲染双轨全品类工作区：左侧页签目录与跨页索引 + 右侧主矢量画布（带高亮框与独立底栏）
pub(super) fn show_dual_track_workspace(
    ui: &mut Ui,
    state: &mut Drawing2DPreviewState,
    bundle: &DualTrackBundle,
) {
    let sheets = bundle.sheets_for_track(state.active_track);
    if sheets.is_empty() {
        ui.label("当前轨道暂无已生成图页");
        return;
    }
    if state.selected_dual_sheet_idx >= sheets.len() {
        state.selected_dual_sheet_idx = 0;
        state.selected_dual_page_idx = 0;
    }

    let cur_sheet_len = sheets[state.selected_dual_sheet_idx].page_drawings.len();
    if state.selected_dual_page_idx >= cur_sheet_len {
        state.selected_dual_page_idx = 0;
    }

    // 预留独立底部状态条空间（26px），杜绝底部 HUD 遮挡图元
    let total_avail = ui.available_size();
    let workspace_h = (total_avail.y - 30.0).max(200.0);

    ui.allocate_ui(egui::vec2(total_avail.x, workspace_h), |ui| {
        ui.horizontal_top(|ui| {
            // 左侧目录与跨页定位面板（固定宽 235px）
            ui.allocate_ui(egui::vec2(235.0, workspace_h), |ui| {
                show_left_directory_and_cross_refs(ui, state, bundle);
            });
            ui.separator();

            // 右侧主画布区
            let canvas_w = (ui.available_width()).max(260.0);
            ui.allocate_ui(egui::vec2(canvas_w, workspace_h), |ui| {
                let active_sheets = bundle.sheets_for_track(state.active_track);
                if let Some(active_sheet) = active_sheets.get(state.selected_dual_sheet_idx)
                    && let Some(drawing) =
                        active_sheet.page_drawings.get(state.selected_dual_page_idx)
                {
                    show_page_strip_bar(ui, state, active_sheet);
                    draw_dual_track_canvas_with_highlight(ui, state, active_sheet, drawing);
                }
            });
        });
    });

    // 底部独立信息状态条（位于画布外，彻底解决 252×205/窄窗 HUD 遮挡）
    ui.separator();
    let active_sheets = bundle.sheets_for_track(state.active_track);
    if let Some(active_sheet) = active_sheets.get(state.selected_dual_sheet_idx)
        && let Some(planned_page) = active_sheet.planned.pages.get(state.selected_dual_page_idx)
    {
        let (pw, ph) = planned_page.paper.total_size_mm(planned_page.orientation);
        let audit_badge = if active_sheet.audit.is_clean() {
            "机检通过：0 越界 · 0 叠字 · 0 碰撞"
        } else {
            "存在版面告警"
        };
        let highlight_note = state
            .highlighted_item_id
            .as_deref()
            .map_or(String::new(), |id| format!(" | 当前高亮: {id}"));
        let export_note = state
            .last_pdf_export_note
            .as_deref()
            .map_or(String::new(), |n| format!(" | {n}"));
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!(
                    "[{}] {} · 第 {}/{} 页 · {} ({:.0}×{:.0} mm) · {}{}{}",
                    active_sheet.id,
                    active_sheet.title,
                    state.selected_dual_page_idx + 1,
                    active_sheet.planned.pages.len(),
                    planned_page.paper.label(),
                    pw,
                    ph,
                    audit_badge,
                    highlight_note,
                    export_note,
                ))
                .size(11.0)
                .color(if active_sheet.audit.is_clean() {
                    Color32::from_rgb(18, 122, 58)
                } else {
                    Color32::from_rgb(196, 86, 16)
                }),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new(state.view_cache.stats_line())
                        .size(10.0)
                        .color(theme::TEXT_SECONDARY),
                );
            });
        });
    }
}

/// 左侧目录（全品类页签 + 自动续表页）与件号/管口/焊缝跨页跳转索引
fn show_left_directory_and_cross_refs(
    ui: &mut Ui,
    state: &mut Drawing2DPreviewState,
    bundle: &DualTrackBundle,
) {
    let track_label = match state.active_track {
        DrawingTrack::Engineering => "A 轨｜工程图全品类目录",
        DrawingTrack::ShopFabrication => "B 轨｜车间生产图 6 工序分册",
    };
    ui.label(
        RichText::new(track_label)
            .size(11.5)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.add_space(4.0);

    let sheets = bundle.sheets_for_track(state.active_track);
    egui::ScrollArea::vertical()
        .id_salt("pv_dual_track_dir_scroll")
        .max_height(ui.available_height() * 0.54)
        .show(ui, |ui| {
            for (s_idx, sheet) in sheets.iter().enumerate() {
                let selected = state.selected_dual_sheet_idx == s_idx;
                let badge = if sheet.audit.is_clean() { "✓" } else { "!" };
                let label = format!(
                    "{} {} ({}页)",
                    badge,
                    sheet.title,
                    sheet.planned.pages.len()
                );
                if ui
                    .selectable_label(selected, RichText::new(label).size(11.5))
                    .clicked()
                {
                    state.selected_dual_sheet_idx = s_idx;
                    state.selected_dual_page_idx = 0;
                    state.highlighted_rect = None;
                    state.zoom = 1.0;
                    state.pan = egui::Vec2::ZERO;
                }
                if selected && sheet.planned.pages.len() > 1 {
                    ui.indent(format!("pages_{s_idx}"), |ui| {
                        for (p_idx, page) in sheet.planned.pages.iter().enumerate() {
                            let p_lbl = if page.is_continuation {
                                format!("└ 第 {} 页（续表）", p_idx + 1)
                            } else {
                                format!("└ 第 {} 页（主图）", p_idx + 1)
                            };
                            if ui
                                .selectable_label(
                                    state.selected_dual_page_idx == p_idx,
                                    RichText::new(p_lbl).size(10.5),
                                )
                                .clicked()
                            {
                                state.selected_dual_page_idx = p_idx;
                                state.highlighted_rect = None;
                                state.zoom = 1.0;
                                state.pan = egui::Vec2::ZERO;
                            }
                        }
                    });
                }
            }
        });

    ui.separator();
    ui.label(
        RichText::new("件号 / 管口 / 焊缝跨页定位")
            .size(11.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.horizontal(|ui| {
        ui.label(RichText::new("筛:").size(10.5));
        ui.add(
            egui::TextEdit::singleline(&mut state.cross_ref_filter)
                .desired_width(120.0)
                .hint_text("ITEM/N1/A1/S1"),
        );
        if ui.small_button("清").clicked() {
            state.cross_ref_filter.clear();
            state.highlighted_item_id = None;
            state.highlighted_rect = None;
        }
    });

    let filter_upper = state.cross_ref_filter.trim().to_uppercase();
    let cur_sheet = &sheets[state.selected_dual_sheet_idx];
    let other_track = match state.active_track {
        DrawingTrack::Engineering => DrawingTrack::ShopFabrication,
        DrawingTrack::ShopFabrication => DrawingTrack::Engineering,
    };

    egui::ScrollArea::vertical()
        .id_salt("pv_dual_track_xref_scroll")
        .show(ui, |ui| {
            let mut shown = 0usize;
            for target in &cur_sheet.cross_refs {
                if !filter_upper.is_empty()
                    && !target.item_id.to_uppercase().contains(&filter_upper)
                    && !target.label.to_uppercase().contains(&filter_upper)
                {
                    continue;
                }
                shown += 1;
                if shown > 60 {
                    break;
                }
                let kind_tag = match target.kind {
                    CrossRefKind::PartBalloon => "[件]",
                    CrossRefKind::Nozzle => "[口]",
                    CrossRefKind::WeldSeam => "[焊]",
                    CrossRefKind::Support => "[支]",
                };
                let is_hi = state.highlighted_item_id.as_deref() == Some(target.item_id.as_str());
                ui.horizontal(|ui| {
                    if ui
                        .selectable_label(
                            is_hi,
                            RichText::new(format!(
                                "{kind_tag} {} (P{})",
                                target.item_id,
                                target.page_index + 1
                            ))
                            .size(10.5),
                        )
                        .on_hover_text(&target.label)
                        .clicked()
                    {
                        state.selected_dual_page_idx = target.page_index;
                        state.highlighted_item_id = Some(target.item_id.clone());
                        state.highlighted_rect = Some(target.highlight_rect);
                    }
                    if ui
                        .small_button("跨轨")
                        .on_hover_text("在另一轨道图册中定位同一件号/管口/焊缝")
                        .clicked()
                        && let Some((trk, s_idx, p_idx, rect)) =
                            bundle.find_cross_ref(&target.item_id, other_track)
                    {
                        state.active_track = trk;
                        state.selected_dual_sheet_idx = s_idx;
                        state.selected_dual_page_idx = p_idx;
                        state.highlighted_item_id = Some(target.item_id.clone());
                        state.highlighted_rect = Some(rect);
                        state.zoom = 1.0;
                        state.pan = egui::Vec2::ZERO;
                    }
                });
            }
            if shown == 0 {
                ui.label(
                    RichText::new("当前页签无匹配定位项")
                        .size(10.5)
                        .color(theme::TEXT_SECONDARY),
                );
            }
        });
}

/// 顶部页签页码切换条
fn show_page_strip_bar(ui: &mut Ui, state: &mut Drawing2DPreviewState, sheet: &DualTrackSheet) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new(format!("{} |", sheet.title))
                .size(11.5)
                .strong(),
        );
        for (p_idx, page) in sheet.planned.pages.iter().enumerate() {
            let tag = if page.is_continuation {
                format!("第{}页(续)", p_idx + 1)
            } else {
                format!("第{}页", p_idx + 1)
            };
            if ui
                .selectable_label(state.selected_dual_page_idx == p_idx, tag)
                .clicked()
            {
                state.selected_dual_page_idx = p_idx;
                state.highlighted_rect = None;
                state.zoom = 1.0;
                state.pan = egui::Vec2::ZERO;
            }
        }
        if !sheet.planned.upgrade_notes.is_empty() {
            ui.label(
                RichText::new(format!(
                    "已自动升幅: {}",
                    sheet.planned.upgrade_notes.join("; ")
                ))
                .size(10.5)
                .color(Color32::from_rgb(176, 92, 18)),
            );
        }
    });
}

/// 渲染主矢量画布并在选中件号/焊缝位置叠加醒目高亮框
fn draw_dual_track_canvas_with_highlight(
    ui: &mut Ui,
    state: &mut Drawing2DPreviewState,
    sheet: &DualTrackSheet,
    drawing: &DrawingSheet,
) {
    let canvas_rect = ui.available_rect_before_wrap();
    // 先绘制画布（滚轮/拖拽可能就地更新 zoom/pan），随后用实况视图态做缓存取帧，
    // 命中叠加与绘制帧共用同源变换，保证悬停反查与所见完全一致
    canvas_2d::draw_drawing_sheet_canvas(
        ui,
        drawing,
        &mut state.zoom,
        &mut state.pan,
        &DrawingCanvasOptions {
            dark_bg: state.dark_cad_bg,
            monochrome_print: state.monochrome_print,
            layer_mask: state.layer_mask,
        },
    );
    let view_transform =
        CanvasTransform2D::fit(&drawing.extents, canvas_rect, 18.0, state.zoom, state.pan);
    // 逐帧离散缓存：同键（图纸指纹+轨道页签页码+缩放/视口档位+图层掩码+主题）直接复用；
    // 命中几何为纯世界坐标，平移/挪窗/同档微缩放不改键即零重离散
    let cache_key = ViewCacheKey::build(
        drawing,
        ViewCacheKeyContext {
            track: state.active_track,
            sheet_idx: state.selected_dual_sheet_idx,
            page_idx: state.selected_dual_page_idx,
            zoom: state.zoom,
            viewport: canvas_rect,
            layer_mask: state.layer_mask,
            dark_bg: state.dark_cad_bg,
            monochrome: state.monochrome_print,
        },
    );
    let view_frame = state
        .view_cache
        .frame_for(cache_key, drawing, state.layer_mask);
    show_hover_hit_overlay(ui, canvas_rect, &view_frame, &view_transform);

    // 若存在高亮锚点，使用与 `canvas_2d` 完全同源的 `CanvasTransform2D::fit` 叠加高亮框
    if let Some(hi_rect) = state.highlighted_rect {
        let view =
            CanvasTransform2D::fit(&drawing.extents, canvas_rect, 18.0, state.zoom, state.pan);
        let p_bl = view.world_to_screen([hi_rect.x, hi_rect.y]);
        let p_tr = view.world_to_screen([hi_rect.x + hi_rect.w, hi_rect.y + hi_rect.h]);
        let screen_box = Rect::from_two_pos(
            Pos2::new(p_bl.x.min(p_tr.x) - 4.0, p_bl.y.min(p_tr.y) - 4.0),
            Pos2::new(p_bl.x.max(p_tr.x) + 4.0, p_bl.y.max(p_tr.y) + 4.0),
        )
        .intersect(canvas_rect);
        if screen_box.width() > 2.0 && screen_box.height() > 2.0 {
            let painter = ui.painter_at(canvas_rect);
            painter.rect_filled(
                screen_box,
                CornerRadius::same(3),
                Color32::from_rgba_unmultiplied(255, 165, 24, 52),
            );
            painter.rect_stroke(
                screen_box,
                CornerRadius::same(3),
                Stroke::new(2.0, Color32::from_rgb(240, 120, 16)),
                egui::StrokeKind::Outside,
            );
            if let Some(id) = &state.highlighted_item_id {
                painter.text(
                    Pos2::new(screen_box.left(), screen_box.top() - 4.0),
                    egui::Align2::LEFT_BOTTOM,
                    format!("★ {id} ({})", sheet.id),
                    egui::FontId::proportional(11.5),
                    Color32::from_rgb(240, 110, 12),
                );
            }
        }
    }
}

/// 悬停命中叠加：基于逐帧离散缓存反查指针处图元，标注图层与世界坐标（拖曳时不显示）。
/// 命中判定经当前帧实况变换换算世界坐标，与绘制帧同源，平移/缩放下零偏移。
fn show_hover_hit_overlay(
    ui: &mut Ui,
    canvas_rect: Rect,
    view_frame: &crate::drawing_2d_preview::view_cache::CachedViewFrame,
    view_transform: &CanvasTransform2D,
) {
    let (hover_pos, dragging) = ui.input(|i| {
        (
            i.pointer.hover_pos(),
            i.pointer.button_down(egui::PointerButton::Primary)
                || i.pointer.button_down(egui::PointerButton::Secondary),
        )
    });
    let Some(hover) = hover_pos else {
        return;
    };
    if dragging || !canvas_rect.contains(hover) {
        return;
    }
    let Some(hit) = view_frame.hit_test(hover, HIT_TEST_TOLERANCE_PX, view_transform, canvas_rect)
    else {
        return;
    };
    let painter = ui.painter_at(canvas_rect);
    painter.circle_filled(hover, 2.5, Color32::from_rgb(240, 120, 16));
    let [wx, wy] = hit.world;
    let mut label = format!("{} · {} · ({wx:.1}, {wy:.1}) mm", hit.kind, hit.layer);
    if let Some(content) = &hit.content {
        label.push_str(&format!(" · 「{content}」"));
    }
    let label_pos = Pos2::new(hover.x + 10.0, hover.y - 18.0);
    let galley = painter.layout_no_wrap(
        label,
        egui::FontId::proportional(11.0),
        Color32::from_rgb(28, 28, 30),
    );
    let label_rect =
        Rect::from_min_size(label_pos, galley.size() + egui::vec2(8.0, 5.0)).intersect(canvas_rect);
    painter.rect_filled(
        label_rect,
        CornerRadius::same(2),
        Color32::from_rgba_unmultiplied(255, 244, 224, 235),
    );
    painter.rect_stroke(
        label_rect,
        CornerRadius::same(2),
        Stroke::new(1.0, Color32::from_rgb(214, 138, 42)),
        egui::StrokeKind::Inside,
    );
    painter.galley(
        Pos2::new(label_rect.left() + 4.0, label_rect.top() + 2.5),
        galley,
        Color32::from_rgb(28, 28, 30),
    );
}
