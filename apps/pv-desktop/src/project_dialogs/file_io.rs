//! 工程交付包 / DXF / STEP 导出配置、本地项目文件 IO 与原生目录/底模扫描

use super::{ProjectDialog, ProjectDialogFrameState, clamp_dialog_size};
use crate::PvStudioApp;
use egui::{Color32, Context, CornerRadius, Frame, Grid, Margin, RichText, ScrollArea, Stroke};
use pv_engine::{DxfTextEncoding, EngineCommand, PaperSize, StepExportMode, StepUpAxis};
use pv_ui_kit::theme;
use std::sync::Arc;

/// 导出中心多格式卡片元数据
struct ExportFormatCard<'a> {
    ext_badge: &'a str,
    badge_color: Color32,
    title: &'a str,
    recommended: bool,
    description: &'a str,
    compatible_hint: &'a str,
}

/// 渲染导出中心单张多格式卡片（左侧后缀徽章 + 中间标题/说明/适用软件 + 右侧一键导出按钮）
fn render_export_format_card(
    ui: &mut egui::Ui,
    card: &ExportFormatCard<'_>,
    actions: impl FnOnce(&mut egui::Ui),
) {
    Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                Frame::new()
                    .fill(card.badge_color)
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(7, 3))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(card.ext_badge)
                                .size(11.0)
                                .strong()
                                .color(Color32::WHITE),
                        );
                    });
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(card.title)
                                .size(12.2)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        if card.recommended {
                            Frame::new()
                                .fill(Color32::from_rgb(220, 252, 231))
                                .corner_radius(CornerRadius::same(4))
                                .inner_margin(Margin::symmetric(5, 1))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new("推荐")
                                            .size(9.8)
                                            .strong()
                                            .color(Color32::from_rgb(21, 128, 61)),
                                    );
                                });
                        }
                    });
                    ui.label(
                        RichText::new(card.description)
                            .size(10.8)
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new(card.compatible_hint)
                            .size(10.0)
                            .color(theme::TEXT_MUTED),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions);
            });
        });
    ui.add_space(5.0);
}

