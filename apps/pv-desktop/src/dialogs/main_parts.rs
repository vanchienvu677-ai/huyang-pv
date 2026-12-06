//! 主构件三段式参数对话框（封头、筒体、锥壳、设备法兰、球冠/碟形封头、膨胀节、裙座、垫片、管板、平盖）

use super::*;
use crate::dialog_helpers::{
    StandardDrivenHeaderState, gh_conformance_banner_ui, render_material_mech_card,
    render_standard_driven_header,
};
use pv_standards::{
    HeadActual, HeadStandardType, check_head_conformance, check_head_conformance_for_type,
};

/// 筒体始端/末端相邻承压构件的识别结果：`Some((构件名, 名义壁厚 mm))`。
///
/// 用于不等厚对焊削边校核（GB/T 150.4-2024）。抽成别名是为了避免在闭包签名与
/// 元组注解里重复书写 `Option<(String, f64)>`（clippy::type_complexity）。
type AdjacentCourseThk = Option<(String, f64)>;

/// 汇总材料查表与公式适用范围的超限/未命中原因（返回 `Some` 时弹窗禁止显示“合格”或套用推荐壁厚）
fn strength_invalid_reason(
    mat_q: &pv_engine::MaterialPropertyQueryResult,
    applicability_note: Option<&str>,
) -> Option<String> {
    if !mat_q.exact_match {
        Some("材料牌号未命中 GB/T 150.2 标准表（待核实许用应力 TBD）".to_string())
    } else if let Some(reason) = &mat_q.range_violation {
        Some(reason.clone())
    } else {
        applicability_note.map(str::to_string)
    }
}

/// 当编辑主构件改变内径时，收集同装配点联动主构件与寄生附属件更新命令
pub(super) fn queue_diameter_cascade(
    app: &PvStudioApp,
    edited_id: NodeId,
    new_kind: &MainComponentKind,
    extra_cmds: &mut Vec<EngineCommand>,
) {
    if let Some(tab) = app.engine.current() {
        let (main_updates, att_updates) = tab.doc.plan_diameter_cascade(edited_id, new_kind);
        for (id, name, material, kind) in main_updates {
            extra_cmds.push(EngineCommand::UpdateMainComponent {
                node_id: id,
                name,
                material,
                kind,
            });
        }
        for (id, name, material, kind) in att_updates {
            extra_cmds.push(EngineCommand::UpdateAttachment {
                node_id: id,
                name,
                material,
                kind,
            });
        }
    }
}

