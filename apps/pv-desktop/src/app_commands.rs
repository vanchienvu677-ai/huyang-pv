//! 命令面板 / Ribbon 统一命令分发与全局快捷键处理器

use crate::PvStudioApp;
use crate::dialog_helpers;
use crate::dialogs::ActiveDialog;
use crate::inspector_panel::InspectorTab;
use eframe::egui;
use pv_engine::{EngineCommand, ExportCommand};
use pv_model::WorkMode;

impl PvStudioApp {
    /// 供命令面板和 Ribbon 共用的命令 ID 触发分发
    pub fn trigger_registered_command(&mut self, ctx: &egui::Context, id: &str) {
        let di = self.suggested_diameter_mm();
        match id {
            "file.new" => {
                self.dispatch_core_command(EngineCommand::NewEmptyDocument);
            }
            "model.add_cylinder" => {
                self.open_new_dialog(ActiveDialog::new_cylinder(di));
            }
            "model.add_elliptical_head" => {
                self.open_new_dialog(ActiveDialog::new_elliptical_head(di));
            }
            "model.add_cone" => {
                self.open_new_dialog(ActiveDialog::new_cone(di));
            }
            "model.add_flange" => {
                self.open_new_dialog(ActiveDialog::new_flange(di));
            }
            "attach.add_nozzle" => {
                let dlg = ActiveDialog::new_nozzle_smart(self, false);
                self.open_new_dialog(dlg);
            }
            "attach.add_saddle" => {
                self.open_new_dialog(ActiveDialog::new_saddle(di));
            }
            "hx.stress_20k_tubes" => {
                self.dispatch_core_command(EngineCommand::ToggleStressTubeBundle);
            }
            "lining.configure" => {
                self.ui.show_inspector_panel = true;
                self.ui.inspector_tab = InspectorTab::LiningQuote;
                self.engine.status_message =
                    "已切换至右侧「内衬与报价」面板配置特种防腐内衬".to_string();
            }
            "view.fit" => self.engine.fit_current_view(),
            "view.fit_selected" => {
                self.engine.fit_selected_node();
            }
            "view.xray" => self.engine.toggle_xray(),
            "view.config_bg" => {
                if let Some(tab) = self.engine.current() {
                    let scheme = tab.viewport.export_color_scheme("当前视口方案");
                    self.open_active_dialog(ActiveDialog::ViewportConfig {
                        scheme,
                        scheme_path: crate::default_config_file_path("viewport_scheme.json"),
                        tab: 0,
                    });
                }
            }
            "view.config_input" => {
                if let Some(tab) = self.engine.current() {
                    let scheme = tab.viewport.export_color_scheme("当前视口方案");
                    self.open_active_dialog(ActiveDialog::ViewportConfig {
                        scheme,
                        scheme_path: crate::default_config_file_path("viewport_scheme.json"),
                        tab: 2,
                    });
                }
            }
            "ai.settings" => {
                self.agent.ai_modeling.show_settings = true;
            }
            "mode.toggle_workshop" => {
                let next = if self.ui_work_mode() == crate::review_mode::UiWorkMode::Workshop {
                    crate::review_mode::UiWorkMode::Design
                } else {
                    crate::review_mode::UiWorkMode::Workshop
                };
                self.set_ui_work_mode(next);
            }
            "edit.checkpoint" => {
                let count = self
                    .engine
                    .current()
                    .map(|t| t.doc.checkpoints.len() + 1)
                    .unwrap_or(1);
                self.dispatch_core_command(EngineCommand::SaveCheckpoint {
                    label: format!("方案快照 #{count}"),
                });
            }
            "edit.undo" => {
                self.dispatch_core_command(EngineCommand::Undo);
            }
            "edit.redo" => {
                self.dispatch_core_command(EngineCommand::Redo);
            }
            "edit.edit_selected" => self.open_edit_dialog_for_selected(),
            // 干涉检查与 Ribbon「干涉净距」按钮共用同一入口，行为保持一致
            "inspect.clash" => self.open_clash_check_dialog(),
            "quote.compute" => {
                self.ui.show_inspector_panel = true;
                self.ui.inspector_tab = InspectorTab::LiningQuote;
                self.dispatch_core_command(EngineCommand::ComputeQuote {
                    profile_override: None,
                });
            }
            "quote.update_profile" => {
                self.ui.show_inspector_panel = true;
                self.ui.inspector_tab = InspectorTab::LiningQuote;
                self.engine.status_message =
                    "请在报价配置中注入厂内单价与焊材定额后执行「快速报价」".to_string();
            }
            "quote.inspect_welds" => {
                self.dispatch_core_command(EngineCommand::InspectWeldSummary);
            }
            "export.step" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                let path = self.export_file_path(&format!("{tag}.stp"));
                self.dispatch_or_confirm_export(ExportCommand::ExportStep {
                    path,
                    options: pv_engine::StepExportOptions::default(),
                });
            }
            "export.dxf" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                let path = self.export_file_path(&format!("{tag}.dxf"));
                self.dispatch_or_confirm_export(ExportCommand::ExportDxf {
                    path,
                    options: pv_engine::DxfExportOptions::default(),
                });
            }
            "export.mesh" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                let path = self.export_file_path(&format!("{tag}.glb"));
                self.dispatch_or_confirm_export(ExportCommand::ExportMesh {
                    path,
                    options: pv_engine::MeshExportOptions::default(),
                });
            }
            "export.hlr_dxf" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                let path = self.export_file_path(&format!("{tag}_HLR消隐轴测图.dxf"));
                self.dispatch_or_confirm_export(ExportCommand::ExportHlrIsometricDxf {
                    path,
                    options: pv_engine::HlrDxfOptions::default(),
                });
            }
            "export.dwg" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                let path = self.export_file_path(&format!("{tag}.dwg"));
                self.dispatch_or_confirm_export(ExportCommand::ExportDwg {
                    path,
                    options: pv_engine::DwgExportOptions::default(),
                });
            }
            "export.part_drawings" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                let output_dir = self.export_file_path(&format!("{tag}_部件图集"));
                self.dispatch_or_confirm_export(ExportCommand::ExportPartDrawings {
                    output_dir,
                    encoding: pv_engine::DxfTextEncoding::AutoCadUnicode,
                    also_export_dwg: true,
                    dwg_version: pv_engine::DwgVersion::R2018,
                    selected_part_nos: None,
                });
            }
            "fea.export_inp" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                let path = self.export_file_path(&format!("{tag}_midsurface.inp"));
                self.dispatch_or_confirm_export(ExportCommand::ExportFeaInp {
                    path,
                    options: pv_engine::FeaExportOptions::default(),
                });
            }
            "sphere.calc" => self.open_sphere_quick_calc_dialog(1),
            "silo.calc" => {
                let mut inp = pv_engine::SiloDetailedInput::default();
                inp.base.diameter_mm = di.max(3000.0);
                self.open_new_dialog(ActiveDialog::SiloCalc {
                    tab: 0,
                    input: inp,
                    synced_from_model: false,
                });
            }
            "pdms.export_mac" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                let path = self.export_file_path(&format!("{tag}.mac"));
                self.dispatch_or_confirm_export(ExportCommand::ExportPdmsMacro {
                    path,
                    options: pv_engine::PdmsExportOptions::default(),
                });
            }
            "export.html_delivery" => {
                let (tag, is_ws) = self
                    .engine
                    .current()
                    .map(|t| {
                        (
                            t.doc.meta.equipment_tag.clone(),
                            t.doc.work_mode == WorkMode::Workshop,
                        )
                    })
                    .unwrap_or_else(|| ("vessel".to_string(), false));
                let path = self.export_file_path(&format!("{tag}_离线3D看图包.html"));
                self.dispatch_or_confirm_export(ExportCommand::ExportHtmlDelivery {
                    path,
                    options: pv_engine::HtmlDeliveryOptions {
                        default_workshop_mode: is_ws,
                        ..Default::default()
                    },
                });
            }
            "export.delivery_bundle" => {
                let (tag, high_hazard_medium) = self
                    .engine
                    .current()
                    .map(|t| {
                        (
                            t.doc.meta.equipment_tag.clone(),
                            t.infer_hazard_group()
                                == pv_engine::MediumHazardGroup::Group1ToxicOrExplosive,
                        )
                    })
                    .unwrap_or_else(|| ("vessel".to_string(), false));
                let output_dir = self.export_file_path(&format!("{tag}_工程交付包"));
                self.dispatch_or_confirm_export(ExportCommand::ExportDeliveryBundle {
                    output_dir,
                    dxf_opts: pv_engine::DxfExportOptions::default(),
                    step_opts: pv_engine::StepExportOptions::default(),
                    high_hazard_medium,
                    check_full_vacuum: false,
                });
            }
            "capp.generate" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                let path = self.export_file_path(&format!("{tag}_CAPP.md"));
                self.dispatch_or_confirm_export(ExportCommand::GenerateCappCard {
                    output_md_path: Some(path),
                });
            }
            "hx.wound_calc" => {
                let ((di_shell, di_src), (h, h_src)) =
                    crate::quick_calc_prefill::wound_calc_prefill(
                        self.engine.current().map(|t| &t.doc),
                    );
                self.open_new_dialog(ActiveDialog::QuickWoundCalc {
                    shell_inner_diameter_mm: di_shell,
                    bundle_height_mm: h,
                    di_from_model: di_src.is_from_model(),
                    height_from_model: h_src.is_from_model(),
                });
            }
            "model.wizard" => {
                self.open_active_dialog(ActiveDialog::EquipmentWizard(
                    pv_engine::EquipmentWizardSpec::default(),
                ));
            }
            "attach.batch_nozzles" => {
                let doc = self
                    .engine
                    .current()
                    .map(|t| t.doc.clone())
                    .unwrap_or_else(|| pv_model::presets::empty_document(0));
                self.open_new_dialog(ActiveDialog::new_nozzle_workbench(&doc, di, 1));
            }
            "assembly.duplicate" => {
                self.dispatch_core_command(EngineCommand::DuplicateAssemblyPoint {
                    assembly_index: 0,
                    offset_mm: [0.0, 0.0, 2600.0],
                });
            }
            "project.edit_meta" => self.open_tech_spec_dialog(),
            "project.material_preset" => self.open_material_preset_dialog(),
            "project.enterprise_profile" => self.open_enterprise_settings_dialog(),
            "calc.code_handbook" => self.open_code_handbook_dialog(),
            "quote.open_dialog" => self.open_quote14_dialog(),
            "bom.open_dialog" => self.open_bom_dialog(),
            "capp.open_dialog" => self.open_capp_dialog(),
            "calc.strength_report" => self.open_strength_calc_dialog(),
            "export.config_dialog" => self.open_export_config_dialog(),
            "export.dxf_preview" => self.open_dxf_preview_dialog(),
            "export.fabrication_dxf" => self.open_fab_unfold_preview_dialog(),
            "export.visible_projection_dxf" => self.open_visible_projection_preview_dialog(),
            "export.nozzle_data_csv" => {
                let tag = self
                    .engine
                    .current()
                    .map(|t| t.doc.meta.equipment_tag.clone())
                    .unwrap_or_else(|| "vessel".to_string());
                let path = self.export_file_path(&format!("{tag}_管口提资表.csv"));
                self.dispatch_or_confirm_export(ExportCommand::ExportNozzleDataCsv { path });
            }
            "file.save" => {
                let _ = self.quick_save_current_document(ctx);
            }
            "file.save_as" => {
                self.trigger_native_save_pvdoc(ctx);
            }
            "file.open" => self.trigger_native_open_project(ctx),
            "hx.floating_head" => {
                self.dispatch_core_command(EngineCommand::OpenPreset {
                    key: "aes".to_string(),
                });
            }
            "hx.tube_layout" => {
                let existing = self.engine.current().and_then(|tab| {
                    tab.selected_node
                        .and_then(|id| tab.doc.find_attachment(id))
                        .filter(|att| {
                            matches!(att.kind, pv_model::AttachmentKind::TubeBundle { .. })
                        })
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
                self.open_active_dialog(
                    existing.unwrap_or_else(|| ActiveDialog::new_tube_layout(di)),
                );
            }
            "model.add_skirt" => {
                self.open_new_dialog(ActiveDialog::new_skirt(di));
            }
            "attach.nozzle_schedule" => {
                if let Some(tab) = self.engine.current() {
                    let dlg = ActiveDialog::new_nozzle_workbench(&tab.doc, di, 0);
                    self.open_active_dialog(dlg);
                }
            }
            "ai.modeling_panel" => {
                self.ui.show_inspector_panel = true;
                self.ui.inspector_tab = InspectorTab::AiModeling;
            }
            "edit.batch_material" => {
                let default_mat = dialog_helpers::primary_shell_material(self)
                    .unwrap_or_else(|| "Q345R".to_string());
                self.open_active_dialog(ActiveDialog::BatchMaterialEdit {
                    scope: 1,
                    target_material: default_mat,
                    last_result: String::new(),
                });
            }
            "edit.batch_liquid_insulation" => {
                let cur_liq = self
                    .engine
                    .current()
                    .map(|t| t.viewport.liquid_level)
                    .unwrap_or(0.0);
                self.open_active_dialog(ActiveDialog::BatchLiquidInsulation {
                    liquid_ratio: cur_liq,
                    insulation_thk_mm: 80.0,
                    insulation_density_kg_m3: 120.0,
                });
            }
            "calc.custom_formula" => {
                let (p, c, phi, shell_st) = self
                    .engine
                    .current()
                    .map(|t| {
                        let (st, _) = t.primary_shell_stresses();
                        (
                            t.doc.meta.design_pressure_a_mpa.max(0.6),
                            t.doc.meta.corr_allow_a_mm + 0.8,
                            t.doc.meta.weld_joint_efficiency,
                            st,
                        )
                    })
                    .unwrap_or((1.6, 2.8, 0.85, 0.0));
                let s_t = if shell_st > 0.0 { shell_st } else { 170.0 };
                let di = self.suggested_diameter_mm();
                self.open_active_dialog(ActiveDialog::new_custom_calculator(
                    "圆筒内压计算厚度".to_string(),
                    "P * D / (2 * S * phi - P) + C".to_string(),
                    "mm".to_string(),
                    vec![
                        ("P".to_string(), p),
                        ("D".to_string(), di),
                        ("S".to_string(), s_t),
                        ("phi".to_string(), phi),
                        ("C".to_string(), c),
                    ],
                ));
            }
            _ => {}
        }
    }

    /// 打开球罐快捷计算预填弹窗（票4 X1：`mode` 0=瓜瓣尺寸计算 1=球罐强度计算）
    ///
    /// 预填来源：模型实测值或明确标注的默认假设，用户在弹窗确认/修改后才计算。
    pub fn open_sphere_quick_calc_dialog(&mut self, mode: u8) {
        let has_doc = self.engine.current().is_some();
        let (di, di_src) = crate::quick_calc_prefill::sphere_diameter_prefill(
            self.suggested_diameter_mm(),
            has_doc,
        );
        let (p, p_src) = crate::quick_calc_prefill::sphere_pressure_prefill(
            self.engine
                .current()
                .map(|t| t.doc.meta.design_pressure_a_mpa),
        );
        self.open_new_dialog(ActiveDialog::QuickSphereCalc {
            mode,
            inner_diameter_mm: di,
            design_pressure_mpa: p,
            band_count: if mode == 0 { 5 } else { 3 },
            di_from_model: di_src.is_from_model(),
            pressure_from_model: p_src.is_from_model(),
        });
    }

    pub(crate) fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        let modal_open = self.dialogs.active_dialog.is_some()
            || self.dialogs.project_dialog.is_some()
            || self.dialogs.show_about_dialog
            || self.dialogs.show_palette
            || self.dialogs.pending_close_action.is_some()
            || self.dialogs.pending_delete_action.is_some()
            || self.dialogs.pending_export_action.is_some()
            || self.ui.viewport_context_menu.is_some();
        if modal_open || ctx.egui_wants_keyboard_input() {
            return;
        }
        let (
            press_esc,
            press_s,
            press_f,
            press_x,
            press_w,
            press_h,
            press_shift_h,
            press_home,
            press_undo,
            press_redo,
            press_new,
            press_save,
            press_save_as,
            press_open,
            press_close_tab,
            press_dup,
            press_delete,
            std_view,
        ) = ctx.input(|i| {
            let no_mod = !i.modifiers.any();
            let shift_only = i.modifiers.shift && !i.modifiers.command && !i.modifiers.alt;
            let cmd_only = i.modifiers.command && !i.modifiers.shift && !i.modifiers.alt;
            let cmd_shift = i.modifiers.command && i.modifiers.shift && !i.modifiers.alt;
            let sv = if cmd_only {
                if i.key_pressed(egui::Key::Num1) {
                    Some(pv_viewport::StandardView::Front)
                } else if i.key_pressed(egui::Key::Num2) {
                    Some(pv_viewport::StandardView::Back)
                } else if i.key_pressed(egui::Key::Num3) {
                    Some(pv_viewport::StandardView::Left)
                } else if i.key_pressed(egui::Key::Num4) {
                    Some(pv_viewport::StandardView::Right)
                } else if i.key_pressed(egui::Key::Num5) {
                    Some(pv_viewport::StandardView::Top)
                } else if i.key_pressed(egui::Key::Num6) {
                    Some(pv_viewport::StandardView::Bottom)
                } else if i.key_pressed(egui::Key::Num7) {
                    Some(pv_viewport::StandardView::Isometric)
                } else {
                    None
                }
            } else {
                None
            };
            (
                no_mod && i.key_pressed(egui::Key::Escape),
                no_mod && i.key_pressed(egui::Key::S),
                no_mod && i.key_pressed(egui::Key::F),
                no_mod && i.key_pressed(egui::Key::X),
                no_mod && i.key_pressed(egui::Key::W),
                no_mod && i.key_pressed(egui::Key::H),
                shift_only && i.key_pressed(egui::Key::H),
                no_mod && i.key_pressed(egui::Key::Home),
                cmd_only && i.key_pressed(egui::Key::Z),
                (cmd_shift && i.key_pressed(egui::Key::Z))
                    || (cmd_only && i.key_pressed(egui::Key::Y)),
                cmd_only && i.key_pressed(egui::Key::N),
                cmd_only && i.key_pressed(egui::Key::S),
                cmd_shift && i.key_pressed(egui::Key::S),
                cmd_only && i.key_pressed(egui::Key::O),
                cmd_only && i.key_pressed(egui::Key::W),
                cmd_only && i.key_pressed(egui::Key::D),
                no_mod && (i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace)),
                sv,
            )
        });
        // 单层 Esc 状态机：测距起点 → 退出测距模式 → 取消构件/子零件/装配点选中（顶层弹窗与右键菜单已提前拦截）
        if press_esc {
            let mut cleared_sel = false;
            if let Some(tab) = self.engine.current_mut() {
                if tab.viewport.measure_mode {
                    if tab.viewport.pending_measure_start.take().is_some() {
                        self.engine.status_message = "已清除两点测距起点".to_string();
                    } else {
                        tab.viewport.measure_mode = false;
                        self.engine.status_message = "已退出两点测距模式".to_string();
                    }
                    return;
                }
                if tab.selected_node.take().is_some() {
                    cleared_sel = true;
                }
            }
            if self.ui.selected_sub_part.take().is_some() {
                cleared_sel = true;
            }
            if self.ui.selected_assembly_idx.take().is_some() {
                cleared_sel = true;
            }
            self.ui.inspector_assembly_draft = None;
            self.ui.active_field_hint = None;
            if cleared_sel {
                self.engine.status_message = "已取消选中".to_string();
            }
            return;
        }
        if press_s {
            self.dialogs.show_palette = !self.dialogs.show_palette;
            self.dialogs.palette_query.clear();
        }
        if press_f {
            self.engine.fit_current_view();
        }
        if press_home {
            self.engine
                .apply_standard_view(pv_viewport::StandardView::Isometric);
            self.engine.fit_current_view();
        }
        if let Some(sv) = std_view {
            self.engine.apply_standard_view(sv);
        }
        if press_x {
            self.engine.toggle_xray();
        }
        if press_h {
            if let Some((sel_id, mut vis)) = self.engine.current().and_then(|t| {
                let id = t.selected_node?;
                let v = t
                    .doc
                    .find_main(id)
                    .map(|m| m.visual)
                    .or_else(|| t.doc.find_attachment(id).map(|a| a.visual))?;
                Some((id, v))
            }) {
                vis.visible = false;
                self.dispatch_core_command(EngineCommand::SetPartVisual {
                    node_id: sel_id,
                    visual: vis,
                });
            }
        }
        if press_shift_h {
            self.dispatch_core_command(EngineCommand::ShowAllParts);
        }
        if press_w {
            let next = if self.ui_work_mode() == crate::review_mode::UiWorkMode::Workshop {
                crate::review_mode::UiWorkMode::Design
            } else {
                crate::review_mode::UiWorkMode::Workshop
            };
            self.set_ui_work_mode(next);
        }
        if press_undo {
            self.dispatch_core_command(EngineCommand::Undo);
        }
        if press_redo {
            self.dispatch_core_command(EngineCommand::Redo);
        }
        if press_new {
            self.dispatch_core_command(EngineCommand::NewEmptyDocument);
        }
        if press_save {
            let _ = self.quick_save_current_document(ctx);
        }
        if press_save_as {
            self.trigger_native_save_pvdoc(ctx);
        }
        if press_open {
            self.trigger_native_open_project(ctx);
        }
        if press_close_tab && self.engine.tabs.len() > 1 {
            self.request_close_tab(self.engine.active_tab);
        }
        if press_dup
            && let Some(sel_id) = self.engine.current().and_then(|t| t.selected_node)
            && self.can_mutate_geometry("复制构件")
        {
            self.engine
                .dispatch(EngineCommand::DuplicateNode { node_id: sel_id });
        }
        if press_delete
            && let Some(sel_id) = self.engine.current().and_then(|t| t.selected_node)
            && self.can_mutate_geometry("删除构件")
        {
            self.request_delete_node(sel_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 干涉检查统一入口：开启 3D 干涉高亮并打开报告弹窗（票4 杂项：两入口行为一致）
    #[test]
    fn clash_check_entry_enables_highlight_and_opens_report() {
        let mut app = PvStudioApp::new_for_test();
        app.open_clash_check_dialog();
        assert!(
            app.engine
                .current()
                .is_some_and(|t| t.viewport.highlight_clashes),
            "打开干涉检查应开启 3D 干涉与净距高亮"
        );
        assert!(
            matches!(app.dialogs.active_dialog, Some(ActiveDialog::ClashReport)),
            "打开干涉检查应弹出干涉检查报告"
        );

        // 重复触发（Ribbon 按钮连点 / 命令重复执行）不得把高亮翻转关闭
        app.open_clash_check_dialog();
        assert!(
            app.engine
                .current()
                .is_some_and(|t| t.viewport.highlight_clashes),
            "重复触发干涉检查入口只保持高亮开启，不翻转关闭"
        );
        assert!(matches!(
            app.dialogs.active_dialog,
            Some(ActiveDialog::ClashReport)
        ));
    }

    /// `inspect.clash` 注册命令走同一统一入口（行为与 Ribbon 按钮一致）
    #[test]
    fn inspect_clash_command_routes_to_shared_entry() {
        let mut app = PvStudioApp::new_for_test();
        let ctx = egui::Context::default();
        app.trigger_registered_command(&ctx, "inspect.clash");
        assert!(
            app.engine
                .current()
                .is_some_and(|t| t.viewport.highlight_clashes),
            "inspect.clash 命令应开启干涉高亮"
        );
        assert!(
            matches!(app.dialogs.active_dialog, Some(ActiveDialog::ClashReport)),
            "inspect.clash 命令应弹出干涉检查报告"
        );
    }
}