pub(super) fn try_show_export_and_file_io(
    dlg: &mut ProjectDialog,
    app: &mut PvStudioApp,
    ctx: &Context,
    frame: &mut ProjectDialogFrameState,
) -> bool {
    let clamp_sz = |w: f32, h: f32| clamp_dialog_size(ctx, w, h);
    let keep_open = &mut frame.keep_open;
    let close_clicked = &mut frame.close_clicked;
    let cmds = &mut frame.cmds;
    let toast_msg = &mut frame.toast_msg;
    let rescan_local_files = &mut frame.rescan_local_files;

    match dlg {
        ProjectDialog::ExportConfig {
            bundle_dir,
            high_hazard_medium,
            dxf_path,
            dxf_opts,
            step_path,
            step_opts,
        } => {
            // 提前提取模型摘要信息，避免闭包内与 app.export_file_path 借用冲突
            let (eq_tag, eq_name, part_count, tri_count, dry_wt_kg, env_label) = app
                .engine
                .current()
                .map(|t| {
                    let aabb = t.scene.total_aabb;
                    let env = if aabb.is_valid() {
                        format!(
                            "{:.0}×{:.0}×{:.0} mm",
                            (aabb.max[0] - aabb.min[0]).max(0.0),
                            (aabb.max[1] - aabb.min[1]).max(0.0),
                            (aabb.max[2] - aabb.min[2]).max(0.0),
                        )
                    } else {
                        "—".to_string()
                    };
                    (
                        t.doc.meta.equipment_tag.clone(),
                        t.doc.meta.equipment_name.clone(),
                        t.scene.parts.len(),
                        t.scene.summary.triangle_count,
                        t.scene.summary.dry_weight_kg,
                        env,
                    )
                })
                .unwrap_or_else(|| {
                    (
                        "vessel".to_string(),
                        "未命名设备".to_string(),
                        0,
                        0,
                        0.0,
                        "—".to_string(),
                    )
                });

            let tab_id = egui::Id::NULL.with("pv_export_center_tab");
            let mut active_tab = ctx.data_mut(|d| d.get_temp::<u8>(tab_id).unwrap_or(0));

            egui::Window::new("工程模型与全套交付导出中心")
                .open(keep_open)
                .resizable(true)
                .default_size(clamp_sz(780.0, 610.0))
                .show(ctx, |ui| {
                    // 顶部当前模型摘要条（位号 / 名称 / 构件数 / 三角面 / 包络尺寸 / 净重）
                    Frame::new()
                        .fill(Color32::from_rgb(248, 250, 252))
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(6))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!("{eq_tag}  {eq_name}"))
                                        .size(12.5)
                                        .strong()
                                        .color(theme::ACCENT_DARK),
                                );
                                ui.separator();
                                ui.label(
                                    RichText::new(format!("构件 {part_count} 项"))
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.label(
                                    RichText::new(format!("· 三角面 {tri_count}"))
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.label(
                                    RichText::new(format!("· 包络 {env_label}"))
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.label(
                                    RichText::new(format!("· 金属净重 {dry_wt_kg:.1} kg"))
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                            });
                        });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut active_tab, 0, "快捷导出中心（多格式卡片）");
                        ui.selectable_value(&mut active_tab, 1, "高级出图与 STEP 参数配置");
                    });
                    ui.separator();

                    if active_tab == 0 {
                        ScrollArea::vertical()
                            .id_salt("export_center_cards_scroll")
                            .max_height(490.0)
                            .show(ui, |ui| {
                                // 置顶主推卡片：一键全套工程与商务交付包（8 合 1）
                                Frame::new()
                                    .fill(Color32::from_rgb(238, 245, 254))
                                    .stroke(Stroke::new(1.0, theme::ACCENT_BLUE))
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin::same(10))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            Frame::new()
                                                .fill(theme::ACCENT_BLUE)
                                                .corner_radius(CornerRadius::same(4))
                                                .inner_margin(Margin::symmetric(6, 2))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new("8合1")
                                                            .size(10.5)
                                                            .strong()
                                                            .color(Color32::WHITE),
                                                    );
                                                });
                                            ui.label(
                                                RichText::new("全套工程与商务交付包（含离线目录索引 index.html）")
                                                    .size(12.5)
                                                    .strong()
                                                    .color(theme::ACCENT_DARK),
                                            );
                                            Frame::new()
                                                .fill(Color32::from_rgb(219, 234, 254))
                                                .corner_radius(CornerRadius::same(4))
                                                .inner_margin(Margin::symmetric(5, 1))
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new("推荐")
                                                            .size(10.0)
                                                            .strong()
                                                            .color(Color32::from_rgb(29, 78, 216)),
                                                    );
                                                });
                                        });
                                        ui.add_space(2.0);
                                        ui.label(
                                            RichText::new("同步输出：2D DXF 施工图、STEP 三维装配、GB/T 150 强度计算书、14 列报价单、BOM 明细表、CAPP 工艺卡、离线 3D 看图包与 .pvdoc 源文档。")
                                                .size(11.0)
                                                .color(theme::TEXT_SECONDARY),
                                        );
                                        ui.add_space(4.0);
                                        ui.checkbox(
                                            high_hazard_medium,
                                            "第一组高危介质（剧毒/高度危害/易爆，已按当前介质自动推断，可人工覆写）",
                                        );
                                        ui.horizontal(|ui| {
                                            ui.label("交付目录:");
                                            ui.add(egui::TextEdit::singleline(bundle_dir).desired_width(420.0));
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new("一键导出全套交付包").color(Color32::WHITE),
                                                        )
                                                        .fill(theme::ACCENT_BLUE),
                                                    )
                                                    .clicked()
                                                {
                                                    let dir = bundle_dir.trim();
                                                    if dir.is_empty() {
                                                        *toast_msg = Some("请先输入有效的交付包输出目录。".to_string());
                                                    } else {
                                                        cmds.push(EngineCommand::ExportDeliveryBundle {
                                                            output_dir: dir.to_string(),
                                                            dxf_opts: dxf_opts.clone(),
                                                            step_opts: step_opts.clone(),
                                                            high_hazard_medium: *high_hazard_medium,
                                                            check_full_vacuum: false,
                                                        });
                                                    }
                                                }
                                            });
                                        });
                                    });

                                ui.add_space(6.0);

                                // 卡片 1：STEP AP214 (.stp)
                                render_export_format_card(
                                    ui,
                                    &ExportFormatCard {
                                        ext_badge: ".stp",
                                        badge_color: Color32::from_rgb(29, 78, 216),
                                        title: "ISO 10303-21 STEP AP214 三维装配模型",
                                        recommended: true,
                                        description: "保留完整装配树、图层颜色与解析回转体 B-Rep；可在「高级参数」切换 Z/Y 向上与构件过滤。",
                                        compatible_hint: "适用：SolidWorks · Inventor · UG/NX · AutoCAD · PDMS",
                                    },
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new("导出 STEP").color(Color32::WHITE))
                                                    .fill(theme::ACCENT_BLUE),
                                            )
                                            .clicked()
                                        {
                                            let p = step_path.trim();
                                            if p.is_empty() {
                                                *toast_msg = Some("请先在高级参数中输入有效的 STEP 输出路径。".to_string());
                                            } else {
                                                cmds.push(EngineCommand::ExportStep {
                                                    path: p.to_string(),
                                                    options: step_opts.clone(),
                                                });
                                            }
                                        }
                                        if ui
                                            .button("精简提资版")
                                            .on_hover_text("使用配管提资精简模式 (<2MB) 快速导出轻量 STEP")
                                            .clicked()
                                        {
                                            let mut slim = step_opts.clone();
                                            slim.mode = StepExportMode::PipingSimplified;
                                            let path = app.export_file_path(&format!("{eq_tag}_配管提资精简.stp"));
                                            cmds.push(EngineCommand::ExportStep { path, options: slim });
                                        }
                                    },
                                );

                                // 卡片 2：AutoCAD R12 2D DXF (.dxf)
                                render_export_format_card(
                                    ui,
                                    &ExportFormatCard {
                                        ext_badge: ".dxf",
                                        badge_color: Color32::from_rgb(15, 118, 110),
                                        title: "AutoCAD R12 (AC1009) 2D 工程施工图",
                                        recommended: true,
                                        description: "GB/T 14689 标准图框，含三视图、管口方位图、技术特性表、BOM 明细及可选展开排板图。",
                                        compatible_hint: "适用：AutoCAD · 中望 CAD · 浩辰 CAD",
                                    },
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new("导出施工图").color(Color32::WHITE))
                                                    .fill(theme::ACCENT_BLUE),
                                            )
                                            .clicked()
                                        {
                                            let p = dxf_path.trim();
                                            if p.is_empty() {
                                                *toast_msg = Some("请先在高级参数中输入有效的 DXF 输出路径。".to_string());
                                            } else {
                                                cmds.push(EngineCommand::ExportDxf {
                                                    path: p.to_string(),
                                                    options: dxf_opts.clone(),
                                                });
                                            }
                                        }
                                        if ui.button("焊缝展开图").clicked() {
                                            let path = app.export_file_path(&format!("{eq_tag}_环纵焊缝展开图.dxf"));
                                            cmds.push(EngineCommand::ExportFabricationDxf {
                                                path,
                                                options: pv_engine::FabricationDxfOptions {
                                                    paper_size: dxf_opts.paper_size,
                                                    forced_scale: dxf_opts.forced_scale,
                                                    encoding: dxf_opts.encoding,
                                                    ..pv_engine::FabricationDxfOptions::default()
                                                },
                                            });
                                        }
                                    },
                                );

                                // 卡片 3：高惠兼容包 (.ghpv)
                                render_export_format_card(
                                    ui,
                                    &ExportFormatCard {
                                        ext_badge: ".ghpv",
                                        badge_color: Color32::from_rgb(124, 58, 237),
                                        title: "第三方兼容工程模型包 (.ghpv)",
                                        recommended: false,
                                        description: "标准 ZIP 归档结构，包含整机技术特性表、装配点、主构件与附属件全量参数，支持跨软件互导。",
                                        compatible_hint: "适用：高惠 PV · 湖阳压力容器桌面端",
                                    },
                                    |ui| {
                                        if ui.button("导出 .ghpv").clicked() {
                                            let p = step_path.trim();
                                            let out_path = if p.is_empty() {
                                                app.export_file_path(&format!("{eq_tag}.ghpv"))
                                            } else {
                                                derive_ghpv_path(p)
                                            };
                                            cmds.push(EngineCommand::ExportGhpv { path: out_path });
                                        }
                                    },
                                );

                                // 卡片 4：离线 3D HTML 交互交付包 (.html)
                                render_export_format_card(
                                    ui,
                                    &ExportFormatCard {
                                        ext_badge: ".html",
                                        badge_color: Color32::from_rgb(217, 119, 6),
                                        title: "离线 3D 交互看图与商务交付页",
                                        recommended: false,
                                        description: "单文件零插件离线浏览，附带设备参数、BOM 汇总与交互 3D 旋转剖切，方便客户评审。",
                                        compatible_hint: "适用：Chrome · Edge · Safari（免安装 CAD 软件）",
                                    },
                                    |ui| {
                                        if ui.button("导出 HTML").clicked() {
                                            let path = app.export_file_path(&format!("{eq_tag}_离线3D看图.html"));
                                            cmds.push(EngineCommand::ExportHtmlDelivery {
                                                path,
                                                options: pv_engine::HtmlDeliveryOptions::default(),
                                            });
                                        }
                                    },
                                );

                                // 卡片 5：有限元壳单元网格 (.inp)
                                render_export_format_card(
                                    ui,
                                    &ExportFormatCard {
                                        ext_badge: ".inp",
                                        badge_color: Color32::from_rgb(190, 24, 93),
                                        title: "有限元分析壳单元网格 (CalculiX / Abaqus)",
                                        recommended: false,
                                        description: "自动导出承压壳体中面节点、壳单元、支座边界约束与设计内压载荷，直接进入应力分析。",
                                        compatible_hint: "适用：CalculiX · Abaqus · ANSYS 导入",
                                    },
                                    |ui| {
                                        if ui.button("导出 .inp").clicked() {
                                            let path = app.export_file_path(&format!("{eq_tag}_fea.inp"));
                                            cmds.push(EngineCommand::ExportFeaInp {
                                                path,
                                                options: pv_engine::FeaExportOptions::default(),
                                            });
                                        }
                                    },
                                );

                                // 卡片 6：PDMS / E3D 配管接口宏 (.mac)
                                render_export_format_card(
                                    ui,
                                    &ExportFormatCard {
                                        ext_badge: ".mac",
                                        badge_color: Color32::from_rgb(71, 85, 105),
                                        title: "PDMS / E3D 化工厂区三维配管接口宏",
                                        recommended: false,
                                        description: "输出设备基本体几何与全部管口世界坐标/法兰连接点 (P-Point)，用于工厂总图布置与管道碰撞检查。",
                                        compatible_hint: "适用：AVEVA PDMS · AVEVA E3D",
                                    },
                                    |ui| {
                                        if ui.button("导出 .mac").clicked() {
                                            let path = app.export_file_path(&format!("{eq_tag}_pdms.mac"));
                                            cmds.push(EngineCommand::ExportPdmsMacro {
                                                path,
                                                options: pv_engine::PdmsExportOptions::default(),
                                            });
                                        }
                                    },
                                );
                            });
                    } else {
                        ScrollArea::vertical()
                            .id_salt("export_center_advanced_scroll")
                            .max_height(490.0)
                            .show(ui, |ui| {
                                // 一、2D DXF 配置
                                Frame::new()
                                    .fill(theme::SURFACE_TOP)
                                    .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                                    .corner_radius(CornerRadius::same(4))
                                    .inner_margin(Margin::same(10))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new("一、AutoCAD R12 (AC1009) 2D DXF 施工图导出（GB/T 14689-2008）")
                                                .size(12.5)
                                                .strong()
                                                .color(theme::ACCENT_DARK),
                                        );
                                        ui.add_space(4.0);
                                        Grid::new("dxf_cfg_grid")
                                            .num_columns(2)
                                            .spacing([10.0, 5.0])
                                            .show(ui, |ui| {
                                                ui.label("输出文件路径:");
                                                ui.add(egui::TextEdit::singleline(dxf_path).desired_width(440.0));
                                                ui.end_row();

                                                ui.label("标准图幅:");
                                                ui.horizontal(|ui| {
                                                    ui.selectable_value(&mut dxf_opts.paper_size, None, "自动匹配");
                                                    ui.selectable_value(&mut dxf_opts.paper_size, Some(PaperSize::A0), "A0");
                                                    ui.selectable_value(&mut dxf_opts.paper_size, Some(PaperSize::A1), "A1");
                                                    ui.selectable_value(&mut dxf_opts.paper_size, Some(PaperSize::A2), "A2");
                                                    ui.selectable_value(&mut dxf_opts.paper_size, Some(PaperSize::A3), "A3");
                                                });
                                                ui.end_row();

                                                ui.label("出图比例:");
                                                ui.horizontal(|ui| {
                                                    ui.selectable_value(&mut dxf_opts.forced_scale, None, "自动匹配");
                                                    for s in [10.0, 20.0, 25.0, 50.0] {
                                                        ui.selectable_value(&mut dxf_opts.forced_scale, Some(s), format!("1:{s:.0}"));
                                                    }
                                                });
                                                ui.end_row();

                                                ui.label("字符编码:");
                                                ui.horizontal(|ui| {
                                                    ui.radio_value(&mut dxf_opts.encoding, DxfTextEncoding::Utf8, "UTF-8 中文工程字符");
                                                    ui.radio_value(
                                                        &mut dxf_opts.encoding,
                                                        DxfTextEncoding::AutoCadUnicode,
                                                        "AutoCAD/中望/浩辰 无乱码 (\\U+XXXX)",
                                                    );
                                                    ui.radio_value(&mut dxf_opts.encoding, DxfTextEncoding::AsciiSafe, "纯 ASCII 安全回退");
                                                });
                                                ui.end_row();

                                                ui.label("图纸语言:");
                                                ui.horizontal(|ui| {
                                                    for lang in pv_engine::DrawingLanguage::ALL {
                                                        ui.selectable_value(&mut dxf_opts.language, lang, lang.label());
                                                    }
                                                });
                                                ui.end_row();
                                            });
                                        ui.horizontal_wrapped(|ui| {
                                            ui.checkbox(&mut dxf_opts.include_nozzle_orientation_view, "输出管口方位图");
                                            ui.checkbox(&mut dxf_opts.include_unfold_sheet, "附加筒节展开排板与封头下料圆");
                                            ui.checkbox(&mut dxf_opts.separate_nozzle_bom, "主体/管口明细表分离");
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui
                                                    .add(egui::Button::new(RichText::new("导出 2D DXF 施工图").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                                    .clicked()
                                                {
                                                    let p = dxf_path.trim();
                                                    if p.is_empty() {
                                                        *toast_msg = Some("请先输入有效的 DXF 输出文件路径。".to_string());
                                                    } else {
                                                        cmds.push(EngineCommand::ExportDxf {
                                                            path: p.to_string(),
                                                            options: dxf_opts.clone(),
                                                        });
                                                    }
                                                }
                                                if ui.button("导出环纵焊缝展开图 DXF").clicked() {
                                                    let path = app.export_file_path(&format!("{eq_tag}_环纵焊缝展开图.dxf"));
                                                    cmds.push(EngineCommand::ExportFabricationDxf {
                                                        path,
                                                        options: pv_engine::FabricationDxfOptions {
                                                            paper_size: dxf_opts.paper_size,
                                                            forced_scale: dxf_opts.forced_scale,
                                                            encoding: dxf_opts.encoding,
                                                            ..pv_engine::FabricationDxfOptions::default()
                                                        },
                                                    });
                                                }
                                            });
                                        });
                                    });

                                ui.add_space(8.0);

                                // 二、STEP AP214 配置
                                Frame::new()
                                    .fill(theme::SURFACE_TOP)
                                    .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                                    .corner_radius(CornerRadius::same(4))
                                    .inner_margin(Margin::same(10))
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new("二、ISO 10303-21 STEP AP214 三维装配模型导出")
                                                .size(12.5)
                                                .strong()
                                                .color(theme::ACCENT_DARK),
                                        );
                                        ui.add_space(4.0);
                                        Grid::new("step_cfg_grid")
                                            .num_columns(2)
                                            .spacing([10.0, 5.0])
                                            .show(ui, |ui| {
                                                ui.label("输出文件路径:");
                                                ui.add(egui::TextEdit::singleline(step_path).desired_width(440.0));
                                                ui.end_row();

                                                ui.label("万管导出策略:");
                                                ui.horizontal(|ui| {
                                                    ui.radio_value(&mut step_opts.mode, StepExportMode::AssemblyInstanced, "装配引用复用（推荐）");
                                                    ui.radio_value(&mut step_opts.mode, StepExportMode::PipingSimplified, "配管提资精简 (<2MB)");
                                                    ui.radio_value(&mut step_opts.mode, StepExportMode::FullExpanded, "全量展开");
                                                });
                                                ui.end_row();

                                                ui.label("向上坐标轴:");
                                                ui.horizontal(|ui| {
                                                    ui.radio_value(&mut step_opts.up_axis, StepUpAxis::ZUp, "Z 轴向上 (PDMS/AutoCAD)");
                                                    ui.radio_value(&mut step_opts.up_axis, StepUpAxis::YUp, "Y 轴向上 (SolidWorks/Inventor)");
                                                });
                                                ui.end_row();

                                                ui.label("构件过滤选项:");
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.checkbox(&mut step_opts.main_components_only, "仅导出主体壳体");
                                                    ui.checkbox(&mut step_opts.hide_bolts_gaskets, "省略垫片细节");
                                                    ui.checkbox(&mut step_opts.hide_internals, "省略内部件(管束/塔盘/搅拌)");
                                                });
                                                ui.end_row();
                                            });
                                        ui.horizontal(|ui| {
                                            ui.checkbox(&mut step_opts.prefer_analytic_brep, "优先解析回转体精确 B-Rep");
                                            ui.checkbox(&mut step_opts.use_workshop_colors, "导出车间报工配色");
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if ui
                                                    .add(egui::Button::new(RichText::new("导出 STEP AP214 模型").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                                    .clicked()
                                                {
                                                    let p = step_path.trim();
                                                    if p.is_empty() {
                                                        *toast_msg = Some("请先输入有效的 STEP 输出文件路径。".to_string());
                                                    } else {
                                                        cmds.push(EngineCommand::ExportStep {
                                                            path: p.to_string(),
                                                            options: step_opts.clone(),
                                                        });
                                                    }
                                                }
                                            });
                                        });
                                    });
                            });
                    }
                });

            ctx.data_mut(|d| d.insert_temp(tab_id, active_tab));
        }
        ProjectDialog::ProjectFileIo {
            save_path,
            load_path,
            scanned_files,
            folder_path,
            folder_scanned_files,
            folder_ref_meshes,
            ref_mesh_scale,
            picker,
        } => {
            if let Some((target, picked)) = picker.poll() {
                match (target, picked) {
                    (NativePickTarget::ModelFile, Some(chosen)) => {
                        *load_path = chosen.clone();
                        if open_or_route_local_file(app, &chosen) {
                            *close_clicked = true;
                        }
                    }
                    (NativePickTarget::ModelFile, None) => {
                        *toast_msg = Some("已取消文件选择。".to_string());
                    }
                    (NativePickTarget::Folder, Some(chosen)) => {
                        *folder_path = chosen;
                        let p = std::path::Path::new(folder_path.trim());
                        if p.is_dir() {
                            *folder_scanned_files = scan_model_files_in_dir(p, 6);
                            *folder_ref_meshes = scan_reference_mesh_files_in_dir(p, 6);
                            *toast_msg = Some(format!(
                                "已扫描目录：{} 个参数化模型（.pvdoc/.ghpv），{} 个参考底模（.stl/.obj）",
                                folder_scanned_files.len(),
                                folder_ref_meshes.len()
                            ));
                        }
                    }
                    (NativePickTarget::Folder, None) => {
                        *toast_msg = Some("已取消文件夹选择。".to_string());
                    }
                    (NativePickTarget::AiConditionFile, _) => {}
                }
            }
            let picker_busy = picker.is_busy();
            if picker_busy {
                ctx.request_repaint_after(std::time::Duration::from_millis(120));
            }
            egui::Window::new("本地项目文件管理、文件夹浏览与参考底模导入 (.pvdoc / .ghpv / .stl / .obj)")
                .open(keep_open)
                .resizable(true)
                .default_size(clamp_sz(720.0, 620.0))
                .show(ctx, |ui| {
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("一、保存 / 导出当前激活设备文档 (.pvdoc / .ghpv)")
                                    .size(12.5)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.horizontal(|ui| {
                                ui.label("保存路径:");
                                ui.add(egui::TextEdit::singleline(save_path).desired_width(340.0));
                                if ui
                                    .add(egui::Button::new(RichText::new("保存文档").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                    .clicked()
                                {
                                    let p = save_path.trim();
                                    if p.is_empty() {
                                        *toast_msg = Some("请先输入有效的文档保存路径。".to_string());
                                    } else {
                                        cmds.push(EngineCommand::SaveDocument {
                                            path: p.to_string(),
                                        });
                                        *rescan_local_files = true;
                                    }
                                }
                                if ui.button("导出 .ghpv").clicked() {
                                    let p = save_path.trim();
                                    if p.is_empty() {
                                        *toast_msg = Some("请先输入有效的 .ghpv 导出路径。".to_string());
                                    } else {
                                        cmds.push(EngineCommand::ExportGhpv {
                                            path: derive_ghpv_path(p),
                                        });
                                        *rescan_local_files = true;
                                    }
                                }
                            });
                        });

                    ui.add_space(6.0);

                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("二、打开单个项目文件 (.pvdoc / .ghpv)")
                                        .size(12.5)
                                        .strong()
                                        .color(theme::ACCENT_DARK),
                                );
                                if ui.small_button("刷新默认目录").clicked() {
                                    *scanned_files = scan_local_pvdoc_files();
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label("文件路径:");
                                ui.add(egui::TextEdit::singleline(load_path).desired_width(340.0));
                                let pick_lbl = if picker_busy { "选择中…" } else { "浏览文件…" };
                                if ui.add_enabled(!picker_busy, egui::Button::new(pick_lbl)).clicked() {
                                    picker.start(NativePickTarget::ModelFile, ctx.clone());
                                }
                                if ui.button("直接打开").clicked() && !load_path.trim().is_empty() {
                                    let target = load_path.trim().to_string();
                                    if open_or_route_local_file(app, &target) {
                                        *close_clicked = true;
                                    }
                                }
                            });
                            if !app.recent_files.is_empty() {
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(format!("最近打开（{} 条）：", app.recent_files.len()))
                                        .size(11.0)
                                        .strong()
                                        .color(theme::ACCENT_DARK),
                                );
                                let recents = app.recent_files.clone();
                                for rpath in recents.iter().take(5) {
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new(rpath).size(10.8).color(theme::TEXT_SECONDARY));
                                        if ui.small_button("打开").clicked()
                                            && open_or_route_local_file(app, rpath)
                                        {
                                            *close_clicked = true;
                                        }
                                    });
                                }
                            }
                            ui.add_space(3.0);
                            ui.label(
                                RichText::new(format!("已发现默认目录 (projects/、output/、backups/) 下的模型（{} 个）：", scanned_files.len()))
                                    .size(11.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ScrollArea::vertical()
                                .id_salt("pvdoc_files_scroll")
                                .max_height(110.0)
                                .show(ui, |ui| {
                                    if scanned_files.is_empty() {
                                        ui.label(RichText::new("暂无已保存的 .pvdoc 或 .ghpv 文件，可直接将模型文件或文件夹拖入窗口导入。").size(11.0).color(theme::TEXT_MUTED));
                                    } else {
                                        for fpath in scanned_files.iter() {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(fpath).size(11.2));
                                                if ui.small_button("打开").clicked() {
                                                    if open_or_route_local_file(app, fpath) {
                                                        *close_clicked = true;
                                                    }
                                                }
                                            });
                                        }
                                    }
                                });
                        });

                    ui.add_space(6.0);

                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(10))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new("三、从任意文件夹递归扫描并导入模型 / 只读参考底模（支持直接拖入主窗口）")
                                    .size(12.5)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.horizontal(|ui| {
                                ui.label("目录路径:");
                                ui.add(
                                    egui::TextEdit::singleline(folder_path)
                                        .hint_text("点击「浏览文件夹…」选择目录，或粘贴本地路径")
                                        .desired_width(290.0),
                                );
                                let pick_folder_lbl = if picker_busy { "选择中…" } else { "浏览文件夹…" };
                                if ui.add_enabled(!picker_busy, egui::Button::new(pick_folder_lbl)).clicked() {
                                    picker.start(NativePickTarget::Folder, ctx.clone());
                                }
                                if ui.button("递归扫描").clicked() {
                                    let p = std::path::Path::new(folder_path.trim());
                                    if p.is_dir() {
                                        *folder_scanned_files = scan_model_files_in_dir(p, 6);
                                        *folder_ref_meshes = scan_reference_mesh_files_in_dir(p, 6);
                                        *toast_msg = Some(format!(
                                            "目录扫描完成：{} 个 .pvdoc/.ghpv，{} 个 .stl/.obj",
                                            folder_scanned_files.len(),
                                            folder_ref_meshes.len()
                                        ));
                                    } else {
                                        folder_scanned_files.clear();
                                        folder_ref_meshes.clear();
                                        *toast_msg = Some(format!("目录不存在或不是文件夹：{}", folder_path.trim()));
                                    }
                                }
                                if !folder_scanned_files.is_empty()
                                    && ui
                                        .add(
                                            egui::Button::new(RichText::new("批量导入(≤12)").color(Color32::WHITE))
                                                .fill(theme::ACCENT_BLUE),
                                        )
                                        .clicked()
                                {
                                    for fpath in folder_scanned_files.iter().take(12) {
                                        cmds.push(EngineCommand::LoadDocument {
                                            path: fpath.clone(),
                                        });
                                    }
                                    *close_clicked = true;
                                }
                            });
                            ui.label(
                                RichText::new(
                                    "说明：.pvdoc / .ghpv 作为可编辑参数化文档打开；.stl / .obj 作为只读半透明参考底模叠加至当前视口（不计入设备重量/BOM）。",
                                )
                                .size(10.8)
                                .color(theme::TEXT_MUTED),
                            );
                            ScrollArea::vertical()
                                .id_salt("folder_models_scroll")
                                .max_height(110.0)
                                .show(ui, |ui| {
                                    if folder_scanned_files.is_empty() {
                                        ui.label(
                                            RichText::new("点击「浏览文件夹…」选择本地目录，或直接将文件夹拖入主窗口。")
                                                .size(11.0)
                                                .color(theme::TEXT_MUTED),
                                        );
                                    } else {
                                        for fpath in folder_scanned_files.iter() {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(fpath).size(11.2));
                                                if ui.small_button("打开").clicked() {
                                                    if open_or_route_local_file(app, fpath) {
                                                        *close_clicked = true;
                                                    }
                                                }
                                            });
                                        }
                                    }
                                });
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("参考底模 (.stl / .obj，发现 {} 个)  单位比例:", folder_ref_meshes.len()))
                                        .size(11.2)
                                        .strong(),
                                );
                                ui.selectable_value(ref_mesh_scale, 1.0_f32, "1× (mm)");
                                ui.selectable_value(ref_mesh_scale, 1000.0_f32, "1000× (m→mm)");
                                if !folder_ref_meshes.is_empty() && ui.small_button("全部叠加(≤6)").clicked() {
                                    for mpath in folder_ref_meshes.iter().take(6) {
                                        cmds.push(EngineCommand::LoadReferenceMesh {
                                            path: mpath.clone(),
                                            scale: *ref_mesh_scale,
                                        });
                                    }
                                    *close_clicked = true;
                                }
                            });
                            if !folder_ref_meshes.is_empty() {
                                ScrollArea::vertical()
                                    .id_salt("folder_ref_meshes_scroll")
                                    .max_height(88.0)
                                    .show(ui, |ui| {
                                        for mpath in folder_ref_meshes.iter() {
                                            ui.horizontal(|ui| {
                                                ui.label(RichText::new(mpath).size(11.0).color(theme::TEXT_SECONDARY));
                                                if ui.small_button("叠加底模").clicked() {
                                                    cmds.push(EngineCommand::LoadReferenceMesh {
                                                        path: mpath.clone(),
                                                        scale: *ref_mesh_scale,
                                                    });
                                                    *close_clicked = true;
                                                }
                                            });
                                        }
                                    });
                            }
                        });
                });
        }
        _ => return false,
    }
    true
}

