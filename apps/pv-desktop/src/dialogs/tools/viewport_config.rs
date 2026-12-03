//! 3 标签页「显示与交互设置」弹窗（背景与配色 / 标注与精细度 / 导航与触控板）

use super::*;
use egui::Ui;

/// 显示与交互设置弹窗单帧输出动作
pub(super) struct ViewportConfigOutcome {
    pub apply_scheme: Option<ViewportColorScheme>,
    pub close_clicked: bool,
    pub extra_cmds: Vec<EngineCommand>,
}

/// 渲染「显示与交互设置」三标签页模态弹窗
pub(super) fn render_viewport_config_dialog(
    app: &mut PvStudioApp,
    ctx: &Context,
    scheme: &mut ViewportColorScheme,
    scheme_path: &mut String,
    active_tab: &mut usize,
    keep_open: &mut bool,
) -> ViewportConfigOutcome {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum CfgFooterAct {
        None,
        ResetDefault,
        Cancel,
        Apply,
    }

    let mut out = ViewportConfigOutcome {
        apply_scheme: None,
        close_clicked: false,
        extra_cmds: Vec::new(),
    };

    let act = crate::dialog_helpers::cad_modal_dialog(
        ctx,
        "pv_dlg_tools_mod_5",
        "显示与交互设置 · 背景、标注与鼠标导航",
        [500.0, 465.0],
        keep_open,
        |ui| {
            render_config_tabs(ui, active_tab);
            ui.add_space(6.0);
            match *active_tab {
                0 => render_background_and_palette_tab(
                    app,
                    ui,
                    scheme,
                    scheme_path,
                    &mut out.extra_cmds,
                ),
                1 => render_labels_and_precision_tab(app, ui, scheme),
                _ => render_navigation_and_trackpad_tab(app, ui),
            }
        },
        |ui| {
            let mut res = CfgFooterAct::None;
            ui.horizontal(|ui| {
                if ui.button("恢复默认").clicked() {
                    res = CfgFooterAct::ResetDefault;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("取消").clicked() {
                        res = CfgFooterAct::Cancel;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("确定并应用").color(Color32::WHITE))
                                .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        res = CfgFooterAct::Apply;
                    }
                });
            });
            if res == CfgFooterAct::None
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter))
            {
                res = CfgFooterAct::Apply;
            }
            res
        },
    )
    .unwrap_or(CfgFooterAct::None);

    match act {
        CfgFooterAct::None => {}
        CfgFooterAct::ResetDefault => {
            *scheme = ViewportColorScheme::default();
            diagrams::set_dark_cad_diagram_mode(false);
            if let Some(tab) = app.engine.current_mut() {
                tab.viewport.nav_preset = pv_viewport::NavigationPreset::Classic;
                tab.viewport.trackpad_two_finger_orbit = true;
                tab.viewport.show_silhouettes = true;
            }
            if pv_engine::set_mesh_precision(scheme.display_precision)
                && let Some(tab) = app.engine.current_mut()
            {
                tab.rebuild_scene();
            }
        }
        CfgFooterAct::Cancel => {
            out.close_clicked = true;
        }
        CfgFooterAct::Apply => {
            out.apply_scheme = Some(scheme.clone());
            out.close_clicked = true;
        }
    }

    out
}

/// 顶部 3 标签切换条
fn render_config_tabs(ui: &mut Ui, active_tab: &mut usize) {
    Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(6, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                for (idx, title) in [
                    (0usize, "背景与配色"),
                    (1usize, "标注与精细度"),
                    (2usize, "导航与触控板"),
                ] {
                    let active = *active_tab == idx;
                    let text = if active {
                        RichText::new(title)
                            .size(11.0)
                            .strong()
                            .color(Color32::WHITE)
                    } else {
                        RichText::new(title).size(11.0).color(theme::TEXT_PRIMARY)
                    };
                    if ui
                        .add(egui::Button::new(text).fill(if active {
                            theme::ACCENT_BLUE
                        } else {
                            theme::SURFACE_WHITE
                        }))
                        .clicked()
                    {
                        *active_tab = idx;
                    }
                }
            });
        });
}

