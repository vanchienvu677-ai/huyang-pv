//! 技术特性表 + 技术要求拼装、14 列报价单与高惠三视图 BOM 业务弹窗

use super::tech_spec_dialog::{
    SOURCE_CATEGORY, SOURCE_TEST, SOURCE_VOLUME, SOURCE_WEIGHT, TECH_REQ_CUSTOM_KEY,
    TECH_REQ_DISABLED_KEY, TechSpecDerived, TechSpecForm, build_tech_req_options,
    load_tech_req_custom_clauses, load_tech_req_disabled_ids, save_tech_req_custom_clauses,
    save_tech_req_disabled_ids, validate_tech_spec_cross_fields,
};
use super::{BomDialogCache, BomViewTab, ProjectDialog, ProjectDialogFrameState, Quote14Cache};
use crate::PvStudioApp;
use crate::dialog_helpers::{
    cad_form_row, cad_modal_window_canvas, cad_modal_window_canvas_with_footer,
    exact_gb150_material, gh_group_box, gh_tab_bar, material_picker_ui,
};
use egui::{Color32, Context, CornerRadius, Frame, Grid, Margin, RichText, ScrollArea, Stroke};
use pv_engine::{
    EngineCommand, GrooveParams, GrooveType, PricingProfile, QuoteEngine, TechReqCategory,
    TechReqClause, TechReqOptions, WeightSource, assemble_document_tech_reqs, compute_groove_area,
    format_tech_reqs_numbered, round_cent,
};
use pv_model::policy::csv_escape;
use pv_model::{ProjectMeta, TechSpecKey, TechSpecMediumGroup, TechSpecMediumPhase};
use pv_standards::{CARBON_STEEL_DENSITY_KG_M3, StandardConformance};
use pv_ui_kit::theme;
use std::fmt::Write as _;
use std::sync::Arc;

