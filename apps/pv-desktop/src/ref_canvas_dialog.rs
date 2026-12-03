//! 3D 视口可校准参考底图与两点比例校准悬浮控制窗（非模态，不阻塞视口选点）

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Grid, Margin, RichText, Stroke};
use pv_ui_kit::theme;
use pv_viewport::ref_canvas::{CanvasPlane, load_reference_canvas_from_image};
use std::path::Path;

/// 3D 参考底图窗口状态
#[derive(Debug, Default)]
pub struct RefCanvasDialogState {
    pub open: bool,
    pub path_draft: String,
    pub error: Option<String>,
}

/// 渲染非模态悬浮「3D 参考底图与两点校准」控制窗
pub fn show_ref_canvas_window(app: &mut PvStudioApp, ctx: &egui::Context) {
    if !app.dialogs.ref_canvas.open {
        return;
    }

    let mut open = app.dialogs.ref_canvas.open;
    egui::Window::new("3D 参考底图与两点比例校准")
        .id(egui::Id::NULL.with("pv_win_ref_canvas"))
        .open(&mut open)
        .default_width(360.0)
        .resizable(true)
        .collapsible(false)
        .show(ctx, |ui| {
            ui.label(
                RichText::new("把总装/厂房底图贴入 3D 基准平面并按两点真实距离自动缩放对齐。")
                    .size(10.0)
                    .color(theme::TEXT_MUTED),
            );
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.dialogs.ref_canvas.path_draft)
                        .hint_text("输入 PNG / JPG 图片路径...")
                        .desired_width(235.0),
                );
                if ui.small_button("载入底图").clicked() {
                    let path = app.dialogs.ref_canvas.path_draft.trim().trim_matches('"');
                    match load_reference_canvas_from_image(Path::new(path)) {
                        Ok(canvas) => {
                            if let Some(tab) = app.engine.current_mut() {
                                tab.viewport.reference_canvas = Some(canvas);
                                app.dialogs.ref_canvas.error = None;
                                app.engine.status_message =
                                    "已载入 3D 参考底图，可在视口缩放并两点校准".to_string();
                            }
                        }
                        Err(e) => {
                            app.dialogs.ref_canvas.error = Some(e);
                        }
                    }
                }
            });
            if let Some(err) = &app.dialogs.ref_canvas.error {
                ui.label(
                    RichText::new(err)
                        .size(10.0)
                        .color(Color32::from_rgb(186, 54, 48)),
                );
            }

            let Some(tab) = app.engine.current_mut() else {
                ui.label("暂无激活工程标签页");
                return;
            };
            let Some(canvas) = tab.viewport.reference_canvas.as_mut() else {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "尚未加载参考底图，填入 PNG/JPG 路径并点击「载入底图」即可启用。",
                    )
                    .size(10.2)
                    .color(theme::TEXT_SECONDARY),
                );
                return;
            };

            ui.add_space(4.0);
            ui.separator();
            ui.checkbox(&mut canvas.active, "在 3D 视口中显示当前参考底图");
            Grid::new("pv_ref_canvas_grid")
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label("铺放平面:");
                    egui::ComboBox::from_id_salt("pv_ref_canvas_plane")
                        .selected_text(canvas.plane.label())
                        .width(195.0)
                        .show_ui(ui, |ui| {
                            for pl in CanvasPlane::ALL {
                                ui.selectable_value(&mut canvas.plane, pl, pl.label());
                            }
                        });
                    ui.end_row();

                    ui.label("中心 (mm):");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut canvas.origin_mm[0])
                                .speed(25.0)
                                .prefix("X "),
                        );
                        ui.add(
                            egui::DragValue::new(&mut canvas.origin_mm[1])
                                .speed(25.0)
                                .prefix("Y "),
                        );
                        ui.add(
                            egui::DragValue::new(&mut canvas.origin_mm[2])
                                .speed(25.0)
                                .prefix("Z "),
                        );
                    });
                    ui.end_row();

                    ui.label("宽 × 高 (mm):");
                    ui.horizontal(|ui| {
                        ui.add(
                            egui::DragValue::new(&mut canvas.width_mm)
                                .range(100.0..=200_000.0)
                                .speed(50.0),
                        );
                        ui.label("×");
                        ui.add(
                            egui::DragValue::new(&mut canvas.height_mm)
                                .range(100.0..=200_000.0)
                                .speed(50.0),
                        );
                    });
                    ui.end_row();

                    ui.label("不透明度:");
                    ui.add(egui::Slider::new(&mut canvas.alpha, 20..=230));
                    ui.end_row();
                });

            ui.add_space(5.0);
            let mut clear_canvas = false;
            Frame::new()
                .fill(theme::SURFACE_SUBHEADER)
                .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(7, 5))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(RichText::new("两点实测比例校准").strong().size(10.5));
                    ui.horizontal(|ui| {
                        ui.label("基准真实距离:");
                        ui.add(
                            egui::DragValue::new(&mut canvas.known_distance_mm)
                                .range(10.0..=100_000.0)
                                .speed(20.0)
                                .suffix(" mm"),
                        );
                    });
                    ui.add_space(3.0);
                    ui.horizontal(|ui| {
                        let btn_txt = if canvas.calibrate_mode {
                            "正在视口拾取 P1/P2 (点击取消)"
                        } else {
                            "在 3D 视口点选 P1 与 P2 校准"
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(btn_txt).color(Color32::WHITE))
                                    .fill(if canvas.calibrate_mode {
                                        Color32::from_rgb(186, 102, 24)
                                    } else {
                                        theme::ACCENT_BLUE
                                    }),
                            )
                            .clicked()
                        {
                            canvas.calibrate_mode = !canvas.calibrate_mode;
                            canvas.calibrate_p0 = None;
                            canvas.calibrate_p1 = None;
                        }
                        if ui.small_button("清除底图").clicked() {
                            clear_canvas = true;
                        }
                    });
                });
            if clear_canvas {
                tab.viewport.reference_canvas = None;
            }
        });

    app.dialogs.ref_canvas.open = open;
}
