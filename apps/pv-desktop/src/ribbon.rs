//! 1:1 GHPV V2.1 顶栏：菜单栏(居中标题) + 独立QAT快速访问栏 + 模式切换胶囊 + 完整 9 大 Ribbon 页签 + 纯图标视口快捷工具条

use crate::PvStudioApp;
use crate::dialogs::ActiveDialog;
use crate::inspector_panel::InspectorTab;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use pv_engine::{EngineCommand, RibbonTab};
use pv_model::WorkMode;
use pv_ui_kit::icons::CadIcon;
use pv_ui_kit::{ribbon_group, ribbon_large_btn, theme, toolbar_icon_btn};
use pv_viewport::{DisplayMode, StandardView};

/// 绘制通栏水平分割底线（避免 egui Frame 仅按子控件宽度绘制半截边框）
fn draw_row_bottom_line(ui: &Ui, rect: egui::Rect, color: Color32) {
    ui.painter().line_segment(
        [
            egui::pos2(rect.left(), rect.bottom()),
            egui::pos2(rect.right(), rect.bottom()),
        ],
        Stroke::new(1.0, color),
    );
}

/// 绘制顶部菜单栏 + 独立快速访问栏 + 9 大 Ribbon 页签与按钮区
pub fn show_top_chrome(app: &mut PvStudioApp, ui: &mut Ui) {
    // 第 1 行：HY 菱形徽标 + 无框纯文本菜单 + 居中标题 + 右侧模式切换胶囊 & 面板快捷显隐
    let doc_title = app
        .engine
        .current()
        .map(|t| t.doc.title.clone())
        .unwrap_or_else(|| "未命名".to_string());
    let mut left_end_x = 0.0_f32;
    let row1 = Frame::new()
        .fill(theme::SURFACE_TOP)
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                // 品牌红白菱形矢量徽标（1:1 对齐 GHPV 左上角菱形徽标）
                let (badge_rect, _) =
                    ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
                pv_ui_kit::icons::paint_icon(ui.painter(), badge_rect, CadIcon::AppLogo, false);

                // 原版无边框纯文本菜单项（仅悬停/展开时浮现淡蓝高亮）
                ui.scope(|ui| {
                    let vis = &mut ui.style_mut().visuals;
                    vis.widgets.inactive.weak_bg_fill = Color32::TRANSPARENT;
                    vis.widgets.inactive.bg_fill = Color32::TRANSPARENT;
                    vis.widgets.inactive.bg_stroke = Stroke::NONE;
                    vis.widgets.hovered.weak_bg_fill = theme::HOVER_FILL;
                    vis.widgets.hovered.bg_stroke = Stroke::new(1.0, theme::HOVER_BORDER);
                    vis.widgets.open.weak_bg_fill = theme::ACCENT_FILL;
                    vis.widgets.open.bg_stroke = Stroke::new(1.0, theme::ACCENT_BLUE);

                    ui.menu_button("文件", |ui| {
                        if ui.button("向导新建设备...").clicked() {
                            app.active_dialog = Some(ActiveDialog::EquipmentWizard(
                                pv_engine::EquipmentWizardSpec::default(),
                            ));
                            ui.close();
                        }
                        if ui.button("新建空白文档 (Ctrl+N)").clicked() {
                            app.engine.dispatch(EngineCommand::NewEmptyDocument);
                            ui.close();
                        }
                        ui.menu_button("打开内置示例 >", |ui| {
                            for (key, lbl) in [
                                ("3e128", "3E-128 卧式扩径换热器"),
                                ("v1101", "V-1101 立式衬氟储罐"),
                                ("sphere", "T-201 400m³ 球形储罐"),
                                ("aes", "E-208 AES 浮头式换热器"),
                                ("y101", "Y-101 干熄焦喷淋塔 (Ø2500×30000)"),
                                ("ydt10", "压送桶 VN=10m³ (DN2000×2455 S30408)"),
                            ] {
                                if ui.button(lbl).clicked() {
                                    app.engine.dispatch(EngineCommand::OpenPreset {
                                        key: key.to_string(),
                                    });
                                    ui.close();
                                }
                            }
                        });
                        ui.separator();
                        if ui.button("导入 / 保存本地项目 (.pvdoc / .ghpv)...").clicked() {
                            app.open_project_file_io_dialog();
                            ui.close();
                        }
                        if ui.button("导出兼容模型 (.ghpv)").clicked() {
                            let tag = app
                                .engine
                                .current()
                                .map(|t| t.doc.meta.equipment_tag.clone())
                                .unwrap_or_else(|| "vessel".to_string());
                            app.engine.dispatch(EngineCommand::ExportGhpv {
                                path: format!("output/{tag}.ghpv"),
                            });
                            ui.close();
                        }
                        if ui.button("导出 .pvdoc JSON 摘要到状态栏").clicked() {
                            if let Some(tab) = app.engine.current()
                                && let Ok(s) = serde_json::to_string(&tab.doc)
                            {
                                app.engine.status_message = format!(
                                    "文档「{}」序列化校验通过（{} 字节，.pvdoc 结构完整）",
                                    tab.doc.title,
                                    s.len()
                                );
                            }
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("立即备份至 backups/ 目录").clicked() {
                            app.perform_backup_now(true);
                            ui.close();
                        }
                        ui.checkbox(&mut app.auto_backup_enabled, "自动定时备份 (每 5 分钟 -> backups/)");
                    });

                    ui.menu_button("编辑", |ui| {
                        if ui.button("撤销 (Ctrl+Z)").clicked() {
                            app.engine.dispatch(EngineCommand::Undo);
                            ui.close();
                        }
                        if ui.button("重做 (Ctrl+Y)").clicked() {
                            app.engine.dispatch(EngineCommand::Redo);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("编辑选中构件参数...").clicked() {
                            app.open_edit_dialog_for_selected();
                            ui.close();
                        }
                        if ui.button("复制选中构件").clicked() {
                            if let Some(id) = app.engine.current().and_then(|t| t.selected_node) {
                                app.engine.dispatch(EngineCommand::DuplicateNode { node_id: id });
                            } else {
                                app.engine.status_message = "请先选中需要复制的构件".to_string();
                            }
                            ui.close();
                        }
                        if ui.button("删除选中构件").clicked() {
                            if let Some(id) = app.engine.current().and_then(|t| t.selected_node) {
                                app.engine.dispatch(EngineCommand::DeleteNode { node_id: id });
                            } else {
                                app.engine.status_message = "请先选中需要删除的构件".to_string();
                            }
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("立式 / 卧式姿态转换").clicked() {
                            let ap_idx = crate::dialogs::resolve_active_assembly_index(app);
                            app.engine
                                .dispatch(EngineCommand::ToggleOrientation { assembly_index: ap_idx });
                            ui.close();
                        }
                        if ui.button("隔离仅显示选中构件").clicked() {
                            if let Some(id) = app.engine.current().and_then(|t| t.selected_node) {
                                app.engine.dispatch(EngineCommand::IsolatePart { node_id: id });
                            } else {
                                app.engine.status_message = "请先选中需要隔离显示的构件".to_string();
                            }
                            ui.close();
                        }
                        if ui.button("恢复全部构件显示").clicked() {
                            app.engine.dispatch(EngineCommand::ShowAllParts);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("保存命名检查点 (Checkpoint)").clicked() {
                            app.trigger_registered_command("edit.checkpoint");
                            ui.close();
                        }
                        if ui.button("快捷命令面板 (按 S)").clicked() {
                            app.show_palette = true;
                            app.palette_query.clear();
                            ui.close();
                        }
                    });

                    ui.menu_button("视图", |ui| {
                        ui.menu_button("标准视角", |ui| {
                            for sv in [
                                StandardView::Front,
                                StandardView::Back,
                                StandardView::Left,
                                StandardView::Right,
                                StandardView::Top,
                                StandardView::Bottom,
                                StandardView::Isometric,
                            ] {
                                if ui.button(sv.label()).clicked() {
                                    app.engine.apply_standard_view(sv);
                                    ui.close();
                                }
                            }
                        });
                        ui.menu_button("渲染模式", |ui| {
                            if let Some(tab) = app.engine.current_mut() {
                                for (mode, lbl) in [
                                    (DisplayMode::ShadedWithEdges, "实体着色 + 轮廓边线"),
                                    (DisplayMode::Shaded, "纯实体着色"),
                                    (DisplayMode::Wireframe, "线框模式"),
                                    (DisplayMode::HiddenLine, "投影消隐线框"),
                                    (DisplayMode::XrayShell, "壳体半透明透视 (X)"),
                                ] {
                                    if ui
                                        .selectable_label(tab.viewport.display_mode == mode, lbl)
                                        .clicked()
                                    {
                                        tab.viewport.display_mode = mode;
                                        ui.close();
                                    }
                                }
                            }
                        });
                        if let Some(tab) = app.engine.current_mut() {
                            let ortho_txt = if tab.viewport.camera.orthographic {
                                "✓ 正交投影（点击切透视）"
                            } else {
                                "透视投影（点击切正交）"
                            };
                            if ui.button(ortho_txt).clicked() {
                                tab.viewport.camera.orthographic =
                                    !tab.viewport.camera.orthographic;
                                ui.close();
                            }
                        }
                        ui.separator();
                        if ui.button("三向剖视图控制 (X/Y/Z)...").clicked() {
                            app.active_dialog = Some(ActiveDialog::TriClip);
                            ui.close();
                        }
                        if let Some(tab) = app.engine.current_mut() {
                            ui.checkbox(&mut tab.viewport.show_nozzle_labels, "显示 3D 管口符号");
                            ui.checkbox(&mut tab.viewport.nozzle_label_pill, "管口符号胶囊标牌样式");
                            ui.checkbox(&mut tab.viewport.show_cg_marker, "显示整机重心 (CG)");
                            ui.checkbox(&mut tab.viewport.show_overall_dims, "显示整机外形尺寸");
                            ui.checkbox(&mut tab.viewport.show_world_axes, "显示 3D 空间三轴基准线");
                            ui.checkbox(&mut tab.viewport.show_review_notes, "显示审图批注气泡");
                            ui.separator();
                            ui.checkbox(
                                &mut tab.viewport.trackpad_two_finger_orbit,
                                "触摸板双指默认旋转（关则滚轮缩放）",
                            );
                        }
                        ui.separator();
                        let ref_cnt = app
                            .engine
                            .current()
                            .map(|t| t.reference_meshes.len())
                            .unwrap_or(0);
                        if ui
                            .button(format!("显示/隐藏参考底模 ({ref_cnt})"))
                            .clicked()
                        {
                            app.engine
                                .dispatch(EngineCommand::ToggleReferenceMeshesVisible);
                            ui.close();
                        }
                        if ref_cnt > 0 && ui.button("清空全部参考底模").clicked() {
                            app.engine.dispatch(EngineCommand::ClearReferenceMeshes);
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("缩放适配全机 (F)").clicked() {
                            app.engine.fit_current_view();
                            ui.close();
                        }
                        if ui.button("切换壳体半透明 (X)").clicked() {
                            app.engine.toggle_xray();
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("2D 工程施工图预览...").clicked() {
                            app.open_dxf_preview_dialog();
                            ui.close();
                        }
                        if ui.button("筒体环纵焊缝展开预览...").clicked() {
                            app.open_fab_unfold_preview_dialog();
                            ui.close();
                        }
                    });

                    ui.menu_button("设置", |ui| {
                        if ui.button("技术特性表与工况参数...").clicked() {
                            app.open_tech_spec_dialog();
                            ui.close();
                        }
                        if ui.button("设备主材预设 (VCAD mainmt)...").clicked() {
                            app.open_material_preset_dialog();
                            ui.close();
                        }
                        if ui.button("企业数据与图纸表头设置...").clicked() {
                            app.open_enterprise_settings_dialog();
                            ui.close();
                        }
                        if ui.button("工程规范速查工具箱 (GB150/SCH/MAWP)...").clicked() {
                            app.open_code_handbook_dialog();
                            ui.close();
                        }
                        if ui.button("2D / 3D 导出参数选项...").clicked() {
                            app.open_export_config_dialog();
                            ui.close();
                        }
                        ui.separator();
                        if ui.button("视口背景、字高与配色方案 (Dlg_Config)...").clicked() {
                            app.trigger_registered_command("view.config_bg");
                            ui.close();
                        }
                        if ui.button("一键随机区分配色").clicked() {
                            app.engine.dispatch(EngineCommand::AutoAssignColors);
                            ui.close();
                        }
                        if ui.button("特种防腐内衬配置").clicked() {
                            app.show_inspector_panel = true;
                            app.inspector_tab = InspectorTab::LiningQuote;
                            ui.close();
                        }
                    });

                    ui.menu_button("插件", |ui| {
                        if app.plugins.plugins.is_empty() {
                            ui.label(
                                RichText::new("plugins/ 目录下暂无插件")
                                    .size(11.0)
                                    .color(theme::TEXT_MUTED),
                            );
                        } else {
                            let items: Vec<(usize, String, String)> = app
                                .plugins
                                .plugins
                                .iter()
                                .enumerate()
                                .map(|(idx, p)| {
                                    (
                                        idx,
                                        format!("{} {} (v{})", p.manifest.kind.badge(), p.manifest.name, p.manifest.version),
                                        p.manifest.description.clone(),
                                    )
                                })
                                .collect();
                            for (idx, label, desc) in items {
                                let resp = ui.button(label);
                                let resp = if desc.is_empty() {
                                    resp
                                } else {
                                    resp.on_hover_text(desc)
                                };
                                if resp.clicked() {
                                    app.run_plugin_by_index(idx);
                                    ui.close();
                                }
                            }
                        }
                        ui.separator();
                        if ui.button("刷新插件列表 (plugins/)").clicked() {
                            app.reload_plugins();
                            ui.close();
                        }
                    });

                    ui.menu_button("帮助", |ui| {
                        if ui.button("关于 PVStudio / 软件说明...").clicked() {
                            app.show_about_dialog = true;
                            ui.close();
                        }
                        if ui.button("鼠标与触摸板手势说明").clicked() {
                            app.engine.status_message =
                                "鼠标：左键旋转/右键上下拖缩放/中键或Shift+左键平移/滚轮缩放 | 触摸板：双指捏合缩放/双指滑旋转/Shift+双指平移/Cmd+双指缩放"
                                    .to_string();
                            ui.close();
                        }
                        ui.separator();
                        ui.label(
                            RichText::new(format!("当前版本：v{}", env!("CARGO_PKG_VERSION")))
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                    });
                });

                left_end_x = ui.next_widget_position().x;

                // 右侧：GHPV V2.1 / GHPV View 模式切换胶囊 + 左右面板快捷显隐开关
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if toolbar_icon_btn(
                        ui,
                        CadIcon::PanelRight,
                        "显示/收起右侧属性栏",
                        app.show_inspector_panel,
                    )
                    .clicked()
                    {
                        app.show_inspector_panel = !app.show_inspector_panel;
                    }
                    if toolbar_icon_btn(
                        ui,
                        CadIcon::PanelLeft,
                        "显示/收起左侧元件树",
                        app.show_tree_panel,
                    )
                    .clicked()
                    {
                        app.show_tree_panel = !app.show_tree_panel;
                    }
                    ui.separator();

                    let cur_mode = app
                        .engine
                        .current()
                        .map(|t| t.doc.work_mode)
                        .unwrap_or(WorkMode::Design);
                    if ui
                        .selectable_label(
                            cur_mode == WorkMode::Workshop,
                            RichText::new("车间制造看板 (View)")
                                .size(11.5)
                                .color(if cur_mode == WorkMode::Workshop {
                                    Color32::from_rgb(16, 132, 58)
                                } else {
                                    theme::TEXT_SECONDARY
                                }),
                        )
                        .on_hover_text("切换智能车间制造报工看板模式（完工变绿）")
                        .clicked()
                    {
                        app.engine.dispatch(EngineCommand::SetWorkMode {
                            mode: WorkMode::Workshop,
                        });
                    }
                    if ui
                        .selectable_label(
                            cur_mode == WorkMode::Design,
                            RichText::new("三维建模设计 (V2.1)")
                                .size(11.5)
                                .color(if cur_mode == WorkMode::Design {
                                    theme::ACCENT_DARK
                                } else {
                                    theme::TEXT_SECONDARY
                                }),
                        )
                        .clicked()
                    {
                        app.engine.dispatch(EngineCommand::SetWorkMode {
                            mode: WorkMode::Design,
                        });
                    }
                });
            });
        });
    draw_row_bottom_line(ui, row1.response.rect, theme::BORDER_SUBTLE);

    // 在第 1 行正中居中绘制当前文档标题（对齐 GHPV V2.1 `3E-128.ghpv - GHPV V2.1`）
    let row1_rect = row1.response.rect;
    if row1_rect.width() > 900.0 && row1_rect.center().x > left_end_x + 110.0 {
        ui.painter().text(
            row1_rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{doc_title} — PVStudio v{}", env!("CARGO_PKG_VERSION")),
            egui::FontId::proportional(11.5),
            theme::TEXT_SECONDARY,
        );
    }

    // 第 2 行：通栏独立快速访问图标栏 QAT（1:1 对齐 GHPV V2.1 截图第二行纯图标行）
    let row2 = Frame::new()
        .fill(theme::SURFACE_QAT)
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                if toolbar_icon_btn(ui, CadIcon::NewDoc, "新建空白文档 (Ctrl+N)", false).clicked() {
                    app.engine.dispatch(EngineCommand::NewEmptyDocument);
                }
                if toolbar_icon_btn(ui, CadIcon::OpenDoc, "打开本地项目 (.pvdoc, Ctrl+O)", false)
                    .clicked()
                {
                    app.open_project_file_io_dialog();
                }
                if toolbar_icon_btn(ui, CadIcon::SaveDoc, "保存本地项目 (.pvdoc, Ctrl+S)", false)
                    .clicked()
                {
                    app.open_project_file_io_dialog();
                }
                if toolbar_icon_btn(ui, CadIcon::SaveAs, "另存/导出工程文件 (DXF / STEP)", false)
                    .clicked()
                {
                    app.open_export_config_dialog();
                }

                ui.separator();

                if toolbar_icon_btn(ui, CadIcon::EyeHide, "隐藏当前选中构件", false).clicked() {
                    let hide_cmd = app.engine.current().and_then(|t| {
                        let id = t.selected_node?;
                        let mut vis = t.doc.get_visual(id)?;
                        vis.visible = false;
                        Some(EngineCommand::SetPartVisual {
                            node_id: id,
                            visual: vis,
                        })
                    });
                    if let Some(cmd) = hide_cmd {
                        app.engine.dispatch(cmd);
                    } else {
                        app.engine.status_message = "请先在元件树或视口中选中要隐藏的构件".to_string();
                    }
                }
                if toolbar_icon_btn(ui, CadIcon::EyeAll, "显示全部隐藏构件", false).clicked() {
                    app.engine.dispatch(EngineCommand::ShowAllParts);
                }

                ui.separator();

                if toolbar_icon_btn(ui, CadIcon::Undo, "撤销 (Ctrl+Z)", false).clicked() {
                    app.engine.dispatch(EngineCommand::Undo);
                }
                if toolbar_icon_btn(ui, CadIcon::Redo, "重做 (Ctrl+Y)", false).clicked() {
                    app.engine.dispatch(EngineCommand::Redo);
                }

                ui.separator();

                if toolbar_icon_btn(ui, CadIcon::OrientationFlip, "立式 / 卧式姿态转换", false)
                    .clicked()
                {
                    let ap_idx = crate::dialogs::resolve_active_assembly_index(app);
                    app.engine
                        .dispatch(EngineCommand::ToggleOrientation { assembly_index: ap_idx });
                }
                if toolbar_icon_btn(ui, CadIcon::Delete, "删除当前选中构件", false).clicked() {
                    let del_id = app.engine.current().and_then(|t| t.selected_node);
                    if let Some(node_id) = del_id {
                        app.engine.dispatch(EngineCommand::DeleteNode { node_id });
                    } else {
                        app.engine.status_message = "请先选中需要删除的构件".to_string();
                    }
                }
                if toolbar_icon_btn(ui, CadIcon::Refresh, "刷新并缩放适配全机 (F)", false).clicked() {
                    app.engine.fit_current_view();
                }

                ui.separator();

                if toolbar_icon_btn(ui, CadIcon::Checkpoint, "保存命名检查点快照", false).clicked() {
                    app.trigger_registered_command("edit.checkpoint");
                }
                if toolbar_icon_btn(
                    ui,
                    CadIcon::CommandSearch,
                    "快捷命令面板 (按 S 搜索所有命令)",
                    app.show_palette,
                )
                .clicked()
                {
                    app.show_palette = !app.show_palette;
                    if app.show_palette {
                        app.palette_query.clear();
                    }
                }

                ui.separator();
                if toolbar_icon_btn(ui, CadIcon::BomExcel, "BOM 零部件明细与材料采购汇总表", false)
                    .clicked()
                {
                    app.open_bom_dialog();
                }
                if toolbar_icon_btn(ui, CadIcon::QuotePrice, "14 列设备成本报价单", false).clicked() {
                    app.open_quote14_dialog();
                }
                if toolbar_icon_btn(ui, CadIcon::DxfPreview, "2D 施工图实时矢量预览", false).clicked() {
                    app.open_dxf_preview_dialog();
                }
                if toolbar_icon_btn(ui, CadIcon::StrengthCalc, "GB/T 150-2024 强度校核与计算书", false)
                    .clicked()
                {
                    app.open_strength_calc_dialog();
                }
            });
        });
    draw_row_bottom_line(ui, row2.response.rect, theme::BORDER_LIGHT);

    // GHPV View 车间制造看板模式下自动折叠重型建模 Ribbon（释放 3D 视口高度，对齐高惠 View 沉浸浏览）
    let is_workshop_view = app
        .engine
        .current()
        .is_some_and(|t| t.doc.work_mode == WorkMode::Workshop);
    if is_workshop_view {
        return;
    }

    // 第 3 行：通栏 9 大 GHPV V2.1 Ribbon 页签条（激活页签纯白融合进下方白色 Ribbon）
    let mut active_tab_rect: Option<egui::Rect> = None;
    let row3 = Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .inner_margin(Margin {
            left: 8,
            right: 8,
            top: 3,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for tab in RibbonTab::ALL {
                    let active = app.active_ribbon == tab;
                    let resp = ui.add(
                        egui::Button::new(
                            RichText::new(tab.label()).size(12.0).color(if active {
                                theme::ACCENT_DARK
                            } else {
                                theme::TEXT_PRIMARY
                            }),
                        )
                        .min_size(egui::vec2(56.0, 25.0))
                        .fill(if active {
                            theme::SURFACE_WHITE
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(if active {
                            Stroke::new(1.0, theme::BORDER_LIGHT)
                        } else {
                            Stroke::NONE
                        })
                        .corner_radius(CornerRadius {
                            nw: 4,
                            ne: 4,
                            sw: 0,
                            se: 0,
                        }),
                    );
                    if active {
                        active_tab_rect = Some(resp.rect);
                    }
                    if resp.clicked() {
                        app.active_ribbon = tab;
                    }
                }
            });
        });
    draw_row_bottom_line(ui, row3.response.rect, theme::BORDER_LIGHT);
    if let Some(r) = active_tab_rect {
        let y = row3.response.rect.bottom();
        ui.painter().line_segment(
            [egui::pos2(r.left() + 1.0, y), egui::pos2(r.right() - 1.0, y)],
            Stroke::new(2.0, theme::SURFACE_WHITE),
        );
    }

    // 第 4 行：通栏当前页签对应的 Ribbon 大图标按钮分组区（显式顶对齐，彻底消除分组阶梯下沉）
    let row4 = Frame::new()
        .fill(theme::SURFACE_WHITE)
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::ScrollArea::horizontal()
                .id_salt("ribbon_scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::TOP), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        match app.active_ribbon {
                            RibbonTab::Start => render_tab_start(app, ui),
                            RibbonTab::MainParts => render_tab_main_parts(app, ui),
                            RibbonTab::Attachments => render_tab_attachments(app, ui),
                            RibbonTab::HeatExchanger => render_tab_heat_exchanger(app, ui),
                            RibbonTab::LadderPlatform => render_tab_ladder(app, ui),
                            RibbonTab::Silo => render_tab_silo(app, ui),
                            RibbonTab::StorageTank => render_tab_storage_tank(app, ui),
                            RibbonTab::SphericalTank => render_tab_spherical_tank(app, ui),
                            RibbonTab::Export => render_tab_export(app, ui),
                        }
                    });
                });
        });
    draw_row_bottom_line(ui, row4.response.rect, theme::BORDER_LIGHT);
}

