//! 7 大工程建模与交付 Ribbon 功能页签内容渲染

use super::find_target_main_id;
use crate::PvStudioApp;
use crate::dialogs::ActiveDialog;
use crate::inspector_panel::InspectorTab;
use egui::{RichText, Ui};
use pv_engine::EngineCommand;
use pv_model::WorkMode;
use pv_ui_kit::icons::CadIcon;
use pv_ui_kit::{ribbon_group, ribbon_large_btn, theme};
use pv_viewport::DisplayMode;

pub(super) fn render_tab_start(app: &mut PvStudioApp, ui: &mut Ui) {
    let is_workshop = app
        .engine
        .current()
        .is_some_and(|t| t.doc.work_mode == WorkMode::Workshop);

    ribbon_group(ui, "新建与示例", |ui| {
        if ribbon_large_btn(ui, CadIcon::Wizard, "向导建模", false, None).clicked() {
            app.open_active_dialog(ActiveDialog::EquipmentWizard(
                pv_engine::EquipmentWizardSpec::default(),
            ));
        }
        if ribbon_large_btn(ui, CadIcon::NewDoc, "空白设备", false, None).clicked() {
            app.clear_document_dialogs_and_rollback();
            app.engine.dispatch(EngineCommand::NewEmptyDocument);
        }
        ui.menu_button(
            RichText::new("内置示例 ▾").size(theme::FONT_LABEL),
            |ui| {
                for (key, lbl) in super::DEMO_EQUIPMENT_PRESETS {
                    if ui.button(lbl).clicked() {
                        app.clear_document_dialogs_and_rollback();
                        app.engine.dispatch(EngineCommand::OpenPreset {
                            key: key.to_string(),
                        });
                        ui.close();
                    }
                }
            },
        );
    });
    ribbon_group(ui, "设计与规范", |ui| {
        if ribbon_large_btn(ui, CadIcon::TechTable, "技术特性表", false, None).clicked() {
            app.open_tech_spec_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::FormatBrush, "主材预设", false, None).clicked() {
            app.open_material_preset_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::CalcTool, "规范速查", false, None).clicked() {
            app.open_code_handbook_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::StrengthCalc, "强度计算书", false, None).clicked() {
            app.open_strength_calc_dialog();
        }
        if ribbon_large_btn(ui, CadIcon::ServerSync, "企业数据库", false, None).clicked() {
            app.open_enterprise_settings_dialog();
        }
    });
    ribbon_group(ui, "效率与协同", |ui| {
        if ribbon_large_btn(
            ui,
            CadIcon::CommandSearch,
            "AI 工艺建模",
            app.ui.show_inspector_panel && app.ui.inspector_tab == InspectorTab::AiModeling,
            None,
        )
        .on_hover_text("打开右侧停靠「AI 工艺建模」面板（自然语言增改构件 + 条件表批量导入）")
        .clicked()
        {
            app.trigger_registered_command(ui.ctx(), "ai.modeling_panel");
        }
        if ribbon_large_btn(
            ui,
            CadIcon::Lining,
            "特种内衬",
            app.ui.show_inspector_panel && app.ui.inspector_tab == InspectorTab::LiningQuote,
            None,
        )
        .clicked()
        {
            app.ui.show_inspector_panel = true;
            app.ui.inspector_tab = InspectorTab::LiningQuote;
        }
        if ribbon_large_btn(ui, CadIcon::BatchNozzle, "批量换材", false, None)
            .on_hover_text("按构件类别（主壳体/接管/法兰/支座）一键批量修改材料")
            .clicked()
        {
            app.trigger_registered_command(ui.ctx(), "edit.batch_material");
        }
        ribbon_stacked_col(ui, 86.0, |ui| {
            let btn_sz = egui::vec2(86.0, 20.0);
            if ui
                .add(
                    egui::Button::new(RichText::new("液位/保温").size(theme::FONT_LABEL))
                        .min_size(btn_sz),
                )
                .on_hover_text("3D 液位充液可视化联动与保温涂装批量估算")
                .clicked()
            {
                app.trigger_registered_command(ui.ctx(), "edit.batch_liquid_insulation");
            }
            if ui
                .add(
                    egui::Button::new(RichText::new("自定义计算").size(theme::FONT_LABEL))
                        .min_size(btn_sz),
                )
                .on_hover_text("自定义变量公式求值并一键生成 Word/PDF 计算书")
                .clicked()
            {
                app.trigger_registered_command(ui.ctx(), "calc.custom_formula");
            }
        });
        if ribbon_large_btn(ui, CadIcon::Checkpoint, "保存方案快照", false, None).clicked() {
            app.trigger_registered_command(ui.ctx(), "edit.checkpoint");
        }
        if ribbon_large_btn(ui, CadIcon::WorkshopMode, "车间报工", is_workshop, None)
            .on_hover_text("切换设计态 / 车间制造与报工看板模式 (W)")
            .clicked()
        {
            app.trigger_registered_command(ui.ctx(), "mode.toggle_workshop");
        }
    });
}

