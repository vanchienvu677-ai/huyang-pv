#![allow(deprecated)]

//! 主构件三段式参数对话框（封头、筒体、锥壳、设备法兰、球冠/碟形封头、膨胀节、裙座、垫片、管板、平盖）

use super::*;
use crate::dialog_helpers::render_material_mech_card;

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
fn queue_diameter_cascade(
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
    let eff_t = (nominal_thk_mm - dc.mill_tolerance_mm - dc.inner_corr_mm - dc.outer_corr_mm).max(0.0);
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
                            .add(egui::TextEdit::singleline(&mut dc.material_standard).desired_width(115.0))
                            .changed()
                        {
                            dc.override_enabled = true;
                        }
                        ui.end_row();

                        ui.label("材料名称:");
                        material_picker_ui(ui, &format!("{id_prefix}_dc_mat"), material, shell_mat, 95.0);
                        ui.label("供货状态:");
                        if ui
                            .add(egui::TextEdit::singleline(&mut dc.supply_state).desired_width(115.0))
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
                        ui.add(egui::DragValue::new(&mut clad.clad_thickness_mm).range(1.0..=20.0).speed(0.5));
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
                            ui.add(egui::TextEdit::singleline(&mut clad.clad_standard).desired_width(115.0));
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
                            ui.add(egui::TextEdit::singleline(&mut clad.clad_supply_state).desired_width(115.0));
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
                        if ui.add(egui::DragValue::new(&mut dc.liquid_head_mpa).range(0.0..=2.0).speed(0.01)).changed() {
                            dc.override_enabled = true;
                        }
                        ui.label("负偏差 C1(mm):");
                        if ui.add(egui::DragValue::new(&mut dc.mill_tolerance_mm).range(0.0..=3.0).speed(0.1)).changed() {
                            dc.override_enabled = true;
                        }
                        ui.end_row();

                        ui.label("纵缝焊缝系数:");
                        if ui.add(egui::DragValue::new(&mut dc.long_weld_phi).range(0.6..=1.0).speed(0.05)).changed() {
                            dc.override_enabled = true;
                        }
                        ui.label("环缝焊缝系数:");
                        if ui.add(egui::DragValue::new(&mut dc.circ_weld_phi).range(0.6..=1.0).speed(0.05)).changed() {
                            dc.override_enabled = true;
                        }
                        ui.end_row();

                        ui.label("设计内压 MPa:");
                        if ui.add(egui::DragValue::new(&mut dc.design_internal_p_mpa).range(0.0..=50.0).speed(0.1)).changed() {
                            dc.override_enabled = true;
                        }
                        ui.label("设计外压 MPa:");
                        if ui.add(egui::DragValue::new(&mut dc.design_external_p_mpa).range(0.0..=5.0).speed(0.05)).changed() {
                            dc.override_enabled = true;
                        }
                        ui.end_row();

                        ui.label("内压设计温度 ℃:");
                        if ui.add(egui::DragValue::new(&mut dc.design_internal_t_c).range(-196.0..=650.0).speed(5.0)).changed() {
                            dc.override_enabled = true;
                        }
                        ui.label("外压设计温度 ℃:");
                        if ui.add(egui::DragValue::new(&mut dc.design_external_t_c).range(-196.0..=650.0).speed(5.0)).changed() {
                            dc.override_enabled = true;
                        }
                        ui.end_row();

                        ui.label("内部腐蚀裕量 mm:");
                        if ui.add(egui::DragValue::new(&mut dc.inner_corr_mm).range(0.0..=12.0).speed(0.5)).changed() {
                            dc.override_enabled = true;
                        }
                        ui.label("外部腐蚀裕量 mm:");
                        if ui.add(egui::DragValue::new(&mut dc.outer_corr_mm).range(0.0..=6.0).speed(0.5)).changed() {
                            dc.override_enabled = true;
                        }
                        ui.end_row();
                    });
            });

            ui.add_space(4.0);
            // 4. 三温力学性能计算结果表
            gh_group_box(ui, "计算结果（常温 / 内压设计温度 / 外压设计温度）", |ui| {
                Grid::new(format!("{id_prefix}_dc_res_tbl"))
                    .striped(true)
                    .num_columns(4)
                    .spacing([14.0, 3.0])
                    .show(ui, |ui| {
                        ui.label(RichText::new("力学性能指标").strong());
                        ui.label(RichText::new("常温下的 (20℃)").strong());
                        ui.label(RichText::new(format!("内压温度 ({:.0}℃)", dc.design_internal_t_c)).strong().color(theme::ACCENT_DARK));
                        ui.label(RichText::new(format!("外压温度 ({:.0}℃)", dc.design_external_t_c)).strong());
                        ui.end_row();

                        ui.label("许用应力 [σ] (MPa)");
                        ui.label(format!("{:.1}", q_room.sigma_20_mpa));
                        ui.label(RichText::new(format!("{:.1}", q_int.sigma_t_mpa)).strong().color(theme::ACCENT_DARK));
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
            });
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
        .corner_radius(CornerRadius::same(4))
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
            clad,
            design_cond,
        } => {
            let eh_tab_id = egui::Id::new("pv_eh_gh_tab");
            let mut eh_tab = ctx.data_mut(|d| d.get_temp::<usize>(eh_tab_id)).unwrap_or(0);
            let eh_form_id = egui::Id::new("pv_eh_form_method");
            let mut form_method = ctx.data_mut(|d| d.get_temp::<u8>(eh_form_id)).unwrap_or(0);
            egui::Window::new("椭圆封头 — GB/T 25198-2023（高惠双页签：几何信息与复层 / 设计条件）")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 675.0, 525.0))
                .show(ctx, |ui| {
                    gh_tab_bar(ui, &mut eh_tab, &["几何信息", "设计条件"]);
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
                    let eff_p = if design_cond.override_enabled { design_cond.design_internal_p_mpa } else { design_p };
                    let eff_t = if design_cond.override_enabled { design_cond.design_internal_t_c } else { design_t };
                    let eff_c = if design_cond.override_enabled { design_cond.inner_corr_mm } else { corr_a };
                    let eff_phi = if design_cond.override_enabled { design_cond.long_weld_phi } else { weld_phi };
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
                    let head_ok = head_invalid_reason.is_none()
                        && min_formed >= head_calc.design_thickness_mm;

                    if eh_tab == 0 {
                        ui.horizontal(|ui| {
                            // 左段：基本几何 + 封头成形 + 复合板/堆焊
                            ui.vertical(|ui| {
                                ui.set_width(355.0);
                                gh_group_box(ui, "封头基本几何参数", |ui| {
                                    Grid::new("eh_form").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                                        ui.label("元件名称:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::TextEdit::singleline(name).desired_width(120.0));
                                            ui.checkbox(flipped, "左/下封头");
                                        });
                                        ui.end_row();
                                        ui.label("基层材料:");
                                        material_picker_ui(ui, "eh_mat", material, shell_mat.as_deref(), 120.0);
                                        ui.end_row();
                                        ui.label("");
                                        render_material_mech_card(ui, material, *thickness_mm, eff_t);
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
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(straight_flange_mm).range(15.0..=100.0).suffix("mm"));
                                            ui.label("δn:");
                                            ui.add(egui::DragValue::new(thickness_mm).range(3.0..=150.0).speed(0.5).suffix("mm"));
                                        });
                                        ui.end_row();
                                    });
                                });
                                ui.add_space(4.0);
                                gh_group_box(ui, "封头成形（GB/T 25198）", |ui| {
                                    Grid::new("eh_forming_inline").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                                        ui.label("成形方法:");
                                        ui.horizontal(|ui| {
                                            if ui.radio_value(&mut form_method, 0, "冷冲压").clicked() {
                                                *thinning_pct = 15.0;
                                            }
                                            if ui.radio_value(&mut form_method, 1, "热冲压").clicked() {
                                                *thinning_pct = 10.0;
                                            }
                                            if ui.radio_value(&mut form_method, 2, "旋压").clicked() {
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
                                                *thinning_pct = match form_method {
                                                    1 => 10.0,
                                                    2 => 12.0,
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

                            // 右段：高惠标志性蓝色矢量工程尺寸图（含粉色内复层）
                            ui.vertical(|ui| {
                                ui.label(RichText::new("图示 (2:1 标准椭圆封头 EHA)").size(11.5).color(theme::TEXT_SECONDARY));
                                let (rect, _) = ui.allocate_exact_size(Vec2::new(295.0, 240.0), egui::Sense::hover());
                                diagrams::draw_elliptical_head_diagram_clad(
                                    ui.painter(),
                                    rect,
                                    *di_mm,
                                    *thickness_mm,
                                    *straight_flange_mm,
                                    if clad.is_active() { clad.clad_thickness_mm } else { 0.0 },
                                );
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(format!(
                                        "规格: {}",
                                        clad.head_spec_description(*di_mm, *thickness_mm, min_formed, *straight_flange_mm)
                                    ))
                                    .size(10.8)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                                );
                            });
                        });

                        ui.add_space(6.0);
                        // 底段：实时规范查询结果栏（含封头质量 + 复(覆)层质量）
                        let std_head = StandardsCatalog::find_head_eha(di_mm.round() as u32);
                        Frame::new()
                            .fill(theme::SURFACE_TOP)
                            .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new("查询结果（GB/T 25198-2023 + GB/T 150.3 内压初算）").size(11.0).strong());
                                    if let Some(rec) = std_head {
                                        if ui.small_button(format!("套用标准直边 h={:.0}mm", rec.straight_flange_h)).clicked() {
                                            *straight_flange_mm = rec.straight_flange_h;
                                        }
                                    }
                                });
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(format!("容积: {vol_m3:.4} m³"));
                                    ui.separator();
                                    ui.label(format!("封头质量: {total_mass_kg:.1} kg"));
                                    if clad.is_active() {
                                        ui.separator();
                                        ui.label(
                                            RichText::new(format!("复(覆)层质量: {clad_mass_kg:.2} kg"))
                                                .strong()
                                                .color(Color32::from_rgb(156, 36, 132)),
                                        );
                                    }
                                    ui.separator();
                                    ui.label(format!("曲面高/总深: {dome_hi:.0}/{total_depth:.0} mm"));
                                    ui.separator();
                                    let std_d0 = std_head.map(|r| r.blank_diameter_d0).unwrap_or(blank_d);
                                    ui.label(format!("展开径: {std_d0:.0} mm"));
                                });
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
                                            "GB/T 150.2({} {}): [σ]ᵗ={allow_s:.1}MPa → 设计δd={:.1} / 推荐δn={:.0}mm [{tag}]",
                                            mat_q.grade,
                                            mat_q.thickness_range_label,
                                            head_calc.design_thickness_mm,
                                            head_calc.recommended_nominal_mm,
                                        ))
                                        .size(10.6)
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

                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::EllipticalHead {
                            inner_diameter_mm: *di_mm,
                            thickness_mm: *thickness_mm,
                            blank_thickness_mm: *blank_thickness_mm,
                            min_formed_thickness_mm: min_formed,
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
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
            ctx.data_mut(|d| {
                d.insert_temp(eh_tab_id, eh_tab);
                d.insert_temp(eh_form_id, form_method);
            });
        }
        ActiveDialog::Cylinder {
            edit_id,
            insert_before,
            name,
            material,
            di_mm,
            thickness_mm,
            length_mm,
            clad,
            design_cond,
        } => {
            let cyl_tab_id = egui::Id::new("pv_cyl_gh_tab");
            let mut cyl_tab = ctx.data_mut(|d| d.get_temp::<usize>(cyl_tab_id)).unwrap_or(0);
            let cyl_type_id = egui::Id::new("pv_cyl_gh_type");
            let mut cyl_type = ctx.data_mut(|d| d.get_temp::<u8>(cyl_type_id)).unwrap_or(0);
            let title = if insert_before.is_some() {
                "插入主构件（筒节）— 顺推后续构件"
            } else {
                "筒体 — 高惠双页签：几何信息 / 设计条件与削边校核"
            };
            egui::Window::new(title)
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 675.0, 505.0))
                .show(ctx, |ui| {
                    gh_tab_bar(ui, &mut cyl_tab, &["几何信息", "设计条件"]);
                    let vol = formulas::cylinder_solid_volume_m3(*di_mm, *thickness_mm, *length_mm);
                    let ivol = formulas::cylinder_internal_volume_m3(*di_mm, *length_mm);
                    let unfold = std::f64::consts::PI * (*di_mm + *thickness_mm);
                    let outer_area = std::f64::consts::PI * ((*di_mm + 2.0 * *thickness_mm) / 1000.0) * (*length_mm / 1000.0);
                    let inner_area = std::f64::consts::PI * (*di_mm / 1000.0) * (*length_mm / 1000.0);
                    let clad_weight = clad.clad_weight_kg(inner_area);
                    let cyl_rho = exact_gb150_material(material, *thickness_mm, design_t).density_kg_m3;
                    let weight = vol * cyl_rho + clad_weight;
                    let eff_p = if design_cond.override_enabled { design_cond.design_internal_p_mpa } else { design_p };
                    let eff_t = if design_cond.override_enabled { design_cond.design_internal_t_c } else { design_t };
                    let eff_c = if design_cond.override_enabled { design_cond.inner_corr_mm } else { corr_a };
                    let eff_phi = if design_cond.override_enabled { design_cond.long_weld_phi } else { weld_phi };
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
                    let cyl_ok = cyl_invalid_reason.is_none()
                        && *thickness_mm >= cyl_calc.design_thickness_mm;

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
                                ui.set_width(355.0);
                                gh_group_box(ui, "筒体参数", |ui| {
                                    Grid::new("cyl_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                        ui.label("筒体类型:");
                                        ui.horizontal(|ui| {
                                            ui.radio_value(&mut cyl_type, 0, "卷制筒体");
                                            ui.radio_value(&mut cyl_type, 1, "无缝钢管");
                                            ui.radio_value(&mut cyl_type, 2, "锻焊筒体");
                                        });
                                        ui.end_row();
                                        ui.label("元件名:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("基层材料:");
                                        material_picker_ui(ui, "cyl_mat", material, shell_mat.as_deref(), 125.0);
                                        ui.end_row();
                                        ui.label("");
                                        render_material_mech_card(ui, material, *thickness_mm, eff_t);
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
                                    for (end_lbl, adj_opt) in [("始端对接", &adj_thicknesses.0), ("末端对接", &adj_thicknesses.1)] {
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
                                                    }
                                                }
                                            });
                                        } else {
                                            ui.label(RichText::new(format!("{end_lbl}：无相邻承压壳体")).size(10.2).color(theme::TEXT_MUTED));
                                        }
                                    }
                                });
                            });
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(290.0, 210.0), egui::Sense::hover());
                            diagrams::draw_cylinder_diagram(ui.painter(), rect, *di_mm, *thickness_mm, *length_mm);
                        });

                        ui.add_space(6.0);
                        Frame::new()
                            .fill(theme::SURFACE_TOP)
                            .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                            .corner_radius(CornerRadius::same(4))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(format!("理论单重: {weight:.1} kg"));
                                    if clad.is_active() {
                                        ui.separator();
                                        ui.label(
                                            RichText::new(format!("复(覆)层质量: {clad_weight:.2} kg"))
                                                .strong()
                                                .color(Color32::from_rgb(156, 36, 132)),
                                        );
                                    }
                                    ui.separator();
                                    ui.label(format!("内容积: {ivol:.4} m³"));
                                    ui.separator();
                                    ui.label(format!("展开长: {unfold:.1} mm"));
                                    ui.separator();
                                    ui.label(format!("外/内面积: {outer_area:.2}/{inner_area:.2} m²"));
                                });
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
                                            "GB/T 150.2({} {}): [σ]ᵗ={allow_s:.1}MPa, φ={eff_phi:.2} → 计算δ={:.2} / 设计δd={:.2} / 推荐δn={:.0}mm [{tag}]",
                                            mat_q.grade,
                                            mat_q.thickness_range_label,
                                            cyl_calc.calculated_thickness_mm,
                                            cyl_calc.design_thickness_mm,
                                            cyl_calc.recommended_nominal_mm,
                                        ))
                                        .size(10.6)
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

                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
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
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
            ctx.data_mut(|d| {
                d.insert_temp(cyl_tab_id, cyl_tab);
                d.insert_temp(cyl_type_id, cyl_type);
            });
        }
        ActiveDialog::Cone {
            edit_id,
            name,
            material,
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            #[allow(deprecated)]
            let cone_ui_id = egui::Id::new("pv_cone_gh_ui");
            let mut cone_tab = ctx.data_mut(|d| d.get_temp::<usize>(cone_ui_id)).unwrap_or(0);
            #[allow(deprecated)]
            let cone_kind_id = egui::Id::new("pv_cone_kind_ui");
            let mut cone_kind = ctx.data_mut(|d| d.get_temp::<u8>(cone_kind_id)).unwrap_or(0);
            #[allow(deprecated)]
            let cone_mode_id = egui::Id::new("pv_cone_calc_mode_ui");
            // 0 = 已知总长 H 求半顶角 α；1 = 已知半顶角 α 求总长 H
            let mut cone_calc_mode = ctx.data_mut(|d| d.get_temp::<u8>(cone_mode_id)).unwrap_or(0);
            #[allow(deprecated)]
            let cone_alpha_id = egui::Id::new("pv_cone_locked_alpha_ui");
            let mut locked_alpha_deg = ctx
                .data_mut(|d| d.get_temp::<f64>(cone_alpha_id))
                .unwrap_or_else(|| {
                    (0.5 * (*d1_mm - *d2_mm).abs())
                        .atan2((*length_mm).max(1.0))
                        .to_degrees()
                        .clamp(5.0, 60.0)
                });
            egui::Window::new("锥壳变径段 — GB/T 150.3-2024（高惠双页签与总长/角度双向互算）")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 645.0, 455.0))
                .show(ctx, |ui| {
                    gh_tab_bar(ui, &mut cone_tab, &["几何信息", "折边与材料规范"]);
                    let dr_now = 0.5 * (*d1_mm - *d2_mm).abs();
                    if cone_calc_mode == 1 && dr_now > 1.0 {
                        let tan_a = locked_alpha_deg.clamp(5.0, 60.0).to_radians().tan();
                        if tan_a > 1e-6 {
                            *length_mm = (dr_now / tan_a).clamp(100.0, 6000.0);
                        }
                    }
                    let (sv, iv, oa, _) = formulas::cone_props(*d1_mm, *d2_mm, *thickness_mm, *length_mm);
                    let mut half_apex_deg = if cone_calc_mode == 1 && dr_now > 1.0 {
                        locked_alpha_deg.clamp(5.0, 60.0)
                    } else {
                        dr_now.atan2((*length_mm).max(1.0)).to_degrees()
                    };
                    let mat_q = exact_gb150_material(material, *thickness_mm, design_t);
                    let cone_d_max = d1_mm.max(*d2_mm);
                    let cos_a = half_apex_deg.to_radians().cos().max(0.25);
                    let cone_calc_t = (design_p * cone_d_max)
                        / ((2.0 * mat_q.sigma_t_mpa * weld_phi - design_p).max(1.0) * cos_a);
                    let cone_design_t = cone_calc_t + corr_a + mat_q.mill_tolerance_mm;
                    let cone_ok = *thickness_mm >= cone_design_t;

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(370.0);
                            if cone_tab == 0 {
                                gh_group_box(ui, "锥壳类型与几何尺寸", |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        for (idx, lbl) in [(0_u8, "正锥"), (1, "偏心锥"), (2, "单折边"), (3, "双折边")] {
                                            ui.radio_value(&mut cone_kind, idx, lbl);
                                        }
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label(RichText::new("互算模式:").size(10.8).color(theme::TEXT_SECONDARY));
                                        if ui.radio_value(&mut cone_calc_mode, 0, "已知总长H求α").clicked() {
                                            locked_alpha_deg = dr_now.atan2((*length_mm).max(1.0)).to_degrees().clamp(5.0, 60.0);
                                        }
                                        if ui.radio_value(&mut cone_calc_mode, 1, "已知半顶角α求H").clicked() {
                                            locked_alpha_deg = half_apex_deg.clamp(5.0, 60.0);
                                        }
                                    });
                                    ui.add_space(3.0);
                                    Grid::new("cone_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("起点 / 终点内径:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(d1_mm).range(150.0..=10000.0).speed(10.0).suffix("mm"));
                                            ui.label("→");
                                            ui.add(egui::DragValue::new(d2_mm).range(150.0..=10000.0).speed(10.0).suffix("mm"));
                                            if ui.small_button("⇄ 反向").on_hover_text("对调锥壳起点与终点内径 (d1↔d2)").clicked() {
                                                std::mem::swap(d1_mm, d2_mm);
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("壁厚 δn(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(thickness_mm).range(3.0..=150.0).speed(0.5));
                                            if !cone_ok && ui.small_button(format!("补齐至 {:.0}", cone_design_t.ceil())).clicked() {
                                                *thickness_mm = cone_design_t.ceil();
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("轴向总长 H(mm):");
                                        ui.horizontal(|ui| {
                                            if ui.add_enabled(
                                                cone_calc_mode == 0,
                                                egui::DragValue::new(length_mm).range(100.0..=6000.0).speed(10.0),
                                            ).changed() {
                                                locked_alpha_deg = (0.5 * (*d1_mm - *d2_mm).abs())
                                                    .atan2((*length_mm).max(1.0))
                                                    .to_degrees()
                                                    .clamp(5.0, 60.0);
                                            }
                                            if cone_calc_mode == 1 {
                                                ui.label(RichText::new("(由α自动联动)").size(10.2).color(theme::ACCENT_DARK));
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("半顶角 α(°):");
                                        ui.horizontal(|ui| {
                                            if ui.add(egui::DragValue::new(&mut half_apex_deg).range(5.0..=60.0).speed(0.5).suffix("°")).changed() {
                                                cone_calc_mode = 1;
                                                locked_alpha_deg = half_apex_deg.clamp(5.0, 60.0);
                                                let dr = 0.5 * (*d1_mm - *d2_mm).abs();
                                                if dr > 1.0 {
                                                    *length_mm = (dr / locked_alpha_deg.to_radians().tan()).clamp(100.0, 6000.0);
                                                }
                                            }
                                            for deg in [15.0_f64, 30.0, 45.0] {
                                                let active = (half_apex_deg - deg).abs() < 0.6;
                                                if ui.selectable_label(active, format!("{deg:.0}°")).clicked() {
                                                    cone_calc_mode = 1;
                                                    locked_alpha_deg = deg;
                                                    let dr = 0.5 * (*d1_mm - *d2_mm).abs();
                                                    if dr > 1.0 {
                                                        *length_mm = (dr / deg.to_radians().tan()).clamp(100.0, 6000.0);
                                                    }
                                                }
                                            }
                                        });
                                        ui.end_row();
                                    });
                                });
                            } else {
                                gh_group_box(ui, "材料信息与折边过渡推荐（GB/T 150.3）", |ui| {
                                    Grid::new("cone_mat_tab").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                        ui.label("材料牌号:");
                                        material_picker_ui(ui, "cone_mat", material, shell_mat.as_deref(), 135.0);
                                        ui.end_row();
                                        ui.label("力学性能联动:");
                                        render_material_mech_card(ui, material, *thickness_mm, design_t);
                                        ui.end_row();
                                        ui.label("推荐大端折边 R1:");
                                        ui.label(format!("{:.0} mm (≥0.1D 且 ≥3δn)", (cone_d_max * 0.1).max(3.0 * *thickness_mm)));
                                        ui.end_row();
                                        ui.label("推荐直边高 h1/h2:");
                                        ui.label("40 mm (GB/T 25198 常规)");
                                        ui.end_row();
                                    });
                                });
                            }
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(240.0, 195.0), egui::Sense::hover());
                        diagrams::draw_cone_diagram(
                            ui.painter(),
                            rect,
                            *d1_mm,
                            *d2_mm,
                            *thickness_mm,
                            *length_mm,
                        );
                    });
                    ui.add_space(4.0);
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            let cone_rho = exact_gb150_material(material, *thickness_mm, design_t).density_kg_m3;
                            let cone_cg_z = if *d1_mm + *d2_mm > 1e-6 {
                                *length_mm * (*d1_mm + 2.0 * *d2_mm) / (3.0 * (*d1_mm + *d2_mm))
                            } else {
                                *length_mm * 0.5
                            };
                            ui.label(format!(
                                "查询结果：净重 {:.1} kg | 内容积 {:.3} m³ | 外面积 {:.2} m² | 质心距起始焊缝 {:.1} mm | α={half_apex_deg:.1}°",
                                sv * cone_rho, iv, oa, cone_cg_z
                            ));
                            let status_color = if cone_ok { theme::WORKSHOP_GREEN } else { Color32::from_rgb(198, 46, 46) };
                            let status_txt = if cone_ok { "✓ 满足" } else { "⚠ 偏薄" };
                            ui.label(
                                RichText::new(format!(
                                    "GB/T 150.3 ({} [σ]t={:.0}MPa, P={design_p:.2}MPa): 计厚 {cone_calc_t:.2}mm | 最小设计厚 {cone_design_t:.2}mm — {status_txt}",
                                    mat_q.grade, mat_q.sigma_t_mpa
                                ))
                                .size(10.5)
                                .color(status_color),
                            );
                            if half_apex_deg > 30.0 {
                                ui.label(
                                    RichText::new("⚠ 半顶角 α > 30°（GB/T 150.3 建议大端加折边过渡段或加强段）")
                                        .size(10.5)
                                        .color(Color32::from_rgb(186, 102, 16)),
                                );
                            }
                        });
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::Cone {
                            d1_mm: *d1_mm,
                            d2_mm: *d2_mm,
                            thickness_mm: *thickness_mm,
                            length_mm: *length_mm,
                        };
                        submit_cmd = Some(if let Some(id) = *edit_id {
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
                                visual: PartVisual::rgba(198, 92, 205, 175),
                            }
                        });
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
            ctx.data_mut(|d| {
                d.insert_temp(cone_ui_id, cone_tab);
                d.insert_temp(cone_kind_id, cone_kind);
                d.insert_temp(cone_mode_id, cone_calc_mode);
                d.insert_temp(cone_alpha_id, locked_alpha_deg);
            });
        }
        ActiveDialog::EquipmentFlange {
            edit_id,
            name,
            material,
            flange_type,
            di_mm,
            do_mm,
            height_mm,
            bolt_count,
            facing,
            pn_mpa,
            flipped,
            paired_with_gasket,
            gasket_thickness_mm,
            bolt_dia_mm,
        } => {
            let lining_extra = app
                .engine
                .current()
                .map(|t| {
                    if t.doc.lining.extend_bolts && t.doc.lining.thickness_mm > 0.0 {
                        t.doc.lining.thickness_mm * 2.0
                    } else {
                        0.0
                    }
                })
                .unwrap_or(0.0);
            egui::Window::new("设备法兰与配对螺柱算长 — NB/T 47021~47023-2012 《压力容器法兰》")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 650.0, 495.0))
                .show(ctx, |ui| {
                    let mut std_key_changed = false;

                    ui.horizontal(|ui| {
                        Grid::new("flg_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "flg_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("朝向与性能:");
                            ui.vertical(|ui| {
                                ui.checkbox(flipped, "反向翻转（法兰盘朝向终止端）");
                                render_material_mech_card(ui, material, (*height_mm * 0.4).max(20.0), design_t);
                            });
                            ui.end_row();
                            ui.label("法兰标准型式:");
                            egui::ComboBox::from_id_salt("eq_flange_type_cb")
                                .selected_text(vessel_flange_type_label(*flange_type))
                                .width(225.0)
                                .show_ui(ui, |ui| {
                                    for ft in [
                                        VesselFlangeType::LongWeldNeck,
                                        VesselFlangeType::TypeBFlatWeld,
                                        VesselFlangeType::TypeAFlatWeld,
                                    ] {
                                        if ui
                                            .selectable_value(flange_type, ft, vessel_flange_type_label(ft))
                                            .changed()
                                        {
                                            std_key_changed = true;
                                        }
                                    }
                                });
                            ui.end_row();
                            ui.label("压力 PN (MPa):");
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add(egui::DragValue::new(pn_mpa).range(0.25..=10.0).speed(0.1))
                                    .changed()
                                {
                                    std_key_changed = true;
                                }
                                for p in [0.25, 0.6, 1.0, 1.6, 2.5, 4.0, 6.4] {
                                    let active = (*pn_mpa - p).abs() < 0.02;
                                    if ui.selectable_label(active, format!("{p}")).clicked() {
                                        *pn_mpa = p;
                                        std_key_changed = true;
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label("公称内径 Di:");
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add(egui::DragValue::new(di_mm).range(200.0..=6000.0).speed(10.0))
                                    .changed()
                                {
                                    std_key_changed = true;
                                }
                                let prev_di = app.suggested_diameter_mm();
                                if ui
                                    .small_button(format!("匹配前件({prev_di:.0})"))
                                    .on_hover_text("自动匹配前一部件公称直径并联动查询 NB/T 47021~47023 法兰标准尺寸")
                                    .clicked()
                                {
                                    *di_mm = prev_di;
                                    std_key_changed = true;
                                }
                                for d in [400.0, 600.0, 800.0, 1000.0, 1200.0, 1400.0, 1600.0, 2000.0] {
                                    let active = (*di_mm - d).abs() < 1.0;
                                    if ui.selectable_label(active, format!("{d:.0}")).clicked() {
                                        *di_mm = d;
                                        std_key_changed = true;
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label("外径 Do / 总高 H:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(do_mm).range(260.0..=6600.0).speed(10.0));
                                ui.label("H:");
                                ui.add(egui::DragValue::new(height_mm).range(40.0..=500.0));
                            });
                            ui.end_row();
                            ui.label("螺栓数 / 螺柱M:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(bolt_count).range(8..=96));
                                ui.label("M");
                                ui.add(egui::DragValue::new(bolt_dia_mm).range(12.0..=64.0).speed(1.0));
                            });
                            ui.end_row();
                            ui.label("密封面 / 垫片厚:");
                            ui.horizontal(|ui| {
                                egui::ComboBox::from_id_salt("eq_flange_facing_cb")
                                    .selected_text(flange_facing_label(facing))
                                    .width(110.0)
                                    .show_ui(ui, |ui| {
                                        for (code, lbl) in [
                                            ("RF", "RF 突面"),
                                            ("FM", "FM 凹面"),
                                            ("M", "M 凸面"),
                                            ("TG", "TG 榫槽面"),
                                            ("RJ", "RJ 环连接面"),
                                        ] {
                                            if ui.selectable_label(facing == code, lbl).clicked() {
                                                *facing = code.to_string();
                                            }
                                        }
                                    });
                                ui.label("垫片:");
                                ui.add(egui::DragValue::new(gasket_thickness_mm).range(1.5..=20.0).speed(0.5));
                            });
                            ui.end_row();
                            if edit_id.is_none() {
                                ui.label("配对法兰组合:");
                                ui.checkbox(paired_with_gasket, "一键生成「法兰+垫片+配对法兰」");
                                ui.end_row();
                            }
                            ui.label("安装朝向:");
                            ui.checkbox(flipped, "反向翻转 (翻转安装朝向)");
                            ui.end_row();
                        });

                        let pn_bar_preview = (*pn_mpa * 10.0).round() as u32;
                        let dn_u32_preview = di_mm.round() as u32;
                        let std_vf_preview = StandardsCatalog::find_vessel_flange(
                            *flange_type,
                            pn_bar_preview,
                            dn_u32_preview,
                        );
                        if std_key_changed
                            && let Some(vf) = std_vf_preview
                        {
                            *do_mm = vf.flange_od;
                            *height_mm = vf.total_height_h;
                            *bolt_count = vf.bolt_count;
                            *bolt_dia_mm = vessel_flange_bolt_dia_from_hole(vf.bolt_hole_dia);
                        }
                        let ring_t_preview = std_vf_preview
                            .map(|vf| vf.thickness_c)
                            .unwrap_or((*height_mm * 0.45).max(24.0));
                        let stud_preview = StandardsCatalog::calc_nbt47027_stud(
                            *bolt_dia_mm,
                            ring_t_preview,
                            *gasket_thickness_mm,
                            lining_extra,
                        );
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(210.0, 210.0), egui::Sense::hover());
                        diagrams::draw_flange_diagram(
                            ui.painter(),
                            rect,
                            *di_mm,
                            *do_mm,
                            *height_mm,
                            *bolt_count,
                            *bolt_dia_mm,
                            stud_preview.standard_length_mm,
                        );
                    });

                    let pn_bar = (*pn_mpa * 10.0).round() as u32;
                    let dn_u32 = di_mm.round() as u32;
                    let exact_vf = StandardsCatalog::find_vessel_flange(*flange_type, pn_bar, dn_u32);
                    let fallback_vf = if exact_vf.is_none() {
                        [
                            VesselFlangeType::LongWeldNeck,
                            VesselFlangeType::TypeBFlatWeld,
                            VesselFlangeType::TypeAFlatWeld,
                        ]
                        .into_iter()
                        .find_map(|ft| StandardsCatalog::find_vessel_flange(ft, pn_bar, dn_u32))
                    } else {
                        None
                    };
                    let ring_t = exact_vf
                        .or(fallback_vf)
                        .map(|vf| vf.thickness_c)
                        .unwrap_or((*height_mm * 0.45).max(24.0));
                    let stud = StandardsCatalog::calc_nbt47027_stud(
                        *bolt_dia_mm,
                        ring_t,
                        *gasket_thickness_mm,
                        lining_extra,
                    );
                    let grip_mm = stud.grip_length_mm;
                    let std_bolt_len = stud.standard_length_mm;
                    let one_side_protrusion = stud.one_side_protrusion_mm;

                    if let Some(vf) = exact_vf {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "✓ 匹配 {} ({}): D={:.0} K={:.0} {}-Φ{:.0} C={:.0} H={:.0} 密封面d={:.0}×{:.0} | 理论单重≈{:.1}kg",
                                    vf.full_standard(),
                                    vf.pn_label(),
                                    vf.flange_od,
                                    vf.bolt_circle,
                                    vf.bolt_count,
                                    vf.bolt_hole_dia,
                                    vf.thickness_c,
                                    vf.total_height_h,
                                    vf.rf_dia_d,
                                    vf.rf_height_f1,
                                    vf.estimated_mass_kg(),
                                ))
                                .size(11.0)
                                .color(theme::ACCENT_DARK),
                            );
                            if ui.small_button("按国标同步尺寸").clicked() {
                                *do_mm = vf.flange_od;
                                *height_mm = vf.total_height_h;
                                *bolt_count = vf.bolt_count;
                                *bolt_dia_mm = vessel_flange_bolt_dia_from_hole(vf.bolt_hole_dia);
                            }
                        });
                    } else if let Some(vf) = fallback_vf {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "当前所选型式无 DN{dn_u32}/PN{:.2} 规格；标准库可匹配 {}",
                                    *pn_mpa,
                                    vf.full_standard()
                                ))
                                .size(11.0)
                                .color(Color32::from_rgb(180, 105, 20)),
                            );
                            if ui.small_button("切换并同步该国标").clicked() {
                                *flange_type = vf.flange_type;
                                *do_mm = vf.flange_od;
                                *height_mm = vf.total_height_h;
                                *bolt_count = vf.bolt_count;
                                *bolt_dia_mm = vessel_flange_bolt_dia_from_hole(vf.bolt_hole_dia);
                            }
                        });
                    } else {
                        ui.label(
                            RichText::new(format!(
                                "NB/T 47021~47023 未收录 DN{dn_u32}/PN{:.2} MPa，当前按自定义非标法兰尺寸建模",
                                *pn_mpa
                            ))
                            .size(11.0)
                            .color(theme::TEXT_SECONDARY),
                        );
                    }
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.label(RichText::new(format!("{} — {}（自动联动内衬翻边）", stud.full_standard(), stud.designation)).size(11.0).strong());
                            ui.horizontal(|ui| {
                                ui.label(format!("夹紧总厚: {grip_mm:.1} mm"));
                                ui.separator();
                                ui.label(RichText::new(format!("标准长 L = {std_bolt_len:.0} mm")).strong().color(theme::ACCENT_DARK));
                                ui.separator();
                                ui.label(format!("一侧露头: {one_side_protrusion:.1} mm"));
                                ui.separator();
                                ui.label(format!("单套重: {:.2} kg", stud.unit_assembly_weight_kg));
                            });
                            if lining_extra > 0.0 {
                                ui.label(RichText::new(format!("已自动叠加双侧翻边内衬厚度 +{lining_extra:.1} mm")).size(10.5).color(theme::WORKSHOP_GREEN));
                                if let Some(lf) = StandardsCatalog::find_lining_flange_spec(di_mm.round().max(15.0) as u32) {
                                    ui.label(
                                        RichText::new(format!(
                                            "衬里翻边参考（DN{}）：翻边外径 Φ{:.0} / 螺柱加长 ΔL=+{:.0}mm / 推荐垫片：{}",
                                            lf.dn_mm, lf.flare_od_mm, lf.bolt_length_extra_mm, lf.recommended_gasket
                                        ))
                                        .size(10.2)
                                        .color(theme::TEXT_SECONDARY),
                                    );
                                }
                            }
                        });
                    let btn_text = if edit_id.is_none() && *paired_with_gasket {
                        "生成配对法兰+垫片组合"
                    } else {
                        "确定"
                    };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn_text);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::EquipmentFlange {
                            inner_diameter_mm: *di_mm,
                            outer_diameter_mm: *do_mm,
                            height_mm: *height_mm,
                            bolt_count: *bolt_count,
                            facing: facing.clone(),
                            pn_mpa: *pn_mpa,
                            flipped: *flipped,
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateMainComponent {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else {
                            submit_cmd = Some(EngineCommand::AppendMainComponent {
                                assembly_index: active_ap_idx,
                                name: name.clone(),
                                material: material.clone(),
                                kind: kind.clone(),
                                visual: PartVisual::rgb(132, 66, 206),
                            });
                            if *paired_with_gasket {
                                let (g_id, g_od) = if dn_u32 >= 300
                                    && let Some(vg) = StandardsCatalog::find_vessel_gasket(
                                        pv_standards::VesselGasketKind::SpiralWound,
                                        dn_u32,
                                    )
                                    && vg.outer_dia_mm < *do_mm - 10.0
                                {
                                    (vg.inner_dia_mm, vg.outer_dia_mm)
                                } else {
                                    (
                                        *di_mm,
                                        (*di_mm + (*do_mm - *di_mm) * 0.55).min(*do_mm - 20.0),
                                    )
                                };
                                extra_cmds.push(EngineCommand::AppendMainComponent {
                                    assembly_index: active_ap_idx,
                                    name: format!("{name}-垫片"),
                                    material: "金属缠绕垫".to_string(),
                                    kind: MainComponentKind::Gasket {
                                        inner_diameter_mm: g_id,
                                        outer_diameter_mm: g_od,
                                        thickness_mm: *gasket_thickness_mm,
                                    },
                                    visual: PartVisual::rgb(228, 76, 112),
                                });
                                let paired_kind = MainComponentKind::EquipmentFlange {
                                    inner_diameter_mm: *di_mm,
                                    outer_diameter_mm: *do_mm,
                                    height_mm: *height_mm,
                                    bolt_count: *bolt_count,
                                    facing: facing.clone(),
                                    pn_mpa: *pn_mpa,
                                    flipped: !*flipped,
                                };
                                extra_cmds.push(EngineCommand::AppendMainComponent {
                                    assembly_index: active_ap_idx,
                                    name: format!("{name}-配对"),
                                    material: material.clone(),
                                    kind: paired_kind,
                                    visual: PartVisual::rgb(112, 82, 214),
                                });
                            }
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::SphericalDishedHead {
            edit_id,
            name,
            material,
            head_kind,
            di_mm,
            thickness_mm,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            flipped,
            standard,
        } => {
            egui::Window::new("球形 / 碟形 / 球冠形封头 — GB/T 25198-2023 《压力容器封头》")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 640.0, 465.0))
                .show(ctx, |ui| {
                    let mut std_key_changed = false;
                    let dome_h = spherical_head_dome_height_mm(*head_kind, *di_mm, *crown_radius_mm, *knuckle_radius_mm);
                    let r_m = *di_mm / 2000.0;
                    let h_m = dome_h / 1000.0;
                    let sf_m = *straight_flange_mm / 1000.0;
                    let inner_area = std::f64::consts::PI * (r_m * r_m + h_m * h_m) + 2.0 * std::f64::consts::PI * r_m * sf_m;
                    let vol_m3 = (std::f64::consts::PI * h_m / 6.0) * (3.0 * r_m * r_m + h_m * h_m) + std::f64::consts::PI * r_m * r_m * sf_m;
                    let sdh_rho = exact_gb150_material(material, *thickness_mm, design_t).density_kg_m3;
                    let mass_kg = inner_area * (*thickness_mm / 1000.0) * sdh_rho;
                    ui.horizontal(|ui| {
                        Grid::new("sdh_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                            ui.label("封头型式:");
                            egui::ComboBox::from_id_salt("sdh_kind_combo")
                                .width(175.0)
                                .selected_text(head_kind.label())
                                .show_ui(ui, |ui| {
                                    for k in SphericalHeadKind::ALL {
                                        if ui.selectable_value(head_kind, k, k.label()).clicked() {
                                            std_key_changed = true;
                                        }
                                    }
                                });
                            ui.end_row();
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "sdh_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("内径 Di (mm):");
                            ui.horizontal_wrapped(|ui| {
                                if ui
                                    .add(egui::DragValue::new(di_mm).range(200.0..=12000.0).speed(10.0))
                                    .changed()
                                {
                                    std_key_changed = true;
                                }
                                for d in [600.0, 800.0, 1000.0, 1200.0, 1600.0, 2000.0] {
                                    let active = (*di_mm - d).abs() < 1.0;
                                    if ui.selectable_label(active, format!("{d:.0}")).clicked() {
                                        *di_mm = d;
                                        std_key_changed = true;
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label("壁厚 δn (mm):");
                            ui.add(egui::DragValue::new(thickness_mm).range(3.0..=160.0).speed(0.5));
                            ui.end_row();
                            ui.label("球面半径 Ri(mm):");
                            ui.add(egui::DragValue::new(crown_radius_mm).range(100.0..=15000.0).speed(10.0));
                            ui.end_row();
                            ui.label("转角半径 r(mm):");
                            ui.add(egui::DragValue::new(knuckle_radius_mm).range(0.0..=2000.0).speed(5.0));
                            ui.end_row();
                            ui.label("直边高度 h(mm):");
                            ui.add(egui::DragValue::new(straight_flange_mm).range(0.0..=100.0));
                            ui.end_row();
                            ui.label("朝向翻转:");
                            ui.checkbox(flipped, "作为左/下封头");
                            ui.end_row();
                        });

                        let dn_u32 = di_mm.round() as u32;
                        let std_head = match *head_kind {
                            SphericalHeadKind::Hemispherical => StandardsCatalog::find_head_hha(dn_u32),
                            SphericalHeadKind::Torispherical => StandardsCatalog::find_head_tha(dn_u32),
                            SphericalHeadKind::SphericalCap => StandardsCatalog::find_head_sdh(dn_u32),
                        };
                        if std_key_changed {
                            match *head_kind {
                                SphericalHeadKind::Hemispherical => {
                                    *crown_radius_mm = *di_mm * 0.5;
                                    *knuckle_radius_mm = 0.0;
                                    *straight_flange_mm = std_head.map(|h| h.straight_flange_h).unwrap_or(0.0);
                                }
                                SphericalHeadKind::Torispherical => {
                                    *crown_radius_mm = *di_mm * 0.9;
                                    *knuckle_radius_mm = *di_mm * 0.1;
                                    *straight_flange_mm = std_head.map(|h| h.straight_flange_h).unwrap_or(40.0);
                                }
                                SphericalHeadKind::SphericalCap => {
                                    *crown_radius_mm = *di_mm;
                                    *knuckle_radius_mm = 0.0;
                                    *straight_flange_mm = std_head.map(|h| h.straight_flange_h).unwrap_or(0.0);
                                }
                            }
                            if let Some(h) = std_head {
                                *standard = h.standard.to_string();
                            }
                        }

                        let (rect, _) = ui.allocate_exact_size(Vec2::new(230.0, 200.0), egui::Sense::hover());
                        diagrams::draw_spherical_dished_head_diagram(
                            ui.painter(),
                            rect,
                            head_kind.code(),
                            *di_mm,
                            *thickness_mm,
                            *crown_radius_mm,
                            *knuckle_radius_mm,
                            dome_h,
                            *straight_flange_mm,
                        );
                    });

                    let dn_u32 = di_mm.round() as u32;
                    let std_head = match *head_kind {
                        SphericalHeadKind::Hemispherical => StandardsCatalog::find_head_hha(dn_u32),
                        SphericalHeadKind::Torispherical => StandardsCatalog::find_head_tha(dn_u32),
                        SphericalHeadKind::SphericalCap => StandardsCatalog::find_head_sdh(dn_u32),
                    };
                    if let Some(h) = std_head {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "✓ 匹配 {} {} DN{}：曲面深 hi={:.0} 直边 h={:.0} 总深 H={:.0} 下料Φ{:.0} 国标理论重 {:.1}kg",
                                    h.standard,
                                    head_kind.code(),
                                    h.dn_mm,
                                    h.inner_depth_hi,
                                    h.straight_flange_h,
                                    h.total_depth_h,
                                    h.blank_diameter_d0,
                                    h.theoretical_weight_kg(*thickness_mm, sdh_rho),
                                ))
                                .size(10.8)
                                .color(theme::ACCENT_DARK),
                            );
                            if ui.small_button("按国标同步尺寸").clicked() {
                                *di_mm = h.inner_diameter_di;
                                *straight_flange_mm = h.straight_flange_h;
                                *standard = h.standard.to_string();
                                match *head_kind {
                                    SphericalHeadKind::Hemispherical => {
                                        *crown_radius_mm = h.inner_diameter_di * 0.5;
                                        *knuckle_radius_mm = 0.0;
                                    }
                                    SphericalHeadKind::Torispherical => {
                                        *crown_radius_mm = h.inner_diameter_di * 0.9;
                                        *knuckle_radius_mm = h.inner_diameter_di * 0.1;
                                    }
                                    SphericalHeadKind::SphericalCap => {
                                        *crown_radius_mm = h.inner_diameter_di;
                                        *knuckle_radius_mm = 0.0;
                                    }
                                }
                            }
                        });
                    }

                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(format!("曲面净高: {dome_h:.1} mm"));
                                ui.separator();
                                ui.label(format!("容积: {vol_m3:.3} m³"));
                                ui.separator();
                                ui.label(format!("内表面积: {inner_area:.3} m²"));
                                ui.separator();
                                ui.label(format!("估算单重: {mass_kg:.1} kg"));
                            });
                        });
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::SphericalDishedHead {
                            head_kind: *head_kind,
                            inner_diameter_mm: *di_mm,
                            thickness_mm: *thickness_mm,
                            crown_radius_mm: *crown_radius_mm,
                            knuckle_radius_mm: *knuckle_radius_mm,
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
                                visual: PartVisual::rgb(78, 158, 224),
                            }
                        });
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::ExpansionJoint {
            edit_id,
            name,
            material,
            di_mm,
            thickness_mm,
            length_mm,
            wave_count,
            wave_height_mm,
            wave_pitch_mm,
            ply_count,
            standard,
        } => {
            egui::Window::new("金属波纹膨胀节 — GB/T 16749-2018 《压力容器波形膨胀节》")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 605.0, 415.0))
                .show(ctx, |ui| {
                    let std_ej = StandardsCatalog::find_expansion_joint(di_mm.round() as u32);
                    let bellows_len = f64::from(*wave_count) * *wave_pitch_mm;
                    let developed_len = f64::from(*wave_count) * (std::f64::consts::PI * *wave_height_mm + *wave_pitch_mm * 0.5);
                    let est_axial_comp_mm = f64::from(*wave_count) * (*wave_height_mm * 0.12).clamp(2.5, 14.0);
                    ui.horizontal(|ui| {
                        ui.label("GB/T 16749 标准选型:");
                        let selected_lbl = std_ej
                            .map(|r| format!("DN{} ({}层×{}波, h={:.0}/q={:.0})", r.dn_mm, r.recommended_plies, r.recommended_waves, r.wave_height_mm, r.wave_pitch_mm))
                            .unwrap_or_else(|| "自定义非标规格".to_string());
                        egui::ComboBox::from_id_salt("ej_std_pick_cb")
                            .width(245.0)
                            .selected_text(selected_lbl)
                            .show_ui(ui, |ui| {
                                for rec in pv_standards::EXPANSION_JOINT_STANDARDS {
                                    let lbl = format!(
                                        "DN{} | 波高{:.0} / 波距{:.0} | {}层×{}波",
                                        rec.dn_mm, rec.wave_height_mm, rec.wave_pitch_mm, rec.recommended_plies, rec.recommended_waves
                                    );
                                    let active = (di_mm.round() as u32) == rec.dn_mm;
                                    if ui.selectable_label(active, lbl).clicked() {
                                        *di_mm = f64::from(rec.dn_mm);
                                        *wave_height_mm = rec.wave_height_mm;
                                        *wave_pitch_mm = rec.wave_pitch_mm;
                                        *ply_count = rec.recommended_plies;
                                        *wave_count = rec.recommended_waves;
                                        *length_mm = (f64::from(rec.recommended_waves) * rec.wave_pitch_mm + 240.0).max(400.0);
                                        *standard = rec.full_standard().to_string();
                                    }
                                }
                            });
                        if let Some(ej) = std_ej
                            && ui.small_button("按国标填充").clicked()
                        {
                            *wave_height_mm = ej.wave_height_mm;
                            *wave_pitch_mm = ej.wave_pitch_mm;
                            *ply_count = ej.recommended_plies;
                            *wave_count = ej.recommended_waves;
                            *length_mm = (f64::from(ej.recommended_waves) * ej.wave_pitch_mm + 240.0).max(400.0);
                            *standard = ej.full_standard().to_string();
                        }
                    });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("exp_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                            ui.label("名称 / 材料:");
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(name).desired_width(96.0));
                                material_picker_ui(ui, "exp_mat", material, shell_mat.as_deref(), 82.0);
                            });
                            ui.end_row();
                            ui.label("公称内径 Di(mm):");
                            ui.add(egui::DragValue::new(di_mm).range(200.0..=6000.0).speed(10.0));
                            ui.end_row();
                            ui.label("接管壁厚 / 总长 L:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(thickness_mm).range(3.0..=50.0).speed(0.5));
                                ui.label("L:");
                                ui.add(egui::DragValue::new(length_mm).range(200.0..=3000.0).speed(10.0));
                            });
                            ui.end_row();
                            ui.label("波数 / 层数:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(wave_count).range(1..=16));
                                ui.label("层数:");
                                ui.add(egui::DragValue::new(ply_count).range(1..=4));
                            });
                            ui.end_row();
                            ui.label("波高 / 波距 (mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(wave_height_mm).range(15.0..=160.0));
                                ui.label("波距:");
                                ui.add(egui::DragValue::new(wave_pitch_mm).range(20.0..=180.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(230.0, 168.0), egui::Sense::hover());
                        diagrams::draw_expansion_joint_diagram(
                            ui.painter(),
                            rect,
                            *di_mm,
                            *length_mm,
                            *wave_count,
                            *wave_height_mm,
                            *wave_pitch_mm,
                            *ply_count,
                        );
                    });
                    ui.label(RichText::new(format!("依据 {standard}：波段总长 {bellows_len:.0} mm | 波纹展开长 {developed_len:.0} mm | 参考轴向补偿 ±{est_axial_comp_mm:.1} mm")).size(11.0).color(theme::ACCENT_DARK));
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::ExpansionJoint {
                            inner_diameter_mm: *di_mm,
                            thickness_mm: *thickness_mm,
                            length_mm: *length_mm,
                            wave_count: *wave_count,
                            wave_height_mm: *wave_height_mm,
                            wave_pitch_mm: *wave_pitch_mm,
                            ply_count: *ply_count,
                            standard: standard.clone(),
                        };
                        submit_cmd = Some(if let Some(id) = *edit_id {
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
                                visual: PartVisual::rgb(228, 138, 42),
                            }
                        });
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::Skirt {
            edit_id,
            name,
            material,
            top_diameter_mm,
            bottom_diameter_mm,
            thickness_mm,
            height_mm,
            overlap_bottom_head,
            base_ring_od_mm,
            base_ring_thickness_mm,
            anchor_bolt_count,
            anchor_bolt_size,
            anchor_bolt_circle_mm,
            chair_spec,
        } => {
            let (act, cmd) = show_skirt_dialog(
                ctx,
                &mut keep_open,
                active_ap_idx,
                shell_mat.as_deref(),
                *edit_id,
                name,
                material,
                top_diameter_mm,
                bottom_diameter_mm,
                thickness_mm,
                height_mm,
                overlap_bottom_head,
                base_ring_od_mm,
                base_ring_thickness_mm,
                anchor_bolt_count,
                anchor_bolt_size,
                anchor_bolt_circle_mm,
                chair_spec,
                &mut extra_cmds,
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
            }
        }
        ActiveDialog::Gasket {
            edit_id,
            name,
            material,
            inner_diameter_mm,
            outer_diameter_mm,
            thickness_mm,
            radial_expand_mm,
        } => {
            let (act, cmd) = show_gasket_dialog(
                ctx,
                &mut keep_open,
                active_ap_idx,
                *edit_id,
                name,
                material,
                inner_diameter_mm,
                outer_diameter_mm,
                thickness_mm,
                radial_expand_mm,
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
            }
        }
        ActiveDialog::Tubesheet {
            edit_id,
            name,
            material,
            outer_diameter_mm,
            thickness_mm,
            tube_od_mm,
            tube_pitch_mm,
            hole_count,
        } => {
            let (act, cmd) = show_tubesheet_dialog(
                ctx,
                &mut keep_open,
                active_ap_idx,
                shell_mat.as_deref(),
                *edit_id,
                name,
                material,
                outer_diameter_mm,
                thickness_mm,
                tube_od_mm,
                tube_pitch_mm,
                hole_count,
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
            }
        }
        ActiveDialog::FlatCover {
            edit_id,
            name,
            material,
            outer_diameter_mm,
            thickness_mm,
        } => {
            let (act, cmd) = show_flat_cover_dialog(
                ctx,
                &mut keep_open,
                active_ap_idx,
                design_p,
                design_t,
                shell_mat.as_deref(),
                *edit_id,
                name,
                material,
                outer_diameter_mm,
                thickness_mm,
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
            }
        }
        ActiveDialog::SphereShell {
            edit_id,
            name,
            material,
            inner_diameter_mm,
            thickness_mm,
            petal_bands,
        } => {
            egui::Window::new("球形储罐球壳 — GB/T 12337-2014 《钢制球形储罐》")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 645.0, 390.0))
                .show(ctx, |ui| {
                    let mat_q = exact_gb150_material(material, *thickness_mm, design_t);
                    let r_m = *inner_diameter_mm / 2000.0;
                    let vol_m3 = (4.0 / 3.0) * std::f64::consts::PI * r_m.powi(3);
                    let area_m2 = 4.0 * std::f64::consts::PI * r_m * r_m;
                    let mass_kg = area_m2 * (*thickness_mm / 1000.0) * mat_q.density_kg_m3;
                    let denom = (4.0 * mat_q.sigma_t_mpa * weld_phi - design_p).max(1.0);
                    let calc_t = design_p * *inner_diameter_mm / denom;
                    let design_t_mm = calc_t + corr_a + mat_q.mill_tolerance_mm;
                    let rec_nom = design_t_mm.ceil().max(12.0);
                    let thk_ok = *thickness_mm >= design_t_mm;

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(380.0);
                            gh_group_box(ui, "球壳几何与分带参数", |ui| {
                                Grid::new("sphere_shell_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("球壳材料:");
                                        material_picker_ui(ui, "sphere_mat", material, shell_mat.as_deref(), 140.0);
                                        ui.end_row();
                                        ui.label("");
                                        render_material_mech_card(ui, material, *thickness_mm, design_t);
                                        ui.end_row();
                                        ui.label("球壳内径 Di(mm):");
                                        ui.horizontal_wrapped(|ui| {
                                            ui.add(egui::DragValue::new(inner_diameter_mm).range(2000.0..=30000.0).speed(50.0));
                                            for d in [6000.0, 9200.0, 12300.0, 15700.0] {
                                                if ui.selectable_label((*inner_diameter_mm - d).abs() < 5.0, format!("{d:.0}")).clicked() {
                                                    *inner_diameter_mm = d;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("名义壁厚 δn(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(thickness_mm).range(10.0..=120.0).speed(1.0));
                                            if !thk_ok && ui.small_button(format!("套用推荐 {rec_nom:.0}mm")).clicked() {
                                                *thickness_mm = rec_nom;
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("瓜瓣分带数:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(petal_bands).range(3..=9));
                                            for b in [3_u32, 5, 7] {
                                                if ui.selectable_label(*petal_bands == b, format!("{b}带")).clicked() {
                                                    *petal_bands = b;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(230.0, 200.0), egui::Sense::hover());
                        let lines = vec![
                            format!("内径 Di = {inner_diameter_mm:.0} mm"),
                            format!("名义壁厚 δn = {thickness_mm:.0} mm"),
                            format!("瓜瓣分带: {petal_bands} 带"),
                            format!("公称容积: {vol_m3:.1} m³"),
                            format!("计厚 {calc_t:.1} / 设计 {design_t_mm:.1} mm"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "GB/T 12337 球壳板", &lines);
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(ui, "GB/T 12337 球壳校核", &[
                        ("球壳容积", format!("{vol_m3:.1} m³"), true),
                        ("外表面积", format!("{area_m2:.1} m²"), false),
                        ("理论净重", format!("{mass_kg:.0} kg"), false),
                        ("最小设计厚", format!("{design_t_mm:.1} mm"), !thk_ok),
                    ]);
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    let mut warnings = Vec::new();
                    if !thk_ok {
                        warnings.push(format!("名义壁厚 {thickness_mm:.1}mm 低于 GB/T 12337 初步设计厚度 {design_t_mm:.1}mm"));
                    }
                    let can_confirm = gh_validation_banner(ui, &errors, &warnings);
                    let act = dialog_footer_checked_ui(ui, edit_id.is_some(), false, "确定", can_confirm);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::SphereShell {
                            inner_diameter_mm: *inner_diameter_mm,
                            thickness_mm: *thickness_mm,
                            petal_bands: *petal_bands,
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
                                visual: PartVisual::rgb(78, 168, 224),
                            }
                        });
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::TankBottom {
            edit_id,
            name,
            material,
            diameter_mm,
            plate_thickness_mm,
            annular_ring_thickness_mm,
            slope_ratio,
        } => {
            egui::Window::new("立式常压储罐底板 — GB 50341-2014 《立式圆筒形钢制焊接油罐设计规范》")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 640.0, 355.0))
                .show(ctx, |ui| {
                    let rho = exact_gb150_material(material, *plate_thickness_mm, 20.0).density_kg_m3;
                    let r_m = *diameter_mm / 2000.0;
                    let total_area = std::f64::consts::PI * r_m * r_m;
                    let annular_w_m = 1.2_f64.min(r_m * 0.45);
                    let inner_r_m = (r_m - annular_w_m).max(0.0);
                    let center_area = std::f64::consts::PI * inner_r_m * inner_r_m;
                    let annular_area = (total_area - center_area).max(0.0);
                    let mass_kg = (center_area * (*plate_thickness_mm / 1000.0)
                        + annular_area * (*annular_ring_thickness_mm / 1000.0))
                        * rho;
                    let center_rise_mm = (*diameter_mm * 0.5) * *slope_ratio;

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(375.0);
                            gh_group_box(ui, "罐底板几何参数（中幅板 + 边缘弓形板）", |ui| {
                                Grid::new("tank_bottom_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("底板材料:");
                                        material_picker_ui(ui, "tank_bot_mat", material, shell_mat.as_deref(), 140.0);
                                        ui.end_row();
                                        ui.label("罐底外径 D(mm):");
                                        ui.add(egui::DragValue::new(diameter_mm).range(1500.0..=60000.0).speed(50.0));
                                        ui.end_row();
                                        ui.label("中幅板厚 / 边缘板厚:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(plate_thickness_mm).range(5.0..=30.0).speed(0.5).suffix("mm"));
                                            ui.label("/");
                                            ui.add(egui::DragValue::new(annular_ring_thickness_mm).range(6.0..=36.0).speed(0.5).suffix("mm"));
                                        });
                                        ui.end_row();
                                        ui.label("罐底中心坡度:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(slope_ratio).range(0.0..=0.05).speed(0.002));
                                            for (lbl, s) in [("平底", 0.0), ("1.5%", 0.015), ("2%", 0.02)] {
                                                if ui.selectable_label((*slope_ratio - s).abs() < 0.001, lbl).clicked() {
                                                    *slope_ratio = s;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(230.0, 170.0), egui::Sense::hover());
                        let lines = vec![
                            format!("罐底外径 Φ{diameter_mm:.0} mm"),
                            format!("中幅板 δ={plate_thickness_mm:.0} / 边缘板 δ={annular_ring_thickness_mm:.0}"),
                            format!("坡度 {:.1}% (中心隆起 {center_rise_mm:.0}mm)", *slope_ratio * 100.0),
                            format!("投影面积 {total_area:.1} m²"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "GB 50341 储罐罐底", &lines);
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(ui, "GB 50341 罐底摘要", &[
                        ("底板面积", format!("{total_area:.1} m²"), false),
                        ("中心隆起", format!("{center_rise_mm:.0} mm"), false),
                        ("理论净重", format!("{mass_kg:.0} kg"), true),
                    ]);
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    let mut warnings = Vec::new();
                    if *annular_ring_thickness_mm < *plate_thickness_mm {
                        warnings.push("边缘板厚度通常应不小于中幅板厚度（GB 50341）".to_string());
                    }
                    let can_confirm = gh_validation_banner(ui, &errors, &warnings);
                    let act = dialog_footer_checked_ui(ui, edit_id.is_some(), false, "确定", can_confirm);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::TankBottom {
                            diameter_mm: *diameter_mm,
                            plate_thickness_mm: *plate_thickness_mm,
                            annular_ring_thickness_mm: *annular_ring_thickness_mm,
                            slope_ratio: *slope_ratio,
                        };
                        submit_cmd = Some(if let Some(id) = *edit_id {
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
                                visual: PartVisual::rgb(112, 134, 158),
                            }
                        });
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::TankRoof {
            edit_id,
            name,
            material,
            diameter_mm,
            thickness_mm,
            roof_kind,
            rise_height_mm,
        } => {
            egui::Window::new("立式常压储罐顶盖 — GB 50341-2014（自支撑拱顶 / 锥顶）")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 640.0, 355.0))
                .show(ctx, |ui| {
                    let rho = exact_gb150_material(material, *thickness_mm, 20.0).density_kg_m3;
                    let r_m = *diameter_mm / 2000.0;
                    let h_m = *rise_height_mm / 1000.0;
                    let (area_m2, vol_m3) = match *roof_kind {
                        TankRoofKind::Dome => (
                            std::f64::consts::PI * (r_m * r_m + h_m * h_m),
                            (std::f64::consts::PI * h_m / 6.0) * (3.0 * r_m * r_m + h_m * h_m),
                        ),
                        TankRoofKind::Cone => (
                            std::f64::consts::PI * r_m * r_m.hypot(h_m),
                            (std::f64::consts::PI / 3.0) * r_m * r_m * h_m,
                        ),
                    };
                    let mass_kg = area_m2 * (*thickness_mm / 1000.0) * rho;
                    let rec_rise = match *roof_kind {
                        TankRoofKind::Dome => (*diameter_mm * 0.13).round().max(300.0),
                        TankRoofKind::Cone => (*diameter_mm * 0.10).round().max(250.0),
                    };

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(375.0);
                            gh_group_box(ui, "罐顶型式与几何参数", |ui| {
                                Grid::new("tank_roof_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("罐顶型式:");
                                        ui.horizontal(|ui| {
                                            ui.radio_value(roof_kind, TankRoofKind::Dome, "自支撑拱顶");
                                            ui.radio_value(roof_kind, TankRoofKind::Cone, "自支撑锥顶");
                                        });
                                        ui.end_row();
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("顶板材料:");
                                        material_picker_ui(ui, "tank_roof_mat", material, shell_mat.as_deref(), 140.0);
                                        ui.end_row();
                                        ui.label("罐顶内径 D(mm):");
                                        ui.add(egui::DragValue::new(diameter_mm).range(1500.0..=60000.0).speed(50.0));
                                        ui.end_row();
                                        ui.label("顶板壁厚 δ(mm):");
                                        ui.add(egui::DragValue::new(thickness_mm).range(4.5..=24.0).speed(0.5));
                                        ui.end_row();
                                        ui.label("拱高 / 锥高 H(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(rise_height_mm).range(150.0..=10000.0).speed(25.0));
                                            if ui.small_button(format!("推荐({rec_rise:.0})")).clicked() {
                                                *rise_height_mm = rec_rise;
                                            }
                                        });
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(230.0, 175.0), egui::Sense::hover());
                        let lines = vec![
                            format!("型式: 自支撑{}", roof_kind.label()),
                            format!("内径 Φ{diameter_mm:.0} × δ{thickness_mm:.1} mm"),
                            format!("矢高 H = {rise_height_mm:.0} mm"),
                            format!("顶盖表面积 {area_m2:.1} m²"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "GB 50341 储罐顶盖", &lines);
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(ui, "GB 50341 罐顶摘要", &[
                        ("顶盖面积", format!("{area_m2:.1} m²"), false),
                        ("顶盖容积", format!("{vol_m3:.1} m³"), false),
                        ("理论净重", format!("{mass_kg:.0} kg"), true),
                    ]);
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    let mut warnings = Vec::new();
                    if *thickness_mm < 5.0 {
                        warnings.push("GB 50341 常规自支撑罐顶板厚一般不小于 5mm".to_string());
                    }
                    let can_confirm = gh_validation_banner(ui, &errors, &warnings);
                    let act = dialog_footer_checked_ui(ui, edit_id.is_some(), false, "确定", can_confirm);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = MainComponentKind::TankRoof {
                            diameter_mm: *diameter_mm,
                            thickness_mm: *thickness_mm,
                            roof_kind: *roof_kind,
                            rise_height_mm: *rise_height_mm,
                        };
                        submit_cmd = Some(if let Some(id) = *edit_id {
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
                                visual: PartVisual::rgb(198, 212, 226),
                            }
                        });
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        _ => {
            handled = false;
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