fn render_tab_start(app: &mut PvStudioApp, ui: &mut Ui) {
    ribbon_group(ui, "新建与向导", |ui| {
        if ribbon_large_btn(ui, CadIcon::Wizard, "向导建模", false, None).clicked() {
            app.active_dialog = Some(ActiveDialog::EquipmentWizard(
                pv_engine::EquipmentWizardSpec::default(),
            ));
        }
        if ribbon_large_btn(ui, CadIcon::NewDoc, "空白设备", false, None).clicked() {
            app.engine.dispatch(EngineCommand::NewEmptyDocument);
        }
        if ribbon_large_btn(ui, CadIcon::TubeBundle, "3E-128示例", false, None).clicked() {
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "3e128".to_string(),
            });
        }
        ribbon_stacked_col(ui, 94.0, |ui| {
            let btn_sz = egui::vec2(94.0, 17.0);
            if ui
                .add(egui::Button::new(RichText::new("立式衬氟罐").size(11.0)).min_size(btn_sz))
                .clicked()
            {
                app.engine.dispatch(EngineCommand::OpenPreset {
                    key: "v1101".to_string(),
                });
            }
            if ui
                .add(egui::Button::new(RichText::new("球形储罐").size(11.0)).min_size(btn_sz))
                .clicked()
            {
                app.engine.dispatch(EngineCommand::OpenPreset {
                    key: "sphere".to_string(),
                });
            }
            ui.menu_button(RichText::new("更多示例 >").size(11.0), |ui| {
                for (key, lbl) in [
                    ("y101", "Y-101 干熄焦喷淋塔"),
                    ("aes", "E-208 AES 浮头式换热器"),
                    ("ydt10", "压送桶 VN=10m³"),
                ] {
                    if ui.button(lbl).clicked() {
                        app.engine.dispatch(EngineCommand::OpenPreset {
                            key: key.to_string(),
                        });
                        ui.close();
                    }
                }
            });
        });
    });
    ribbon_group(ui, "设计与规范", |ui| {
        if ribbon_large_btn(ui, CadIcon::TechTable, "技术特性表", false, None).clicked() {
            app.open_tech_spec_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::Settings, "主材预设", false, None).clicked() {
            app.open_material_preset_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::CalcTool, "规范速查", false, None).clicked() {
            app.open_code_handbook_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::StrengthCalc, "强度计算书", false, None).clicked() {
            app.open_strength_calc_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::Settings, "企业数据库", false, None).clicked() {
            app.open_enterprise_settings_dialog();
        }
    });
    ribbon_group(ui, "成本与工艺", |ui| {
        if ribbon_large_btn(ui, CadIcon::BomExcel, "材料BOM", false, None).clicked() {
            app.open_bom_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::QuotePrice, "14列报价", false, None).clicked() {
            app.open_quote14_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::CappCard, "工艺过程卡", false, None).clicked() {
            app.open_capp_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::Lining, "特种内衬", false, None).clicked() {
            app.show_inspector_panel = true;
            app.inspector_tab = InspectorTab::LiningQuote;
        }
    });
    ribbon_group(ui, "效率与协同", |ui| {
        if ribbon_large_btn(
            ui,
            CadIcon::Wizard,
            "AI工艺建模",
            app.show_inspector_panel && app.inspector_tab == InspectorTab::AiModeling,
            None,
        )
        .on_hover_text("打开右侧停靠「AI 工艺建模」面板（自然语言增改构件 + 条件表批量导入）")
        .clicked()
        {
            app.trigger_registered_command("ai.modeling_panel");
        }
        if ribbon_large_btn(ui, CadIcon::BatchNozzle, "批量换材", false, None)
            .on_hover_text("按构件类别（主壳体/接管/法兰/支座）一键批量修改材料")
            .clicked()
        {
            app.trigger_registered_command("edit.batch_material");
        }
        ribbon_stacked_col(ui, 86.0, |ui| {
            let btn_sz = egui::vec2(86.0, 17.0);
            if ui
                .add(egui::Button::new(RichText::new("液位/保温").size(11.0)).min_size(btn_sz))
                .on_hover_text("3D 液位充液可视化联动与保温涂装批量估算")
                .clicked()
            {
                app.trigger_registered_command("edit.batch_liquid_insulation");
            }
            if ui
                .add(egui::Button::new(RichText::new("自定义计算").size(11.0)).min_size(btn_sz))
                .on_hover_text("自定义变量公式求值并一键生成 Word/PDF 计算书")
                .clicked()
            {
                app.trigger_registered_command("calc.custom_formula");
            }
            if ui
                .add(egui::Button::new(RichText::new("命令面板(S)").size(11.0)).min_size(btn_sz))
                .clicked()
            {
                app.show_palette = true;
                app.palette_query.clear();
            }
        });
        if ribbon_large_btn(ui, CadIcon::Checkpoint, "保存快照", false, None).clicked() {
            app.trigger_registered_command("edit.checkpoint");
        }
        if ribbon_large_btn(ui, CadIcon::WorkshopMode, "车间报工", false, None).clicked() {
            app.trigger_registered_command("mode.toggle_workshop");
        }
    });
}