/// 异步原生文件/文件夹选择框目标类型
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NativePickTarget {
    ModelFile,
    Folder,
    AiConditionFile,
}

#[derive(Debug)]
struct NativePickJob {
    target: NativePickTarget,
    rx: std::sync::mpsc::Receiver<Option<String>>,
}

/// 后台非阻塞原生文件/文件夹选择框句柄（避免 osascript/powershell/zenity 卡死 UI 主线程）
#[derive(Debug, Clone, Default)]
pub struct AsyncNativePicker {
    job: Arc<std::sync::Mutex<Option<NativePickJob>>>,
}

impl AsyncNativePicker {
    /// 当前是否有尚未关闭的系统选择框
    pub fn is_busy(&self) -> bool {
        self.job
            .lock()
            .map(|guard| guard.is_some())
            .unwrap_or(false)
    }

    /// 在后台线程拉起系统原生选择框并在完成后通知 egui 刷新
    pub fn start(&self, target: NativePickTarget, ctx: Context) {
        self.start_with_runner(target, move || {
            let res = match target {
                NativePickTarget::ModelFile => pick_model_file_native(),
                NativePickTarget::Folder => pick_folder_native(),
                NativePickTarget::AiConditionFile => pick_ai_condition_file_native(),
            };
            ctx.request_repaint();
            res
        });
    }