pub(super) fn render_tab_main_parts(app: &mut PvStudioApp, ui: &mut Ui) {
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
    ribbon_group(ui, "支承与姿态", |ui| {
        if ribbon_large_btn(ui, CadIcon::Skirt, "裙座", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_skirt(di));
        }
        if ribbon_large_btn(ui, CadIcon::OrientationFlip, "立/卧转换", false, None).clicked() {
            let ap_idx = crate::dialogs::resolve_active_assembly_index(app);
            app.dispatch_core_command(EngineCommand::ToggleOrientation {
                assembly_index: ap_idx,
            });
        }
    });
}

pub(super) fn render_tab_attachments(app: &mut PvStudioApp, ui: &mut Ui) {
    let di = app.suggested_diameter_mm();
    ribbon_group(ui, "接管与人孔", |ui| {
        if ribbon_large_btn(ui, CadIcon::Nozzle, "工艺管口", false, None).clicked() {
            let dlg = ActiveDialog::new_nozzle_smart(app, false);
            app.open_new_dialog(dlg);
        }
        if ribbon_large_btn(ui, CadIcon::Manhole, "法兰人孔", false, None).clicked() {
            let dlg = ActiveDialog::new_nozzle_smart(app, true);
            app.open_new_dialog(dlg);
        }
        if ribbon_large_btn(ui, CadIcon::BatchNozzle, "管口工作台", false, None)
            .on_hover_text("管口表管理工作台：批量新增、CSV 导入预检与既有管口双向回写")
            .clicked()
        {
            let dlg = app
                .engine
                .current()
                .map(|tab| ActiveDialog::new_nozzle_workbench(&tab.doc, di, 1))
                .unwrap_or_else(|| {
                    ActiveDialog::new_nozzle_workbench(&pv_model::presets::empty_document(0), di, 1)
                });
            app.open_new_dialog(dlg);
        }
        // SEC-21：管口表双向驱动（同工作台直达管口总表编辑）
        if ribbon_large_btn(ui, CadIcon::NozzleText, "管口总表", false, None).clicked() {
            let dlg = app
                .engine
                .current()
                .map(|tab| ActiveDialog::new_nozzle_workbench(&tab.doc, di, 0))
                .unwrap_or_else(|| {
                    ActiveDialog::new_nozzle_workbench(&pv_model::presets::empty_document(0), di, 0)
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
        if ribbon_large_btn(ui, CadIcon::StiffeningRing, "外压加强圈", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_stiffening_ring());
        }
        ribbon_stacked_col(ui, 108.0, |ui| {
            // 票4 T4-A：3 行 15px 极矮小按钮升级为标准 2 行堆叠（每行 >= 26px 高，点击充裕）
            let btn_sz = egui::vec2(108.0, 26.0);
            ui.allocate_ui_with_layout(
                btn_sz,
                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                |ui| {
                    ui.menu_button(
                        RichText::new("支腿 / 支座 ▾").size(theme::FONT_LABEL),
                        |ui| {
                            if ui.button("立式 A/C 型支腿...").clicked() {
                                app.open_new_dialog(ActiveDialog::new_support_leg());
                                ui.close();
                            }
                            if ui.button("支承式支座 (NB/T 47065.4)...").clicked() {
                                app.open_new_dialog(ActiveDialog::new_bracket_support());
                                ui.close();
                            }
                        },
                    );
                },
            );
            if ui
                .add(
                    egui::Button::new(RichText::new("保温支承圈...").size(theme::FONT_LABEL))
                        .min_size(btn_sz),
                )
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
        ribbon_stacked_col(ui, 102.0, |ui| {
            let btn_sz = egui::vec2(102.0, 26.0);
            ui.allocate_ui_with_layout(
                btn_sz,
                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                |ui| {
                    ui.menu_button(
                        RichText::new("手孔与仪表 >").size(theme::FONT_LABEL),
                        |ui| {
                            if ui.button("手孔 (HG/T 21528~21535)...").clicked() {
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
                        },
                    );
                },
            );
            ui.allocate_ui_with_layout(
                btn_sz,
                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                |ui| {
                    ui.menu_button(
                        RichText::new("内件与夹套 >").size(theme::FONT_LABEL),
                        |ui| {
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
                            if ui.button("塔器防风螺旋破风板 (NB/T 47041)...").clicked() {
                                app.open_new_dialog(ActiveDialog::new_helical_strake());
                                ui.close();
                            }
                            ui.separator();
                            if ui.button("自定义非标部件 / 外购件...").clicked() {
                                app.open_new_dialog(ActiveDialog::new_custom_part(di));
                                ui.close();
                            }
                        },
                    );
                },
            );
        });
    });
    ribbon_group(ui, "吊装与安全防腐", |ui| {
        if ribbon_large_btn(ui, CadIcon::LiftingLug, "吊耳/轴耳", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_lifting_lug());
        }
        ribbon_stacked_col(ui, 110.0, |ui| {
            let btn_sz = egui::vec2(110.0, 26.0);
            ui.allocate_ui_with_layout(
                btn_sz,
                egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                |ui| {
                    ui.menu_button(
                        RichText::new("安全泄放/排净 >").size(theme::FONT_LABEL),
                        |ui| {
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
                        },
                    );
                },
            );
            if ui
                .add(
                    egui::Button::new(RichText::new("牺牲阳极块...").size(theme::FONT_LABEL))
                        .min_size(btn_sz),
                )
                .clicked()
            {
                app.open_new_dialog(ActiveDialog::new_cathodic_anode());
            }
        });
    });
}

/// Ribbon 组内紧凑纵向小按钮列：锁定最小宽度与单行不折行，兼容标准 2 行 >=26px 堆叠
fn ribbon_stacked_col(ui: &mut Ui, width: f32, add_contents: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 54.0),
        egui::Layout::top_down(egui::Align::Min),
        |ui| {
            ui.set_min_width(width);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
            ui.spacing_mut().button_padding = egui::vec2(5.0, 2.0);
            add_contents(ui);
        },
    );
}

pub(super) fn render_tab_heat_exchanger(app: &mut PvStudioApp, ui: &mut Ui) {
    ribbon_group(ui, "管壳换热器核心", |ui| {
        if ribbon_large_btn(ui, CadIcon::TubeLayout2d, "2D 交互布管", false, None).clicked() {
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
                            .find(|att| {
                                matches!(att.kind, pv_model::AttachmentKind::TubeBundle { .. })
                            })
                    })
                    .and_then(ActiveDialog::from_attachment)
            });
            app.open_active_dialog(
                existing
                    .unwrap_or_else(|| ActiveDialog::new_tube_layout(app.suggested_diameter_mm())),
            );
        }
        if ribbon_large_btn(ui, CadIcon::TubeBundle, "3E-128 示例", false, None).clicked() {
            app.clear_document_dialogs_and_rollback();
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "3e128".to_string(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::TubeStress20k, "2 万管压测", false, None).clicked() {
            app.dispatch_core_command(EngineCommand::ToggleStressTubeBundle);
        }
        if ribbon_large_btn(ui, CadIcon::Explode, "抽芯爆炸", false, None).clicked()
            && let Some(tab) = app.engine.current_mut()
        {
            let pulling = tab.viewport.bundle_pull_factor <= 0.1;
            tab.viewport.bundle_pull_factor = if pulling { 0.85 } else { 0.0 };
            if pulling {
                tab.viewport.display_mode = DisplayMode::XrayShell;
            }
        }
    });
    ribbon_group(ui, "进阶换热器", |ui| {
        if ribbon_large_btn(ui, CadIcon::UTubeHx, "U 形管向导", false, None).clicked() {
            app.clear_document_dialogs_and_rollback();
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "e205".to_string(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::FloatingHeadHx, "浮头/填料函", false, None).clicked()
        {
            app.clear_document_dialogs_and_rollback();
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "aes".to_string(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::WoundHx, "绕管换热器", false, None)
            .on_hover_text("打开绕管示例模板，并按预填的壳体内径/缠绕高度确认缠绕计算")
            .clicked()
        {
            app.clear_document_dialogs_and_rollback();
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "wound".to_string(),
            });
            let ((di, di_src), (h, h_src)) =
                crate::quick_calc_prefill::wound_calc_prefill(app.engine.current().map(|t| &t.doc));
            app.open_new_dialog(ActiveDialog::QuickWoundCalc {
                shell_inner_diameter_mm: di,
                bundle_height_mm: h,
                di_from_model: di_src.is_from_model(),
                height_from_model: h_src.is_from_model(),
            });
        }
    });
}