fn render_tab_main_parts(app: &mut PvStudioApp, ui: &mut Ui) {
    let di = app.suggested_diameter_mm();
    ribbon_group(ui, "承压壳体主构件", |ui| {
        if ribbon_large_btn(ui, CadIcon::Cylinder, "筒体", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_cylinder(di));
        }
        if ribbon_large_btn(ui, CadIcon::EllipticalHead, "椭圆封头", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_elliptical_head(di));
        }
        if ribbon_large_btn(ui, CadIcon::Cone, "锥壳", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_cone(di));
        }
        if ribbon_large_btn(ui, CadIcon::SphereHead, "球/碟封头", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_spherical_dished_head(di));
        }
        if ribbon_large_btn(ui, CadIcon::Tubesheet, "平盖封头", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_flat_cover(di));
        }
        if ribbon_large_btn(ui, CadIcon::ExpansionJoint, "膨胀节", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_expansion_joint(di));
        }
    });
    ribbon_group(ui, "法兰与密封", |ui| {
        if ribbon_large_btn(ui, CadIcon::EquipmentFlange, "设备法兰", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_flange(di));
        }
        if ribbon_large_btn(ui, CadIcon::Gasket, "垫片", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_gasket(di));
        }
        if ribbon_large_btn(ui, CadIcon::Tubesheet, "固定管板", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_tubesheet(di));
        }
    });
    ribbon_group(ui, "支承与特种防腐", |ui| {
        if ribbon_large_btn(ui, CadIcon::Skirt, "裙座", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_skirt(di));
        }
        if ribbon_large_btn(ui, CadIcon::Lining, "特种内衬", false, None).clicked() {
            app.show_inspector_panel = true;
            app.inspector_tab = InspectorTab::LiningQuote;
            app.engine.status_message = "请在右侧「内衬与报价」页签选择 PTFE/PFA/PO/衬胶/玻璃鳞片".to_string();
        }
        if ribbon_large_btn(ui, CadIcon::OrientationFlip, "立/卧转换", false, None).clicked() {
            let ap_idx = crate::dialogs::resolve_active_assembly_index(app);
            app.engine
                .dispatch(EngineCommand::ToggleOrientation { assembly_index: ap_idx });
        }
    });
}