    fn start_with_runner<F>(&self, target: NativePickTarget, runner: F)
    where
        F: FnOnce() -> Option<String> + Send + 'static,
    {
        let Ok(mut guard) = self.job.lock() else {
            return;
        };
        if guard.is_some() {
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        *guard = Some(NativePickJob { target, rx });
        std::thread::spawn(move || {
            let _ = tx.send(runner());
        });
    }

    /// 非阻塞检查后台选择结果；若已完成则清理任务状态并返回结果
    pub fn poll(&self) -> Option<(NativePickTarget, Option<String>)> {
        let Ok(mut guard) = self.job.lock() else {
            return None;
        };
        let target = guard.as_ref()?.target;
        match guard.as_ref()?.rx.try_recv() {
            Ok(res) => {
                *guard = None;
                Some((target, res))
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                *guard = None;
                Some((target, None))
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
        }
    }
}

/// 调用系统原生文件选择对话框选择 AI 工艺条件或参考模型文件
pub fn pick_ai_condition_file_native() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .arg("-e")
            .arg("POSIX path of (choose file with prompt \"选择工程条件或参考模型 (.xlsx/.docx/.csv/.dxf/.json/.txt/.pvdoc/.ghpv)\")")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(target_os = "windows")]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = '工程条件/模型 (*.xlsx;*.docx;*.csv;*.tsv;*.dxf;*.json;*.txt;*.md;*.pvdoc;*.ghpv)|*.xlsx;*.docx;*.csv;*.tsv;*.dxf;*.json;*.txt;*.md;*.pvdoc;*.ghpv|所有文件 (*.*)|*.*'; if($d.ShowDialog() -eq 'OK'){ Write-Output $d.FileName }";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let out = std::process::Command::new("zenity")
            .args([
                "--file-selection",
                "--title=选择工程条件或参考模型",
                "--file-filter=工程文件 | *.xlsx *.docx *.csv *.tsv *.dxf *.json *.txt *.md *.pvdoc *.ghpv",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
}

/// 调用系统原生文件选择对话框选择单个 `.pvdoc` 或 `.ghpv` 模型文件
pub fn pick_model_file_native() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .arg("-e")
            .arg("POSIX path of (choose file with prompt \"选择压力容器模型文件 (.pvdoc / .ghpv)\")")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(target_os = "windows")]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.OpenFileDialog; $d.Filter = '压力容器模型 (*.pvdoc;*.ghpv)|*.pvdoc;*.ghpv|所有文件 (*.*)|*.*'; if($d.ShowDialog() -eq 'OK'){ Write-Output $d.FileName }";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let out = std::process::Command::new("zenity")
            .args([
                "--file-selection",
                "--title=选择压力容器模型文件",
                "--file-filter=模型文件 | *.pvdoc *.ghpv",
            ])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
}

