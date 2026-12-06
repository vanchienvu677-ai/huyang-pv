//! 顶部 7 项一级菜单（文件 / 编辑 / 视图 / 元件 / 校核与工具 / 设置 / 帮助）与三端共享右键附属件菜单

use crate::PvStudioApp;
use crate::dialogs::ActiveDialog;
use crate::inspector_panel::InspectorTab;
use egui::{RichText, Ui};
use pv_engine::EngineCommand;
use pv_ui_kit::theme;
use pv_viewport::{DisplayMode, StandardView};

/// 平台化快捷键提示：macOS 使用 ⌘/⇧ 符号，其余平台使用 Ctrl/Shift。
pub(super) fn shortcut_label(keys: &str) -> String {
    #[cfg(target_os = "macos")]
    {
        format!("⌘{}", keys.replace("Shift+", "⇧").replace("Alt+", "⌥"))
    }
    #[cfg(not(target_os = "macos"))]
    {
        format!("Ctrl+{keys}")
    }
}

/// 供 3D 视口右键与左树右键共用的 6 分组附属件添加菜单
pub(crate) fn render_shared_attachment_submenu(
    app: &PvStudioApp,
    ui: &mut Ui,
    mc_di: f64,
) -> Option<ActiveDialog> {
    let di = mc_di.max(300.0);
    let mut chosen: Option<ActiveDialog> = None;

    ui.menu_button("接管与开孔", |ui| {
        if ui.button("工艺接管...").clicked() {
            chosen = Some(ActiveDialog::new_nozzle_smart(app, false));
            ui.close();
        }
        if ui.button("法兰人孔...").clicked() {
            chosen = Some(ActiveDialog::new_nozzle_smart(app, true));
            ui.close();
        }
        if ui.button("管口表管理工作台 (批量导入/CSV)...").clicked() {
            let doc = app
                .engine
                .current()
                .map(|t| t.doc.clone())
                .unwrap_or_else(|| pv_model::presets::empty_document(0));
            chosen = Some(ActiveDialog::new_nozzle_workbench(&doc, di, 1));
            ui.close();
        }
        if ui.button("快开手孔...").clicked() {
            chosen = Some(ActiveDialog::new_handhole(di));
            ui.close();
        }
        if ui.button("视镜...").clicked() {
            chosen = Some(ActiveDialog::new_sight_glass(di));
            ui.close();
        }
        if ui.button("排净 / 放空口...").clicked() {
            chosen = Some(ActiveDialog::new_drain_vent(di));
            ui.close();
        }
    });

    ui.menu_button("支座与加强", |ui| {
        if ui.button("卧式鞍座...").clicked() {
            chosen = Some(ActiveDialog::new_saddle(di));
            ui.close();
        }
        if ui.button("立式耳座...").clicked() {
            chosen = Some(ActiveDialog::new_support_lug());
            ui.close();
        }
        if ui.button("A/C 型支腿...").clicked() {
            chosen = Some(ActiveDialog::new_support_leg());
            ui.close();
        }
        if ui.button("支承式支座...").clicked() {
            chosen = Some(ActiveDialog::new_bracket_support());
            ui.close();
        }
        ui.separator();
        if ui.button("外压加强圈...").clicked() {
            chosen = Some(ActiveDialog::new_stiffening_ring());
            ui.close();
        }
        if ui.button("保温支承圈...").clicked() {
            chosen = Some(ActiveDialog::new_insulation_support_ring());
            ui.close();
        }
        if ui.button("吊耳 / 轴耳...").clicked() {
            chosen = Some(ActiveDialog::new_lifting_lug());
            ui.close();
        }
    });

    ui.menu_button("内件与仪表", |ui| {
        if ui.button("塔盘 / 填料 / 除沫器...").clicked() {
            chosen = Some(ActiveDialog::new_tower_internal(di));
            ui.close();
        }
        if ui.button("防冲板 / 破涡器...").clicked() {
            chosen = Some(ActiveDialog::new_internal_baffle());
            ui.close();
        }
        if ui.button("顶置搅拌器...").clicked() {
            chosen = Some(ActiveDialog::new_agitator(di));
            ui.close();
        }
        if ui.button("夹套 / 外半管盘管...").clicked() {
            chosen = Some(ActiveDialog::new_external_jacket());
            ui.close();
        }
        if ui.button("螺旋破风板...").clicked() {
            chosen = Some(ActiveDialog::new_helical_strake());
            ui.close();
        }
        ui.separator();
        if ui.button("磁翻板 / 玻璃板液位计...").clicked() {
            chosen = Some(ActiveDialog::new_level_gauge(di));
            ui.close();
        }
        if ui.button("铭牌支架 (TSG 21)...").clicked() {
            chosen = Some(ActiveDialog::new_nameplate_bracket());
            ui.close();
        }
        if ui.button("静电接地板 (SH/T 3097)...").clicked() {
            chosen = Some(ActiveDialog::new_ground_lug());
            ui.close();
        }
        if ui.button("铭牌座与接地极(旧档兼容)...").clicked() {
            chosen = Some(ActiveDialog::new_nameplate_and_ground());
            ui.close();
        }
    });

    ui.menu_button("安全与防腐", |ui| {
        if ui.button("安全阀 / 爆破片...").clicked() {
            chosen = Some(ActiveDialog::new_safety_relief(di));
            ui.close();
        }
        if ui.button("呼吸阀 + 阻火器...").clicked() {
            chosen = Some(ActiveDialog::new_breather_arrestor(di));
            ui.close();
        }
        if ui.button("牺牲阳极块组...").clicked() {
            chosen = Some(ActiveDialog::new_cathodic_anode());
            ui.close();
        }
    });

    ui.menu_button("梯子与平台", |ui| {
        if ui.button("塔器操作平台...").clicked() {
            chosen = Some(ActiveDialog::new_platform(false));
            ui.close();
        }
        if ui.button("卧式容器平台...").clicked() {
            chosen = Some(ActiveDialog::new_platform(true));
            ui.close();
        }
        if ui.button("钢直梯...").clicked() {
            chosen = Some(ActiveDialog::new_ladder(false));
            ui.close();
        }
        if ui.button("螺旋盘梯...").clicked() {
            chosen = Some(ActiveDialog::new_ladder(true));
            ui.close();
        }
        if ui.button("球罐 / 外壁预焊件组...").clicked() {
            chosen = Some(ActiveDialog::new_pre_weld_clip());
            ui.close();
        }
    });

    ui.menu_button("非标与外购", |ui| {
        if ui.button("自定义非标部件 / 外购件...").clicked() {
            chosen = Some(ActiveDialog::new_custom_part(di));
            ui.close();
        }
    });

    chosen
}