fn render_tab_attachments(app: &mut PvStudioApp, ui: &mut Ui) {
    let di = app.suggested_diameter_mm();
    ribbon_group(ui, "接管与人孔", |ui| {
        if ribbon_large_btn(ui, CadIcon::Nozzle, "工艺接管", false, None).clicked() {
            let dlg = ActiveDialog::new_nozzle_smart(app, false);
            app.open_new_dialog(dlg);
        }
        if ribbon_large_btn(ui, CadIcon::Manhole, "法兰人孔", false, None).clicked() {
            let dlg = ActiveDialog::new_nozzle_smart(app, true);
            app.open_new_dialog(dlg);
        }
        if ribbon_large_btn(ui, CadIcon::BatchNozzle, "批量管口", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_batch_nozzles(di));
        }
        // SEC-21：管口表双向驱动（提取 → 编辑 → 回写并驱动图纸）
        if ribbon_large_btn(ui, CadIcon::NozzleText, "管口表联动", false, None).clicked() {
            let dlg = app
                .engine
                .current()
                .map(|tab| ActiveDialog::new_nozzle_schedule_editor(&tab.doc))
                .unwrap_or_else(|| {
                    ActiveDialog::new_nozzle_schedule_editor(&pv_model::presets::empty_document(0))
                });
            app.open_new_dialog(dlg);
        }
    });
    ribbon_group(ui, "支座与加强", |ui| {
        if ribbon_large_btn(ui, CadIcon::Saddle, "卧式鞍座", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_saddle(di));
        }
        if ribbon_large_btn(ui, CadIcon::SupportLug, "立式耳座", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_support_lug());
        }
        if ribbon_large_btn(ui, CadIcon::StiffeningRing, "外加强圈", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_stiffening_ring());
        }
        ribbon_stacked_col(ui, 96.0, |ui| {
            let btn_sz = egui::vec2(96.0, 17.0);
            if ui
                .add(egui::Button::new(RichText::new("A/C 支腿...").size(11.0)).min_size(btn_sz))
                .clicked()
            {
                app.open_new_dialog(ActiveDialog::new_support_leg());
            }
            if ui
                .add(egui::Button::new(RichText::new("支承式支座...").size(11.0)).min_size(btn_sz))
                .clicked()
            {
                app.open_new_dialog(ActiveDialog::new_bracket_support());
            }
            if ui
                .add(egui::Button::new(RichText::new("保温支承圈...").size(11.0)).min_size(btn_sz))
                .clicked()
            {
                app.open_new_dialog(ActiveDialog::new_insulation_support_ring());
            }
        });
    });
    ribbon_group(ui, "仪表/内件与搅拌", |ui| {
        if ribbon_large_btn(ui, CadIcon::SightGlass, "视镜", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_sight_glass(di));
        }
        if ribbon_large_btn(ui, CadIcon::TowerInternal, "塔盘/填料", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_tower_internal(di));
        }
        ribbon_stacked_col(ui, 98.0, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.spacing_mut().button_padding = egui::vec2(6.0, 3.0);
            ui.add_space(3.0);
            ui.menu_button(RichText::new("手孔与仪表 >").size(11.0), |ui| {
                if ui.button("快开手孔 (HG/T 21528)...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_handhole(di));
                    ui.close();
                }
                if ui.button("磁翻板 / 玻璃板液位计...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_level_gauge(di));
                    ui.close();
                }
                if ui.button("铭牌座与静电接地极...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_nameplate_and_ground());
                    ui.close();
                }
            });
            ui.menu_button(RichText::new("内件与夹套 >").size(11.0), |ui| {
                if ui.button("入口防冲板 / 破涡器...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_internal_baffle());
                    ui.close();
                }
                if ui.button("顶置搅拌器总成...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_agitator(di));
                    ui.close();
                }
                if ui.button("整体夹套 / 外半管盘管...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_external_jacket());
                    ui.close();
                }
            });
        });
    });
    ribbon_group(ui, "吊装与安全防腐", |ui| {
        if ribbon_large_btn(ui, CadIcon::LiftingLug, "吊耳/轴耳", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_lifting_lug());
        }
        ribbon_stacked_col(ui, 108.0, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.spacing_mut().button_padding = egui::vec2(6.0, 3.0);
            ui.add_space(3.0);
            ui.menu_button(RichText::new("安全泄放/排净 >").size(11.0), |ui| {
                if ui.button("安全阀 / 爆破片...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_safety_relief(di));
                    ui.close();
                }
                if ui.button("呼吸阀 + 阻火器...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_breather_arrestor(di));
                    ui.close();
                }
                if ui.button("排净口 / 放空口 / 虹吸弯管...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_drain_vent(di));
                    ui.close();
                }
            });
            if ui
                .add(
                    egui::Button::new(RichText::new("牺牲阳极块...").size(11.0))
                        .min_size(egui::vec2(108.0, 22.0)),
                )
                .clicked()
            {
                app.open_new_dialog(ActiveDialog::new_cathodic_anode());
            }
        });
    });
}

