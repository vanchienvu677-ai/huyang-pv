//! 3D 视口快捷工具条（视图/显示模式/剖切/爆炸/测量/标牌/干涉）

use super::draw_row_bottom_line;
use crate::PvStudioApp;
use crate::dialogs::ActiveDialog;
use egui::{Frame, Margin, RichText, Ui};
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
            egui::ScrollArea::horizontal()
                .id_salt("viewport_toolbar_scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;

                        // 缩放适配 + 7 个 3D 立方体视角图标（对齐高惠手册 §3.5）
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
                            // 透视/正交
                            let ortho_lbl = if tab.viewport.camera.orthographic {
                                "正交"
                            } else {
                                "透视"
                            };
                            if ui
                                .selectable_label(
                                    tab.viewport.camera.orthographic,
                                    RichText::new(ortho_lbl).size(11.5),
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

                            // 剖视图图标按钮（弹窗控制 X/Y/Z 独立三向正反向剖切）
                            let tri_cnt = tab.viewport.tri_clip.enabled_count();
                            let clip_active =
                                tri_cnt > 0 || tab.viewport.clip_axis != pv_viewport::ClipAxis::Off;
                            let mut open_tri_clip = false;
                            if toolbar_icon_btn(
                                ui,
                                CadIcon::Clip,
                                "剖视图控制 (X/Y/Z 独立三向正反向剖切)",
                                clip_active,
                            )
                            .clicked()
                            {
                                // 若此前使用旧版单轴剖切，打开三向弹窗时平滑迁移过去保持状态一致
                                if tri_cnt == 0 && tab.viewport.clip_axis != pv_viewport::ClipAxis::Off {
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
                                open_tri_clip = true;
                            }
                            if tri_cnt > 0 {
                                ui.label(
                                    RichText::new(format!("×{tri_cnt}"))
                                        .size(10.5)
                                        .color(theme::ACCENT_DARK),
                                );
                            }
                            if open_tri_clip {
                                app.active_dialog = Some(ActiveDialog::TriClip);
                            }

                            // 对标 GHPV View：工具条内嵌快速剖切轴切换 + 进度滑块（免弹窗实时拖剖面）
                            let quick_clip_lbl = if tri_cnt > 0 {
                                format!("剖切:三向×{tri_cnt}")
                            } else {
                                match tab.viewport.clip_axis {
                                    pv_viewport::ClipAxis::Off => "剖切:关".to_string(),
                                    pv_viewport::ClipAxis::X => "剖切:X".to_string(),
                                    pv_viewport::ClipAxis::Y => "剖切:Y".to_string(),
                                    pv_viewport::ClipAxis::Z => "剖切:Z".to_string(),
                                }
                            };
                            egui::ComboBox::from_id_salt("ribbon_quick_clip_axis")
                                .selected_text(RichText::new(quick_clip_lbl).size(11.0))
                                .width(74.0)
                                .show_ui(ui, |ui| {
                                    if ui
                                        .selectable_label(
                                            tri_cnt == 0 && tab.viewport.clip_axis == pv_viewport::ClipAxis::Off,
                                            "关闭剖切",
                                        )
                                        .clicked()
                                    {
                                        tab.viewport.clip_axis = pv_viewport::ClipAxis::Off;
                                        tab.viewport.tri_clip.reset();
                                    }
                                    for (ax, lbl) in [
                                        (pv_viewport::ClipAxis::X, "X 轴剖切"),
                                        (pv_viewport::ClipAxis::Y, "Y 轴剖切"),
                                        (pv_viewport::ClipAxis::Z, "Z 轴剖切"),
                                    ] {
                                        if ui
                                            .selectable_label(
                                                tri_cnt == 0 && tab.viewport.clip_axis == ax,
                                                lbl,
                                            )
                                            .clicked()
                                        {
                                            tab.viewport.clip_axis = ax;
                                            tab.viewport.tri_clip.reset();
                                        }
                                    }
                                });
                            if tab.viewport.clip_axis != pv_viewport::ClipAxis::Off {
                                let prev_sw = ui.spacing().slider_width;
                                ui.spacing_mut().slider_width = 62.0;
                                ui.add(
                                    egui::Slider::new(&mut tab.viewport.clip_ratio, 0.02..=0.98)
                                        .show_value(false),
                                )
                                .on_hover_text("拖动实时调节剖切平面位置");
                                ui.spacing_mut().slider_width = prev_sw;
                            }

                            // 对标 GHPV View：内嵌爆炸图迷你滑块 + 动画下拉菜单
                            ui.label(RichText::new("爆炸").size(11.0).color(theme::TEXT_SECONDARY));
                            {
                                let prev_sw = ui.spacing().slider_width;
                                ui.spacing_mut().slider_width = 56.0;
                                if ui
                                    .add(
                                        egui::Slider::new(&mut tab.viewport.explode_factor, 0.0..=1.0)
                                            .show_value(false),
                                    )
                                    .on_hover_text("拖动实时展开整机爆炸图")
                                    .changed()
                                {
                                    tab.viewport.assembly_anim.mode = pv_viewport::AssemblyAnimMode::Off;
                                    tab.viewport.assembly_anim.playing = false;
                                }
                                ui.spacing_mut().slider_width = prev_sw;
                            }
                            let exp_lbl = if tab.viewport.assembly_anim.playing {
                                format!(
                                    "▶ 组装 {:.0}%",
                                    tab.viewport.assembly_anim.progress * 100.0
                                )
                            } else if tab.viewport.assembly_anim.mode
                                != pv_viewport::AssemblyAnimMode::Off
                            {
                                format!(
                                    "动画 {:.0}%",
                                    tab.viewport.assembly_anim.progress * 100.0
                                )
                            } else if tab.viewport.explode_factor > 0.01 {
                                format!("{:.0}%", tab.viewport.explode_factor * 100.0)
                            } else {
                                "动画".to_string()
                            };
                            ui.menu_button(RichText::new(exp_lbl).size(11.2), |ui| {
                                ui.set_min_width(245.0);
                                ui.label(
                                    RichText::new("整机爆炸与 5 阶段制造工序组装动画")
                                        .size(11.5)
                                        .strong(),
                                );
                                if ui
                                    .add(
                                        egui::Slider::new(&mut tab.viewport.explode_factor, 0.0..=1.0)
                                            .text("手动爆炸"),
                                    )
                                    .changed()
                                {
                                    tab.viewport.assembly_anim.mode = pv_viewport::AssemblyAnimMode::Off;
                                    tab.viewport.assembly_anim.playing = false;
                                }
                                ui.separator();
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("模式:").size(11.0));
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
                                if tab.viewport.assembly_anim.mode != pv_viewport::AssemblyAnimMode::Off {
                                    ui.label(
                                        RichText::new(format!(
                                            "当前工序：{}",
                                            tab.viewport.current_assembly_stage_label()
                                        ))
                                        .size(11.0)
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
                                    if tab.viewport.assembly_anim.mode == pv_viewport::AssemblyAnimMode::Off {
                                        tab.viewport.assembly_anim.mode =
                                            pv_viewport::AssemblyAnimMode::StagedAssembly;
                                    }
                                    tab.viewport.assembly_anim.playing = false;
                                }
                                ui.horizontal(|ui| {
                                    if ui.small_button("▶ 工序组装").clicked() {
                                        if tab.viewport.assembly_anim.mode == pv_viewport::AssemblyAnimMode::Off {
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
                                        if tab.viewport.assembly_anim.mode == pv_viewport::AssemblyAnimMode::Off {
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
                                        if tab.viewport.assembly_anim.mode == pv_viewport::AssemblyAnimMode::Off {
                                            tab.viewport.assembly_anim.mode =
                                                pv_viewport::AssemblyAnimMode::StagedAssembly;
                                            tab.viewport.assembly_anim.progress = 0.0;
                                        }
                                        tab.viewport.assembly_anim.playing =
                                            !tab.viewport.assembly_anim.playing;
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("倍速:").size(11.0));
                                    for spd in [0.5_f32, 1.0, 1.5, 2.0] {
                                        ui.selectable_value(
                                            &mut tab.viewport.assembly_anim.speed,
                                            spd,
                                            format!("{spd}×"),
                                        );
                                    }
                                });
                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut tab.viewport.assembly_anim.looping, "循环");
                                    ui.checkbox(&mut tab.viewport.assembly_anim.orbit_camera, "镜头环绕");
                                    if ui.small_button("归零复位").clicked() {
                                        tab.viewport.explode_factor = 0.0;
                                        tab.viewport.assembly_anim.mode =
                                            pv_viewport::AssemblyAnimMode::Off;
                                        tab.viewport.assembly_anim.playing = false;
                                        tab.viewport.assembly_anim.progress = 1.0;
                                    }
                                });
                            });

                            let pull_lbl = if tab.viewport.bundle_pull_factor > 0.01 {
                                format!("抽芯 {:.0}%", tab.viewport.bundle_pull_factor * 100.0)
                            } else {
                                "抽芯".to_string()
                            };
                            ui.menu_button(RichText::new(pull_lbl).size(11.5), |ui| {
                                ui.label(
                                    RichText::new("换热器管束/折流板独立抽芯")
                                        .size(11.5)
                                        .strong(),
                                );
                                ui.add(
                                    egui::Slider::new(
                                        &mut tab.viewport.bundle_pull_factor,
                                        0.0..=1.0,
                                    )
                                    .text("抽出度"),
                                );
                                if ui.small_button("推回复位").clicked() {
                                    tab.viewport.bundle_pull_factor = 0.0;
                                }
                            });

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
                            if toolbar_icon_btn(ui, CadIcon::EyeAll, "显示全部隐藏构件", false)
                                .clicked()
                            {
                                app.engine.dispatch(EngineCommand::ShowAllParts);
                            }
                            if toolbar_icon_btn(ui, CadIcon::AutoColor, "一键自动配色", false)
                                .clicked()
                            {
                                app.engine.dispatch(EngineCommand::AutoAssignColors);
                            }
                            if toolbar_icon_btn(
                                ui,
                                CadIcon::Settings,
                                "视口背景颜色设置 (Dlg_Config)",
                                false,
                            )
                            .clicked()
                            {
                                app.trigger_registered_command("view.config_bg");
                            }
                        }
                    });
                });
        });
    draw_row_bottom_line(ui, row5.response.rect, theme::BORDER_LIGHT);
}

