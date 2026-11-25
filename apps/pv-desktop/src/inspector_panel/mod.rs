//! 右侧模型数据与属性面板（1:1 复刻 GHPV V2.1 Property/Value 双列 + GHPV View 四联 + 湖阳内衬报价）

mod properties;
mod tabs;

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, ScrollArea, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_model::PartVisual;
use pv_ui_kit::theme;

/// 右侧属性面板四联页签（融合 GHPV View 与湖阳特色）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InspectorTab {
    /// 1:1 GHPV 属性表（Property / Value）与工程总参数
    #[default]
    Properties,
    /// 湖阳 8 大特种防腐内衬配方与 14 列快速报价联动
    LiningQuote,
    /// GHPV View 智能车间制造报工与进度统计
    WorkshopMfg,
    /// SolidCraft 3D 审图批注与命名检查点（Checkpoint）
    NotesCheckpoints,
    /// 对标 GHPV 2.1：右侧停靠 AI 工艺建模（自然语言增量改模 + 条件表导入）
    AiModeling,
}

impl InspectorTab {
    const ALL: [(Self, &'static str); 5] = [
        (Self::Properties, "属性"),
        (Self::AiModeling, "AI建模"),
        (Self::LiningQuote, "报价"),
        (Self::WorkshopMfg, "制造"),
        (Self::NotesCheckpoints, "批注"),
    ];
}

/// 渲染右侧模型数据面板
pub fn show_inspector_panel(app: &mut PvStudioApp, ui: &mut Ui) {
    let prev_item_y = ui.spacing().item_spacing.y;
    ui.spacing_mut().item_spacing.y = 0.0;
    // 顶部标题栏（固定 28px 高度，与左树和中央文档页签栏严格平齐）
    let hdr_frame = Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(Margin::symmetric(10, 0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(28.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("模型数据 / 属性")
                        .size(12.5)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("×").size(13.0).color(theme::TEXT_MUTED),
                            )
                            .frame(false),
                        )
                        .on_hover_text("收起属性栏")
                        .clicked()
                    {
                        app.show_inspector_panel = false;
                    }
                });
            });
        });
    ui.painter().line_segment(
        [hdr_frame.response.rect.left_bottom(), hdr_frame.response.rect.right_bottom()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );

    // 1. 当前选择构件头区（AI 建模页签下隐藏以留出最大对话区）
    if app.inspector_tab != InspectorTab::AiModeling {
        show_selection_header(app, ui);
    }

    // 2. 五联页签切换条（通栏洁白底 + 2px 蓝色下划线风格）
    let tab_frame = Frame::new()
        .fill(theme::SURFACE_WHITE)
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                for (tab, label) in InspectorTab::ALL {
                    let active = app.inspector_tab == tab;
                    let txt = if active {
                        RichText::new(label).size(11.6).strong().color(theme::ACCENT_BLUE)
                    } else {
                        RichText::new(label).size(11.6).color(theme::TEXT_SECONDARY)
                    };
                    let resp = ui.add(egui::Button::new(txt).frame(false));
                    if active {
                        let r = resp.rect;
                        ui.painter().line_segment(
                            [
                                egui::pos2(r.left(), r.bottom() + 3.0),
                                egui::pos2(r.right(), r.bottom() + 3.0),
                            ],
                            Stroke::new(2.0, theme::ACCENT_BLUE),
                        );
                    }
                    if resp.clicked() {
                        app.inspector_tab = tab;
                    }
                }
            });
        });
    ui.painter().line_segment(
        [tab_frame.response.rect.left_bottom(), tab_frame.response.rect.right_bottom()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );

    // 3. 页签主体内容（底部为常驻剖视图停靠区预留高度；AI 建模页签自带对话滚动区，避免双重嵌套滚动）
    let clip_open_id = egui::Id::NULL.with("pv_docked_clip_open");
    let clip_open = ui.ctx().data_mut(|d| d.get_temp::<bool>(clip_open_id)).unwrap_or(false);
    let dock_reserve = if clip_open { 188.0 } else { 28.0 };
    let body_max_h = (ui.available_height() - dock_reserve).max(140.0);
    if app.inspector_tab == InspectorTab::AiModeling {
        ui.allocate_ui_with_layout(
            egui::vec2(ui.available_width(), body_max_h),
            egui::Layout::top_down(egui::Align::LEFT),
            |ui| {
                ui.spacing_mut().item_spacing.y = prev_item_y;
                Frame::new()
                    .inner_margin(Margin::symmetric(9, 7))
                    .show(ui, |ui| {
                        crate::ai_modeling_panel::render_ai_modeling_tab(app, ui);
                    });
            },
        );
    } else {
        ScrollArea::vertical()
            .id_salt("ghpv_inspector_scroll")
            .max_height(body_max_h)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = prev_item_y;
                Frame::new()
                    .inner_margin(Margin::symmetric(9, 7))
                    .show(ui, |ui| match app.inspector_tab {
                        InspectorTab::Properties => properties::render_properties_tab(app, ui),
                        InspectorTab::AiModeling => {}
                        InspectorTab::LiningQuote => tabs::render_lining_quote_tab(app, ui),
                        InspectorTab::WorkshopMfg => tabs::render_workshop_tab(app, ui),
                        InspectorTab::NotesCheckpoints => tabs::render_notes_checkpoints_tab(app, ui),
                    });
            });
    }

    // 4. 对标 GHPV 2.1 右下角常驻可折叠「剖视图」停靠区（双行布局，适配 256px 窄栏不截断）
    show_docked_clip_panel(app, ui, clip_open_id);
}