/// Ribbon 组内紧凑纵向小按钮列：锁定最小宽度与单行不折行，防止在 `ribbon_group` 的 0 宽初始行中被挤成竖排单字
fn ribbon_stacked_col(ui: &mut Ui, width: f32, add_contents: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 56.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_min_width(width);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            ui.spacing_mut().button_padding = egui::vec2(6.0, 1.0);
            add_contents(ui);
        },
    );
}

fn render_tab_heat_exchanger(app: &mut PvStudioApp, ui: &mut Ui) {
    ribbon_group(ui, "管壳换热器核心", |ui| {
        if ribbon_large_btn(ui, CadIcon::TubeLayout2d, "2D交互布管", false, None).clicked() {
            let existing = app.engine.current().and_then(|tab| {
                tab.selected_node
                    .and_then(|id| tab.doc.find_attachment(id))
                    .filter(|att| matches!(att.kind, pv_model::AttachmentKind::TubeBundle { .. }))
                    .or_else(|| {
                        tab.doc
                            .assemblies
                            .iter()
                            .flat_map(|a| a.main_chain.iter())
                            .flat_map(|m| m.attachments.iter())
                            .find(|att| matches!(att.kind, pv_model::AttachmentKind::TubeBundle { .. }))
                    })
                    .and_then(ActiveDialog::from_attachment)
            });
            app.active_dialog = Some(existing.unwrap_or_else(|| {
                ActiveDialog::new_tube_layout(app.suggested_diameter_mm())
            }));
        }
        if ribbon_large_btn(ui, CadIcon::TubeBundle, "3E-128示例", false, None).clicked() {
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "3e128".to_string(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::TubeStress20k, "2万管压测", false, None).clicked() {
            app.engine.dispatch(EngineCommand::ToggleStressTubeBundle);
        }
        if ribbon_large_btn(ui, CadIcon::Explode, "抽芯爆炸", false, None).clicked() {
            if let Some(tab) = app.engine.current_mut() {
                let pulling = tab.viewport.bundle_pull_factor <= 0.1;
                tab.viewport.bundle_pull_factor = if pulling { 0.85 } else { 0.0 };
                if pulling {
                    tab.viewport.display_mode = DisplayMode::XrayShell;
                }
            }
        }
    });
    ribbon_group(ui, "进阶换热器", |ui| {
        if ribbon_large_btn(ui, CadIcon::UTubeHx, "U形管向导", false, None).clicked() {
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "e205".to_string(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::FloatingHeadHx, "浮头/填料函", false, None).clicked() {
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "aes".to_string(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::WoundHx, "绕管换热器", false, None).clicked() {
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "wound".to_string(),
            });
            app.engine.dispatch(EngineCommand::RunWoundTubeCalc {
                shell_inner_diameter_mm: 1600.0,
                bundle_height_mm: 6500.0,
            });
        }
    });
}

fn render_tab_ladder(app: &mut PvStudioApp, ui: &mut Ui) {
    ribbon_group(ui, "塔器与卧式梯子平台 (HG/T 21543)", |ui| {
        if ribbon_large_btn(ui, CadIcon::TowerPlatform, "塔器平台", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_platform(false));
        }
        if ribbon_large_btn(ui, CadIcon::HorizPlatform, "卧式平台", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_platform(true));
        }
        if ribbon_large_btn(ui, CadIcon::StraightLadder, "直梯", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_ladder(false));
        }
        if ribbon_large_btn(ui, CadIcon::LadderPlatform, "盘梯", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_ladder(true));
        }
        if ribbon_large_btn(ui, CadIcon::BatchPlatforms, "批量20层", false, None).clicked() {
            if let Some(pid) = find_target_main_id(app) {
                app.engine.dispatch(EngineCommand::BatchAddTowerPlatforms {
                    parent_main_id: pid,
                    levels: 20,
                    start_elevation_mm: 3200.0,
                    spacing_mm: 4000.0,
                    width_mm: 900.0,
                });
            }
        }
    });
}