/// 渲染顶部 7 项一级菜单（文件 / 编辑 / 视图 / 元件 / 校核与工具 / 设置 / 帮助）
pub(super) fn show_top_menu_bar(app: &mut PvStudioApp, ui: &mut Ui) {
    let can_edit = app.ui_work_mode() != crate::review_mode::UiWorkMode::Review;
    let has_sel = app.engine.current().and_then(|t| t.selected_node).is_some();
    let has_main = app
        .engine
        .current()
        .is_some_and(|t| t.doc.assemblies.iter().any(|ap| !ap.main_chain.is_empty()));
    let di = app.suggested_diameter_mm();

    // 1. 文件
    ui.menu_button("文件", |ui| {
        if ui.button("设备建模向导...").clicked() {
            app.open_active_dialog(ActiveDialog::EquipmentWizard(
                pv_engine::EquipmentWizardSpec::default(),
            ));
            ui.close();
        }
        if ui
            .button(format!("新建空白文档 ({})", shortcut_label("N")))
            .clicked()
        {
            app.dispatch_core_command(EngineCommand::NewEmptyDocument);
            ui.close();
        }
        if ui
            .button(format!("打开文件 ({})...", shortcut_label("O")))
            .clicked()
        {
            app.trigger_native_open_project(ui.ctx());
            ui.close();
        }
        if ui.button("打开文件夹并扫描...").clicked() {
            app.trigger_native_open_folder_dialog(ui.ctx());
            ui.close();
        }
        let recents = app.io.recent_files.clone();
        ui.menu_button("最近打开", |ui| {
            if recents.is_empty() {
                ui.add_enabled(false, egui::Button::new("暂无记录"));
            } else {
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
                ui.separator();
                if ui.button("清空最近打开记录").clicked() {
                    crate::project_dialogs::clear_recent_files(&mut app.io.recent_files);
                    ui.close();
                }
            }
        });
        ui.menu_button("打开内置示例", |ui| {
            for (key, lbl) in super::DEMO_EQUIPMENT_PRESETS {
                if ui.button(lbl).clicked() {
                    app.dispatch_core_command(EngineCommand::OpenPreset {
                        key: key.to_string(),
                    });
                    ui.close();
                }
            }
        });
        ui.separator();
        if ui
            .button(format!("保存当前文档 ({})", shortcut_label("S")))
            .clicked()
        {
            let _ = app.quick_save_current_document(ui.ctx());
            ui.close();
        }
        if ui
            .button(format!(
                "另存为 (.pvdoc) ({})...",
                shortcut_label("Shift+S")
            ))
            .clicked()
        {
            app.trigger_native_save_pvdoc(ui.ctx());
            ui.close();
        }
        if ui.button("工作区与参考底模...").clicked() {
            app.open_project_file_io_dialog();
            ui.close();
        }
        if ui.button("导出工程文件 (DXF / STEP / 交付包)...").clicked() {
            app.open_export_config_dialog();
            ui.close();
        }
        if ui.button("导出兼容归档包 (.ghpv)...").clicked() {
            app.trigger_native_export_ghpv(ui.ctx());
            ui.close();
        }
        ui.separator();
        if ui.button("导入参考底模 (.stl / .obj)...").clicked() {
            app.trigger_native_import_reference_mesh(ui.ctx());
            ui.close();
        }
        if ui
            .button("批量建模（设备一览表 .xlsx/.xls/.pdf/.csv 或图片条件）...")
            .clicked()
        {
            app.ui.show_inspector_panel = true;
            app.ui.inspector_tab = InspectorTab::AiModeling;
            app.agent.ai_modeling.show_attach_bar = true;
            app.engine.status_message =
                "请在右侧 AI 建模栏点击「浏览」选取条件文件（支持 .pdf / 图片 OCR / .xls / .xlsx / .doc / .docx / .csv）"
                    .to_string();
            ui.close();
        }
        ui.separator();
        if ui.button("立即创建本地备份").clicked() {
            app.perform_backup_now(true);
            ui.close();
        }
        ui.checkbox(&mut app.io.auto_backup_enabled, "自动定时备份 (每 5 分钟)");
        ui.separator();
        if ui
            .add_enabled(
                app.engine.tabs.len() > 1,
                egui::Button::new(format!("关闭当前标签 ({})", shortcut_label("W"))),
            )
            .clicked()
        {
            app.request_close_tab(app.engine.active_tab);
            ui.close();
        }
    });

    // 2. 编辑
    ui.menu_button("编辑", |ui| {
        let (undo_depth, redo_depth) = app
            .engine
            .current()
            .map(|t| (t.undo_depth(), t.redo_depth()))
            .unwrap_or((0, 0));
        let undo_lbl = if undo_depth > 0 {
            format!("撤销 ({} · 剩余 {undo_depth} 步)", pv_engine::SHORTCUT_UNDO)
        } else {
            format!("撤销 ({})", pv_engine::SHORTCUT_UNDO)
        };
        if ui
            .add_enabled(can_edit && undo_depth > 0, egui::Button::new(undo_lbl))
            .clicked()
        {
            app.dispatch_core_command(EngineCommand::Undo);
            ui.close();
        }
        let redo_lbl = if redo_depth > 0 {
            format!("重做 ({} · 剩余 {redo_depth} 步)", pv_engine::SHORTCUT_REDO)
        } else {
            format!("重做 ({})", pv_engine::SHORTCUT_REDO)
        };
        if ui
            .add_enabled(can_edit && redo_depth > 0, egui::Button::new(redo_lbl))
            .clicked()
        {
            app.dispatch_core_command(EngineCommand::Redo);
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(
                can_edit && has_sel,
                egui::Button::new("编辑选中构件参数..."),
            )
            .clicked()
        {
            app.open_edit_dialog_for_selected();
            ui.close();
        }
        if ui
            .add_enabled(
                can_edit && has_sel,
                egui::Button::new(format!("复制选中构件 ({})", shortcut_label("D"))),
            )
            .clicked()
        {
            if let Some(id) = app.engine.current().and_then(|t| t.selected_node) {
                app.dispatch_core_command(EngineCommand::DuplicateNode { node_id: id });
            }
            ui.close();
        }
        if ui
            .add_enabled(can_edit && has_sel, egui::Button::new("删除选中构件 (Del)"))
            .clicked()
        {
            if let Some(id) = app.engine.current().and_then(|t| t.selected_node) {
                app.request_delete_node(id);
            }
            ui.close();
        }
        ui.separator();
        if ui
            .add_enabled(can_edit, egui::Button::new("立式 / 卧式姿态转换"))
            .clicked()
        {
            let ap_idx = crate::dialogs::resolve_active_assembly_index(app);
            app.dispatch_core_command(EngineCommand::ToggleOrientation {
                assembly_index: ap_idx,
            });
            ui.close();
        }
        if ui
            .add_enabled(can_edit, egui::Button::new("批量换材..."))
            .clicked()
        {
            app.trigger_registered_command(ui.ctx(), "edit.batch_material");
            ui.close();
        }
        if ui.button("液位与保温涂装...").clicked() {
            app.trigger_registered_command(ui.ctx(), "edit.batch_liquid_insulation");
            ui.close();
        }
        if ui
            .add_enabled(
                can_edit,
                egui::Button::new("管口表管理工作台 (总表联动)..."),
            )
            .clicked()
        {
            let di = app.suggested_diameter_mm();
            if let Some(tab) = app.engine.current() {
                let dlg = ActiveDialog::new_nozzle_workbench(&tab.doc, di, 0);
                app.open_new_dialog(dlg);
            }
            ui.close();
        }
        ui.separator();
        if ui.button("保存方案快照").clicked() {
            app.trigger_registered_command(ui.ctx(), "edit.checkpoint");
            ui.close();
        }
    });

    // 3. 视图
    ui.menu_button("视图", |ui| {
        ui.menu_button("标准视角", |ui| {
            for (sv, sc) in [
                (StandardView::Front, shortcut_label("1")),
                (StandardView::Back, shortcut_label("2")),
                (StandardView::Left, shortcut_label("3")),
                (StandardView::Right, shortcut_label("4")),
                (StandardView::Top, shortcut_label("5")),
                (StandardView::Bottom, shortcut_label("6")),
                (StandardView::Isometric, shortcut_label("7")),
            ] {
                if ui.button(format!("{} ({sc})", sv.label())).clicked() {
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
                tab.viewport.camera.orthographic = !tab.viewport.camera.orthographic;
                ui.close();
            }
        }
        ui.separator();
        if ui
            .button("剖视图 / 操作视图（右下停靠抽屉）...")
            .on_hover_text("展开右下角单层停靠抽屉：三向剖切、毫米定位、斜剖与剖切方案")
            .clicked()
        {
            InspectorTab::open_clip_drawer(app, ui.ctx());
            ui.close();
        }
        if ui.button("缩放适配全机 (F)").clicked() {
            app.engine.fit_current_view();
            ui.close();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("缩放到选中构件"))
            .clicked()
        {
            app.engine.fit_selected_node();
            ui.close();
        }
        if ui.button("切换壳体半透明 (X)").clicked() {
            app.engine.toggle_xray();
            ui.close();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("隐藏选中构件 (H)"))
            .clicked()
        {
            if let Some((sel_id, mut vis)) = app.engine.current().and_then(|t| {
                let id = t.selected_node?;
                let v = t
                    .doc
                    .find_main(id)
                    .map(|m| m.visual)
                    .or_else(|| t.doc.find_attachment(id).map(|a| a.visual))?;
                Some((id, v))
            }) {
                vis.visible = false;
                app.dispatch_core_command(EngineCommand::SetPartVisual {
                    node_id: sel_id,
                    visual: vis,
                });
            }
            ui.close();
        }
        if ui
            .add_enabled(has_sel, egui::Button::new("隔离显示选中构件"))
            .clicked()
        {
            if let Some(id) = app.engine.current().and_then(|t| t.selected_node) {
                app.dispatch_core_command(EngineCommand::IsolatePart { node_id: id });
            }
            ui.close();
        }
        if ui.button("恢复全部显示 (Shift+H)").clicked() {
            app.dispatch_core_command(EngineCommand::ShowAllParts);
            ui.close();
        }
        ui.separator();
        ui.menu_button("显示选项", |ui| {
            if let Some(tab) = app.engine.current_mut() {
                ui.checkbox(&mut tab.viewport.show_nozzle_labels, "显示 3D 管口符号");
                ui.checkbox(&mut tab.viewport.nozzle_label_pill, "管口符号胶囊标牌样式");
                ui.checkbox(&mut tab.viewport.show_cg_marker, "显示整机重心 (CG)");
                ui.checkbox(&mut tab.viewport.show_overall_dims, "显示整机外形尺寸");
                ui.checkbox(&mut tab.viewport.show_world_axes, "显示 3D 空间三轴基准线");
                ui.checkbox(&mut tab.viewport.show_fasteners_gaskets, "显示螺栓与垫片");
                ui.checkbox(&mut tab.viewport.show_review_notes, "显示审图批注气泡");
                ui.separator();
                ui.checkbox(
                    &mut tab.viewport.highlight_clashes,
                    "高亮干涉与安全净距告警构件",
                );
                let mut brep_on = pv_engine::brep_viewport_mode();
                if ui
                    .checkbox(&mut brep_on, "SolidCore 真布尔 B-Rep 实体视图")
                    .on_hover_text(
                        "全局启用 SolidCore B-Rep 布尔开孔裁剪、真马鞍形补强圈与实体精确重量校准",
                    )
                    .changed()
                {
                    pv_engine::set_brep_viewport_mode(brep_on);
                    tab.rebuild_scene();
                }
            }
        });
        let ref_cnt = app
            .engine
            .current()
            .map(|t| t.reference_meshes.len())
            .unwrap_or(0);
        ui.menu_button(format!("参考底模 ({ref_cnt})"), |ui| {
            if ui.button("显示 / 隐藏参考底模").clicked() {
                app.engine
                    .dispatch(EngineCommand::ToggleReferenceMeshesVisible);
                ui.close();
            }
            if ui
                .add_enabled(ref_cnt > 0, egui::Button::new("调整参考底模位姿..."))
                .on_hover_text("调整参考底模 XYZ 偏移与单位缩放（1×=毫米 / 1000×=米→毫米）")
                .clicked()
            {
                if let Some(pose_dlg) = app
                    .engine
                    .current()
                    .and_then(|t| t.reference_meshes.first())
                    .map(|layer| ActiveDialog::ReferenceMeshPose {
                        index: 0,
                        name: layer.name.clone(),
                        offset_mm: layer.offset_mm,
                        scale: layer.scale,
                    })
                {
                    app.open_active_dialog(pose_dlg);
                }
                ui.close();
            }
            if ui
                .add_enabled(ref_cnt > 0, egui::Button::new("清空全部参考底模"))
                .clicked()
            {
                app.dispatch_core_command(EngineCommand::ClearReferenceMeshes);
                ui.close();
            }
            ui.separator();
            if ui.button("3D 参考底图与比例校准...").clicked() {
                app.dialogs.ref_canvas.open = true;
                ui.close();
            }
            if ui
                .button("导入 STEP 装配体识别...")
                .on_hover_text("选取 .step / .stp 识别多实体零件并一键收编进设备树")
                .clicked()
            {
                app.io.native_picker.start(
                    crate::project_dialogs::NativePickTarget::ModelFile,
                    ui.ctx().clone(),
                );
                ui.close();
            }
        });
        ui.menu_button("2D 预览", |ui| {
            if ui.button("2D 总装施工图预览...").clicked() {
                app.open_dxf_preview_dialog();
                ui.close();
            }
            if ui.button("筒体环纵焊缝展开预览...").clicked() {
                app.open_fab_unfold_preview_dialog();
                ui.close();
            }
            if ui.button("可见轮廓投影预览...").clicked() {
                app.open_visible_projection_preview_dialog();
                ui.close();
            }
        });
        ui.menu_button("界面布局", |ui| {
            ui.checkbox(&mut app.ui.show_tree_panel, "显示左侧元件树");
            ui.checkbox(&mut app.ui.show_inspector_panel, "显示右侧属性栏");
            ui.separator();
            if ui.button("快捷命令面板 (S)").clicked() {
                app.dialogs.show_palette = true;
                app.dialogs.palette_query.clear();
                ui.close();
            }
        });
    });

    // 4. 元件（审图只读模式下整体灰显锁定）
    ui.menu_button("元件", |ui| {
        ui.add_enabled_ui(can_edit, |ui| {
            ui.menu_button("主构件", |ui| {
                if ui.button("筒体...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_cylinder(di));
                    ui.close();
                }
                if ui.button("椭圆封头...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_elliptical_head(di));
                    ui.close();
                }
                if ui.button("锥壳...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_cone(di));
                    ui.close();
                }
                if ui.button("球 / 碟 / 球冠封头...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_spherical_dished_head(di));
                    ui.close();
                }
                if ui.button("平盖封头...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_flat_cover(di));
                    ui.close();
                }
                if ui.button("波形膨胀节...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_expansion_joint(di));
                    ui.close();
                }
                ui.separator();
                if ui.button("设备法兰...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_flange(di));
                    ui.close();
                }
                if ui.button("设备垫片...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_gasket(di));
                    ui.close();
                }
                if ui.button("固定管板...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_tubesheet(di));
                    ui.close();
                }
                ui.separator();
                if ui.button("塔器裙座...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_skirt(di));
                    ui.close();
                }
            });

            ui.add_enabled_ui(has_main, |ui| {
                if let Some(dlg) = render_shared_attachment_submenu(app, ui, di) {
                    app.open_new_dialog(dlg);
                    ui.close();
                }
            });

            ui.separator();
            ui.menu_button("专有设备件", |ui| {
                if ui.button("换热器 2D 布管...").clicked() {
                    app.trigger_registered_command(ui.ctx(), "hx.tube_layout");
                    ui.close();
                }
                if ui.button("球罐球壳...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_sphere_shell(di));
                    ui.close();
                }
                if ui.button("球罐赤道支柱...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_sphere_columns(di));
                    ui.close();
                }
                if ui.button("常压储罐罐底...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_tank_bottom(di));
                    ui.close();
                }
                if ui.button("常压储罐拱顶...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_tank_roof(
                        di,
                        pv_model::TankRoofKind::Dome,
                    ));
                    ui.close();
                }
                if ui.button("常压储罐锥顶...").clicked() {
                    app.open_new_dialog(ActiveDialog::new_tank_roof(
                        di,
                        pv_model::TankRoofKind::Cone,
                    ));
                    ui.close();
                }
            });

            ui.separator();
            if ui.button("新增装配点...").clicked() {
                crate::app_overlays::open_new_assembly_point_modal(app, ui.ctx());
                ui.close();
            }
        });
    });

    // 5. 校核与工具（新增一级菜单）
    ui.menu_button("校核与工具", |ui| {
        if ui.button("技术特性表与工况参数...").clicked() {
            app.open_tech_spec_dialog();
            ui.close();
        }
        if ui.button("GB/T 150 强度计算书...").clicked() {
            app.open_strength_calc_dialog();
            ui.close();
        }
        if ui.button("3D 干涉与规范净距检查...").clicked() {
            app.trigger_registered_command(ui.ctx(), "inspect.clash");
            ui.close();
        }
        if ui.button("工程规范速查...").clicked() {
            app.open_code_handbook_dialog();
            ui.close();
        }
        if ui.button("自定义公式计算...").clicked() {
            app.trigger_registered_command(ui.ctx(), "calc.custom_formula");
            ui.close();
        }
        ui.separator();
        if ui.button("材料 BOM 明细表...").clicked() {
            app.open_bom_dialog();
            ui.close();
        }
        if ui.button("14 列设备报价单...").clicked() {
            app.open_quote14_dialog();
            ui.close();
        }
        if ui.button("CAPP 制造工艺过程卡...").clicked() {
            app.open_capp_dialog();
            ui.close();
        }
        if ui.button("特种防腐内衬配置").clicked() {
            app.ui.show_inspector_panel = true;
            app.ui.inspector_tab = InspectorTab::LiningQuote;
            ui.close();
        }
        ui.separator();
        ui.menu_button("插件", |ui| {
            if app.io.plugins.plugins.is_empty() {
                ui.label(
                    RichText::new("扩展目录暂无可用插件")
                        .size(theme::FONT_LABEL)
                        .color(theme::TEXT_MUTED),
                );
            } else {
                let items: Vec<(usize, String, String)> = app
                    .io
                    .plugins
                    .plugins
                    .iter()
                    .enumerate()
                    .map(|(idx, p)| {
                        (
                            idx,
                            format!(
                                "{} {} (v{})",
                                p.manifest.kind.badge(),
                                p.manifest.name,
                                p.manifest.version
                            ),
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
            if ui.button("刷新扩展插件列表").clicked() {
                app.reload_plugins();
                ui.close();
            }
        });
    });

    // 6. 设置（按「工程与图档 / 视口与交互 / AI 协同」清晰分组）
    ui.menu_button("设置", |ui| {
        ui.label(
            RichText::new("工程与图档规范")
                .size(theme::FONT_LABEL)
                .color(theme::TEXT_MUTED),
        );
        if ui.button("设备主材预设...").clicked() {
            app.open_material_preset_dialog();
            ui.close();
        }
        if ui.button("企业信息与图签设置...").clicked() {
            app.open_enterprise_settings_dialog();
            ui.close();
        }
        if ui.button("导出配置...").clicked() {
            app.open_export_config_dialog();
            ui.close();
        }
        ui.separator();
        ui.label(
            RichText::new("视口与交互")
                .size(theme::FONT_LABEL)
                .color(theme::TEXT_MUTED),
        );
        if ui.button("显示与交互设置...").clicked() {
            app.trigger_registered_command(ui.ctx(), "view.config_bg");
            ui.close();
        }
        if ui.button("鼠标导航与触控板偏好...").clicked() {
            app.trigger_registered_command(ui.ctx(), "view.config_input");
            ui.close();
        }
        if ui.button("一键随机区分配色").clicked() {
            app.dispatch_core_command(EngineCommand::AutoAssignColors);
            ui.close();
        }
        ui.separator();
        ui.label(
            RichText::new("AI 协同助手")
                .size(theme::FONT_LABEL)
                .color(theme::TEXT_MUTED),
        );
        if ui.button("AI 建模与 Agent 设置...").clicked() {
            app.trigger_registered_command(ui.ctx(), "ai.settings");
            ui.close();
        }
    });

    // 7. 帮助
    ui.menu_button("帮助", |ui| {
        if ui.button("快捷键与手势速查...").clicked() {
            crate::app_overlays::open_shortcuts_cheatsheet_modal(ui.ctx());
            ui.close();
        }
        if ui.button("导出脱敏诊断包 (.zip)...").clicked() {
            app.trigger_export_diagnostic_bundle();
            ui.close();
        }
        ui.separator();
        if ui.button("关于 PVStudio / 软件说明...").clicked() {
            app.dialogs.show_about_dialog = true;
            ui.close();
        }
        ui.label(
            RichText::new(format!("当前版本：v{}", env!("CARGO_PKG_VERSION")))
                .size(theme::FONT_LABEL)
                .color(theme::TEXT_MUTED),
        );
    });
}
