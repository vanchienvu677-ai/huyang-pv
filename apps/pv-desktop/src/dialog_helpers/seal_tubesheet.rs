//! 法兰垫片与固定管板三段式参数弹窗（自 `skirt_and_parts` 纯搬运拆出，不改任何行为）
//!
//! 拆分原因：skirt_and_parts.rs 顶在行数棘轮基线（只降不升），垫片与管板整改
//! 需要落行空间；本文件为新文件（硬上限 1500）。

use super::skirt_and_parts::{load_dialog_std_hdr, render_conformance_banner};
use super::{DialogAction, StandardDrivenHeaderState, render_standard_driven_header};
#[cfg(test)]
use super::{
    DialogSheetPreviewSpec, build_tubesheet_dialog_sheet, clear_dialog_sheet_preview,
    dialog_sheet_toggle_ui, exact_gb150_material, extra_view_kind, gh_bottom_summary_bar,
    gh_form_left_column_width, gh_group_box, gh_validation_banner, material_picker_ui,
    render_dialog_sheet_preview, sheet_params_hash,
};
#[cfg(test)]
use egui::Vec2;
use egui::{Grid, RichText};
use pv_engine::EngineCommand;
use pv_model::{MainComponentKind, NodeId, PartVisual};
use pv_standards::{
    CLASS_SPIRAL_GASKET_STANDARDS, GASKET_STANDARDS, HUYANG_PTFE_GASKET_SPECS,
    KAMMPROFILE_GASKET_STANDARDS, RING_JOINT_GASKET_STANDARDS, StandardsCatalog,
    VESSEL_GASKET_STANDARDS, VesselGasketActual, VesselGasketKind, check_pipe_gasket_conformance,
    check_vessel_gasket_conformance, find_gasket_standard, find_huyang_ptfe_gasket,
};
#[cfg(test)]
use pv_standards::{DimDeviation, StandardConformance, find_gb151_tube_pitch};
use pv_ui_kit::{diagrams, theme};

