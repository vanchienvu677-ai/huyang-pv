//! 右侧模型数据与属性面板（1:1 复刻 GHPV V2.1 Property/Value 双列 + GHPV View 四联 + 湖阳内衬报价）

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Grid, Margin, RichText, ScrollArea, Stroke, Ui};
use pv_engine::{EngineCommand, IssueSeverity};
use pv_model::{
    AttachmentKind, LiningKind, MainComponentKind, MfgStage, NodeId, PartVisual, PvDocument,
    WorkMode,
};
use pv_ui_kit::{prop_row, theme};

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
                        InspectorTab::Properties => render_properties_tab(app, ui),
                        InspectorTab::AiModeling => {}
                        InspectorTab::LiningQuote => render_lining_quote_tab(app, ui),
                        InspectorTab::WorkshopMfg => render_workshop_tab(app, ui),
                        InspectorTab::NotesCheckpoints => render_notes_checkpoints_tab(app, ui),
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

/// 1:1 复刻高惠手册第 7 页 Property/Value 双列表 + GHPV View 整机工程参数
fn render_properties_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    let mut open_edit = false;
    let mut quick_att_update: Option<(NodeId, String, String, AttachmentKind)> = None;
    let Some(tab) = app.engine.current() else {
        return;
    };

    if let Some(sel_id) = tab.selected_node {
        let props = tab.scene.props_by_id.get(&sel_id).copied().unwrap_or_default();
        ui.label(
            RichText::new("选中构件属性（属性即结果，改数即算）")
                .size(11.5)
                .strong()
                .color(theme::TEXT_PRIMARY),
        );
        ui.add_space(4.0);

        Grid::new("ghpv_prop_grid")
            .num_columns(2)
            .striped(true)
            .spacing([12.0, 4.0])
            .min_col_width(88.0)
            .max_col_width(172.0)
            .show(ui, |ui| {
                ui.label(RichText::new("Property").size(11.5).strong().color(theme::TEXT_SECONDARY));
                ui.label(RichText::new("Value").size(11.5).strong().color(theme::TEXT_SECONDARY));
                ui.end_row();

                if let Some(mc) = tab.doc.find_main(sel_id) {
                    let clad = tab.doc.get_clad(mc.id);
                    prop_row(ui, "元件名", &mc.name);
                    prop_row(
                        ui,
                        "模型颜色",
                        &format!("[{}, {}, {}] ({})", mc.visual.r, mc.visual.g, mc.visual.b, mc.visual.alpha),
                    );
                    ui.label(RichText::new("详细参数").size(12.0).color(theme::TEXT_SECONDARY));
                    if ui.small_button("设置").clicked() {
                        open_edit = true;
                    }
                    ui.end_row();
                    prop_row(ui, "元件类型", mc.kind.type_label());
                    prop_row(ui, "材料", &clad.combined_material(&mc.material));
                    prop_row(
                        ui,
                        "材料密度",
                        &format!("{} g/cm³", clad.combined_density_label(mc.density_kg_m3)),
                    );
                    prop_row(ui, "单重(kg)", &format!("{:.2}", props.weight_kg));
                    if clad.is_active() {
                        let clad_wt = clad.clad_weight_kg(props.inner_area_m2);
                        prop_row(ui, "处理方式", &clad.process_kind);
                        prop_row(ui, "复(覆)层厚度", &format!("{:.1} mm", clad.clad_thickness_mm));
                        prop_row(ui, "复(覆)层质量", &format!("{clad_wt:.2} kg"));
                    }
                    if let MainComponentKind::EllipticalHead {
                        blank_thickness_mm,
                        min_formed_thickness_mm,
                        straight_flange_mm,
                        inner_diameter_mm,
                        thickness_mm,
                        standard,
                        ..
                    } = &mc.kind
                    {
                        prop_row(ui, "投料厚度", &format!("{blank_thickness_mm:.1} mm"));
                        prop_row(ui, "最小成形厚度", &format!("{min_formed_thickness_mm:.2} mm"));
                        prop_row(ui, "直边高度", &format!("{straight_flange_mm:.0} mm"));
                        prop_row(ui, "封头标准", standard);
                        prop_row(ui, "体积(m³)", &format!("{:.4}", props.solid_volume_m3));
                        prop_row(ui, "内容积(m³)", &format!("{:.4}", props.internal_volume_m3));
                        prop_row(ui, "外表面积(m²)", &format!("{:.4}", props.outer_area_m2));
                        prop_row(ui, "内表面积(m²)", &format!("{:.4}", props.inner_area_m2));
                        prop_row(ui, "质心(距焊缝线)", &format!("{:.2} mm", props.cg_offset_mm));
                        prop_row(ui, "展开尺寸(mm)", &format!("{:.1}", props.unfold_length_mm));
                        prop_row(
                            ui,
                            "规格描述",
                            &clad.head_spec_description(
                                *inner_diameter_mm,
                                *thickness_mm,
                                *min_formed_thickness_mm,
                                *straight_flange_mm,
                            ),
                        );
                    } else {
                        match &mc.kind {
                            MainComponentKind::SphereShell {
                                inner_diameter_mm,
                                thickness_mm,
                                petal_bands,
                            } => {
                                prop_row(ui, "球壳内径 Di", &format!("{inner_diameter_mm:.0} mm"));
                                prop_row(ui, "名义壁厚 δn", &format!("{thickness_mm:.1} mm"));
                                prop_row(ui, "瓜瓣分带", &format!("{petal_bands} 带 (GB/T 12337)"));
                            }
                            MainComponentKind::TankBottom {
                                diameter_mm,
                                plate_thickness_mm,
                                annular_ring_thickness_mm,
                                slope_ratio,
                            } => {
                                prop_row(ui, "罐底外径 D", &format!("{diameter_mm:.0} mm"));
                                prop_row(ui, "中幅/边缘板厚", &format!("{plate_thickness_mm:.1} / {annular_ring_thickness_mm:.1} mm"));
                                prop_row(ui, "底板坡度 i", &format!("{slope_ratio:.3} (GB 50341)"));
                            }
                            MainComponentKind::TankRoof {
                                diameter_mm,
                                thickness_mm,
                                roof_kind,
                                rise_height_mm,
                            } => {
                                prop_row(ui, "罐顶型式", roof_kind.label());
                                prop_row(ui, "内径 / 顶板厚", &format!("Φ{diameter_mm:.0} × {thickness_mm:.1} mm"));
                                prop_row(ui, "拱(锥)高 H", &format!("{rise_height_mm:.0} mm"));
                            }
                            _ => {}
                        }
                        prop_row(ui, "体积(m³)", &format!("{:.4}", props.solid_volume_m3));
                        prop_row(ui, "内容积(m³)", &format!("{:.4}", props.internal_volume_m3));
                        let area_lbl = if matches!(mc.kind, MainComponentKind::Skirt { .. }) {
                            "涂装总面积(m²)"
                        } else {
                            "外表面积(m²)"
                        };
                        prop_row(ui, area_lbl, &format!("{:.3}", props.outer_area_m2));
                        prop_row(ui, "内表面积(m²)", &format!("{:.3}", props.inner_area_m2));
                        if let Some(snap) = tab.doc.get_computed_snapshot(mc.id)
                            && snap.weight_kg > 0.1
                        {
                            let diff_pct = ((props.weight_kg - snap.weight_kg) / snap.weight_kg * 100.0).abs();
                            if diff_pct > 3.0 {
                                prop_row(
                                    ui,
                                    "快照核对偏差",
                                    &format!("快照 {:.1}kg (偏差 {:.1}%)", snap.weight_kg, diff_pct),
                                );
                            }
                        }
                        prop_row(ui, "质心(距起始点)", &format!("{:.1} mm", props.cg_offset_mm));
                        prop_row(ui, "展开尺寸(mm)", &format!("{:.1}", props.unfold_length_mm));
                        let spec_desc = if clad.is_active() {
                            format!(
                                "{} [{}+{} δc={:.0}]",
                                mc.kind.spec_description(),
                                clad.clad_material,
                                mc.material,
                                clad.clad_thickness_mm
                            )
                        } else {
                            mc.kind.spec_description()
                        };
                        prop_row(ui, "规格描述", &spec_desc);
                    }
                } else if let Some(att) = tab.doc.find_attachment(sel_id) {
                    let can_edit_att = crate::dialogs::ActiveDialog::from_attachment(att).is_some();
                    prop_row(ui, "元件名", &att.name);
                    prop_row(
                        ui,
                        "模型颜色",
                        &format!(
                            "[{}, {}, {}] ({})",
                            att.visual.r, att.visual.g, att.visual.b, att.visual.alpha
                        ),
                    );
                    if can_edit_att {
                        ui.label(RichText::new("详细参数").size(12.0).color(theme::TEXT_SECONDARY));
                        if ui.small_button("设置").clicked() {
                            open_edit = true;
                        }
                        ui.end_row();
                    }
                    prop_row(ui, "元件类型", att.kind.type_label());
                    prop_row(ui, "材料", &att.material);
                    prop_row(
                        ui,
                        "材料密度",
                        &format!("{:.2} g/cm³", att.density_kg_m3 / 1000.0),
                    );
                    prop_row(ui, "单重(kg)", &format!("{:.2}", props.weight_kg));
                    prop_row(ui, "体积(m³)", &format!("{:.4}", props.solid_volume_m3));
                    prop_row(ui, "外表面积(m²)", &format!("{:.4}", props.outer_area_m2));
                    prop_row(
                        ui,
                        "质心(世界XYZ)",
                        &format!(
                            "({:.0}, {:.0}, {:.0}) mm",
                            props.cg_world_mm[0], props.cg_world_mm[1], props.cg_world_mm[2]
                        ),
                    );
                    match &att.kind {
                        AttachmentKind::TubeBundle {
                            bundle_kind,
                            layout_pattern,
                            tube_od_mm,
                            tube_wall_thickness_mm,
                            pitch_mm,
                            length_mm,
                            outer_limit_dia_mm,
                            baffle_count,
                            baffle_cut_ratio,
                            tie_rod_count,
                            tie_rod_dia_mm,
                            ..
                        } => {
                            let max_wt = (tube_od_mm * 0.4).clamp(0.8, 8.0);
                            let mut wt = pv_model::effective_tube_wall_thickness_mm(
                                *tube_od_mm,
                                *tube_wall_thickness_mm,
                            );
                            let tube_id = (tube_od_mm - 2.0 * wt).max(0.0);
                            prop_row(
                                ui,
                                "管束型式 / 排列",
                                &format!("{} / {}", bundle_kind.label(), layout_pattern.label()),
                            );
                            prop_row(
                                ui,
                                "管外径 / 内径",
                                &format!("Φ{tube_od_mm:.1} / Φ{tube_id:.1} mm"),
                            );
                            ui.label(
                                RichText::new("管壁厚 δ(mm)")
                                    .size(12.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            if ui
                                .add(
                                    egui::DragValue::new(&mut wt)
                                        .range(0.5..=max_wt)
                                        .speed(0.1)
                                        .max_decimals(1),
                                )
                                .on_hover_text("直接拖拽或输入换热管壁厚，实时联动 3D 空心管壁、算重、BOM 与 STEP 导出")
                                .changed()
                            {
                                let mut updated_kind = att.kind.clone();
                                if let AttachmentKind::TubeBundle {
                                    tube_wall_thickness_mm: wt_slot,
                                    ..
                                } = &mut updated_kind
                                {
                                    *wt_slot = wt;
                                }
                                quick_att_update = Some((
                                    att.id,
                                    att.name.clone(),
                                    att.material.clone(),
                                    updated_kind,
                                ));
                            }
                            ui.end_row();
                            prop_row(
                                ui,
                                "管心距 / 管长",
                                &format!("P={pitch_mm:.1}  L={length_mm:.0} mm"),
                            );
                            prop_row(
                                ui,
                                "限定圆 / 折流板",
                                &format!(
                                    "DL={outer_limit_dia_mm:.0}  ×{baffle_count}块 ({:.0}%)",
                                    baffle_cut_ratio * 100.0
                                ),
                            );
                            prop_row(
                                ui,
                                "拉杆配置",
                                &format!("×{tie_rod_count}根  Φ{tie_rod_dia_mm:.0} mm"),
                            );
                        }
                        AttachmentKind::SphereColumns {
                            count,
                            column_od_mm,
                            drop_height_mm,
                        } => {
                            prop_row(ui, "支柱数 / 外径", &format!("×{count}  Φ{column_od_mm:.0} mm"));
                            prop_row(ui, "球心至底高", &format!("{drop_height_mm:.0} mm"));
                        }
                        AttachmentKind::PreWeldClip {
                            count,
                            latitude_deg,
                            clip_width_mm,
                            clip_height_mm,
                            azimuths_deg,
                        } => {
                            prop_row(ui, "数量 / 纬度角", &format!("×{count}  {latitude_deg:.1}°"));
                            prop_row(ui, "单件尺寸", &format!("{clip_width_mm:.0}×{clip_height_mm:.0} mm"));
                            if !azimuths_deg.is_empty() {
                                prop_row(ui, "方位角表达式", &pv_model::format_azimuth_expression(azimuths_deg));
                            }
                        }
                        AttachmentKind::HelicalStrake {
                            height_mm,
                            pitch_mm,
                            starts,
                            width_mm,
                            thickness_mm,
                            ..
                        } => {
                            prop_row(ui, "头数 / 覆罩高", &format!("{starts}头  H={height_mm:.0} mm"));
                            prop_row(ui, "螺距 / 截面", &format!("P={pitch_mm:.0}  {width_mm:.0}×{thickness_mm:.0} mm"));
                        }
                        _ => {}
                    }
                    prop_row(ui, "规格描述", &att.kind.spec_description());
                }
            });

        let ghpv_remark = tab
            .doc
            .find_main(sel_id)
            .map(|mc| mc.mfg.remark.as_str())
            .or_else(|| tab.doc.find_attachment(sel_id).map(|att| att.mfg.remark.as_str()))
            .unwrap_or("");
        if let Some(rest) = ghpv_remark.strip_prefix("[GHPV:") {
            let (part_type_str, body) = match rest.split_once(']') {
                Some((pt, b)) => (pt.trim(), b.trim()),
                None => (rest.trim(), ""),
            };
            ui.add_space(8.0);
            egui::CollapsingHeader::new(
                RichText::new(format!("导入工程原始全量属性 (partType={part_type_str})"))
                    .size(11.5)
                    .strong()
                    .color(theme::ACCENT_DARK),
            )
            .id_salt(("ghpv_raw_meta_hdr", sel_id))
            .default_open(true)
            .show(ui, |ui| {
                Grid::new(("ghpv_raw_meta_grid", sel_id))
                    .num_columns(2)
                    .striped(true)
                    .spacing([10.0, 3.0])
                    .min_col_width(88.0)
                    .max_col_width(172.0)
                    .show(ui, |ui| {
                        prop_row(ui, "原始类型码", part_type_str);
                        for entry in body.split(" | ").map(str::trim).filter(|s| !s.is_empty()) {
                            if let Some((k, v)) = entry.split_once(':') {
                                prop_row(ui, k.trim(), v.trim());
                            } else {
                                prop_row(ui, "原始记录", entry);
                            }
                        }
                    });
            });
        }
    }

    ui.add_space(10.0);
    ui.separator();
    ui.add_space(4.0);
    let mut open_tech_spec = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("整机工程参数（可直接修改）")
                .size(11.5)
                .strong()
                .color(theme::TEXT_PRIMARY),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.small_button("完整特性表...").clicked() {
                open_tech_spec = true;
            }
        });
    });
    ui.add_space(4.0);

    let mut meta = tab.doc.meta.clone();
    let mut meta_changed = false;
    let s = tab.scene.summary.clone();
    let input_w = (ui.available_width() - 108.0).clamp(96.0, 174.0);
    Grid::new("ghpv_doc_meta_grid")
        .num_columns(2)
        .striped(true)
        .spacing([10.0, 4.0])
        .min_col_width(88.0)
        .max_col_width(174.0)
        .show(ui, |ui| {
            ui.label(RichText::new("设备位号").size(12.0).color(theme::TEXT_SECONDARY));
            if ui
                .add(egui::TextEdit::singleline(&mut meta.equipment_tag).desired_width(input_w))
                .changed()
            {
                meta_changed = true;
            }
            ui.end_row();

            ui.label(RichText::new("设备名称").size(12.0).color(theme::TEXT_SECONDARY));
            if ui
                .add(egui::TextEdit::singleline(&mut meta.equipment_name).desired_width(input_w))
                .changed()
            {
                meta_changed = true;
            }
            ui.end_row();

            ui.label(RichText::new("建设单位").size(12.0).color(theme::TEXT_SECONDARY));
            if ui
                .add(egui::TextEdit::singleline(&mut meta.client).desired_width(input_w))
                .changed()
            {
                meta_changed = true;
            }
            ui.end_row();

            prop_row(ui, "设计规范", &meta.design_code);

            ui.label(RichText::new("壳/管压力(MPa)").size(12.0).color(theme::TEXT_SECONDARY));
            ui.horizontal(|ui| {
                if ui
                    .add(egui::DragValue::new(&mut meta.design_pressure_a_mpa).range(-0.1..=40.0).speed(0.05))
                    .changed()
                {
                    meta_changed = true;
                }
                ui.label("/");
                if ui
                    .add(egui::DragValue::new(&mut meta.design_pressure_b_mpa).range(-0.1..=40.0).speed(0.05))
                    .changed()
                {
                    meta_changed = true;
                }
            });
            ui.end_row();

            ui.label(RichText::new("壳/管温度(℃)").size(12.0).color(theme::TEXT_SECONDARY));
            ui.horizontal(|ui| {
                if ui
                    .add(egui::DragValue::new(&mut meta.design_temp_a_c).range(-196.0..=650.0).speed(2.0))
                    .changed()
                {
                    meta_changed = true;
                }
                ui.label("/");
                if ui
                    .add(egui::DragValue::new(&mut meta.design_temp_b_c).range(-196.0..=650.0).speed(2.0))
                    .changed()
                {
                    meta_changed = true;
                }
            });
            ui.end_row();

            ui.label(RichText::new("腐蚀裕量(mm)").size(12.0).color(theme::TEXT_SECONDARY));
            ui.horizontal(|ui| {
                if ui
                    .add(egui::DragValue::new(&mut meta.corr_allow_a_mm).range(0.0..=12.0).speed(0.5))
                    .changed()
                {
                    meta_changed = true;
                }
                ui.label("/");
                if ui
                    .add(egui::DragValue::new(&mut meta.corr_allow_b_mm).range(0.0..=12.0).speed(0.5))
                    .changed()
                {
                    meta_changed = true;
                }
            });
            ui.end_row();

            ui.label(RichText::new("工作介质").size(12.0).color(theme::TEXT_SECONDARY));
            if ui
                .add(egui::TextEdit::singleline(&mut meta.medium).desired_width(input_w))
                .changed()
            {
                meta_changed = true;
            }
            ui.end_row();

            prop_row(ui, "金属总净重", &format!("{:.1} kg", s.dry_weight_kg));
            prop_row(ui, "操作总重", &format!("{:.1} kg", s.operating_weight_kg));
            prop_row(ui, "充水试压重", &format!("{:.1} kg", s.hydro_test_weight_kg));
            prop_row(ui, "总内容积", &format!("{:.3} m³", s.total_internal_vol_m3));
            prop_row(
                ui,
                "整机重心 XYZ",
                &format!(
                    "({:.0}, {:.0}, {:.0}) mm",
                    s.cg_world_mm[0], s.cg_world_mm[1], s.cg_world_mm[2]
                ),
            );
        });

    if let Some((node_id, name, material, kind)) = quick_att_update {
        app.engine.dispatch(EngineCommand::UpdateAttachment {
            node_id,
            name,
            material,
            kind,
        });
    }
    if meta_changed {
        app.engine.dispatch(EngineCommand::UpdateProjectMeta { meta });
    }

    // 实时 DRC 工程与制造门禁看板（支持一键定位违规构件与 DRC-3 外伸修复）
    let mut focus_drc_node: Option<NodeId> = None;
    let mut fix_drc_cmd: Option<EngineCommand> = None;
    if let Some(tab) = app.engine.current() {
        let issues = tab.validate_engineering_gates();
        let err_cnt = issues
            .iter()
            .filter(|i| i.severity == IssueSeverity::Error)
            .count();
        let warn_cnt = issues
            .iter()
            .filter(|i| i.severity == IssueSeverity::Warning)
            .count();

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(4.0);
        if issues.is_empty() {
            Frame::new()
                .fill(Color32::from_rgb(238, 250, 242))
                .stroke(Stroke::new(0.8, theme::WORKSHOP_GREEN))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new("✓ 实时 DRC 制造门禁：0 错误 / 0 告警")
                            .size(11.5)
                            .strong()
                            .color(Color32::from_rgb(16, 122, 54)),
                    );
                });
        } else {
            let hdr_col = if err_cnt > 0 {
                Color32::from_rgb(198, 42, 42)
            } else {
                Color32::from_rgb(186, 102, 16)
            };
            egui::CollapsingHeader::new(
                RichText::new(format!(
                    "⚠ 实时 DRC 制造门禁：{err_cnt} 错误 / {warn_cnt} 告警"
                ))
                .size(11.5)
                .strong()
                .color(hdr_col),
            )
            .id_salt("inspector_drc_gates_hdr")
            .default_open(true)
            .show(ui, |ui| {
                for issue in &issues {
                    let (bg, border, col) = match issue.severity {
                        IssueSeverity::Error => (
                            Color32::from_rgb(255, 242, 242),
                            Color32::from_rgb(220, 120, 120),
                            Color32::from_rgb(192, 36, 36),
                        ),
                        IssueSeverity::Warning => (
                            Color32::from_rgb(255, 249, 236),
                            Color32::from_rgb(226, 174, 86),
                            Color32::from_rgb(168, 92, 12),
                        ),
                        IssueSeverity::Info => (
                            theme::SURFACE_TOP,
                            theme::BORDER_LIGHT,
                            theme::TEXT_SECONDARY,
                        ),
                    };
                    let matched_id = find_issue_node_id(&tab.doc, &issue.component_tag);
                    let drc3_fix = if issue.title.contains("[DRC-3]")
                        && let Some(nid) = matched_id
                        && let Some(att) = tab.doc.find_attachment(nid)
                        && let AttachmentKind::Nozzle {
                            dn_mm,
                            projection_mm,
                            wall_thickness_mm,
                            axial_offset_mm,
                            angle_deg,
                            has_repad,
                            pn_mpa,
                            is_manhole,
                            flange_spec,
                        } = &att.kind
                    {
                        let rec = parse_recommended_projection_mm(&issue.message).unwrap_or_else(|| {
                            let parent_r_out = find_parent_outer_radius(&tab.doc, nid).unwrap_or(500.0);
                            parent_r_out + pv_engine::recommend_nozzle_projection_mm(*dn_mm, *pn_mpa, 0.0)
                        });
                        Some((
                            nid,
                            att.name.clone(),
                            att.material.clone(),
                            AttachmentKind::Nozzle {
                                dn_mm: *dn_mm,
                                projection_mm: rec.max(*projection_mm),
                                wall_thickness_mm: *wall_thickness_mm,
                                axial_offset_mm: *axial_offset_mm,
                                angle_deg: *angle_deg,
                                has_repad: *has_repad,
                                pn_mpa: *pn_mpa,
                                is_manhole: *is_manhole,
                                flange_spec: flange_spec.clone(),
                            },
                        ))
                    } else {
                        None
                    };
                    let drc_coil_fix = if issue.title.contains("[DRC-COIL]")
                        && let Some(nid) = matched_id
                        && let Some(suggested_axial) = parse_suggested_coil_axial_mm(&issue.message)
                        && let Some(att) = tab.doc.find_attachment(nid)
                        && let AttachmentKind::Nozzle {
                            dn_mm,
                            projection_mm,
                            wall_thickness_mm,
                            angle_deg,
                            has_repad,
                            pn_mpa,
                            is_manhole,
                            flange_spec,
                            ..
                        } = &att.kind
                    {
                        Some((
                            nid,
                            att.name.clone(),
                            att.material.clone(),
                            AttachmentKind::Nozzle {
                                dn_mm: *dn_mm,
                                projection_mm: *projection_mm,
                                wall_thickness_mm: *wall_thickness_mm,
                                axial_offset_mm: suggested_axial,
                                angle_deg: *angle_deg,
                                has_repad: *has_repad,
                                pn_mpa: *pn_mpa,
                                is_manhole: *is_manhole,
                                flange_spec: flange_spec.clone(),
                            },
                        ))
                    } else {
                        None
                    };

                    Frame::new()
                        .fill(bg)
                        .stroke(Stroke::new(0.8, border))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!("[{}] {}", issue.component_tag, issue.title))
                                        .size(11.0)
                                        .strong()
                                        .color(col),
                                );
                            });
                            ui.label(
                                RichText::new(&issue.message)
                                    .size(10.5)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            if matched_id.is_some() || drc3_fix.is_some() || drc_coil_fix.is_some() {
                                ui.horizontal(|ui| {
                                    if let Some(nid) = matched_id
                                        && ui
                                            .small_button("定位")
                                            .on_hover_text("在元件树和 3D 视口中选中该构件")
                                            .clicked()
                                    {
                                        focus_drc_node = Some(nid);
                                    }
                                    if let Some(nid) = matched_id
                                        && ui
                                            .small_button("编辑")
                                            .on_hover_text("选中该构件并直接打开其参数弹窗修改")
                                            .clicked()
                                    {
                                        focus_drc_node = Some(nid);
                                        open_edit = true;
                                    }
                                    if let Some((nid, name, material, kind)) = drc3_fix
                                        && ui
                                            .small_button("一键修复外伸")
                                            .on_hover_text("按 SEC-15 动态建议值更新管口外伸高度")
                                            .clicked()
                                    {
                                        focus_drc_node = Some(nid);
                                        fix_drc_cmd = Some(EngineCommand::UpdateAttachment {
                                            node_id: nid,
                                            name,
                                            material,
                                            kind,
                                        });
                                    }
                                    if let Some((nid, name, material, kind)) = drc_coil_fix
                                        && ui
                                            .small_button("一键避让盘管")
                                            .on_hover_text("将管口轴向偏移移至相邻盘管正中避让位")
                                            .clicked()
                                    {
                                        focus_drc_node = Some(nid);
                                        fix_drc_cmd = Some(EngineCommand::UpdateAttachment {
                                            node_id: nid,
                                            name,
                                            material,
                                            kind,
                                        });
                                    }
                                });
                            }
                        });
                    ui.add_space(3.0);
                }
            });
        }
    }
    if let Some(nid) = focus_drc_node
        && let Some(tab) = app.engine.current_mut()
    {
        tab.selected_node = Some(nid);
    }
    if let Some(cmd) = fix_drc_cmd {
        app.engine.dispatch(cmd);
    }

    if open_edit {
        app.open_edit_dialog_for_selected();
    } else if open_tech_spec {
        app.open_tech_spec_dialog();
    }
}

