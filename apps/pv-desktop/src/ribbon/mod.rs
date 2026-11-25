//! 1:1 GHPV V2.1 顶栏：菜单栏(居中标题) + 独立QAT快速访问栏 + 模式切换胶囊 + 完整 9 大 Ribbon 页签 + 纯图标视口快捷工具条

mod tabs;
mod viewport_bar;

pub use viewport_bar::show_viewport_toolbar;

use crate::PvStudioApp;
use crate::dialogs::ActiveDialog;
use crate::inspector_panel::InspectorTab;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_model::WorkMode;
use pv_ui_kit::icons::CadIcon;
use pv_ui_kit::{theme, toolbar_icon_btn};
use pv_viewport::{DisplayMode, StandardView};
use tabs::{
    render_tab_attachments, render_tab_export, render_tab_heat_exchanger, render_tab_ladder,
    render_tab_main_parts, render_tab_silo, render_tab_spherical_tank, render_tab_start,
    render_tab_storage_tank,
};

/// 9 大 GHPV V2.1 Ribbon 主页签（仅属于 L5 桌面 UI 宿主，不泄漏至 L4 `pv-engine`）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RibbonTab {
    /// 开始
    Start,
    /// 主构件
    #[default]
    MainParts,
    /// 附属件
    Attachments,
    /// 换热器
    HeatExchanger,
    /// 梯子平台
    LadderPlatform,
    /// 料仓
    Silo,
    /// 储罐
    StorageTank,
    /// 球罐
    SphericalTank,
    /// 输出
    Export,
}

impl RibbonTab {
    /// 全部 9 大页签（严格 1:1 复刻 GHPV V2.1 截图顺序）
    pub const ALL: [Self; 9] = [
        Self::Start,
        Self::MainParts,
        Self::Attachments,
        Self::HeatExchanger,
        Self::LadderPlatform,
        Self::Silo,
        Self::StorageTank,
        Self::SphericalTank,
        Self::Export,
    ];

    /// 中文页签名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Start => "开始",
            Self::MainParts => "主构件",
            Self::Attachments => "附属件",
            Self::HeatExchanger => "换热器",
            Self::LadderPlatform => "梯子平台",
            Self::Silo => "料仓",
            Self::StorageTank => "储罐",
            Self::SphericalTank => "球罐",
            Self::Export => "输出",
        }
    }
}

/// 绘制通栏水平分割底线（避免 egui Frame 仅按子控件宽度绘制半截边框）
pub(super) fn draw_row_bottom_line(ui: &Ui, rect: egui::Rect, color: Color32) {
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
                        if ui.button("保存当前文档 (Ctrl+S)").clicked() {
                            let _ = app.quick_save_current_document();
                            ui.close();
                        }
                        if ui.button("导入 / 保存本地项目 (.pvdoc / .ghpv)...").clicked() {
                            app.open_project_file_io_dialog();
                            ui.close();
                        }
                        if ui.button("批量建模（设备一览表 .xlsx/.csv 或条件文件）...").clicked() {
                            app.show_inspector_panel = true;
                            app.inspector_tab = InspectorTab::AiModeling;
                            app.ai_modeling.show_attach_bar = true;
                            app.engine.status_message =
                                "请在右侧 AI 建模栏点击「浏览」选取设备一览表 (.xlsx/.csv) 或直接拖入条件文件夹".to_string();
                            ui.close();
                        }
                        if !app.recent_files.is_empty() {
                            let recents = app.recent_files.clone();
                            ui.menu_button("最近打开 >", |ui| {
                                for rpath in &recents {
                                    let label = std::path::Path::new(rpath)
                                        .file_name()
                                        .and_then(|n| n.to_str())
                                        .unwrap_or(rpath);
                                    if ui.button(label).on_hover_text(rpath).clicked() {
                                        let _ = crate::project_dialogs::open_or_route_local_file(app, rpath);
                                        ui.close();
                                    }
                                }
                            });
                        }
                        if ui.button("导出兼容模型 (.ghpv)").clicked() {
                            let tag = app
                                .engine
                                .current()
                                .map(|t| t.doc.meta.equipment_tag.clone())
                                .unwrap_or_else(|| "vessel".to_string());
                            let path = app.export_file_path(&format!("{tag}.ghpv"));
                            app.engine.dispatch(EngineCommand::ExportGhpv { path });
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
                                app.request_delete_node(id);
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
                    let _ = app.quick_save_current_document();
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
                        app.request_delete_node(node_id);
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