pub(super) fn try_show_tech_quote_bom(
    dlg: &mut ProjectDialog,
    app: &mut PvStudioApp,
    ctx: &Context,
    frame: &mut ProjectDialogFrameState,
) -> bool {
    let close_clicked = &mut frame.close_clicked;
    let cmds = &mut frame.cmds;
    let toast_msg = &mut frame.toast_msg;

    match dlg {
        ProjectDialog::TechSpecAndMaterial { meta, mat_query } => {
            // 校验结论置顶横幅使用；修改表单后下一帧重算，保存按钮同步置灰。
            let errors = validate_tech_spec_cross_fields(meta);
            let can_save = errors.is_empty();
            let form = TechSpecForm::parse(&meta.equipment_type);
            let mut keep_open = !*close_clicked;
            let live_derived = app
                .engine
                .current()
                .map(|tab| TechSpecDerived::compute_live(tab, meta));
            if let Some(ref d) = live_derived {
                app.dialogs.tech_spec_derived = Some(d.clone());
            }
            let sel_id = app.engine.current().and_then(|t| t.selected_node);
            let shell_mat = app.engine.current().and_then(|t| {
                t.doc.assemblies.iter().find_map(|ap| {
                    ap.main_chain.iter().find_map(|mc| {
                        (!mc.material.trim().is_empty()).then(|| mc.material.clone())
                    })
                })
            });
            if mat_query.trim().is_empty() {
                *mat_query = shell_mat.clone().unwrap_or_else(|| "Q345R".to_string());
            }
            let preview_doc = app.engine.current().map(|t| {
                let mut d = t.doc.clone();
                d.meta = meta.clone();
                d
            });
            let mut apply_node_mat: Option<(pv_model::NodeId, String, f64)> = None;
            let mut apply_all_mat: Option<(String, f64)> = None;
            enum TechSpecFooterAction {
                None,
                Cancel,
                Save,
                ExportSpecCsv,
                ExportStdCsv,
            }
            let footer_act = cad_modal_window_canvas_with_footer(
                ctx,
                "pv_proj_tech_spec",
                "技术特性表与技术要求拼装",
                [760.0, 565.0],
                &mut keep_open,
                |ui| {
                    if !errors.is_empty() {
                        Frame::new()
                            .fill(Color32::from_rgb(255, 236, 236))
                            .stroke(Stroke::new(1.0, Color32::from_rgb(214, 55, 67)))
                            .corner_radius(CornerRadius::same(3))
                            .inner_margin(Margin::symmetric(8, 6))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "校验未通过（{} 项），请修正后保存：",
                                        errors.len()
                                    ))
                                    .strong()
                                    .color(Color32::from_rgb(176, 30, 45)),
                                );
                                for error in &errors {
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("•")
                                                .color(Color32::from_rgb(176, 30, 45)),
                                        );
                                        ui.label(
                                            RichText::new(error)
                                                .size(11.5)
                                                .color(theme::TEXT_PRIMARY),
                                        );
                                    });
                                }
                            });
                        ui.add_space(4.0);
                    }

                    let tab_id = egui::Id::NULL.with("pv_tech_spec_active_tab");
                    let mut active_tab = ui
                        .ctx()
                        .data_mut(|d| d.get_temp::<usize>(tab_id))
                        .unwrap_or(0)
                        .min(2);
                    gh_tab_bar(
                        ui,
                        &mut active_tab,
                        &["设计参数", "制造检验与环境载荷", "技术要求拼装"],
                    );
                    ui.ctx().data_mut(|d| d.insert_temp(tab_id, active_tab));
                    ui.add_space(6.0);

                    if active_tab == 0 {
                        let content_w = ui.available_width();
                        let field_w = (content_w - 130.0).clamp(160.0, 420.0);
                        cad_form_row(ui, 92.0, "设备位号:", |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut meta.equipment_tag)
                                    .desired_width(field_w),
                            );
                        });
                        cad_form_row(ui, 92.0, "设备名称:", |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut meta.equipment_name)
                                    .desired_width(field_w),
                            );
                        });
                        cad_form_row(ui, 92.0, "建设单位:", |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut meta.client).desired_width(field_w),
                            );
                        });
                        cad_form_row(ui, 92.0, "设计单位:", |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut meta.company_name)
                                    .desired_width(field_w),
                            );
                        });
                        cad_form_row(ui, 92.0, "设计规范:", |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut meta.design_code)
                                    .desired_width(field_w),
                            );
                        });
                        cad_form_row(ui, 92.0, "设备型式:", |ui| {
                            egui::ComboBox::from_id_salt("tech_spec_form_combo")
                                .width(field_w)
                                .selected_text(form.label())
                                .show_ui(ui, |ui| {
                                    for option in TechSpecForm::ALL {
                                        if ui
                                            .selectable_label(form == option, option.label())
                                            .clicked()
                                        {
                                            meta.equipment_type = option.label().to_string();
                                        }
                                    }
                                })
                                .response
                                .on_hover_text("按设备型式联动显示相关技术特性行");
                        });
                        cad_form_row(ui, 92.0, "设备类型:", |ui| {
                            ui.add(
                                egui::TextEdit::singleline(&mut meta.equipment_type)
                                    .desired_width(field_w),
                            );
                        });
                        ui.add_space(4.0);
                        Grid::new("tech_spec_grid")
                            .num_columns(4)
                            .spacing([12.0, 5.0])
                            .show(ui, |ui| {
                                ui.label("设计寿命 (年):");
                                ui.add(
                                    egui::DragValue::new(&mut meta.design_life_years).range(1..=50),
                                );
                                ui.label("焊接接头系数 φ:");
                                ui.add(
                                    egui::DragValue::new(&mut meta.weld_joint_efficiency)
                                        .range(0.6..=1.0)
                                        .speed(0.05),
                                );
                                ui.end_row();

                                ui.label("壳/主腔压力 (MPa):");
                                ui.add(
                                    egui::DragValue::new(&mut meta.design_pressure_a_mpa)
                                        .range(-0.1..=40.0)
                                        .speed(0.05),
                                );
                                ui.label("壳/主腔温度 (℃):");
                                ui.add(
                                    egui::DragValue::new(&mut meta.design_temp_a_c)
                                        .range(-196.0..=650.0)
                                        .speed(5.0),
                                );
                                ui.end_row();

                                if form.show_b_chamber() {
                                    ui.label("管/夹套压力 (MPa):");
                                    ui.add(
                                        egui::DragValue::new(&mut meta.design_pressure_b_mpa)
                                            .range(-0.1..=40.0)
                                            .speed(0.05),
                                    );
                                    ui.label("管/夹套温度 (℃):");
                                    ui.add(
                                        egui::DragValue::new(&mut meta.design_temp_b_c)
                                            .range(-196.0..=650.0)
                                            .speed(5.0),
                                    );
                                    ui.end_row();
                                }

                                ui.label(if form.show_b_chamber() {
                                    "腐蚀裕量 A/B (mm):"
                                } else {
                                    "腐蚀裕量 A (mm):"
                                });
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::DragValue::new(&mut meta.corr_allow_a_mm)
                                            .range(0.0..=12.0)
                                            .speed(0.5),
                                    );
                                    if form.show_b_chamber() {
                                        ui.label("/");
                                        ui.add(
                                            egui::DragValue::new(&mut meta.corr_allow_b_mm)
                                                .range(0.0..=12.0)
                                                .speed(0.5),
                                        );
                                    }
                                });
                                ui.label("介质密度 (kg/m³):");
                                ui.add(
                                    egui::DragValue::new(&mut meta.fluid_density_kg_m3)
                                        .range(1.0..=5000.0)
                                        .speed(10.0),
                                );
                                ui.end_row();

                                ui.label("介质名称:");
                                ui.text_edit_singleline(&mut meta.medium);
                                if !form.show_b_chamber() {
                                    ui.label(
                                        RichText::new("无独立管程/夹套腔")
                                            .size(10.5)
                                            .color(theme::TEXT_MUTED),
                                    );
                                    ui.label("");
                                }
                                ui.end_row();
                            });

                        // 派生字段只读回显：随表单设计压温、介质相态及分组实时联动刷新（不改动原文档直到点击保存）。
                        ui.add_space(6.0);
                        ui.separator();
                        ui.label(
                            RichText::new("派生字段（随草稿压温实时联动，只读回显）")
                                .size(11.5)
                                .strong()
                                .color(theme::ACCENT_DARK),
                        );
                        let derived = live_derived.as_ref();
                        Grid::new("tech_spec_derived_grid")
                            .num_columns(3)
                            .spacing([12.0, 4.0])
                            .show(ui, |ui| {
                                for (label, value, source) in [
                                    (
                                        "全容积 (m³):",
                                        derived
                                            .and_then(|d| d.full_volume_m3)
                                            .map(|v| format!("{v:.3}"))
                                            .unwrap_or_else(|| "—".to_string()),
                                        SOURCE_VOLUME,
                                    ),
                                    (
                                        "容器类别:",
                                        derived
                                            .and_then(|d| d.vessel_category.as_deref())
                                            .unwrap_or("—")
                                            .to_string(),
                                        SOURCE_CATEGORY,
                                    ),
                                    (
                                        "试验压力:",
                                        derived
                                            .and_then(|d| d.test_pressure.as_deref())
                                            .unwrap_or("—")
                                            .to_string(),
                                        SOURCE_TEST,
                                    ),
                                    (
                                        "净重 (kg):",
                                        derived
                                            .and_then(|d| d.net_weight_kg)
                                            .map(|v| format!("{v:.1}"))
                                            .unwrap_or_else(|| "—".to_string()),
                                        SOURCE_WEIGHT,
                                    ),
                                ] {
                                    ui.label(RichText::new(label).size(11.0).strong());
                                    ui.label(RichText::new(value).size(11.0));
                                    ui.label(
                                        RichText::new(source).size(10.0).color(theme::TEXT_MUTED),
                                    );
                                    ui.end_row();
                                }
                            });

                        // 紧凑单行材料快选（复用公共 material_picker_ui，替代旧右栏 13 张卡片）
                        ui.add_space(6.0);
                        gh_group_box(
                            ui,
                            "整机/选中构件快速统一材质（GB/T 150 材料库）",
                            |ui| {
                                let grade = mat_query.trim();
                                let rho = exact_gb150_material(
                                    if grade.is_empty() { "Q345R" } else { grade },
                                    12.0,
                                    meta.design_temp_a_c.max(20.0),
                                )
                                .density_kg_m3;
                                ui.horizontal_wrapped(|ui| {
                                    ui.label("目标材料:");
                                    material_picker_ui(
                                        ui,
                                        "tech_spec_mat_picker",
                                        mat_query,
                                        shell_mat.as_deref(),
                                        150.0,
                                    );
                                    ui.label(
                                        RichText::new(format!("ρ = {rho:.0} kg/m³"))
                                            .size(10.5)
                                            .color(theme::TEXT_MUTED),
                                    );
                                    let picked = mat_query.trim().to_string();
                                    if let Some(nid) = sel_id
                                        && ui
                                            .add_enabled(
                                                !picked.is_empty(),
                                                egui::Button::new("应用至选中构件").small(),
                                            )
                                            .clicked()
                                    {
                                        apply_node_mat = Some((nid, picked.clone(), rho));
                                    }
                                    if ui
                                        .add_enabled(
                                            !picked.is_empty(),
                                            egui::Button::new("一键应用至全机主壳体").small(),
                                        )
                                        .clicked()
                                    {
                                        apply_all_mat = Some((picked, rho));
                                    }
                                });
                            },
                        );
                    } else if active_tab == 1 {
                        cols_extra_ui(
                            ui,
                            meta,
                            form,
                            &mut app.dialogs.tech_spec_custom_key,
                            &mut app.dialogs.tech_spec_custom_value,
                        );
                        ui.add_space(6.0);
                        let all_stds = pv_standards::StandardsCatalog::all_standard_citations();
                        egui::CollapsingHeader::new(
                            RichText::new(format!(
                                "本系统采用国家标准 / 行业标准总表（{} 项，均含年号与完整标准名称）",
                                all_stds.len()
                            ))
                            .size(11.5)
                            .strong()
                            .color(theme::ACCENT_DARK),
                        )
                        .default_open(false)
                        .show(ui, |ui| {
                            let standards_w = ui.available_width();
                            ScrollArea::horizontal()
                                .id_salt("adopted_standards_hscroll")
                                .show(ui, |ui| {
                                    ui.set_max_width(standards_w);
                                    Grid::new("adopted_standards_grid")
                                        .striped(true)
                                        .num_columns(3)
                                        .spacing([12.0, 3.0])
                                        .show(ui, |ui| {
                                            ui.label(RichText::new("序号").strong());
                                            ui.label(RichText::new("标准编号（含年号）").strong());
                                            ui.label(RichText::new("完整标准名称").strong());
                                            ui.end_row();
                                            for (idx, std_ref) in all_stds.iter().enumerate() {
                                                ui.label(format!("{:02}", idx + 1));
                                                ui.label(
                                                    RichText::new(std_ref.code_with_year)
                                                        .strong()
                                                        .color(theme::ACCENT_DARK),
                                                );
                                                ui.label(format!("《{}》", std_ref.full_title));
                                                ui.end_row();
                                            }
                                        });
                                });
                        });
                    } else {
                        render_tech_req_tab(ui, ctx, meta, preview_doc.as_ref());
                    }
                },
                |ui| {
                    let mut out_act = TechSpecFooterAction::None;
                    ui.horizontal(|ui| {
                        if ui.button("导出技术特性表 CSV").clicked() {
                            out_act = TechSpecFooterAction::ExportSpecCsv;
                        }
                        if ui.button("导出采用标准清单 CSV").clicked() {
                            out_act = TechSpecFooterAction::ExportStdCsv;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("取消").size(11.5))
                                        .min_size(egui::vec2(60.0, 23.0)),
                                )
                                .clicked()
                            {
                                out_act = TechSpecFooterAction::Cancel;
                            }
                            let save_hint = if can_save {
                                "保存技术特性表到当前文档"
                            } else {
                                "请先修正顶部校验错误后再保存"
                            };
                            if ui
                                .add_enabled(
                                    can_save,
                                    egui::Button::new(
                                        RichText::new("保存技术特性表")
                                            .size(11.5)
                                            .family(theme::semibold_family())
                                            .color(Color32::WHITE),
                                    )
                                    .fill(if can_save {
                                        theme::ACCENT_BLUE
                                    } else {
                                        Color32::from_rgb(160, 170, 182)
                                    })
                                    .min_size(egui::vec2(108.0, 23.0)),
                                )
                                .on_hover_text(save_hint)
                                .clicked()
                            {
                                out_act = TechSpecFooterAction::Save;
                            }
                        });
                    });
                    out_act
                },
            );
            if !keep_open {
                *close_clicked = true;
            }
            if let Some((nid, mat, rho)) = apply_node_mat {
                cmds.push(
                    EngineCommand::ApplyMaterialToNode {
                        node_id: nid,
                        material: mat,
                        density_kg_m3: rho,
                    }
                    .into(),
                );
            }
            if let Some((mat, rho)) = apply_all_mat {
                cmds.push(
                    EngineCommand::ApplyMaterialToAllShells {
                        material: mat,
                        density_kg_m3: rho,
                    }
                    .into(),
                );
            }
            match footer_act {
                Some(TechSpecFooterAction::Cancel) => {
                    *close_clicked = true;
                }
                Some(TechSpecFooterAction::Save) if can_save => {
                    cmds.push(EngineCommand::UpdateProjectMeta { meta: meta.clone() }.into());
                    app.dialogs.project_dialog_dirty = false;
                    *close_clicked = true;
                }
                Some(TechSpecFooterAction::ExportSpecCsv) => {
                    let path =
                        app.export_file_path(&format!("{}_技术特性表.csv", meta.equipment_tag));
                    let get_extra =
                        |k: &str| meta.extra_params.get(k).map(String::as_str).unwrap_or("");
                    let number_text = |v: Option<f64>| v.map(|x| x.to_string()).unwrap_or_default();
                    let wp_text = number_text(meta.working_pressure_mpa());
                    let wt_text = number_text(meta.working_temp_c());
                    let ins_text = number_text(meta.insulation_thickness_mm());
                    let pwht_text = meta.pwht().unwrap_or("").to_string();
                    let ndt_text = meta.ndt_requirement().unwrap_or("").to_string();
                    let csv = format!(
                        "项目,数值\n设备位号,{}\n设备名称,{}\n建设单位,{}\n设计单位,{}\n设计规范,{}\n设备类型,{}\n设计寿命(年),{}\n壳程设计压力(MPa),{:.3}\n管程设计压力(MPa),{:.3}\n壳程设计温度(℃),{:.1}\n管程设计温度(℃),{:.1}\n腐蚀裕量A(mm),{:.1}\n腐蚀裕量B(mm),{:.1}\n介质名称,{}\n介质密度(kg/m3),{:.1}\n焊接接头系数,{:.2}\n基本风压Po(Pa),{}\n地面粗糙度类别,{}\n抗震设防烈度,{}\n保温层厚度(mm),{}\n场地类别,{}\n基本雪压(Pa),{}\n工作压力(MPa),{}\n工作温度(℃),{}\n充装系数,{}\n焊后热处理,{}\n介质特性,{}\n安全技术规范,{}\n焊接规程,{}\n焊材标准,{}\n无损检测要求,{}\n油漆包装运输,{}\n",
                        csv_escape(&meta.equipment_tag),
                        csv_escape(&meta.equipment_name),
                        csv_escape(&meta.client),
                        csv_escape(&meta.company_name),
                        csv_escape(&meta.design_code),
                        csv_escape(&meta.equipment_type),
                        meta.design_life_years,
                        meta.design_pressure_a_mpa,
                        meta.design_pressure_b_mpa,
                        meta.design_temp_a_c,
                        meta.design_temp_b_c,
                        meta.corr_allow_a_mm,
                        meta.corr_allow_b_mm,
                        csv_escape(&meta.medium),
                        meta.fluid_density_kg_m3,
                        meta.weld_joint_efficiency,
                        csv_escape(get_extra("基本风压Po(Pa)")),
                        csv_escape(get_extra("地面粗糙度类别")),
                        csv_escape(get_extra("抗震设防烈度")),
                        csv_escape(&ins_text),
                        csv_escape(get_extra("场地类别")),
                        csv_escape(get_extra("基本雪压(Pa)")),
                        csv_escape(&wp_text),
                        csv_escape(&wt_text),
                        csv_escape(get_extra("充装系数")),
                        csv_escape(&pwht_text),
                        csv_escape(get_extra("介质特性")),
                        csv_escape(get_extra("安全技术规范")),
                        csv_escape(get_extra("焊接规程")),
                        csv_escape(get_extra("焊材标准")),
                        csv_escape(&ndt_text),
                        csv_escape(get_extra("油漆包装运输")),
                    );
                    app.request_export_text_file("设备技术特性表 (CSV)", path, csv);
                }
                Some(TechSpecFooterAction::ExportStdCsv) => {
                    let all_stds = pv_standards::StandardsCatalog::all_standard_citations();
                    let path =
                        app.export_file_path(&format!("{}_采用标准清单.csv", meta.equipment_tag));
                    let mut csv = String::from("序号,标准编号(含年号),完整标准名称,完整引用\n");
                    for (idx, s) in all_stds.iter().enumerate() {
                        let _ = writeln!(
                            csv,
                            "{},{},{},{}",
                            idx + 1,
                            csv_escape(s.code_with_year),
                            csv_escape(&format!("《{}》", s.full_title)),
                            csv_escape(&s.display_full())
                        );
                    }
                    app.request_export_text_file("采用标准清单 (CSV)", path, csv);
                }
                None | Some(TechSpecFooterAction::None | TechSpecFooterAction::Save) => {}
            }
        }
        ProjectDialog::Quote14 {
            profile,
            show_profile_editor,
            cache,
        } => {
            let mut keep_open = !*close_clicked;
            let footer_action = cad_modal_window_canvas_with_footer(
                ctx,
                "pv_proj_quote14",
                "压力容器 14 列设备报价单与单价配置",
                [840.0, 580.0],
                &mut keep_open,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("配置表名称:").size(11.5));
                        ui.add(
                            egui::TextEdit::singleline(&mut profile.profile_name)
                                .desired_width(180.0),
                        );
                        ui.checkbox(show_profile_editor, "展开厂内单价与费率配置面板");
                    });

                    if *show_profile_editor {
                        ui.add_space(4.0);
                        Frame::new()
                            .fill(theme::SURFACE_TOP)
                            .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(
                                        "厂内单价与定额（填 0 表示未配置/TBD，绝不硬编码编造单价）",
                                    )
                                    .size(11.0)
                                    .color(theme::TEXT_SECONDARY),
                                );
                                ui.add_space(4.0);
                                Grid::new("pricing_edit_grid")
                                    .num_columns(6)
                                    .spacing([8.0, 4.0])
                                    .show(ui, |ui| {
                                        opt_f64_cell(
                                            ui,
                                            "碳钢板(元/kg)",
                                            &mut profile.carbon_steel_price_cny_per_kg,
                                            0.5,
                                        );
                                        opt_f64_cell(
                                            ui,
                                            "不锈钢(元/kg)",
                                            &mut profile.stainless_steel_price_cny_per_kg,
                                            0.5,
                                        );
                                        opt_f64_cell(
                                            ui,
                                            "利用率(0~1)",
                                            &mut profile.material_utilization_ratio,
                                            0.05,
                                        );
                                        ui.end_row();

                                        opt_f64_cell(
                                            ui,
                                            "标准件(元/kg)",
                                            &mut profile.standard_part_price_cny_per_kg,
                                            0.5,
                                        );
                                        opt_f64_cell(
                                            ui,
                                            "冷作费(元/吨)",
                                            &mut profile.cold_work_cny_per_ton,
                                            100.0,
                                        );
                                        opt_f64_cell(
                                            ui,
                                            "管板钻孔(元/孔)",
                                            &mut profile.tubesheet_drill_cny_per_hole,
                                            1.0,
                                        );
                                        ui.end_row();

                                        opt_f64_cell(
                                            ui,
                                            "焊工费(元/h)",
                                            &mut profile.welding_labor_cny_per_hr,
                                            5.0,
                                        );
                                        opt_f64_cell(
                                            ui,
                                            "RT拍片(元/张)",
                                            &mut profile.rt_film_cny_each,
                                            5.0,
                                        );
                                        opt_f64_cell(
                                            ui,
                                            "油漆(元/m²)",
                                            &mut profile.carbon_paint_cny_per_m2,
                                            5.0,
                                        );
                                        ui.end_row();

                                        opt_f64_cell(
                                            ui,
                                            "管理费率(0~1)",
                                            &mut profile.overhead_rate,
                                            0.01,
                                        );
                                        opt_f64_cell(
                                            ui,
                                            "利润率(0~1)",
                                            &mut profile.profit_rate,
                                            0.01,
                                        );
                                        ui.label("增值税率:");
                                        ui.add(
                                            egui::DragValue::new(&mut profile.vat_rate)
                                                .range(0.0..=0.25)
                                                .speed(0.01),
                                        );
                                        ui.end_row();
                                    });
                                ui.horizontal(|ui| {
                                    ui.checkbox(
                                        &mut profile.saddle_use_solid_weight_override,
                                        "鞍座改用 3D 实体重覆盖官标重（防偏轻校核）",
                                    );
                                    if ui.small_button("保存单价表 JSON").clicked() {
                                        let path = app.export_file_path("pricing_profile.json");
                                        match serde_json::to_string_pretty(profile) {
                                            Ok(json) => app.request_export_text_file(
                                                "报价单价配置 (JSON)",
                                                path,
                                                json,
                                            ),
                                            Err(e) => *toast_msg = Some(format!("序列化失败: {e}")),
                                        }
                                    }
                                    if ui.small_button("加载单价表 JSON").clicked() {
                                        let path = app.export_file_path("pricing_profile.json");
                                        match std::fs::read_to_string(&path).and_then(|s| {
                                            serde_json::from_str::<PricingProfile>(&s)
                                                .map_err(std::io::Error::other)
                                        }) {
                                            Ok(loaded) => {
                                                *profile = loaded;
                                                *toast_msg =
                                                    Some(format!("已从 {path} 加载单价配置表"));
                                            }
                                            Err(e) => {
                                                *toast_msg = Some(format!("加载 {path} 失败: {e}"));
                                            }
                                        }
                                    }
                                });
                            });
                    }

                    ui.separator();
                    // 按 (tab_uid, scene_revision, profile) 缓存 14 列报价结果，避免每帧重算
                    if let Some(tab) = app.engine.current() {
                        let need_rebuild = cache.as_ref().is_none_or(|c| {
                            c.tab_uid != tab.tab_uid
                                || c.scene_revision != tab.scene.revision
                                || c.profile != *profile
                        });
                        if need_rebuild {
                            let rep = QuoteEngine::evaluate(&tab.doc, &tab.scene, profile)
                                .ok()
                                .map(Arc::new);
                            *cache = Some(Box::new(Quote14Cache {
                                tab_uid: tab.tab_uid,
                                scene_revision: tab.scene.revision,
                                profile: profile.clone(),
                                report: rep,
                            }));
                        }
                    } else {
                        *cache = None;
                    }
                    if let Some(rep) = cache.as_ref().and_then(|c| c.report.as_ref()) {
                        let c = &rep.columns;
                        // 顶部 4 卡核心造价 KPI 摘要带（借鉴高惠 Web 成本估算弹窗视觉层次）
                        let mat_lining_total = round_cent(
                            c.col01_main_material + c.col02_standard_parts + c.col03_lining_cost,
                        );
                        let fab_mgmt_total = round_cent(
                            c.col04_welding_consumables
                                + c.col05_cold_machining
                                + c.col06_welding_labor
                                + c.col07_ndt_inspection
                                + c.col08_pwht
                                + c.col09_surface_coating
                                + c.col10_packing_transport
                                + c.col11_design_mgmt,
                        );
                        let mat_has_tbd =
                            rep.column_is_tbd(1) || rep.column_is_tbd(2) || rep.column_is_tbd(3);
                        let fab_has_tbd = (4..=11).any(|idx| rep.column_is_tbd(idx));
                        let mat_val_txt = if mat_has_tbd && mat_lining_total.abs() < 1e-6 {
                            "TBD".to_string()
                        } else if mat_has_tbd {
                            format!("¥{mat_lining_total:.0}+")
                        } else {
                            format!("¥{mat_lining_total:.0}")
                        };
                        let fab_val_txt = if fab_has_tbd && fab_mgmt_total.abs() < 1e-6 {
                            "TBD".to_string()
                        } else if fab_has_tbd {
                            format!("¥{fab_mgmt_total:.0}+")
                        } else {
                            format!("¥{fab_mgmt_total:.0}")
                        };
                        let vat_pct = (profile.vat_rate * 100.0).round();
                        let total_incl_txt =
                            rep.format_column_amount(14, c.col14_tax_inclusive_total);
                        let per_kg_txt = if rep.bom.total_net_weight_kg > 1e-3
                            && c.col14_tax_inclusive_total > 1e-6
                        {
                            format!(
                                "¥{:.1} /kg",
                                c.col14_tax_inclusive_total / rep.bom.total_net_weight_kg
                            )
                        } else {
                            "TBD".to_string()
                        };

                        ui.columns(4, |cols| {
                            let render_kpi =
                                |ui: &mut egui::Ui,
                                 title: &str,
                                 value: &str,
                                 sub: &str,
                                 fill: Color32,
                                 stroke_col: Color32,
                                 val_col: Color32| {
                                    Frame::new()
                                        .fill(fill)
                                        .stroke(Stroke::new(1.0, stroke_col))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::symmetric(10, 7))
                                        .show(ui, |ui| {
                                            ui.set_min_width(ui.available_width());
                                            ui.label(
                                                RichText::new(title)
                                                    .size(10.5)
                                                    .color(theme::TEXT_SECONDARY),
                                            );
                                            ui.add_space(2.0);
                                            ui.label(
                                                RichText::new(value)
                                                    .size(15.5)
                                                    .strong()
                                                    .color(val_col),
                                            );
                                            ui.add_space(1.0);
                                            ui.label(
                                                RichText::new(sub)
                                                    .size(10.0)
                                                    .color(theme::TEXT_MUTED),
                                            );
                                        });
                                };

                            render_kpi(
                                &mut cols[0],
                                "主材、标准件与内衬",
                                &mat_val_txt,
                                &format!("设备净重 {:.1} kg", rep.bom.total_net_weight_kg),
                                theme::SURFACE_TOP,
                                theme::BORDER_LIGHT,
                                theme::TEXT_PRIMARY,
                            );
                            render_kpi(
                                &mut cols[1],
                                "加工、检测与管理费",
                                &fab_val_txt,
                                &format!(
                                    "焊缝 {:.1} m · 含冷作/NDT/涂装",
                                    rep.welds.total_weld_length_m
                                ),
                                theme::SURFACE_TOP,
                                theme::BORDER_LIGHT,
                                theme::TEXT_PRIMARY,
                            );
                            render_kpi(
                                &mut cols[2],
                                &format!("含税出厂总报价 ({vat_pct:.0}% VAT)"),
                                &total_incl_txt,
                                &format!(
                                    "不含税 ¥{:.0} · 利润 ¥{:.0}",
                                    round_cent(c.col12_total_cost),
                                    round_cent(c.col13_profit)
                                ),
                                Color32::from_rgb(255, 251, 235),
                                Color32::from_rgb(245, 158, 11),
                                Color32::from_rgb(180, 83, 9),
                            );
                            render_kpi(
                                &mut cols[3],
                                "综合含税公斤单价",
                                &per_kg_txt,
                                &format!(
                                    "单吨成本 ¥{:.0}/t · {}",
                                    c.unit_cost_cny_per_ton, rep.tsg21_category
                                ),
                                Color32::from_rgb(239, 246, 255),
                                Color32::from_rgb(147, 197, 253),
                                Color32::from_rgb(29, 78, 216),
                            );
                        });

                        ui.add_space(6.0);
                        if !rep.missing_tbd_fields.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "⚠ 尚有 {} 项核心厂内单价/费率待录入 (TBD)：{}",
                                    rep.missing_tbd_fields.len(),
                                    rep.missing_tbd_fields.join(", ")
                                ))
                                .size(11.0)
                                .color(Color32::from_rgb(186, 102, 16)),
                            );
                            ui.add_space(2.0);
                        }
                        let rows = [
                            (
                                "第01列",
                                "主材费（碳钢/不锈钢/复合板）",
                                c.col01_main_material,
                            ),
                            (
                                "第02列",
                                "外购标准件及附件费（法兰/螺栓/垫片）",
                                c.col02_standard_parts,
                            ),
                            ("第03列", "特种防腐内衬费", c.col03_lining_cost),
                            ("第04列", "焊材与保护气费", c.col04_welding_consumables),
                            (
                                "第05列",
                                "冷作与机加工费（含管板钻孔）",
                                c.col05_cold_machining,
                            ),
                            ("第06列", "焊接人工费", c.col06_welding_labor),
                            (
                                "第07列",
                                "无损检测与检验试验费（RT/PT/水压/电火花）",
                                c.col07_ndt_inspection,
                            ),
                            ("第08列", "焊后热处理 (PWHT) 费", c.col08_pwht),
                            (
                                "第09列",
                                "表面处理与涂装费（油漆/酸洗钝化）",
                                c.col09_surface_coating,
                            ),
                            ("第10列", "包装与运输吊装费", c.col10_packing_transport),
                            ("第11列", "设计、监检与工厂管理费", c.col11_design_mgmt),
                            (
                                "第12列",
                                "制造成本小计（不含税）= sum(01..11)",
                                c.col12_total_cost,
                            ),
                            ("第13列", "预期利润", c.col13_profit),
                            (
                                "第14列",
                                "含税出厂总报价（含增值税）",
                                c.col14_tax_inclusive_total,
                            ),
                        ];
                        // 纵向滚动已由弹窗外壳统一接管，表格仅保留横向滚动，避免双纵向滚动条
                        ScrollArea::horizontal()
                            .id_salt("quote14_table_hscroll")
                            .show(ui, |ui| {
                                Grid::new("quote14_table")
                                    .striped(true)
                                    .num_columns(3)
                                    .spacing([16.0, 4.0])
                                    .show(ui, |ui| {
                                        ui.label(RichText::new("列号").strong());
                                        ui.label(RichText::new("14 列费用项目").strong());
                                        ui.label(
                                            RichText::new("金额（元 CNY，按分圆整）").strong(),
                                        );
                                        ui.end_row();
                                        for (idx, (col_no, desc, val)) in rows.iter().enumerate() {
                                            let col_idx = u8::try_from(idx + 1).unwrap_or(14);
                                            let is_tbd = rep.column_is_tbd(col_idx);
                                            let amt_txt = rep.format_column_amount(col_idx, *val);
                                            let highlight = idx == 11 || idx == 13;
                                            let txt_col = if idx == 13 {
                                                theme::ACCENT_DARK
                                            } else {
                                                theme::TEXT_PRIMARY
                                            };
                                            let amt_col = if is_tbd {
                                                Color32::from_rgb(186, 102, 16)
                                            } else {
                                                txt_col
                                            };
                                            ui.label(
                                                RichText::new(*col_no).color(txt_col).strong(),
                                            );
                                            if highlight {
                                                ui.label(
                                                    RichText::new(*desc).color(txt_col).strong(),
                                                );
                                                ui.label(
                                                    RichText::new(amt_txt).color(amt_col).strong(),
                                                );
                                            } else {
                                                ui.label(*desc);
                                                ui.label(RichText::new(amt_txt).color(amt_col));
                                            }
                                            ui.end_row();
                                        }
                                    });
                            });
                        ui.add_space(4.0);
                        egui::CollapsingHeader::new(
                            RichText::new("🔧 焊接节点坡口型式配置与熔敷量试算 (GB/T 985.1)")
                                .size(11.5)
                                .strong()
                                .color(theme::ACCENT_DARK),
                        )
                        .id_salt("quote14_groove_cfg_hdr")
                        .default_open(false)
                        .show(ui, |ui| {
                            let gp_id = egui::Id::NULL.with("pv_quote14_groove_params");
                            let mut gp = ctx
                                .data_mut(|d| d.get_temp::<GrooveParams>(gp_id))
                                .unwrap_or_else(|| GrooveParams::single_v(14.0, 2.0, 2.0, 60.0, 2.5, 2.0));
                            ui.horizontal_wrapped(|ui| {
                                ui.label("坡口型式:");
                                for (gt, lbl) in [
                                    (GrooveType::SquareI, "I形对接"),
                                    (GrooveType::SingleV, "单V形"),
                                    (GrooveType::DoubleX, "X形(双V)"),
                                    (GrooveType::SingleU, "单U形"),
                                    (GrooveType::FilletDouble, "双面角焊缝"),
                                ] {
                                    if ui.radio_value(&mut gp.groove_type, gt, lbl).clicked() {
                                        if matches!(gt, GrooveType::DoubleX | GrooveType::FilletDouble) {
                                            gp.double_sided = true;
                                            gp.front_depth_ratio = 0.5;
                                        }
                                        if matches!(gt, GrooveType::SingleU) && gp.u_root_radius_mm < 1.0 {
                                            gp.u_root_radius_mm = 6.0;
                                            gp.groove_angle_deg = 20.0;
                                        }
                                        if matches!(gt, GrooveType::FilletDouble) && gp.fillet_leg_mm < 1.0 {
                                            gp.fillet_leg_mm = (gp.thickness_mm * 0.7).clamp(6.0, 20.0);
                                        }
                                    }
                                }
                            });
                            ui.horizontal_wrapped(|ui| {
                                ui.label("板厚 δ:");
                                ui.add(egui::DragValue::new(&mut gp.thickness_mm).range(4.0..=150.0).speed(0.5).suffix("mm"));
                                if matches!(gp.groove_type, GrooveType::FilletSingle | GrooveType::FilletDouble) {
                                    ui.label("焊脚 K:");
                                    ui.add(egui::DragValue::new(&mut gp.fillet_leg_mm).range(3.0..=30.0).speed(0.5).suffix("mm"));
                                } else {
                                    ui.label("间隙 b:");
                                    ui.add(egui::DragValue::new(&mut gp.root_gap_mm).range(0.0..=6.0).speed(0.2).suffix("mm"));
                                    ui.label("钝边 p:");
                                    ui.add(egui::DragValue::new(&mut gp.root_face_mm).range(0.0..=6.0).speed(0.2).suffix("mm"));
                                    if !matches!(gp.groove_type, GrooveType::SquareI) {
                                        ui.label("坡口角 α:");
                                        ui.add(egui::DragValue::new(&mut gp.groove_angle_deg).range(10.0..=90.0).speed(1.0).suffix("°"));
                                    }
                                    ui.label("余高 h:");
                                    ui.add(egui::DragValue::new(&mut gp.cap_height_mm).range(0.0..=6.0).speed(0.2).suffix("mm"));
                                }
                            });
                            match compute_groove_area(&gp) {
                                Ok(br) => {
                                    let kg_per_m = br.total_area_mm2 * 1e-6 * CARBON_STEEL_DENSITY_KG_M3;
                                    let est_total_kg = kg_per_m * rep.welds.total_weld_length_m;
                                    ui.label(
                                        RichText::new(format!(
                                            "坡口主体: {:.1} mm² | 余高: {:.1} mm² | 总熔敷截面: {:.1} mm² (顶宽 {:.1} mm) → 每米熔敷 {:.2} kg/m（按当前整机 {:.2}m 焊缝估算 {:.1} kg）",
                                            br.groove_body_area_mm2,
                                            br.reinforcement_area_mm2,
                                            br.total_area_mm2,
                                            br.front_top_width_mm,
                                            kg_per_m,
                                            rep.welds.total_weld_length_m,
                                            est_total_kg
                                        ))
                                        .size(10.6)
                                        .color(theme::WORKSHOP_GREEN),
                                    );
                                }
                                Err(e) => {
                                    ui.label(
                                        RichText::new(format!("坡口参数校核提示: {e}"))
                                            .size(10.5)
                                            .color(Color32::from_rgb(196, 62, 42)),
                                    );
                                }
                            }
                            ctx.data_mut(|d| d.insert_temp(gp_id, gp));
                        });
                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(format!(
                                "划类: {} | 单吨成本: ¥{:.0}/t | 焊缝: {:.2}m | 审计校验: {}",
                                rep.tsg21_category,
                                c.unit_cost_cny_per_ton,
                                rep.welds.total_weld_length_m,
                                if c.audit_invariants_ok() {
                                    "通过"
                                } else {
                                    "异常"
                                }
                            ));
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.button("导出 14 列报价单 CSV").clicked() {
                                        let path = app.export_file_path(&format!(
                                            "{}_14列报价单.csv",
                                            rep.equipment_tag
                                        ));
                                        let mut csv =
                                            String::from("列号,费用项目,金额(元),单价状态\n");
                                        for (idx, (col_no, desc, val)) in rows.iter().enumerate() {
                                            let col_idx = u8::try_from(idx + 1).unwrap_or(14);
                                            let is_tbd = rep.column_is_tbd(col_idx);
                                            let val_cell =
                                                if is_tbd && round_cent(*val).abs() < 1e-6 {
                                                    "TBD".to_string()
                                                } else {
                                                    format!("{:.2}", round_cent(*val))
                                                };
                                            let status = if is_tbd { "TBD" } else { "已核定" };
                                            let _ = writeln!(
                                                csv,
                                                "{col_no},{},{val_cell},{status}",
                                                csv_escape(desc)
                                            );
                                        }
                                        app.request_export_text_file("14 列报价单 (CSV)", path, csv)
                                    }
                                },
                            );
                        });
                    }
                },
                |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let apply_clicked = ui
                            .add(
                                egui::Button::new(
                                    RichText::new("应用单价并重算 14 列报价").color(Color32::WHITE),
                                )
                                .fill(theme::ACCENT_BLUE),
                            )
                            .clicked();
                        if ui.button("关闭").clicked() {
                            *close_clicked = true;
                        }
                        apply_clicked
                    })
                    .inner
                },
            );
            if footer_action == Some(true) {
                match crate::review_mode::quote_apply_policy(app.review.review_mode_active) {
                    crate::review_mode::QuoteApplyPolicy::ConfirmFirst => {
                        // 审图模式下报价单价「可改但需确认并在横幅注明」：
                        // 暂不写入，先弹确认框（确认后才写入并置顶部横幅）
                        app.dialogs.confirm_review_quote_apply = true;
                    }
                    crate::review_mode::QuoteApplyPolicy::ApplyNow => {
                        cmds.push(
                            EngineCommand::UpdatePricingProfile {
                                profile: profile.clone(),
                            }
                            .into(),
                        );
                        cmds.push(
                            EngineCommand::ComputeQuote {
                                profile_override: Some(profile.clone()),
                            }
                            .into(),
                        );
                        // 单价已写入文档，不再视为未保存修改
                        app.dialogs.project_dialog_dirty = false;
                    }
                }
            }
            if !keep_open {
                *close_clicked = true;
            }
        }
        ProjectDialog::BomTable {
            active_tab,
            filter_text,
            cache,
        } => {
            let include_internals = app
                .engine
                .current()
                .is_none_or(|t| t.doc.meta.bom_include_tower_internals);
            let mut toggle_internals: Option<bool> = None;
            let mut dbl_focus_target: Option<(String, Option<String>)> = None;
            let mut export_xlsx_clicked = false;
            let mut keep_open = !*close_clicked;
            cad_modal_window_canvas(
                ctx,
                "pv_proj_bom_table",
                "压力容器 BOM 零部件明细表 / 材料采购汇总表 / 管口成套表",
                [1140.0, 600.0],
                &mut keep_open,
                |ui| {
                    if let Some(tab) = app.engine.current() {
                        let need_rebuild = cache.as_ref().is_none_or(|c| {
                            c.tab_uid != tab.tab_uid || c.scene_revision != tab.scene.revision
                        });
                        if need_rebuild {
                            let rep = tab.quote_cache.clone().or_else(|| {
                                QuoteEngine::evaluate(&tab.doc, &tab.scene, &tab.pricing_profile)
                                    .ok()
                                    .map(Arc::new)
                            });
                            *cache = Some(Box::new(BomDialogCache {
                                tab_uid: tab.tab_uid,
                                scene_revision: tab.scene.revision,
                                equipment_name: tab.doc.meta.equipment_name.clone(),
                                report: rep,
                            }));
                        }
                    } else {
                        *cache = None;
                    }
                    if let Some((eq_name, rep)) = cache
                        .as_ref()
                        .and_then(|c| c.report.as_ref().map(|r| (c.equipment_name.as_str(), r)))
                    {
                        let bom = &rep.bom;
                        ui.horizontal(|ui| {
                            let mut inc = include_internals;
                            if ui
                                .checkbox(&mut inc, "塔内件（塔盘/填料/除沫器）计入重量与报价")
                                .on_hover_text("甲供或另行采购时取消勾选：BOM 明细剔除塔内件，净重与 14 列报价随之重算；3D 三态重量与支承圈焊缝不变")
                                .changed()
                            {
                                toggle_internals = Some(inc);
                            }
                        });
                        // 顶部 4 卡 BOM 核心工程量 KPI 摘要带
                        ui.columns(4, |cols| {
                            let render_bom_kpi =
                                |ui: &mut egui::Ui,
                                 title: &str,
                                 value: &str,
                                 sub: &str,
                                 fill: Color32,
                                 stroke_col: Color32,
                                 val_col: Color32| {
                                    Frame::new()
                                        .fill(fill)
                                        .stroke(Stroke::new(1.0, stroke_col))
                                        .corner_radius(CornerRadius::same(6))
                                        .inner_margin(Margin::symmetric(10, 7))
                                        .show(ui, |ui| {
                                            ui.set_min_width(ui.available_width());
                                            ui.label(
                                                RichText::new(title)
                                                    .size(10.5)
                                                    .color(theme::TEXT_SECONDARY),
                                            );
                                            ui.add_space(2.0);
                                            ui.label(
                                                RichText::new(value)
                                                    .size(14.5)
                                                    .strong()
                                                    .color(val_col),
                                            );
                                            ui.add_space(1.0);
                                            ui.label(
                                                RichText::new(sub)
                                                    .size(10.0)
                                                    .color(theme::TEXT_MUTED),
                                            );
                                        });
                                };

                            render_bom_kpi(
                                &mut cols[0],
                                "设备金属总净重",
                                &format!("{:.1} kg", bom.total_net_weight_kg),
                                &format!(
                                    "碳钢 {:.0} · 不锈钢 {:.0} · 复合板 {:.0} kg",
                                    bom.carbon_steel_weight_kg,
                                    bom.stainless_steel_weight_kg,
                                    bom.clad_plate_weight_kg
                                ),
                                Color32::from_rgb(239, 246, 255),
                                Color32::from_rgb(147, 197, 253),
                                Color32::from_rgb(29, 78, 216),
                            );
                            render_bom_kpi(
                                &mut cols[1],
                                "零部件与外购标准件",
                                &format!("{} 项 · {} 套螺栓", bom.items.len(), bom.total_bolts),
                                &format!("外购标准件重 {:.1} kg", bom.standard_parts_weight_kg),
                                theme::SURFACE_TOP,
                                theme::BORDER_LIGHT,
                                theme::TEXT_PRIMARY,
                            );
                            let area_sub = if bom.total_heat_transfer_area_m2 > 0.0 {
                                format!(
                                    "换热管束 {:.2} m² · 钻孔 {} 孔",
                                    bom.total_heat_transfer_area_m2, bom.total_tubesheet_holes
                                )
                            } else {
                                format!(
                                    "管板钻孔 {} 孔（衬里内/油漆外）",
                                    bom.total_tubesheet_holes
                                )
                            };
                            render_bom_kpi(
                                &mut cols[2],
                                "衬里内 / 油漆外表面积",
                                &format!(
                                    "{:.2} / {:.2} m²",
                                    bom.total_lining_inner_area_m2, bom.total_paint_outer_area_m2
                                ),
                                &area_sub,
                                Color32::from_rgb(240, 253, 244),
                                Color32::from_rgb(134, 239, 172),
                                Color32::from_rgb(21, 128, 61),
                            );
                            render_bom_kpi(
                                &mut cols[3],
                                "设备几何总容积",
                                &format!("{:.3} m³", bom.total_internal_volume_m3),
                                &format!("{} · {eq_name}", rep.equipment_tag),
                                theme::SURFACE_TOP,
                                theme::BORDER_LIGHT,
                                theme::TEXT_PRIMARY,
                            );
                        });

                        ui.add_space(4.0);
                        // 三视图切换页签 + 实时过滤
                        let mut bom_tab_idx = match *active_tab {
                            BomViewTab::DetailBySection => 0usize,
                            BomViewTab::MaterialSummary => 1usize,
                            BomViewTab::NozzleGrouped => 2usize,
                        };
                        gh_tab_bar(
                            ui,
                            &mut bom_tab_idx,
                            &[
                                "一、零部件明细表（结构分组）",
                                "二、材料采购汇总表",
                                "三、管口成套明细表",
                            ],
                        );
                        *active_tab = match bom_tab_idx {
                            1 => BomViewTab::MaterialSummary,
                            2 => BomViewTab::NozzleGrouped,
                            _ => BomViewTab::DetailBySection,
                        };
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("筛选:")
                                    .size(11.0)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            ui.add(
                                egui::TextEdit::singleline(filter_text)
                                    .hint_text("零件名/材料/图号标准/管口位号...")
                                    .desired_width(240.0),
                            );
                        });
                        ui.add_space(3.0);

                        let q = filter_text.trim().to_lowercase();
                        match active_tab {
                            BomViewTab::DetailBySection => {
                                ScrollArea::both()
                                    .id_salt("gh_bom_detail_scroll")
                                    .max_height(385.0)
                                    .show(ui, |ui| {
                                        Grid::new("gh_bom_detail_grid")
                                            .striped(true)
                                            .num_columns(14)
                                            .spacing([8.0, 3.0])
                                            .show(ui, |ui| {
                                                for h in [
                                                    "件号",
                                                    "图号/标准号（含年号全称）",
                                                    "零件名称",
                                                    "规格描述",
                                                    "工艺下料尺寸",
                                                    "材料",
                                                    "数量",
                                                    "备件",
                                                    "单重(kg)",
                                                    "总重(kg)",
                                                    "内面积(m²)",
                                                    "外面积(m²)",
                                                    "工艺路线",
                                                    "标准符合性 / 偏差说明",
                                                ] {
                                                    ui.label(
                                                        RichText::new(h)
                                                            .size(11.0)
                                                            .family(theme::semibold_family())
                                                            .color(theme::ACCENT_DARK),
                                                    );
                                                }
                                                ui.end_row();

                                                let sections = [
                                                    "一、主体承压构件",
                                                    "二、工艺管口及人孔组件",
                                                    "三、支座、吊耳及结构附件",
                                                ];
                                                let mut item_no = 1_usize;
                                                for sec in sections {
                                                    let sec_items: Vec<_> = bom
                                                        .items
                                                        .iter()
                                                        .filter(|it| {
                                                            it.category.gaohui_section() == sec
                                                        })
                                                        .filter(|it| {
                                                            if q.is_empty() {
                                                                return true;
                                                            }
                                                            let std_str = match &it.weight_source {
                                                                WeightSource::StandardTable {
                                                                    standard,
                                                                } => standard.as_str(),
                                                                WeightSource::GeometricFallback => {
                                                                    "自制件"
                                                                }
                                                                WeightSource::Estimated {
                                                                    basis,
                                                                } => basis.as_str(),
                                                            };
                                                            it.name.to_lowercase().contains(&q)
                                                                || it
                                                                    .material
                                                                    .to_lowercase()
                                                                    .contains(&q)
                                                                || it
                                                                    .spec
                                                                    .to_lowercase()
                                                                    .contains(&q)
                                                                || std_str
                                                                    .to_lowercase()
                                                                    .contains(&q)
                                                                || it
                                                                    .standard_status
                                                                    .format_standard_column()
                                                                    .to_lowercase()
                                                                    .contains(&q)
                                                                || it
                                                                    .nozzle_group
                                                                    .as_deref()
                                                                    .unwrap_or("")
                                                                    .to_lowercase()
                                                                    .contains(&q)
                                                        })
                                                        .collect();
                                                    if sec_items.is_empty() {
                                                        continue;
                                                    }
                                                    // 分组标题行
                                                    ui.label(
                                                        RichText::new("▸")
                                                            .strong()
                                                            .color(theme::ACCENT_DARK),
                                                    );
                                                    ui.label(
                                                        RichText::new(sec)
                                                            .strong()
                                                            .color(theme::ACCENT_DARK),
                                                    );
                                                    for _ in 0..12 {
                                                        ui.label("");
                                                    }
                                                    ui.end_row();

                                                    let mut sec_wt = 0.0;
                                                    let mut sec_in = 0.0;
                                                    let mut sec_out = 0.0;
                                                    for it in &sec_items {
                                                        ui.label(format!("{:02}", item_no));
                                                        if it.standard_status.is_modified() {
                                                            ui.label(
                                                                RichText::new(it.standard_status.format_standard_column())
                                                                    .size(10.5)
                                                                    .strong()
                                                                    .color(Color32::from_rgb(206, 32, 32)),
                                                            );
                                                        } else if matches!(
                                                            it.standard_status,
                                                            StandardConformance::CustomNonStandard { .. }
                                                        ) {
                                                            ui.label(
                                                                RichText::new(it.standard_status.format_standard_column())
                                                                    .size(10.5)
                                                                    .strong()
                                                                    .color(Color32::from_rgb(186, 102, 12)),
                                                            );
                                                        } else {
                                                            match &it.weight_source {
                                                                WeightSource::StandardTable {
                                                                    standard,
                                                                } => {
                                                                    ui.label(
                                                                        RichText::new(standard)
                                                                            .size(10.5)
                                                                            .color(Color32::from_rgb(
                                                                                16, 132, 58,
                                                                            )),
                                                                    );
                                                                }
                                                                WeightSource::GeometricFallback => {
                                                                    ui.label(
                                                                        RichText::new(
                                                                            "自制件（3D解析重）",
                                                                        )
                                                                        .size(10.5)
                                                                        .color(theme::TEXT_MUTED),
                                                                    );
                                                                }
                                                                WeightSource::Estimated { basis } => {
                                                                    ui.label(
                                                                        RichText::new(basis)
                                                                            .size(10.5)
                                                                            .color(theme::TEXT_MUTED),
                                                                    );
                                                                }
                                                            }
                                                        }
                                                        let name_col = if it.standard_status.is_modified() {
                                                            Color32::from_rgb(185, 28, 28)
                                                        } else {
                                                            theme::TEXT_PRIMARY
                                                        };
                                                        let name_resp = ui
                                                            .add(
                                                                egui::Label::new(
                                                                    RichText::new(&it.name)
                                                                        .strong()
                                                                        .color(name_col),
                                                                )
                                                                .sense(egui::Sense::click()),
                                                            )
                                                            .on_hover_text("双击此行直接在 3D 视口高亮并聚焦对应构件");
                                                        if name_resp.double_clicked() {
                                                            dbl_focus_target = Some((
                                                                it.name.clone(),
                                                                it.nozzle_group.clone(),
                                                            ));
                                                        }
                                                        ui.label(&it.spec);
                                                        ui.label(
                                                            RichText::new(&it.cutting_size)
                                                                .color(theme::ACCENT_DARK),
                                                        );
                                                        ui.label(&it.material);
                                                        ui.label(format!("{}", it.quantity));
                                                        ui.label(format!("{}", it.spare_quantity));
                                                        ui.label(format!(
                                                            "{:.2}",
                                                            it.unit_weight_kg
                                                        ));
                                                        ui.label(format!(
                                                            "{:.2}",
                                                            it.total_weight_kg
                                                        ));
                                                        ui.label(format!(
                                                            "{:.3}",
                                                            it.inner_area_m2
                                                        ));
                                                        ui.label(format!(
                                                            "{:.3}",
                                                            it.outer_area_m2
                                                        ));
                                                        ui.label(
                                                            RichText::new(&it.process_route)
                                                                .size(10.5)
                                                                .color(theme::TEXT_SECONDARY),
                                                        );
                                                        match &it.standard_status {
                                                            StandardConformance::ModifiedFromStandard { .. } => {
                                                                let dev_s = it
                                                                    .standard_status
                                                                    .format_deviation_summary()
                                                                    .unwrap_or_else(|| "偏离标准需复核".to_string());
                                                                ui.label(
                                                                    RichText::new(dev_s)
                                                                        .size(10.4)
                                                                        .strong()
                                                                        .color(Color32::from_rgb(206, 32, 32)),
                                                                );
                                                            }
                                                            StandardConformance::CustomNonStandard { reason, .. } => {
                                                                ui.label(
                                                                    RichText::new(format!("非标(按图): {reason}"))
                                                                        .size(10.4)
                                                                        .color(Color32::from_rgb(186, 102, 12)),
                                                                );
                                                            }
                                                            StandardConformance::StandardExact { .. } => {
                                                                ui.label(
                                                                    RichText::new("✓ 符合标准")
                                                                        .size(10.4)
                                                                        .color(Color32::from_rgb(16, 132, 58)),
                                                                );
                                                            }
                                                        }
                                                        ui.end_row();
                                                        sec_wt += it.total_weight_kg;
                                                        sec_in += it.inner_area_m2;
                                                        sec_out += it.outer_area_m2;
                                                        item_no += 1;
                                                    }
                                                    // 分组小计行
                                                    ui.label("");
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{sec} 小计（{} 项）",
                                                            sec_items.len()
                                                        ))
                                                        .strong()
                                                        .color(theme::TEXT_SECONDARY),
                                                    );
                                                    for _ in 0..7 {
                                                        ui.label("");
                                                    }
                                                    ui.label(
                                                        RichText::new(format!("{sec_wt:.2}"))
                                                            .strong()
                                                            .color(theme::ACCENT_DARK),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!("{sec_in:.3}"))
                                                            .strong(),
                                                    );
                                                    ui.label(
                                                        RichText::new(format!("{sec_out:.3}"))
                                                            .strong(),
                                                    );
                                                    ui.label("");
                                                    ui.label("");
                                                    ui.end_row();
                                                }

                                                // 整机合计行
                                                ui.label(
                                                    RichText::new("合计")
                                                        .strong()
                                                        .color(theme::ACCENT_DARK),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "整机共 {} 项（含螺栓 {} 套）",
                                                        bom.items.len(),
                                                        bom.total_bolts
                                                    ))
                                                    .strong()
                                                    .color(theme::ACCENT_DARK),
                                                );
                                                for _ in 0..7 {
                                                    ui.label("");
                                                }
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{:.2}",
                                                        bom.total_net_weight_kg
                                                    ))
                                                    .strong()
                                                    .color(theme::ACCENT_DARK),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{:.3}",
                                                        bom.total_lining_inner_area_m2
                                                    ))
                                                    .strong()
                                                    .color(Color32::from_rgb(16, 132, 58)),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{:.3}",
                                                        bom.total_paint_outer_area_m2
                                                    ))
                                                    .strong()
                                                    .color(Color32::from_rgb(16, 132, 58)),
                                                );
                                                ui.label(
                                                    RichText::new(format!(
                                                        "总容积 {:.3} m³",
                                                        bom.total_internal_volume_m3
                                                    ))
                                                    .strong(),
                                                );
                                                ui.label("");
                                                ui.end_row();
                                            });
                                    });
                            }
                            BomViewTab::MaterialSummary => {
                                let rows = bom.material_procurement_summary();
                                ScrollArea::both()
                                    .id_salt("gh_bom_mat_scroll")
                                    .max_height(385.0)
                                    .show(ui, |ui| {
                                        Grid::new("gh_bom_mat_grid")
                                            .striped(true)
                                            .num_columns(10)
                                            .spacing([10.0, 3.0])
                                            .show(ui, |ui| {
                                                for h in [
                                                    "序号",
                                                    "物料分类",
                                                    "材料牌号",
                                                    "代表规格/下料尺寸",
                                                    "汇总件数",
                                                    "汇总净重(kg)",
                                                    "占净重比",
                                                    "外表面积(m²)",
                                                    "内表面积(m²)",
                                                    "采购属性",
                                                ] {
                                                    ui.label(
                                                        RichText::new(h)
                                                            .size(11.0)
                                                            .family(theme::semibold_family())
                                                            .color(theme::ACCENT_DARK),
                                                    );
                                                }
                                                ui.end_row();
                                                for (idx, r) in rows.iter().enumerate() {
                                                    if !q.is_empty()
                                                        && !r.material.to_lowercase().contains(&q)
                                                        && !r
                                                            .category_label
                                                            .to_lowercase()
                                                            .contains(&q)
                                                        && !r
                                                            .sample_spec
                                                            .to_lowercase()
                                                            .contains(&q)
                                                    {
                                                        continue;
                                                    }
                                                    ui.label(format!("{:02}", idx + 1));
                                                    ui.label(&r.category_label);
                                                    ui.label(
                                                        RichText::new(&r.material)
                                                            .strong()
                                                            .color(theme::ACCENT_DARK),
                                                    );
                                                    ui.label(&r.sample_spec);
                                                    ui.label(format!("{}", r.total_quantity));
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{:.2}",
                                                            r.total_weight_kg
                                                        ))
                                                        .strong(),
                                                    );
                                                    ui.label(format!("{:.1}%", r.weight_ratio_pct));
                                                    ui.label(format!("{:.3}", r.outer_area_m2));
                                                    ui.label(format!("{:.3}", r.inner_area_m2));
                                                    let (tag, col) = if r.is_standard_purchased {
                                                        (
                                                            "外购标准件",
                                                            Color32::from_rgb(16, 132, 58),
                                                        )
                                                    } else {
                                                        ("主材/自制件", theme::ACCENT_DARK)
                                                    };
                                                    ui.label(RichText::new(tag).color(col));
                                                    ui.end_row();
                                                }
                                            });
                                    });
                            }
                            BomViewTab::NozzleGrouped => {
                                let groups = bom.nozzle_group_summary();
                                ScrollArea::both().id_salt("gh_bom_noz_scroll").max_height(385.0).show(ui, |ui| {
                                    if groups.is_empty() {
                                        ui.label(RichText::new("当前设备暂无工艺管口或视镜组件。").color(theme::TEXT_MUTED));
                                    } else {
                                        for g in &groups {
                                            if !q.is_empty() && !g.nozzle_tag.to_lowercase().contains(&q) {
                                                continue;
                                            }
                                            let bolt_note = match g.extended_bolt_length_mm {
                                                Some(len) => format!("螺栓 {} 套（内衬翻边加长 L={len:.0}mm）", g.total_bolts),
                                                None => format!("螺栓 {} 套", g.total_bolts),
                                            };
                                            egui::CollapsingHeader::new(
                                                RichText::new(format!(
                                                    "管口 {}  |  成套总重 {:.2} kg  |  {}  |  共 {} 子项",
                                                    g.nozzle_tag,
                                                    g.subtotal_weight_kg,
                                                    bolt_note,
                                                    g.items.len()
                                                ))
                                                .size(11.5)
                                                .strong()
                                                .color(theme::ACCENT_DARK),
                                            )
                                            .default_open(true)
                                            .show(ui, |ui| {
                                                Grid::new(format!("noz_grp_{}", g.nozzle_tag))
                                                    .striped(true)
                                                    .num_columns(7)
                                                    .spacing([8.0, 3.0])
                                                    .show(ui, |ui| {
                                                        for h in ["子件名称", "材料", "规格描述", "下料尺寸", "单重(kg)", "总重(kg)", "依据标准（含年号全称）"] {
                                                            ui.label(
                                                                RichText::new(h)
                                                                    .size(11.0)
                                                                    .family(theme::semibold_family())
                                                                    .color(theme::ACCENT_DARK),
                                                            );
                                                        }
                                                        ui.end_row();
                                                        for it in &g.items {
                                                            let nr = ui
                                                                .add(
                                                                    egui::Label::new(
                                                                        RichText::new(&it.name).color(
                                                                            if it.standard_status.is_modified() {
                                                                                Color32::from_rgb(206, 32, 32)
                                                                            } else {
                                                                                theme::TEXT_PRIMARY
                                                                            },
                                                                        ),
                                                                    )
                                                                    .sense(egui::Sense::click()),
                                                                )
                                                                .on_hover_text("双击聚焦 3D 对应管口/构件");
                                                            if nr.double_clicked() {
                                                                dbl_focus_target = Some((
                                                                    it.name.clone(),
                                                                    it.nozzle_group.clone(),
                                                                ));
                                                            }
                                                            ui.label(&it.material);
                                                            ui.label(&it.spec);
                                                            ui.label(&it.cutting_size);
                                                            ui.label(format!("{:.2}", it.unit_weight_kg));
                                                            ui.label(format!("{:.2}", it.total_weight_kg));
                                                            if it.standard_status.is_modified() {
                                                                let dev_s = it
                                                                    .standard_status
                                                                    .format_deviation_summary()
                                                                    .unwrap_or_default();
                                                                ui.label(
                                                                    RichText::new(format!(
                                                                        "{} ({dev_s})",
                                                                        it.standard_status.format_standard_column()
                                                                    ))
                                                                    .size(10.3)
                                                                    .color(Color32::from_rgb(206, 32, 32)),
                                                                );
                                                            } else if matches!(
                                                                it.standard_status,
                                                                StandardConformance::CustomNonStandard { .. }
                                                            ) {
                                                                let reason_s = it
                                                                    .standard_status
                                                                    .format_deviation_summary()
                                                                    .unwrap_or_else(|| "按图加工非标件".to_string());
                                                                ui.label(
                                                                    RichText::new(format!(
                                                                        "{} ({reason_s})",
                                                                        it.standard_status.format_standard_column()
                                                                    ))
                                                                    .size(10.3)
                                                                    .color(Color32::from_rgb(186, 102, 12)),
                                                                );
                                                            } else {
                                                                let std_txt = match &it.weight_source {
                                                                    WeightSource::StandardTable { standard } => standard.as_str(),
                                                                    WeightSource::GeometricFallback => "自制接管（3D解析重）",
                                                                    WeightSource::Estimated { basis } => basis.as_str(),
                                                                };
                                                                ui.label(std_txt);
                                                            }
                                                            ui.end_row();
                                                        }
                                                    });
                                            });
                                        }
                                    }
                                });
                            }
                        }

                        ui.separator();
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("导出 BOM Excel (.xlsx)")
                                            .color(Color32::WHITE),
                                    )
                                    .fill(theme::ACCENT_BLUE),
                                )
                                .on_hover_text("导出含「标准符合性/偏差说明」与非标标红高亮的 Excel 清单")
                                .clicked()
                            {
                                export_xlsx_clicked = true;
                            }
                            if ui.button("导出零部件明细表 CSV").clicked() {
                                let path = app.export_file_path(&format!("{}_BOM零部件明细表.csv", rep.equipment_tag));
                                let csv = bom.to_gaohui_detail_csv(&rep.equipment_tag, eq_name);
                                app.request_export_text_file("BOM 零部件明细表 (CSV)", path, csv)
                            }
                            if ui.button("导出材料采购汇总表 CSV").clicked() {
                                let path = app.export_file_path(&format!("{}_材料采购汇总表.csv", rep.equipment_tag));
                                let csv = bom.to_gaohui_material_summary_csv(&rep.equipment_tag);
                                app.request_export_text_file("材料采购汇总表 (CSV)", path, csv)
                            }
                            if ui.button("导出平铺 BOM 明细表 CSV").clicked() {
                                let path = app.export_file_path(&format!("{}_BOM明细表.csv", rep.equipment_tag));
                                let mut csv = String::from(
                                    "序号,管口分组,零件名称,材质,规格描述,工艺下料尺寸,单台数量,备件数量,单重(kg),总重(kg),工艺路线,内表面积(m2)-衬里,外表面积(m2)-油漆,内容积(m3),重量来源,标准符合性,偏差说明
",
                                );
                                // 第 2A 批统一：平铺 CSV 件号也取单一快照（不再 idx+1 各编一套）
                                let flat_item_nos = snapshot_item_no_map(bom);
                                for (idx, item) in bom.items.iter().enumerate() {
                                    let src = match &item.weight_source {
                                        WeightSource::StandardTable { standard } => standard.as_str(),
                                        WeightSource::GeometricFallback => "3D实体解析重",
                                        WeightSource::Estimated { basis } => basis.as_str(),
                                    };
                                    let grp = item.nozzle_group.as_deref().unwrap_or("主体");
                                    let conf_col = item.standard_status.format_standard_column();
                                    let flat_item_no = flat_item_nos
                                        .get(&bom.bom_line_ids.get(idx).copied().unwrap_or((idx + 1) as u64))
                                        .copied()
                                        .unwrap_or((idx + 1) as u32);
                                    let dev_col = item
                                        .standard_status
                                        .format_deviation_summary()
                                        .unwrap_or_default();
                                    let _ = writeln!(
                                        csv,
                                        "{},{},{},{},{},{},{},{},{:.2},{:.2},{},{:.3},{:.3},{:.4},{},{},{}",
                                        flat_item_no,
                                        csv_escape(grp),
                                        csv_escape(&item.name),
                                        csv_escape(&item.material),
                                        csv_escape(&item.spec),
                                        csv_escape(&item.cutting_size),
                                        item.quantity,
                                        item.spare_quantity,
                                        item.unit_weight_kg,
                                        item.total_weight_kg,
                                        csv_escape(&item.process_route),
                                        item.inner_area_m2,
                                        item.outer_area_m2,
                                        item.internal_volume_m3,
                                        csv_escape(src),
                                        csv_escape(&conf_col),
                                        csv_escape(&dev_col),
                                    );
                                }
                                let _ = writeln!(
                                    csv,
                                    "合计,,,,,,,,,{:.2},,{:.3},{:.3},{:.4},{}",
                                    bom.total_net_weight_kg,
                                    bom.total_lining_inner_area_m2,
                                    bom.total_paint_outer_area_m2,
                                    bom.total_internal_volume_m3,
                                    csv_escape(&if bom.total_heat_transfer_area_m2 > 0.0 {
                                        format!(
                                            "设备总净重/壳体衬里面积/壳体油漆面积/总容积(另含换热管束面积 {:.2} m2)",
                                            bom.total_heat_transfer_area_m2
                                        )
                                    } else {
                                        "设备总净重/壳体衬里面积/壳体油漆面积/总容积".to_string()
                                    }),
                                );
                                app.request_export_text_file("平铺 BOM 明细表 (CSV)", path, csv)
                            }
                        });
                    }
                },
            );
            if !keep_open {
                *close_clicked = true;
            }
            if export_xlsx_clicked
                && let Some(cached) = cache.as_ref()
                && let Some(ref rep) = cached.report
            {
                let path = app.export_file_path(&format!("{}_BOM材料清单.xlsx", rep.equipment_tag));
                let (rep_bg, tag_bg, eq_bg, p_bg) = (
                    Arc::clone(rep),
                    rep.equipment_tag.clone(),
                    cached.equipment_name.clone(),
                    path.clone(),
                );
                let job = Box::new(move || {
                    write_bom_detail_xlsx_to_file(&p_bg, &rep_bg, &tag_bg, &eq_bg)
                        .map(|()| format!("已导出 BOM Excel (.xlsx)：{p_bg}"))
                });
                crate::background_tasks::start_async_bom_xlsx_export(app, path, job);
            }
            if let Some((item_name, noz_group)) = dbl_focus_target {
                let target_nid = app.engine.current().and_then(|tab| {
                    find_matching_node_id(&tab.doc, &item_name, noz_group.as_deref())
                });
                if let Some(nid) = target_nid
                    && let Some(tab) = app.engine.current_mut()
                {
                    tab.selected_node = Some(nid);
                    app.engine.fit_selected_node();
                    app.engine.status_message = format!("已高亮并聚焦 3D 构件：{item_name}");
                }
            }
            if let Some(v) = toggle_internals
                && let Some(tab) = app.engine.current()
            {
                let mut meta = tab.doc.meta.clone();
                meta.bom_include_tower_internals = v;
                cmds.push(pv_engine::AppCommand::Core(
                    EngineCommand::UpdateProjectMeta { meta },
                ));
            }
        }
        _ => return false,
    }
    true
}