pub fn pick_folder_native() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .arg("-e")
            .arg("POSIX path of (choose folder with prompt \"选择包含压力容器模型或参考底模的文件夹\")")
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(target_os = "windows")]
    {
        let script = "Add-Type -AssemblyName System.Windows.Forms; $d = New-Object System.Windows.Forms.FolderBrowserDialog; if($d.ShowDialog() -eq 'OK'){ Write-Output $d.SelectedPath }";
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", script])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let out = std::process::Command::new("zenity")
            .args(["--file-selection", "--directory", "--title=选择模型文件夹"])
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (!path.is_empty()).then_some(path)
    }
}

/// 判断路径是否为本系统可导入的参数化模型文件（`.pvdoc` 或 `.ghpv`）
pub fn is_supported_model_file(path: &std::path::Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("pvdoc") || ext.eq_ignore_ascii_case("ghpv"))
}

/// 判断路径是否为支持的外部只读参考底模文件（`.stl` 或 `.obj`）
pub fn is_reference_mesh_file(path: &std::path::Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("stl") || ext.eq_ignore_ascii_case("obj"))
}

/// 递归扫描指定目录下的 `.stl` 与 `.obj` 只读参考底模（上限 200 条）
pub fn scan_reference_mesh_files_in_dir(root: &std::path::Path, max_depth: usize) -> Vec<String> {
    fn walk(dir: &std::path::Path, depth: usize, max_depth: usize, out: &mut Vec<String>) {
        if depth > max_depth || out.len() >= 200 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            if out.len() >= 200 {
                break;
            }
            let path = entry.path();
            if path.is_dir() {
                let skip = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with('.') || n == "target" || n == "node_modules");
                if !skip {
                    walk(&path, depth + 1, max_depth, out);
                }
            } else if is_reference_mesh_file(&path) {
                out.push(path.to_string_lossy().to_string());
            }
        }
    }
    let mut found = Vec::new();
    walk(root, 0, max_depth, &mut found);
    found.sort();
    found.dedup();
    found
}

