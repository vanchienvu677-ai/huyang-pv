//! 独立铭牌支架与独立静电接地板三段式参数对话框（第 2C 批彻底拆分）
//!
//! 三个弹窗变体共用同一骨架：`NameplateBracket`（TSG 21-2016）、
//! `GroundLug`（SH/T 3097-2017）与旧档兼容 `NameplateAndGround`。
//! 尺寸真值与 3D/BOM/DXF 同源（`pv_model` 统一常量），彻底解除旧串台口径。

use super::*;

/// 铭牌/接地板族弹窗处理器（命中任一变体即认领路由，返回 true）
#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_nameplate_ground_dialog(
    dlg: &mut ActiveDialog,
    app: &mut PvStudioApp,
    ctx: &Context,
    state: &mut DialogFrameState,
) -> bool {
    let shell_mat = state.shell_mat.clone();
    let mut keep_open = state.keep_open;
    let mut close_clicked = state.close_clicked;
    let mut submit_cmd: Option<EngineCommand> = None;
    let mut extra_cmds: Vec<EngineCommand> = Vec::new();
    let mut handled = false;

    match dlg {
        ActiveDialog::NameplateBracket {
            edit_id,
            name,
            material,
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            plate_width_mm,
            plate_height_mm,
            standoff_mm,
        } => {
            handled = true;
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let btn = "确定";
            let can_confirm_cell = std::cell::Cell::new(true);
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "nameplate_bracket_param",
                "铭牌支架 · TSG 21-2016",
                [720.0, 480.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let auto_standoff =
                        pv_model::nameplate_standoff_from_insulation(*insulation_thickness_mm);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "铭牌支架参数", |ui| {
                                Grid::new("npb_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("材料:");
                                        material_picker_ui(
                                            ui,
                                            "npb_mat",
                                            material,
                                            shell_mat.as_deref(),
                                            130.0,
                                        );
                                        ui.end_row();
                                        ui.label("轴向安装高(mm):");
                                        ui.add(
                                            egui::DragValue::new(axial_offset_mm)
                                                .range(0.0..=20000.0)
                                                .speed(20.0),
                                        );
                                        ui.end_row();
                                        ui.label("周向方位角(°):");
                                        ui.add(
                                            egui::DragValue::new(angle_deg)
                                                .range(0.0..=360.0)
                                                .speed(5.0),
                                        );
                                        ui.end_row();
                                        ui.label("保温层厚度(mm):");
                                        ui.add(
                                            egui::DragValue::new(insulation_thickness_mm)
                                                .range(0.0..=220.0)
                                                .speed(5.0),
                                        );
                                        ui.end_row();
                                        ui.label("支架立板宽(mm):");
                                        ui.add(
                                            egui::DragValue::new(plate_width_mm)
                                                .range(120.0..=500.0)
                                                .speed(5.0),
                                        );
                                        ui.end_row();
                                        ui.label("支架立板高(mm):");
                                        ui.add(
                                            egui::DragValue::new(plate_height_mm)
                                                .range(90.0..=400.0)
                                                .speed(5.0),
                                        );
                                        ui.end_row();
                                        ui.label("支架外伸(mm):");
                                        ui.add(
                                            egui::DragValue::new(standoff_mm)
                                                .range(0.0..=260.0)
                                                .speed(2.0),
                                        );
                                        ui.end_row();
                                    });
                                ui.label(format!(
                                    "外伸填 0 按保温自动推导：当前 {auto_standoff:.0} mm（保温 + 40 焊脚余量）"
                                ));
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 185.0);
                        diagrams::draw_nameplate_ground_diagram(
                            ui.painter(),
                            rect,
                            *insulation_thickness_mm,
                            false,
                            *axial_offset_mm,
                        );
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(
                        ui,
                        "TSG 21-2016 合规摘要",
                        &[
                            (
                                "支架立板",
                                format!("{:.0}×{:.0} mm", *plate_width_mm, *plate_height_mm),
                                false,
                            ),
                            (
                                "支架外伸",
                                if *standoff_mm > 0.0 {
                                    format!("{:.0} mm", *standoff_mm)
                                } else {
                                    format!("{auto_standoff:.0} mm (自动)")
                                },
                                true,
                            ),
                            (
                                "挂装铭牌片",
                                format!(
                                    "{:.0}×{:.0}×δ{:.0} mm",
                                    pv_model::NAMEPLATE_PLATE_WIDTH_MM,
                                    pv_model::NAMEPLATE_PLATE_HEIGHT_MM,
                                    pv_model::NAMEPLATE_PLATE_THICKNESS_MM
                                ),
                                false,
                            ),
                            ("支架参考重", "2.40 kg".to_string(), false),
                        ],
                    );
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    if *plate_width_mm < 120.0 || *plate_height_mm < 90.0 {
                        errors.push("支架立板尺寸不得低于最小可焊幅面".to_string());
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
                let kind = AttachmentKind::NameplateBracket {
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    insulation_thickness_mm: *insulation_thickness_mm,
                    plate_width_mm: *plate_width_mm,
                    plate_height_mm: *plate_height_mm,
                    standoff_mm: *standoff_mm,
                    axial_datum: Default::default(),
                };
                if let Some(id) = *edit_id {
                    submit_cmd = Some(EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                    });
                } else if let Some(pid) = pctx
                    .as_ref()
                    .map(|p| p.parent_id)
                    .or_else(|| resolve_target_main_id(app))
                {
                    submit_cmd = Some(EngineCommand::AttachToMain {
                        parent_main_id: pid,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                        visual: PartVisual::rgb(218, 178, 62),
                    });
                }
                if act == DialogAction::ConfirmClose {
                    close_clicked = true;
                }
            }
            let npb_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || npb_pid.is_some() {
                let npb_kind = AttachmentKind::NameplateBracket {
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    insulation_thickness_mm: *insulation_thickness_mm,
                    plate_width_mm: *plate_width_mm,
                    plate_height_mm: *plate_height_mm,
                    standoff_mm: *standoff_mm,
                    axial_datum: Default::default(),
                };
                let npb_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    angle_deg.to_bits().hash(h);
                    insulation_thickness_mm.to_bits().hash(h);
                    plate_width_mm.to_bits().hash(h);
                    plate_height_mm.to_bits().hash(h);
                    standoff_mm.to_bits().hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "nameplate_bracket_param",
                    npb_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: npb_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: npb_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: npb_kind.clone(),
                        visual: PartVisual::rgb(218, 178, 62),
                    },
                );
            }
        }
        ActiveDialog::GroundLug {
            edit_id,
            name,
            material,
            axial_offset_mm,
            angle_deg,
            count,
            effective_length_mm,
            plate_width_mm,
            plate_thickness_mm,
            bolt_spec,
            insulation_thickness_mm,
        } => {
            handled = true;
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let btn = "确定";
            let can_confirm_cell = std::cell::Cell::new(true);
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "ground_lug_param",
                "静电接地板 · SH/T 3097-2017",
                [720.0, 480.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "静电接地板参数", |ui| {
                                Grid::new("gl_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("材料:");
                                        material_picker_ui(
                                            ui,
                                            "gl_mat",
                                            material,
                                            shell_mat.as_deref(),
                                            130.0,
                                        );
                                        ui.end_row();
                                        ui.label("轴向安装高(mm):");
                                        ui.add(
                                            egui::DragValue::new(axial_offset_mm)
                                                .range(0.0..=20000.0)
                                                .speed(20.0),
                                        );
                                        ui.end_row();
                                        ui.label("周向方位角(°):");
                                        ui.add(
                                            egui::DragValue::new(angle_deg)
                                                .range(0.0..=360.0)
                                                .speed(5.0),
                                        );
                                        ui.end_row();
                                        ui.label("配置处数:");
                                        ui.add(egui::DragValue::new(count).range(1..=12));
                                        ui.end_row();
                                        ui.label("板有效长度(mm):");
                                        ui.add(
                                            egui::DragValue::new(effective_length_mm)
                                                .range(40.0..=260.0)
                                                .speed(5.0),
                                        );
                                        ui.end_row();
                                        ui.label("板宽(mm):");
                                        ui.add(
                                            egui::DragValue::new(plate_width_mm)
                                                .range(30.0..=120.0)
                                                .speed(2.0),
                                        );
                                        ui.end_row();
                                        ui.label("板厚(mm):");
                                        ui.add(
                                            egui::DragValue::new(plate_thickness_mm)
                                                .range(4.0..=20.0)
                                                .speed(1.0),
                                        );
                                        ui.end_row();
                                        ui.label("接地螺栓规格:");
                                        ui.text_edit_singleline(bolt_spec);
                                        ui.end_row();
                                        ui.label("保温层厚度(mm):");
                                        ui.add(
                                            egui::DragValue::new(insulation_thickness_mm)
                                                .range(0.0..=220.0)
                                                .speed(5.0),
                                        );
                                        ui.end_row();
                                    });
                                ui.label(format!(
                                    "板有效长度保温型 ≥{:.0} / 无保温 ≥{:.0}；直径≥2.5m 或容积≥50m³ 设备不少于 2 处",
                                    pv_model::GROUND_LUG_EFFECTIVE_LEN_INSULATED_MM,
                                    pv_model::GROUND_LUG_EFFECTIVE_LEN_BARE_MM
                                ));
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 185.0);
                        diagrams::draw_nameplate_ground_diagram(
                            ui.painter(),
                            rect,
                            *insulation_thickness_mm,
                            true,
                            *axial_offset_mm,
                        );
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(
                        ui,
                        "SH/T 3097-2017 合规摘要",
                        &[
                            (
                                "接地板",
                                format!(
                                    "{:.0}×{:.0}×δ{:.0} mm",
                                    *effective_length_mm, *plate_width_mm, *plate_thickness_mm
                                ),
                                false,
                            ),
                            (
                                "接地螺栓",
                                format!("{bolt_spec} 双孔 φ{:.0}", pv_model::GROUND_LUG_BOLT_HOLE_DIA_MM),
                                true,
                            ),
                            ("配置处数", format!("{count} 处"), *count >= 2),
                            ("4.4.4 条", "伸出保温层外接地端子".to_string(), false),
                        ],
                    );
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    let bolt_num = bolt_spec
                        .trim()
                        .trim_start_matches(['M', 'm'])
                        .split(['×', 'x', '*'])
                        .next()
                        .and_then(|s| s.parse::<u32>().ok());
                    if bolt_num.is_none_or(|n| n < 10) {
                        errors.push("接地螺栓规格不得低于 M10（SH/T 3097-2017 4.4.4e）".to_string());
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
                let kind = AttachmentKind::GroundLug {
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    count: *count,
                    effective_length_mm: *effective_length_mm,
                    plate_width_mm: *plate_width_mm,
                    plate_thickness_mm: *plate_thickness_mm,
                    bolt_spec: bolt_spec.trim().to_string(),
                    insulation_thickness_mm: *insulation_thickness_mm,
                    axial_datum: Default::default(),
                };
                if let Some(id) = *edit_id {
                    submit_cmd = Some(EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                    });
                } else if let Some(pid) = pctx
                    .as_ref()
                    .map(|p| p.parent_id)
                    .or_else(|| resolve_target_main_id(app))
                {
                    submit_cmd = Some(EngineCommand::AttachToMain {
                        parent_main_id: pid,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                        visual: PartVisual::rgb(218, 178, 62),
                    });
                }
                if act == DialogAction::ConfirmClose {
                    close_clicked = true;
                }
            }
            let gl_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || gl_pid.is_some() {
                let gl_kind = AttachmentKind::GroundLug {
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    count: *count,
                    effective_length_mm: *effective_length_mm,
                    plate_width_mm: *plate_width_mm,
                    plate_thickness_mm: *plate_thickness_mm,
                    bolt_spec: bolt_spec.trim().to_string(),
                    insulation_thickness_mm: *insulation_thickness_mm,
                    axial_datum: Default::default(),
                };
                let gl_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    angle_deg.to_bits().hash(h);
                    (*count).hash(h);
                    effective_length_mm.to_bits().hash(h);
                    plate_width_mm.to_bits().hash(h);
                    plate_thickness_mm.to_bits().hash(h);
                    bolt_spec.hash(h);
                    insulation_thickness_mm.to_bits().hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "ground_lug_param",
                    gl_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: gl_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: gl_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: gl_kind.clone(),
                        visual: PartVisual::rgb(218, 178, 62),
                    },
                );
            }
        }
        ActiveDialog::NameplateAndGround {
            edit_id,
            name,
            material,
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            has_ground_lug,
        } => {
            handled = true;
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let btn = "确定";
            let can_confirm_cell = std::cell::Cell::new(true);
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "nameplate_ground_param",
                "铭牌座与静电接地极 · TSG 21-2016",
                [720.0, 480.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let outreach_mm = *insulation_thickness_mm + 45.0;
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "铭牌支架与接地配置", |ui| {
                                Grid::new("np_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("材料:");
                                        material_picker_ui(
                                            ui,
                                            "np_mat",
                                            material,
                                            shell_mat.as_deref(),
                                            130.0,
                                        );
                                        ui.end_row();
                                        ui.label("轴向安装高(mm):");
                                        ui.add(
                                            egui::DragValue::new(axial_offset_mm)
                                                .range(0.0..=20000.0)
                                                .speed(20.0),
                                        );
                                        ui.end_row();
                                        ui.label("周向方位角(°):");
                                        ui.add(
                                            egui::DragValue::new(angle_deg)
                                                .range(0.0..=360.0)
                                                .speed(5.0),
                                        );
                                        ui.end_row();
                                        ui.label("保温层厚度(mm):");
                                        ui.add(
                                            egui::DragValue::new(insulation_thickness_mm)
                                                .range(0.0..=220.0)
                                                .speed(5.0),
                                        );
                                        ui.end_row();
                                        ui.label("静电接地极:");
                                        ui.checkbox(
                                            has_ground_lug,
                                            "成套配置 M10 铜/不锈钢接地端子",
                                        );
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 185.0);
                        diagrams::draw_nameplate_ground_diagram(
                            ui.painter(),
                            rect,
                            *insulation_thickness_mm,
                            *has_ground_lug,
                            *axial_offset_mm,
                        );
                    });
                    ui.add_space(4.0);
                    let np_std = StandardsCatalog::find_small_accessory("NAMEPLATE_BRACKET");
                    let gl_std = StandardsCatalog::find_small_accessory("GROUND_LUG");
                    let total_acc_kg = np_std.map_or(2.6, |r| r.unit_weight_kg)
                        + if *has_ground_lug {
                            gl_std.map_or(0.45, |r| r.unit_weight_kg)
                        } else {
                            0.0
                        };
                    let std_ref = np_std.map_or("HG/T 20583-2020", |r| r.standard);
                    gh_bottom_summary_bar(
                        ui,
                        &format!("TSG 21 / {std_ref} 合规摘要"),
                        &[
                            ("铭牌幅面", "210×140 mm".to_string(), false),
                            ("支架外伸", format!("{outreach_mm:.0} mm"), true),
                            ("成套参考重", format!("{total_acc_kg:.2} kg"), false),
                            (
                                "接地端子",
                                if *has_ground_lug {
                                    "M10 成套".to_string()
                                } else {
                                    "未配置".to_string()
                                },
                                *has_ground_lug,
                            ),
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
                let kind = AttachmentKind::NameplateAndGround {
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    insulation_thickness_mm: *insulation_thickness_mm,
                    has_ground_lug: *has_ground_lug,
                };
                if let Some(id) = *edit_id {
                    submit_cmd = Some(EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                    });
                } else if let Some(pid) = pctx
                    .as_ref()
                    .map(|p| p.parent_id)
                    .or_else(|| resolve_target_main_id(app))
                {
                    submit_cmd = Some(EngineCommand::AttachToMain {
                        parent_main_id: pid,
                        name: name.clone(),
                        material: material.clone(),
                        kind,
                        visual: PartVisual::rgb(218, 178, 62),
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
            let np_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || np_pid.is_some() {
                let np_kind = AttachmentKind::NameplateAndGround {
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    insulation_thickness_mm: *insulation_thickness_mm,
                    has_ground_lug: *has_ground_lug,
                };
                let np_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    angle_deg.to_bits().hash(h);
                    insulation_thickness_mm.to_bits().hash(h);
                    has_ground_lug.hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "nameplate_ground_param",
                    np_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: np_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: np_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: np_kind.clone(),
                        visual: PartVisual::rgb(218, 178, 62),
                    },
                );
            }
        }
        _ => {}
    }

    state.keep_open = keep_open;
    state.close_clicked = close_clicked;
    if submit_cmd.is_some() {
        state.submit_cmd = submit_cmd;
    }
    state.extra_cmds.extend(extra_cmds);
    handled
}