fn opt_f64_cell(ui: &mut egui::Ui, label: &str, field: &mut Option<f64>, speed: f64) {
    ui.label(RichText::new(label).size(11.0));
    let mut val = field.unwrap_or(0.0);
    if ui
        .add(
            egui::DragValue::new(&mut val)
                .range(0.0..=1_000_000.0)
                .speed(speed),
        )
        .changed()
    {
        *field = if val > 0.0 { Some(val) } else { None };
    }
}

/// 制造检验与环境载荷参数中的自定义扩展行（`TechSpecKey` 未覆盖的通用键）
const TECH_SPEC_CUSTOM_ROWS: &[(&str, &str, &str)] = &[
    ("基本风压 Po (Pa):", "基本风压Po(Pa)", "如 550 / 850"),
    ("地面粗糙度类别:", "地面粗糙度类别", "A类 / B类 / C类"),
    ("抗震设防烈度:", "抗震设防烈度", "如 7度(0.10g)"),
    ("场地类别:", "场地类别", "Ⅰ类 / Ⅱ类 / Ⅲ类 / Ⅳ类"),
    ("基本雪压 (Pa):", "基本雪压(Pa)", "如 450 / 600"),
    ("充装系数:", "充装系数", "0.85 ~ 0.90"),
    ("介质特性:", "介质特性", "无毒不易爆 / 易燃易爆 / 极度危害"),
    ("安全技术规范:", "安全技术规范", "TSG 21-2016"),
    ("焊接规程:", "焊接规程", "NB/T 47015-2023"),
    ("焊材标准:", "焊材标准", "NB/T 47018"),
    ("油漆包装运输:", "油漆包装运输", "NB/T 10558-2021"),
];

