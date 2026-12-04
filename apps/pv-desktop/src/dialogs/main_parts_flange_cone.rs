//! 锥壳变径段与压力容器设备法兰三段式参数对话框（GB/T 150.3 + NB/T 47021~47023）

use super::*;
use crate::dialog_helpers::{
    StandardDrivenHeaderState, TypeDiagramParams, gh_conformance_banner_ui, gh_validation_banner,
    override_banner_ui, render_material_mech_card, render_standard_driven_header,
    spec_field_row_ui, spec_form_align_standard, spec_form_notes_save, spec_form_session,
    spec_param_form_ui, type_picker_button_ui, vessel_flange_type_options,
};
use pv_standards::{
    StandardConformance, VesselFlangeActual, VesselFlangeCurrentValues, VesselFlangeDetailDerived,
    VesselFlangeType, check_vessel_flange_conformance, vessel_flange_full_field_spec_group,
};

/// 由弹窗层既有细部派生结果构造 pv-standards 细部载荷
fn flange_detail_derived(d: &VesselFlangeDetailDefaults) -> VesselFlangeDetailDerived {
    VesselFlangeDetailDerived {
        ring_thickness_mm: d.ring_thickness_mm,
        neck_height_h2_mm: d.neck_height_h2_mm,
        straight_height_h1_mm: d.straight_height_h1_mm,
        fillet_r_mm: d.fillet_r_mm,
        facing_d_mm: d.facing_d_mm,
        facing_f1_mm: d.facing_f1_mm,
        facing_f2_mm: d.facing_f2_mm,
        facing_f3_mm: d.facing_f3_mm,
        stud_length_mm: d.stud_length_mm,
    }
}

/// 设备法兰 13 项联动字段当前真实值载荷（骨架播种与显式同步共用）
struct FlangeFieldRefs {
    do_mm: f64,
    height_mm: f64,
    bolt_count: u32,
    bolt_dia_mm: f64,
    ring_thickness_mm: f64,
    neck_height_h2_mm: f64,
    straight_height_h1_mm: f64,
    fillet_r_mm: f64,
    facing_d_mm: f64,
    facing_f1_mm: f64,
    facing_f2_mm: f64,
    facing_f3_mm: f64,
    stud_length_mm: f64,
}

/// 载荷 → 骨架播种表（字段编码 → 当前值）
fn flange_seed_pairs(r: &FlangeFieldRefs) -> Vec<(&'static str, f64)> {
    vec![
        ("do_mm", r.do_mm),
        ("height_mm", r.height_mm),
        ("bolt_count", f64::from(r.bolt_count)),
        ("bolt_dia_mm", r.bolt_dia_mm),
        ("ring_thickness_mm", r.ring_thickness_mm),
        ("neck_height_h2_mm", r.neck_height_h2_mm),
        ("straight_height_h1_mm", r.straight_height_h1_mm),
        ("fillet_r_mm", r.fillet_r_mm),
        ("facing_d_mm", r.facing_d_mm),
        ("facing_f1_mm", r.facing_f1_mm),
        ("facing_f2_mm", r.facing_f2_mm),
        ("facing_f3_mm", r.facing_f3_mm),
        ("stud_length_mm", r.stud_length_mm),
    ]
}

/// 载荷 → 显式同步时需解除覆盖标记的字段编码表
const FLANGE_FIELD_CODES: [&str; 13] = [
    "do_mm",
    "height_mm",
    "bolt_count",
    "bolt_dia_mm",
    "ring_thickness_mm",
    "neck_height_h2_mm",
    "straight_height_h1_mm",
    "fillet_r_mm",
    "facing_d_mm",
    "facing_f1_mm",
    "facing_f2_mm",
    "facing_f3_mm",
    "stud_length_mm",
];

