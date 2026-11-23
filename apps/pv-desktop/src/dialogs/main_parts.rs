#![allow(deprecated)]

//! 主构件三段式参数对话框（封头、筒体、锥壳、设备法兰、球冠/碟形封头、膨胀节、裙座、垫片、管板、平盖）

use super::*;

/// 筒体始端/末端相邻承压构件的识别结果：`Some((构件名, 名义壁厚 mm))`。
///
/// 用于不等厚对焊削边校核（GB/T 150.4-2024）。抽成别名是为了避免在闭包签名与
/// 元组注解里重复书写 `Option<(String, f64)>`（clippy::type_complexity）。
type AdjacentCourseThk = Option<(String, f64)>;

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

#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_main_part_dialog(
    dlg: &mut ActiveDialog,
    app: &mut PvStudioApp,
    ctx: &Context,
    state: &mut DialogFrameState,
) -> bool {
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
        } => {
            let eh_tab_id = egui::Id::new("pv_eh_gh_tab");
            let mut eh_tab = ctx.data_mut(|d| d.get_temp::<usize>(eh_tab_id)).unwrap_or(0);
            let eh_form_id = egui::Id::new("pv_eh_form_method");
            let mut form_method = ctx.data_mut(|d| d.get_temp::<u8>(eh_form_id)).unwrap_or(0);
            egui::Window::new("椭圆封头 — GB/T 25198-2023（高惠双页签与成形计算）")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([645.0, 470.0])
                .show(ctx, |ui| {
                    gh_tab_bar(ui, &mut eh_tab, &["几何信息", "封头成形与材料"]);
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
                    let mass_kg = 0.5 * (inner_area + outer_area) * (*thickness_mm / 1000.0) * 7850.0;
                    let blank_d = formulas::elliptical_head_blank_diameter_mm(
                        *di_mm,
                        *straight_flange_mm,
                        *thickness_mm,
                    );
                    let mat_q = exact_gb150_material(material, *thickness_mm, design_t);
                    let allow_s = mat_q.sigma_t_mpa;
                    let head_calc = StrengthEstimator::estimate_elliptical_head_thickness(
                        design_p,
                        *di_mm,
                        allow_s,
                        weld_phi,
                        corr_a,
                        mat_q.mill_tolerance_mm,
                    );
                    let head_ok = min_formed >= head_calc.design_thickness_mm;

                    ui.horizontal(|ui| {
                        // 左段：高惠双页签分组表单
                        ui.vertical(|ui| {
                            ui.set_width(315.0);
                            if eh_tab == 0 {
                                gh_group_box(ui, "封头基本几何参数", |ui| {
                                    Grid::new("eh_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                        ui.label("元件名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("材料牌号:");
                                        material_picker_ui(ui, "eh_mat", material, shell_mat.as_deref(), 120.0);
                                        ui.end_row();
                                        ui.label("上下翻转:");
                                        ui.checkbox(flipped, "作为左/下封头");
                                        ui.end_row();
                                        ui.label("封头标准:");
                                        ui.label(RichText::new(standard.as_str()).color(theme::ACCENT_DARK));
                                        ui.end_row();
                                        ui.label("封头内径 Di(mm):");
                                        ui.add(egui::DragValue::new(di_mm).range(150.0..=12000.0).speed(10.0));
                                        ui.end_row();
                                        ui.label("直边高度 h(mm):");
                                        ui.add(egui::DragValue::new(straight_flange_mm).range(15.0..=100.0));
                                        ui.end_row();
                                        ui.label("名义厚度 δn(mm):");
                                        ui.add(egui::DragValue::new(thickness_mm).range(3.0..=150.0).speed(0.5));
                                        ui.end_row();
                                    });
                                });
                            } else {
                                gh_group_box(ui, "封头成形与减薄计算（GB/T 25198）", |ui| {
                                    Grid::new("eh_form_tab1").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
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
                                            if ui.small_button("反算投料").on_hover_text("按名义厚与减薄率反算推荐投料厚").clicked() {
                                                *blank_thickness_mm = (*thickness_mm / (1.0 - *thinning_pct / 100.0).max(0.5)).ceil();
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("厚度减薄率 (%):");
                                        ui.add(egui::DragValue::new(thinning_pct).range(5.0..=25.0).speed(0.5));
                                        ui.end_row();
                                        ui.label("最小成形厚度:");
                                        ui.label(RichText::new(format!("{min_formed:.1} mm")).strong().color(theme::ACCENT_DARK));
                                        ui.end_row();
                                        ui.label("材料许用应力:");
                                        ui.label(format!("{allow_s:.1} MPa ({} {})", mat_q.grade, mat_q.thickness_range_label));
                                        ui.end_row();
                                    });
                                });
                            }
                        });

                        // 右段：高惠标志性蓝色矢量工程尺寸图
                        ui.vertical(|ui| {
                            ui.label(RichText::new("图示 (2:1 标准椭圆封头 EHA)").size(11.5).color(theme::TEXT_SECONDARY));
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(300.0, 210.0), egui::Sense::hover());
                            diagrams::draw_elliptical_head_diagram(
                                ui.painter(),
                                rect,
                                *di_mm,
                                *thickness_mm,
                                *straight_flange_mm,
                            );
                        });
                    });

                    ui.add_space(6.0);
                    // 底段：实时规范查询结果栏 + GB/T 150.3 内压初算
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
                                ui.label(format!("质量: {mass_kg:.1} kg"));
                                ui.separator();
                                ui.label(format!("曲面高/总深: {dome_hi:.0}/{total_depth:.0} mm"));
                                ui.separator();
                                ui.label(format!("内/外面积: {inner_area:.2}/{outer_area:.2} m²"));
                                ui.separator();
                                let std_d0 = std_head.map(|r| r.blank_diameter_d0).unwrap_or(blank_d);
                                ui.label(format!("展开径: {std_d0:.0} mm"));
                            });
                            ui.horizontal(|ui| {
                                let (tag, col) = if head_ok {
                                    ("合格", Color32::from_rgb(16, 132, 58))
                                } else {
                                    ("成形厚度不足", Color32::from_rgb(206, 42, 42))
                                };
                                ui.label(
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
                                if !head_ok && ui.small_button("套用推荐厚").clicked() {
                                    *thickness_mm = head_calc.recommended_nominal_mm;
                                    *blank_thickness_mm = (head_calc.recommended_nominal_mm + 2.0).max(*blank_thickness_mm);
                                }
                            });
                        });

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
                                assembly_index: 0,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(78, 152, 218),
                            }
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
        } => {
            let cyl_tab_id = egui::Id::new("pv_cyl_gh_tab");
            let mut cyl_tab = ctx.data_mut(|d| d.get_temp::<usize>(cyl_tab_id)).unwrap_or(0);
            let cyl_type_id = egui::Id::new("pv_cyl_gh_type");
            let mut cyl_type = ctx.data_mut(|d| d.get_temp::<u8>(cyl_type_id)).unwrap_or(0);
            let title = if insert_before.is_some() {
                "插入主构件（筒节）— 顺推后续构件"
            } else {
                "筒体 — 高惠双页签参数设置与削边校核"
            };
            egui::Window::new(title)
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([635.0, 425.0])
                .show(ctx, |ui| {
                    gh_tab_bar(ui, &mut cyl_tab, &["几何信息", "材料与不等厚削边"]);
                    let vol = formulas::cylinder_solid_volume_m3(*di_mm, *thickness_mm, *length_mm);
                    let ivol = formulas::cylinder_internal_volume_m3(*di_mm, *length_mm);
                    let weight = vol * 7850.0;
                    let unfold = std::f64::consts::PI * (*di_mm + *thickness_mm);
                    let outer_area = std::f64::consts::PI * ((*di_mm + 2.0 * *thickness_mm) / 1000.0) * (*length_mm / 1000.0);
                    let inner_area = std::f64::consts::PI * (*di_mm / 1000.0) * (*length_mm / 1000.0);
                    let mat_q = exact_gb150_material(material, *thickness_mm, design_t);
                    let allow_s = mat_q.sigma_t_mpa;
                    let cyl_calc = StrengthEstimator::estimate_cylinder_thickness(
                        design_p,
                        *di_mm,
                        allow_s,
                        weld_phi,
                        corr_a,
                        mat_q.mill_tolerance_mm,
                    );
                    let cyl_ok = *thickness_mm >= cyl_calc.design_thickness_mm;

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

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(325.0);
                            if cyl_tab == 0 {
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
                                        ui.label("材料:");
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
                                });
                            } else {
                                gh_group_box(ui, "材料规范与始/末端削边（GB/T 150.4）", |ui| {
                                    gh_kv_chip(ui, "材料牌号", &format!("{} ({})", mat_q.grade, mat_q.thickness_range_label), true);
                                    gh_kv_chip(ui, "设计温度许用应力", &format!("{allow_s:.1} MPa (钢板负偏差 {:.2}mm)", mat_q.mill_tolerance_mm), false);
                                    ui.add_space(4.0);
                                    for (end_lbl, adj_opt) in [("始端对接", &adj_thicknesses.0), ("末端对接", &adj_thicknesses.1)] {
                                        if let Some((adj_name, adj_t)) = adj_opt {
                                            let diff = (*thickness_mm - *adj_t).abs();
                                            let need_taper = diff > 3.0 || diff > 0.25 * (*thickness_mm).min(*adj_t);
                                            let rec_len = (diff * 3.0).ceil();
                                            let txt = if need_taper {
                                                format!("{end_lbl}「{adj_name}」(δ={adj_t:.0})：Δδ={diff:.1}mm → 需 1:3 削边 L≥{rec_len:.0}mm")
                                            } else {
                                                format!("{end_lbl}「{adj_name}」(δ={adj_t:.0})：Δδ={diff:.1}mm ✓ 无需削边")
                                            };
                                            ui.label(
                                                RichText::new(txt)
                                                    .size(10.5)
                                                    .color(if need_taper { Color32::from_rgb(186, 102, 16) } else { theme::WORKSHOP_GREEN }),
                                            );
                                        } else {
                                            ui.label(RichText::new(format!("{end_lbl}：无相邻承压壳体")).size(10.3).color(theme::TEXT_MUTED));
                                        }
                                    }
                                });
                            }
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(280.0, 180.0), egui::Sense::hover());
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
                                ui.separator();
                                ui.label(format!("内容积: {ivol:.4} m³"));
                                ui.separator();
                                ui.label(format!("展开长: {unfold:.1} mm"));
                                ui.separator();
                                ui.label(format!("外/内面积: {outer_area:.2}/{inner_area:.2} m²"));
                            });
                            ui.horizontal(|ui| {
                                let (tag, col) = if cyl_ok {
                                    ("合格", Color32::from_rgb(16, 132, 58))
                                } else {
                                    ("壁厚不足", Color32::from_rgb(206, 42, 42))
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "GB/T 150.2({} {}): [σ]ᵗ={allow_s:.1}MPa, φ={weld_phi:.2} → 计算δ={:.2} / 设计δd={:.2} / 推荐δn={:.0}mm [{tag}]",
                                        mat_q.grade,
                                        mat_q.thickness_range_label,
                                        cyl_calc.calculated_thickness_mm,
                                        cyl_calc.design_thickness_mm,
                                        cyl_calc.recommended_nominal_mm,
                                    ))
                                    .size(10.6)
                                    .color(col),
                                );
                                if !cyl_ok && ui.small_button("套用推荐 δn").clicked() {
                                    *thickness_mm = cyl_calc.recommended_nominal_mm;
                                }
                            });
                        });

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
                                assembly_index: 0,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgba(82, 182, 224, 210),
                            }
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
            egui::Window::new("锥壳变径段 — GB/T 150.3-2024（高惠双页签与总长/角度互算）")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([645.0, 440.0])
                .show(ctx, |ui| {
                    gh_tab_bar(ui, &mut cone_tab, &["几何信息", "折边与材料规范"]);
                    let (sv, iv, oa, _) = formulas::cone_props(*d1_mm, *d2_mm, *thickness_mm, *length_mm);
                    let mut half_apex_deg = (0.5 * (*d1_mm - *d2_mm).abs())
                        .atan2((*length_mm).max(1.0))
                        .to_degrees();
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
                                            ui.add(egui::DragValue::new(length_mm).range(100.0..=6000.0).speed(10.0));
                                            if ui.small_button("已知总长求α").clicked() {
                                                // 实时已自动由 length_mm 算出 half_apex_deg
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("半顶角 α(°):");
                                        ui.horizontal(|ui| {
                                            if ui.add(egui::DragValue::new(&mut half_apex_deg).range(5.0..=60.0).speed(0.5).suffix("°")).changed() {
                                                let dr = 0.5 * (*d1_mm - *d2_mm).abs();
                                                if dr > 1.0 {
                                                    *length_mm = (dr / half_apex_deg.to_radians().tan()).clamp(100.0, 6000.0);
                                                }
                                            }
                                            for deg in [15.0_f64, 30.0, 45.0] {
                                                let active = (half_apex_deg - deg).abs() < 0.6;
                                                if ui.selectable_label(active, format!("{deg:.0}°")).clicked() {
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
                                        ui.label("许用应力 [σ]t:");
                                        ui.label(RichText::new(format!("{:.1} MPa ({} {})", mat_q.sigma_t_mpa, mat_q.grade, mat_q.thickness_range_label)).color(theme::ACCENT_DARK));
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
                            ui.label(format!(
                                "查询结果：净重 {:.1} kg | 内容积 {:.3} m³ | 外面积 {:.2} m² | 半顶角 α={half_apex_deg:.1}°",
                                sv * 7850.0, iv, oa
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
                                assembly_index: 0,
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
                .resizable(false)
                .fixed_size([650.0, 495.0])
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
                                    "✓ 匹配 {}: D={:.0} K={:.0} {}-Φ{:.0} C={:.0} H={:.0} 密封面d={:.0}×{:.0}",
                                    vf.full_standard(),
                                    vf.flange_od,
                                    vf.bolt_circle,
                                    vf.bolt_count,
                                    vf.bolt_hole_dia,
                                    vf.thickness_c,
                                    vf.total_height_h,
                                    vf.rf_dia_d,
                                    vf.rf_height_f1,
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
                                assembly_index: 0,
                                name: name.clone(),
                                material: material.clone(),
                                kind: kind.clone(),
                                visual: PartVisual::rgb(132, 66, 206),
                            });
                            if *paired_with_gasket {
                                extra_cmds.push(EngineCommand::AppendMainComponent {
                                    assembly_index: 0,
                                    name: format!("{name}-垫片"),
                                    material: "金属缠绕垫".to_string(),
                                    kind: MainComponentKind::Gasket {
                                        inner_diameter_mm: *di_mm,
                                        outer_diameter_mm: (*di_mm + (*do_mm - *di_mm) * 0.55).min(*do_mm - 20.0),
                                        thickness_mm: *gasket_thickness_mm,
                                    },
                                    visual: PartVisual::rgb(228, 76, 112),
                                });
                                extra_cmds.push(EngineCommand::AppendMainComponent {
                                    assembly_index: 0,
                                    name: format!("{name}-配对"),
                                    material: material.clone(),
                                    kind,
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
                .resizable(false)
                .fixed_size([640.0, 465.0])
                .show(ctx, |ui| {
                    let mut std_key_changed = false;
                    let dome_h = spherical_head_dome_height_mm(*head_kind, *di_mm, *crown_radius_mm, *knuckle_radius_mm);
                    let r_m = *di_mm / 2000.0;
                    let h_m = dome_h / 1000.0;
                    let sf_m = *straight_flange_mm / 1000.0;
                    let inner_area = std::f64::consts::PI * (r_m * r_m + h_m * h_m) + 2.0 * std::f64::consts::PI * r_m * sf_m;
                    let vol_m3 = (std::f64::consts::PI * h_m / 6.0) * (3.0 * r_m * r_m + h_m * h_m) + std::f64::consts::PI * r_m * r_m * sf_m;
                    let mass_kg = inner_area * (*thickness_mm / 1000.0) * 7850.0;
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
                                    h.theoretical_weight_kg(*thickness_mm, 7850.0),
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
                                assembly_index: 0,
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
                .resizable(false)
                .fixed_size([605.0, 415.0])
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
                                assembly_index: 0,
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
        } => {
            let (act, cmd) = show_skirt_dialog(
                ctx,
                &mut keep_open,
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