fn show_docked_clip_panel(app: &mut PvStudioApp, ui: &mut Ui, open_id: egui::Id) {
    let mut is_open = ui.ctx().data_mut(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    let Some(tab) = app.engine.current_mut() else {
        return;
    };
    let active_cnt = tab.viewport.tri_clip.enabled_count();
    let hdr = Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let arrow = if is_open { "▾" } else { "▸" };
                let title = if active_cnt > 0 {
                    format!("{arrow} 剖视图 (已启用 {active_cnt} 轴)")
                } else {
                    format!("{arrow} 剖视图 (X/Y/Z 实时停靠)")
                };
                if ui
                    .add(egui::Button::new(RichText::new(title).size(11.2).strong().color(theme::TEXT_PRIMARY)).frame(false))
                    .clicked()
                {
                    is_open = !is_open;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if active_cnt > 0 && ui.small_button("重置").clicked() {
                        tab.viewport.tri_clip.reset();
                        tab.viewport.clip_axis = pv_viewport::ClipAxis::Off;
                    }
                });
            });
        });
    ui.painter().line_segment(
        [hdr.response.rect.left_top(), hdr.response.rect.right_top()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );

    if is_open {
        Frame::new()
            .fill(theme::SURFACE_WHITE)
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                let axes: [(&str, &mut pv_viewport::AxisClipPlane); 3] = [
                    ("X 平面", &mut tab.viewport.tri_clip.x),
                    ("Y 平面", &mut tab.viewport.tri_clip.y),
                    ("Z 平面", &mut tab.viewport.tri_clip.z),
                ];
                for (lbl, plane) in axes {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if ui.checkbox(&mut plane.enabled, RichText::new(lbl).size(10.8)).changed() && plane.enabled {
                            tab.viewport.clip_axis = pv_viewport::ClipAxis::Off;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add_enabled(
                                    plane.enabled,
                                    egui::Button::new(RichText::new(if plane.invert { "反" } else { "正" }).size(10.0)),
                                )
                                .on_hover_text("翻转剖切保留侧")
                                .clicked()
                            {
                                plane.invert = !plane.invert;
                            }
                            ui.add_enabled(
                                plane.enabled,
                                egui::DragValue::new(&mut plane.ratio)
                                    .range(0.02..=0.98)
                                    .speed(0.01)
                                    .fixed_decimals(2),
                            );
                        });
                    });
                    let prev_sw = ui.spacing().slider_width;
                    ui.spacing_mut().slider_width = (ui.available_width() - 6.0).max(80.0);
                    ui.add_enabled(
                        plane.enabled,
                        egui::Slider::new(&mut plane.ratio, 0.02..=0.98).show_value(false),
                    );
                    ui.spacing_mut().slider_width = prev_sw;
                    ui.add_space(2.0);
                }
                ui.horizontal(|ui| {
                    ui.checkbox(&mut tab.viewport.show_clip_planes, RichText::new("显示剖切参考面").size(10.5));
                });
            });
    }
    ui.ctx().data_mut(|d| d.insert_temp(open_id, is_open));
}