fn find_issue_node_id(doc: &PvDocument, component_tag: &str) -> Option<NodeId> {
    let raw = component_tag.strip_prefix("管口 ").unwrap_or(component_tag).trim();
    let first = raw
        .split(" / ")
        .next()
        .and_then(|s| s.split(" ↔ ").next())
        .map(str::trim)
        .unwrap_or(raw);
    if first.is_empty() {
        return None;
    }
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if mc.name == first {
                return Some(mc.id);
            }
            for att in &mc.attachments {
                if att.name == first {
                    return Some(att.id);
                }
            }
        }
    }
    None
}

fn find_parent_outer_radius(doc: &PvDocument, att_id: NodeId) -> Option<f64> {
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if mc.attachments.iter().any(|a| a.id == att_id) {
                let thk = match mc.kind {
                    MainComponentKind::Cylinder { thickness_mm, .. }
                    | MainComponentKind::EllipticalHead { thickness_mm, .. }
                    | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                    | MainComponentKind::Skirt { thickness_mm, .. }
                    | MainComponentKind::Cone { thickness_mm, .. } => thickness_mm,
                    _ => 0.0,
                };
                return Some(mc.kind.end_diameter_mm() * 0.5 + thk);
            }
        }
    }
    None
}

fn parse_recommended_projection_mm(msg: &str) -> Option<f64> {
    let idx = msg.find('≥')?;
    let rest = &msg[idx + '≥'.len_utf8()..];
    let num_str: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    num_str.parse::<f64>().ok().filter(|v| *v > 0.0)
}

