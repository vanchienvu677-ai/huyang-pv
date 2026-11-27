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
            let eh_tab_id = egui::Id::NULL.with("pv_eh_gh_tab");
            let mut eh_tab = ctx.data_mut(|d| d.get_temp::<usize>(eh_tab_id)).unwrap_or(0);
            let eh_form_id = egui::Id::NULL.with("pv_eh_form_method");
            let mut form_method = ctx.data_mut(|d| d.get_temp::<u8>(eh_form_id)).unwrap_or(0);
            egui::Window::new("椭圆封头 — GB/T 25198-2023（双页签：几何信息与复层 / 设计条件）")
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
                if !state.keep_open || state.close_clicked {
                    d.remove_temp::<usize>(eh_tab_id);
                    d.remove_temp::<u8>(eh_form_id);
                } else {
                    d.insert_temp(eh_tab_id, eh_tab);
                    d.insert_temp(eh_form_id, form_method);
                }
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
            let cyl_tab_id = egui::Id::NULL.with("pv_cyl_gh_tab");
            let mut cyl_tab = ctx.data_mut(|d| d.get_temp::<usize>(cyl_tab_id)).unwrap_or(0);
            let cyl_type_id = egui::Id::NULL.with("pv_cyl_gh_type");
            let mut cyl_type = ctx.data_mut(|d| d.get_temp::<u8>(cyl_type_id)).unwrap_or(0);
            let title = if insert_before.is_some() {
                "插入主构件（筒节）— 顺推后续构件"
            } else {
                "筒体 — 双页签：几何信息 / 设计条件与削边校核"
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
                if !state.keep_open || state.close_clicked {
                    d.remove_temp::<usize>(cyl_tab_id);
                    d.remove_temp::<u8>(cyl_type_id);
                } else {
                    d.insert_temp(cyl_tab_id, cyl_tab);
                    d.insert_temp(cyl_type_id, cyl_type);
                }
            });
        }
        _ => {
            return main_parts_flange_cone::try_show_cone_or_flange_dialog(
                dlg, app, ctx, state,
            );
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
