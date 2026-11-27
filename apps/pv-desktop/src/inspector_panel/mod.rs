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
    const ALL: [(Self, &'static str, &'static str, &'static str); 5] = [
        (Self::Properties, "属", "模型数据 / 属性", "构件工程属性、外观与详细参数"),
        (Self::AiModeling, "AI", "AI 工艺建模", "自然语言建模与工艺条件表导入"),
        (Self::LiningQuote, "报", "内衬与快估", "特种防腐内衬与 14 列快速报价"),
        (Self::WorkshopMfg, "制", "车间制造报工", "制造进度追踪与完工变绿"),
        (Self::NotesCheckpoints, "批", "审图批注与快照", "3D 审图批注与方案检查点"),
    ];

    const fn title(self) -> &'static str {
        match self {
            Self::Properties => "模型数据 / 属性",
            Self::AiModeling => "AI 工艺建模",
            Self::LiningQuote => "内衬与快估",
            Self::WorkshopMfg => "车间制造报工",
            Self::NotesCheckpoints => "审图批注与快照",
        }
    }
}

/// 渲染右侧模型数据面板（固定内容区 + 最右缘 32px 竖向图标切换条）
pub fn show_inspector_panel(app: &mut PvStudioApp, ui: &mut Ui) {
    let full_rect = ui.available_rect_before_wrap();
    let strip_w = 32.0_f32;
    let body_rect = egui::Rect::from_min_max(
        full_rect.left_top(),
        egui::pos2((full_rect.right() - strip_w).max(full_rect.left() + 180.0), full_rect.bottom()),
    );
    let strip_rect = egui::Rect::from_min_max(
        egui::pos2(body_rect.right(), full_rect.top()),
        full_rect.right_bottom(),
    );

    // 右侧最边缘 32px 竖向切换条（替代原 5 个横向页签，彻底解决窄栏拥挤）
    ui.painter().rect_filled(strip_rect, 0.0, theme::SURFACE_SUBHEADER);
    ui.painter().line_segment(
        [strip_rect.left_top(), strip_rect.left_bottom()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );
    let mut strip_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("pv_inspector_vstrip")
            .max_rect(strip_rect),
    );
    strip_ui.spacing_mut().item_spacing.y = 4.0;
    strip_ui.add_space(6.0);
    for (tab, short, _title, tip) in InspectorTab::ALL {
        let active = app.inspector_tab == tab;
        let (btn_rect, resp) = strip_ui.allocate_exact_size(
            egui::vec2(strip_w - 2.0, 34.0),
            egui::Sense::click(),
        );
        if active {
            strip_ui.painter().rect_filled(btn_rect, 2.0, theme::SURFACE_WHITE);
            strip_ui.painter().line_segment(
                [
                    egui::pos2(btn_rect.left() + 1.0, btn_rect.top() + 4.0),
                    egui::pos2(btn_rect.left() + 1.0, btn_rect.bottom() - 4.0),
                ],
                Stroke::new(2.5, theme::ACCENT_BLUE),
            );
        } else if resp.hovered() {
            strip_ui.painter().rect_filled(btn_rect, 2.0, theme::HOVER_FILL);
        }
        strip_ui.painter().text(
            btn_rect.center(),
            egui::Align2::CENTER_CENTER,
            short,
            egui::FontId::proportional(11.5),
            if active { theme::ACCENT_BLUE } else { theme::TEXT_SECONDARY },
        );
        if resp.on_hover_text(tip).clicked() {
            app.inspector_tab = tab;
        }
    }

    // 左侧内容区
    let mut content_ui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt("pv_inspector_body")
            .max_rect(body_rect),
    );
    let prev_item_y = content_ui.spacing().item_spacing.y;
    content_ui.spacing_mut().item_spacing.y = 0.0;

    // 顶部标题栏（固定 28px 高度，与左树和中央文档页签栏严格平齐）
    let hdr_frame = Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(Margin::symmetric(10, 0))
        .show(&mut content_ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.set_min_height(28.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(app.inspector_tab.title())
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
    content_ui.painter().line_segment(
        [hdr_frame.response.rect.left_bottom(), hdr_frame.response.rect.right_bottom()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );

    // 1. 构件外观头区仅在「属性」页签内渲染，其余页签释放约 130px 有效高度
    if app.inspector_tab == InspectorTab::Properties {
        show_selection_header(app, &mut content_ui);
    }

    // 2. 页签主体内容（底部为常驻剖视图/视角停靠区 + 总重/容积汇总条动态精确锚底）
    let clip_open_id = egui::Id::NULL.with("pv_docked_clip_open");
    let dock_tab_id = egui::Id::NULL.with("pv_docked_bottom_tab");
    let clip_open = content_ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(clip_open_id))
        .unwrap_or(false);
    let dock_tab = content_ui
        .ctx()
        .data_mut(|d| d.get_temp::<u8>(dock_tab_id))
        .unwrap_or(0);
    let bottom_h_id = egui::Id::NULL.with(("pv_insp_bottom_h", clip_open, dock_tab));
    let default_bottom_h = if clip_open {
        if dock_tab == 0 { 234.0 } else { 164.0 }
    } else {
        57.0
    };
    let bottom_h = content_ui
        .ctx()
        .data_mut(|d| d.get_temp::<f32>(bottom_h_id))
        .unwrap_or(default_bottom_h);
    let body_max_h = (content_ui.available_height() - bottom_h).max(120.0);
    let (_, body_rect) =
        content_ui.allocate_space(egui::vec2(content_ui.available_width(), body_max_h));
    let mut body_ui = content_ui.new_child(
        egui::UiBuilder::new()
            .id_salt("pv_inspector_body_region")
            .max_rect(body_rect),
    );
    body_ui.set_clip_rect(body_rect);
    if app.inspector_tab == InspectorTab::AiModeling {
        Frame::new()
            .inner_margin(Margin::symmetric(9, 7))
            .show(&mut body_ui, |ui| {
                ui.spacing_mut().item_spacing.y = prev_item_y;
                crate::ai_modeling_panel::render_ai_modeling_tab(app, ui);
            });
    } else {
        ScrollArea::vertical()
            .id_salt("ghpv_inspector_scroll")
            .max_height(body_max_h)
            .auto_shrink([false, false])
            .show(&mut body_ui, |ui| {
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

    let bottom_start_y = content_ui.cursor().top();
    // 3. 右下角常驻可折叠「剖视图」停靠区
    show_docked_clip_panel(app, &mut content_ui, clip_open_id);

    // 4. 最底缘常驻「总重 / 容积」实时工程汇总条
    show_inspector_summary_strip(app, &mut content_ui);
    let actual_bottom_h = (content_ui.cursor().top() - bottom_start_y).max(40.0);
    if (actual_bottom_h - bottom_h).abs() > 0.5 {
        content_ui
            .ctx()
            .data_mut(|d| d.insert_temp(bottom_h_id, actual_bottom_h));
        content_ui.ctx().request_repaint();
    }
}

fn show_inspector_summary_strip(app: &PvStudioApp, ui: &mut Ui) {
    let Some(tab) = app.engine.current() else {
        return;
    };
    let s = &tab.scene.summary;
    let strip = Frame::new()
        .fill(theme::SURFACE_TOP)
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("总重: {:.1} kg", s.dry_weight_kg))
                        .size(10.8)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                )
                .on_hover_text(format!(
                    "金属净重: {:.1} kg\n操作总重: {:.1} kg\n充水试压重: {:.1} kg",
                    s.dry_weight_kg, s.operating_weight_kg, s.hydro_test_weight_kg
                ));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("容积: {:.2} m³", s.total_internal_vol_m3))
                            .size(10.8)
                            .strong()
                            .color(theme::ACCENT_DARK),
                    )
                    .on_hover_text(format!("设备总内容积: {:.4} m³", s.total_internal_vol_m3));
                });
            });
        });
    ui.painter().line_segment(
        [strip.response.rect.left_top(), strip.response.rect.right_top()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );
}

