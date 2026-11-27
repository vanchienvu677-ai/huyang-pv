//! 锥壳变径段与压力容器设备法兰三段式参数对话框（GB/T 150.3 + NB/T 47021~47023）

use super::*;
use crate::dialog_helpers::render_material_mech_card;

#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_cone_or_flange_dialog(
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
        ActiveDialog::Cone {
            edit_id,
            name,
            material,
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            let cone_ui_id = egui::Id::NULL.with("pv_cone_gh_ui");
            let mut cone_tab = ctx.data_mut(|d| d.get_temp::<usize>(cone_ui_id)).unwrap_or(0);
            let cone_kind_id = egui::Id::NULL.with("pv_cone_kind_ui");
            let mut cone_kind = ctx.data_mut(|d| d.get_temp::<u8>(cone_kind_id)).unwrap_or(0);
            let cone_mode_id = egui::Id::NULL.with("pv_cone_calc_mode_ui");
            // 0 = 已知总长 H 求半顶角 α；1 = 已知半顶角 α 求总长 H
            let mut cone_calc_mode = ctx.data_mut(|d| d.get_temp::<u8>(cone_mode_id)).unwrap_or(0);
            let cone_alpha_id = egui::Id::NULL.with("pv_cone_locked_alpha_ui");
            let mut locked_alpha_deg = ctx
                .data_mut(|d| d.get_temp::<f64>(cone_alpha_id))
                .unwrap_or_else(|| {
                    (0.5 * (*d1_mm - *d2_mm).abs())
                        .atan2((*length_mm).max(1.0))
                        .to_degrees()
                        .clamp(5.0, 60.0)
                });
            egui::Window::new("锥壳变径段 — GB/T 150.3-2024（双页签与总长/角度双向互算）")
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
                if !state.keep_open || state.close_clicked {
                    d.remove_temp::<usize>(cone_ui_id);
                    d.remove_temp::<u8>(cone_kind_id);
                    d.remove_temp::<u8>(cone_mode_id);
                    d.remove_temp::<f64>(cone_alpha_id);
                } else {
                    d.insert_temp(cone_ui_id, cone_tab);
                    d.insert_temp(cone_kind_id, cone_kind);
                    d.insert_temp(cone_mode_id, cone_calc_mode);
                    d.insert_temp(cone_alpha_id, locked_alpha_deg);
                }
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