/// 2. 垫片参数弹窗（对齐高惠 4.3e：支持「径向扩大」快速适配非标法兰）
#[allow(clippy::too_many_arguments)]
pub fn show_gasket_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    assembly_index: usize,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    inner_diameter_mm: &mut f64,
    outer_diameter_mm: &mut f64,
    thickness_mm: &mut f64,
    radial_expand_mm: &mut f64,
) -> (DialogAction, Option<EngineCommand>) {
    let std_id = egui::Id::NULL.with(("pv_gasket_std_hdr", edit_id.unwrap_or(0)));
    let is_edit = edit_id.is_some();
    let dn_u = inner_diameter_mm.round().max(0.0) as u32;
    let is_spiral = material.contains("缠绕");
    let vg_kind = if is_spiral {
        VesselGasketKind::SpiralWound
    } else if material.contains("金属包") {
        VesselGasketKind::MetalJacketed
    } else {
        VesselGasketKind::NonMetallicSoft
    };
    let std_vessel_gasket = (dn_u >= 300)
        .then(|| StandardsCatalog::find_vessel_gasket(vg_kind, dn_u, None))
        .flatten();
    let std_gasket = find_gasket_standard(dn_u, is_spiral);
    let init_has_std = std_vessel_gasket.is_some() || std_gasket.is_some();
    let init_gasket_dev = if !init_has_std || radial_expand_mm.abs() > 0.1 {
        true
    } else if let Some(vg) = std_vessel_gasket {
        check_vessel_gasket_conformance(
            Some(vg),
            VesselGasketActual {
                inner_dia_mm: Some(*inner_diameter_mm + *radial_expand_mm),
                outer_dia_mm: Some(*outer_diameter_mm + *radial_expand_mm),
                thickness_mm: Some(*thickness_mm),
            },
            None,
        )
        .is_non_standard()
    } else if let Some(g) = std_gasket {
        (*inner_diameter_mm - g.inner_dia_mm).abs() > 0.1
            || (*outer_diameter_mm - g.outer_ring_od_mm).abs() > 0.1
            || (*thickness_mm - g.thickness_mm).abs() > 0.1
    } else {
        false
    };
    let mut std_hdr = load_dialog_std_hdr(ctx, std_id, "HG/T 20610-2009", is_edit, init_gasket_dev);
    // 票 4 T4-B：垫片弹窗接入无暗幕轻悬浮外壳（默认停靠 3D 视口右缘、按类型记忆位置、
    // 边缘拖拽缩放），编辑态配合撤销事务实现边调参边旋转缩放 3D 视口的实时预览。
    let action = crate::dialog_helpers::cad_floating_param_dialog(
        ctx,
        "gasket_param",
        "法兰垫片 · HG/T 20610 / HG/T 20606 / NB/T 47024~47026（标准选型+径向扩大）",
        [720.0, 480.0],
        keep_open,
        |ui| {
            let dn_u = inner_diameter_mm.round().max(0.0) as u32;
            let is_spiral = material.contains("缠绕");
            let vg_kind = if is_spiral {
                VesselGasketKind::SpiralWound
            } else if material.contains("金属包") {
                VesselGasketKind::MetalJacketed
            } else {
                VesselGasketKind::NonMetallicSoft
            };
            let std_vessel_gasket = (dn_u >= 300)
                .then(|| StandardsCatalog::find_vessel_gasket(vg_kind, dn_u, None))
                .flatten();
            let std_gasket = find_gasket_standard(dn_u, is_spiral);
            let has_std_gasket = std_vessel_gasket.is_some() || std_gasket.is_some();
            let hdr_out = render_standard_driven_header(
                ui,
                "gasket_std_hdr_cb",
                "垫片",
                &mut std_hdr,
                has_std_gasket,
            );
            if hdr_out.standard_applied {
                if let Some(vg) = std_vessel_gasket {
                    *inner_diameter_mm = vg.inner_dia_mm;
                    *outer_diameter_mm = vg.outer_dia_mm;
                    *thickness_mm = vg.thickness_mm;
                    *radial_expand_mm = 0.0;
                } else if let Some(g) = std_gasket {
                    *inner_diameter_mm = g.inner_dia_mm;
                    *outer_diameter_mm = g.outer_ring_od_mm;
                    *thickness_mm = g.thickness_mm;
                    *radial_expand_mm = 0.0;
                }
            }
            let lock_gasket_dims = std_hdr.lock_to_standard && has_std_gasket;
            let gasket_conf = if std_vessel_gasket.is_some() {
                check_vessel_gasket_conformance(
                    std_vessel_gasket,
                    VesselGasketActual {
                        inner_dia_mm: Some(*inner_diameter_mm + *radial_expand_mm),
                        outer_dia_mm: Some(*outer_diameter_mm + *radial_expand_mm),
                        thickness_mm: Some(*thickness_mm),
                    },
                    None,
                )
            } else {
                let ov = (radial_expand_mm.abs() > 0.1
                    || std_gasket.is_some_and(|g| {
                        (*inner_diameter_mm - g.inner_dia_mm).abs() > 0.1
                            || (*outer_diameter_mm - g.outer_ring_od_mm).abs() > 0.1
                            || (*thickness_mm - g.thickness_mm).abs() > 0.1
                    }))
                .then(|| pv_standards::StandardDimOverride {
                    inner_diameter_mm: Some(*inner_diameter_mm + *radial_expand_mm),
                    outer_diameter_mm: Some(*outer_diameter_mm + *radial_expand_mm),
                    thickness_mm: Some(*thickness_mm),
                    ..Default::default()
                });
                check_pipe_gasket_conformance(
                    std_gasket,
                    std_gasket
                        .map(|g| g.standard)
                        .unwrap_or(std_hdr.standard_code.as_str()),
                    ov.as_ref(),
                )
            };
            render_conformance_banner(ui, &gasket_conf);
            let area_m2 = std::f64::consts::FRAC_PI_4
                * ((*outer_diameter_mm / 1000.0).powi(2) - (*inner_diameter_mm / 1000.0).powi(2))
                    .max(0.0);
            let width_mm = (*outer_diameter_mm - *inner_diameter_mm) * 0.5;
            ui.horizontal(|ui| {
                Grid::new("gasket_form")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("标准垫片快选:");
                        let selected_lbl = if let Some(vg) = std_vessel_gasket {
                            format!("{} DN{} (PN{})", vg.standard, vg.dn_mm, vg.pn_bar)
                        } else if let Some(g) = std_gasket {
                            format!("{} DN{} (PN{})", g.standard, g.dn_mm, g.pn_bar)
                        } else {
                            "选择标准垫片规格".to_string()
                        };
                        egui::ComboBox::from_id_salt("gasket_std_picker")
                            .selected_text(selected_lbl)
                            .width(215.0)
                            .show_ui(ui, |ui| {
                                ui.label(RichText::new("— 设备法兰垫片 (NB/T 47024~47026) —").size(10.5).strong());
                                for vg in VESSEL_GASKET_STANDARDS {
                                    let kind_zh = match vg.kind {
                                        VesselGasketKind::NonMetallicSoft => "非金属软垫",
                                        VesselGasketKind::SpiralWound => "金属缠绕垫",
                                        VesselGasketKind::MetalJacketed => "金属包垫片",
                                    };
                                    let lbl = format!(
                                        "{} DN{} PN{} | {} ({:.0}/{:.0}×{:.1})",
                                        vg.standard, vg.dn_mm, vg.pn_bar, kind_zh, vg.inner_dia_mm, vg.outer_dia_mm, vg.thickness_mm
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = vg.inner_dia_mm;
                                        *outer_diameter_mm = vg.outer_dia_mm;
                                        *thickness_mm = vg.thickness_mm;
                                        *material = kind_zh.to_string();
                                    }
                                }
                                ui.separator();
                                ui.label(RichText::new("— 管法兰垫片 (HG/T 20610/20606) —").size(10.5).strong());
                                for g in GASKET_STANDARDS {
                                    let lbl = format!(
                                        "{} DN{} PN{} — {} ({:.0}/{:.0}×{:.1})",
                                        g.standard,
                                        g.dn_mm,
                                        g.pn_bar,
                                        if g.is_spiral_wound { "缠绕垫" } else { "非金属平垫" },
                                        g.inner_dia_mm,
                                        g.outer_ring_od_mm,
                                        g.thickness_mm,
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = g.inner_dia_mm;
                                        *outer_diameter_mm = g.outer_ring_od_mm;
                                        *thickness_mm = g.thickness_mm;
                                        *material = if g.is_spiral_wound {
                                            "金属缠绕垫".to_string()
                                        } else {
                                            "柔性石墨复合垫".to_string()
                                        };
                                    }
                                }
                                ui.separator();
                                ui.label(RichText::new("— 美标 Class 缠绕垫 (HG/T 20631) —").size(10.5).strong());
                                for cg in CLASS_SPIRAL_GASKET_STANDARDS {
                                    let lbl = format!(
                                        "{} CL{} DN{} ({:.1}/{:.1}×{:.1})",
                                        cg.standard, cg.class_rating, cg.dn_mm, cg.inner_ring_id_mm, cg.outer_ring_od_mm, cg.thickness_mm
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = cg.inner_ring_id_mm;
                                        *outer_diameter_mm = cg.outer_ring_od_mm;
                                        *thickness_mm = cg.thickness_mm;
                                        *material = "金属缠绕垫(Class)".to_string();
                                    }
                                }
                                ui.separator();
                                ui.label(RichText::new("— 金属齿形垫 / RTJ 环垫 (HG/T 20611/20612) —").size(10.5).strong());
                                for kp in KAMMPROFILE_GASKET_STANDARDS {
                                    let lbl = format!(
                                        "{} DN{} PN{} 齿形垫 ({:.0}/{:.0}×{:.1})",
                                        kp.standard, kp.dn_mm, kp.pn_bar, kp.inner_dia_mm, kp.outer_ring_od_mm, kp.core_thickness_mm + 1.0
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = kp.inner_dia_mm;
                                        *outer_diameter_mm = kp.outer_ring_od_mm;
                                        *thickness_mm = kp.core_thickness_mm + 1.0;
                                        *material = "金属齿形垫".to_string();
                                    }
                                }
                                for rtj in RING_JOINT_GASKET_STANDARDS {
                                    let r_id = (rtj.pitch_dia_mm - rtj.width_a_mm).max(20.0);
                                    let r_od = rtj.pitch_dia_mm + rtj.width_a_mm;
                                    let lbl = format!(
                                        "{} {} DN{} {} (P={:.1}×H{:.1})",
                                        rtj.standard, rtj.ring_number, rtj.dn_mm, rtj.class_scope, rtj.pitch_dia_mm, rtj.height_h_mm
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = r_id;
                                        *outer_diameter_mm = r_od;
                                        *thickness_mm = rtj.height_h_mm;
                                        *material = format!("RTJ八角金属环垫({})", rtj.ring_number);
                                    }
                                }
                                ui.separator();
                                ui.label(RichText::new("— 企标衬氟垫片 (PN1.0/1.6) —").size(10.5).strong());
                                for hy in HUYANG_PTFE_GASKET_SPECS {
                                    let lbl = format!(
                                        "企标 DN{} PN1.0/1.6 衬氟垫 ({:.0}/{:.0})",
                                        hy.dn_mm, hy.id_mm, hy.od_mm
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = hy.id_mm;
                                        *outer_diameter_mm = hy.od_mm;
                                        *material = "PTFE衬氟垫片(企标)".to_string();
                                    }
                                }
                            });
                        ui.end_row();
                        ui.label("垫片材质:");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(material).desired_width(120.0));
                            ui.menu_button("…", |ui| {
                                for m in ["金属缠绕垫", "金属包垫片", "PTFE包覆垫", "柔性石墨复合垫", "金属齿形垫", "RTJ八角金属环垫", "石棉橡胶垫"] {
                                    if ui.button(m).clicked() {
                                        *material = m.to_string();
                                        ui.close();
                                    }
                                }
                            });
                        });
                        ui.end_row();
                        ui.label("内径 Di (mm):");
                        ui.add_enabled(
                            !lock_gasket_dims,
                            egui::DragValue::new(inner_diameter_mm).range(20.0..=8000.0).speed(5.0),
                        );
                        ui.end_row();
                        ui.label("外径 Do (mm):");
                        ui.add_enabled(
                            !lock_gasket_dims,
                            egui::DragValue::new(outer_diameter_mm).range(40.0..=8500.0).speed(5.0),
                        );
                        ui.end_row();
                        ui.label("厚度 δ (mm):");
                        ui.add_enabled(
                            !lock_gasket_dims,
                            egui::DragValue::new(thickness_mm).range(1.5..=25.0).speed(0.5),
                        );
                        ui.end_row();
                        ui.label("径向扩大 ΔD:");
                        ui.add_enabled_ui(!lock_gasket_dims, |ui| {
                            ui.horizontal(|ui| {
                                let resp = ui.add(
                                    egui::DragValue::new(radial_expand_mm).range(-200.0..=500.0).speed(2.0),
                                );
                                resp.on_hover_text("径向扩大随构件持久化，几何按「内外径 + ΔD」计算；点「应用扩径」则立即折算进内外径并清零 ΔD");
                                if ui.small_button("应用扩径").on_hover_text("内外径同时增减 ΔD（非标扩径），折算后 ΔD 清零").clicked() {
                                    *inner_diameter_mm = (*inner_diameter_mm + *radial_expand_mm).max(20.0);
                                    *outer_diameter_mm = (*outer_diameter_mm + *radial_expand_mm).max(*inner_diameter_mm + 10.0);
                                    *radial_expand_mm = 0.0;
                                }
                            });
                        });
                        ui.end_row();
                    });
                let (rect, _) = diagrams::adaptive_diagram_rect(ui, 220.0, 185.0);
                diagrams::draw_gasket_diagram(
                    ui.painter(),
                    rect,
                    *inner_diameter_mm,
                    *outer_diameter_mm,
                    *thickness_mm,
                    material,
                );
            });
            if let Some(vg) = std_vessel_gasket {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "✓ 设备法兰垫片 {} DN{}：内径 {:.0} / 外径 {:.0} / 厚 {:.1} mm",
                            vg.standard, vg.dn_mm, vg.inner_dia_mm, vg.outer_dia_mm, vg.thickness_mm,
                        ))
                        .size(10.8)
                        .color(theme::WORKSHOP_GREEN),
                    );
                    if ui.small_button("按国标同步尺寸").clicked() {
                        *inner_diameter_mm = vg.inner_dia_mm;
                        *outer_diameter_mm = vg.outer_dia_mm;
                        *thickness_mm = vg.thickness_mm;
                    }
                });
            } else if let Some(g) = std_gasket {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "✓ 推荐 {} {}: DN{} PN{} d1={:.0} d2={:.0} d4={:.0} δ={:.1} ({:.2}kg)",
                            g.standard,
                            g.gasket_type,
                            g.dn_mm,
                            g.pn_bar,
                            g.inner_dia_mm,
                            g.sealing_od_mm,
                            g.outer_ring_od_mm,
                            g.thickness_mm,
                            g.mass_kg,
                        ))
                        .size(10.8)
                        .color(theme::WORKSHOP_GREEN),
                    );
                    if ui.small_button("按国标同步尺寸").clicked() {
                        *inner_diameter_mm = g.inner_dia_mm;
                        *outer_diameter_mm = g.outer_ring_od_mm;
                        *thickness_mm = g.thickness_mm;
                    }
                });
            }
            if let Some(hy) = find_huyang_ptfe_gasket(dn_u) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "企标衬氟垫 DN{} (PN1.0/1.6): d={:.0} / D={:.0} mm",
                            hy.dn_mm, hy.id_mm, hy.od_mm
                        ))
                        .size(10.5)
                        .color(theme::TEXT_SECONDARY),
                    );
                    if ui.small_button("套用衬氟垫").clicked() {
                        *inner_diameter_mm = hy.id_mm;
                        *outer_diameter_mm = hy.od_mm;
                        *material = "PTFE衬氟垫片(企标)".to_string();
                    }
                });
            }
            ui.label(
                RichText::new(format!(
                    "密封环面积: {area_m2:.4} m² | 单边宽度: {width_mm:.1} mm"
                ))
                .size(11.0)
                .color(theme::ACCENT_DARK),
            );
        },
        |ui| super::dialog_footer_buttons_ui(ui, is_edit, false, "确定"),
    )
    .unwrap_or(DialogAction::None);
    if matches!(action, DialogAction::Cancel | DialogAction::ConfirmClose) || !*keep_open {
        ctx.data_mut(|d| d.remove_temp::<StandardDrivenHeaderState>(std_id));
    } else {
        ctx.data_mut(|d| d.insert_temp(std_id, std_hdr));
    }

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
    )
    .then(|| {
        let kind = MainComponentKind::Gasket {
            inner_diameter_mm: *inner_diameter_mm,
            outer_diameter_mm: (*outer_diameter_mm).max(*inner_diameter_mm + 10.0),
            thickness_mm: *thickness_mm,
            radial_expand_mm: *radial_expand_mm,
        };
        if let Some(id) = edit_id {
            EngineCommand::UpdateMainComponent {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            }
        } else {
            EngineCommand::AppendMainComponent {
                assembly_index,
                name: name.clone(),
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(228, 76, 112),
            }
        }
    });
    (action, cmd)
}