/// 递归扫描指定目录下的 `.pvdoc` 与 `.ghpv` 模型文件（自动跳过隐藏目录与 `target/`，上限 500 条）
pub fn scan_model_files_in_dir(root: &std::path::Path, max_depth: usize) -> Vec<String> {
    fn walk(dir: &std::path::Path, depth: usize, max_depth: usize, out: &mut Vec<String>) {
        if depth > max_depth || out.len() >= 500 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            if out.len() >= 500 {
                break;
            }
            let path = entry.path();
            if path.is_dir() {
                let skip = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with('.') || n == "target" || n == "node_modules");
                if !skip {
                    walk(&path, depth + 1, max_depth, out);
                }
            } else if is_supported_model_file(&path) {
                out.push(path.to_string_lossy().to_string());
            }
        }
    }
    let mut found = Vec::new();
    walk(root, 0, max_depth, &mut found);
    found.sort();
    found.dedup();
    found
}

/// 从给定导出/保存路径推导 `.ghpv` 输出路径（大小写不敏感剥离 `.stp` / `.step` / `.pvdoc`，已为 `.ghpv` 时保持原路径）
fn derive_ghpv_path(path: &str) -> String {
    let trimmed = path.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.ends_with(".ghpv") {
        return trimmed.to_string();
    }
    for suffix in [".pvdoc", ".step", ".stp"] {
        if lower.ends_with(suffix) {
            let cut = trimmed.len().saturating_sub(suffix.len());
            return format!("{}.ghpv", &trimmed[..cut]);
        }
    }
    format!("{trimmed}.ghpv")
}