fn is_builtin_tech_spec_key(key: &str) -> bool {
    TechSpecKey::ALL.iter().any(|k| k.aliases().contains(&key))
        || TECH_REQ_DISABLED_KEY == key
        || TECH_REQ_CUSTOM_KEY == key
        || TECH_SPEC_CUSTOM_ROWS.iter().any(|(_, k, _)| *k == key)
}

/// 渲染「技术要求拼装」页签：按 9 大类分组勾选/禁用条款、编辑项目定制条款并实时编号预览
fn render_tech_req_tab(
    ui: &mut egui::Ui,
    ctx: &Context,
    meta: &mut ProjectMeta,
    doc_opt: Option<&pv_model::PvDocument>,
) {
    let Some(doc) = doc_opt else {
        ui.label(
            RichText::new("当前无活动文档，请先新建或打开压力容器文档后再拼装技术要求。")
                .color(theme::TEXT_MUTED),
        );
        return;
    };

    let mut disabled_ids = load_tech_req_disabled_ids(meta);
    let mut custom_clauses = load_tech_req_custom_clauses(meta);

    // 传入空 disabled 列表以获取全部候选条款，供用户勾选/取消勾选；再以实际生效选项生成最终编号全文
    let all_candidates = assemble_document_tech_reqs(
        doc,
        &TechReqOptions {
            disabled_clause_ids: Vec::new(),
            custom_clauses: custom_clauses.clone(),
            enforce_mandatory: false,
        },
    );

    ui.label(
        RichText::new(
            "自动按当前设备型式、介质工况、主材、热处理及防腐内衬拼装 GB/T 150 / HG/T 规范条款",
        )
        .size(11.0)
        .color(theme::TEXT_MUTED),
    );
    ui.add_space(4.0);

    let categories = [
        TechReqCategory::General,
        TechReqCategory::HeatExchanger,
        TechReqCategory::Tower,
        TechReqCategory::StorageTank,
        TechReqCategory::Component,
        TechReqCategory::Medium,
        TechReqCategory::Material,
        TechReqCategory::Lining,
        TechReqCategory::ProjectOverride,
    ];

    let mut disabled_changed = false;
    gh_group_box(
        ui,
        "按分类启用 / 屏蔽技术要求条款（[强制] 条款按法规不可屏蔽）",
        |ui| {
            for cat in categories {
                let group: Vec<&TechReqClause> = all_candidates
                    .iter()
                    .filter(|c| c.category == cat)
                    .collect();
                if group.is_empty() {
                    continue;
                }
                ui.label(
                    RichText::new(format!("▎{} ({} 条)", cat.label(), group.len()))
                        .size(11.5)
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                for clause in group {
                    let is_disabled =
                        !clause.mandatory && disabled_ids.iter().any(|id| id == &clause.id);
                    let mut enabled = !is_disabled;
                    ui.horizontal_wrapped(|ui| {
                        let chk = ui
                            .add_enabled(!clause.mandatory, egui::Checkbox::new(&mut enabled, ""));
                        if chk.changed() && !clause.mandatory {
                            if enabled {
                                disabled_ids.retain(|id| id != &clause.id);
                            } else if !disabled_ids.iter().any(|id| id == &clause.id) {
                                disabled_ids.push(clause.id.clone());
                            }
                            disabled_changed = true;
                        }
                        ui.label(
                            RichText::new(format!("[{}]", clause.id))
                                .size(10.5)
                                .strong()
                                .color(if clause.mandatory {
                                    Color32::from_rgb(176, 30, 45)
                                } else {
                                    theme::ACCENT_BLUE
                                }),
                        );
                        ui.label(
                            RichText::new(&clause.title)
                                .size(11.0)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        if clause.mandatory {
                            ui.label(
                                RichText::new("[强制]")
                                    .size(10.0)
                                    .color(Color32::from_rgb(176, 30, 45)),
                            );
                        }
                        ui.label(
                            RichText::new(format!("({})", clause.standard_ref))
                                .size(10.0)
                                .color(theme::TEXT_MUTED),
                        );
                    });
                    ui.indent(format!("tr_desc_{}", clause.id), |ui| {
                        ui.label(RichText::new(&clause.text_zh).size(10.5).color(if enabled {
                            theme::TEXT_SECONDARY
                        } else {
                            theme::TEXT_MUTED
                        }));
                    });
                }
                ui.add_space(3.0);
            }
        },
    );
    if disabled_changed {
        save_tech_req_disabled_ids(meta, &disabled_ids);
    }

    ui.add_space(6.0);
    gh_group_box(
        ui,
        "项目自定义附加条款（随技术特性表保存并自动追加至总图末尾）",
        |ui| {
            let draft_id = egui::Id::NULL.with("pv_tech_req_custom_draft");
            let mut draft = ctx
                .data_mut(|d| d.get_temp::<String>(draft_id))
                .unwrap_or_default();
            let mut custom_changed = false;
            ui.horizontal(|ui| {
            let input_w = (ui.available_width() - 90.0).max(200.0);
            ui.add(
                egui::TextEdit::singleline(&mut draft)
                    .hint_text("输入补充条款正文，例如：所有法兰密封面发货前涂覆防锈油并加木质盲板保护。")
                    .desired_width(input_w),
            );
            if ui.small_button("添加条款").clicked() {
                let t = draft.trim();
                if !t.is_empty() {
                    custom_clauses.push(t.to_string());
                    draft.clear();
                    custom_changed = true;
                }
            }
        });
            ctx.data_mut(|d| d.insert_temp(draft_id, draft));

            let mut remove_idx: Option<usize> = None;
            for (idx, line) in custom_clauses.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("PRJ-{:02}", idx + 1))
                            .size(10.5)
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    let w = (ui.available_width() - 62.0).max(180.0);
                    if ui
                        .add(egui::TextEdit::singleline(line).desired_width(w))
                        .changed()
                    {
                        custom_changed = true;
                    }
                    if ui.small_button("删除").clicked() {
                        remove_idx = Some(idx);
                    }
                });
            }
            if let Some(idx) = remove_idx {
                custom_clauses.remove(idx);
                custom_changed = true;
            }
            if custom_changed {
                save_tech_req_custom_clauses(meta, &custom_clauses);
            }
        },
    );

    ui.add_space(6.0);
    let bilingual_id = egui::Id::NULL.with("pv_tech_req_bilingual");
    let mut bilingual = ctx
        .data_mut(|d| d.get_temp::<bool>(bilingual_id))
        .unwrap_or(false);
    let effective_opts = build_tech_req_options(meta);
    let effective = assemble_document_tech_reqs(doc, &effective_opts);
    let numbered = format_tech_reqs_numbered(&effective, bilingual);
    let mut preview_text = numbered.join("\n");

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "实时拼装全文预览（共 {} 条有效条款）",
                numbered.len()
            ))
            .size(11.5)
            .strong()
            .color(theme::ACCENT_DARK),
        );
        ui.checkbox(&mut bilingual, "附带英文对照");
        if ui.small_button("复制全文").clicked() {
            ctx.copy_text(preview_text.clone());
        }
    });
    ctx.data_mut(|d| d.insert_temp(bilingual_id, bilingual));
    ui.add_space(3.0);
    ui.add(
        egui::TextEdit::multiline(&mut preview_text)
            .desired_width(f32::INFINITY)
            .desired_rows(8)
            .interactive(false),
    );
}

