//! 附属件类参数对话框（耳座、加强圈、平台、梯子、球罐支柱、预焊件、螺旋破风板；鞍座见 `attachments_saddle`，接管/人孔见 `attachments_nozzle`）

use super::*;

#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_attachment_dialog(
    dlg: &mut ActiveDialog,
    app: &mut PvStudioApp,
    ctx: &Context,
    state: &mut DialogFrameState,
) -> bool {
    if attachments_nozzle::try_show_nozzle_dialog(dlg, app, ctx, state) {
        return true;
    }
    // 鞍座弹窗已按域拆分至 `attachments_saddle`（表驱动骨架 + 型式选择器试点件）
    if attachments_saddle::try_show_saddle_dialog(dlg, app, ctx, state) {
        return true;
    }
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
        ActiveDialog::SupportLug {
            edit_id,
            name,
            material,
            axial_offset_mm,
            count,
            start_angle_deg,
            slotted_hole,
            extra_spec,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let (act, cmd) = show_support_lug_dialog(
                ctx,
                &mut keep_open,
                shell_mat.as_deref(),
                pctx.as_ref(),
                *edit_id,
                name,
                material,
                axial_offset_mm,
                count,
                start_angle_deg,
                slotted_hole,
                extra_spec,
            );
            if cmd.is_some() && (!extra_spec.is_empty() || edit_id.is_some()) {
                extra_cmds.push(EngineCommand::SetAttachmentExtraSpec {
                    node_id: edit_id.unwrap_or(0),
                    extra: extra_spec.clone(),
                });
            }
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
            let lug_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || lug_pid.is_some() {
                let lug_kind = AttachmentKind::SupportLug {
                    axial_offset_mm: *axial_offset_mm,
                    count: *count,
                    start_angle_deg: *start_angle_deg,
                    slotted_hole: *slotted_hole,
                };
                let lug_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    count.hash(h);
                    start_angle_deg.to_bits().hash(h);
                    slotted_hole.hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "support_lug_param",
                    lug_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: lug_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: lug_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: lug_kind.clone(),
                        visual: PartVisual::rgb(166, 186, 56),
                    },
                );
            }
        }
        ActiveDialog::StiffeningRing {
            edit_id,
            name,
            material,
            axial_offset_mm,
            height_mm,
            thickness_mm,
            section,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let (act, cmd) = show_stiffening_ring_dialog(
                ctx,
                &mut keep_open,
                shell_mat.as_deref(),
                pctx.as_ref(),
                *edit_id,
                name,
                material,
                axial_offset_mm,
                height_mm,
                thickness_mm,
                section,
                &mut extra_cmds,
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
            let sring_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || sring_pid.is_some() {
                let sr_kind = AttachmentKind::StiffeningRing {
                    axial_offset_mm: *axial_offset_mm,
                    height_mm: *height_mm,
                    thickness_mm: *thickness_mm,
                    section: section.clone(),
                };
                let sr_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    height_mm.to_bits().hash(h);
                    thickness_mm.to_bits().hash(h);
                    section.profile_kind.hash(h);
                    section.on_inside.hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "stiffening_ring_param",
                    sr_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: sr_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: sring_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: sr_kind.clone(),
                        visual: PartVisual::rgb(138, 178, 224),
                    },
                );
            }
        }
        ActiveDialog::Platform {
            edit_id,
            name,
            material,
            elevation_mm,
            start_angle_deg,
            sweep_angle_deg,
            width_mm,
            guardrail_height_mm,
            is_horizontal_vessel,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let init_spec = edit_id
                .and_then(|id| app.engine.current().map(|t| t.doc.get_platform_spec(id)))
                .unwrap_or_default();
            let (act, cmd) = show_platform_dialog(
                ctx,
                &mut keep_open,
                shell_mat.as_deref(),
                pctx.as_ref(),
                *edit_id,
                name,
                material,
                elevation_mm,
                start_angle_deg,
                sweep_angle_deg,
                width_mm,
                guardrail_height_mm,
                is_horizontal_vessel,
                init_spec,
                &mut extra_cmds,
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
            let plat_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || plat_pid.is_some() {
                let plat_kind = AttachmentKind::Platform {
                    elevation_mm: *elevation_mm,
                    start_angle_deg: *start_angle_deg,
                    sweep_angle_deg: *sweep_angle_deg,
                    width_mm: *width_mm,
                    guardrail_height_mm: *guardrail_height_mm,
                    is_horizontal_vessel: *is_horizontal_vessel,
                };
                let plat_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    elevation_mm.to_bits().hash(h);
                    start_angle_deg.to_bits().hash(h);
                    sweep_angle_deg.to_bits().hash(h);
                    width_mm.to_bits().hash(h);
                    guardrail_height_mm.to_bits().hash(h);
                    is_horizontal_vessel.hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "platform_param",
                    plat_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: plat_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: plat_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: plat_kind.clone(),
                        visual: PartVisual::rgb(78, 198, 178),
                    },
                );
            }
        }
        ActiveDialog::Ladder {
            edit_id,
            name,
            material,
            start_elevation_mm,
            end_elevation_mm,
            angle_deg,
            width_mm,
            is_spiral,
            has_safety_cage,
            has_fall_arrester,
            intermediate_platform_elevations_mm,
            standard_code,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let (act, cmd) = show_ladder_dialog(
                ctx,
                &mut keep_open,
                shell_mat.as_deref(),
                pctx.as_ref(),
                *edit_id,
                name,
                material,
                start_elevation_mm,
                end_elevation_mm,
                angle_deg,
                width_mm,
                is_spiral,
                has_safety_cage,
                has_fall_arrester,
                intermediate_platform_elevations_mm,
                standard_code,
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
            let lad_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || lad_pid.is_some() {
                let lad_kind = AttachmentKind::Ladder {
                    start_elevation_mm: *start_elevation_mm,
                    end_elevation_mm: *end_elevation_mm,
                    angle_deg: *angle_deg,
                    width_mm: *width_mm,
                    is_spiral: *is_spiral,
                    has_safety_cage: *has_safety_cage,
                    has_fall_arrester: *has_fall_arrester,
                    intermediate_platform_elevations_mm: intermediate_platform_elevations_mm
                        .clone(),
                    standard_code: standard_code.clone(),
                };
                let lad_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    start_elevation_mm.to_bits().hash(h);
                    end_elevation_mm.to_bits().hash(h);
                    angle_deg.to_bits().hash(h);
                    width_mm.to_bits().hash(h);
                    is_spiral.hash(h);
                    has_safety_cage.hash(h);
                    has_fall_arrester.hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "ladder_param",
                    lad_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: lad_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: lad_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: lad_kind.clone(),
                        visual: PartVisual::rgb(232, 178, 48),
                    },
                );
            }
        }
        ActiveDialog::SphereColumns {
            edit_id,
            name,
            material,
            count,
            column_od_mm,
            drop_height_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let btn = if is_edit {
                "应用更新"
            } else {
                "挂载到球壳"
            };
            let shell_di = pctx.as_ref().map(|p| p.parent_di_mm).unwrap_or(9200.0);
            let col_thk = (*column_od_mm * 0.032).clamp(8.0, 24.0);
            let rho = exact_gb150_material(material, col_thk, 20.0).density_kg_m3;
            let area_m2 = std::f64::consts::PI
                * (((*column_od_mm * 0.5).powi(2) - (*column_od_mm * 0.5 - col_thk).powi(2))
                    / 1_000_000.0);
            let total_kg = area_m2 * (*drop_height_mm / 1000.0) * rho * f64::from(*count);
            let can_confirm_cell = std::cell::Cell::new(true);

            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "sphere_columns_param",
                "球罐赤道支柱组 · GB/T 12337-2014",
                [720.0, 480.0],
                &mut keep_open,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "支柱排布与截面参数", |ui| {
                                Grid::new("sphere_cols_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("支柱材料:");
                                        material_picker_ui(
                                            ui,
                                            "sphere_col_mat",
                                            material,
                                            shell_mat.as_deref(),
                                            140.0,
                                        );
                                        ui.end_row();
                                        ui.label("支柱数量(根):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(count).range(4..=24));
                                            for c in [6_u32, 8, 10, 12] {
                                                if ui
                                                    .selectable_label(*count == c, format!("{c}"))
                                                    .clicked()
                                                {
                                                    *count = c;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("钢管外径 Do(mm):");
                                        ui.add(
                                            egui::DragValue::new(column_od_mm)
                                                .range(150.0..=1200.0)
                                                .speed(10.0),
                                        );
                                        ui.end_row();
                                        ui.label("底端距球心高 H(mm):");
                                        ui.add(
                                            egui::DragValue::new(drop_height_mm)
                                                .range(1500.0..=25000.0)
                                                .speed(50.0),
                                        );
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 190.0);
                        diagrams::draw_equatorial_columns_diagram(
                            ui.painter(),
                            rect,
                            shell_di,
                            *count,
                            *column_od_mm,
                            *drop_height_mm,
                        );
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(
                        ui,
                        "支柱汇总摘要",
                        &[
                            (
                                "单柱角距",
                                format!("{:.1}°", 360.0 / f64::from((*count).max(1))),
                                false,
                            ),
                            ("估测壁厚", format!("{col_thk:.1} mm"), false),
                            ("支柱总重", format!("{total_kg:.0} kg"), true),
                        ],
                    );
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &[]));
                },
                |ui| {
                    dialog_footer_checked_buttons_ui(
                        ui,
                        is_edit,
                        false,
                        btn,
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
                let kind = AttachmentKind::SphereColumns {
                    count: *count,
                    column_od_mm: *column_od_mm,
                    drop_height_mm: *drop_height_mm,
                };
                submit_cmd = if let Some(id) = *edit_id {
                    Some(EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                    })
                } else {
                    pctx.as_ref()
                        .map(|p| p.parent_id)
                        .or_else(|| resolve_target_main_id(app))
                        .map(|pid| EngineCommand::AttachToMain {
                            parent_main_id: pid,
                            name: name.clone(),
                            material: material.clone(),
                            kind,
                            visual: PartVisual::rgb(138, 184, 62),
                        })
                };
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
            let sc_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || sc_pid.is_some() {
                let sc_kind = AttachmentKind::SphereColumns {
                    count: *count,
                    column_od_mm: *column_od_mm,
                    drop_height_mm: *drop_height_mm,
                };
                let sc_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    count.hash(h);
                    column_od_mm.to_bits().hash(h);
                    drop_height_mm.to_bits().hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "sphere_columns_param",
                    sc_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: sc_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: sc_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: sc_kind.clone(),
                        visual: PartVisual::rgb(138, 184, 62),
                    },
                );
            }
        }
        ActiveDialog::PreWeldClip {
            edit_id,
            name,
            material,
            count,
            latitude_deg,
            clip_width_mm,
            clip_height_mm,
            azimuth_expr,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let parsed = pv_model::parse_azimuth_expression(azimuth_expr);
            let eff_count = match &parsed {
                Ok(v) if !v.is_empty() => u32::try_from(v.len()).unwrap_or(u32::MAX),
                _ => *count,
            };
            let is_edit = edit_id.is_some();
            let btn = if is_edit {
                "应用更新"
            } else {
                "挂载到壳体"
            };
            let clip_thk = 10.0_f64;
            let rho = exact_gb150_material(material, clip_thk, 20.0).density_kg_m3;
            let unit_kg =
                (*clip_width_mm / 1000.0) * (*clip_height_mm / 1000.0) * (clip_thk / 1000.0) * rho;
            let total_kg = unit_kg * f64::from(eff_count);
            let az_preview: Vec<f64> = match &parsed {
                Ok(v) if !v.is_empty() => v.clone(),
                _ => {
                    let n = (*count).max(1) as usize;
                    (0..n).map(|k| (k as f64) * 360.0 / (n as f64)).collect()
                }
            };
            let can_confirm_cell = std::cell::Cell::new(true);

            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "preweld_clip_param",
                "外壁预焊件组 (批量角度布置)",
                [720.0, 480.0],
                &mut keep_open,
                |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "预焊件排布与尺寸参数", |ui| {
                                Grid::new("pre_weld_clip_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("预焊件材料:");
                                        material_picker_ui(
                                            ui,
                                            "pwc_mat",
                                            material,
                                            shell_mat.as_deref(),
                                            140.0,
                                        );
                                        ui.end_row();
                                        ui.label("角度表达式:");
                                        ui.add(
                                            egui::TextEdit::singleline(azimuth_expr)
                                                .hint_text("如 160*200*240*280，留空则按数量均布")
                                                .desired_width(220.0),
                                        );
                                        ui.end_row();
                                        ui.label("周向均布数量(件):");
                                        ui.add_enabled(
                                            azimuth_expr.trim().is_empty(),
                                            egui::DragValue::new(count).range(1..=64),
                                        )
                                        .on_disabled_hover_text(
                                            "已填写角度表达式，数量取表达式中的角度个数",
                                        );
                                        ui.end_row();
                                        ui.label("布置纬度角(°):");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(latitude_deg)
                                                    .range(-80.0..=80.0)
                                                    .speed(1.0),
                                            );
                                            for (lbl, lat) in [
                                                ("下带-35°", -35.0),
                                                ("赤道0°", 0.0),
                                                ("上带+35°", 35.0),
                                            ] {
                                                if ui
                                                    .selectable_label(
                                                        (*latitude_deg - lat).abs() < 0.5,
                                                        lbl,
                                                    )
                                                    .clicked()
                                                {
                                                    *latitude_deg = lat;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("板宽 W × 板高 H(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(clip_width_mm)
                                                    .range(40.0..=800.0)
                                                    .speed(5.0),
                                            );
                                            ui.label("×");
                                            ui.add(
                                                egui::DragValue::new(clip_height_mm)
                                                    .range(40.0..=800.0)
                                                    .speed(5.0),
                                            );
                                        });
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 200.0);
                        diagrams::draw_preweld_clip_diagram(
                            ui.painter(),
                            rect,
                            eff_count,
                            *latitude_deg,
                            *clip_width_mm,
                            *clip_height_mm,
                            &az_preview,
                        );
                    });
                    ui.add_space(4.0);
                    let spacing_or_expr = match &parsed {
                        Ok(v) if !v.is_empty() => (
                            "指定方位",
                            format!("{} 处：{}", v.len(), pv_model::format_azimuth_expression(v)),
                        ),
                        Ok(_) => (
                            "周向角距",
                            format!("{:.1}°", 360.0 / f64::from((*count).max(1))),
                        ),
                        Err(_) => ("周向角距", "—".to_string()),
                    };
                    gh_bottom_summary_bar(
                        ui,
                        "预焊件组摘要",
                        &[
                            (spacing_or_expr.0, spacing_or_expr.1, false),
                            ("单件重", format!("{unit_kg:.2} kg"), false),
                            ("预焊件总重", format!("{total_kg:.1} kg"), true),
                        ],
                    );
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    if let Err(e) = &parsed {
                        errors.push(format!("角度表达式：{e}"));
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &[]));
                },
                |ui| {
                    dialog_footer_checked_buttons_ui(
                        ui,
                        is_edit,
                        false,
                        btn,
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
            ) && let Ok(azimuths) = &parsed
            {
                let kind = AttachmentKind::PreWeldClip {
                    count: eff_count,
                    latitude_deg: *latitude_deg,
                    clip_width_mm: *clip_width_mm,
                    clip_height_mm: *clip_height_mm,
                    azimuths_deg: azimuths.clone(),
                };
                submit_cmd = if let Some(id) = *edit_id {
                    Some(EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                    })
                } else {
                    pctx.as_ref()
                        .map(|p| p.parent_id)
                        .or_else(|| resolve_target_main_id(app))
                        .map(|pid| EngineCommand::AttachToMain {
                            parent_main_id: pid,
                            name: name.clone(),
                            material: material.clone(),
                            kind,
                            visual: PartVisual::rgb(218, 152, 58),
                        })
                };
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
            let pwc_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || pwc_pid.is_some() {
                let pwc_kind = AttachmentKind::PreWeldClip {
                    count: eff_count,
                    latitude_deg: *latitude_deg,
                    clip_width_mm: *clip_width_mm,
                    clip_height_mm: *clip_height_mm,
                    azimuths_deg: az_preview.clone(),
                };
                let pwc_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    count.hash(h);
                    latitude_deg.to_bits().hash(h);
                    clip_width_mm.to_bits().hash(h);
                    clip_height_mm.to_bits().hash(h);
                    azimuth_expr.hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "preweld_clip_param",
                    pwc_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: pwc_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: pwc_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: pwc_kind.clone(),
                        visual: PartVisual::rgb(218, 152, 58),
                    },
                );
            }
        }
        ActiveDialog::HelicalStrake {
            edit_id,
            name,
            material,
            axial_start_mm,
            height_mm,
            pitch_mm,
            starts,
            width_mm,
            thickness_mm,
            start_angle_deg,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let btn = if is_edit {
                "应用更新"
            } else {
                "挂载到塔筒"
            };
            let shell_do = pctx
                .as_ref()
                .map(|p| p.parent_di_mm + 24.0)
                .unwrap_or(1600.0);
            let turns = (*height_mm / (*pitch_mm).max(100.0)).max(0.1);
            let helix_len_m = turns * ((std::f64::consts::PI * shell_do).hypot(*pitch_mm) / 1000.0);
            let rho = exact_gb150_material(material, *thickness_mm, 20.0).density_kg_m3;
            let total_kg = helix_len_m
                * (*width_mm / 1000.0)
                * (*thickness_mm / 1000.0)
                * rho
                * f64::from(*starts);
            let can_confirm_cell = std::cell::Cell::new(true);

            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "helical_strake_param",
                "塔器防风振螺旋破风板 · NB/T 47041",
                [720.0, 480.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "螺旋破风板几何参数", |ui| {
                                Grid::new("strake_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("材料:");
                                        material_picker_ui(
                                            ui,
                                            "strake_mat",
                                            material,
                                            shell_mat.as_deref(),
                                            140.0,
                                        );
                                        ui.end_row();
                                        ui.label("起始轴向偏移(mm):");
                                        ui.add(
                                            egui::DragValue::new(axial_start_mm)
                                                .range(-10000.0..=50000.0)
                                                .speed(50.0),
                                        );
                                        ui.end_row();
                                        ui.label("覆罩总高 H / 螺距 P(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(height_mm)
                                                    .range(500.0..=30000.0)
                                                    .speed(100.0),
                                            );
                                            ui.label("/");
                                            ui.add(
                                                egui::DragValue::new(pitch_mm)
                                                    .range(300.0..=15000.0)
                                                    .speed(100.0),
                                            );
                                        });
                                        ui.end_row();
                                        ui.label("螺旋头数 / 起始角(°):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(starts).range(1..=6));
                                            ui.label("/");
                                            ui.add(
                                                egui::DragValue::new(start_angle_deg)
                                                    .range(0.0..=360.0)
                                                    .speed(5.0),
                                            );
                                        });
                                        ui.end_row();
                                        ui.label("板宽 W × 板厚 δ(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(width_mm)
                                                    .range(40.0..=600.0)
                                                    .speed(5.0),
                                            );
                                            ui.label("×");
                                            ui.add(
                                                egui::DragValue::new(thickness_mm)
                                                    .range(4.0..=30.0)
                                                    .speed(0.5),
                                            );
                                        });
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 210.0);
                        diagrams::draw_helical_strake_diagram(
                            ui.painter(),
                            rect,
                            *starts,
                            *height_mm,
                            *pitch_mm,
                            *width_mm,
                        );
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(
                        ui,
                        "破风板计算摘要",
                        &[
                            ("单条螺旋长", format!("{helix_len_m:.2} m"), false),
                            (
                                "外伸/壳径比",
                                format!("{:.3}", *width_mm / shell_do.max(1.0)),
                                false,
                            ),
                            ("估算总重", format!("{total_kg:.0} kg"), true),
                        ],
                    );
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &[]));
                },
                |ui| {
                    dialog_footer_checked_buttons_ui(
                        ui,
                        is_edit,
                        false,
                        btn,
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
                let kind = AttachmentKind::HelicalStrake {
                    axial_start_mm: *axial_start_mm,
                    height_mm: *height_mm,
                    pitch_mm: *pitch_mm,
                    starts: *starts,
                    width_mm: *width_mm,
                    thickness_mm: *thickness_mm,
                    start_angle_deg: *start_angle_deg,
                };
                submit_cmd = if let Some(id) = *edit_id {
                    Some(EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                    })
                } else {
                    pctx.as_ref()
                        .map(|p| p.parent_id)
                        .or_else(|| resolve_target_main_id(app))
                        .map(|pid| EngineCommand::AttachToMain {
                            parent_main_id: pid,
                            name: name.clone(),
                            material: material.clone(),
                            kind,
                            visual: PartVisual::rgb(122, 162, 210),
                        })
                };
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
            let hs_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || hs_pid.is_some() {
                let hs_kind = AttachmentKind::HelicalStrake {
                    axial_start_mm: *axial_start_mm,
                    height_mm: *height_mm,
                    pitch_mm: *pitch_mm,
                    starts: *starts,
                    width_mm: *width_mm,
                    thickness_mm: *thickness_mm,
                    start_angle_deg: *start_angle_deg,
                };
                let hs_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    axial_start_mm.to_bits().hash(h);
                    height_mm.to_bits().hash(h);
                    pitch_mm.to_bits().hash(h);
                    starts.hash(h);
                    width_mm.to_bits().hash(h);
                    thickness_mm.to_bits().hash(h);
                    start_angle_deg.to_bits().hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "helical_strake_param",
                    hs_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: hs_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: hs_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: hs_kind.clone(),
                        visual: PartVisual::rgb(122, 162, 210),
                    },
                );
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