pub(super) fn render_tab_ladder(app: &mut PvStudioApp, ui: &mut Ui) {
    ribbon_group(ui, "塔器与卧式梯子平台 (HG/T 21543)", |ui| {
        if ribbon_large_btn(ui, CadIcon::TowerPlatform, "塔器平台", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_platform(false));
        }
        if ribbon_large_btn(ui, CadIcon::HorizPlatform, "卧式平台", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_platform(true));
        }
        if ribbon_large_btn(ui, CadIcon::StraightLadder, "钢直梯", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_ladder(false));
        }
        if ribbon_large_btn(ui, CadIcon::LadderPlatform, "螺旋盘梯", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_ladder(true));
        }
        if ribbon_large_btn(ui, CadIcon::BatchPlatforms, "批量平台", false, None)
            .on_hover_text("批量挂载塔器操作平台（层数等参数在弹窗中确认/修改后才执行）")
            .clicked()
        {
            match find_target_main_id(app) {
                Some(pid) => {
                    // 批量参数统一取 pv-calc 默认配置，禁止在 Ribbon 硬编码魔法数
                    let cfg = pv_engine::TowerPlatformBatchConfig::default();
                    app.open_new_dialog(ActiveDialog::BatchPlatformQuick {
                        parent_main_id: pid,
                        levels: 20,
                        start_elevation_mm: cfg.start_elevation_mm,
                        spacing_mm: cfg.level_spacing_mm,
                        width_mm: cfg.platform_width_mm,
                        standard_code: cfg.standard_code,
                    });
                }
                None => {
                    app.engine.status_message =
                        "当前文档无可用主构件，请先添加筒体/塔器后再批量挂载平台".to_string();
                }
            }
        }
    });
}