/// 加载持久化的最近打开文件历史（`config/recent_files.json`，最多 10 条）
pub fn load_recent_files() -> Vec<String> {
    std::fs::read_to_string("config/recent_files.json")
        .ok()
        .and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok())
        .unwrap_or_default()
        .into_iter()
        .take(10)
        .collect()
}

/// 记录最近打开的文件路径并原子落盘至 `config/recent_files.json`
pub fn record_recent_file(recent: &mut Vec<String>, path: &str) {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return;
    }
    recent.retain(|p| p != trimmed);
    recent.insert(0, trimmed.to_string());
    recent.truncate(10);
    if let Ok(json) = serde_json::to_string_pretty(recent) {
        let _ = std::fs::create_dir_all("config");
        let _ = std::fs::write("config/recent_files.json", json.as_bytes());
    }
}

/// 统一桌面端文件打开路由：按后缀自动分流参数化模型、参考底模或 AI 工艺条件/批量设备表
pub fn open_or_route_local_file(app: &mut PvStudioApp, raw_path: &str) -> bool {
    let trimmed = raw_path.trim().trim_matches('"').trim_matches('\'');
    if trimmed.is_empty() {
        return false;
    }
    let p = std::path::Path::new(trimmed);
    if !p.exists() {
        app.engine.status_message = format!("打开失败：文件不存在（{trimmed}）");
        return false;
    }
    if p.is_dir() {
        let models = scan_model_files_in_dir(p, 6);
        let ref_meshes = scan_reference_mesh_files_in_dir(p, 6);
        if !models.is_empty() || !ref_meshes.is_empty() {
            let (tag, existing_path) = app
                .engine
                .current()
                .map(|t| (t.doc.meta.equipment_tag.clone(), t.source_path.clone()))
                .unwrap_or_else(|| ("vessel".to_string(), None));
            let default_path = existing_path.unwrap_or_else(|| format!("projects/{tag}.pvdoc"));
            let model_cnt = models.len();
            let mesh_cnt = ref_meshes.len();
            app.project_dialog = Some(ProjectDialog::ProjectFileIo {
                save_path: default_path.clone(),
                load_path: default_path,
                scanned_files: scan_local_pvdoc_files(),
                folder_path: trimmed.to_string(),
                folder_scanned_files: models,
                folder_ref_meshes: ref_meshes,
                ref_mesh_scale: 1.0,
                picker: AsyncNativePicker::default(),
            });
            app.engine.status_message = format!(
                "已扫描目录「{trimmed}」：发现 {model_cnt} 个参数化模型、{mesh_cnt} 个参考底模，请在列表中选择打开"
            );
            return true;
        }
        let conds = pv_engine::batch_build::collect_batch_spec_files(p, 4);
        if !conds.is_empty() {
            let paths: Vec<String> = conds
                .into_iter()
                .map(|c| c.to_string_lossy().into_owned())
                .collect();
            app.show_inspector_panel = true;
            app.inspector_tab = crate::inspector_panel::InspectorTab::AiModeling;
            crate::ai_file_ingest::ingest_batch_files_into_ai_chat(app, &paths);
            return true;
        }
        app.engine.status_message = format!("所选目录中未发现支持的条件文件或模型：{trimmed}");
        return false;
    }
    if is_reference_mesh_file(p) {
        let outcome = app
            .engine
            .dispatch_with_outcome(EngineCommand::LoadReferenceMesh {
                path: trimmed.to_string(),
                scale: 1.0,
            });
        if outcome.ok {
            record_recent_file(&mut app.recent_files, trimmed);
        }
        return outcome.ok;
    }
    if crate::ai_file_ingest::is_ai_condition_file(p) {
        app.show_inspector_panel = true;
        app.inspector_tab = crate::inspector_panel::InspectorTab::AiModeling;
        crate::ai_file_ingest::ingest_file_into_ai_chat(app, trimmed);
        record_recent_file(&mut app.recent_files, trimmed);
        return true;
    }
    let outcome = app
        .engine
        .dispatch_with_outcome(EngineCommand::LoadDocument {
            path: trimmed.to_string(),
        });
    if outcome.ok {
        record_recent_file(&mut app.recent_files, trimmed);
    }
    outcome.ok
}