fn extra_param_text_row(
    ui: &mut egui::Ui,
    meta: &mut ProjectMeta,
    label: &str,
    key: &str,
    hint: &str,
) {
    ui.label(label);
    let mut val = meta.extra_params.get(key).cloned().unwrap_or_default();
    if ui
        .add(
            egui::TextEdit::singleline(&mut val)
                .hint_text(hint)
                .desired_width(190.0),
        )
        .changed()
    {
        if val.trim().is_empty() {
            meta.extra_params.remove(key);
        } else {
            meta.extra_params.insert(key.to_string(), val);
        }
    }
    ui.end_row();
}

fn accessor_text_row(
    ui: &mut egui::Ui,
    label: &str,
    hint: &str,
    current: Option<String>,
    apply: impl FnOnce(Option<&str>),
) {
    ui.label(label);
    let mut val = current.unwrap_or_default();
    if ui
        .add(
            egui::TextEdit::singleline(&mut val)
                .hint_text(hint)
                .desired_width(190.0),
        )
        .changed()
    {
        apply(if val.trim().is_empty() {
            None
        } else {
            Some(val.trim())
        });
    }
    ui.end_row();
}

/// 渲染技术特性表左栏的「制造检验与环境载荷参数」子分区：
/// `TechSpecKey` 覆盖字段全部走 M 泳道 accessor，其余为自定义扩展行。
fn cols_extra_ui(
    ui: &mut egui::Ui,
    meta: &mut ProjectMeta,
    form: TechSpecForm,
    custom_key: &mut String,
    custom_value: &mut String,
) {
    ui.add_space(6.0);
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("制造检验与环境载荷参数（压力容器通用规范）")
                .size(11.5)
                .strong()
                .color(theme::ACCENT_DARK),
        );
    });
    ui.add_space(3.0);
    if ui
        .small_button("一键套用行业推荐规范 (C=3mm / φ=1.0 / 100%RT)")
        .clicked()
    {
        meta.apply_ghpv_industry_defaults();
        // 该方法只写标准中文键，补一次 accessor 回写以同步标准英文别名
        let ndt = meta.ndt_requirement().map(str::to_string);
        meta.set_ndt_requirement(ndt.as_deref());
        meta.set_insulation_thickness_mm(meta.insulation_thickness_mm());
    }
    ui.add_space(4.0);

    ui.label(
        RichText::new("统一键名字段（写入同步中文键与标准英文键）")
            .size(10.5)
            .color(theme::TEXT_MUTED),
    );
    Grid::new("tech_spec_accessor_grid")
        .num_columns(2)
        .spacing([8.0, 5.0])
        .show(ui, |ui| {
            ui.label("最高工作压力 (MPa):");
            let mut wp = meta.working_pressure_mpa().unwrap_or(0.0);
            if ui
                .add(egui::DragValue::new(&mut wp).range(-0.1..=40.0).speed(0.05))
                .changed()
            {
                meta.set_working_pressure_mpa(Some(wp));
            }
            ui.end_row();

            ui.label("最高工作温度 (℃):");
            let mut wt = meta.working_temp_c().unwrap_or(0.0);
            if ui
                .add(
                    egui::DragValue::new(&mut wt)
                        .range(-196.0..=650.0)
                        .speed(5.0),
                )
                .changed()
            {
                meta.set_working_temp_c(Some(wt));
            }
            ui.end_row();

            ui.label("保温层厚度 (mm):");
            let mut ins = meta.insulation_thickness_mm().unwrap_or(0.0);
            if ui
                .add(egui::DragValue::new(&mut ins).range(0.0..=300.0).speed(5.0))
                .changed()
            {
                meta.set_insulation_thickness_mm(Some(ins));
            }
            ui.end_row();

            let ndt = meta.ndt_requirement().map(str::to_string);
            accessor_text_row(
                ui,
                "无损检测要求:",
                "RT 100% | NB/T 47013.2-2015 AB级 II级合格",
                ndt,
                |v| meta.set_ndt_requirement(v),
            );
            let pwht = meta.pwht().map(str::to_string);
            accessor_text_row(ui, "焊后热处理:", "不需要 / 需要", pwht, |v| {
                meta.set_pwht(v)
            });
            let leak = meta.leak_test().map(str::to_string);
            accessor_text_row(
                ui,
                "泄漏试验:",
                "如 气密性试验 0.2 MPa",
                leak,
                |v| meta.set_leak_test(v),
            );
            let ins_mat = meta.insulation_material().map(str::to_string);
            accessor_text_row(
                ui,
                "保温材料:",
                "如 岩棉 / 硅酸铝",
                ins_mat,
                |v| meta.set_insulation_material(v),
            );
            let life_note = meta.design_life_note().map(str::to_string);
            accessor_text_row(
                ui,
                "设计年限备注:",
                "如 15年（不含衬里）",
                life_note,
                |v| meta.set_design_life_note(v),
            );

            ui.label("介质相态:");
            let phase = meta.medium_phase();
            egui::ComboBox::from_id_salt("tech_spec_phase_combo")
                .width(190.0)
                .selected_text(phase.map_or("未录入".to_string(), |p| p.label().to_string()))
                .show_ui(ui, |ui| {
                    if ui.selectable_label(phase.is_none(), "未录入").clicked() {
                        meta.set_medium_phase(None);
                    }
                    for option in [
                        TechSpecMediumPhase::GasOrLiquefiedGas,
                        TechSpecMediumPhase::LiquidAtOrAboveBoilingPoint,
                        TechSpecMediumPhase::LiquidBelowBoilingPoint,
                    ] {
                        if ui
                            .selectable_label(phase == Some(option), option.label())
                            .clicked()
                        {
                            meta.set_medium_phase(Some(option));
                        }
                    }
                });
            ui.end_row();

            ui.label("TSG 21 介质分组:");
            let group = meta.tsg21_medium_group();
            egui::ComboBox::from_id_salt("tech_spec_group_combo")
                .width(190.0)
                .selected_text(group.map_or("未录入".to_string(), |g| g.label().to_string()))
                .show_ui(ui, |ui| {
                    if ui.selectable_label(group.is_none(), "未录入").clicked() {
                        meta.set_tsg21_medium_group(None);
                    }
                    for option in [
                        TechSpecMediumGroup::Group1ToxicOrExplosive,
                        TechSpecMediumGroup::Group2General,
                    ] {
                        if ui
                            .selectable_label(group == Some(option), option.label())
                            .clicked()
                        {
                            meta.set_tsg21_medium_group(Some(option));
                        }
                    }
                });
            ui.end_row();

            if form.show_filler() {
                let filler = meta.filler_info().map(str::to_string);
                accessor_text_row(
                    ui,
                    "填料信息:",
                    "如 不锈钢规整填料 250Y，装填 6 m",
                    filler,
                    |v| meta.set_filler_info(v),
                );
            }
            if form.show_supervision_note() {
                let note = meta.supervision_note().map(str::to_string);
                accessor_text_row(
                    ui,
                    "监检说明:",
                    "如 按压力容器设计制造，但不属于压力容器",
                    note,
                    |v| meta.set_supervision_note(v),
                );
            }
        });

    ui.add_space(5.0);
    ui.separator();
    ui.label(
        RichText::new("环境载荷与通用制造检验参数")
            .size(10.5)
            .color(theme::TEXT_MUTED),
    );
    Grid::new("tech_spec_custom_grid")
        .num_columns(2)
        .spacing([8.0, 5.0])
        .show(ui, |ui| {
            for (label, key, hint) in TECH_SPEC_CUSTOM_ROWS {
                extra_param_text_row(ui, meta, label, key, hint);
            }
        });

    // 自定义扩展行：用户可新增任意键/值，删除仅对非内建键开放
    ui.add_space(5.0);
    ui.separator();
    ui.label(
        RichText::new("自定义扩展行（键 / 值）")
            .size(11.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.horizontal(|ui| {
        ui.add(
            egui::TextEdit::singleline(custom_key)
                .hint_text("键名，如 客户特殊要求")
                .desired_width(160.0),
        );
        ui.add(
            egui::TextEdit::singleline(custom_value)
                .hint_text("取值")
                .desired_width(200.0),
        );
        if ui.small_button("添加").clicked() {
            let key = custom_key.trim().to_string();
            let value = custom_value.trim().to_string();
            if !key.is_empty() && !value.is_empty() {
                meta.extra_params.insert(key, value);
                custom_key.clear();
                custom_value.clear();
            }
        }
    });
    let removable: Vec<String> = meta
        .extra_params
        .keys()
        .filter(|k| !is_builtin_tech_spec_key(k.as_str()))
        .cloned()
        .collect();
    for key in removable {
        ui.horizontal(|ui| {
            let value = meta
                .extra_params
                .get(&key)
                .map(String::as_str)
                .unwrap_or("");
            ui.label(RichText::new(format!("{key}: {value}")).size(11.0));
            if ui.small_button("删除").clicked() {
                meta.extra_params.remove(&key);
            }
        });
    }
}

/// 在文档主构件和附属件中匹配最贴近指定 BOM 行（先全树精确名称匹配，再按管口分组/子串回落）的节点 ID
fn find_matching_node_id(
    doc: &pv_model::PvDocument,
    item_name: &str,
    nozzle_group: Option<&str>,
) -> Option<pv_model::NodeId> {
    // 第一轮：优先全文档精确匹配，防止 "N1" 抢先截胡 "N10"
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if mc.name == item_name {
                return Some(mc.id);
            }
            for att in &mc.attachments {
                if att.name == item_name {
                    return Some(att.id);
                }
            }
        }
    }
    // 第二轮：按管口分组或前缀/子串回落匹配
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if nozzle_group.is_some_and(|g| att.name == g) {
                    return Some(att.id);
                }
            }
        }
    }
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if nozzle_group.is_some_and(|g| att.name.starts_with(g))
                    || item_name.contains(&att.name)
                {
                    return Some(att.id);
                }
            }
            if item_name.contains(&mc.name) {
                return Some(mc.id);
            }
        }
    }
    None
}

