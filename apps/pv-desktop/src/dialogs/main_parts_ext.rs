//! 扩展主构件三段式参数对话框（球冠/碟形封头、膨胀节、裙座、垫片、管板、平盖、球壳、储罐底板与顶盖）

use super::main_parts::queue_diameter_cascade;
use super::*;
use crate::dialog_helpers::{gh_quick_picks_row, render_material_mech_card};

#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_main_part_ext_dialog(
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
            head_type,
            standard,
        } => {
            let is_edit = edit_id.is_some();
            let mut std_key_changed = false;
            let dome_h = spherical_head_dome_height_mm(
                *head_kind,
                *di_mm,
                *crown_radius_mm,
                *knuckle_radius_mm,
            );
            let r_m = *di_mm / 2000.0;
            let h_m = dome_h / 1000.0;
            let sf_m = *straight_flange_mm / 1000.0;
            let inner_area = std::f64::consts::PI * (r_m * r_m + h_m * h_m)
                + 2.0 * std::f64::consts::PI * r_m * sf_m;
            let vol_m3 = (std::f64::consts::PI * h_m / 6.0) * (3.0 * r_m * r_m + h_m * h_m)
                + std::f64::consts::PI * r_m * r_m * sf_m;
            let sdh_rho = exact_gb150_material(material, *thickness_mm, design_t).density_kg_m3;
            let mass_kg = inner_area * (*thickness_mm / 1000.0) * sdh_rho;
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "spherical_dished_head_param",
                "球形 / 碟形 / 球冠形封头 · GB/T 25198-2023",
                [720.0, 485.0],
                &mut keep_open,
                |ui| {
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
                            if matches!(*head_kind, SphericalHeadKind::Torispherical) {
                                ui.label("碟形封头基准:");
                                ui.horizontal(|ui| {
                                    if ui.radio_value(head_type, "THA".to_string(), "THA (以内径)").clicked() {
                                        std_key_changed = true;
                                    }
                                    if ui.radio_value(head_type, "THB".to_string(), "THB (以外径)").clicked() {
                                        std_key_changed = true;
                                    }
                                });
                                ui.end_row();
                            }
                            ui.label("名称:");
                            ui.text_edit_singleline(name).on_hover_text("封头型式或内径变更后，球面半径/转角半径/直边按 GB/T 25198 表自动回填");
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "sdh_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("内径 Di (mm):");
                            ui.vertical(|ui| {
                                if ui
                                    .add(egui::DragValue::new(di_mm).range(200.0..=12000.0).speed(10.0))
                                    .changed()
                                {
                                    std_key_changed = true;
                                }
                                gh_quick_picks_row(ui, |ui| {
                                    for d in [600.0, 800.0, 1000.0, 1200.0, 1600.0, 2000.0] {
                                        let active = (*di_mm - d).abs() < 1.0;
                                        if ui.selectable_label(active, format!("{d:.0}")).clicked() {
                                            *di_mm = d;
                                            std_key_changed = true;
                                        }
                                    }
                                });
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
                        let selected_type = pv_standards::HeadStandardType::from_code(head_type);
                        let selected_type_matches_geometry = selected_type.is_some_and(|selected| {
                            match *head_kind {
                                SphericalHeadKind::Hemispherical => selected == pv_standards::HeadStandardType::HHA,
                                SphericalHeadKind::Torispherical => matches!(
                                    selected,
                                    pv_standards::HeadStandardType::THA | pv_standards::HeadStandardType::THB
                                ),
                                SphericalHeadKind::SphericalCap => selected == pv_standards::HeadStandardType::SDH,
                            }
                        });
                        if !selected_type_matches_geometry {
                            *head_type = head_kind.code().to_string();
                        }
                        let selected_type = pv_standards::HeadStandardType::from_code(head_type);
                        let std_head = selected_type.and_then(|selected| {
                            StandardsCatalog::find_head_by_type(selected, dn_u32)
                        });
                        if std_key_changed {
                            match *head_kind {
                                SphericalHeadKind::Hemispherical => {
                                    *crown_radius_mm = *di_mm * 0.5;
                                    *knuckle_radius_mm = 0.0;
                                    *straight_flange_mm = std_head.map(|h| h.straight_flange_h).unwrap_or(0.0);
                                }
                                SphericalHeadKind::Torispherical => {
                                    if *head_type == "THA" {
                                        *crown_radius_mm = *di_mm * 0.9;
                                        *knuckle_radius_mm = *di_mm * 0.1;
                                        *straight_flange_mm = std_head
                                            .map(|h| h.straight_flange_h)
                                            .unwrap_or(40.0);
                                    }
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

                        let canvas =
                            diagrams::diagram_zoom_canvas(ui, "spherical_head_zoom", 230.0, 200.0);
                        diagrams::draw_spherical_dished_head_diagram(
                            canvas.painter(),
                            canvas.rect(),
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
                    let selected_type = pv_standards::HeadStandardType::from_code(head_type);
                    let std_head = selected_type.and_then(|selected| {
                        StandardsCatalog::find_head_by_type(selected, dn_u32)
                    });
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
                    } else if matches!(
                        selected_type,
                        Some(pv_standards::HeadStandardType::THB)
                    ) {
                        ui.colored_label(
                            Color32::from_rgb(196, 108, 16),
                            "THB 以外径为基准，当前按图输入尺寸列示，未套用 THA 标准行。",
                        );
                    }
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(2))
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
                extra_cmds.push(EngineCommand::SetMainPartExtraMeta {
                    node_id: edit_id.unwrap_or(0),
                    meta: pv_model::MainPartExtraMeta {
                        head_type: head_type.clone(),
                        ..Default::default()
                    },
                });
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
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let sdh_kind = MainComponentKind::SphericalDishedHead {
                head_kind: *head_kind,
                inner_diameter_mm: *di_mm,
                thickness_mm: *thickness_mm,
                crown_radius_mm: *crown_radius_mm,
                knuckle_radius_mm: *knuckle_radius_mm,
                straight_flange_mm: *straight_flange_mm,
                flipped: *flipped,
                standard: standard.clone(),
            };
            let sdh_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                (*head_kind as u8).hash(h);
                di_mm.to_bits().hash(h);
                thickness_mm.to_bits().hash(h);
                crown_radius_mm.to_bits().hash(h);
                knuckle_radius_mm.to_bits().hash(h);
                straight_flange_mm.to_bits().hash(h);
                flipped.hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "spherical_dished_head_param",
                sdh_hash,
                *edit_id,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: sdh_kind.clone(),
                },
                || EngineCommand::AppendMainComponent {
                    assembly_index: active_ap_idx,
                    name: name.clone(),
                    material: material.clone(),
                    kind: sdh_kind.clone(),
                    visual: PartVisual::rgb(78, 158, 224),
                },
            );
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
            let is_edit = edit_id.is_some();
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "expansion_joint_param",
                "金属波纹膨胀节 · GB/T 16749-2018",
                [720.0, 480.0],
                &mut keep_open,
                |ui| {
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
                            && ui.small_button("按国标同步尺寸").clicked()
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
                            ui.label("名称:");
                            ui.add(egui::TextEdit::singleline(name).desired_width(96.0));
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "exp_mat", material, shell_mat.as_deref(), 82.0);
                            ui.end_row();
                            ui.label("公称内径 Di(mm):");
                            ui.add(egui::DragValue::new(di_mm).range(200.0..=6000.0).speed(10.0));
                            ui.end_row();
                            ui.label("接管壁厚 δn(mm):");
                            ui.add(egui::DragValue::new(thickness_mm).range(3.0..=50.0).speed(0.5));
                            ui.end_row();
                            ui.label("总长 L(mm):");
                            ui.add(egui::DragValue::new(length_mm).range(200.0..=3000.0).speed(10.0));
                            ui.end_row();
                            ui.label("波数:");
                            ui.add(egui::DragValue::new(wave_count).range(1..=16));
                            ui.end_row();
                            ui.label("层数:");
                            ui.add(egui::DragValue::new(ply_count).range(1..=4));
                            ui.end_row();
                            ui.label("波高 (mm):");
                            ui.add(egui::DragValue::new(wave_height_mm).range(15.0..=160.0));
                            ui.end_row();
                            ui.label("波距 (mm):");
                            ui.add(egui::DragValue::new(wave_pitch_mm).range(20.0..=180.0));
                            ui.end_row();
                        });
                        let canvas = diagrams::diagram_zoom_canvas(
                            ui,
                            "expansion_joint_zoom",
                            230.0,
                            168.0,
                        );
                        diagrams::draw_expansion_joint_diagram(
                            canvas.painter(),
                            canvas.rect(),
                            *di_mm,
                            *length_mm,
                            *wave_count,
                            *wave_height_mm,
                            *wave_pitch_mm,
                            *ply_count,
                        );
                    });
                    ui.label(RichText::new(format!("依据 {standard}：波段总长 {bellows_len:.0} mm | 波纹展开长 {developed_len:.0} mm | 参考轴向补偿 ±{est_axial_comp_mm:.1} mm")).size(11.0).color(theme::ACCENT_DARK));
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
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let ej_kind = MainComponentKind::ExpansionJoint {
                inner_diameter_mm: *di_mm,
                thickness_mm: *thickness_mm,
                length_mm: *length_mm,
                wave_count: *wave_count,
                wave_height_mm: *wave_height_mm,
                wave_pitch_mm: *wave_pitch_mm,
                ply_count: *ply_count,
                standard: standard.clone(),
            };
            let ej_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                di_mm.to_bits().hash(h);
                thickness_mm.to_bits().hash(h);
                length_mm.to_bits().hash(h);
                wave_count.hash(h);
                wave_height_mm.to_bits().hash(h);
                wave_pitch_mm.to_bits().hash(h);
                ply_count.hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "expansion_joint_param",
                ej_hash,
                *edit_id,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: ej_kind.clone(),
                },
                || EngineCommand::AppendMainComponent {
                    assembly_index: active_ap_idx,
                    name: name.clone(),
                    material: material.clone(),
                    kind: ej_kind.clone(),
                    visual: PartVisual::rgb(228, 138, 42),
                },
            );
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
                app.dialogs.active_dialog_initial_tab.take(),
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
            }
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let skirt_kind = MainComponentKind::Skirt {
                top_diameter_mm: *top_diameter_mm,
                bottom_diameter_mm: *bottom_diameter_mm,
                thickness_mm: *thickness_mm,
                height_mm: *height_mm,
                overlap_bottom_head: *overlap_bottom_head,
                base_ring_od_mm: *base_ring_od_mm,
                base_ring_thickness_mm: *base_ring_thickness_mm,
                anchor_bolt_count: *anchor_bolt_count,
                anchor_bolt_size: anchor_bolt_size.clone(),
                anchor_bolt_circle_mm: *anchor_bolt_circle_mm,
                chair_spec: chair_spec.clone(),
            };
            let skirt_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                top_diameter_mm.to_bits().hash(h);
                bottom_diameter_mm.to_bits().hash(h);
                thickness_mm.to_bits().hash(h);
                height_mm.to_bits().hash(h);
                overlap_bottom_head.hash(h);
                base_ring_od_mm.to_bits().hash(h);
                base_ring_thickness_mm.to_bits().hash(h);
                anchor_bolt_count.hash(h);
                anchor_bolt_size.hash(h);
                anchor_bolt_circle_mm.to_bits().hash(h);
                chair_spec.rib_height_mm.to_bits().hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "skirt_param",
                skirt_hash,
                *edit_id,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: skirt_kind.clone(),
                },
                || EngineCommand::AppendMainComponent {
                    assembly_index: active_ap_idx,
                    name: name.clone(),
                    material: material.clone(),
                    kind: skirt_kind.clone(),
                    visual: PartVisual::rgb(112, 148, 186),
                },
            );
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
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let gasket_kind = MainComponentKind::Gasket {
                inner_diameter_mm: *inner_diameter_mm,
                outer_diameter_mm: (*outer_diameter_mm).max(*inner_diameter_mm + 10.0),
                thickness_mm: *thickness_mm,
                radial_expand_mm: *radial_expand_mm,
            };
            let gasket_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                inner_diameter_mm.to_bits().hash(h);
                outer_diameter_mm.to_bits().hash(h);
                thickness_mm.to_bits().hash(h);
                radial_expand_mm.to_bits().hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "gasket_param",
                gasket_hash,
                *edit_id,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: gasket_kind.clone(),
                },
                || EngineCommand::AppendMainComponent {
                    assembly_index: active_ap_idx,
                    name: name.clone(),
                    material: material.clone(),
                    kind: gasket_kind.clone(),
                    visual: PartVisual::rgb(228, 76, 112),
                },
            );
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
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let ts_kind = MainComponentKind::Tubesheet {
                outer_diameter_mm: *outer_diameter_mm,
                thickness_mm: *thickness_mm,
                tube_od_mm: *tube_od_mm,
                tube_pitch_mm: *tube_pitch_mm,
                hole_count: *hole_count,
            };
            let ts_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                outer_diameter_mm.to_bits().hash(h);
                thickness_mm.to_bits().hash(h);
                tube_od_mm.to_bits().hash(h);
                tube_pitch_mm.to_bits().hash(h);
                hole_count.hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "tubesheet_param",
                ts_hash,
                *edit_id,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: ts_kind.clone(),
                },
                || EngineCommand::AppendMainComponent {
                    assembly_index: active_ap_idx,
                    name: name.clone(),
                    material: material.clone(),
                    kind: ts_kind.clone(),
                    visual: PartVisual::rgb(212, 54, 98),
                },
            );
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
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let fc_kind = MainComponentKind::FlatCover {
                outer_diameter_mm: *outer_diameter_mm,
                thickness_mm: *thickness_mm,
            };
            let fc_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                outer_diameter_mm.to_bits().hash(h);
                thickness_mm.to_bits().hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "flat_cover_param",
                fc_hash,
                *edit_id,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: fc_kind.clone(),
                },
                || EngineCommand::AppendMainComponent {
                    assembly_index: active_ap_idx,
                    name: name.clone(),
                    material: material.clone(),
                    kind: fc_kind.clone(),
                    visual: PartVisual::rgb(138, 158, 186),
                },
            );
        }
        ActiveDialog::SphereShell {
            edit_id,
            name,
            material,
            inner_diameter_mm,
            thickness_mm,
            petal_bands,
        } => {
            let is_edit = edit_id.is_some();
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
            let can_confirm_cell = std::cell::Cell::new(true);

            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "sphere_shell_param",
                "球形储罐球壳 · GB/T 12337-2014",
                [720.0, 415.0],
                &mut keep_open,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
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
                                        ui.label("球壳内径 Di(mm):");
                                        ui.vertical(|ui| {
                                            ui.add(egui::DragValue::new(inner_diameter_mm).range(2000.0..=30000.0).speed(50.0));
                                            gh_quick_picks_row(ui, |ui| {
                                                for d in [6000.0, 9200.0, 12300.0, 15700.0] {
                                                    if ui.selectable_label((*inner_diameter_mm - d).abs() < 5.0, format!("{d:.0}")).clicked() {
                                                        *inner_diameter_mm = d;
                                                    }
                                                }
                                            });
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
                                        ui.vertical(|ui| {
                                            ui.add(egui::DragValue::new(petal_bands).range(3..=9));
                                            gh_quick_picks_row(ui, |ui| {
                                                for b in [3_u32, 5, 7] {
                                                    if ui.selectable_label(*petal_bands == b, format!("{b}带")).clicked() {
                                                        *petal_bands = b;
                                                    }
                                                }
                                            });
                                        });
                                        ui.end_row();
                                    });
                                // 材料卡放 Grid 外的垂直行：卡内 set_min_width(可用宽) 一旦
                                // 落在 Grid 末列会跟随窗口宽度逐帧放大，把浮窗顶到屏幕钳位
                                render_material_mech_card(ui, material, *thickness_mm, design_t);
                            });
                        });
                        let canvas =
                            diagrams::diagram_zoom_canvas(ui, "sphere_shell_zoom", 230.0, 200.0);
                        diagrams::draw_sphere_shell_diagram(
                            canvas.painter(),
                            canvas.rect(),
                            *inner_diameter_mm,
                            *thickness_mm,
                            *petal_bands,
                        );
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
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &warnings));
                },
                |ui| dialog_footer_checked_buttons_ui(ui, is_edit, false, "确定", can_confirm_cell.get()),
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
            ) {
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
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let sp_kind = MainComponentKind::SphereShell {
                inner_diameter_mm: *inner_diameter_mm,
                thickness_mm: *thickness_mm,
                petal_bands: *petal_bands,
            };
            let sp_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                inner_diameter_mm.to_bits().hash(h);
                thickness_mm.to_bits().hash(h);
                petal_bands.hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "sphere_shell_param",
                sp_hash,
                *edit_id,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: sp_kind.clone(),
                },
                || EngineCommand::AppendMainComponent {
                    assembly_index: active_ap_idx,
                    name: name.clone(),
                    material: material.clone(),
                    kind: sp_kind.clone(),
                    visual: PartVisual::rgb(78, 168, 224),
                },
            );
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
            let is_edit = edit_id.is_some();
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
            let can_confirm_cell = std::cell::Cell::new(true);

            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "tank_bottom_param",
                "立式常压储罐底板 · GB 50341-2014",
                [720.0, 415.0],
                &mut keep_open,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(
                                ui,
                                "罐底板几何参数（中幅板 + 边缘弓形板）",
                                |ui| {
                                    Grid::new("tank_bottom_form")
                                        .num_columns(2)
                                        .spacing([8.0, 5.0])
                                        .show(ui, |ui| {
                                            ui.label("名称:").on_hover_text(
                                                "元件名称;编辑时保留原位号,新建默认按型式带出",
                                            );
                                            ui.text_edit_singleline(name);
                                            ui.end_row();
                                            ui.label("底板材料:");
                                            material_picker_ui(
                                                ui,
                                                "tank_bot_mat",
                                                material,
                                                shell_mat.as_deref(),
                                                140.0,
                                            );
                                            ui.end_row();
                                            ui.label("罐底外径 D(mm):");
                                            ui.add(
                                                egui::DragValue::new(diameter_mm)
                                                    .range(1500.0..=60000.0)
                                                    .speed(50.0),
                                            );
                                            ui.end_row();
                                            ui.label("中幅板厚(mm):");
                                            ui.add(
                                                egui::DragValue::new(plate_thickness_mm)
                                                    .range(5.0..=30.0)
                                                    .speed(0.5),
                                            );
                                            ui.end_row();
                                            ui.label("边缘板厚(mm):");
                                            ui.add(
                                                egui::DragValue::new(annular_ring_thickness_mm)
                                                    .range(6.0..=36.0)
                                                    .speed(0.5),
                                            );
                                            ui.end_row();
                                            ui.label("罐底中心坡度:");
                                            ui.horizontal(|ui| {
                                                ui.add(
                                                    egui::DragValue::new(slope_ratio)
                                                        .range(0.0..=0.05)
                                                        .speed(0.002),
                                                );
                                                for (lbl, s) in
                                                    [("平底", 0.0), ("1.5%", 0.015), ("2%", 0.02)]
                                                {
                                                    if ui
                                                        .selectable_label(
                                                            (*slope_ratio - s).abs() < 0.001,
                                                            lbl,
                                                        )
                                                        .clicked()
                                                    {
                                                        *slope_ratio = s;
                                                    }
                                                }
                                            });
                                            ui.end_row();
                                        });
                                },
                            );
                        });
                        let canvas =
                            diagrams::diagram_zoom_canvas(ui, "tank_bottom_zoom", 230.0, 170.0);
                        diagrams::draw_tank_bottom_diagram(
                            canvas.painter(),
                            canvas.rect(),
                            *diameter_mm,
                            *plate_thickness_mm,
                            *annular_ring_thickness_mm,
                            *slope_ratio,
                        );
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(
                        ui,
                        "GB 50341 罐底摘要",
                        &[
                            ("底板面积", format!("{total_area:.1} m²"), false),
                            ("中心隆起", format!("{center_rise_mm:.0} mm"), false),
                            ("理论净重", format!("{mass_kg:.0} kg"), true),
                        ],
                    );
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    let mut warnings = Vec::new();
                    if *annular_ring_thickness_mm < *plate_thickness_mm {
                        warnings.push("边缘板厚度通常应不小于中幅板厚度（GB 50341）".to_string());
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &warnings));
                },
                |ui| {
                    dialog_footer_checked_buttons_ui(
                        ui,
                        is_edit,
                        false,
                        "确定",
                        can_confirm_cell.get(),
                    )
                },
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
            ) {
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
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let tb_kind = MainComponentKind::TankBottom {
                diameter_mm: *diameter_mm,
                plate_thickness_mm: *plate_thickness_mm,
                annular_ring_thickness_mm: *annular_ring_thickness_mm,
                slope_ratio: *slope_ratio,
            };
            let tb_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                diameter_mm.to_bits().hash(h);
                plate_thickness_mm.to_bits().hash(h);
                annular_ring_thickness_mm.to_bits().hash(h);
                slope_ratio.to_bits().hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "tank_bottom_param",
                tb_hash,
                *edit_id,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: tb_kind.clone(),
                },
                || EngineCommand::AppendMainComponent {
                    assembly_index: active_ap_idx,
                    name: name.clone(),
                    material: material.clone(),
                    kind: tb_kind.clone(),
                    visual: PartVisual::rgb(138, 152, 168),
                },
            );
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
            let is_edit = edit_id.is_some();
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
            let can_confirm_cell = std::cell::Cell::new(true);

            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "tank_roof_param",
                "立式常压储罐顶盖 · GB 50341-2014（自支撑拱顶 / 锥顶）",
                [720.0, 415.0],
                &mut keep_open,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "罐顶型式与几何参数", |ui| {
                                Grid::new("tank_roof_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("罐顶型式:");
                                        ui.horizontal(|ui| {
                                            ui.radio_value(
                                                roof_kind,
                                                TankRoofKind::Dome,
                                                "自支撑拱顶",
                                            );
                                            ui.radio_value(
                                                roof_kind,
                                                TankRoofKind::Cone,
                                                "自支撑锥顶",
                                            );
                                        });
                                        ui.end_row();
                                        ui.label("名称:").on_hover_text(
                                            "按罐顶型式带出「自支撑拱顶/锥顶」,可改",
                                        );
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("顶板材料:");
                                        material_picker_ui(
                                            ui,
                                            "tank_roof_mat",
                                            material,
                                            shell_mat.as_deref(),
                                            140.0,
                                        );
                                        ui.end_row();
                                        ui.label("罐顶内径 D(mm):");
                                        ui.add(
                                            egui::DragValue::new(diameter_mm)
                                                .range(1500.0..=60000.0)
                                                .speed(50.0),
                                        );
                                        ui.end_row();
                                        ui.label("顶板壁厚 δ(mm):");
                                        ui.add(
                                            egui::DragValue::new(thickness_mm)
                                                .range(4.5..=24.0)
                                                .speed(0.5),
                                        );
                                        ui.end_row();
                                        ui.label("拱高 / 锥高 H(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(rise_height_mm)
                                                    .range(150.0..=10000.0)
                                                    .speed(25.0),
                                            );
                                            if ui
                                                .small_button(format!("推荐({rec_rise:.0})"))
                                                .clicked()
                                            {
                                                *rise_height_mm = rec_rise;
                                            }
                                        });
                                        ui.end_row();
                                    });
                            });
                        });
                        let canvas =
                            diagrams::diagram_zoom_canvas(ui, "tank_roof_zoom", 230.0, 175.0);
                        diagrams::draw_tank_roof_diagram(
                            canvas.painter(),
                            canvas.rect(),
                            *diameter_mm,
                            *thickness_mm,
                            *roof_kind == TankRoofKind::Cone,
                            *rise_height_mm,
                        );
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(
                        ui,
                        "GB 50341 罐顶摘要",
                        &[
                            ("顶盖面积", format!("{area_m2:.1} m²"), false),
                            ("顶盖容积", format!("{vol_m3:.1} m³"), false),
                            ("理论净重", format!("{mass_kg:.0} kg"), true),
                        ],
                    );
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    let mut warnings = Vec::new();
                    if *thickness_mm < 5.0 {
                        warnings.push("GB 50341 常规自支撑罐顶板厚一般不小于 5mm".to_string());
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &warnings));
                },
                |ui| {
                    dialog_footer_checked_buttons_ui(
                        ui,
                        is_edit,
                        false,
                        "确定",
                        can_confirm_cell.get(),
                    )
                },
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
            ) {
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
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let tr_kind = MainComponentKind::TankRoof {
                diameter_mm: *diameter_mm,
                thickness_mm: *thickness_mm,
                roof_kind: *roof_kind,
                rise_height_mm: *rise_height_mm,
            };
            let tr_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                diameter_mm.to_bits().hash(h);
                thickness_mm.to_bits().hash(h);
                (*roof_kind as u8).hash(h);
                rise_height_mm.to_bits().hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "tank_roof_param",
                tr_hash,
                *edit_id,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: tr_kind.clone(),
                },
                || EngineCommand::AppendMainComponent {
                    assembly_index: active_ap_idx,
                    name: name.clone(),
                    material: material.clone(),
                    kind: tr_kind.clone(),
                    visual: PartVisual::rgb(198, 212, 226),
                },
            );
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