fn render_tab_silo(app: &mut PvStudioApp, ui: &mut Ui) {
    let di = app.suggested_diameter_mm().max(3000.0);
    ribbon_group(ui, "工业散料料仓 (Janssen)", |ui| {
        if ribbon_large_btn(ui, CadIcon::Silo, "200m³模板", false, None).clicked() {
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "silo".to_string(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::Cylinder, "料仓仓壁", false, None).clicked() {
            let mut dlg = ActiveDialog::new_cylinder(di);
            if let ActiveDialog::Cylinder { name, length_mm, thickness_mm, .. } = &mut dlg {
                *name = "料仓仓壁".to_string();
                *length_mm = 6000.0;
                *thickness_mm = 8.0;
            }
            app.open_new_dialog(dlg);
        }
        if ribbon_large_btn(ui, CadIcon::Cone, "锥斗卸料", false, None).clicked() {
            let mut dlg = ActiveDialog::new_cone(di);
            if let ActiveDialog::Cone { name, d1_mm, d2_mm, thickness_mm, length_mm, .. } = &mut dlg {
                *name = "卸料锥斗".to_string();
                *d1_mm = 500.0;
                *d2_mm = di;
                *thickness_mm = 10.0;
                *length_mm = (di * 0.72).max(1800.0);
            }
            app.open_new_dialog(dlg);
        }
        if ribbon_large_btn(ui, CadIcon::Skirt, "支承裙座", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_skirt(di));
        }
        if ribbon_large_btn(ui, CadIcon::CalcTool, "料仓计算", false, None).clicked() {
            let mut inp = pv_engine::SiloDetailedInput::default();
            inp.base.diameter_mm = di;
            app.open_new_dialog(ActiveDialog::SiloCalc {
                tab: 0,
                input: inp,
                synced_from_model: false,
            });
        }
    });
}