/// 第 2A 批统一：单一快照件号映射（行 ID → 件号），平铺 CSV 与 Excel 共用，
/// 与分组明细 CSV、交付包、2D 预览四路唯一同值，不再 idx+1 各编一套
pub(crate) fn snapshot_item_no_map(
    bom: &pv_fab_quote::bom::BomSummary,
) -> std::collections::BTreeMap<u64, u32> {
    pv_fab_quote::bom::snapshot::BomExportSnapshot::from_summary(bom)
        .lines
        .iter()
        .map(|l| (l.line_id.0, l.item_no))
        .collect()
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn xlsx_col_letter(mut col_idx: usize) -> String {
    let mut out = String::new();
    col_idx += 1;
    while col_idx > 0 {
        let rem = (col_idx - 1) % 26;
        out.insert(0, (b'A' + rem as u8) as char);
        col_idx = (col_idx - 1) / 26;
    }
    out
}

/// 生成符合 OOXML 标准且自动将非标改制/按图行标红高亮的 BOM Excel (`.xlsx`) 字节流
pub(crate) fn build_bom_detail_xlsx_bytes(
    report: &pv_engine::QuoteReport,
    equipment_tag: &str,
    equipment_name: &str,
) -> Result<Vec<u8>, String> {
    let bom = &report.bom;
    // 第 2A 批统一：件号取自单一 BOM 快照（行 ID → 件号），与分组明细 CSV、
    // 平铺 CSV、交付包、2D 预览四路唯一同值，不再按 items 原序 idx+1 各编一套。
    let item_no_by_line = snapshot_item_no_map(bom);
    use std::io::Write as _;
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut zw = zip::ZipWriter::new(&mut buf);
        let opts = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);

        let write_entry =
            |zw: &mut zip::ZipWriter<&mut std::io::Cursor<Vec<u8>>>, name: &str, body: &str| {
                zw.start_file(name, opts)
                    .map_err(|e| format!("写入 {name} 失败: {e}"))?;
                zw.write_all(body.as_bytes())
                    .map_err(|e| format!("写出 {name} 内容失败: {e}"))
            };

        write_entry(
            &mut zw,
            "[Content_Types].xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/><Override PartName="/xl/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.styles+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/></Types>"#,
        )?;
        write_entry(
            &mut zw,
            "_rels/.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#,
        )?;
        write_entry(
            &mut zw,
            "xl/workbook.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets><sheet name="BOM材料清单" sheetId="1" r:id="rId1"/></sheets></workbook>"#,
        )?;
        write_entry(
            &mut zw,
            "xl/_rels/workbook.xml.rels",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/></Relationships>"#,
        )?;
        // style 0=普通, 1=表头(灰底粗黑), 2=非标改制红字+浅红底, 3=按图非标琥珀字+浅黄底, 4=标准绿字
        write_entry(
            &mut zw,
            "xl/styles.xml",
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><styleSheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><fonts count="5"><font><sz val="10"/><name val="SimSun"/></font><font><b/><sz val="10"/><name val="SimSun"/></font><font><b/><sz val="10"/><color rgb="FFC62020"/><name val="SimSun"/></font><font><b/><sz val="10"/><color rgb="FFB45309"/><name val="SimSun"/></font><font><sz val="10"/><color rgb="FF15803D"/><name val="SimSun"/></font></fonts><fills count="5"><fill><patternFill patternType="none"/></fill><fill><patternFill patternType="gray125"/></fill><fill><patternFill patternType="solid"><fgColor rgb="FFE2E8F0"/></patternFill></fill><fill><patternFill patternType="solid"><fgColor rgb="FFFFF1F2"/></patternFill></fill><fill><patternFill patternType="solid"><fgColor rgb="FFFFFBEB"/></patternFill></fill></fills><borders count="2"><border><left/><right/><top/><bottom/></border><border><left style="thin"/><right style="thin"/><top style="thin"/><bottom style="thin"/></border></borders><cellStyleXfs count="1"><xf numFmtId="0" fontId="0" fillId="0" borderId="0"/></cellStyleXfs><cellXfs count="5"><xf numFmtId="0" fontId="0" fillId="0" borderId="1" applyBorder="1"/><xf numFmtId="0" fontId="1" fillId="2" borderId="1" applyFont="1" applyFill="1" applyBorder="1"/><xf numFmtId="0" fontId="2" fillId="3" borderId="1" applyFont="1" applyFill="1" applyBorder="1"/><xf numFmtId="0" fontId="3" fillId="4" borderId="1" applyFont="1" applyFill="1" applyBorder="1"/><xf numFmtId="0" fontId="4" fillId="0" borderId="1" applyFont="1" applyBorder="1"/></cellXfs></styleSheet>"#,
        )?;

        let mut sheet = String::from(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main">
  <sheetData>"#,
        );
        let append_row = |sheet: &mut String, row_num: usize, cells: &[(String, usize)]| {
            let _ = writeln!(sheet, "    <row r=\"{row_num}\">");
            for (c_idx, (val, style)) in cells.iter().enumerate() {
                let col_ref = format!("{}{}", xlsx_col_letter(c_idx), row_num);
                let esc = xml_escape(val);
                let _ = writeln!(
                    sheet,
                    "      <c r=\"{col_ref}\" t=\"inlineStr\" s=\"{style}\"><is><t>{esc}</t></is></c>"
                );
            }
            let _ = writeln!(sheet, "    </row>");
        };

        append_row(
            &mut sheet,
            1,
            &[
                (format!("设备位号: {equipment_tag}"), 1),
                (format!("设备名称: {equipment_name}"), 1),
                (format!("整机净重: {:.2} kg", bom.total_net_weight_kg), 1),
            ],
        );
        let headers = [
            "件号",
            "结构分组",
            "管口位号",
            "图号/标准号",
            "标准符合性",
            "偏差说明",
            "零件名称",
            "规格描述",
            "工艺下料尺寸",
            "材料",
            "单台数量",
            "备件数",
            "单重(kg)",
            "总重(kg)",
            "内面积(m²)",
            "外面积(m²)",
            "内容积(m³)",
            "工艺路线",
        ];
        let hdr_cells: Vec<(String, usize)> =
            headers.iter().map(|h| ((*h).to_string(), 1)).collect();
        append_row(&mut sheet, 2, &hdr_cells);

        for (idx, it) in bom.items.iter().enumerate() {
            let row_num = idx + 3;
            let line_id = bom
                .bom_line_ids
                .get(idx)
                .copied()
                .unwrap_or((idx + 1) as u64);
            let item_no_disp = item_no_by_line
                .get(&line_id)
                .map_or_else(|| format!("{:02}", idx + 1), |no| format!("{no:02}"));
            let row_style = if it.standard_status.is_modified() {
                2
            } else if matches!(
                it.standard_status,
                StandardConformance::CustomNonStandard { .. }
            ) {
                3
            } else {
                0
            };
            let conf_style = if it.standard_status.is_modified() {
                2
            } else if matches!(
                it.standard_status,
                StandardConformance::CustomNonStandard { .. }
            ) {
                3
            } else {
                4
            };
            let conf_txt = it.standard_status.format_standard_column();
            let dev_txt = it
                .standard_status
                .format_deviation_summary()
                .unwrap_or_else(|| match &it.standard_status {
                    StandardConformance::CustomNonStandard { reason, .. } => reason.clone(),
                    _ => "符合标准".to_string(),
                });
            let std_raw = match &it.weight_source {
                WeightSource::StandardTable { standard } => standard.clone(),
                WeightSource::GeometricFallback => "自制件(3D解析重)".to_string(),
                WeightSource::Estimated { basis } => basis.clone(),
            };
            let vals = [
                (item_no_disp, row_style),
                (it.category.gaohui_section().to_string(), row_style),
                (
                    it.nozzle_group.clone().unwrap_or_else(|| "-".into()),
                    row_style,
                ),
                (std_raw, row_style),
                (conf_txt, conf_style),
                (dev_txt, conf_style),
                (it.name.clone(), row_style),
                (it.spec.clone(), row_style),
                (it.cutting_size.clone(), row_style),
                (it.material.clone(), row_style),
                (it.quantity.to_string(), row_style),
                (it.spare_quantity.to_string(), row_style),
                (format!("{:.2}", it.unit_weight_kg), row_style),
                (format!("{:.2}", it.total_weight_kg), row_style),
                (format!("{:.3}", it.inner_area_m2), row_style),
                (format!("{:.3}", it.outer_area_m2), row_style),
                (format!("{:.4}", it.internal_volume_m3), row_style),
                (it.process_route.clone(), row_style),
            ];
            append_row(&mut sheet, row_num, &vals);
        }
        sheet.push_str("  </sheetData>\n</worksheet>");
        write_entry(&mut zw, "xl/worksheets/sheet1.xml", &sheet)?;
        zw.finish().map_err(|e| format!("封装 xlsx 失败: {e}"))?;
    }
    Ok(buf.into_inner())
}