/// 标签页 0：视口背景模式、工程预览底色与 7 色配色板
fn render_background_and_palette_tab(
    app: &mut PvStudioApp,
    ui: &mut Ui,
    scheme: &mut ViewportColorScheme,
    scheme_path: &mut String,
    extra_cmds: &mut Vec<EngineCommand>,
) {
    ui.label(RichText::new("1. 视口背景模式（线框模式下建议切换纯色）").strong());
    ui.horizontal(|ui| {
        ui.radio_value(&mut scheme.background.gradient, false, "纯色");
        ui.radio_value(&mut scheme.background.gradient, true, "渐变（经典青蓝）");
        ui.separator();
        ui.label("顶:");
        ui.color_edit_button_srgb(&mut scheme.background.top_rgb);
        ui.label("底:");
        ui.color_edit_button_srgb(&mut scheme.background.bottom_rgb);
    });
    ui.horizontal(|ui| {
        if ui.small_button("经典青蓝").clicked() {
            scheme.background = BackgroundConfig::default();
        }
        if ui.small_button("纯白出图").clicked() {
            scheme.background = BackgroundConfig {
                gradient: false,
                top_rgb: [255, 255, 255],
                bottom_rgb: [255, 255, 255],
            };
        }
        if ui.small_button("浅灰护眼").clicked() {
            scheme.background = BackgroundConfig {
                gradient: false,
                top_rgb: [236, 240, 246],
                bottom_rgb: [236, 240, 246],
            };
        }
        if ui.small_button("深空暗色").clicked() {
            scheme.background = BackgroundConfig {
                gradient: true,
                top_rgb: [36, 44, 56],
                bottom_rgb: [18, 24, 32],
            };
        }
    });

    ui.separator();
    ui.label(RichText::new("2. 工程预览底色与 7 色元件配色方案").strong());
    ui.horizontal(|ui| {
        ui.label("预览工程图配色:");
        let mut dark_cad = diagrams::is_dark_cad_diagram_mode();
        if ui
            .checkbox(&mut dark_cad, "经典 CAD 黑底 (不选为默认蓝图白底)")
            .changed()
        {
            diagrams::set_dark_cad_diagram_mode(dark_cad);
        }
    });
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        for col in &mut scheme.part_palette {
            ui.color_edit_button_srgb(col);
        }
        if ui.small_button("套用到全机").clicked() {
            let pal = scheme.part_palette;
            if let Some(tab) = app.engine.current() {
                let mut idx = 0usize;
                for ap in &tab.doc.assemblies {
                    for mc in &ap.main_chain {
                        let c = pal[idx % pal.len()];
                        let mut v = mc.visual;
                        v.r = c[0];
                        v.g = c[1];
                        v.b = c[2];
                        extra_cmds.push(EngineCommand::SetPartVisual {
                            node_id: mc.id,
                            visual: v,
                        });
                        idx += 1;
                        for att in &mc.attachments {
                            let ac = pal[idx % pal.len()];
                            let mut av = att.visual;
                            av.r = ac[0];
                            av.g = ac[1];
                            av.b = ac[2];
                            extra_cmds.push(EngineCommand::SetPartVisual {
                                node_id: att.id,
                                visual: av,
                            });
                            idx += 1;
                        }
                    }
                }
                app.engine.status_message = "已按当前 7 色配色板更新整机构件颜色".to_string();
            }
        }
    });
    ui.horizontal(|ui| {
        ui.label("工作区方案:");
        ui.add(egui::TextEdit::singleline(scheme_path).desired_width(230.0));
        if ui.small_button("保存全套").clicked() {
            let bundle = collect_workspace_profile(app, scheme);
            match serde_json::to_string_pretty(&bundle) {
                Ok(json) => {
                    app.request_export_text_file(
                        "完整工作区显示与交互方案 (JSON)",
                        scheme_path.trim().to_string(),
                        json,
                    );
                }
                Err(e) => {
                    app.engine.status_message = format!("序列化工作区方案失败：{e}");
                }
            }
        }
        if ui.small_button("加载方案").clicked() {
            match std::fs::read_to_string(scheme_path.trim()) {
                Ok(raw) => {
                    if let Ok(bundle) = serde_json::from_str::<WorkspaceProfileBundle>(&raw) {
                        apply_workspace_profile(app, scheme, &bundle);
                        app.engine.status_message =
                            format!("已加载完整工作区 Profile：{scheme_path}");
                    } else if let Ok(loaded) = serde_json::from_str::<ViewportColorScheme>(&raw) {
                        *scheme = loaded;
                        if pv_engine::set_mesh_precision(scheme.display_precision)
                            && let Some(tab) = app.engine.current_mut()
                        {
                            tab.rebuild_scene();
                        }
                        app.engine.status_message =
                            format!("已加载兼容视口配色方案：{scheme_path}");
                    } else {
                        app.engine.status_message =
                            "解析工作区 Profile JSON 失败：格式不匹配".to_string();
                    }
                }
                Err(e) => {
                    app.engine.status_message = format!("读取工作区方案失败：{e}");
                }
            }
        }
    });
}