#[cfg(test)]
mod route_claim_tests {
    use super::*;

    /// D1 回归：独立接地板弹窗打开时处理器必须认领路由（返回 true）
    #[test]
    fn ground_lug_dialog_route_claims_when_open() -> Result<(), String> {
        let mut app = PvStudioApp::new_for_test();
        let ctx = Context::default();
        let mut dlg = ActiveDialog::GroundLug {
            edit_id: None,
            name: "静电接地板".to_string(),
            material: "S30408".to_string(),
            axial_offset_mm: 900.0,
            angle_deg: 120.0,
            count: 2,
            effective_length_mm: 110.0,
            plate_width_mm: 50.0,
            plate_thickness_mm: 10.0,
            bolt_spec: "M10×30".to_string(),
            insulation_thickness_mm: 60.0,
        };
        let mut state = DialogFrameState {
            shell_mat: Some("Q345R".to_string()),
            design_p: 0.6,
            design_t: 100.0,
            corr_a: 2.0,
            weld_phi: 0.85,
            keep_open: true,
            close_clicked: false,
            submit_cmd: None,
            extra_cmds: Vec::new(),
            apply_bg: None,
            apply_scheme: None,
        };
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let mut claimed = false;
        let mut out = ctx.run_ui(raw, |_ui| {
            claimed = try_show_nameplate_ground_dialog(&mut dlg, &mut app, &ctx, &mut state);
        });
        out.textures_delta.clear();
        assert!(
            claimed,
            "独立接地板弹窗打开时处理器必须认领路由（返回 true）"
        );
        Ok(())
    }
}