fn parse_suggested_coil_axial_mm(msg: &str) -> Option<f64> {
    let key = "调整至 L=";
    let idx = msg.find(key)?;
    let rest = &msg[idx + key.len()..];
    let num_str: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    num_str.parse::<f64>().ok().filter(|v| *v >= 0.0)
}

/// 湖阳工业 8 大特种防腐内衬配方 + 14 列实时联动报价
fn render_lining_quote_tab(app: &mut PvStudioApp, ui: &mut Ui) {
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

    Grid::new("lining_form_grid")
        .num_columns(2)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            ui.label("防腐内衬工艺:");
            egui::ComboBox::from_id_salt("lining_kind_combo")
                .width(145.0)
                .selected_text(lining.kind.label())
                .show_ui(ui, |ui| {
                    for k in LiningKind::ALL {
                        if ui.selectable_value(&mut lining.kind, k, k.label()).clicked() {
                            if k == LiningKind::None {
                                lining.thickness_mm = 0.0;
                                lining.vent_hole = false;
                                lining.extend_bolts = false;
                            } else if lining.thickness_mm < 1.0 {
                                lining.thickness_mm = 4.0;
                                lining.spark_test_kv = 15.0;
                                lining.vent_hole = k != LiningKind::GlassFlake;
                                lining.extend_bolts = true;
                            }
                        }
                    }
                });
            ui.end_row();

            ui.label("内衬厚度 (mm):");
            ui.add(egui::DragValue::new(&mut lining.thickness_mm).range(0.0..=20.0).speed(0.5));
            ui.end_row();

            ui.label("电火花电压 (kV):");
            ui.add(egui::DragValue::new(&mut lining.spark_test_kv).range(0.0..=30.0).speed(0.5));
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
                ui.checkbox(&mut lining.vent_hole, "开设 Φ6 检漏孔");
            }
            ui.end_row();

            ui.label("法兰螺栓联动:");
            ui.checkbox(&mut lining.extend_bolts, "翻边自动加长螺栓");
            ui.end_row();
        });

    let vent_code = match lining.kind {
        LiningKind::None => None,
        LiningKind::Ptfe => Some("PTFE"),
        LiningKind::Pfa => Some("PFA"),
        LiningKind::Fep => Some("FEP"),
        LiningKind::Po | LiningKind::PpPe => Some("PO"),
        LiningKind::Rubber | LiningKind::ButylRubber => Some("RUBBER"),
        LiningKind::GlassFlake => Some("GLASS_FLAKE"),
    };
    if let Some(code) = vent_code
        && let Some(vb) = pv_standards::StandardsCatalog::find_vent_hole_boss(code)
    {
        ui.add_space(3.0);
        let tip_color = if vb.vent_hole_allowed {
            theme::WORKSHOP_GREEN
        } else {
            Color32::from_rgb(198, 52, 52)
        };
        ui.label(
            RichText::new(format!("检漏孔标准：{} | {}", vb.boss_spec, vb.spacing_rule))
                .size(10.3)
                .color(tip_color),
        );
    }

    if lining != orig {
        app.engine.dispatch(EngineCommand::UpdateLining { lining });
    }

    let cached_quote = app.engine.current().and_then(|t| t.quote_cache.clone());
    let mut trigger_quote = false;

    ui.add_space(10.0);
    ui.separator();
    ui.add_space(4.0);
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
    ui.add_space(4.0);

    Grid::new("quote_summary_grid")
        .num_columns(2)
        .striped(true)
        .spacing([10.0, 4.0])
        .min_col_width(115.0)
        .show(ui, |ui| {
            prop_row(ui, "金属净重 / 下料重", &format!("{:.1} / {:.1} kg", s.dry_weight_kg, s.dry_weight_kg / 0.85));
            prop_row(ui, "内衬总面积", &format!("{:.2} m²", s.total_inner_area_m2));
            prop_row(ui, "内衬估算重", &format!("{:.1} kg", s.lining_weight_kg));
            prop_row(ui, "外壁涂装面积", &format!("{:.2} m²", s.total_outer_area_m2));
            if let Some(q) = &cached_quote {
                let c = &q.columns;
                prop_row(ui, "01列 主材费", &format!("¥{:.2}", c.col01_main_material));
                prop_row(ui, "03列 特种防腐费", &format!("¥{:.2}", c.col03_lining_cost));
                prop_row(ui, "09列 表面涂装费", &format!("¥{:.2}", c.col09_surface_coating));
                prop_row(ui, "12列 不含税成本", &format!("¥{:.2}", c.col12_total_cost));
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
                    "参考含税估价",
                    &format!("¥{:.0} ({:.2} 万元)", s.estimated_quote_cny, s.estimated_quote_cny / 10_000.0),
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
fn render_workshop_tab(app: &mut PvStudioApp, ui: &mut Ui) {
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
                    RichText::new(format!("整机完工进度：{done} / {total} 件 ({:.1}%)", ratio * 100.0))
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
                .or_else(|| tab.doc.find_attachment(sel_id).map(|a| (a.name.clone(), a.mfg.clone())));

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
                        ui.label(RichText::new("负责班组").size(12.0).color(theme::TEXT_SECONDARY));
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

                        ui.label(RichText::new("炉批号追溯").size(12.0).color(theme::TEXT_SECONDARY));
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

                        ui.label(RichText::new("检验备注").size(12.0).color(theme::TEXT_SECONDARY));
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
        app.engine.dispatch(EngineCommand::SetMfgStage { node_id: id, stage });
    }
    if let Some((id, mfg)) = mfg_update {
        app.engine.dispatch(EngineCommand::UpdateMfgStatus { node_id: id, mfg });
    }
}

/// 3D 审图批注 + SolidCraft 命名检查点快照
fn render_notes_checkpoints_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    let mut cmds = Vec::new();
    ui.label(
        RichText::new("命名检查点快照（Checkpoint）")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(&mut app.checkpoint_draft)
                .desired_width(ui.available_width() - 78.0),
        );
        if ui.button("存快照").clicked() && !app.checkpoint_draft.trim().is_empty() {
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
        ui.checkbox(&mut tab.viewport.show_review_notes, "在 3D 视口叠加显示审图批注气泡");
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
                        ui.label(RichText::new(format!("#{} {}", note.id, note.author)).size(11.0).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button(if note.resolved { "已销项" } else { "待处理" })
                                .clicked()
                            {
                                cmds.push(EngineCommand::ToggleNoteResolved { note_id: note.id });
                            }
                            if let Some(tid) = note.target_node
                                && ui.small_button("定位").on_hover_text("在树与3D视口选中关联构件").clicked()
                            {
                                focus_node = Some(tid);
                            }
                        });
                    });
                    ui.label(RichText::new(&note.content).size(11.5).color(theme::TEXT_SECONDARY));
                });
            ui.add_space(3.0);
        }
    }

    if let Some(tid) = focus_node
        && let Some(tab) = app.engine.current_mut()
    {
        tab.selected_node = Some(tid);
    }
    for c in cmds {
        app.engine.dispatch(c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drc_parsers_extract_coil_axial_and_projection_values() {
        let coil_msg = "管口 N1 (θ=180°) 与外半管盘管干涉，建议将轴向偏移调整至 L=1125.5mm 避开盘管";
        assert_eq!(parse_suggested_coil_axial_mm(coil_msg), Some(1125.5));
        assert_eq!(parse_suggested_coil_axial_mm("调整至 L=0mm"), Some(0.0));
        assert_eq!(parse_suggested_coil_axial_mm("无建议位"), None);

        let drc3_msg = "接管外伸不足，按 SEC-15 建议外伸 ≥285mm";
        assert_eq!(parse_recommended_projection_mm(drc3_msg), Some(285.0));
        assert_eq!(parse_recommended_projection_mm("外伸不足"), None);
    }

    #[test]
    fn find_issue_node_id_resolves_single_slash_and_coil_tags() -> Result<(), &'static str> {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let (nozzle_id, nozzle_name) = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .flat_map(|mc| mc.attachments.iter())
            .find(|a| matches!(a.kind, AttachmentKind::Nozzle { .. }))
            .map(|a| (a.id, a.name.clone()))
            .ok_or("preset should contain at least one nozzle")?;

        assert_eq!(
            find_issue_node_id(&doc, &format!("管口 {nozzle_name}")),
            Some(nozzle_id)
        );
        assert_eq!(
            find_issue_node_id(&doc, &format!("管口 {nozzle_name} / 鞍座1")),
            Some(nozzle_id)
        );
        assert_eq!(
            find_issue_node_id(&doc, &format!("管口 {nozzle_name} ↔ 半管盘管1")),
            Some(nozzle_id)
        );
        assert_eq!(find_issue_node_id(&doc, "不存在的构件"), None);
        Ok(())
    }
}