fn render_tab_storage_tank(app: &mut PvStudioApp, ui: &mut Ui) {
    let di = app.suggested_diameter_mm().max(3000.0);
    ribbon_group(ui, "立式常压储罐 (GB 50341)", |ui| {
        if ribbon_large_btn(ui, CadIcon::StorageTank, "500m³模板", false, None).clicked() {
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "tank".to_string(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::TankBottom, "罐底板", false, None).clicked() {
            app.engine.dispatch(EngineCommand::AppendMainComponent {
                assembly_index: crate::dialogs::resolve_active_assembly_index(app),
                name: "罐底板".to_string(),
                material: "Q235B".to_string(),
                kind: pv_model::MainComponentKind::TankBottom {
                    diameter_mm: di + 100.0,
                    plate_thickness_mm: 8.0,
                    annular_ring_thickness_mm: 10.0,
                    slope_ratio: 0.015,
                },
                visual: pv_model::PartVisual::rgb(112, 134, 158),
            });
        }
        if ribbon_large_btn(ui, CadIcon::Cylinder, "罐壁圈板", false, None).clicked() {
            let mut dlg = ActiveDialog::new_cylinder(di);
            if let ActiveDialog::Cylinder { name, material, length_mm, thickness_mm, .. } = &mut dlg {
                *name = "罐壁圈板".to_string();
                *material = "Q235B".to_string();
                *length_mm = 2000.0;
                *thickness_mm = 8.0;
            }
            app.open_new_dialog(dlg);
        }
        if ribbon_large_btn(ui, CadIcon::TankRoof, "自支撑拱顶", false, None).clicked() {
            app.engine.dispatch(EngineCommand::AppendMainComponent {
                assembly_index: crate::dialogs::resolve_active_assembly_index(app),
                name: "自支撑拱顶".to_string(),
                material: "Q235B".to_string(),
                kind: pv_model::MainComponentKind::TankRoof {
                    diameter_mm: di,
                    thickness_mm: 6.0,
                    roof_kind: pv_model::TankRoofKind::Dome,
                    rise_height_mm: (di * 0.13).max(400.0),
                },
                visual: pv_model::PartVisual::rgb(198, 212, 226),
            });
        }
        if ribbon_large_btn(ui, CadIcon::StrengthCalc, "GB50341计算", false, None).clicked() {
            app.engine.dispatch(EngineCommand::RunStorageTankCalc {
                diameter_mm: di,
                total_height_mm: 8000.0,
            });
        }
    });
}

/// 严格 1:1 复刻高惠 V2.1 官方截图中的 `球罐` Ribbon 页签分组与 7 个按钮
fn render_tab_spherical_tank(app: &mut PvStudioApp, ui: &mut Ui) {
    let di = app.suggested_diameter_mm().max(6000.0);
    ribbon_group(ui, "主构件", |ui| {
        if ribbon_large_btn(ui, CadIcon::SpherePetal, "球壳板", false, None).clicked() {
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "sphere".to_string(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::SphereColumn, "赤道支柱", false, None).clicked() {
            if let Some(pid) = find_target_main_id(app) {
                app.engine.dispatch(EngineCommand::AttachToMain {
                    parent_main_id: pid,
                    name: "赤道支柱×8".to_string(),
                    material: "Q345R".to_string(),
                    kind: pv_model::AttachmentKind::SphereColumns {
                        count: 8,
                        column_od_mm: 480.0,
                        drop_height_mm: (di * 0.64).max(3600.0),
                    },
                    visual: pv_model::PartVisual::rgb(138, 184, 62),
                });
            }
        }
    });
    ribbon_group(ui, "附属件", |ui| {
        if ribbon_large_btn(ui, CadIcon::LadderPlatform, "球罐盘梯", false, None).clicked() {
            if let Some(pid) = find_target_main_id(app) {
                app.engine.dispatch(EngineCommand::AttachToMain {
                    parent_main_id: pid,
                    name: "球罐盘梯".to_string(),
                    material: "Q235B".to_string(),
                    kind: pv_model::AttachmentKind::Ladder {
                        start_elevation_mm: 0.0,
                        end_elevation_mm: di,
                        angle_deg: 210.0,
                        width_mm: 750.0,
                        is_spiral: true,
                        has_safety_cage: false,
                    },
                    visual: pv_model::PartVisual::rgb(232, 182, 48),
                });
            }
        }
        if ribbon_large_btn(ui, CadIcon::PreWeld, "预焊件", false, None).clicked() {
            if let Some(pid) = find_target_main_id(app) {
                app.engine.dispatch(EngineCommand::AttachToMain {
                    parent_main_id: pid,
                    name: "保温预焊件组".to_string(),
                    material: "Q345R".to_string(),
                    kind: pv_model::AttachmentKind::PreWeldClip {
                        count: 12,
                        latitude_deg: 25.0,
                        clip_width_mm: 180.0,
                        clip_height_mm: 140.0,
                    },
                    visual: pv_model::PartVisual::rgb(218, 152, 58),
                });
            }
        }
        if ribbon_large_btn(ui, CadIcon::PreWeldBatch, "批量预焊件", false, None).clicked() {
            if let Some(pid) = find_target_main_id(app) {
                let cmds: Vec<EngineCommand> = [("上温带预焊件×16", 35.0), ("下温带预焊件×16", -35.0)]
                    .into_iter()
                    .map(|(label, lat)| EngineCommand::AttachToMain {
                        parent_main_id: pid,
                        name: label.to_string(),
                        material: "Q345R".to_string(),
                        kind: pv_model::AttachmentKind::PreWeldClip {
                            count: 16,
                            latitude_deg: lat,
                            clip_width_mm: 160.0,
                            clip_height_mm: 120.0,
                        },
                        visual: pv_model::PartVisual::rgb(228, 134, 52),
                    })
                    .collect();
                app.engine.dispatch(EngineCommand::BatchTransaction {
                    label: "批量挂载上下温带预焊件".to_string(),
                    commands: cmds,
                });
            }
        }
    });
    ribbon_group(ui, "计算工具 (GB/T 12337)", |ui| {
        if ribbon_large_btn(ui, CadIcon::PetalSize, "瓜瓣尺寸", false, None).clicked() {
            let p = app
                .engine
                .current()
                .map(|t| t.doc.meta.design_pressure_a_mpa.max(1.0))
                .unwrap_or(2.16);
            app.engine.dispatch(EngineCommand::RunSphereTankCalc {
                inner_diameter_mm: di,
                design_pressure_mpa: p,
                band_count: 5,
            });
        }
        if ribbon_large_btn(ui, CadIcon::CalcTool, "球罐计算", false, None).clicked() {
            let p = app
                .engine
                .current()
                .map(|t| t.doc.meta.design_pressure_a_mpa.max(1.0))
                .unwrap_or(2.16);
            app.engine.dispatch(EngineCommand::RunSphereTankCalc {
                inner_diameter_mm: di,
                design_pressure_mpa: p,
                band_count: 3,
            });
        }
    });
}

fn render_tab_export(app: &mut PvStudioApp, ui: &mut Ui) {
    ribbon_group(ui, "数字化交付与工程图", |ui| {
        if ribbon_large_btn(ui, CadIcon::ExportStep, "STEP导出", false, None).clicked() {
            let tag = app
                .engine
                .current()
                .map(|t| t.doc.meta.equipment_tag.clone())
                .unwrap_or_else(|| "vessel".to_string());
            app.engine.dispatch(EngineCommand::ExportStep {
                path: format!("output/{tag}.stp"),
                options: pv_engine::StepExportOptions::default(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::ExportStep, "简化STEP", false, None)
            .on_hover_text("配管提资精简 STEP（省略内部换热管与折流板，体积极小）")
            .clicked()
        {
            let tag = app
                .engine
                .current()
                .map(|t| t.doc.meta.equipment_tag.clone())
                .unwrap_or_else(|| "vessel".to_string());
            app.engine.dispatch(EngineCommand::ExportStep {
                path: format!("output/{tag}_简化提资.stp"),
                options: pv_engine::StepExportOptions {
                    mode: pv_engine::StepExportMode::PipingSimplified,
                    ..Default::default()
                },
            });
        }
        if ribbon_large_btn(ui, CadIcon::SaveAs, "导出.ghpv", false, None).clicked() {
            let tag = app
                .engine
                .current()
                .map(|t| t.doc.meta.equipment_tag.clone())
                .unwrap_or_else(|| "vessel".to_string());
            app.engine.dispatch(EngineCommand::ExportGhpv {
                path: format!("output/{tag}.ghpv"),
            });
        }
        if ribbon_large_btn(ui, CadIcon::DxfPreview, "2D图预览", false, None).clicked() {
            app.open_dxf_preview_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::ExportDxf, "2D施工图", false, None).clicked() {
            let tag = app
                .engine
                .current()
                .map(|t| t.doc.meta.equipment_tag.clone())
                .unwrap_or_else(|| "vessel".to_string());
            app.engine.dispatch(EngineCommand::ExportDxf {
                path: format!("output/{tag}.dxf"),
                options: pv_engine::DxfExportOptions::default(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::ExportDxf, "环纵焊缝展开", false, None).clicked() {
            app.open_fab_unfold_preview_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::ExportDxf, "可见轮廓DXF", false, None)
            .on_hover_text("导出当前 3D 可见构件的正交投影轮廓 DXF（可先隔离/隐藏构件，对齐高惠 §3.9）")
            .clicked()
        {
            app.trigger_registered_command("export.visible_projection_dxf");
        }
        if ribbon_large_btn(ui, CadIcon::FeaMesh, "有限元FEA", false, None).clicked() {
            let tag = app
                .engine
                .current()
                .map(|t| t.doc.meta.equipment_tag.clone())
                .unwrap_or_else(|| "vessel".to_string());
            app.engine.dispatch(EngineCommand::ExportFeaInp {
                path: format!("output/{tag}_midsurface.inp"),
                options: pv_engine::FeaExportOptions::default(),
            });
        }
        // SEC-27：SW6-2011 力学计算数据桥（JSON 中转导出 + 计算书核对）
        if ribbon_large_btn(ui, CadIcon::ExportDxf, "SW6数据桥", false, None).clicked() {
            let tag = app
                .engine
                .current()
                .map(|t| t.doc.meta.equipment_tag.clone())
                .unwrap_or_else(|| "vessel".to_string());
            app.engine.dispatch(EngineCommand::ExportSw6Transfer {
                path: format!("output/{tag}_sw6_transfer.json"),
            });
        }
        if ribbon_large_btn(ui, CadIcon::Settings, "SW6核对单", false, None).clicked() {
            let tag = app
                .engine
                .current()
                .map(|t| t.doc.meta.equipment_tag.clone())
                .unwrap_or_else(|| "vessel".to_string());
            app.engine.dispatch(EngineCommand::CrossCheckSw6 {
                sw6_json_path: format!("output/{tag}_sw6_calc_result.json"),
            });
        }
        if ribbon_large_btn(ui, CadIcon::Settings, "导出配置", false, None).clicked() {
            app.open_export_config_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::DeliveryBundle, "一键交付包", false, None).clicked() {
            app.trigger_registered_command("export.delivery_bundle");
        }
        if ribbon_large_btn(ui, CadIcon::WorkshopMode, "View交付包", false, None).clicked() {
            app.trigger_registered_command("export.html_delivery");
        }
    });
    ribbon_group(ui, "清单、报价与工艺", |ui| {
        if ribbon_large_btn(ui, CadIcon::BomExcel, "材料BOM", false, None).clicked() {
            app.open_bom_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::QuotePrice, "14列报价", false, None).clicked() {
            app.open_quote14_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::CappCard, "工艺过程卡", false, None).clicked() {
            app.open_capp_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::StrengthCalc, "强度计算书", false, None).clicked() {
            app.open_strength_calc_dialog();
        }
    });
    ribbon_group(ui, "配管接口与检验", |ui| {
        if ribbon_large_btn(ui, CadIcon::ServerSync, "PDMS/E3D", false, None).clicked() {
            let tag = app
                .engine
                .current()
                .map(|t| t.doc.meta.equipment_tag.clone())
                .unwrap_or_else(|| "vessel".to_string());
            app.engine.dispatch(EngineCommand::ExportPdmsMacro {
                path: format!("output/{tag}.mac"),
                options: pv_engine::PdmsExportOptions::default(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::BatchNozzle, "管口提资CSV", false, None)
            .on_hover_text("导出供 SP3D / PDMS / 管道专业对接的完整管口提资表 CSV（对齐高惠 §3.9）")
            .clicked()
        {
            app.trigger_registered_command("export.nozzle_data_csv");
        }
        if ribbon_large_btn(ui, CadIcon::ClashCheck, "干涉净距", false, None).clicked() {
            app.active_dialog = Some(ActiveDialog::ClashReport);
        }
    });
}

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

fn find_target_main_id(app: &mut PvStudioApp) -> Option<u64> {
    let tab = app.engine.current()?;
    if let Some(sel) = tab.selected_node
        && tab.doc.find_main(sel).is_some()
    {
        return Some(sel);
    }
    let fallback = tab
        .doc
        .assemblies
        .first()
        .and_then(|a| a.main_chain.iter().find(|m| matches!(m.kind, pv_model::MainComponentKind::Cylinder { .. })))
        .or_else(|| tab.doc.assemblies.first().and_then(|a| a.main_chain.first()))
        .map(|m| m.id);
    if fallback.is_none() {
        app.engine.status_message = "请先至少添加一个主构件（如筒体），再挂载附属件".to_string();
    }
    fallback
}
