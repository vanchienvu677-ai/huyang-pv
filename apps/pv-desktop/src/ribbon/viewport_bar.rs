//! 3D 视口快捷工具条（视图/显示模式/剖切/爆炸/测量/标牌/干涉）

use super::draw_row_bottom_line;
use crate::PvStudioApp;
use crate::dialogs::ActiveDialog;
use egui::{CornerRadius, Frame, Margin, RichText, Ui};
use pv_engine::EngineCommand;
use pv_ui_kit::icons::CadIcon;
use pv_ui_kit::{theme, toolbar_icon_btn};
use pv_viewport::{DisplayMode, StandardView};

/// 绘制第 5 行：通栏视口快捷工具条（1:1 复刻 GHPV V2.1 紧凑纯图标行 + 3D 方块视角 + 消隐线框）
pub fn show_viewport_toolbar(app: &mut PvStudioApp, ui: &mut Ui) {
    let row5 = Frame::new()
        .fill(theme::SURFACE_TOP)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let widgets = &mut ui.style_mut().visuals.widgets;
            widgets.inactive.corner_radius = CornerRadius::same(2);
            widgets.hovered.corner_radius = CornerRadius::same(2);
            widgets.active.corner_radius = CornerRadius::same(2);
            egui::ScrollArea::horizontal()
                .id_salt("viewport_toolbar_scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;

                        // 分组 1：视口方向（缩放适配 + 7 个 3D 立方体视角图标）
                        ui.label(
                            RichText::new("视口方向")
                                .size(10.0)
                                .color(theme::TEXT_MUTED),
                        );
                        if toolbar_icon_btn(ui, CadIcon::ZoomFit, "缩放适配全机 (F)", false)
                            .clicked()
                        {
                            app.engine.fit_current_view();
                        }
                        for (icon, sv) in [
                            (CadIcon::ViewFront, StandardView::Front),
                            (CadIcon::ViewTop, StandardView::Top),
                            (CadIcon::ViewLeft, StandardView::Left),
                            (CadIcon::ViewBack, StandardView::Back),
                            (CadIcon::ViewRight, StandardView::Right),
                            (CadIcon::ViewBottom, StandardView::Bottom),
                            (CadIcon::ViewIso, StandardView::Isometric),
                        ] {
                            if toolbar_icon_btn(ui, icon, sv.label(), false).clicked() {
                                app.engine.apply_standard_view(sv);
                            }
                        }

                        ui.separator();

                        if let Some(tab) = app.engine.current_mut() {
                            // 分组 2：呈现模式（正交/透视 + 实体边线 / 线框 / 消隐线框 / 壳体半透明）
                            ui.label(RichText::new("呈现").size(10.0).color(theme::TEXT_MUTED));
                            let ortho_lbl = if tab.viewport.camera.orthographic {
                                "正交"
                            } else {
                                "透视"
                            };
                            if ui
                                .selectable_label(
                                    tab.viewport.camera.orthographic,
                                    RichText::new(ortho_lbl).size(theme::FONT_LABEL),
                                )
                                .on_hover_text("切换正交投影 / 透视投影")
                                .clicked()
                            {
                                tab.viewport.camera.orthographic =
                                    !tab.viewport.camera.orthographic;
                            }

                            // 呈现模式：实体边线 / 线框 / 投影消隐线框 / 壳体半透明
                            if toolbar_icon_btn(
                                ui,
                                CadIcon::Shaded,
                                "实体着色 + 黑色工程边线",
                                tab.viewport.display_mode == DisplayMode::ShadedWithEdges,
                            )
                            .clicked()
                            {
                                tab.viewport.display_mode = DisplayMode::ShadedWithEdges;
                            }
                            if toolbar_icon_btn(
                                ui,
                                CadIcon::Wireframe,
                                "线框模式（透视全部结构线）",
                                tab.viewport.display_mode == DisplayMode::Wireframe,
                            )
                            .clicked()
                            {
                                tab.viewport.display_mode = DisplayMode::Wireframe;
                            }
                            if toolbar_icon_btn(
                                ui,
                                CadIcon::HiddenLine,
                                "投影消隐线框模式（被遮挡的背面线条不可见）",
                                tab.viewport.display_mode == DisplayMode::HiddenLine,
                            )
                            .clicked()
                            {
                                tab.viewport.display_mode = DisplayMode::HiddenLine;
                            }
                            if toolbar_icon_btn(
                                ui,
                                CadIcon::Xray,
                                "壳体半透明透视 (X)",
                                tab.viewport.display_mode == DisplayMode::XrayShell,
                            )
                            .clicked()
                            {
                                tab.viewport.display_mode =
                                    if tab.viewport.display_mode == DisplayMode::XrayShell {
                                        DisplayMode::ShadedWithEdges
                                    } else {
                                        DisplayMode::XrayShell
                                    };
                            }

                            ui.separator();

                            // 分组 3：操作与分析（剖切 / 爆炸抽芯 / 测量 / 三轴 / 标牌 / 重心 / 尺寸 / 批注）
                            ui.label(RichText::new("操作").size(10.0).color(theme::TEXT_MUTED));
                            // 剖视图图标按钮（弹窗控制 X/Y/Z 独立三向正反向剖切；实时滑块收归右下角「剖视图」停靠抽屉）
                            let tri_cnt = tab.viewport.tri_clip.enabled_count();
                            let clip_active =
                                tri_cnt > 0 || tab.viewport.clip_axis != pv_viewport::ClipAxis::Off;
                            let mut open_tri_clip = false;
                            let clip_resp = toolbar_icon_btn(
                                ui,
                                CadIcon::Clip,
                                "剖视图 (左键切换右侧剖视抽屉 / 右键弹出三向精调窗)",
                                clip_active,
                            );
                            if clip_resp.clicked() {
                                if tri_cnt == 0
                                    && tab.viewport.clip_axis != pv_viewport::ClipAxis::Off
                                {
                                    let plane = pv_viewport::AxisClipPlane {
                                        enabled: true,
                                        ratio: tab.viewport.clip_ratio.clamp(0.02, 0.98),
                                        invert: false,
                                    };
                                    match tab.viewport.clip_axis {
                                        pv_viewport::ClipAxis::X => tab.viewport.tri_clip.x = plane,
                                        pv_viewport::ClipAxis::Y => tab.viewport.tri_clip.y = plane,
                                        pv_viewport::ClipAxis::Z => tab.viewport.tri_clip.z = plane,
                                        pv_viewport::ClipAxis::Off => {}
                                    }
                                    tab.viewport.clip_axis = pv_viewport::ClipAxis::Off;
                                }
                                let dock_open_id = egui::Id::NULL.with("pv_docked_clip_open");
                                let dock_tab_id = egui::Id::NULL.with("pv_docked_bottom_tab");
                                let was_clip = ui.ctx().data_mut(|d| {
                                    let open = d.get_temp::<bool>(dock_open_id).unwrap_or(false);
                                    let tab_idx = d.get_temp::<u8>(dock_tab_id).unwrap_or(0);
                                    open && tab_idx == 1
                                });
                                app.ui.show_inspector_panel = true;
                                ui.ctx().data_mut(|d| {
                                    d.insert_temp(dock_open_id, !was_clip);
                                    d.insert_temp(dock_tab_id, 1_u8);
                                });
                            }
                            clip_resp.context_menu(|ui| {
                                if ui.button("三向剖视图精确设置...").clicked() {
                                    open_tri_clip = true;
                                    ui.close();
                                }
                            });
                            if open_tri_clip {
                                app.dialogs.active_dialog = Some(ActiveDialog::TriClip);
                            }

                            // 爆炸图 / 5 阶段组装动画 / 换热器抽芯：统一收归紧凑弹出菜单，保持工具条清爽纯图标感
                            let exp_active = tab.viewport.explode_factor > 0.01
                                || tab.viewport.bundle_pull_factor > 0.01
                                || tab.viewport.assembly_anim.mode
                                    != pv_viewport::AssemblyAnimMode::Off;
                            let exp_lbl = if tab.viewport.assembly_anim.playing {
                                format!("▶ {:.0}%", tab.viewport.assembly_anim.progress * 100.0)
                            } else if tab.viewport.explode_factor > 0.01 {
                                format!("爆炸 {:.0}%", tab.viewport.explode_factor * 100.0)
                            } else if tab.viewport.bundle_pull_factor > 0.01 {
                                format!("抽芯 {:.0}%", tab.viewport.bundle_pull_factor * 100.0)
                            } else {
                                "爆炸/抽芯".to_string()
                            };
                            ui.menu_button(
                                RichText::new(exp_lbl).size(theme::FONT_LABEL).color(
                                    if exp_active {
                                        theme::ACCENT_DARK
                                    } else {
                                        theme::TEXT_PRIMARY
                                    },
                                ),
                                |ui| {
                                    ui.set_min_width(245.0);
                                    ui.label(
                                        RichText::new("整机爆炸、管束抽芯与 5 阶段工序动画")
                                            .size(theme::FONT_BODY)
                                            .strong(),
                                    );
                                    if ui
                                        .add(
                                            egui::Slider::new(
                                                &mut tab.viewport.explode_factor,
                                                0.0..=1.0,
                                            )
                                            .text("手动爆炸"),
                                        )
                                        .changed()
                                    {
                                        tab.viewport.assembly_anim.mode =
                                            pv_viewport::AssemblyAnimMode::Off;
                                        tab.viewport.assembly_anim.playing = false;
                                    }
                                    ui.add(
                                        egui::Slider::new(
                                            &mut tab.viewport.bundle_pull_factor,
                                            0.0..=1.0,
                                        )
                                        .text("管束抽芯"),
                                    );
                                    ui.separator();
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("动画:").size(theme::FONT_LABEL));
                                        ui.selectable_value(
                                            &mut tab.viewport.assembly_anim.mode,
                                            pv_viewport::AssemblyAnimMode::StagedAssembly,
                                            "5阶段工序",
                                        );
                                        ui.selectable_value(
                                            &mut tab.viewport.assembly_anim.mode,
                                            pv_viewport::AssemblyAnimMode::UniformExplode,
                                            "整体平滑",
                                        );
                                    });
                                    if tab.viewport.assembly_anim.mode
                                        != pv_viewport::AssemblyAnimMode::Off
                                    {
                                        ui.label(
                                            RichText::new(format!(
                                                "当前工序：{}",
                                                tab.viewport.current_assembly_stage_label()
                                            ))
                                            .size(theme::FONT_LABEL)
                                            .strong()
                                            .color(theme::ACCENT_DARK),
                                        );
                                    }
                                    if ui
                                        .add(
                                            egui::Slider::new(
                                                &mut tab.viewport.assembly_anim.progress,
                                                0.0..=1.0,
                                            )
                                            .text("组装进度"),
                                        )
                                        .changed()
                                    {
                                        if tab.viewport.assembly_anim.mode
                                            == pv_viewport::AssemblyAnimMode::Off
                                        {
                                            tab.viewport.assembly_anim.mode =
                                                pv_viewport::AssemblyAnimMode::StagedAssembly;
                                        }
                                        tab.viewport.assembly_anim.playing = false;
                                    }
                                    ui.horizontal(|ui| {
                                        if ui.small_button("▶ 工序组装").clicked() {
                                            if tab.viewport.assembly_anim.mode
                                                == pv_viewport::AssemblyAnimMode::Off
                                            {
                                                tab.viewport.assembly_anim.mode =
                                                    pv_viewport::AssemblyAnimMode::StagedAssembly;
                                            }
                                            if tab.viewport.assembly_anim.progress >= 0.99 {
                                                tab.viewport.assembly_anim.progress = 0.0;
                                            }
                                            tab.viewport.assembly_anim.reverse = false;
                                            tab.viewport.assembly_anim.playing = true;
                                        }
                                        if ui.small_button("◀ 拆解回放").clicked() {
                                            if tab.viewport.assembly_anim.mode
                                                == pv_viewport::AssemblyAnimMode::Off
                                            {
                                                tab.viewport.assembly_anim.mode =
                                                    pv_viewport::AssemblyAnimMode::StagedAssembly;
                                            }
                                            if tab.viewport.assembly_anim.progress <= 0.01 {
                                                tab.viewport.assembly_anim.progress = 1.0;
                                            }
                                            tab.viewport.assembly_anim.reverse = true;
                                            tab.viewport.assembly_anim.playing = true;
                                        }
                                        let pause_lbl = if tab.viewport.assembly_anim.playing {
                                            "⏸ 暂停"
                                        } else {
                                            "▶ 继续"
                                        };
                                        if ui.small_button(pause_lbl).clicked() {
                                            if tab.viewport.assembly_anim.mode
                                                == pv_viewport::AssemblyAnimMode::Off
                                            {
                                                tab.viewport.assembly_anim.mode =
                                                    pv_viewport::AssemblyAnimMode::StagedAssembly;
                                                tab.viewport.assembly_anim.progress = 0.0;
                                            }
                                            tab.viewport.assembly_anim.playing =
                                                !tab.viewport.assembly_anim.playing;
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("倍速:").size(theme::FONT_LABEL));
                                        for spd in [0.5_f32, 1.0, 1.5, 2.0] {
                                            ui.selectable_value(
                                                &mut tab.viewport.assembly_anim.speed,
                                                spd,
                                                format!("{spd}×"),
                                            );
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.checkbox(
                                            &mut tab.viewport.assembly_anim.looping,
                                            "循环",
                                        );
                                        ui.checkbox(
                                            &mut tab.viewport.assembly_anim.orbit_camera,
                                            "镜头环绕",
                                        );
                                        if ui.small_button("全部复位").clicked() {
                                            tab.viewport.explode_factor = 0.0;
                                            tab.viewport.bundle_pull_factor = 0.0;
                                            tab.viewport.assembly_anim.mode =
                                                pv_viewport::AssemblyAnimMode::Off;
                                            tab.viewport.assembly_anim.playing = false;
                                            tab.viewport.assembly_anim.progress = 1.0;
                                        }
                                    });
                                },
                            );

                            ui.separator();

                            // 测量 / 三轴 / 管口位号(TEXT) / 重心(CG) / 外形尺寸 / 批注 / 全显 / 自动配色 / 设置
                            if toolbar_icon_btn(
                                ui,
                                CadIcon::Measure,
                                "两点表面精准测量（点击模型两处表面）",
                                tab.viewport.measure_mode,
                            )
                            .clicked()
                            {
                                tab.viewport.measure_mode = !tab.viewport.measure_mode;
                                tab.viewport.pending_measure_start = None;
                            }
                            if !tab.viewport.measurements.is_empty()
                                && ui.small_button("清测距").clicked()
                            {
                                tab.viewport.measurements.clear();
                                tab.viewport.pending_measure_start = None;
                            }
                            if toolbar_icon_btn(
                                ui,
                                CadIcon::OriginAxis,
                                "显示/隐藏 3D 空间三轴基准线与起始原点",
                                tab.viewport.show_world_axes,
                            )
                            .clicked()
                            {
                                tab.viewport.show_world_axes = !tab.viewport.show_world_axes;
                            }
                            let text_resp = toolbar_icon_btn(
                                ui,
                                CadIcon::NozzleText,
                                "管口位号标注显示开关 (左键开关 / 右键切换无框或胶囊样式)",
                                tab.viewport.show_nozzle_labels,
                            );
                            if text_resp.clicked() {
                                tab.viewport.show_nozzle_labels = !tab.viewport.show_nozzle_labels;
                            }
                            text_resp.context_menu(|ui| {
                                if ui
                                    .selectable_label(
                                        !tab.viewport.nozzle_label_pill,
                                        "无框黑字 (经典工程样式)",
                                    )
                                    .clicked()
                                {
                                    tab.viewport.nozzle_label_pill = false;
                                    ui.close();
                                }
                                if ui
                                    .selectable_label(
                                        tab.viewport.nozzle_label_pill,
                                        "淡黄圆角标牌 (看板高亮样式)",
                                    )
                                    .clicked()
                                {
                                    tab.viewport.nozzle_label_pill = true;
                                    ui.close();
                                }
                            });
                            if toolbar_icon_btn(
                                ui,
                                CadIcon::CenterMass,
                                "显示整机三维重心 (CG)",
                                tab.viewport.show_cg_marker,
                            )
                            .clicked()
                            {
                                tab.viewport.show_cg_marker = !tab.viewport.show_cg_marker;
                            }
                            if toolbar_icon_btn(
                                ui,
                                CadIcon::OverallDims,
                                "显示/隐藏整机包络外形三维工程尺寸标尺 (X/Y/Z mm)",
                                tab.viewport.show_overall_dims,
                            )
                            .clicked()
                            {
                                tab.viewport.show_overall_dims = !tab.viewport.show_overall_dims;
                            }
                            if toolbar_icon_btn(
                                ui,
                                CadIcon::ReviewNotes,
                                "在 3D 视口叠加显示/隐藏审图批注气泡",
                                tab.viewport.show_review_notes,
                            )
                            .clicked()
                            {
                                tab.viewport.show_review_notes = !tab.viewport.show_review_notes;
                            }
                            if toolbar_icon_btn(
                                ui,
                                CadIcon::Gasket,
                                "显示/隐藏法兰紧固件与密封垫片 (螺栓 / 螺母 / 垫片)",
                                tab.viewport.show_fasteners_gaskets,
                            )
                            .clicked()
                            {
                                tab.viewport.show_fasteners_gaskets =
                                    !tab.viewport.show_fasteners_gaskets;
                            }
                            if toolbar_icon_btn(ui, CadIcon::EyeAll, "显示全部隐藏构件", false)
                                .clicked()
                            {
                                app.dispatch_core_command(EngineCommand::ShowAllParts);
                            }
                            if toolbar_icon_btn(ui, CadIcon::AutoColor, "一键自动配色", false)
                                .clicked()
                            {
                                app.dispatch_core_command(EngineCommand::AutoAssignColors);
                            }
                            if toolbar_icon_btn(ui, CadIcon::Settings, "视口与显示设置", false)
                                .clicked()
                            {
                                app.trigger_registered_command(ui.ctx(), "view.config_bg");
                            }
                        }
                    });
                });
        });
    draw_row_bottom_line(ui, row5.response.rect, theme::BORDER_LIGHT);
}