/// 高惠风格「设计条件」页签共享渲染器（用于椭圆封头与筒体，含基层/复层材料、计算参数、三温力学性能表与底栏 MAWP）
#[allow(clippy::too_many_arguments)]
fn render_design_condition_tab(
    ui: &mut egui::Ui,
    id_prefix: &str,
    material: &mut String,
    shell_mat: Option<&str>,
    di_mm: f64,
    nominal_thk_mm: f64,
    is_head: bool,
    clad: &mut CladSpec,
    dc: &mut ComponentDesignCondition,
) {
    let q_room = exact_gb150_material(material, nominal_thk_mm, 20.0);
    let q_int = exact_gb150_material(material, nominal_thk_mm, dc.design_internal_t_c);
    let q_ext = exact_gb150_material(material, nominal_thk_mm, dc.design_external_t_c);
    let p_eff = (dc.design_internal_p_mpa + dc.liquid_head_mpa).max(0.0);
    let phi = dc.long_weld_phi.clamp(0.6, 1.0);
    let eff_t =
        (nominal_thk_mm - dc.mill_tolerance_mm - dc.inner_corr_mm - dc.outer_corr_mm).max(0.0);
    let calc_t = if is_head {
        let denom = (2.0 * q_int.sigma_t_mpa * phi - 0.5 * p_eff).max(1.0);
        p_eff * di_mm / denom
    } else {
        let denom = (2.0 * q_int.sigma_t_mpa * phi - p_eff).max(1.0);
        p_eff * di_mm / denom
    };
    let mawp = if eff_t > 0.0 {
        if is_head {
            (2.0 * q_int.sigma_t_mpa * phi * eff_t) / (di_mm + 0.5 * eff_t).max(1.0)
        } else {
            (2.0 * q_int.sigma_t_mpa * phi * eff_t) / (di_mm + eff_t).max(1.0)
        }
    } else {
        0.0
    };
    let rm_approx = (q_room.sigma_20_mpa * 2.7).round();
    let rel_room = (q_room.sigma_20_mpa * 1.5).round();
    let rel_int = (q_int.sigma_t_mpa * 1.5).round();
    let rel_ext = (q_ext.sigma_t_mpa * 1.5).round();

    egui::ScrollArea::vertical()
        .id_salt(format!("{id_prefix}_dcond_scroll"))
        .max_height(360.0)
        .show(ui, |ui| {
            // 1. 基层材料
            gh_group_box(ui, "材料（基层承压材料 — GB/T 150.2）", |ui| {
                Grid::new(format!("{id_prefix}_dc_base"))
                    .num_columns(4)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("材料强度规范:");
                        ui.label(RichText::new("GB/T 150").strong().color(theme::ACCENT_DARK));
                        ui.label("材料密度:");
                        ui.label(format!("{:.2} t/m³", q_room.density_kg_m3 / 1000.0));
                        ui.end_row();

                        ui.label("材料种类:");
                        egui::ComboBox::from_id_salt(format!("{id_prefix}_mat_cat"))
                            .selected_text(&dc.material_category)
                            .width(86.0)
                            .show_ui(ui, |ui| {
                                for c in ["板材", "钢管", "锻件"] {
                                    if ui.selectable_label(dc.material_category == c, c).clicked() {
                                        dc.material_category = c.to_string();
                                        dc.override_enabled = true;
                                    }
                                }
                            });
                        ui.label("材料规范:");
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut dc.material_standard)
                                    .desired_width(115.0),
                            )
                            .changed()
                        {
                            dc.override_enabled = true;
                        }
                        ui.end_row();

                        ui.label("材料名称:");
                        material_picker_ui(
                            ui,
                            &format!("{id_prefix}_dc_mat"),
                            material,
                            shell_mat,
                            95.0,
                        );
                        ui.label("供货状态:");
                        if ui
                            .add(
                                egui::TextEdit::singleline(&mut dc.supply_state)
                                    .desired_width(115.0),
                            )
                            .changed()
                        {
                            dc.override_enabled = true;
                        }
                        ui.end_row();
                    });
            });

            ui.add_space(4.0);
            // 2. 复(覆)层材料
            gh_group_box(ui, "复(覆)层材料（复合板 / 堆焊）", |ui| {
                ui.horizontal(|ui| {
                    ui.checkbox(&mut clad.enabled, "启用复合板/堆焊复层");
                    if clad.enabled {
                        ui.label("δc(mm):");
                        ui.add(
                            egui::DragValue::new(&mut clad.clad_thickness_mm)
                                .range(1.0..=20.0)
                                .speed(0.5),
                        );
                    }
                });
                if clad.enabled {
                    Grid::new(format!("{id_prefix}_dc_clad"))
                        .num_columns(4)
                        .spacing([8.0, 4.0])
                        .show(ui, |ui| {
                            ui.label("强度规范:");
                            ui.label("GB/T 150");
                            ui.label("复层密度:");
                            ui.add(
                                egui::DragValue::new(&mut clad.clad_density_kg_m3)
                                    .range(7000.0..=9200.0)
                                    .speed(10.0)
                                    .suffix(" kg/m³"),
                            );
                            ui.end_row();

                            ui.label("复层材料:");
                            material_picker_ui(
                                ui,
                                &format!("{id_prefix}_dc_clad_mat"),
                                &mut clad.clad_material,
                                Some("S30408"),
                                95.0,
                            );
                            ui.label("材料规范:");
                            ui.add(
                                egui::TextEdit::singleline(&mut clad.clad_standard)
                                    .desired_width(115.0),
                            );
                            ui.end_row();

                            ui.label("处理方式:");
                            ui.horizontal(|ui| {
                                for pk in ["复合板", "堆焊"] {
                                    if ui.radio(clad.process_kind == pk, pk).clicked() {
                                        clad.process_kind = pk.to_string();
                                    }
                                }
                            });
                            ui.label("供货状态:");
                            ui.add(
                                egui::TextEdit::singleline(&mut clad.clad_supply_state)
                                    .desired_width(115.0),
                            );
                            ui.end_row();
                        });
                }
            });

            ui.add_space(4.0);
            // 3. 计算参数
            gh_group_box(ui, "计算参数（单构件工况覆写）", |ui| {
                Grid::new(format!("{id_prefix}_dc_params"))
                    .num_columns(4)
                    .spacing([8.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("液柱静压力 MPa:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut dc.liquid_head_mpa)
                                    .range(0.0..=2.0)
                                    .speed(0.01),
                            )
                            .changed()
                        {
                            dc.override_enabled = true;
                        }
                        ui.label("负偏差 C1(mm):");
                        if ui
                            .add(
                                egui::DragValue::new(&mut dc.mill_tolerance_mm)
                                    .range(0.0..=3.0)
                                    .speed(0.1),
                            )
                            .changed()
                        {
                            dc.override_enabled = true;
                        }
                        ui.end_row();

                        ui.label("纵缝焊缝系数:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut dc.long_weld_phi)
                                    .range(0.6..=1.0)
                                    .speed(0.05),
                            )
                            .changed()
                        {
                            dc.override_enabled = true;
                        }
                        ui.label("环缝焊缝系数:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut dc.circ_weld_phi)
                                    .range(0.6..=1.0)
                                    .speed(0.05),
                            )
                            .changed()
                        {
                            dc.override_enabled = true;
                        }
                        ui.end_row();

                        ui.label("设计内压 MPa:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut dc.design_internal_p_mpa)
                                    .range(0.0..=50.0)
                                    .speed(0.1),
                            )
                            .changed()
                        {
                            dc.override_enabled = true;
                        }
                        ui.label("设计外压 MPa:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut dc.design_external_p_mpa)
                                    .range(0.0..=5.0)
                                    .speed(0.05),
                            )
                            .changed()
                        {
                            dc.override_enabled = true;
                        }
                        ui.end_row();

                        ui.label("内压设计温度 ℃:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut dc.design_internal_t_c)
                                    .range(-196.0..=650.0)
                                    .speed(5.0),
                            )
                            .changed()
                        {
                            dc.override_enabled = true;
                        }
                        ui.label("外压设计温度 ℃:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut dc.design_external_t_c)
                                    .range(-196.0..=650.0)
                                    .speed(5.0),
                            )
                            .changed()
                        {
                            dc.override_enabled = true;
                        }
                        ui.end_row();

                        ui.label("内部腐蚀裕量 mm:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut dc.inner_corr_mm)
                                    .range(0.0..=12.0)
                                    .speed(0.5),
                            )
                            .changed()
                        {
                            dc.override_enabled = true;
                        }
                        ui.label("外部腐蚀裕量 mm:");
                        if ui
                            .add(
                                egui::DragValue::new(&mut dc.outer_corr_mm)
                                    .range(0.0..=6.0)
                                    .speed(0.5),
                            )
                            .changed()
                        {
                            dc.override_enabled = true;
                        }
                        ui.end_row();
                    });
            });

            ui.add_space(4.0);
            // 4. 三温力学性能计算结果表
            gh_group_box(
                ui,
                "计算结果（常温 / 内压设计温度 / 外压设计温度）",
                |ui| {
                    Grid::new(format!("{id_prefix}_dc_res_tbl"))
                        .striped(true)
                        .num_columns(4)
                        .spacing([14.0, 3.0])
                        .show(ui, |ui| {
                            ui.label(RichText::new("力学性能指标").strong());
                            ui.label(RichText::new("常温下的 (20℃)").strong());
                            ui.label(
                                RichText::new(format!("内压温度 ({:.0}℃)", dc.design_internal_t_c))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(
                                RichText::new(format!("外压温度 ({:.0}℃)", dc.design_external_t_c))
                                    .strong(),
                            );
                            ui.end_row();

                            ui.label("许用应力 [σ] (MPa)");
                            ui.label(format!("{:.1}", q_room.sigma_20_mpa));
                            ui.label(
                                RichText::new(format!("{:.1}", q_int.sigma_t_mpa))
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(format!("{:.1}", q_ext.sigma_t_mpa));
                            ui.end_row();

                            ui.label("屈服强度 ReL (MPa)");
                            ui.label(format!("{rel_room:.1}"));
                            ui.label(format!("{rel_int:.1}"));
                            ui.label(format!("{rel_ext:.1}"));
                            ui.end_row();

                            ui.label("弹性模量 E (GPa)");
                            ui.label(format!("{:.1}", q_room.elastic_modulus_mpa / 1000.0));
                            ui.label(format!("{:.1}", q_int.elastic_modulus_mpa / 1000.0));
                            ui.label(format!("{:.1}", q_ext.elastic_modulus_mpa / 1000.0));
                            ui.end_row();

                            ui.label("高温持久强度极限平均值");
                            ui.label("0.0");
                            ui.label("0.0");
                            ui.label("0.0");
                            ui.end_row();

                            ui.label("热膨胀系数 (10⁻⁶/℃)");
                            ui.label(format!("{:.2}", q_room.thermal_expansion_1e6_per_c));
                            ui.label(format!("{:.2}", q_int.thermal_expansion_1e6_per_c));
                            ui.label(format!("{:.2}", q_ext.thermal_expansion_1e6_per_c));
                            ui.end_row();
                        });
                    ui.add_space(3.0);
                    ui.label(
                        RichText::new(format!(
                            "抗拉强度 Rm ≈ {rm_approx:.0} MPa | 厚度分组：{} | 依据：{}",
                            q_int.thickness_range_label, q_int.standard_full
                        ))
                        .size(10.3)
                        .color(theme::TEXT_SECONDARY),
                    );
                },
            );
        });

    // 底部高亮条：有效厚度 / 计算厚度 / MAWP
    ui.add_space(4.0);
    let pass_col = if eff_t >= calc_t {
        Color32::from_rgb(16, 132, 58)
    } else {
        Color32::from_rgb(206, 42, 42)
    };
    Frame::new()
        .fill(theme::SURFACE_SUBHEADER)
        .stroke(Stroke::new(1.0, pass_col))
        .corner_radius(CornerRadius::same(2))
        .inner_margin(Margin::symmetric(10, 5))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "有效厚度: {eff_t:.2} mm   计算厚度: {calc_t:.2} mm   MAWP: {mawp:.2} MPa   [{}]",
                        if eff_t >= calc_t { "满足 GB/T 150.3" } else { "厚度不足" }
                    ))
                    .size(11.5)
                    .strong()
                    .color(pass_col),
                );
            });
        });
}