/// 标签页 1：3D 管口符号与三维曲面显示精细度
fn render_labels_and_precision_tab(
    app: &mut PvStudioApp,
    ui: &mut Ui,
    scheme: &mut ViewportColorScheme,
) {
    ui.label(RichText::new("3D 管口符号与三维曲面显示精细度").strong());
    ui.add_space(4.0);
    Grid::new("dlg_cfg_display_grid")
        .num_columns(2)
        .spacing([10.0, 8.0])
        .show(ui, |ui| {
            ui.label("3D 管口符号字高 (px):");
            ui.add(egui::Slider::new(&mut scheme.nozzle_label_font_size, 8.0..=24.0).step_by(0.5));
            ui.end_row();
            ui.label("管口符号样式:");
            ui.horizontal(|ui| {
                ui.radio_value(&mut scheme.nozzle_label_pill, false, "无框黑字");
                ui.radio_value(&mut scheme.nozzle_label_pill, true, "淡黄胶囊标牌");
            });
            ui.end_row();
            ui.label("模型显示精度 (默认 3):");
            if ui
                .add(egui::Slider::new(&mut scheme.display_precision, 1..=5).suffix(" 档"))
                .changed()
                && pv_engine::set_mesh_precision(scheme.display_precision)
                && let Some(tab) = app.engine.current_mut()
            {
                tab.rebuild_scene();
            }
            ui.end_row();
            ui.label("曲面轮廓勾边:");
            if let Some(tab) = app.engine.current_mut() {
                ui.checkbox(
                    &mut tab.viewport.show_silhouettes,
                    "视角切线自动勾勒 1.5px 轮廓线 (Silhouette)",
                );
            }
            ui.end_row();
        });
    ui.add_space(6.0);
    ui.label(
        RichText::new("注：显示精度仅影响三维曲面显示光滑度，不影响实体重量与工程计算精度。")
            .size(10.8)
            .color(theme::TEXT_MUTED),
    );
}

/// 标签页 2：鼠标导航预设与触摸板偏好
fn render_navigation_and_trackpad_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    ui.label(RichText::new("3D 视口鼠标导航方案与触控板偏好").strong());
    ui.add_space(4.0);
    if let Some(tab) = app.engine.current_mut() {
        for preset in pv_viewport::NavigationPreset::ALL {
            let active = tab.viewport.nav_preset == preset;
            let card = Frame::new()
                .fill(if active {
                    theme::HOVER_FILL
                } else {
                    theme::SURFACE_WHITE
                })
                .stroke(Stroke::new(
                    if active { 1.2 } else { 0.8 },
                    if active {
                        theme::ACCENT_BLUE
                    } else {
                        theme::BORDER_LIGHT
                    },
                ))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(9, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.radio_value(
                        &mut tab.viewport.nav_preset,
                        preset,
                        RichText::new(preset.label()).strong(),
                    );
                    ui.label(
                        RichText::new(preset.hint())
                            .size(10.3)
                            .color(theme::TEXT_SECONDARY),
                    );
                });
            if card.response.interact(egui::Sense::click()).clicked() {
                tab.viewport.nav_preset = preset;
            }
            ui.add_space(3.0);
        }
        ui.separator();
        ui.add_space(2.0);
        ui.checkbox(
            &mut tab.viewport.trackpad_two_finger_orbit,
            "触摸板双指默认旋转视角（取消勾选则为双指缩放）",
        );
    } else {
        ui.label(
            RichText::new("当前无激活工程标签页，打开模型后可调整视口导航方案。")
                .color(theme::TEXT_MUTED),
        );
    }
}