/// 扫描本地 `projects/`、`output/` 与 `backups/` 目录下的 `.pvdoc` 与 `.ghpv` 项目文件
pub fn scan_local_pvdoc_files() -> Vec<String> {
    let mut found = Vec::new();
    for dir in ["projects", "output", "backups"] {
        found.extend(scan_model_files_in_dir(std::path::Path::new(dir), 3));
    }
    found.sort();
    found.dedup();
    found
}

#[cfg(test)]
mod tests {
    use super::{AsyncNativePicker, NativePickTarget, derive_ghpv_path};

    #[test]
    fn derive_ghpv_path_handles_case_insensitive_extensions() {
        assert_eq!(derive_ghpv_path("output/V101.pvdoc"), "output/V101.ghpv");
        assert_eq!(derive_ghpv_path("output/V101.PVDOC"), "output/V101.ghpv");
        assert_eq!(derive_ghpv_path("output/V101.stp"), "output/V101.ghpv");
        assert_eq!(derive_ghpv_path("output/V101.STEP"), "output/V101.ghpv");
        assert_eq!(derive_ghpv_path("output/V101.GHPV"), "output/V101.GHPV");
        assert_eq!(derive_ghpv_path("  output/V101  "), "output/V101.ghpv");
    }

    #[test]
    fn async_native_picker_tracks_completion_and_cancellation_without_blocking() {
        let picker = AsyncNativePicker::default();
        assert!(!picker.is_busy());
        assert_eq!(picker.poll(), None);

        let (gate_tx, gate_rx) = std::sync::mpsc::channel::<()>();
        picker.start_with_runner(NativePickTarget::ModelFile, move || {
            let _ = gate_rx.recv();
            Some("projects/demo.pvdoc".to_string())
        });
        assert!(picker.is_busy());
        assert_eq!(picker.poll(), None);

        // 并发期间重复启动应被忽略，保持首个任务目标
        picker.start_with_runner(NativePickTarget::Folder, || Some("ignored".to_string()));
        let _ = gate_tx.send(());

        let mut got = None;
        for _ in 0..100 {
            if let Some(res) = picker.poll() {
                got = Some(res);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(
            got,
            Some((NativePickTarget::ModelFile, Some("projects/demo.pvdoc".to_string())))
        );
        assert!(!picker.is_busy());

        // 取消路径（返回 None）也应正常释放 busy 状态
        picker.start_with_runner(NativePickTarget::Folder, || None);
        let mut canceled = None;
        for _ in 0..100 {
            if let Some(res) = picker.poll() {
                canceled = Some(res);
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(canceled, Some((NativePickTarget::Folder, None)));
        assert!(!picker.is_busy());
    }

    #[test]
    fn scan_dir_finds_models_and_reference_meshes() -> Result<(), String> {
        let dir = std::env::temp_dir().join(format!(
            "pvstudio_scan_test_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join("V101.pvdoc"), b"{}").map_err(|e| e.to_string())?;
        std::fs::write(dir.join("E201.ghpv"), b"zip").map_err(|e| e.to_string())?;
        std::fs::write(dir.join("base.stl"), b"solid").map_err(|e| e.to_string())?;
        std::fs::write(dir.join("notes.txt"), b"ignore").map_err(|e| e.to_string())?;

        let models = super::scan_model_files_in_dir(&dir, 2);
        let meshes = super::scan_reference_mesh_files_in_dir(&dir, 2);
        let _ = std::fs::remove_dir_all(&dir);

        assert_eq!(models.len(), 2);
        assert_eq!(meshes.len(), 1);
        Ok(())
    }
}