/// 票4 T4-A：「立式储罐 / 球罐 / 料仓」3 个稀疏页签合并为「专有设备」（内分 3 组并消除跨区重复按钮）
pub(super) fn render_tab_proprietary(app: &mut PvStudioApp, ui: &mut Ui) {
    let tank_di = app.suggested_diameter_mm().max(3000.0);
    ribbon_group(ui, "立式常压储罐 (GB 50341)", |ui| {
        if ribbon_large_btn(ui, CadIcon::StorageTank, "500 m³ 模板", false, None).clicked() {
            app.clear_document_dialogs_and_rollback();
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "tank".to_string(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::TankBottom, "罐底板", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_tank_bottom(tank_di));
        }
        if ribbon_large_btn(ui, CadIcon::TankRoof, "自支撑拱顶", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_tank_roof(
                tank_di,
                pv_model::TankRoofKind::Dome,
            ));
        }
        if ribbon_large_btn(ui, CadIcon::StrengthCalc, "GB 50341 计算", false, None)
            .on_hover_text("按预填的罐径/罐壁总高核算变壁厚与罐底排版（确认后才计算）")
            .clicked()
        {
            let ((diam, di_src), (h, h_src)) = crate::quick_calc_prefill::storage_tank_calc_prefill(
                app.suggested_diameter_mm(),
                app.engine.current().map(|t| &t.doc),
            );
            app.open_new_dialog(ActiveDialog::QuickStorageTankCalc {
                diameter_mm: diam,
                total_height_mm: h,
                di_from_model: di_src.is_from_model(),
                height_from_model: h_src.is_from_model(),
            });
        }
    });

    let sphere_di = app.suggested_diameter_mm().max(6000.0);
    ribbon_group(ui, "球罐 (GB/T 12337)", |ui| {
        if ribbon_large_btn(ui, CadIcon::SpherePetal, "球壳板", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_sphere_shell(sphere_di));
        }
        if ribbon_large_btn(ui, CadIcon::SphereColumn, "赤道支柱", false, None).clicked() {
            app.open_new_dialog(ActiveDialog::new_sphere_columns(sphere_di));
        }
        ribbon_large_menu_btn(ui, CadIcon::PreWeld, "预焊件 ▾", |ui| {
            if ui.button("新增预焊件（指定方位角/纬度）...").clicked() {
                app.open_new_dialog(ActiveDialog::new_pre_weld_clip());
                ui.close();
            }
            if ui.button("一键挂载上下温带预焊件×16").clicked()
                && let Some(pid) = find_target_main_id(app)
            {
                let cmds: Vec<EngineCommand> =
                    [("上温带预焊件×16", 35.0), ("下温带预焊件×16", -35.0)]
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
                                azimuths_deg: Vec::new(),
                            },
                            visual: pv_model::PartVisual::rgb(228, 134, 52),
                        })
                        .collect();
                app.dispatch_core_command(EngineCommand::BatchTransaction {
                    label: "批量挂载上下温带预焊件".to_string(),
                    commands: cmds,
                });
                ui.close();
            }
        });
        ribbon_large_menu_btn(ui, CadIcon::CalcTool, "球罐计算 ▾", |ui| {
            if ui
                .button("瓜瓣分带尺寸计算...")
                .on_hover_text("按预填的球壳内径/设计压力/分带数计算瓜瓣分带尺寸")
                .clicked()
            {
                open_sphere_quick_calc(app, 0);
                ui.close();
            }
            if ui
                .button("球罐强度壁厚计算...")
                .on_hover_text("按预填的球壳内径/设计压力/分带数核算壁厚与球壳重量")
                .clicked()
            {
                open_sphere_quick_calc(app, 1);
                ui.close();
            }
        });
    });

    ribbon_group(ui, "工业散料料仓 (Janssen)", |ui| {
        if ribbon_large_btn(ui, CadIcon::Silo, "200 m³ 模板", false, None).clicked() {
            app.clear_document_dialogs_and_rollback();
            app.engine.dispatch(EngineCommand::OpenPreset {
                key: "silo".to_string(),
            });
        }
        if ribbon_large_btn(ui, CadIcon::Cone, "锥斗卸料", false, None).clicked() {
            let mut dlg = ActiveDialog::new_cone(tank_di);
            if let ActiveDialog::Cone {
                name,
                d1_mm,
                d2_mm,
                thickness_mm,
                length_mm,
                ..
            } = &mut dlg
            {
                *name = "卸料锥斗".to_string();
                *d1_mm = 500.0;
                *d2_mm = tank_di;
                *thickness_mm = 10.0;
                *length_mm = (tank_di * 0.72).max(1800.0);
            }
            app.open_new_dialog(dlg);
        }
        if ribbon_large_btn(ui, CadIcon::CalcTool, "料仓计算", false, None).clicked() {
            let mut inp = pv_engine::SiloDetailedInput::default();
            inp.base.diameter_mm = tank_di;
            app.open_new_dialog(ActiveDialog::SiloCalc {
                tab: 0,
                input: inp,
                synced_from_model: false,
            });
        }
    });
}