#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_main_part_dialog(
    dlg: &mut ActiveDialog,
    app: &mut PvStudioApp,
    ctx: &Context,
    state: &mut DialogFrameState,
) -> bool {
    let active_ap_idx = resolve_active_assembly_index(app);
    let shell_mat = state.shell_mat.clone();
    let design_p = state.design_p;
    let design_t = state.design_t;
    let corr_a = state.corr_a;
    let weld_phi = state.weld_phi;
    let mut keep_open = state.keep_open;
    let mut close_clicked = state.close_clicked;
    let mut submit_cmd: Option<EngineCommand> = None;
    let mut extra_cmds: Vec<EngineCommand> = Vec::new();
    let mut apply_bg: Option<BackgroundConfig> = None;
    let mut handled = true;

    match dlg {
        ActiveDialog::EllipticalHead {
            edit_id,
            name,
            material,
            di_mm,
            straight_flange_mm,
            thickness_mm,
            blank_thickness_mm,
            thinning_pct,
            flipped,
            standard,
            head_type,
            forming_method,
            clad,
            design_cond,
        } => {
            let eh_tab_id = egui::Id::NULL.with("pv_eh_gh_tab");
            let mut eh_tab = ctx
                .data_mut(|d| d.get_temp::<usize>(eh_tab_id))
                .unwrap_or(0);
            let min_formed = *blank_thickness_mm * (1.0 - *thinning_pct / 100.0);
            let dome_hi = *di_mm * 0.25;
            let total_depth = dome_hi + *straight_flange_mm;
            let inner_area =
                formulas::elliptical_head_2to1_surface_area_m2(*di_mm, *straight_flange_mm);
            let outer_area = formulas::elliptical_head_2to1_surface_area_m2(
                *di_mm + 2.0 * *thickness_mm,
                *straight_flange_mm,
            );
            let vol_m3 = formulas::elliptical_head_2to1_volume_m3(*di_mm, *straight_flange_mm);
            let eh_rho = exact_gb150_material(material, *thickness_mm, design_t).density_kg_m3;
            let base_mass_kg = 0.5 * (inner_area + outer_area) * (*thickness_mm / 1000.0) * eh_rho;
            let clad_mass_kg = clad.clad_weight_kg(inner_area);
            let total_mass_kg = base_mass_kg + clad_mass_kg;
            let blank_d = formulas::elliptical_head_blank_diameter_mm(
                *di_mm,
                *straight_flange_mm,
                *thickness_mm,
            );
            let eff_p = if design_cond.override_enabled {
                design_cond.design_internal_p_mpa
            } else {
                design_p
            };
            let eff_t = if design_cond.override_enabled {
                design_cond.design_internal_t_c
            } else {
                design_t
            };
            let eff_c = if design_cond.override_enabled {
                design_cond.inner_corr_mm
            } else {
                corr_a
            };
            let eff_phi = if design_cond.override_enabled {
                design_cond.long_weld_phi
            } else {
                weld_phi
            };
            let mat_q = exact_gb150_material(material, *thickness_mm, eff_t);
            let allow_s = mat_q.sigma_t_mpa;
            let head_calc = StrengthEstimator::estimate_elliptical_head_thickness(
                eff_p,
                *di_mm,
                allow_s,
                eff_phi,
                eff_c,
                mat_q.mill_tolerance_mm,
            );
            let head_invalid_reason =
                strength_invalid_reason(&mat_q, head_calc.applicability_note.as_deref());
            let head_ok =
                head_invalid_reason.is_none() && min_formed >= head_calc.design_thickness_mm;

            let is_edit = edit_id.is_some();
            let std_id = egui::Id::NULL.with(("pv_eh_std_hdr", edit_id.unwrap_or(0)));
            let selected_head_type = HeadStandardType::from_code(head_type);
            let std_head = selected_head_type.and_then(|head_type| {
                StandardsCatalog::find_head_by_type(head_type, (*di_mm).round() as u32)
            });
            let initial_head_actual = HeadActual {
                inner_diameter_mm: Some(*di_mm),
                straight_flange_mm: Some(*straight_flange_mm),
                inner_depth_hi_mm: Some(*di_mm * 0.25),
                crown_radius_mm: None,
                knuckle_radius_mm: None,
            };
            let init_eh_dev = selected_head_type
                .map_or_else(
                    || check_head_conformance(None, initial_head_actual, None),
                    |head_type| {
                        check_head_conformance_for_type(
                            head_type,
                            std_head,
                            initial_head_actual,
                            None,
                        )
                    },
                )
                .is_non_standard();
            let mut std_hdr = ctx
                .data_mut(|d| d.get_temp::<StandardDrivenHeaderState>(std_id))
                .unwrap_or_else(|| {
                    let mut s = StandardDrivenHeaderState::new(if standard.trim().is_empty() {
                        "GB/T 25198-2023"
                    } else {
                        standard.as_str()
                    });
                    if is_edit && init_eh_dev {
                        s.lock_to_standard = false;
                    }
                    s
                });
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "elliptical_head_param",
                "椭圆封头 · GB/T 25198-2023",
                [720.0, 560.0],
                &mut keep_open,
                |ui| {
                    let hdr_out = render_standard_driven_header(
                        ui,
                        "eh_std_hdr_cb",
                        "封头",
                        &mut std_hdr,
                        std_head.is_some(),
                    );
                    if hdr_out.standard_applied
                        && let Some(rec) = std_head
                    {
                        *straight_flange_mm = rec.straight_flange_h;
                        *standard = std_hdr.standard_code.clone();
                    }
                    let current_head_actual = HeadActual {
                        inner_diameter_mm: Some(*di_mm),
                        straight_flange_mm: Some(*straight_flange_mm),
                        inner_depth_hi_mm: Some(*di_mm * 0.25),
                        crown_radius_mm: None,
                        knuckle_radius_mm: None,
                    };
                    let eh_conf = selected_head_type.map_or_else(
                        || check_head_conformance(None, current_head_actual, None),
                        |head_type| {
                            check_head_conformance_for_type(
                                head_type,
                                std_head,
                                current_head_actual,
                                None,
                            )
                        },
                    );
                    gh_conformance_banner_ui(ui, &eh_conf);
                    ui.add_space(3.0);
                    gh_tab_bar(ui, &mut eh_tab, &["几何信息", "设计条件"]);

                    if eh_tab == 0 {
                        ui.horizontal(|ui| {
                            // 左段：基本几何 + 封头成形 + 复合板/堆焊
                            ui.vertical(|ui| {
                                ui.set_width(gh_form_left_column_width(ui.available_width()));
                                gh_group_box(ui, "封头基本几何参数", |ui| {
                                    Grid::new("eh_form").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                                        ui.label("封头型式:");
                                        ui.horizontal(|ui| {
                                            ui.radio_value(head_type, "EHA".to_string(), "EHA (以内径)");
                                            ui.radio_value(head_type, "EHB".to_string(), "EHB (以外径)");
                                        });
                                        ui.end_row();
                                        ui.label("元件名称:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::TextEdit::singleline(name).desired_width(120.0));
                                            ui.checkbox(flipped, "左/下封头");
                                        });
                                        ui.end_row();
                                        ui.label("基层材料:");
                                        material_picker_ui(ui, "eh_mat", material, shell_mat.as_deref(), 120.0);
                                        ui.end_row();
                                        ui.label("封头内径 Di(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(di_mm).range(150.0..=12000.0).speed(10.0));
                                            egui::ComboBox::from_id_salt("eh_di_std_cb")
                                                .selected_text("常用Di")
                                                .width(68.0)
                                                .show_ui(ui, |ui| {
                                                    for d in [600.0, 800.0, 1000.0, 1200.0, 1600.0, 2000.0, 2200.0, 2600.0, 3000.0] {
                                                        if ui.selectable_label((*di_mm - d).abs() < 1.0, format!("{d:.0}")).clicked() {
                                                            *di_mm = d;
                                                        }
                                                    }
                                                });
                                        });
                                        ui.end_row();
                                        ui.label("直边 h / 名义厚 δn:");
                                        let lock_sf = std_hdr.lock_to_standard && std_head.is_some();
                                        ui.horizontal(|ui| {
                                            ui.add_enabled(
                                                !lock_sf,
                                                egui::DragValue::new(straight_flange_mm).range(15.0..=100.0).suffix("mm"),
                                            );
                                            ui.label("δn:");
                                            ui.add(egui::DragValue::new(thickness_mm).range(3.0..=150.0).speed(0.5).suffix("mm"));
                                        });
                                        ui.end_row();
                                    });
                                    ui.add_space(4.0);
                                    render_material_mech_card(ui, material, *thickness_mm, eff_t);
                                });
                                ui.add_space(4.0);
                                gh_group_box(ui, "封头成形（GB/T 25198）", |ui| {
                                    Grid::new("eh_forming_inline").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                                        ui.label("成形方法:");
                                        ui.horizontal(|ui| {
                                            if ui.radio(forming_method == "冷冲压法", "冷冲压").clicked() {
                                                *forming_method = "冷冲压法".to_string();
                                                *thinning_pct = 15.0;
                                            }
                                            if ui.radio(forming_method == "热冲压法", "热冲压").clicked() {
                                                *forming_method = "热冲压法".to_string();
                                                *thinning_pct = 10.0;
                                            }
                                            if ui.radio(forming_method == "冷旋压法", "旋压").clicked() {
                                                *forming_method = "冷旋压法".to_string();
                                                *thinning_pct = 12.0;
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("投料厚度 (mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(blank_thickness_mm).range(3.0..=160.0).speed(0.5));
                                            if ui.small_button("计算").on_hover_text("按名义厚与减薄率反算推荐投料厚").clicked() {
                                                *blank_thickness_mm = (*thickness_mm / (1.0 - *thinning_pct / 100.0).max(0.5)).ceil();
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("减薄率% / 最小成形:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(thinning_pct).range(5.0..=25.0).speed(0.5).suffix("%"));
                                            if ui.small_button("查询").on_hover_text("按 GB/T 25198 常规减薄率复位").clicked() {
                                                *thinning_pct = match forming_method.as_str() {
                                                    "热冲压法" => 10.0,
                                                    "冷旋压法" => 12.0,
                                                    _ => 15.0,
                                                };
                                            }
                                            ui.label(RichText::new(format!("{min_formed:.2}mm")).strong().color(theme::ACCENT_DARK));
                                        });
                                        ui.end_row();
                                    });
                                });
                                ui.add_space(4.0);
                                gh_group_box(ui, "复合板 / 堆焊复(覆)层", |ui| {
                                    ui.checkbox(&mut clad.enabled, "是否有复合板和堆焊");
                                    if clad.enabled {
                                        Grid::new("eh_clad_inline").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                                            ui.label("处理方式:");
                                            ui.horizontal(|ui| {
                                                for pk in ["复合板", "堆焊"] {
                                                    if ui.radio(clad.process_kind == pk, pk).clicked() {
                                                        clad.process_kind = pk.to_string();
                                                    }
                                                }
                                            });
                                            ui.end_row();
                                            ui.label("复(覆)层厚 δc / 牌号:");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::DragValue::new(&mut clad.clad_thickness_mm).range(1.0..=20.0).speed(0.5).suffix("mm"));
                                                material_picker_ui(ui, "eh_clad_mat", &mut clad.clad_material, Some("S30408"), 86.0);
                                            });
                                            ui.end_row();
                                        });
                                    }
                                });
                            });

                            // 右段：矢量工程尺寸图 + 实时规范查询结果卡（上下平衡）
                            ui.vertical(|ui| {
                                ui.set_width(310.0);
                                let sheet_cache_id =
                                    egui::Id::NULL.with(("pv_dlg_sheet_head", edit_id.unwrap_or(0)));
                                let mut show_std_sheet = false;
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("图示 (2:1 标准椭圆封头 {head_type})"))
                                            .size(11.0)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        show_std_sheet =
                                            dialog_sheet_toggle_ui(ui, ctx, sheet_cache_id);
                                    });
                                });
                                if show_std_sheet {
                                    let tab_uid = app.engine.current().map_or(0, |t| t.tab_uid);
                                    let params_hash = sheet_params_hash(|h| {
                                        use std::hash::Hash;
                                        di_mm.to_bits().hash(h);
                                        straight_flange_mm.to_bits().hash(h);
                                        thickness_mm.to_bits().hash(h);
                                        min_formed.to_bits().hash(h);
                                        material.hash(h);
                                        standard.hash(h);
                                    });
                                    let std_label = if standard.trim().is_empty() {
                                        "GB/T 25198-2023"
                                    } else {
                                        standard.as_str()
                                    };
                                    render_dialog_sheet_preview(
                                        ui,
                                        ctx,
                                        &DialogSheetPreviewSpec {
                                            cache_id: sheet_cache_id,
                                            tab_uid,
                                            params_hash,
                                            view_kind: pv_ui_kit::canvas_2d::view_kind::ELLIPTICAL_HEAD_BLANK,
                                            desired_size: Vec2::new(310.0, 215.0),
                                            enlarged_title: "椭圆封头下料国标图纸 (GB/T 25198-2023)",
                                        },
                                        || {
                                            pv_export::build_elliptical_head_blank_sheet(
                                                &pv_export::EllipticalHeadBlankSheetParams {
                                                    di_mm: *di_mm,
                                                    straight_flange_mm: *straight_flange_mm,
                                                    nominal_thk_mm: *thickness_mm,
                                                    min_formed_thk_mm: min_formed,
                                                    material,
                                                    standard: std_label,
                                                },
                                            )
                                        },
                                    );
                                } else {
                                    let (rect, _) = diagrams::adaptive_diagram_rect(ui, 310.0, 215.0);
                                    diagrams::draw_elliptical_head_diagram_clad(
                                        ui.painter(),
                                        rect,
                                        *di_mm,
                                        *thickness_mm,
                                        *straight_flange_mm,
                                        if clad.is_active() { clad.clad_thickness_mm } else { 0.0 },
                                    );
                                }
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "规格: {}",
                                        clad.head_spec_description(*di_mm, *thickness_mm, min_formed, *straight_flange_mm)
                                    ))
                                    .size(10.5)
                                    .family(theme::semibold_family())
                                    .color(theme::ACCENT_DARK),
                                );
                                ui.add_space(4.0);

                                let std_head = selected_head_type.and_then(|head_type| {
                                    StandardsCatalog::find_head_by_type(
                                        head_type,
                                        di_mm.round() as u32,
                                    )
                                });
                                crate::dialog_helpers::cad_result_card(
                                    ui,
                                    "查询结果 (GB/T 25198-2023)",
                                    |ui| {
                                        if let Some(rec) = std_head {
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new(format!("标准直边参考 h={:.0}mm", rec.straight_flange_h))
                                                        .size(10.3)
                                                        .color(theme::TEXT_SECONDARY),
                                                );
                                                if ui.small_button(format!("套用h={:.0}", rec.straight_flange_h)).clicked() {
                                                    *straight_flange_mm = rec.straight_flange_h;
                                                }
                                            });
                                        }
                                        let std_d0 = std_head.map(|r| r.blank_diameter_d0).unwrap_or(blank_d);
                                        Grid::new("eh_calc_kv").num_columns(2).spacing([14.0, 3.0]).show(ui, |ui| {
                                            ui.label(RichText::new(format!("容积: {vol_m3:.4} m³")).size(10.8));
                                            ui.label(RichText::new(format!("封头质量: {total_mass_kg:.1} kg")).size(10.8));
                                            ui.end_row();
                                            ui.label(RichText::new(format!("曲面/总深: {dome_hi:.0}/{total_depth:.0} mm")).size(10.8));
                                            ui.label(RichText::new(format!("展开径: {std_d0:.0} mm")).size(10.8));
                                            ui.end_row();
                                            if clad.is_active() {
                                                ui.label(
                                                    RichText::new(format!("复层质量: {clad_mass_kg:.2} kg"))
                                                        .size(10.8)
                                                        .family(theme::semibold_family())
                                                        .color(Color32::from_rgb(156, 36, 132)),
                                                );
                                                ui.label("");
                                                ui.end_row();
                                            }
                                        });
                                        ui.add_space(3.0);
                                        ui.horizontal_wrapped(|ui| {
                                            let (tag, col) = if head_invalid_reason.is_some() {
                                                ("超限/未校核", Color32::from_rgb(206, 42, 42))
                                            } else if head_ok {
                                                ("合格", Color32::from_rgb(16, 132, 58))
                                            } else {
                                                ("成形厚度不足", Color32::from_rgb(206, 42, 42))
                                            };
                                            let res_lbl = ui.label(
                                                RichText::new(format!(
                                                    "GB/T 150.2({}): [σ]ᵗ={allow_s:.1} → δd={:.1}/推荐δn={:.0}mm [{tag}]",
                                                    mat_q.grade,
                                                    head_calc.design_thickness_mm,
                                                    head_calc.recommended_nominal_mm,
                                                ))
                                                .size(10.4)
                                                .color(col),
                                            );
                                            if let Some(reason) = &head_invalid_reason {
                                                res_lbl.on_hover_text(reason);
                                            }
                                            if head_invalid_reason.is_none()
                                                && !head_ok
                                                && ui.small_button("套用推荐厚").clicked()
                                            {
                                                *thickness_mm = head_calc.recommended_nominal_mm;
                                                *blank_thickness_mm = (head_calc.recommended_nominal_mm + 2.0).max(*blank_thickness_mm);
                                            }
                                        });
                                        if let Some(reason) = &head_invalid_reason {
                                            ui.label(
                                                RichText::new(format!("⚠ {reason}"))
                                                    .size(10.2)
                                                    .color(Color32::from_rgb(206, 42, 42)),
                                            );
                                        }
                                    },
                                );
                            });
                        });
                    } else {
                        render_design_condition_tab(
                            ui,
                            "eh",
                            material,
                            shell_mat.as_deref(),
                            *di_mm,
                            *thickness_mm,
                            true,
                            clad,
                            design_cond,
                        );
                    }
                },
                |ui| dialog_footer_buttons_ui(ui, is_edit, false, "确定"),
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
            ) {
                let min_formed_out = *blank_thickness_mm * (1.0 - *thinning_pct / 100.0);
                let kind = MainComponentKind::EllipticalHead {
                    inner_diameter_mm: *di_mm,
                    thickness_mm: *thickness_mm,
                    blank_thickness_mm: *blank_thickness_mm,
                    min_formed_thickness_mm: min_formed_out,
                    straight_flange_mm: *straight_flange_mm,
                    flipped: *flipped,
                    standard: standard.clone(),
                };
                submit_cmd = Some(if let Some(id) = *edit_id {
                    queue_diameter_cascade(app, id, &kind, &mut extra_cmds);
                    EngineCommand::UpdateMainComponent {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                    }
                } else {
                    EngineCommand::AppendMainComponent {
                        assembly_index: active_ap_idx,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                        visual: PartVisual::rgb(78, 152, 218),
                    }
                });
                extra_cmds.push(EngineCommand::SetNodeCladAndDesignCond {
                    node_id: edit_id.unwrap_or(0),
                    clad: clad.clone(),
                    design_cond: design_cond.clone(),
                });
                extra_cmds.push(EngineCommand::SetMainPartExtraMeta {
                    node_id: edit_id.unwrap_or(0),
                    meta: pv_model::MainPartExtraMeta {
                        head_type: head_type.clone(),
                        forming_method: forming_method.clone(),
                        thinning_pct: *thinning_pct,
                        ..Default::default()
                    },
                });
                if act == DialogAction::ConfirmClose {
                    close_clicked = true;
                }
            }
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let eh_preview_kind = MainComponentKind::EllipticalHead {
                inner_diameter_mm: *di_mm,
                thickness_mm: *thickness_mm,
                blank_thickness_mm: *blank_thickness_mm,
                min_formed_thickness_mm: *blank_thickness_mm * (1.0 - *thinning_pct / 100.0),
                straight_flange_mm: *straight_flange_mm,
                flipped: *flipped,
                standard: standard.clone(),
            };
            let eh_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                di_mm.to_bits().hash(h);
                straight_flange_mm.to_bits().hash(h);
                thickness_mm.to_bits().hash(h);
                blank_thickness_mm.to_bits().hash(h);
                thinning_pct.to_bits().hash(h);
                flipped.hash(h);
                standard.hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "elliptical_head_param",
                eh_hash,
                *edit_id,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: eh_preview_kind.clone(),
                },
                || EngineCommand::AppendMainComponent {
                    assembly_index: active_ap_idx,
                    name: name.clone(),
                    material: material.clone(),
                    kind: eh_preview_kind.clone(),
                    visual: PartVisual::rgb(78, 152, 218),
                },
            );
            ctx.data_mut(|d| {
                if !keep_open || close_clicked {
                    d.remove_temp::<usize>(eh_tab_id);
                    d.remove_temp::<StandardDrivenHeaderState>(std_id);
                } else {
                    d.insert_temp(eh_tab_id, eh_tab);
                    d.insert_temp(std_id, std_hdr);
                }
            });
            if !keep_open || close_clicked {
                clear_dialog_sheet_preview(
                    ctx,
                    egui::Id::NULL.with(("pv_dlg_sheet_head", edit_id.unwrap_or(0))),
                );
            }
        }
        ActiveDialog::Cylinder {
            edit_id,
            insert_before,
            name,
            material,
            di_mm,
            thickness_mm,
            length_mm,
            shell_kind,
            trim_l1_mm,
            trim_d1_mm,
            trim_l2_mm,
            trim_d2_mm,
            clad,
            design_cond,
        } => {
            let cyl_tab_id = egui::Id::NULL.with("pv_cyl_gh_tab");
            let mut cyl_tab = ctx
                .data_mut(|d| d.get_temp::<usize>(cyl_tab_id))
                .unwrap_or(0);
            let title = if insert_before.is_some() {
                "插入主构件（筒节） · GB/T 150.3-2024"
            } else {
                "筒体 / 筒节 · GB/T 150.3-2024"
            };
            let vol = formulas::cylinder_solid_volume_m3(*di_mm, *thickness_mm, *length_mm);
            let ivol = formulas::cylinder_internal_volume_m3(*di_mm, *length_mm);
            let unfold = std::f64::consts::PI * (*di_mm + *thickness_mm);
            let outer_area = std::f64::consts::PI
                * ((*di_mm + 2.0 * *thickness_mm) / 1000.0)
                * (*length_mm / 1000.0);
            let inner_area = std::f64::consts::PI * (*di_mm / 1000.0) * (*length_mm / 1000.0);
            let clad_weight = clad.clad_weight_kg(inner_area);
            let cyl_rho = exact_gb150_material(material, *thickness_mm, design_t).density_kg_m3;
            let weight = vol * cyl_rho + clad_weight;
            let eff_p = if design_cond.override_enabled {
                design_cond.design_internal_p_mpa
            } else {
                design_p
            };
            let eff_t = if design_cond.override_enabled {
                design_cond.design_internal_t_c
            } else {
                design_t
            };
            let eff_c = if design_cond.override_enabled {
                design_cond.inner_corr_mm
            } else {
                corr_a
            };
            let eff_phi = if design_cond.override_enabled {
                design_cond.long_weld_phi
            } else {
                weld_phi
            };
            let mat_q = exact_gb150_material(material, *thickness_mm, eff_t);
            let allow_s = mat_q.sigma_t_mpa;
            let cyl_calc = StrengthEstimator::estimate_cylinder_thickness(
                eff_p,
                *di_mm,
                allow_s,
                eff_phi,
                eff_c,
                mat_q.mill_tolerance_mm,
            );
            let cyl_invalid_reason =
                strength_invalid_reason(&mat_q, cyl_calc.applicability_note.as_deref());
            let cyl_ok =
                cyl_invalid_reason.is_none() && *thickness_mm >= cyl_calc.design_thickness_mm;

            let is_edit = edit_id.is_some();
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "cylinder_param",
                title,
                [720.0, 535.0],
                &mut keep_open,
                |ui| {
                    gh_tab_bar(ui, &mut cyl_tab, &["几何信息", "设计条件"]);

                    // 高惠 PV 筒体始端/末端不等厚对焊削边自动校核（GB/T 150.4-2024）
                    let adj_thicknesses: (AdjacentCourseThk, AdjacentCourseThk) = app
                        .engine
                        .current()
                        .map(|tab| {
                            let shell_t = |mc: &MainComponent| -> AdjacentCourseThk {
                                let t = match mc.kind {
                                    MainComponentKind::Cylinder { thickness_mm, .. }
                                    | MainComponentKind::EllipticalHead { thickness_mm, .. }
                                    | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                                    | MainComponentKind::Cone { thickness_mm, .. }
                                    | MainComponentKind::Skirt { thickness_mm, .. } => thickness_mm,
                                    _ => return None,
                                };
                                Some((mc.name.clone(), t))
                            };
                            if let Some(eid) = *edit_id {
                                for ap in &tab.doc.assemblies {
                                    if let Some(pos) = ap.main_chain.iter().position(|m| m.id == eid) {
                                        let prev = pos.checked_sub(1).and_then(|i| ap.main_chain.get(i)).and_then(shell_t);
                                        let next = ap.main_chain.get(pos + 1).and_then(shell_t);
                                        return (prev, next);
                                    }
                                }
                            } else if let Some(ap) = tab.doc.assemblies.first() {
                                let prev = ap.main_chain.last().and_then(shell_t);
                                return (prev, None);
                            }
                            (None, None)
                        })
                        .unwrap_or((None, None));

                    if cyl_tab == 0 {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width(gh_form_left_column_width(ui.available_width()));
                                gh_group_box(ui, "筒体参数", |ui| {
                                    Grid::new("cyl_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                        ui.label("筒体类型:");
                                        ui.horizontal(|ui| {
                                            for sk in ["卷制筒体", "无缝钢管", "锻焊筒体"] {
                                                ui.radio_value(shell_kind, sk.to_string(), sk);
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("元件名:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("基层材料:");
                                        material_picker_ui(ui, "cyl_mat", material, shell_mat.as_deref(), 125.0);
                                        ui.end_row();
                                        ui.label("筒体内径 Di(mm):");
                                        ui.add(egui::DragValue::new(di_mm).range(150.0..=12000.0).speed(10.0));
                                        ui.end_row();
                                        ui.label("名义壁厚 δn(mm):");
                                        ui.add(egui::DragValue::new(thickness_mm).range(3.0..=200.0).speed(0.5));
                                        ui.end_row();
                                        ui.label("筒体长度 L(mm):");
                                        ui.add(egui::DragValue::new(length_mm).range(100.0..=30000.0).speed(25.0));
                                        ui.end_row();
                                    });
                                    ui.add_space(4.0);
                                    render_material_mech_card(ui, material, *thickness_mm, eff_t);
                                });
                                ui.add_space(4.0);
                                gh_group_box(ui, "复合板 / 堆焊复(覆)层", |ui| {
                                    ui.checkbox(&mut clad.enabled, "是否有复合板和堆焊");
                                    if clad.enabled {
                                        Grid::new("cyl_clad_inline").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                                            ui.label("处理方式:");
                                            ui.horizontal(|ui| {
                                                for pk in ["复合板", "堆焊"] {
                                                    if ui.radio(clad.process_kind == pk, pk).clicked() {
                                                        clad.process_kind = pk.to_string();
                                                    }
                                                }
                                            });
                                            ui.end_row();
                                            ui.label("复(覆)层厚 δc / 牌号:");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::DragValue::new(&mut clad.clad_thickness_mm).range(1.0..=20.0).speed(0.5).suffix("mm"));
                                                material_picker_ui(ui, "cyl_clad_mat", &mut clad.clad_material, Some("S30408"), 86.0);
                                            });
                                            ui.end_row();
                                        });
                                    }
                                });
                                ui.add_space(4.0);
                                gh_group_box(ui, "始/末端不等厚对焊削边（GB/T 150.4-2024）", |ui| {
                                    for (end_lbl, adj_opt, l_sel, d_sel) in [
                                        (
                                            "始端对接",
                                            &adj_thicknesses.0,
                                            &mut *trim_l1_mm,
                                            &mut *trim_d1_mm,
                                        ),
                                        (
                                            "末端对接",
                                            &adj_thicknesses.1,
                                            &mut *trim_l2_mm,
                                            &mut *trim_d2_mm,
                                        ),
                                    ] {
                                        if let Some((adj_name, adj_t)) = adj_opt {
                                            let diff = (*thickness_mm - *adj_t).abs();
                                            let min_t = (*thickness_mm).min(*adj_t);
                                            let need_taper = diff > 3.0 || diff > 0.25 * min_t;
                                            let rec_len = (diff * 3.0).ceil();
                                            let thicker_side = if *thickness_mm > *adj_t { "本筒体削薄" } else { "相邻件削薄" };
                                            ui.horizontal_wrapped(|ui| {
                                                let txt = if need_taper {
                                                    format!(
                                                        "{end_lbl}「{adj_name}」(δ={adj_t:.0})：Δδ={diff:.1}mm → 推荐削边 1:3，L≥{rec_len:.0}mm（{thicker_side}）"
                                                    )
                                                } else {
                                                    format!("{end_lbl}「{adj_name}」(δ={adj_t:.0})：Δδ={diff:.1}mm ✓ 无需削边")
                                                };
                                                ui.label(
                                                    RichText::new(txt)
                                                        .size(10.3)
                                                        .color(if need_taper { Color32::from_rgb(186, 102, 16) } else { theme::WORKSHOP_GREEN }),
                                                );
                                                if need_taper
                                                    && cyl_invalid_reason.is_none()
                                                    && *adj_t >= cyl_calc.design_thickness_mm
                                                {
                                                    if ui
                                                        .small_button(format!("等厚对齐({adj_t:.0})"))
                                                        .on_hover_text("相邻壳体壁厚满足本筒体强度要求，一键等厚免削边")
                                                        .clicked()
                                                    {
                                                        *thickness_mm = *adj_t;
                                                        *l_sel = 0.0;
                                                        *d_sel = 0.0;
                                                    }
                                                }
                                                // P1①：本筒体更厚时一键填入推荐削边值（1:3 斜度）
                                                if need_taper
                                                    && *thickness_mm > *adj_t
                                                    && cyl_invalid_reason.is_none()
                                                    && ui
                                                        .small_button(format!("推荐削边 L{rec_len:.0}/δ{adj_t:.0}"))
                                                        .on_hover_text("按 GB/T 150.4 1:3 斜度自动填入削边长度与削薄后对接厚度")
                                                        .clicked()
                                                {
                                                    *l_sel = rec_len;
                                                    *d_sel = *adj_t;
                                                }
                                            });
                                        } else {
                                            ui.label(RichText::new(format!("{end_lbl}：无相邻承压壳体")).size(10.2).color(theme::TEXT_MUTED));
                                        }
                                        // 可编辑削边参数（写入侧表供 BOM 下料与工艺消费）
                                        Grid::new(format!("cyl_trim_{end_lbl}"))
                                            .num_columns(4)
                                            .spacing([8.0, 3.0])
                                            .show(ui, |ui| {
                                                ui.label(RichText::new(format!("{end_lbl}削边 L/δ:")).size(10.5));
                                                ui.add(egui::DragValue::new(l_sel).range(0.0..=3000.0).speed(5.0).suffix("mm"));
                                                ui.label("/");
                                                ui.add(egui::DragValue::new(d_sel).range(0.0..=200.0).speed(0.5).suffix("mm"));
                                                ui.end_row();
                                            });
                                    }
                                });
                            });
                            ui.vertical(|ui| {
                                ui.set_width(310.0);
                                let cyl_sheet_id = egui::Id::NULL
                                    .with(("pv_dlg_sheet_cylinder", edit_id.unwrap_or(0)));
                                let mut show_std_sheet = false;
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("图示 ({shell_kind})"))
                                            .size(11.0)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            show_std_sheet =
                                                dialog_sheet_toggle_ui(ui, ctx, cyl_sheet_id);
                                        },
                                    );
                                });
                                if show_std_sheet {
                                    let tab_uid = app.engine.current().map_or(0, |t| t.tab_uid);
                                    let params_hash = sheet_params_hash(|h| {
                                        use std::hash::Hash;
                                        di_mm.to_bits().hash(h);
                                        thickness_mm.to_bits().hash(h);
                                        length_mm.to_bits().hash(h);
                                        material.hash(h);
                                        eff_phi.to_bits().hash(h);
                                    });
                                    render_dialog_sheet_preview(
                                        ui,
                                        ctx,
                                        &DialogSheetPreviewSpec {
                                            cache_id: cyl_sheet_id,
                                            tab_uid,
                                            params_hash,
                                            view_kind: crate::dialog_helpers::extra_view_kind::CYLINDER,
                                            desired_size: Vec2::new(310.0, 210.0),
                                            enlarged_title: "筒体参数化国标工程图纸",
                                        },
                                        || {
                                            crate::dialog_helpers::build_cylinder_dialog_sheet(
                                                *di_mm,
                                                *thickness_mm,
                                                *length_mm,
                                                material,
                                                eff_phi,
                                            )
                                        },
                                    );
                                } else {
                                    let (rect, _) = diagrams::adaptive_diagram_rect(ui, 310.0, 210.0);
                                    diagrams::draw_cylinder_diagram(
                                        ui.painter(),
                                        rect,
                                        *di_mm,
                                        *thickness_mm,
                                        *length_mm,
                                    );
                                }
                                ui.add_space(6.0);
                                crate::dialog_helpers::cad_result_card(
                                    ui,
                                    "实时查询与强度校核",
                                    |ui| {
                                        Grid::new("cyl_calc_kv").num_columns(2).spacing([14.0, 3.0]).show(ui, |ui| {
                                            ui.label(RichText::new(format!("理论单重: {weight:.1} kg")).size(10.8));
                                            ui.label(RichText::new(format!("内容积: {ivol:.4} m³")).size(10.8));
                                            ui.end_row();
                                            ui.label(RichText::new(format!("展开长度: {unfold:.1} mm")).size(10.8));
                                            ui.label(RichText::new(format!("外/内面积: {outer_area:.2}/{inner_area:.2} m²")).size(10.8));
                                            ui.end_row();
                                            if clad.is_active() {
                                                ui.label(
                                                    RichText::new(format!("复层质量: {clad_weight:.2} kg"))
                                                        .size(10.8)
                                                        .family(theme::semibold_family())
                                                        .color(Color32::from_rgb(156, 36, 132)),
                                                );
                                                ui.label("");
                                                ui.end_row();
                                            }
                                        });
                                        ui.add_space(3.0);
                                        ui.horizontal_wrapped(|ui| {
                                            let (tag, col) = if cyl_invalid_reason.is_some() {
                                                ("超限/未校核", Color32::from_rgb(206, 42, 42))
                                            } else if cyl_ok {
                                                ("合格", Color32::from_rgb(16, 132, 58))
                                            } else {
                                                ("壁厚不足", Color32::from_rgb(206, 42, 42))
                                            };
                                            let res_lbl = ui.label(
                                                RichText::new(format!(
                                                    "GB/T 150.2({}): [σ]ᵗ={allow_s:.1}, φ={eff_phi:.2} → δ={:.2}/推荐δn={:.0}mm [{tag}]",
                                                    mat_q.grade,
                                                    cyl_calc.calculated_thickness_mm,
                                                    cyl_calc.recommended_nominal_mm,
                                                ))
                                                .size(10.4)
                                                .color(col),
                                            );
                                            if let Some(reason) = &cyl_invalid_reason {
                                                res_lbl.on_hover_text(reason);
                                            }
                                            if cyl_invalid_reason.is_none()
                                                && !cyl_ok
                                                && ui.small_button("套用推荐 δn").clicked()
                                            {
                                                *thickness_mm = cyl_calc.recommended_nominal_mm;
                                            }
                                        });
                                        if let Some(reason) = &cyl_invalid_reason {
                                            ui.label(
                                                RichText::new(format!("⚠ {reason}"))
                                                    .size(10.2)
                                                    .color(Color32::from_rgb(206, 42, 42)),
                                            );
                                        }
                                    },
                                );
                            });
                        });
                    } else {
                        render_design_condition_tab(
                            ui,
                            "cyl",
                            material,
                            shell_mat.as_deref(),
                            *di_mm,
                            *thickness_mm,
                            false,
                            clad,
                            design_cond,
                        );
                    }
                },
                |ui| dialog_footer_buttons_ui(ui, is_edit, false, "确定"),
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
            ) {
                let kind = MainComponentKind::Cylinder {
                    inner_diameter_mm: *di_mm,
                    thickness_mm: *thickness_mm,
                    length_mm: *length_mm,
                };
                submit_cmd = Some(if let Some(id) = *edit_id {
                    queue_diameter_cascade(app, id, &kind, &mut extra_cmds);
                    EngineCommand::UpdateMainComponent {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                    }
                } else if let Some((ap_idx, ins_idx)) = *insert_before {
                    EngineCommand::InsertMainComponent {
                        assembly_index: ap_idx,
                        insert_index: ins_idx,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                        visual: PartVisual::rgba(82, 182, 224, 210),
                    }
                } else {
                    EngineCommand::AppendMainComponent {
                        assembly_index: active_ap_idx,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                        visual: PartVisual::rgba(82, 182, 224, 210),
                    }
                });
                extra_cmds.push(EngineCommand::SetNodeCladAndDesignCond {
                    node_id: edit_id.unwrap_or(0),
                    clad: clad.clone(),
                    design_cond: design_cond.clone(),
                });
                let mut cyl_meta = edit_id
                    .and_then(|id| app.engine.current().map(|t| t.doc.get_main_extra_meta(id)))
                    .unwrap_or_default();
                cyl_meta.shell_kind = shell_kind.clone();
                // P1①：削边参数 0 = 未削边，落库为 None 不占侧表
                cyl_meta.cyl_trim_start_len_mm = (*trim_l1_mm > 0.0).then_some(*trim_l1_mm);
                cyl_meta.cyl_trim_start_thk_mm = (*trim_d1_mm > 0.0).then_some(*trim_d1_mm);
                cyl_meta.cyl_trim_end_len_mm = (*trim_l2_mm > 0.0).then_some(*trim_l2_mm);
                cyl_meta.cyl_trim_end_thk_mm = (*trim_d2_mm > 0.0).then_some(*trim_d2_mm);
                extra_cmds.push(EngineCommand::SetMainPartExtraMeta {
                    node_id: edit_id.unwrap_or(0),
                    meta: cyl_meta,
                });
                if act == DialogAction::ConfirmClose {
                    close_clicked = true;
                }
            }
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let cyl_preview_kind = MainComponentKind::Cylinder {
                inner_diameter_mm: *di_mm,
                thickness_mm: *thickness_mm,
                length_mm: *length_mm,
            };
            let cyl_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                di_mm.to_bits().hash(h);
                thickness_mm.to_bits().hash(h);
                length_mm.to_bits().hash(h);
                insert_before.hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "cylinder_param",
                cyl_hash,
                *edit_id,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: cyl_preview_kind.clone(),
                },
                || {
                    if let Some((ap_idx, ins_idx)) = *insert_before {
                        EngineCommand::InsertMainComponent {
                            assembly_index: ap_idx,
                            insert_index: ins_idx,
                            name: name.clone(),
                            material: material.clone(),
                            kind: cyl_preview_kind.clone(),
                            visual: PartVisual::rgba(82, 182, 224, 210),
                        }
                    } else {
                        EngineCommand::AppendMainComponent {
                            assembly_index: active_ap_idx,
                            name: name.clone(),
                            material: material.clone(),
                            kind: cyl_preview_kind.clone(),
                            visual: PartVisual::rgba(82, 182, 224, 210),
                        }
                    }
                },
            );
            if !keep_open || close_clicked {
                ctx.data_mut(|d| d.remove_temp::<usize>(cyl_tab_id));
                let sheet_id = egui::Id::NULL.with(("pv_dlg_sheet_cylinder", edit_id.unwrap_or(0)));
                clear_dialog_sheet_preview(ctx, sheet_id);
            } else {
                ctx.data_mut(|d| d.insert_temp(cyl_tab_id, cyl_tab));
            }
        }
        _ => {
            return main_parts_flange_cone::try_show_cone_or_flange_dialog(dlg, app, ctx, state);
        }
    }

    state.keep_open = keep_open;
    state.close_clicked = close_clicked;
    if submit_cmd.is_some() {
        state.submit_cmd = submit_cmd;
    }
    state.extra_cmds.extend(extra_cmds);
    if apply_bg.is_some() {
        state.apply_bg = apply_bg;
    }
    handled
}