/// 对话框共用非标 / 偏离标准警告条（委托通用 [`crate::dialog_helpers::gh_conformance_banner_ui`]）
pub(super) fn render_dialog_conformance_banner(ui: &mut egui::Ui, status: &StandardConformance) {
    gh_conformance_banner_ui(ui, status);
}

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
            cone_kind,
            r1_mm,
            r2_mm,
            h1_mm,
            h2_mm,
            eccentric_azimuth_deg,
            flipped,
        } => {
            let cone_ui_id = egui::Id::NULL.with("pv_cone_gh_ui");
            let mut cone_tab = ctx
                .data_mut(|d| d.get_temp::<usize>(cone_ui_id))
                .unwrap_or(0);
            let cone_mode_id = egui::Id::NULL.with("pv_cone_calc_mode_ui");
            // 0 = 已知总长 H 求半顶角 α；1 = 已知半顶角 α 求总长 H
            let mut cone_calc_mode = ctx
                .data_mut(|d| d.get_temp::<u8>(cone_mode_id))
                .unwrap_or(0);
            let cone_alpha_id = egui::Id::NULL.with("pv_cone_locked_alpha_ui");
            let mut locked_alpha_deg = ctx
                .data_mut(|d| d.get_temp::<f64>(cone_alpha_id))
                .unwrap_or_else(|| {
                    (0.5 * (*d1_mm - *d2_mm).abs())
                        .atan2((*length_mm).max(1.0))
                        .to_degrees()
                        .clamp(5.0, 60.0)
                });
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

            let is_edit = edit_id.is_some();
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "cone_param",
                "锥壳变径段 (GB/T 150.3-2024)",
                [670.0, 520.0],
                &mut keep_open,
                |ui| {
                    gh_tab_bar(ui, &mut cone_tab, &["几何信息", "折边与材料规范"]);

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            if cone_tab == 0 {
                                gh_group_box(ui, "锥壳类型与几何尺寸", |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        for lbl in ["正锥", "偏心锥", "偏心带折边", "单折边", "双折边"] {
                                            ui.radio_value(cone_kind, lbl.to_string(), lbl);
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
                                            if ui.small_button("⇄ 反向").on_hover_text("对调锥壳起点与终点内径 (d1↔d2) 并同步翻转标志").clicked() {
                                                std::mem::swap(d1_mm, d2_mm);
                                                *flipped = !*flipped;
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("朝向翻转:");
                                        if ui.checkbox(flipped, "上下翻转（大/小端对调）").changed() {
                                            std::mem::swap(d1_mm, d2_mm);
                                        }
                                        ui.end_row();
                                        let is_eccentric = cone_kind.contains("偏心");
                                        ui.label("偏心方位角 θ(°):");
                                        ui.horizontal_wrapped(|ui| {
                                            ui.add_enabled(
                                                is_eccentric,
                                                egui::DragValue::new(eccentric_azimuth_deg)
                                                    .range(0.0..=360.0)
                                                    .speed(5.0)
                                                    .suffix("°"),
                                            );
                                            for deg in [0.0_f64, 90.0, 180.0, 270.0] {
                                                let active = is_eccentric && (*eccentric_azimuth_deg - deg).abs() < 0.5;
                                                if ui.add_enabled(is_eccentric, egui::Button::selectable(active, format!("{deg:.0}°"))).clicked() {
                                                    *eccentric_azimuth_deg = deg;
                                                }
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
                                gh_group_box(ui, "材料信息与折边过渡（GB/T 150.3）", |ui| {
                                    Grid::new("cone_mat_tab").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                        ui.label("材料牌号:");
                                        material_picker_ui(ui, "cone_mat", material, shell_mat.as_deref(), 135.0);
                                        ui.end_row();
                                        ui.label("小端/大端折边 r1/r2:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(r1_mm).range(0.0..=500.0).speed(5.0).suffix("mm"));
                                            ui.label("/");
                                            ui.add(egui::DragValue::new(r2_mm).range(0.0..=500.0).speed(5.0).suffix("mm"));
                                        });
                                        ui.end_row();
                                        ui.label("直边高 h1 / h2:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(h1_mm).range(0.0..=200.0).speed(5.0).suffix("mm"));
                                            ui.label("/");
                                            ui.add(egui::DragValue::new(h2_mm).range(0.0..=200.0).speed(5.0).suffix("mm"));
                                        });
                                        ui.end_row();
                                        ui.label("推荐大端折边 R:");
                                        ui.label(format!("{:.0} mm (≥0.1D 且 ≥3δn)", (cone_d_max * 0.1).max(3.0 * *thickness_mm)));
                                        ui.end_row();
                                    });
                                    ui.add_space(4.0);
                                    render_material_mech_card(ui, material, *thickness_mm, design_t);
                                });
                            }
                        });
                        ui.vertical(|ui| {
                            ui.set_width(240.0);
                            let cone_sheet_id = egui::Id::NULL
                                .with(("pv_dlg_sheet_cone", edit_id.unwrap_or(0)));
                            let mut show_std_sheet = false;
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("图示 ({cone_kind})"))
                                        .size(10.5)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        show_std_sheet =
                                            dialog_sheet_toggle_ui(ui, ctx, cone_sheet_id);
                                    },
                                );
                            });
                            if show_std_sheet {
                                let tab_uid = app.engine.current().map_or(0, |t| t.tab_uid);
                                let params_hash = sheet_params_hash(|h| {
                                    use std::hash::Hash;
                                    d1_mm.to_bits().hash(h);
                                    d2_mm.to_bits().hash(h);
                                    length_mm.to_bits().hash(h);
                                    thickness_mm.to_bits().hash(h);
                                    material.hash(h);
                                });
                                render_dialog_sheet_preview(
                                    ui,
                                    ctx,
                                    &DialogSheetPreviewSpec {
                                        cache_id: cone_sheet_id,
                                        tab_uid,
                                        params_hash,
                                        view_kind: crate::dialog_helpers::extra_view_kind::CONE,
                                        desired_size: Vec2::new(240.0, 180.0),
                                        enlarged_title: "锥壳参数化国标工程图纸",
                                    },
                                    || {
                                        crate::dialog_helpers::build_cone_dialog_sheet(
                                            *d1_mm,
                                            *d2_mm,
                                            *length_mm,
                                            *thickness_mm,
                                            material,
                                        )
                                    },
                                );
                            } else {
                                let canvas =
                                    diagrams::diagram_zoom_canvas(ui, "cone_zoom", 240.0, 180.0);
                                diagrams::draw_cone_diagram(
                                    canvas.painter(),
                                    canvas.rect(),
                                    *d1_mm,
                                    *d2_mm,
                                    *thickness_mm,
                                    *length_mm,
                                );
                            }
                        });
                    });
                    ui.add_space(4.0);
                    let cone_rho = exact_gb150_material(material, *thickness_mm, design_t).density_kg_m3;
                    let cone_cg_z = if *d1_mm + *d2_mm > 1e-6 {
                        *length_mm * (*d1_mm + 2.0 * *d2_mm) / (3.0 * (*d1_mm + *d2_mm))
                    } else {
                        *length_mm * 0.5
                    };
                    crate::dialog_helpers::cad_result_card(ui, "查询结果 (GB/T 150.3)", |ui| {
                        let ecc_lbl = if cone_kind.contains("偏心") {
                            format!(" | 偏心{:.0}°", *eccentric_azimuth_deg)
                        } else {
                            String::new()
                        };
                        let flip_lbl = if *flipped { " | 翻转" } else { "" };
                        ui.label(format!(
                            "类型：{cone_kind}{ecc_lbl}{flip_lbl} | 净重 {:.1} kg | 内容积 {:.3} m³ | 外面积 {:.2} m² | 质心 {:.1} mm | α={half_apex_deg:.1}°",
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
                let mut cone_meta = edit_id
                    .and_then(|id| app.engine.current().map(|t| t.doc.get_main_extra_meta(id)))
                    .unwrap_or_default();
                cone_meta.cone_kind = cone_kind.clone();
                cone_meta.cone_r1_mm = *r1_mm;
                cone_meta.cone_r2_mm = *r2_mm;
                cone_meta.cone_h1_mm = Some(*h1_mm);
                cone_meta.cone_h2_mm = Some(*h2_mm);
                cone_meta.cone_eccentric_azimuth_deg = cone_kind
                    .contains("偏心")
                    .then_some(eccentric_azimuth_deg.rem_euclid(360.0));
                cone_meta.cone_flipped = (*flipped).then_some(true);
                extra_cmds.push(EngineCommand::SetMainPartExtraMeta {
                    node_id: edit_id.unwrap_or(0),
                    meta: cone_meta,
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
            let cone_preview_kind = MainComponentKind::Cone {
                d1_mm: *d1_mm,
                d2_mm: *d2_mm,
                thickness_mm: *thickness_mm,
                length_mm: *length_mm,
            };
            let cone_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                d1_mm.to_bits().hash(h);
                d2_mm.to_bits().hash(h);
                thickness_mm.to_bits().hash(h);
                length_mm.to_bits().hash(h);
                cone_kind.hash(h);
                flipped.hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "cone_param",
                cone_hash,
                *edit_id,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: cone_preview_kind.clone(),
                },
                || EngineCommand::AppendMainComponent {
                    assembly_index: active_ap_idx,
                    name: name.clone(),
                    material: material.clone(),
                    kind: cone_preview_kind.clone(),
                    visual: PartVisual::rgba(198, 92, 205, 175),
                },
            );
            if !keep_open || close_clicked {
                ctx.data_mut(|d| {
                    d.remove_temp::<usize>(cone_ui_id);
                    d.remove_temp::<u8>(cone_mode_id);
                    d.remove_temp::<f64>(cone_alpha_id);
                });
                clear_dialog_sheet_preview(
                    ctx,
                    egui::Id::NULL.with(("pv_dlg_sheet_cone", edit_id.unwrap_or(0))),
                );
            } else {
                ctx.data_mut(|d| {
                    d.insert_temp(cone_ui_id, cone_tab);
                    d.insert_temp(cone_mode_id, cone_calc_mode);
                    d.insert_temp(cone_alpha_id, locked_alpha_deg);
                });
            }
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
            ring_thickness_mm,
            neck_height_h2_mm,
            straight_height_h1_mm,
            fillet_r_mm,
            facing_d_mm,
            facing_f1_mm,
            facing_f2_mm,
            facing_f3_mm,
            stud_length_mm,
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
            let is_edit = edit_id.is_some();
            let std_id = egui::Id::NULL.with(("pv_vessel_flange_std_hdr", edit_id.unwrap_or(0)));
            let default_vf_std = match *flange_type {
                VesselFlangeType::TypeAFlatWeld => "NB/T 47021-2012",
                VesselFlangeType::TypeBFlatWeld => "NB/T 47022-2012",
                VesselFlangeType::LongWeldNeck => "NB/T 47023-2012",
            };
            let init_vf = StandardsCatalog::find_vessel_flange(
                *flange_type,
                (*pn_mpa * 10.0).round() as u32,
                di_mm.round() as u32,
            );
            let init_vf_dev = check_vessel_flange_conformance(
                init_vf,
                VesselFlangeActual {
                    outer_diameter_mm: Some(*do_mm),
                    bolt_circle_mm: init_vf.map(|vf| vf.bolt_circle),
                    bolt_hole_dia_mm: init_vf.map(|vf| vf.bolt_hole_dia),
                    bolt_count: Some(*bolt_count),
                    thickness_c_mm: (*ring_thickness_mm > 0.0).then_some(*ring_thickness_mm),
                    total_height_h_mm: Some(*height_mm),
                    rf_dia_d_mm: (*facing_d_mm > 0.0).then_some(*facing_d_mm),
                    rf_height_f1_mm: (*facing_f1_mm > 0.0).then_some(*facing_f1_mm),
                },
                None,
            )
            .is_non_standard();
            let mut std_hdr = ctx
                .data_mut(|d| d.get_temp::<StandardDrivenHeaderState>(std_id))
                .unwrap_or_else(|| {
                    let mut s = StandardDrivenHeaderState::new(default_vf_std);
                    if is_edit && init_vf_dev {
                        s.lock_to_standard = false;
                    }
                    s
                });
            let btn_text = if !is_edit && *paired_with_gasket {
                "生成配对法兰+垫片组合"
            } else {
                "确定"
            };
            // —— ② 表驱动骨架：细部派生载荷 + 会话接入（加载状态/播种/联动标记由接入件托管） ——
            let spec_key = egui::Id::NULL.with(("pv_vf_spec_form", edit_id.unwrap_or(0)));
            let detail_d = flange_detail_derived(&vessel_flange_detail_defaults(
                *flange_type,
                *di_mm,
                *do_mm,
                *height_mm,
                facing,
                *pn_mpa,
                *gasket_thickness_mm,
                *bolt_dia_mm,
            ));
            let mut spec_group = vessel_flange_full_field_spec_group(
                *flange_type,
                (*pn_mpa * 10.0).round() as u32,
                di_mm.round() as u32,
                &VesselFlangeCurrentValues {
                    do_mm: *do_mm,
                    height_mm: *height_mm,
                    bolt_count: *bolt_count,
                    bolt_dia_mm: *bolt_dia_mm,
                },
                &detail_d,
            );
            let mut spec_form = spec_form_session(
                ctx,
                spec_key,
                None,
                &spec_group,
                &flange_seed_pairs(&FlangeFieldRefs {
                    do_mm: *do_mm,
                    height_mm: *height_mm,
                    bolt_count: *bolt_count,
                    bolt_dia_mm: *bolt_dia_mm,
                    ring_thickness_mm: *ring_thickness_mm,
                    neck_height_h2_mm: *neck_height_h2_mm,
                    straight_height_h1_mm: *straight_height_h1_mm,
                    fillet_r_mm: *fillet_r_mm,
                    facing_d_mm: *facing_d_mm,
                    facing_f1_mm: *facing_f1_mm,
                    facing_f2_mm: *facing_f2_mm,
                    facing_f3_mm: *facing_f3_mm,
                    stud_length_mm: *stud_length_mm,
                }),
            );
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "vessel_flange_param",
                "设备法兰与配对螺柱 (NB/T 47021~47023)",
                [720.0, 620.0],
                &mut keep_open,
                |ui| {
                    let mut std_key_changed = false;
                    let pn_bar_top = (*pn_mpa * 10.0).round() as u32;
                    let dn_u32_top = di_mm.round() as u32;
                    let std_vf_top = StandardsCatalog::find_vessel_flange(
                        *flange_type,
                        pn_bar_top,
                        dn_u32_top,
                    );
                    let hdr_out = render_standard_driven_header(
                        ui,
                        "eq_flange_std_hdr_cb",
                        "法兰",
                        &mut std_hdr,
                        std_vf_top.is_some(),
                    );
                    // ② 联动：标准头「按标准刷新 / 勾选锁定」与型式/PN/Di 变更统一由
                    // 骨架表单在下方联动刷新（未覆盖字段重取标准默认值，覆盖字段保持用户值）
                    let vf_conf = check_vessel_flange_conformance(
                        std_vf_top,
                        VesselFlangeActual {
                            outer_diameter_mm: Some(*do_mm),
                            bolt_circle_mm: std_vf_top.map(|vf| vf.bolt_circle),
                            bolt_hole_dia_mm: std_vf_top.map(|vf| vf.bolt_hole_dia),
                            bolt_count: Some(*bolt_count),
                            thickness_c_mm: (*ring_thickness_mm > 0.0).then_some(*ring_thickness_mm),
                            total_height_h_mm: Some(*height_mm),
                            rf_dia_d_mm: (*facing_d_mm > 0.0).then_some(*facing_d_mm),
                            rf_height_f1_mm: (*facing_f1_mm > 0.0).then_some(*facing_f1_mm),
                        },
                        None,
                    );
                    render_dialog_conformance_banner(ui, &vf_conf);
                    ui.add_space(3.0);
                    let lock_vf = std_hdr.lock_to_standard && std_vf_top.is_some();

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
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
                            // ③ 公共型式选择器：左列 NB/T 47021~47023 真源选项 + 右三视图示意图
                            ui.label("法兰标准型式:");
                            {
                                let tp_key = egui::Id::NULL.with(("pv_vf_type_picker", edit_id.unwrap_or(0)));
                                let pn_bar_tp = (*pn_mpa * 10.0).round() as u32;
                                let opts = vessel_flange_type_options(pn_bar_tp, di_mm.round() as u32);
                                let mut sel = flange_type.as_code().to_string();
                                let params = TypeDiagramParams {
                                    dn_mm: *di_mm,
                                    pn_mpa: *pn_mpa,
                                    facing: facing.clone(),
                                    flange_od_mm: *do_mm,
                                    bolt_circle_mm: std_vf_top.map_or((*di_mm + *do_mm) * 0.5, |vf| vf.bolt_circle),
                                    thickness_mm: *ring_thickness_mm,
                                    total_height_mm: *height_mm,
                                    bolt_count: *bolt_count,
                                    bolt_label: format!("M{:.0}", *bolt_dia_mm),
                                    stud_len_mm: *stud_length_mm,
                                    ..TypeDiagramParams::default()
                                };
                                if type_picker_button_ui(ui, tp_key, &opts, &mut sel, &params) {
                                    *flange_type = match sel.as_str() {
                                        "A" => VesselFlangeType::TypeAFlatWeld,
                                        "B" => VesselFlangeType::TypeBFlatWeld,
                                        _ => VesselFlangeType::LongWeldNeck,
                                    };
                                    std_key_changed = true;
                                }
                            }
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
                            // —— ② 联动刷新：型式/PN/Di 变更或标准头应用时重建规格组，
                            // 未覆盖（未被用户手动编辑）字段重取标准默认值，覆盖字段保持用户值 ——
                            if std_key_changed || hdr_out.standard_applied {
                                spec_group = vessel_flange_full_field_spec_group(
                                    *flange_type,
                                    (*pn_mpa * 10.0).round() as u32,
                                    di_mm.round() as u32,
                                    &VesselFlangeCurrentValues {
                                        do_mm: *do_mm,
                                        height_mm: *height_mm,
                                        bolt_count: *bolt_count,
                                        bolt_dia_mm: *bolt_dia_mm,
                                    },
                                    &flange_detail_derived(&vessel_flange_detail_defaults(
                                        *flange_type,
                                        *di_mm,
                                        *do_mm,
                                        *height_mm,
                                        facing,
                                        *pn_mpa,
                                        *gasket_thickness_mm,
                                        *bolt_dia_mm,
                                    )),
                                );
                                spec_form.apply_linkage_refresh(&spec_group);
                            }
                            let _ = spec_field_row_ui(ui, &spec_group, &mut spec_form, "do_mm", !lock_vf);
                            ui.end_row();
                            let _ = spec_field_row_ui(ui, &spec_group, &mut spec_form, "height_mm", !lock_vf);
                            ui.end_row();
                            let _ = spec_field_row_ui(ui, &spec_group, &mut spec_form, "bolt_count", !lock_vf);
                            ui.end_row();
                            let _ = spec_field_row_ui(ui, &spec_group, &mut spec_form, "bolt_dia_mm", !lock_vf);
                            ui.end_row();
                            ui.label("快捷算长:");
                            ui.horizontal(|ui| {
                                if ui.small_button("算长").on_hover_text("按 NB/T 47027-2012 依据 δ、垫片厚与衬里自动计算标准螺柱长").clicked() {
                                    let s = StandardsCatalog::calc_nbt47027_stud(
                                        spec_form.num("bolt_dia_mm").unwrap_or(*bolt_dia_mm),
                                        spec_form.num("ring_thickness_mm").unwrap_or(*ring_thickness_mm),
                                        *gasket_thickness_mm,
                                        lining_extra,
                                    );
                                    spec_form.values.set_num("stud_length_mm", s.standard_length_mm);
                                }
                                ui.label(
                                    RichText::new("以当前 δn / M 联动重算螺柱长 L")
                                        .size(10.2)
                                        .color(theme::TEXT_MUTED),
                                );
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
                                ui.checkbox(paired_with_gasket, "一键生成「法兰+垫片+配对法兰」")
                                    .on_hover_text(
                                        "标准垫片未命中 DN 时垫片外径按法兰径向比例近似（非标准值，BOM 按几何计算重计入）；命中标准时取 HG/T 原表尺寸。",
                                    );
                                ui.end_row();
                            }
                        });
                        egui::CollapsingHeader::new("标准细部尺寸 h1/h2/R/f1~f3/δ/d（切非标解锁）")
                            .id_salt("eq_flange_detail_collapse")
                            .default_open(false)
                            .show(ui, |ui| {
                                ui.add_enabled_ui(!lock_vf, |ui| {
                                    // ② 细部尺寸由骨架网格渲染（δ/h2/h1/R/d/f1/f2/f3），来源悬停可溯
                                    let mut detail_group = spec_group.clone();
                                    detail_group.fields.retain(|f| {
                                        matches!(
                                            f.code.as_str(),
                                            "ring_thickness_mm"
                                                | "neck_height_h2_mm"
                                                | "straight_height_h1_mm"
                                                | "fillet_r_mm"
                                                | "facing_d_mm"
                                                | "facing_f1_mm"
                                                | "facing_f2_mm"
                                                | "facing_f3_mm"
                                        )
                                    });
                                    let _ = spec_param_form_ui(ui, &detail_group, &mut spec_form, !lock_vf);
                                });
                                // 螺柱长 L 沿用基线语义不受锁定灰置约束（锁定态始终可编辑）——
                                // 必须在 add_enabled_ui 禁用块之外渲染：egui 外层禁用会压制内层 enabled=true
                                let _ = spec_field_row_ui(ui, &spec_group, &mut spec_form, "stud_length_mm", true);
                                ui.add_space(2.0);
                                ui.label(
                                    RichText::new(format!(
                                        "备注：{} 默认值联动 {} 原表，悬停字段名可查来源",
                                        spec_group.name, spec_group.standard_code
                                    ))
                                    .size(10.2)
                                    .color(theme::TEXT_MUTED),
                                );
                            });
                        });

                        let pn_bar_preview = (*pn_mpa * 10.0).round() as u32;
                        let dn_u32_preview = di_mm.round() as u32;
                        let std_vf_preview = StandardsCatalog::find_vessel_flange(
                            *flange_type,
                            pn_bar_preview,
                            dn_u32_preview,
                        );
                        // —— ② 骨架写回：联动/编辑结果落回弹窗真实字段（覆盖字段保持用户值） ——
                        *do_mm = spec_form.num("do_mm").unwrap_or(*do_mm);
                        *height_mm = spec_form.num("height_mm").unwrap_or(*height_mm);
                        *bolt_count = spec_form
                            .num("bolt_count")
                            .map_or(*bolt_count, |v| (v.round().max(8.0)) as u32);
                        *bolt_dia_mm = spec_form.num("bolt_dia_mm").unwrap_or(*bolt_dia_mm);
                        *ring_thickness_mm = spec_form
                            .num("ring_thickness_mm")
                            .unwrap_or(*ring_thickness_mm);
                        *neck_height_h2_mm = spec_form
                            .num("neck_height_h2_mm")
                            .unwrap_or(*neck_height_h2_mm);
                        *straight_height_h1_mm = spec_form
                            .num("straight_height_h1_mm")
                            .unwrap_or(*straight_height_h1_mm);
                        *fillet_r_mm = spec_form.num("fillet_r_mm").unwrap_or(*fillet_r_mm);
                        *facing_d_mm = spec_form.num("facing_d_mm").unwrap_or(*facing_d_mm);
                        *facing_f1_mm = spec_form.num("facing_f1_mm").unwrap_or(*facing_f1_mm);
                        *facing_f2_mm = spec_form.num("facing_f2_mm").unwrap_or(*facing_f2_mm);
                        *facing_f3_mm = spec_form.num("facing_f3_mm").unwrap_or(*facing_f3_mm);
                        *stud_length_mm = spec_form.num("stud_length_mm").unwrap_or(*stud_length_mm);
                        let ring_t_preview = (*ring_thickness_mm).max(12.0);
                        let stud_len_preview = (*stud_length_mm).max(40.0);
                        let vf_kind_code = match *flange_type {
                            VesselFlangeType::TypeAFlatWeld => "A",
                            VesselFlangeType::TypeBFlatWeld => "B",
                            VesselFlangeType::LongWeldNeck => "WN",
                        };
                        let vf_bcd_preview = std_vf_preview
                            .map(|vf| vf.bolt_circle)
                            .unwrap_or((*di_mm + *do_mm) * 0.5);
                        let vf_bolt_lbl = std_vf_preview
                            .map(|vf| vf.bolt_spec_label().to_string())
                            .unwrap_or_else(|| format!("M{:.0}", *bolt_dia_mm));
                        let sheet_cache_id =
                            egui::Id::NULL.with(("pv_dlg_sheet_vessel_flange", edit_id.unwrap_or(0)));
                        ui.vertical(|ui| {
                            ui.set_width(225.0);
                            let mut show_std_sheet = false;
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("图示").size(10.8).color(theme::TEXT_SECONDARY));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    show_std_sheet =
                                        dialog_sheet_toggle_ui(ui, ctx, sheet_cache_id);
                                });
                            });
                            if show_std_sheet {
                                let tab_uid = app.engine.current().map_or(0, |t| t.tab_uid);
                                let sheet_kind_code = match *flange_type {
                                    VesselFlangeType::TypeAFlatWeld => "A",
                                    VesselFlangeType::TypeBFlatWeld => "B",
                                    VesselFlangeType::LongWeldNeck => "C",
                                };
                                let std_code = std_vf_preview
                                    .map(|vf| vf.standard)
                                    .unwrap_or(match *flange_type {
                                        VesselFlangeType::TypeAFlatWeld => "NB/T 47021-2012",
                                        VesselFlangeType::TypeBFlatWeld => "NB/T 47022-2012",
                                        VesselFlangeType::LongWeldNeck => "NB/T 47023-2012",
                                    });
                                let params_hash = sheet_params_hash(|h| {
                                    use std::hash::Hash;
                                    sheet_kind_code.hash(h);
                                    facing.hash(h);
                                    di_mm.to_bits().hash(h);
                                    do_mm.to_bits().hash(h);
                                    vf_bcd_preview.to_bits().hash(h);
                                    ring_t_preview.to_bits().hash(h);
                                    height_mm.to_bits().hash(h);
                                    bolt_count.hash(h);
                                    vf_bolt_lbl.hash(h);
                                    stud_len_preview.to_bits().hash(h);
                                    std_code.hash(h);
                                });
                                render_dialog_sheet_preview(
                                    ui,
                                    ctx,
                                    &DialogSheetPreviewSpec {
                                        cache_id: sheet_cache_id,
                                        tab_uid,
                                        params_hash,
                                        view_kind: pv_ui_kit::canvas_2d::view_kind::VESSEL_FLANGE,
                                        desired_size: Vec2::new(225.0, 205.0),
                                        enlarged_title: "设备法兰国标图纸 (NB/T 47021~47023)",
                                    },
                                    || {
                                        pv_export::build_vessel_flange_sheet(
                                            &pv_export::VesselFlangeSheetParams {
                                                kind_code: sheet_kind_code,
                                                facing,
                                                di_mm: *di_mm,
                                                do_mm: *do_mm,
                                                bolt_circle_k_mm: vf_bcd_preview,
                                                thickness_c_mm: ring_t_preview,
                                                total_height_h_mm: *height_mm,
                                                bolt_count: *bolt_count,
                                                bolt_spec: &vf_bolt_lbl,
                                                stud_len_mm: stud_len_preview,
                                                standard: std_code,
                                            },
                                        )
                                    },
                                );
                            } else {
                                let canvas = diagrams::diagram_zoom_canvas(
                                    ui,
                                    "vessel_flange_zoom",
                                    225.0,
                                    205.0,
                                );
                                diagrams::draw_vessel_flange_detail_diagram(
                                    canvas.painter(),
                                    canvas.rect(),
                                    vf_kind_code,
                                    facing,
                                    *di_mm,
                                    *do_mm,
                                    vf_bcd_preview,
                                    ring_t_preview,
                                    *height_mm,
                                    *bolt_count,
                                    &vf_bolt_lbl,
                                    stud_len_preview,
                                );
                            }
                        });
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
                    let ring_t = (*ring_thickness_mm).max(12.0);
                    let stud = StandardsCatalog::calc_nbt47027_stud(
                        *bolt_dia_mm,
                        ring_t,
                        *gasket_thickness_mm,
                        lining_extra,
                    );
                    let grip_mm = stud.grip_length_mm;
                    let std_bolt_len = (*stud_length_mm).max(stud.standard_length_mm);
                    let one_side_protrusion = (std_bolt_len - grip_mm) * 0.5;

                    if let Some(vf) = exact_vf {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "✓ 匹配 {} ({}): D={:.0} K={:.0} {}-Φ{:.0} ({}) C={:.0} H={:.0} 突面d={:.0}×{:.0} | 理论单重≈{:.1}kg",
                                    vf.full_standard(),
                                    vf.pn_label(),
                                    vf.flange_od,
                                    vf.bolt_circle,
                                    vf.bolt_count,
                                    vf.bolt_hole_dia,
                                    vf.bolt_spec_label(),
                                    vf.thickness_c,
                                    vf.total_height_h,
                                    vf.rf_dia_d,
                                    vf.rf_height_f1,
                                    vf.estimated_mass_kg(),
                                ))
                                .size(11.0)
                                .color(theme::ACCENT_DARK),
                            );
                            if ui.small_button("按国标同步尺寸与螺柱").clicked() {
                                *do_mm = vf.flange_od;
                                *height_mm = vf.total_height_h;
                                *bolt_count = vf.bolt_count;
                                *bolt_dia_mm = vf.bolt_diameter_mm();
                                let details = vessel_flange_detail_defaults(
                                    *flange_type,
                                    *di_mm,
                                    *do_mm,
                                    *height_mm,
                                    facing,
                                    *pn_mpa,
                                    *gasket_thickness_mm,
                                    *bolt_dia_mm,
                                );
                                *ring_thickness_mm = details.ring_thickness_mm;
                                *neck_height_h2_mm = details.neck_height_h2_mm;
                                *straight_height_h1_mm = details.straight_height_h1_mm;
                                *fillet_r_mm = details.fillet_r_mm;
                                *facing_d_mm = details.facing_d_mm;
                                *facing_f1_mm = details.facing_f1_mm;
                                *facing_f2_mm = details.facing_f2_mm;
                                *facing_f3_mm = details.facing_f3_mm;
                                *stud_length_mm = details.stud_length_mm;
                                // 显式同步=回归标准：骨架表单镜像真实字段并解除全部覆盖标记
                                spec_form_align_standard(
                                    &mut spec_form,
                                    &flange_seed_pairs(&FlangeFieldRefs {
                                        do_mm: *do_mm,
                                        height_mm: *height_mm,
                                        bolt_count: *bolt_count,
                                        bolt_dia_mm: *bolt_dia_mm,
                                        ring_thickness_mm: *ring_thickness_mm,
                                        neck_height_h2_mm: *neck_height_h2_mm,
                                        straight_height_h1_mm: *straight_height_h1_mm,
                                        fillet_r_mm: *fillet_r_mm,
                                        facing_d_mm: *facing_d_mm,
                                        facing_f1_mm: *facing_f1_mm,
                                        facing_f2_mm: *facing_f2_mm,
                                        facing_f3_mm: *facing_f3_mm,
                                        stud_length_mm: *stud_length_mm,
                                    }),
                                    &FLANGE_FIELD_CODES,
                                );
                            }
                        });
                        if matches!(facing.as_str(), "MFM" | "FM" | "M" | "TG") {
                            let (d1, d2, d3, d4, f2, f3) = vf.mfm_tg_interface_dims();
                            ui.label(
                                RichText::new(format!(
                                    "  NB/T 47020 {facing} 密封面台阶：凸/榫外径 d1={d1:.1} 内径 d2={d2:.1} | 凹/槽外径 d3={d3:.1} 内径 d4={d4:.1} | 高 f2={f2:.1} 深 f3={f3:.1} mm"
                                ))
                                .size(10.5)
                                .color(theme::TEXT_SECONDARY),
                            );
                        }
                        let gasket_kind = if pn_bar <= 16 {
                            pv_standards::VesselGasketKind::NonMetallicSoft
                        } else {
                            pv_standards::VesselGasketKind::SpiralWound
                        };
                        if let Some(vg) = StandardsCatalog::find_vessel_gasket(gasket_kind, dn_u32, Some(pn_bar)) {
                            let kind_name = match vg.kind {
                                pv_standards::VesselGasketKind::NonMetallicSoft => "非金属软垫片",
                                pv_standards::VesselGasketKind::SpiralWound => "缠绕垫片",
                                pv_standards::VesselGasketKind::MetalJacketed => "金属包垫片",
                            };
                            ui.label(
                                RichText::new(format!(
                                    "  推荐配对垫片 ({})：内径 {:.0} / 外径 {:.0} / 厚 {:.1} mm ({kind_name})",
                                    vg.standard, vg.inner_dia_mm, vg.outer_dia_mm, vg.thickness_mm
                                ))
                                .size(10.5)
                                .color(theme::TEXT_SECONDARY),
                            );
                        }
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
                                let details = vessel_flange_detail_defaults(
                                    *flange_type,
                                    *di_mm,
                                    *do_mm,
                                    *height_mm,
                                    facing,
                                    *pn_mpa,
                                    *gasket_thickness_mm,
                                    *bolt_dia_mm,
                                );
                                *ring_thickness_mm = details.ring_thickness_mm;
                                *neck_height_h2_mm = details.neck_height_h2_mm;
                                *straight_height_h1_mm = details.straight_height_h1_mm;
                                *fillet_r_mm = details.fillet_r_mm;
                                *facing_d_mm = details.facing_d_mm;
                                *facing_f1_mm = details.facing_f1_mm;
                                *facing_f2_mm = details.facing_f2_mm;
                                *facing_f3_mm = details.facing_f3_mm;
                                *stud_length_mm = details.stud_length_mm;
                                // 切换国标=回归标准：骨架表单镜像真实字段并解除全部覆盖标记
                                spec_form_align_standard(
                                    &mut spec_form,
                                    &flange_seed_pairs(&FlangeFieldRefs {
                                        do_mm: *do_mm,
                                        height_mm: *height_mm,
                                        bolt_count: *bolt_count,
                                        bolt_dia_mm: *bolt_dia_mm,
                                        ring_thickness_mm: *ring_thickness_mm,
                                        neck_height_h2_mm: *neck_height_h2_mm,
                                        straight_height_h1_mm: *straight_height_h1_mm,
                                        fillet_r_mm: *fillet_r_mm,
                                        facing_d_mm: *facing_d_mm,
                                        facing_f1_mm: *facing_f1_mm,
                                        facing_f2_mm: *facing_f2_mm,
                                        facing_f3_mm: *facing_f3_mm,
                                        stud_length_mm: *stud_length_mm,
                                    }),
                                    &FLANGE_FIELD_CODES,
                                );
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
                        .corner_radius(CornerRadius::same(2))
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
                    // —— ④ 非标覆盖横幅：列出用户手动覆盖并偏离标准联动值的字段（纯前端反馈） ——
                    override_banner_ui(ui, &spec_group, &spec_form);
                    // —— ② 参数范围校验横幅 + 备注/状态持久化（共享收尾接入件） ——
                    let _ = gh_validation_banner(ui, &spec_group.validate(&spec_form.values), &[]);
                    spec_form_notes_save(ui, ctx, spec_key, &spec_group, &spec_form);
                },
                |ui| dialog_footer_buttons_ui(ui, is_edit, false, btn_text),
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
            ) {
                let dn_u32 = di_mm.round() as u32;
                let pn_bar = (*pn_mpa * 10.0).round() as u32;
                let exact_vf = StandardsCatalog::find_vessel_flange(*flange_type, pn_bar, dn_u32);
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
                                Some(pn_bar),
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
                                radial_expand_mm: 0.0,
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
                let flange_std_code = match flange_type {
                    VesselFlangeType::TypeAFlatWeld => "NB/T 47021-2012",
                    VesselFlangeType::TypeBFlatWeld => "NB/T 47022-2012",
                    VesselFlangeType::LongWeldNeck => "NB/T 47023-2012",
                };
                let flange_bcd = exact_vf
                    .map(|vf| vf.bolt_circle)
                    .unwrap_or((*di_mm + *do_mm) * 0.5);
                // E5：编辑态以既有侧表为基底（保留弹窗未管理的扩展字段，绝不静默覆写非空持久值），
                // 弹窗表单管理的法兰字段随当前值落库；侧表缺失时按表单值写入。
                // 本命令必须先于配对垫片/配对法兰的追加执行，否则 node_id=0 会命中最后追加的配对件。
                let mut flange_meta = edit_id
                    .and_then(|id| app.engine.current().map(|t| t.doc.get_main_extra_meta(id)))
                    .unwrap_or_default();
                flange_meta.flange_type_label = vessel_flange_type_label(*flange_type).to_string();
                flange_meta.flange_bcd_mm = flange_bcd;
                flange_meta.flange_bolt_spec = format!("M{bolt_dia_mm:.0}");
                flange_meta.flange_standard = flange_std_code.to_string();
                flange_meta.flange_bolt_dia_mm = (*bolt_dia_mm > 0.0).then_some(*bolt_dia_mm);
                flange_meta.flange_gasket_thickness_mm =
                    (*gasket_thickness_mm > 0.0).then_some(*gasket_thickness_mm);
                flange_meta.flange_paired_with_gasket = (*paired_with_gasket).then_some(true);
                flange_meta.flange_ring_thickness_mm =
                    (*ring_thickness_mm > 0.0).then_some(*ring_thickness_mm);
                flange_meta.flange_neck_height_h2_mm = Some(*neck_height_h2_mm);
                flange_meta.flange_straight_height_h1_mm = Some(*straight_height_h1_mm);
                flange_meta.flange_fillet_r_mm = Some(*fillet_r_mm);
                flange_meta.flange_facing_d_mm = (*facing_d_mm > 0.0).then_some(*facing_d_mm);
                flange_meta.flange_facing_f1_mm = Some(*facing_f1_mm);
                flange_meta.flange_facing_f2_mm = Some(*facing_f2_mm);
                flange_meta.flange_facing_f3_mm = Some(*facing_f3_mm);
                flange_meta.flange_stud_length_mm =
                    (*stud_length_mm > 0.0).then_some(*stud_length_mm);
                extra_cmds.push(EngineCommand::SetMainPartExtraMeta {
                    node_id: edit_id.unwrap_or(0),
                    meta: flange_meta,
                });
                if edit_id.is_none() && *paired_with_gasket {
                    // TODO(标准审核)：本闭包无设计压力上下文，暂传 None；接入压力后应传 Some(pn) 启用 max_pn 过滤
                    let (g_id, g_od) = if dn_u32 >= 300
                        && let Some(vg) = StandardsCatalog::find_vessel_gasket(
                            pv_standards::VesselGasketKind::SpiralWound,
                            dn_u32,
                            None,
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
                            radial_expand_mm: 0.0,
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
            let vf_preview_kind = MainComponentKind::EquipmentFlange {
                inner_diameter_mm: *di_mm,
                outer_diameter_mm: *do_mm,
                height_mm: *height_mm,
                bolt_count: *bolt_count,
                facing: facing.clone(),
                pn_mpa: *pn_mpa,
                flipped: *flipped,
            };
            let vf_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                di_mm.to_bits().hash(h);
                do_mm.to_bits().hash(h);
                height_mm.to_bits().hash(h);
                bolt_count.hash(h);
                facing.hash(h);
                pn_mpa.to_bits().hash(h);
                flipped.hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "vessel_flange_param",
                vf_hash,
                *edit_id,
                |id| EngineCommand::UpdateMainComponent {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: vf_preview_kind.clone(),
                },
                || EngineCommand::AppendMainComponent {
                    assembly_index: active_ap_idx,
                    name: name.clone(),
                    material: material.clone(),
                    kind: vf_preview_kind.clone(),
                    visual: PartVisual::rgb(112, 82, 214),
                },
            );
            if !keep_open || close_clicked {
                ctx.data_mut(|d| d.remove_temp::<StandardDrivenHeaderState>(std_id));
                clear_dialog_sheet_preview(
                    ctx,
                    egui::Id::NULL.with(("pv_dlg_sheet_vessel_flange", edit_id.unwrap_or(0))),
                );
            } else {
                ctx.data_mut(|d| d.insert_temp(std_id, std_hdr));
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