/// 球罐快捷计算预填弹窗（票4 X1：按模型实测值或明确标注的默认假设预填，确认后才计算）
fn open_sphere_quick_calc(app: &mut PvStudioApp, mode: u8) {
    app.open_sphere_quick_calc_dialog(mode);
}

fn doc_equipment_tag(app: &PvStudioApp) -> String {
    app.engine
        .current()
        .map(|t| t.doc.meta.equipment_tag.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "vessel".to_string())
}

/// 统一体量的 48px 带 SVG 图标 Ribbon 大下拉按钮（避免纯文字小 `menu_button` 与大按钮混排高矮不齐）
fn ribbon_large_menu_btn(
    ui: &mut Ui,
    icon: CadIcon,
    label: &str,
    add_contents: impl FnOnce(&mut Ui),
) {
    let resp = ribbon_large_btn(ui, icon, label, false, None);
    egui::Popup::menu(&resp).show(|ui| {
        ui.set_min_width(210.0);
        add_contents(ui);
    });
}

/// 票4 T4-A：「输出」页签收拢为 4 组 11 个等高 48px 主/下拉按钮（~760px，1440px 屏幕零溢出）
pub(super) fn render_tab_export(app: &mut PvStudioApp, ui: &mut Ui) {
    ribbon_group(ui, "2D 图纸与预览", |ui| {
        if ribbon_large_btn(ui, CadIcon::DxfPreview, "2D 图预览", false, None).clicked() {
            app.open_dxf_preview_dialog();
        }
        ribbon_large_menu_btn(ui, CadIcon::ExportDxf, "排板与提资 ▾", |ui| {
            if ui.button("环纵焊缝展开与排板预览...").clicked() {
                app.open_fab_unfold_preview_dialog();
                ui.close();
            }
            if ui
                .button("批量导出独立部件图集 (DXF + 原生 DWG)...")
                .clicked()
            {
                app.trigger_registered_command(ui.ctx(), "export.part_drawings");
                ui.close();
            }
            if ui.button("导出当前可见轮廓 DXF...").clicked() {
                app.trigger_registered_command(ui.ctx(), "export.visible_projection_dxf");
                ui.close();
            }
            ui.separator();
            if ui
                .button("土建基础提资包 (1:1 螺栓孔 DXF + 载荷 CSV)")
                .clicked()
            {
                let tag = doc_equipment_tag(app);
                let dxf_path = app.export_file_path(&format!("{tag}_基础条件图.dxf"));
                let csv_path = app.export_file_path(&format!("{tag}_基础载荷表.csv"));
                app.dispatch_or_confirm_export(pv_engine::ExportCommand::ExportFoundationPackage {
                    dxf_path,
                    csv_path,
                    encoding: pv_engine::DxfTextEncoding::AutoCadUnicode,
                });
                ui.close();
            }
        });
        ribbon_large_menu_btn(ui, CadIcon::ExportDxf, "2D 出图 ▾", |ui| {
            if ui.button("导出 2D 工程施工图 (.dxf)").clicked() {
                let tag = doc_equipment_tag(app);
                let path = app.export_file_path(&format!("{tag}.dxf"));
                app.dispatch_or_confirm_export(pv_engine::ExportCommand::ExportDxf {
                    path,
                    options: pv_engine::DxfExportOptions::default(),
                });
                ui.close();
            }
            if ui.button("导出原生二进制 AutoCAD 2018 (.dwg)").clicked() {
                app.trigger_registered_command(ui.ctx(), "export.dwg");
                ui.close();
            }
        });
    });

    ribbon_group(ui, "3D 模型与 FEA", |ui| {
        ribbon_large_menu_btn(ui, CadIcon::ExportStep, "STEP 导出 ▾", |ui| {
            if ui.button("导出完整 3D STEP AP214 (.stp)").clicked() {
                let tag = doc_equipment_tag(app);
                let path = app.export_file_path(&format!("{tag}.stp"));
                app.dispatch_or_confirm_export(pv_engine::ExportCommand::ExportStep {
                    path,
                    options: pv_engine::StepExportOptions::default(),
                });
                ui.close();
            }
            if ui.button("导出配管简化提资 STEP (.stp)").clicked() {
                let tag = doc_equipment_tag(app);
                let path = app.export_file_path(&format!("{tag}_简化提资.stp"));
                app.dispatch_or_confirm_export(pv_engine::ExportCommand::ExportStep {
                    path,
                    options: pv_engine::StepExportOptions {
                        mode: pv_engine::StepExportMode::PipingSimplified,
                        ..Default::default()
                    },
                });
                ui.close();
            }
            ui.separator();
            if ui.button("导出标准兼容归档包 (.ghpv)...").clicked() {
                app.trigger_native_export_ghpv(ui.ctx());
                ui.close();
            }
        });
        if ribbon_large_btn(ui, CadIcon::FeaMesh, "有限元 FEA", false, None).clicked() {
            let tag = doc_equipment_tag(app);
            let path = app.export_file_path(&format!("{tag}_midsurface.inp"));
            app.dispatch_or_confirm_export(pv_engine::ExportCommand::ExportFeaInp {
                path,
                options: pv_engine::FeaExportOptions::default(),
            });
        }
        ribbon_large_menu_btn(ui, CadIcon::ServerSync, "PDMS / 提资 ▾", |ui| {
            if ui.button("导出 PDMS / E3D 宏 (.mac)").clicked() {
                let tag = doc_equipment_tag(app);
                let path = app.export_file_path(&format!("{tag}.mac"));
                app.dispatch_or_confirm_export(pv_engine::ExportCommand::ExportPdmsMacro {
                    path,
                    options: pv_engine::PdmsExportOptions::default(),
                });
                ui.close();
            }
            if ui.button("导出配管管口提资表 CSV...").clicked() {
                app.trigger_registered_command(ui.ctx(), "export.nozzle_data_csv");
                ui.close();
            }
        });
    });

    ribbon_group(ui, "校核与清单报价", |ui| {
        if ribbon_large_btn(ui, CadIcon::BomExcel, "材料 BOM", false, None).clicked() {
            app.open_bom_dialog();
        }
        ribbon_large_menu_btn(ui, CadIcon::QuotePrice, "报价与工艺 ▾", |ui| {
            if ui.button("14 列精细报价表...").clicked() {
                app.open_quote14_dialog();
                ui.close();
            }
            if ui.button("CAPP 工艺过程卡...").clicked() {
                app.open_capp_dialog();
                ui.close();
            }
            ui.separator();
            if ui.button("3D 干涉与安全净距检查...").clicked() {
                app.open_clash_check_dialog();
                ui.close();
            }
        });
        ribbon_large_menu_btn(ui, CadIcon::CalcTool, "SW6 联动 ▾", |ui| {
            if ui.button("导出 SW6 数据桥 (.json)").clicked() {
                let tag = doc_equipment_tag(app);
                let path = app.export_file_path(&format!("{tag}_sw6_transfer.json"));
                app.dispatch_or_confirm_export(pv_engine::ExportCommand::ExportSw6Transfer {
                    path,
                });
                ui.close();
            }
            if ui
                .button("SW6 核对单（选择计算书 JSON...）")
                .on_hover_text("后台异步呼出系统原生文件框选择 SW6 计算结果 .json（不阻塞界面）")
                .clicked()
            {
                start_sw6_json_picker_async(app, ui.ctx());
                ui.close();
            }
        });
    });

    ribbon_group(ui, "交付与配置", |ui| {
        ribbon_large_menu_btn(ui, CadIcon::DeliveryBundle, "交付包 ▾", |ui| {
            if ui.button("生成工程综合交付包 (ZIP)...").clicked() {
                app.trigger_registered_command(ui.ctx(), "export.delivery_bundle");
                ui.close();
            }
            if ui.button("生成离线 3D HTML 看图包...").clicked() {
                app.trigger_registered_command(ui.ctx(), "export.html_delivery");
                ui.close();
            }
        });
        if ribbon_large_btn(ui, CadIcon::Settings, "导出配置", false, None).clicked() {
            app.open_export_config_dialog();
        }
    });
}