/// 3. 旧版固定管板参数弹窗（已由 `tubesheet_face_panel::show_tubesheet_three_zone_dialog` 取代，保留供回归测试）
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn show_tubesheet_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    assembly_index: usize,
    shell_mat: Option<&str>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    outer_diameter_mm: &mut f64,
    thickness_mm: &mut f64,
    tube_od_mm: &mut f64,
    tube_pitch_mm: &mut f64,
    hole_count: &mut u32,
) -> (DialogAction, Option<EngineCommand>) {
    let std_id = egui::Id::NULL.with(("pv_tubesheet_std_hdr", edit_id.unwrap_or(0)));
    let is_edit = edit_id.is_some();
    let init_tp = find_gb151_tube_pitch(*tube_od_mm);
    let init_ts_dev = init_tp.is_none_or(|tp| (*tube_pitch_mm - tp.min_pitch_mm).abs() > 0.1);
    let mut std_hdr = load_dialog_std_hdr(ctx, std_id, "GB/T 151-2026", is_edit, init_ts_dev);
    let action = crate::dialog_helpers::cad_floating_param_dialog(
        ctx,
        "tubesheet_param",
        "固定管板 · GB/T 151-2026",
        [720.0, 480.0],
        keep_open,
        |ui| {
            let std_tp = find_gb151_tube_pitch(*tube_od_mm);
            let hdr_out = render_standard_driven_header(
                ui,
                "ts_std_hdr_cb",
                "管板",
                &mut std_hdr,
                std_tp.is_some(),
            );
            if hdr_out.standard_applied
                && let Some(tp) = std_tp
            {
                *tube_pitch_mm = tp.min_pitch_mm;
            }
            let lock_ts_pitch = std_hdr.lock_to_standard && std_tp.is_some();
            let ts_conf = match std_tp {
                Some(tp) if (*tube_pitch_mm - tp.min_pitch_mm).abs() > 0.1 => {
                    StandardConformance::ModifiedFromStandard {
                        base_standard: "GB/T 151-2026".to_string(),
                        deviations: vec![DimDeviation {
                            field: "换热管最小中心距 S".to_string(),
                            actual_mm: *tube_pitch_mm,
                            standard_mm: tp.min_pitch_mm,
                        }],
                        custom_drawing_no: None,
                    }
                }
                Some(_) => StandardConformance::StandardExact {
                    standard: "GB/T 151-2026".to_string(),
                },
                None => StandardConformance::CustomNonStandard {
                    reason: format!("换热管外径 {:.1}mm 未命中 GB/T 151 常用管距表", *tube_od_mm),
                    custom_drawing_no: None,
                },
            };
            render_conformance_banner(ui, &ts_conf);
            ui.add_space(3.0);
            let ts_rho = exact_gb150_material(material, *thickness_mm, 20.0).density_kg_m3;
            let gross_area = std::f64::consts::FRAC_PI_4 * (*outer_diameter_mm / 1000.0).powi(2);
            let hole_area = f64::from(*hole_count)
                * std::f64::consts::FRAC_PI_4
                * ((*tube_od_mm + 0.4) / 1000.0).powi(2);
            let gross_kg = gross_area * (*thickness_mm / 1000.0) * ts_rho;
            let net_kg = (gross_area - hole_area).max(0.0) * (*thickness_mm / 1000.0) * ts_rho;
            let min_bridge = (*tube_pitch_mm - *tube_od_mm).max(0.0);

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(gh_form_left_column_width(ui.available_width()));
                    gh_group_box(ui, "管板几何与钻孔参数", |ui| {
                        Grid::new("ts_form")
                            .num_columns(2)
                            .spacing([8.0, 5.0])
                            .show(ui, |ui| {
                                ui.label("名称:");
                                ui.text_edit_singleline(name);
                                ui.end_row();
                                ui.label("锻件材料:");
                                material_picker_ui(ui, "ts_mat", material, shell_mat, 130.0);
                                ui.end_row();
                                ui.label("管板外径 D(mm):");
                                ui.add(
                                    egui::DragValue::new(outer_diameter_mm)
                                        .range(250.0..=6000.0)
                                        .speed(10.0),
                                );
                                ui.end_row();
                                ui.label("管板厚度 δ(mm):");
                                ui.add(
                                    egui::DragValue::new(thickness_mm)
                                        .range(16.0..=400.0)
                                        .speed(2.0),
                                );
                                ui.end_row();
                                ui.label("管外径 / 管心距:");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::DragValue::new(tube_od_mm)
                                            .range(10.0..=60.0)
                                            .speed(1.0),
                                    );
                                    ui.label("/");
                                    ui.add_enabled(
                                        !lock_ts_pitch,
                                        egui::DragValue::new(tube_pitch_mm)
                                            .range(14.0..=90.0)
                                            .speed(1.0),
                                    );
                                });
                                ui.end_row();
                                ui.label("钻孔数量 (孔):");
                                ui.add(
                                    egui::DragValue::new(hole_count)
                                        .range(0..=30000)
                                        .speed(10.0),
                                );
                                ui.end_row();
                            });
                    });
                });
                ui.vertical(|ui| {
                    let ts_sheet_id =
                        egui::Id::NULL.with(("pv_dlg_sheet_tubesheet", edit_id.unwrap_or(0)));
                    let mut show_std_sheet = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("管板图示 / 国标图")
                                .size(10.5)
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            show_std_sheet = dialog_sheet_toggle_ui(ui, ctx, ts_sheet_id);
                        });
                    });
                    if show_std_sheet {
                        let params_hash = sheet_params_hash(|h| {
                            use std::hash::Hash;
                            name.hash(h);
                            outer_diameter_mm.to_bits().hash(h);
                            tube_od_mm.to_bits().hash(h);
                            tube_pitch_mm.to_bits().hash(h);
                            hole_count.hash(h);
                        });
                        render_dialog_sheet_preview(
                            ui,
                            ctx,
                            &DialogSheetPreviewSpec {
                                cache_id: ts_sheet_id,
                                tab_uid: 0,
                                params_hash,
                                view_kind: extra_view_kind::TUBESHEET,
                                desired_size: Vec2::new(235.0, 175.0),
                                enlarged_title: "固定管板与布管国标工程图纸 (GB/T 151)",
                            },
                            || {
                                build_tubesheet_dialog_sheet(
                                    name,
                                    *outer_diameter_mm,
                                    *tube_od_mm,
                                    *tube_pitch_mm,
                                    *hole_count,
                                )
                            },
                        );
                    } else {
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 185.0);
                        diagrams::draw_tubesheet_diagram(
                            ui.painter(),
                            rect,
                            *outer_diameter_mm,
                            *thickness_mm,
                            *tube_od_mm,
                            *tube_pitch_mm,
                            *hole_count,
                        );
                    }
                });
            });

            ui.add_space(4.0);
            gh_bottom_summary_bar(
                ui,
                "GB/T 151 管板摘要",
                &[
                    ("实心毛重", format!("{gross_kg:.1} kg"), false),
                    ("开孔净重", format!("{net_kg:.1} kg"), true),
                    (
                        "名义孔桥净距 (P−dₒ)",
                        format!("{min_bridge:.1} mm"),
                        min_bridge < 4.5,
                    ),
                ],
            );
            let mut errors = Vec::new();
            if name.trim().is_empty() {
                errors.push("元件名称不能为空".to_string());
            }
            if *tube_pitch_mm <= *tube_od_mm {
                errors.push("管心距必须大于换热管外径".to_string());
            }
            let mut warnings = Vec::new();
            if *tube_pitch_mm > *tube_od_mm && min_bridge < 4.5 {
                warnings.push(format!(
                    "名义孔桥净距 {min_bridge:.1} mm 偏窄，注意 GB/T 151 最小管桥要求"
                ));
            }
            let can_confirm = gh_validation_banner(ui, &errors, &warnings);
            ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("pv_ts_can_confirm"), can_confirm));
        },
        |ui| {
            let can_confirm = ctx
                .data(|d| d.get_temp::<bool>(egui::Id::NULL.with("pv_ts_can_confirm")))
                .unwrap_or(true);
            super::dialog_footer_checked_buttons_ui(ui, is_edit, false, "确定", can_confirm)
        },
    )
    .unwrap_or(DialogAction::None);
    if matches!(action, DialogAction::Cancel | DialogAction::ConfirmClose) || !*keep_open {
        ctx.data_mut(|d| d.remove_temp::<StandardDrivenHeaderState>(std_id));
        clear_dialog_sheet_preview(
            ctx,
            egui::Id::NULL.with(("pv_dlg_sheet_tubesheet", edit_id.unwrap_or(0))),
        );
    } else {
        ctx.data_mut(|d| d.insert_temp(std_id, std_hdr));
    }

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
    )
    .then(|| {
        let kind = MainComponentKind::Tubesheet {
            outer_diameter_mm: *outer_diameter_mm,
            thickness_mm: *thickness_mm,
            tube_od_mm: *tube_od_mm,
            tube_pitch_mm: *tube_pitch_mm,
            hole_count: *hole_count,
        };
        if let Some(id) = edit_id {
            EngineCommand::UpdateMainComponent {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            }
        } else {
            EngineCommand::AppendMainComponent {
                assembly_index,
                name: name.clone(),
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(212, 54, 98),
            }
        }
    });
    (action, cmd)
}