fn show_docked_clip_panel(app: &mut PvStudioApp, ui: &mut Ui, open_id: egui::Id) {
    let tab_id = egui::Id::NULL.with("pv_docked_bottom_tab");
    let mut is_open = ui.ctx().data_mut(|d| d.get_temp::<bool>(open_id)).unwrap_or(false);
    // 0 = 剖视图，1 = 视角微调
    let mut dock_tab = ui.ctx().data_mut(|d| d.get_temp::<u8>(tab_id)).unwrap_or(0);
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
                ui.spacing_mut().item_spacing.x = 4.0;
                let arrow = if is_open { "▾" } else { "▸" };
                if ui
                    .add(
                        egui::Button::new(
                            RichText::new(arrow).size(11.2).strong().color(theme::TEXT_PRIMARY),
                        )
                        .frame(false),
                    )
                    .on_hover_text("展开或折叠底部工具停靠区")
                    .clicked()
                {
                    is_open = !is_open;
                }
                let clip_lbl = if active_cnt > 0 {
                    format!("剖视图×{active_cnt}")
                } else {
                    "剖视图".to_string()
                };
                if ui
                    .selectable_label(
                        is_open && dock_tab == 0,
                        RichText::new(clip_lbl).size(11.0).strong(),
                    )
                    .clicked()
                {
                    if is_open && dock_tab == 0 {
                        is_open = false;
                    } else {
                        dock_tab = 0;
                        is_open = true;
                    }
                }
                if ui
                    .selectable_label(
                        is_open && dock_tab == 1,
                        RichText::new("视角").size(11.0).strong(),
                    )
                    .on_hover_text("精确调节水平角、俯仰角与缩放比例")
                    .clicked()
                {
                    if is_open && dock_tab == 1 {
                        is_open = false;
                    } else {
                        dock_tab = 1;
                        is_open = true;
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if dock_tab == 0 && active_cnt > 0 && ui.small_button("重置").clicked() {
                        tab.viewport.tri_clip.reset();
                        tab.viewport.clip_axis = pv_viewport::ClipAxis::Off;
                    } else if dock_tab == 1 && is_open && ui.small_button("复位").clicked() {
                        tab.viewport
                            .camera
                            .set_standard_view(pv_viewport::StandardView::Isometric);
                        tab.viewport.camera.fit_aabb(&tab.scene.total_aabb);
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
                if dock_tab == 0 {
                    let axes: [(&str, &mut pv_viewport::AxisClipPlane); 3] = [
                        ("X 平面", &mut tab.viewport.tri_clip.x),
                        ("Y 平面", &mut tab.viewport.tri_clip.y),
                        ("Z 平面", &mut tab.viewport.tri_clip.z),
                    ];
                    for (lbl, plane) in axes {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            if ui.checkbox(&mut plane.enabled, RichText::new(lbl).size(10.8)).changed()
                                && plane.enabled
                            {
                                tab.viewport.clip_axis = pv_viewport::ClipAxis::Off;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add_enabled(
                                        plane.enabled,
                                        egui::Button::new(
                                            RichText::new(if plane.invert { "反" } else { "正" })
                                                .size(10.0),
                                        ),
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
                        ui.checkbox(
                            &mut tab.viewport.show_clip_planes,
                            RichText::new("显示剖切参考面").size(10.5),
                        );
                    });
                } else {
                    // 视角精确微调页签：水平角 / 俯仰角 / 缩放比 + 一键归零
                    let mut yaw_deg = tab.viewport.camera.yaw.to_degrees().rem_euclid(360.0);
                    if yaw_deg > 180.0 {
                        yaw_deg -= 360.0;
                    }
                    let mut pitch_deg = tab.viewport.camera.pitch.to_degrees().clamp(-85.0, 85.0);
                    let base_fit_dist = if tab.scene.total_aabb.is_valid() {
                        (tab.scene.total_aabb.diagonal() * 1.18).max(400.0)
                    } else {
                        11_500.0
                    };
                    let mut zoom_pct =
                        ((base_fit_dist / tab.viewport.camera.distance.max(50.0)) * 100.0)
                            .clamp(40.0, 250.0);

                    let prev_sw = ui.spacing().slider_width;
                    ui.spacing_mut().slider_width = (ui.available_width() - 118.0).max(60.0);

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new("水平角").size(10.6).color(theme::TEXT_SECONDARY));
                        if ui
                            .add(
                                egui::Slider::new(&mut yaw_deg, -180.0..=180.0)
                                    .suffix("°")
                                    .fixed_decimals(0),
                            )
                            .changed()
                        {
                            tab.viewport.camera.yaw = yaw_deg.to_radians();
                        }
                        if ui.small_button("归零").clicked() {
                            tab.viewport.camera.yaw = -std::f32::consts::FRAC_PI_2;
                        }
                    });
                    ui.add_space(3.0);

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new("俯仰角").size(10.6).color(theme::TEXT_SECONDARY));
                        if ui
                            .add(
                                egui::Slider::new(&mut pitch_deg, -85.0..=85.0)
                                    .suffix("°")
                                    .fixed_decimals(0),
                            )
                            .changed()
                        {
                            tab.viewport.camera.pitch = pitch_deg.to_radians().clamp(-1.54, 1.54);
                        }
                        if ui.small_button("归零").clicked() {
                            tab.viewport.camera.pitch = 0.0;
                        }
                    });
                    ui.add_space(3.0);

                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new("缩放比").size(10.6).color(theme::TEXT_SECONDARY));
                        if ui
                            .add(
                                egui::Slider::new(&mut zoom_pct, 40.0..=250.0)
                                    .suffix("%")
                                    .fixed_decimals(0),
                            )
                            .changed()
                        {
                            tab.viewport.camera.distance =
                                (base_fit_dist * (100.0 / zoom_pct)).clamp(150.0, 200_000.0);
                        }
                        if ui.small_button("100%").clicked() {
                            tab.viewport.camera.fit_aabb(&tab.scene.total_aabb);
                        }
                    });

                    ui.spacing_mut().slider_width = prev_sw;
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        ui.label(RichText::new("导航器").size(10.5).color(theme::TEXT_SECONDARY));
                        egui::ComboBox::from_id_salt("pv_viewcube_style_combo")
                            .width((ui.available_width() - 44.0).max(110.0))
                            .selected_text(tab.viewport.view_cube_style.label())
                            .show_ui(ui, |ui| {
                                for style in pv_viewport::ViewCubeStyle::ALL {
                                    ui.selectable_value(
                                        &mut tab.viewport.view_cube_style,
                                        style,
                                        style.label(),
                                    );
                                }
                            });
                    });
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            &mut tab.viewport.camera.orthographic,
                            RichText::new("正交投影").size(10.5),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button("等轴测").clicked() {
                                tab.viewport
                                    .camera
                                    .set_standard_view(pv_viewport::StandardView::Isometric);
                            }
                            if ui.small_button("适配全机").clicked() {
                                tab.viewport.camera.fit_aabb(&tab.scene.total_aabb);
                            }
                        });
                    });
                }
            });
    }
    ui.ctx().data_mut(|d| {
        d.insert_temp(open_id, is_open);
        d.insert_temp(tab_id, dock_tab);
    });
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
    let appear_open_id = egui::Id::NULL.with("pv_inspector_appear_open");
    let mut appear_open = ui
        .ctx()
        .data_mut(|d| d.get_temp::<bool>(appear_open_id))
        .unwrap_or(false);

    let hdr_resp = Frame::new()
        .fill(theme::SURFACE_WHITE)
        .inner_margin(Margin::symmetric(9, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let Some(tab) = app.engine.current() else {
                return;
            };
            let has_hidden = tab.doc.has_any_hidden();
            let Some(sel_id) = tab.selected_node else {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("整机 · {}", tab.doc.meta.equipment_tag))
                            .size(12.0)
                            .strong()
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if has_hidden && ui.small_button("恢复全显").clicked() {
                            show_all_req = true;
                        }
                    });
                });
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

            // 第 1 行：构件名 + 最高频操作（详细参数 / 独显 / 全显）
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&name)
                        .size(12.5)
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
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
                });
            });

            // 第 2 行：一行可折叠「外观与标准」色块开关（默认收起，保持清爽）
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let arrow = if appear_open { "▾" } else { "▸" };
                let (swatch_r, swatch_resp) =
                    ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::click());
                ui.painter().rect(
                    swatch_r,
                    CornerRadius::same(2),
                    Color32::from_rgb(vis.r, vis.g, vis.b),
                    Stroke::new(0.8, theme::BORDER_LIGHT),
                    egui::StrokeKind::Inside,
                );
                let toggle_lbl = if current_std.is_empty() {
                    format!("{arrow} 外观与标准")
                } else {
                    format!("{arrow} {current_std}")
                };
                if swatch_resp.clicked()
                    || ui
                        .add(
                            egui::Button::new(
                                RichText::new(toggle_lbl)
                                    .size(10.5)
                                    .color(theme::TEXT_SECONDARY),
                            )
                            .frame(false),
                        )
                        .on_hover_text(format!("规格: {spec}\n点击展开/收起执行标准、颜色与透明度"))
                        .clicked()
                {
                    appear_open = !appear_open;
                }
            });

            if appear_open {
                ui.add_space(4.0);
                // 执行标准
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
                            .size(10.8)
                            .color(theme::TEXT_SECONDARY),
                    );
                    let te_resp = ui.add(
                        egui::TextEdit::singleline(&mut std_buf)
                            .desired_width((ui.available_width() - 62.0).max(80.0))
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
                ui.add_space(3.0);

                // 颜色 + 7 色板 + 吸色/贴色
                let orig = vis;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.5;
                    ui.label(RichText::new("颜色").size(10.8).color(theme::TEXT_SECONDARY));
                    let mut rgb = [vis.r, vis.g, vis.b];
                    if ui.color_edit_button_srgb(&mut rgb).changed() {
                        vis.r = rgb[0];
                        vis.g = rgb[1];
                        vis.b = rgb[2];
                    }
                    for swatch in pv_viewport::DEFAULT_PART_PALETTE {
                        let c = Color32::from_rgb(swatch[0], swatch[1], swatch[2]);
                        let (sr, sresp) =
                            ui.allocate_exact_size(egui::vec2(13.0, 13.0), egui::Sense::click());
                        let selected_sw =
                            vis.r == swatch[0] && vis.g == swatch[1] && vis.b == swatch[2];
                        ui.painter().rect(
                            sr,
                            CornerRadius::same(3),
                            c,
                            Stroke::new(
                                if selected_sw { 1.6 } else { 0.7 },
                                if selected_sw {
                                    theme::TEXT_PRIMARY
                                } else {
                                    theme::BORDER_LIGHT
                                },
                            ),
                            egui::StrokeKind::Inside,
                        );
                        if sresp.clicked() {
                            vis.r = swatch[0];
                            vis.g = swatch[1];
                            vis.b = swatch[2];
                        }
                    }
                    if ui.small_button("吸").on_hover_text("吸取当前外观颜色").clicked() {
                        copy_req = Some(vis);
                    }
                    if has_copied
                        && ui.small_button("贴").on_hover_text("应用已吸取的外观颜色").clicked()
                    {
                        paste_req = Some(sel_id);
                    }
                });
                ui.add_space(3.0);

                // 透明度
                ui.horizontal(|ui| {
                    ui.label(RichText::new("透明度").size(10.8).color(theme::TEXT_SECONDARY));
                    let mut transparency_pct = ((1.0 - f32::from(vis.alpha) / 255.0) * 100.0)
                        .round()
                        .clamp(0.0, 85.0) as u8;
                    let prev_slider = ui.spacing().slider_width;
                    ui.spacing_mut().slider_width = (ui.available_width() - 56.0).clamp(76.0, 175.0);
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
            }
        });
    ui.painter().line_segment(
        [hdr_resp.response.rect.left_bottom(), hdr_resp.response.rect.right_bottom()],
        Stroke::new(1.0, theme::BORDER_LIGHT),
    );
    ui.ctx()
        .data_mut(|d| d.insert_temp(appear_open_id, appear_open));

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