type Sw6PickerSlot =
    std::sync::Arc<std::sync::Mutex<Option<std::sync::mpsc::Receiver<Option<String>>>>>;

fn sw6_picker_slot(ctx: &egui::Context) -> Sw6PickerSlot {
    let slot_id = egui::Id::NULL.with("pv_sw6_json_picker_slot");
    ctx.data_mut(|d| {
        if let Some(existing) = d.get_temp::<Sw6PickerSlot>(slot_id) {
            existing
        } else {
            let fresh: Sw6PickerSlot = std::sync::Arc::new(std::sync::Mutex::new(None));
            d.insert_temp(slot_id, std::sync::Arc::clone(&fresh));
            fresh
        }
    })
}

fn start_sw6_json_picker_async(app: &mut PvStudioApp, ctx: &egui::Context) {
    let slot = sw6_picker_slot(ctx);
    let Ok(mut guard) = slot.lock() else {
        return;
    };
    if guard.is_some() {
        app.engine.status_message = "系统文件选择框已打开，请先完成或取消当前选择".to_string();
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel();
    *guard = Some(rx);
    drop(guard);

    let ctx_wake = ctx.clone();
    std::thread::spawn(move || {
        let picked = pick_sw6_json_native();
        let _ = tx.send(picked);
        ctx_wake.request_repaint();
    });
    app.engine.status_message = "正在打开系统原生文件选择框选取 SW6 计算结果 JSON...".to_string();
}

/// 票4 T4-A：非阻塞轮询后台 SW6 原生文件框结果（确保切换页签或关闭弹窗后仍可接收）
pub(super) fn poll_sw6_json_picker(app: &mut PvStudioApp, ctx: &egui::Context) {
    let slot = sw6_picker_slot(ctx);
    let Ok(mut guard) = slot.lock() else {
        return;
    };
    let outcome = guard.as_ref().map(|rx| rx.try_recv());
    match outcome {
        Some(Ok(Some(sw6_json_path))) => {
            *guard = None;
            drop(guard);
            app.engine
                .dispatch(EngineCommand::CrossCheckSw6 { sw6_json_path });
        }
        Some(Ok(None)) | Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
            *guard = None;
            drop(guard);
            app.engine.status_message = "已取消选择 SW6 核对 JSON 文件".to_string();
        }
        Some(Err(std::sync::mpsc::TryRecvError::Empty)) | None => {}
    }
}

/// 票4 T4-A：呼起系统原生文件选择器选取 SW6 计算结果 `.json` 文件（于后台线程执行，Windows 下禁用黑框）
fn pick_sw6_json_native() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = std::process::Command::new("osascript")
            .arg("-e")
            .arg("POSIX path of (choose file of type {\"json\"} with prompt \"选择 SW6 计算书输出 JSON 文件\")")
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
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let script = "$d = New-Object System.Windows.Forms.OpenFileDialog; $d.Title = '选择 SW6 计算书输出 JSON 文件'; $d.Filter = 'SW6 JSON (*.json)|*.json|所有文件 (*.*)|*.*'; if($d.ShowDialog() -eq 'OK'){ Write-Output $d.FileName }";
        let full = format!(
            "Add-Type -AssemblyName System.Windows.Forms; [Console]::OutputEncoding = [System.Text.Encoding]::UTF8; {script}"
        );
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-STA", "-Command", &full])
            .creation_flags(CREATE_NO_WINDOW)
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
                "--title=选择 SW6 计算书输出 JSON 文件",
                "--file-filter=SW6 JSON (*.json) | *.json",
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