/// 完整工作区配置方案 Profile（统一背景配色、标注精度、导航手势与 AI 界面偏好）
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(crate) struct WorkspaceProfileBundle {
    pub version: u32,
    pub scheme: ViewportColorScheme,
    pub nav_preset: pv_viewport::NavigationPreset,
    pub trackpad_two_finger_orbit: bool,
    pub show_silhouettes: bool,
    pub ai_detached_window: bool,
    pub ai_collapse_history: bool,
    pub ai_quick_chips_idx: usize,
}

pub(crate) fn collect_workspace_profile(
    app: &PvStudioApp,
    scheme: &ViewportColorScheme,
) -> WorkspaceProfileBundle {
    let (nav_preset, trackpad, sil) = app
        .engine
        .current()
        .map(|t| {
            (
                t.viewport.nav_preset,
                t.viewport.trackpad_two_finger_orbit,
                t.viewport.show_silhouettes,
            )
        })
        .unwrap_or((pv_viewport::NavigationPreset::Classic, true, true));
    let chips_idx = crate::ai_settings_dialog::AiQuickChipsMode::ALL
        .iter()
        .position(|&m| m == app.agent.ai_modeling.quick_chips_mode)
        .unwrap_or(0);
    WorkspaceProfileBundle {
        version: 1,
        scheme: scheme.clone(),
        nav_preset,
        trackpad_two_finger_orbit: trackpad,
        show_silhouettes: sil,
        ai_detached_window: app.agent.ai_modeling.detached_window,
        ai_collapse_history: app.agent.ai_modeling.collapse_history_steps,
        ai_quick_chips_idx: chips_idx,
    }
}

pub(crate) fn apply_workspace_profile(
    app: &mut PvStudioApp,
    scheme: &mut ViewportColorScheme,
    bundle: &WorkspaceProfileBundle,
) {
    *scheme = bundle.scheme.clone();
    let precision_changed = pv_engine::set_mesh_precision(scheme.display_precision);
    for tab in &mut app.engine.tabs {
        tab.viewport.apply_color_scheme(scheme);
        tab.viewport.nav_preset = bundle.nav_preset;
        tab.viewport.trackpad_two_finger_orbit = bundle.trackpad_two_finger_orbit;
        tab.viewport.show_silhouettes = bundle.show_silhouettes;
        if precision_changed {
            tab.rebuild_scene();
        }
    }
    app.agent.ai_modeling.detached_window = bundle.ai_detached_window;
    app.agent.ai_modeling.collapse_history_steps = bundle.ai_collapse_history;
    if let Some(&mode) =
        crate::ai_settings_dialog::AiQuickChipsMode::ALL.get(bundle.ai_quick_chips_idx)
    {
        app.agent.ai_modeling.quick_chips_mode = mode;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn workspace_profile_bundle_roundtrips_viewport_and_ai_prefs() -> Result<(), String> {
        let mut app = PvStudioApp::new_for_test();
        let scheme = ViewportColorScheme {
            display_precision: 5,
            ..ViewportColorScheme::default()
        };
        app.agent.ai_modeling.detached_window = true;
        app.agent.ai_modeling.collapse_history_steps = false;
        let bundle = collect_workspace_profile(&app, &scheme);
        let raw = serde_json::to_string(&bundle).map_err(|e| e.to_string())?;
        let parsed: WorkspaceProfileBundle =
            serde_json::from_str(&raw).map_err(|e| e.to_string())?;

        let mut app2 = PvStudioApp::new_for_test();
        let mut scheme2 = ViewportColorScheme::default();
        apply_workspace_profile(&mut app2, &mut scheme2, &parsed);
        assert_eq!(scheme2.display_precision, 5);
        assert!(app2.agent.ai_modeling.detached_window);
        assert!(!app2.agent.ai_modeling.collapse_history_steps);
        Ok(())
    }
}