fn show_selection_header(app: &mut PvStudioApp, ui: &mut Ui) {
    let mut visual_update: Option<(u64, PartVisual)> = None;
    let mut copy_req: Option<PartVisual> = None;
    let mut paste_req: Option<u64> = None;
    let mut isolate_req: Option<u64> = None;
    let mut show_all_req = false;
    let mut std_update: Option<(u64, String)> = None;
    let mut open_edit = false;
    let has_copied = app.engine.copied_visual.is_some();

    Frame::new()
        .fill(theme::SURFACE_WHITE)
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            let Some(tab) = app.engine.current() else {
                return;
            };
            let has_hidden = tab.doc.has_any_hidden();
            let Some(sel_id) = tab.selected_node else {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("当前选择")
                            .size(10.5)
                            .color(theme::TEXT_MUTED),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if has_hidden && ui.small_button("恢复全显").clicked() {
                            show_all_req = true;
                        }
                    });
                });
                ui.label(
                    RichText::new(format!("PVStudio Document · {}", tab.doc.meta.equipment_tag))
                        .size(12.5)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.label(
                    RichText::new("工程 / 元件节点 · 点击元件树或 3D 模型拾取单体")
                        .size(10.5)
                        .color(theme::TEXT_MUTED),
                );
                return;
            };

            let (name, type_label, spec, can_edit, mut vis) =
                if let Some(mc) = tab.doc.find_main(sel_id) {
                    (
                        mc.name.clone(),
                        mc.kind.type_label().to_string(),
                        mc.kind.spec_description(),
                        true,
                        mc.visual,
                    )
                } else if let Some(att) = tab.doc.find_attachment(sel_id) {
                    let editable = crate::dialogs::ActiveDialog::from_attachment(att).is_some();
                    (
                        att.name.clone(),
                        att.kind.type_label().to_string(),
                        att.kind.spec_description(),
                        editable,
                        att.visual,
                    )
                } else {
                    return;
                };
            let current_std = tab.doc.effective_standard(sel_id);

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&name)
                        .size(13.0)
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if can_edit && ui.small_button("详细参数").clicked() {
                        open_edit = true;
                    }
                    if has_hidden
                        && ui
                            .small_button("全显")
                            .on_hover_text("恢复全部构件及子零件显示")
                            .clicked()
                    {
                        show_all_req = true;
                    }
                    if ui
                        .small_button("独显")
                        .on_hover_text("一键仅单独显示当前选中构件")
                        .clicked()
                    {
                        isolate_req = Some(sel_id);
                    }
                    if has_copied && ui.small_button("贴色").clicked() {
                        paste_req = Some(sel_id);
                    }
                    if ui.small_button("吸色").clicked() {
                        copy_req = Some(vis);
                    }
                });
            });
            ui.label(RichText::new(spec).size(10.8).color(theme::TEXT_MUTED));
            ui.add_space(5.0);

            // 全构件统一「执行标准」下拉选型 + 自定义编辑
            let std_options = pv_standards::standard_options_for_component(&type_label);
            let buf_id = egui::Id::NULL.with(("pv_std_edit_buf", sel_id));
            let sync_id = egui::Id::NULL.with(("pv_std_edit_sync", sel_id));
            let mut std_buf = ui.ctx().data_mut(|d| {
                let last_synced = d.get_temp::<String>(sync_id).unwrap_or_default();
                if last_synced != current_std {
                    d.insert_temp(sync_id, current_std.clone());
                    d.insert_temp(buf_id, current_std.clone());
                    current_std.clone()
                } else {
                    d.get_temp::<String>(buf_id)
                        .unwrap_or_else(|| current_std.clone())
                }
            });
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(
                    RichText::new("执行标准")
                        .size(11.2)
                        .color(theme::TEXT_SECONDARY),
                );
                let te_resp = ui.add(
                    egui::TextEdit::singleline(&mut std_buf)
                        .desired_width((ui.available_width() - 62.0).max(88.0))
                        .hint_text("输入或右侧选标准"),
                );
                if te_resp.lost_focus() && std_buf.trim() != current_std.trim() {
                    std_update = Some((sel_id, std_buf.trim().to_string()));
                }
                egui::ComboBox::from_id_salt(("pv_std_combo", sel_id))
                    .width(24.0)
                    .selected_text("▾")
                    .show_ui(ui, |ui| {
                        for &opt in std_options {
                            if ui.selectable_label(current_std == opt, opt).clicked() {
                                std_buf = opt.to_string();
                                std_update = Some((sel_id, opt.to_string()));
                            }
                        }
                    });
            });
            ui.ctx().data_mut(|d| d.insert_temp(buf_id, std_buf));
            ui.add_space(4.0);

            let orig = vis;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(RichText::new("颜色").size(11.2).color(theme::TEXT_SECONDARY));
                let mut rgb = [vis.r, vis.g, vis.b];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    vis.r = rgb[0];
                    vis.g = rgb[1];
                    vis.b = rgb[2];
                }
                for swatch in pv_viewport::DEFAULT_PART_PALETTE {
                    let c = Color32::from_rgb(swatch[0], swatch[1], swatch[2]);
                    let (sr, sresp) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
                    let selected_sw = vis.r == swatch[0] && vis.g == swatch[1] && vis.b == swatch[2];
                    ui.painter().rect(
                        sr,
                        CornerRadius::same(3),
                        c,
                        Stroke::new(
                            if selected_sw { 1.6 } else { 0.7 },
                            if selected_sw { theme::TEXT_PRIMARY } else { theme::BORDER_LIGHT },
                        ),
                        egui::StrokeKind::Inside,
                    );
                    if sresp.clicked() {
                        vis.r = swatch[0];
                        vis.g = swatch[1];
                        vis.b = swatch[2];
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("透明度").size(11.2).color(theme::TEXT_SECONDARY));
                let mut transparency_pct =
                    ((1.0 - f32::from(vis.alpha) / 255.0) * 100.0).round().clamp(0.0, 85.0) as u8;
                let prev_slider = ui.spacing().slider_width;
                ui.spacing_mut().slider_width = (ui.available_width() - 56.0).clamp(80.0, 185.0);
                if ui
                    .add(
                        egui::Slider::new(&mut transparency_pct, 0..=85)
                            .suffix("%")
                            .show_value(true),
                    )
                    .on_hover_text("0% 为实心不透明，数值越大越透明")
                    .changed()
                {
                    vis.alpha = ((1.0 - f32::from(transparency_pct) / 100.0) * 255.0)
                        .round()
                        .clamp(35.0, 255.0) as u8;
                }
                ui.spacing_mut().slider_width = prev_slider;
            });
            if vis != orig {
                visual_update = Some((sel_id, vis));
            }
        });

    if let Some(vis) = copy_req {
        app.engine.copied_visual = Some(vis);
        app.engine.status_message = "已复制选中构件外观颜色与不透明度".to_string();
    }
    if let Some(id) = paste_req
        && let Some(vis) = app.engine.copied_visual
    {
        app.engine.dispatch(EngineCommand::SetPartVisual {
            node_id: id,
            visual: vis,
        });
    }
    if let Some(id) = isolate_req {
        app.engine.dispatch(EngineCommand::IsolatePart { node_id: id });
    }
    if show_all_req {
        app.engine.dispatch(EngineCommand::ShowAllParts);
    }
    if let Some((id, std_code)) = std_update {
        app.engine.dispatch(EngineCommand::SetComponentStandard {
            node_id: id,
            standard: std_code,
        });
    }
    if let Some((id, vis)) = visual_update {
        app.engine.dispatch(EngineCommand::SetPartVisual {
            node_id: id,
            visual: vis,
        });
    }
    if open_edit {
        app.open_edit_dialog_for_selected();
    }
}