#[cfg(test)]
mod seal_tubesheet_route_tests {
    use super::*;

    /// 垫片弹窗无头渲染不 panic（连跑两帧覆盖标准头状态持久化路径）
    #[test]
    fn gasket_dialog_renders_headless_without_panic() -> Result<(), String> {
        let ctx = egui::Context::default();
        for _frame in 0..2 {
            let mut keep_open = true;
            let mut name = "垫片1".to_string();
            let mut material = "金属缠绕垫".to_string();
            let mut inner = 150.0_f64;
            let mut outer = 200.0_f64;
            let mut thk = 4.5_f64;
            let mut expand = 0.0_f64;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(900.0, 640.0),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |_ui| {
                let (action, _cmd) = show_gasket_dialog(
                    &ctx,
                    &mut keep_open,
                    0,
                    None,
                    &mut name,
                    &mut material,
                    &mut inner,
                    &mut outer,
                    &mut thk,
                    &mut expand,
                );
                assert!(
                    matches!(action, DialogAction::None),
                    "无输入帧垫片弹窗不得误判关闭动作"
                );
            });
            out.textures_delta.clear();
            assert!(keep_open, "无输入帧弹窗应保持打开");
        }
        Ok(())
    }

    /// 管板弹窗无头渲染不 panic（管心距偏离标准触发非标横幅路径）
    #[test]
    fn tubesheet_dialog_renders_headless_without_panic() -> Result<(), String> {
        let ctx = egui::Context::default();
        let mut keep_open = true;
        let mut name = "管板1".to_string();
        let mut material = "Q345R".to_string();
        let mut outer_d = 600.0_f64;
        let mut thk = 40.0_f64;
        let mut tube_od = 25.0_f64;
        let mut pitch = 31.0_f64;
        let mut holes = 120_u32;
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(900.0, 640.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |_ui| {
            let (action, _cmd) = show_tubesheet_dialog(
                &ctx,
                &mut keep_open,
                0,
                Some("Q345R"),
                None,
                &mut name,
                &mut material,
                &mut outer_d,
                &mut thk,
                &mut tube_od,
                &mut pitch,
                &mut holes,
            );
            assert!(
                matches!(action, DialogAction::None),
                "无输入帧管板弹窗不得误判关闭动作"
            );
        });
        out.textures_delta.clear();
        assert!(keep_open, "无输入帧弹窗应保持打开");
        Ok(())
    }
}