fn write_bom_detail_xlsx_to_file(
    path: &str,
    report: &pv_engine::QuoteReport,
    equipment_tag: &str,
    equipment_name: &str,
) -> Result<(), String> {
    let bytes = build_bom_detail_xlsx_bytes(report, equipment_tag, equipment_name)?;
    if let Some(parent) = std::path::Path::new(path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    std::fs::write(path, bytes).map_err(|e| format!("保存 {path} 失败: {e}"))
}

#[cfg(test)]
mod t2c_bom_tests {
    use super::*;
    use pv_standards::{DimDeviation, StandardConformance};

    #[test]
    fn test_bom_excel_export_highlights_nonstandard_and_deviations() {
        let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        let tab = pv_engine::DocumentTab::from_document(doc.clone());
        let rep = QuoteEngine::evaluate(&tab.doc, &tab.scene, &tab.pricing_profile);
        assert!(rep.is_ok());
        if let Ok(mut report) = rep {
            // 构造一条偏离标准的非标改制项用于验证 Excel 非标列与红字样式导出
            if let Some(first) = report.bom.items.first_mut() {
                first.standard_status = StandardConformance::ModifiedFromStandard {
                    base_standard: "HG/T 20592-2009".to_string(),
                    deviations: vec![DimDeviation {
                        field: "外径D".to_string(),
                        actual_mm: 230.0,
                        standard_mm: 220.0,
                    }],
                    custom_drawing_no: None,
                };
            }
            let bytes_res = build_bom_detail_xlsx_bytes(&report, "V-1101", "衬氟立式储罐");
            assert!(bytes_res.is_ok());
            if let Ok(bytes) = bytes_res {
                let arch_res = zip::ZipArchive::new(std::io::Cursor::new(bytes));
                assert!(arch_res.is_ok());
                if let Ok(mut arch) = arch_res {
                    use std::io::Read as _;
                    let mut sheet_xml = String::new();
                    let s1 = arch.by_name("xl/worksheets/sheet1.xml");
                    assert!(s1.is_ok());
                    if let Ok(mut f) = s1 {
                        let _ = f.read_to_string(&mut sheet_xml);
                    }
                    assert!(sheet_xml.contains("标准符合性"));
                    assert!(sheet_xml.contains("偏差说明"));
                    assert!(sheet_xml.contains("非标(改自 HG/T 20592-2009)"));
                    assert!(sheet_xml.contains("s=\"2\""));
                }
            }
        }
        // 双击聚焦查找可用性测试
        doc.assemblies[0].name = "主装配".to_string();
        if let Some(mc) = doc.assemblies[0].main_chain.first() {
            let found = find_matching_node_id(&doc, &mc.name, None);
            assert_eq!(found, Some(mc.id));
        }
    }
}
