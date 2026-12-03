//! 特种与安全附属件三段式参数对话框（保温圈、防冲板/破涡器、支承式支座、安全泄放、夹套盘管、搅拌器、呼吸阀阻火器、牺牲阳极、排净放空）

use super::*;
use pv_standards::CARBON_STEEL_DENSITY_KG_M3;

#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_special_attachment_dialog(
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
        ActiveDialog::InsulationSupportRing {
            edit_id,
            name,
            material,
            axial_start_mm,
            ring_count,
            ring_spacing_mm,
            ring_width_mm,
            ring_thickness_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let can_confirm_cell = std::cell::Cell::new(true);
            let btn = "确定";
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "insul_support_ring_param",
                "保温支承圈 · HG/T 20583-2020",
                [640.0, 415.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);
                    let parent_di = pctx.as_ref().map(|p| p.parent_di_mm).unwrap_or(1400.0);
                    let total_mass = f64::from(*ring_count)
                        * std::f64::consts::PI
                        * ((parent_di + *ring_width_mm) / 1000.0)
                        * (*ring_width_mm / 1000.0)
                        * (*ring_thickness_mm / 1000.0)
                        * CARBON_STEEL_DENSITY_KG_M3;
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "支承圈布设参数", |ui| {
                                Grid::new("isr_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("材料:");
                                        material_picker_ui(
                                            ui,
                                            "isr_mat",
                                            material,
                                            shell_mat.as_deref(),
                                            130.0,
                                        );
                                        ui.end_row();
                                        ui.label("首圈标高(mm):");
                                        ui.add(
                                            egui::DragValue::new(axial_start_mm)
                                                .range(0.0..=20000.0)
                                                .speed(20.0),
                                        );
                                        ui.end_row();
                                        ui.label("圈数 / 圈间距(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(ring_count).range(1..=32));
                                            ui.label("间距:");
                                            ui.add(
                                                egui::DragValue::new(ring_spacing_mm)
                                                    .range(400.0..=4500.0)
                                                    .speed(50.0),
                                            );
                                        });
                                        ui.end_row();
                                        ui.label("外伸宽 / 圈厚(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(ring_width_mm)
                                                    .range(30.0..=200.0)
                                                    .speed(5.0),
                                            );
                                            ui.label("厚:");
                                            ui.add(
                                                egui::DragValue::new(ring_thickness_mm)
                                                    .range(4.0..=20.0)
                                                    .speed(1.0),
                                            );
                                        });
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 175.0);
                        diagrams::draw_insulation_ring_diagram(
                            ui.painter(),
                            rect,
                            *ring_count,
                            *ring_spacing_mm,
                            *ring_width_mm,
                            *ring_thickness_mm,
                        );
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(
                        ui,
                        "支承圈计算摘要",
                        &[
                            ("总圈数", format!("{ring_count} 圈"), false),
                            (
                                "截面规格",
                                format!("{ring_width_mm:.0}×{ring_thickness_mm:.0} mm"),
                                false,
                            ),
                            ("估算总重", format!("{total_mass:.1} kg"), true),
                            ("焊缝形式", "间断 E 类角焊缝".to_string(), false),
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
                let kind = AttachmentKind::InsulationSupportRing {
                    axial_start_mm: *axial_start_mm,
                    ring_count: *ring_count,
                    ring_spacing_mm: *ring_spacing_mm,
                    ring_width_mm: *ring_width_mm,
                    ring_thickness_mm: *ring_thickness_mm,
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
                        visual: PartVisual::rgb(226, 152, 64),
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
            let isr_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || isr_pid.is_some() {
                let isr_kind = AttachmentKind::InsulationSupportRing {
                    axial_start_mm: *axial_start_mm,
                    ring_count: *ring_count,
                    ring_spacing_mm: *ring_spacing_mm,
                    ring_width_mm: *ring_width_mm,
                    ring_thickness_mm: *ring_thickness_mm,
                };
                let isr_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    axial_start_mm.to_bits().hash(h);
                    ring_count.hash(h);
                    ring_spacing_mm.to_bits().hash(h);
                    ring_width_mm.to_bits().hash(h);
                    ring_thickness_mm.to_bits().hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "insul_support_ring_param",
                    isr_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: isr_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: isr_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: isr_kind.clone(),
                        visual: PartVisual::rgb(226, 152, 64),
                    },
                );
            }
        }
        ActiveDialog::InternalBaffleOrPipe {
            edit_id,
            name,
            material,
            baffle_kind,
            axial_offset_mm,
            angle_deg,
            size_mm,
            thickness_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let can_confirm_cell = std::cell::Cell::new(true);
            let btn = "确定";
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "internal_baffle_pipe_param",
                "入口防冲板 / 破涡器 / 液体分布管 · HG/T 20583-2020",
                [665.0, 425.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let est_mass_kg = (*size_mm / 1000.0).powi(2)
                        * (*thickness_mm / 1000.0)
                        * CARBON_STEEL_DENSITY_KG_M3;
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "防冲/导流内件参数", |ui| {
                                Grid::new("baffle_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("内件型式:");
                                        ui.horizontal_wrapped(|ui| {
                                            for bk in InternalBaffleKind::ALL {
                                                if ui
                                                    .radio_value(baffle_kind, bk, bk.label())
                                                    .clicked()
                                                    && edit_id.is_none()
                                                {
                                                    *name = bk.label().to_string();
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("材料:");
                                        material_picker_ui(
                                            ui,
                                            "baf_mat",
                                            material,
                                            shell_mat.as_deref(),
                                            130.0,
                                        );
                                        ui.end_row();
                                        ui.label("轴向位置 / 方位°:");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(axial_offset_mm)
                                                    .range(0.0..=20000.0)
                                                    .speed(20.0),
                                            );
                                            ui.label("°:");
                                            ui.add(
                                                egui::DragValue::new(angle_deg)
                                                    .range(0.0..=360.0)
                                                    .speed(5.0),
                                            );
                                        });
                                        ui.end_row();
                                        ui.label("特征尺寸 / 厚度(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(size_mm)
                                                    .range(80.0..=2500.0)
                                                    .speed(10.0),
                                            );
                                            ui.label("厚:");
                                            ui.add(
                                                egui::DragValue::new(thickness_mm)
                                                    .range(4.0..=24.0)
                                                    .speed(1.0),
                                            );
                                        });
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 175.0);
                        diagrams::draw_internal_baffle_diagram(
                            ui.painter(),
                            rect,
                            baffle_kind.label(),
                            *size_mm,
                            *thickness_mm,
                            *angle_deg,
                        );
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(
                        ui,
                        "内件核算摘要",
                        &[
                            ("型式", baffle_kind.label().to_string(), true),
                            (
                                "特征尺寸",
                                format!("{size_mm:.0}×{thickness_mm:.0} mm"),
                                false,
                            ),
                            ("估算重", format!("{est_mass_kg:.1} kg"), false),
                            ("提示", "按 X 键透视壳内对位".to_string(), false),
                        ],
                    );
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &[]));
                },
                |ui| {
                    dialog_footer_checked_buttons_ui(ui, is_edit, true, btn, can_confirm_cell.get())
                },
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen
                    | DialogAction::ConfirmAndContinue
                    | DialogAction::ConfirmClose
            ) {
                let kind = AttachmentKind::InternalBaffleOrPipe {
                    baffle_kind: *baffle_kind,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    size_mm: *size_mm,
                    thickness_mm: *thickness_mm,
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
                        visual: PartVisual::rgb(132, 168, 224),
                    });
                }
                if act == DialogAction::ConfirmAndContinue {
                    *axial_offset_mm += 500.0;
                } else if act == DialogAction::ConfirmClose {
                    close_clicked = true;
                }
            }
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let ibp_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || ibp_pid.is_some() {
                let ibp_kind = AttachmentKind::InternalBaffleOrPipe {
                    baffle_kind: *baffle_kind,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    size_mm: *size_mm,
                    thickness_mm: *thickness_mm,
                };
                let ibp_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    (*baffle_kind as u8).hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    angle_deg.to_bits().hash(h);
                    size_mm.to_bits().hash(h);
                    thickness_mm.to_bits().hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "internal_baffle_pipe_param",
                    ibp_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: ibp_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: ibp_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: ibp_kind.clone(),
                        visual: PartVisual::rgb(132, 168, 224),
                    },
                );
            }
        }
        ActiveDialog::BracketSupport {
            edit_id,
            name,
            material,
            count,
            support_height_mm,
            base_width_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let matched_brk = BRACKET_SUPPORT_STANDARDS.iter().min_by(|a, b| {
                let ea = (a.height_mm - *support_height_mm).abs()
                    + (a.base_plate_w_mm - *base_width_mm).abs();
                let eb = (b.height_mm - *support_height_mm).abs()
                    + (b.base_plate_w_mm - *base_width_mm).abs();
                ea.total_cmp(&eb)
            });
            let is_edit = edit_id.is_some();
            let can_confirm_cell = std::cell::Cell::new(true);
            let btn = "确定";
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "bracket_support_param",
                "支承式支座 · NB/T 47065.4-2018",
                [680.0, 480.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "支承式支座选型与定位", |ui| {
                                Grid::new("brk_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                    ui.label("标准型号选型:");
                                    egui::ComboBox::from_id_salt("brk_std_cb")
                                        .selected_text(
                                            matched_brk
                                                .map(|b| format!("{}{} ({:.0}kN / H={:.0} B={:.0})", b.support_type, b.size_no, b.max_load_kn, b.height_mm, b.base_plate_w_mm))
                                                .unwrap_or_else(|| "选择 NB/T 47065.4 型号".to_string()),
                                        )
                                        .width(225.0)
                                        .show_ui(ui, |ui| {
                                            for b in BRACKET_SUPPORT_STANDARDS {
                                                let is_cur = matched_brk.is_some_and(|m| m.support_type == b.support_type && m.size_no == b.size_no);
                                                let lbl = format!(
                                                    "{}{} ({}) — {:.0}kN | H={:.0} B={:.0}×{:.0} {} ({:.1}kg)",
                                                    b.support_type,
                                                    b.size_no,
                                                    if b.support_type == "A" { "钢板焊制" } else { "钢管焊制" },
                                                    b.max_load_kn,
                                                    b.height_mm,
                                                    b.base_plate_w_mm,
                                                    b.base_plate_l_mm,
                                                    b.anchor_bolt,
                                                    b.mass_kg,
                                                );
                                                if ui.selectable_label(is_cur, lbl).clicked() {
                                                    *support_height_mm = b.height_mm;
                                                    *base_width_mm = b.base_plate_w_mm;
                                                    *name = format!("支承式支座 {}{}", b.support_type, b.size_no);
                                                }
                                            }
                                        });
                                    ui.end_row();
                                    ui.label("名称:");
                                    ui.text_edit_singleline(name);
                                    ui.end_row();
                                    ui.label("材料:");
                                    material_picker_ui(ui, "brk_mat", material, shell_mat.as_deref(), 130.0);
                                    ui.end_row();
                                    ui.label("数量 / 起始角(°):");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(count).range(2..=8));
                                        ui.label("方位:");
                                        ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                                    });
                                    ui.end_row();
                                    ui.label("支座高度 H(mm):");
                                    ui.add(egui::DragValue::new(support_height_mm).range(150.0..=1800.0).speed(20.0));
                                    ui.end_row();
                                    ui.label("底板宽度 B(mm):");
                                    ui.add(egui::DragValue::new(base_width_mm).range(120.0..=520.0).speed(10.0));
                                    ui.end_row();
                                    ui.label("轴向安装基准(mm):");
                                    ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=10000.0).speed(20.0));
                                    ui.end_row();
                                    ui.label("弧形补强垫板:");
                                    ui.checkbox(has_repad, "附加下封头/壳体弧形补强垫板");
                                    ui.end_row();
                                });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 230.0, 205.0);
                        diagrams::draw_bracket_support_diagram(
                            ui.painter(),
                            rect,
                            false,
                            *count,
                            *support_height_mm,
                            *base_width_mm,
                            *has_repad,
                        );
                    });
                    ui.add_space(4.0);
                    if let Some(b) = matched_brk {
                        let total_kg = b.mass_kg * f64::from(*count);
                        let total_kn = b.max_load_kn * f64::from(*count);
                        Frame::new()
                            .fill(theme::SURFACE_TOP)
                            .stroke(Stroke::new(0.9, theme::BORDER_LIGHT))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    gh_kv_chip(ui, "型号", &format!("{} {}{}", b.standard, b.support_type, b.size_no), true);
                                    gh_kv_chip(ui, "总许用载荷", &format!("{total_kn:.0} kN"), true);
                                    gh_kv_chip(ui, "底板/螺栓", &format!("{:.0}×{:.0} {}", b.base_plate_w_mm, b.base_plate_l_mm, b.anchor_bolt), false);
                                    gh_kv_chip(ui, "总重", &format!("{total_kg:.1} kg"), false);
                                    if ui.small_button("按标准同步尺寸").clicked() {
                                        *support_height_mm = b.height_mm;
                                        *base_width_mm = b.base_plate_w_mm;
                                    }
                                });
                            });
                    }
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &[]));
                },
                |ui| dialog_footer_checked_buttons_ui(ui, is_edit, false, btn, can_confirm_cell.get()),
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
            ) {
                let kind = AttachmentKind::BracketSupport {
                    count: *count,
                    support_height_mm: *support_height_mm,
                    base_width_mm: *base_width_mm,
                    axial_offset_mm: *axial_offset_mm,
                    start_angle_deg: *start_angle_deg,
                    has_repad: *has_repad,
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
                        visual: PartVisual::rgb(156, 184, 72),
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
            let brk_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || brk_pid.is_some() {
                let brk_kind = AttachmentKind::BracketSupport {
                    count: *count,
                    support_height_mm: *support_height_mm,
                    base_width_mm: *base_width_mm,
                    axial_offset_mm: *axial_offset_mm,
                    start_angle_deg: *start_angle_deg,
                    has_repad: *has_repad,
                };
                let brk_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    count.hash(h);
                    support_height_mm.to_bits().hash(h);
                    base_width_mm.to_bits().hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    start_angle_deg.to_bits().hash(h);
                    has_repad.hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "bracket_support_param",
                    brk_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: brk_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: brk_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: brk_kind.clone(),
                        visual: PartVisual::rgb(156, 184, 72),
                    },
                );
            }
        }
        ActiveDialog::SafetyReliefDevice {
            edit_id,
            name,
            material,
            device_kind,
            dn_mm,
            outlet_dn_mm,
            set_pressure_mpa,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            axial_datum,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let rec_pn_bar = if *set_pressure_mpa <= 1.6 {
                16.0
            } else if *set_pressure_mpa <= 2.5 {
                25.0
            } else if *set_pressure_mpa <= 4.0 {
                40.0
            } else if *set_pressure_mpa <= 6.3 {
                63.0
            } else {
                100.0
            };
            let std_flg = StandardsCatalog::find_flange_20592_wn(rec_pn_bar, *dn_mm);
            let dn_u = dn_mm.round().max(20.0) as u32;
            let pn_bar_u = rec_pn_bar.round().max(16.0) as u32;
            let std_sv = StandardsCatalog::find_safety_valve(dn_u, pn_bar_u);
            let std_rd = StandardsCatalog::find_rupture_disc(dn_u, pn_bar_u);
            let is_edit = edit_id.is_some();
            let can_confirm_cell = std::cell::Cell::new(true);
            let btn = "确定";
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "safety_relief_param",
                "安全阀 / 爆破片 · GB/T 12243-2021 / GB/T 567-2012",
                [680.0, 490.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "泄放装置选型与定位", |ui| {
                                Grid::new("psv_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                    ui.label("装置型式:");
                                    ui.horizontal(|ui| {
                                        for dk in SafetyReliefKind::ALL {
                                            ui.radio_value(device_kind, dk, dk.label());
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("位号:");
                                    ui.text_edit_singleline(name);
                                    ui.end_row();
                                    ui.label("材料:");
                                    material_picker_ui(ui, "psv_mat", material, shell_mat.as_deref(), 130.0);
                                    ui.end_row();
                                    ui.label("进口通径 DN:");
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(egui::DragValue::new(dn_mm).range(20.0..=250.0).speed(5.0));
                                        for d in [25.0, 40.0, 50.0, 80.0, 100.0] {
                                            let active = (*dn_mm - d).abs() < 0.5;
                                            if ui.selectable_label(active, format!("DN{d:.0}")).clicked() {
                                                *dn_mm = d;
                                                if *outlet_dn_mm > 0.0
                                                    && let Some(sv) = StandardsCatalog::find_safety_valve(
                                                        d.round() as u32,
                                                        pn_bar_u,
                                                    )
                                                {
                                                    *outlet_dn_mm = f64::from(sv.outlet_dn_mm);
                                                }
                                            }
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("出口通径 DN:");
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(egui::DragValue::new(outlet_dn_mm).range(0.0..=350.0).speed(5.0))
                                            .on_hover_text("0 表示未配置；可按 GB/T 12243 标准表出口 DN 回填");
                                        if let Some(sv) = std_sv
                                            && ui
                                                .small_button(format!("按标准 DN{}", sv.outlet_dn_mm))
                                                .clicked()
                                        {
                                            *outlet_dn_mm = f64::from(sv.outlet_dn_mm);
                                        }
                                        for d in [40.0, 50.0, 65.0, 80.0, 100.0, 150.0] {
                                            let active = (*outlet_dn_mm - d).abs() < 0.5;
                                            if ui.selectable_label(active, format!("DN{d:.0}")).clicked() {
                                                *outlet_dn_mm = d;
                                            }
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("定位基准:");
                                    let datum_row = ui.horizontal(|ui| {
                                        for ad in AxialDatum::ALL {
                                            ui.radio_value(axial_datum, ad, ad.label());
                                        }
                                    });
                                    datum_row.response
                                        .on_hover_text("轴向偏移相对父构件起点（默认）或封头切线 EL 基准");
                                    ui.end_row();
                                    ui.label("整定压力(MPa):");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(set_pressure_mpa).range(0.05..=35.0).speed(0.05));
                                        if design_p > 0.0 && ui.small_button(format!("同设计压力({design_p:.2})")).clicked() {
                                            *set_pressure_mpa = design_p;
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("外伸高度 H(mm):");
                                    ui.add(egui::DragValue::new(projection_mm).range(250.0..=4500.0).speed(10.0));
                                    ui.end_row();
                                    ui.label("轴向距 / 方位°:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                        ui.label("°:");
                                        ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                                    });
                                    ui.end_row();
                                });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 230.0, 210.0);
                        diagrams::draw_safety_relief_diagram(
                            ui.painter(),
                            rect,
                            *device_kind == SafetyReliefKind::RuptureDisc,
                            *dn_mm,
                            *set_pressure_mpa,
                            *projection_mm,
                        );
                    });
                    ui.add_space(4.0);
                    match device_kind {
                        SafetyReliefKind::SafetyValve => {
                            if let Some(sv) = std_sv {
                                gh_bottom_summary_bar(ui, &format!("安全阀标准选型 {}", sv.standard), &[
                                    ("进/出口", format!("DN{} × DN{} PN{}", sv.inlet_dn_mm, sv.outlet_dn_mm, sv.pn_bar), true),
                                    ("喉径 d0", format!("Φ{:.0} mm", sv.orifice_dia_mm), false),
                                    ("中心高", format!("{:.0}×{:.0} mm", sv.inlet_to_center_mm, sv.outlet_to_center_mm), false),
                                    ("参考单重", format!("{:.1} kg", sv.unit_weight_kg), true),
                                ]);
                                ui.add_space(3.0);
                            }
                        }
                        SafetyReliefKind::RuptureDisc => {
                            if let Some(rd) = std_rd {
                                gh_bottom_summary_bar(ui, &format!("爆破片夹持器 {}", rd.standard), &[
                                    ("规格", format!("DN{} PN{}", rd.dn_mm, rd.pn_bar), true),
                                    ("夹持器高", format!("H={:.0} mm", rd.holder_height_mm), false),
                                    ("总成单重", format!("{:.1} kg", rd.assembly_weight_kg), true),
                                ]);
                                ui.add_space(3.0);
                            }
                        }
                        SafetyReliefKind::ValveAndDisc => {
                            if let (Some(sv), Some(rd)) = (std_sv, std_rd) {
                                gh_bottom_summary_bar(ui, "安全阀 + 爆破片串联总成", &[
                                    ("安全阀", format!("DN{}×{} d0=Φ{:.0}", sv.inlet_dn_mm, sv.outlet_dn_mm, sv.orifice_dia_mm), true),
                                    ("夹持器高", format!("H={:.0} mm", rd.holder_height_mm), false),
                                    ("串联总重", format!("{:.1} kg", sv.unit_weight_kg + rd.assembly_weight_kg), true),
                                ]);
                                ui.add_space(3.0);
                            }
                        }
                    }
                    if let Some(f) = std_flg {
                        gh_bottom_summary_bar(ui, "推荐进口配对法兰 HG/T 20592", &[
                            ("规格", format!("WN {} DN{:.0} RF", f.pressure_str, f.dn_mm), true),
                            ("外径/中心圆", format!("D={:.0} K={:.0}", f.flange_od, f.bolt_circle), false),
                            ("螺栓/厚", format!("{}-{} C={:.0}", f.bolt_count, f.bolt_spec, f.flange_thickness), false),
                            ("整定/设计", format!("{set_pressure_mpa:.2}/{design_p:.2} MPa"), !(design_p > 0.0 && *set_pressure_mpa > design_p * 1.001)),
                        ]);
                    } else {
                        gh_bottom_summary_bar(ui, "泄放校核摘要", &[
                            ("整定压力", format!("{set_pressure_mpa:.2} MPa"), true),
                            ("设计压力", format!("{design_p:.2} MPa"), false),
                        ]);
                    }
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("位号不能为空".to_string());
                    }
                    let mut warnings = Vec::new();
                    if design_p > 0.0 && *set_pressure_mpa > design_p * 1.001 {
                        warnings.push(format!("整定压力 {set_pressure_mpa:.2} MPa 高于设计压力 {design_p:.2} MPa（TSG 21-2016 要求 Pset ≤ Pdesign）"));
                    }
                    let relief_std_missing = match device_kind {
                        SafetyReliefKind::SafetyValve => std_sv.is_none(),
                        SafetyReliefKind::RuptureDisc => std_rd.is_none(),
                        SafetyReliefKind::ValveAndDisc => std_sv.is_none() || std_rd.is_none(),
                    };
                    if relief_std_missing {
                        warnings.push(format!("当前整定压力 {set_pressure_mpa:.2} MPa（PN{pn_bar_u}）超出内置泄放装置标准表上限（PN40），请手动核定型号与重量"));
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &warnings));
                },
                |ui| dialog_footer_checked_buttons_ui(ui, is_edit, true, btn, can_confirm_cell.get()),
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen
                    | DialogAction::ConfirmAndContinue
                    | DialogAction::ConfirmClose
            ) {
                let kind = AttachmentKind::SafetyReliefDevice {
                    device_kind: *device_kind,
                    dn_mm: *dn_mm,
                    outlet_dn_mm: *outlet_dn_mm,
                    set_pressure_mpa: *set_pressure_mpa,
                    projection_mm: *projection_mm,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    axial_datum: *axial_datum,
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
                        visual: PartVisual::rgb(228, 66, 62),
                    });
                }
                if act == DialogAction::ConfirmAndContinue {
                    *name = next_incremented_tag(name);
                    *angle_deg = (*angle_deg + 90.0) % 360.0;
                } else if act == DialogAction::ConfirmClose {
                    close_clicked = true;
                }
            }
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let srd_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || srd_pid.is_some() {
                let srd_kind = AttachmentKind::SafetyReliefDevice {
                    device_kind: *device_kind,
                    dn_mm: *dn_mm,
                    outlet_dn_mm: *outlet_dn_mm,
                    set_pressure_mpa: *set_pressure_mpa,
                    projection_mm: *projection_mm,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    axial_datum: *axial_datum,
                };
                let srd_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    (*device_kind as u8).hash(h);
                    dn_mm.to_bits().hash(h);
                    outlet_dn_mm.to_bits().hash(h);
                    set_pressure_mpa.to_bits().hash(h);
                    projection_mm.to_bits().hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    angle_deg.to_bits().hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "safety_relief_param",
                    srd_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: srd_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: srd_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: srd_kind.clone(),
                        visual: PartVisual::rgb(228, 66, 62),
                    },
                );
            }
        }
        ActiveDialog::ExternalJacketOrCoil {
            edit_id,
            name,
            material,
            jacket_kind,
            axial_start_mm,
            jacket_length_mm,
            gap_or_pipe_dn_mm,
            wall_thickness_mm,
            coil_pitch_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let can_confirm_cell = std::cell::Cell::new(true);
            let btn = "确定";
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "external_jacket_coil_param",
                "整体夹套 / 外半管盘管 · NB/T 47003.1 / HG/T 20583",
                [675.0, 450.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);
                    let turns = if *jacket_kind == JacketKind::HalfPipeCoil {
                        (*jacket_length_mm / (*coil_pitch_mm).max(40.0)).round() as u32
                    } else {
                        0
                    };
                    let parent_di = pctx.as_ref().map(|p| p.parent_di_mm).unwrap_or(1400.0);
                    let heat_area_m2 =
                        std::f64::consts::PI * (parent_di / 1000.0) * (*jacket_length_mm / 1000.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "夹套/盘管结构参数", |ui| {
                                Grid::new("jk_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("夹套型式:");
                                        ui.horizontal_wrapped(|ui| {
                                            for jk in JacketKind::ALL {
                                                if ui
                                                    .radio_value(jacket_kind, jk, jk.label())
                                                    .clicked()
                                                    && edit_id.is_none()
                                                {
                                                    *name = jk.label().to_string();
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("材料:");
                                        material_picker_ui(
                                            ui,
                                            "jk_mat",
                                            material,
                                            shell_mat.as_deref(),
                                            130.0,
                                        );
                                        ui.end_row();
                                        ui.label("起始标高 / 覆盖长:");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(axial_start_mm)
                                                    .range(0.0..=20000.0)
                                                    .speed(20.0),
                                            );
                                            ui.label("L:");
                                            ui.add(
                                                egui::DragValue::new(jacket_length_mm)
                                                    .range(200.0..=20000.0)
                                                    .speed(50.0),
                                            );
                                        });
                                        ui.end_row();
                                        ui.label("间隙或半管DN / 壁厚:");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(gap_or_pipe_dn_mm)
                                                    .range(25.0..=180.0)
                                                    .speed(5.0),
                                            );
                                            ui.label("δ:");
                                            ui.add(
                                                egui::DragValue::new(wall_thickness_mm)
                                                    .range(4.0..=30.0)
                                                    .speed(0.5),
                                            );
                                        });
                                        ui.end_row();
                                        if *jacket_kind == JacketKind::HalfPipeCoil {
                                            ui.label("半管螺距(mm):");
                                            ui.add(
                                                egui::DragValue::new(coil_pitch_mm)
                                                    .range(80.0..=500.0)
                                                    .speed(10.0),
                                            );
                                            ui.end_row();
                                        }
                                    });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 190.0);
                        diagrams::draw_jacket_coil_diagram(
                            ui.painter(),
                            rect,
                            *jacket_kind == JacketKind::HalfPipeCoil,
                            *jacket_length_mm,
                            *gap_or_pipe_dn_mm,
                            *wall_thickness_mm,
                            *coil_pitch_mm,
                        );
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(
                        ui,
                        "换热夹套摘要",
                        &[
                            ("型式", jacket_kind.label().to_string(), true),
                            ("覆盖面积", format!("{heat_area_m2:.2} m²"), true),
                            (
                                "圈数",
                                if turns > 0 {
                                    format!("约 {turns} 圈")
                                } else {
                                    "整体/蜂窝".to_string()
                                },
                                false,
                            ),
                            ("壁厚", format!("δ{wall_thickness_mm:.1} mm"), false),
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
                let kind = AttachmentKind::ExternalJacketOrCoil {
                    jacket_kind: *jacket_kind,
                    axial_start_mm: *axial_start_mm,
                    jacket_length_mm: *jacket_length_mm,
                    gap_or_pipe_dn_mm: *gap_or_pipe_dn_mm,
                    wall_thickness_mm: *wall_thickness_mm,
                    coil_pitch_mm: *coil_pitch_mm,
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
                        visual: PartVisual::rgba(232, 146, 56, 210),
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
            let ejc_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || ejc_pid.is_some() {
                let ejc_kind = AttachmentKind::ExternalJacketOrCoil {
                    jacket_kind: *jacket_kind,
                    axial_start_mm: *axial_start_mm,
                    jacket_length_mm: *jacket_length_mm,
                    gap_or_pipe_dn_mm: *gap_or_pipe_dn_mm,
                    wall_thickness_mm: *wall_thickness_mm,
                    coil_pitch_mm: *coil_pitch_mm,
                };
                let ejc_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    (*jacket_kind as u8).hash(h);
                    axial_start_mm.to_bits().hash(h);
                    jacket_length_mm.to_bits().hash(h);
                    gap_or_pipe_dn_mm.to_bits().hash(h);
                    wall_thickness_mm.to_bits().hash(h);
                    coil_pitch_mm.to_bits().hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "external_jacket_coil_param",
                    ejc_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: ejc_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: ejc_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: ejc_kind.clone(),
                        visual: PartVisual::rgba(232, 146, 56, 210),
                    },
                );
            }
        }
        ActiveDialog::AgitatorAssembly {
            edit_id,
            name,
            material,
            shaft_diameter_mm,
            shaft_length_mm,
            impeller_diameter_mm,
            impeller_stages,
            motor_power_kw,
            axial_mount_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let can_confirm_cell = std::cell::Cell::new(true);
            let btn = "确定";
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "agitator_param",
                "顶置搅拌器总成 · HG/T 20569-2013",
                [660.0, 425.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_mount_mm);
                    ui.add_space(4.0);
                    let parent_di = pctx.as_ref().map(|p| p.parent_di_mm).unwrap_or(1600.0);
                    let d_ratio = *impeller_diameter_mm / parent_di.max(1.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "搅拌轴、桨叶与驱动配置", |ui| {
                                Grid::new("agit_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                    ui.label("名称:");
                                    ui.text_edit_singleline(name);
                                    ui.end_row();
                                    ui.label("材料:");
                                    material_picker_ui(ui, "agit_mat", material, shell_mat.as_deref(), 130.0);
                                    ui.end_row();
                                    ui.label("轴径 Φ / 插入长 L:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(shaft_diameter_mm).range(25.0..=180.0).speed(5.0));
                                        ui.label("L:");
                                        ui.add(egui::DragValue::new(shaft_length_mm).range(500.0..=8000.0).speed(50.0));
                                    });
                                    ui.end_row();
                                    ui.label("桨叶 Φ / 层数:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(impeller_diameter_mm).range(200.0..=3000.0).speed(20.0));
                                        ui.label("层:");
                                        ui.add(egui::DragValue::new(impeller_stages).range(1..=4));
                                    });
                                    ui.end_row();
                                    ui.label("电机功率 / 安装标高:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(motor_power_kw).range(0.75..=250.0).speed(0.5));
                                        ui.label("kW  EL:");
                                        ui.add(egui::DragValue::new(axial_mount_mm).range(0.0..=20000.0).speed(50.0));
                                    });
                                    ui.end_row();
                                });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 175.0);
                        diagrams::draw_agitator_diagram(
                            ui.painter(),
                            rect,
                            *shaft_diameter_mm,
                            *shaft_length_mm,
                            *impeller_diameter_mm,
                            *impeller_stages,
                            *motor_power_kw,
                        );
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(ui, "搅拌校核摘要", &[
                        ("驱动功率", format!("{motor_power_kw:.1} kW"), true),
                        ("搅拌轴", format!("Φ{shaft_diameter_mm:.0}×{shaft_length_mm:.0}"), false),
                        ("桨径比 d/Di", format!("{d_ratio:.2}"), d_ratio > 0.85),
                        ("桨叶层数", format!("{impeller_stages} 层"), false),
                    ]);
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    if *impeller_diameter_mm >= parent_di {
                        errors.push(format!("桨叶直径 {impeller_diameter_mm:.0}mm ≥ 父筒体内径 {parent_di:.0}mm，无法安装"));
                    }
                    let mut warnings = Vec::new();
                    if d_ratio > 0.80 && *impeller_diameter_mm < parent_di {
                        warnings.push(format!("桨径比 d/Di = {d_ratio:.2} 偏大，注意与内件/盘管避让"));
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &warnings));
                },
                |ui| dialog_footer_checked_buttons_ui(ui, is_edit, false, btn, can_confirm_cell.get()),
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
            ) {
                let kind = AttachmentKind::AgitatorAssembly {
                    shaft_diameter_mm: *shaft_diameter_mm,
                    shaft_length_mm: *shaft_length_mm,
                    impeller_diameter_mm: *impeller_diameter_mm,
                    impeller_stages: *impeller_stages,
                    motor_power_kw: *motor_power_kw,
                    axial_mount_mm: *axial_mount_mm,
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
                        visual: PartVisual::rgb(88, 128, 198),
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
            let agit_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || agit_pid.is_some() {
                let agit_kind = AttachmentKind::AgitatorAssembly {
                    shaft_diameter_mm: *shaft_diameter_mm,
                    shaft_length_mm: *shaft_length_mm,
                    impeller_diameter_mm: *impeller_diameter_mm,
                    impeller_stages: *impeller_stages,
                    motor_power_kw: *motor_power_kw,
                    axial_mount_mm: *axial_mount_mm,
                };
                let agit_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    shaft_diameter_mm.to_bits().hash(h);
                    shaft_length_mm.to_bits().hash(h);
                    impeller_diameter_mm.to_bits().hash(h);
                    impeller_stages.hash(h);
                    motor_power_kw.to_bits().hash(h);
                    axial_mount_mm.to_bits().hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "agitator_param",
                    agit_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: agit_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: agit_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: agit_kind.clone(),
                        visual: PartVisual::rgb(88, 128, 198),
                    },
                );
            }
        }
        ActiveDialog::BreatherAndArrestor {
            edit_id,
            name,
            material,
            dn_mm,
            outlet_dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            has_flame_arrestor,
            axial_datum,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let can_confirm_cell = std::cell::Cell::new(true);
            let btn = "确定";
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "breather_arrestor_param",
                "呼吸阀 + 阻火器 · GB/T 13347-2010 / SY/T 0511.1-2010",
                [675.0, 455.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let std_flg = pv_standards::FlangeCatalog::find_20592_wn(10.0, *dn_mm)
                        .or_else(|| pv_standards::FlangeCatalog::find_20592_pl(10.0, *dn_mm));
                    let std_ba = StandardsCatalog::find_breather_arrestor(
                        if *has_flame_arrestor {
                            "COMBINED"
                        } else {
                            "BREATHER"
                        },
                        dn_mm.round().max(50.0) as u32,
                    );
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "呼吸阀与阻火器选型", |ui| {
                                Grid::new("bv_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("位号:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("材料:");
                                        material_picker_ui(
                                            ui,
                                            "bv_mat",
                                            material,
                                            shell_mat.as_deref(),
                                            130.0,
                                        );
                                        ui.end_row();
                                        ui.label("常用 DN 速选:");
                                        ui.horizontal_wrapped(|ui| {
                                            for d in [50.0, 80.0, 100.0, 150.0, 200.0, 250.0] {
                                                let active = (*dn_mm - d).abs() < 1.0;
                                                if ui
                                                    .selectable_label(active, format!("DN{d:.0}"))
                                                    .clicked()
                                                {
                                                    *dn_mm = d;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("通径 DN / 外伸 H:");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(dn_mm)
                                                    .range(50.0..=350.0)
                                                    .speed(10.0),
                                            );
                                            ui.label("H:");
                                            ui.add(
                                                egui::DragValue::new(projection_mm)
                                                    .range(250.0..=4500.0)
                                                    .speed(10.0),
                                            );
                                        });
                                        ui.end_row();
                                        ui.label("出口 DN(mm):");
                                        ui.add(
                                            egui::DragValue::new(outlet_dn_mm)
                                                .range(0.0..=350.0)
                                                .speed(5.0),
                                        )
                                        .on_hover_text("呼出侧出口通径；0 表示与进口同径");
                                        ui.end_row();
                                        ui.label("轴向距 / 方位°:");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(axial_offset_mm)
                                                    .range(0.0..=20000.0)
                                                    .speed(20.0),
                                            );
                                            ui.label("°:");
                                            ui.add(
                                                egui::DragValue::new(angle_deg)
                                                    .range(0.0..=360.0)
                                                    .speed(5.0),
                                            );
                                        });
                                        ui.end_row();
                                        ui.label("定位基准:");
                                        ui.horizontal(|ui| {
                                            for ad in AxialDatum::ALL {
                                                ui.radio_value(axial_datum, ad, ad.label());
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("成套阻火器:");
                                        ui.checkbox(
                                            has_flame_arrestor,
                                            "底部串联波纹板阻火器（易燃介质标配）",
                                        );
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 195.0);
                        diagrams::draw_breather_arrestor_diagram(
                            ui.painter(),
                            rect,
                            *dn_mm,
                            *projection_mm,
                            *has_flame_arrestor,
                        );
                    });
                    ui.add_space(4.0);
                    if let Some(ba) = std_ba {
                        gh_bottom_summary_bar(
                            ui,
                            &format!("标准成套选型 {}", ba.standard),
                            &[
                                (
                                    "规格",
                                    format!(
                                        "DN{} ({})",
                                        ba.dn_mm,
                                        if *has_flame_arrestor {
                                            "呼吸阀+阻火器"
                                        } else {
                                            "呼吸阀"
                                        }
                                    ),
                                    true,
                                ),
                                (
                                    "外形尺寸",
                                    format!(
                                        "Φ{:.0}×H{:.0} mm",
                                        ba.outer_dia_mm, ba.total_height_mm
                                    ),
                                    false,
                                ),
                                ("参考单重", format!("{:.1} kg", ba.unit_weight_kg), true),
                            ],
                        );
                        ui.add_space(3.0);
                    }
                    if let Some(f) = std_flg {
                        gh_bottom_summary_bar(
                            ui,
                            "配对法兰 HG/T 20592 PN10",
                            &[
                                (
                                    "外径/中心圆",
                                    format!("D={:.0} K={:.0}", f.flange_od, f.bolt_circle),
                                    true,
                                ),
                                (
                                    "螺栓孔",
                                    format!(
                                        "{}-Φ{:.0} ({})",
                                        f.bolt_count, f.bolt_hole_dia, f.bolt_spec
                                    ),
                                    false,
                                ),
                                (
                                    "法兰厚/重",
                                    format!(
                                        "C={:.0} / {:.1}kg",
                                        f.flange_thickness,
                                        f.mass_kg.unwrap_or(0.0)
                                    ),
                                    false,
                                ),
                            ],
                        );
                    }
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("位号不能为空".to_string());
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &[]));
                },
                |ui| {
                    dialog_footer_checked_buttons_ui(ui, is_edit, true, btn, can_confirm_cell.get())
                },
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen
                    | DialogAction::ConfirmAndContinue
                    | DialogAction::ConfirmClose
            ) {
                let kind = AttachmentKind::BreatherAndArrestor {
                    dn_mm: *dn_mm,
                    outlet_dn_mm: *outlet_dn_mm,
                    projection_mm: *projection_mm,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    has_flame_arrestor: *has_flame_arrestor,
                    axial_datum: *axial_datum,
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
                        visual: PartVisual::rgb(64, 178, 198),
                    });
                }
                if act == DialogAction::ConfirmAndContinue {
                    *name = next_incremented_tag(name);
                    *angle_deg = (*angle_deg + 180.0) % 360.0;
                } else if act == DialogAction::ConfirmClose {
                    close_clicked = true;
                }
            }
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let ba_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || ba_pid.is_some() {
                let ba_kind = AttachmentKind::BreatherAndArrestor {
                    dn_mm: *dn_mm,
                    outlet_dn_mm: *outlet_dn_mm,
                    projection_mm: *projection_mm,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    has_flame_arrestor: *has_flame_arrestor,
                    axial_datum: *axial_datum,
                };
                let ba_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    dn_mm.to_bits().hash(h);
                    outlet_dn_mm.to_bits().hash(h);
                    projection_mm.to_bits().hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    angle_deg.to_bits().hash(h);
                    has_flame_arrestor.hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "breather_arrestor_param",
                    ba_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: ba_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: ba_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: ba_kind.clone(),
                        visual: PartVisual::rgb(64, 178, 198),
                    },
                );
            }
        }
        ActiveDialog::CathodicAnode {
            edit_id,
            name,
            material,
            count,
            anode_length_mm,
            unit_weight_kg,
            axial_start_mm,
            axial_spacing_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let can_confirm_cell = std::cell::Cell::new(true);
            let btn = "确定";
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "cathodic_anode_param",
                "牺牲阳极防腐块组 · GB/T 4948-2002",
                [645.0, 410.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);
                    let total_kg = f64::from(*count) * *unit_weight_kg;
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "牺牲阳极参数配置", |ui| {
                                Grid::new("ca_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("名称 / 合金牌号:");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::TextEdit::singleline(name)
                                                    .desired_width(120.0),
                                            );
                                            ui.add(
                                                egui::TextEdit::singleline(material)
                                                    .desired_width(72.0),
                                            );
                                        });
                                        ui.end_row();
                                        ui.label("数量 / 单块重(kg):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(count).range(1..=32));
                                            ui.label("单重:");
                                            ui.add(
                                                egui::DragValue::new(unit_weight_kg)
                                                    .range(2.0..=50.0)
                                                    .speed(1.0),
                                            );
                                        });
                                        ui.end_row();
                                        ui.label("单块长度(mm):");
                                        ui.add(
                                            egui::DragValue::new(anode_length_mm)
                                                .range(150.0..=1200.0)
                                                .speed(20.0),
                                        );
                                        ui.end_row();
                                        ui.label("起始标高 / 间距:");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(axial_start_mm)
                                                    .range(0.0..=20000.0)
                                                    .speed(20.0),
                                            );
                                            ui.label("间距:");
                                            ui.add(
                                                egui::DragValue::new(axial_spacing_mm)
                                                    .range(100.0..=3000.0)
                                                    .speed(20.0),
                                            );
                                        });
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 170.0);
                        diagrams::draw_cathodic_anode_diagram(
                            ui.painter(),
                            rect,
                            *count,
                            *anode_length_mm,
                            *axial_start_mm,
                        );
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(
                        ui,
                        "阴极保护摘要",
                        &[
                            ("合金牌号", material.clone(), false),
                            ("块数", format!("{count} 块"), false),
                            ("阳极总净重", format!("{total_kg:.1} kg"), true),
                            ("布设间距", format!("{axial_spacing_mm:.0} mm"), false),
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
                let kind = AttachmentKind::CathodicAnode {
                    count: *count,
                    anode_length_mm: *anode_length_mm,
                    unit_weight_kg: *unit_weight_kg,
                    axial_start_mm: *axial_start_mm,
                    axial_spacing_mm: *axial_spacing_mm,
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
                        visual: PartVisual::rgb(176, 186, 198),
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
            let ca_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || ca_pid.is_some() {
                let ca_kind = AttachmentKind::CathodicAnode {
                    count: *count,
                    anode_length_mm: *anode_length_mm,
                    unit_weight_kg: *unit_weight_kg,
                    axial_start_mm: *axial_start_mm,
                    axial_spacing_mm: *axial_spacing_mm,
                };
                let ca_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    count.hash(h);
                    anode_length_mm.to_bits().hash(h);
                    unit_weight_kg.to_bits().hash(h);
                    axial_start_mm.to_bits().hash(h);
                    axial_spacing_mm.to_bits().hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "cathodic_anode_param",
                    ca_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: ca_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: ca_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: ca_kind.clone(),
                        visual: PartVisual::rgb(176, 186, 198),
                    },
                );
            }
        }
        ActiveDialog::DrainAndVentSet {
            edit_id,
            name,
            material,
            dn_mm,
            outlet_dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            has_siphon_or_elbow,
            elbow_drop_height_mm,
            has_skirt_sleeve,
            axial_datum,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let can_confirm_cell = std::cell::Cell::new(true);
            let btn = "确定";
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "drain_vent_param",
                "排净口 / 放空口 / 虹吸弯管 · HG/T 20583-2020",
                [675.0, 470.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let std_flg = pv_standards::FlangeCatalog::find_20592_wn(
                        (*pn_mpa * 10.0).max(2.5),
                        *dn_mm,
                    );
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "排净/放空接管规格与定位", |ui| {
                                Grid::new("dv_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("位号:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("材料:");
                                        material_picker_ui(
                                            ui,
                                            "dv_mat",
                                            material,
                                            shell_mat.as_deref(),
                                            130.0,
                                        );
                                        ui.end_row();
                                        ui.label("常用 DN 速选:");
                                        ui.horizontal_wrapped(|ui| {
                                            for d in [20.0, 25.0, 40.0, 50.0, 80.0] {
                                                let active = (*dn_mm - d).abs() < 1.0;
                                                if ui
                                                    .selectable_label(active, format!("DN{d:.0}"))
                                                    .clicked()
                                                {
                                                    *dn_mm = d;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("通径 DN / PN:");
                                        ui.horizontal_wrapped(|ui| {
                                            ui.add(
                                                egui::DragValue::new(dn_mm)
                                                    .range(15.0..=150.0)
                                                    .speed(5.0),
                                            );
                                            ui.label("PN:");
                                            ui.add(
                                                egui::DragValue::new(pn_mpa)
                                                    .range(0.25..=16.0)
                                                    .speed(0.1),
                                            );
                                            for p in [1.0, 1.6, 2.5, 4.0] {
                                                if ui
                                                    .selectable_label(
                                                        (*pn_mpa - p).abs() < 0.05,
                                                        format!("{p}"),
                                                    )
                                                    .clicked()
                                                {
                                                    *pn_mpa = p;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("外伸高度 H(mm):");
                                        ui.add(
                                            egui::DragValue::new(projection_mm)
                                                .range(200.0..=4000.0)
                                                .speed(10.0),
                                        );
                                        ui.end_row();
                                        ui.label("轴向距 / 方位°:");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(axial_offset_mm)
                                                    .range(0.0..=20000.0)
                                                    .speed(20.0),
                                            );
                                            ui.label("°:");
                                            ui.add(
                                                egui::DragValue::new(angle_deg)
                                                    .range(0.0..=360.0)
                                                    .speed(5.0),
                                            );
                                        });
                                        ui.end_row();
                                        ui.label("出口 DN(mm):");
                                        ui.add(
                                            egui::DragValue::new(outlet_dn_mm).range(0.0..=200.0).speed(5.0),
                                        )
                                            .on_hover_text("0 表示与进口同径");
                                        ui.end_row();
                                        ui.label("定位基准:");
                                        ui.horizontal(|ui| {
                                            for ad in AxialDatum::ALL {
                                                ui.radio_value(axial_datum, ad, ad.label());
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("90° 排净弯管:");
                                        ui.checkbox(
                                            has_siphon_or_elbow,
                                            "附加底部 90° 引出弯管 / 虹吸管",
                                        );
                                        ui.end_row();
                                        if *has_siphon_or_elbow {
                                            ui.label("弯管下垂高度 H_drop(mm):");
                                            ui.add(
                                                egui::DragValue::new(elbow_drop_height_mm)
                                                    .range(0.0..=3000.0)
                                                    .speed(10.0),
                                            )
                                                .on_hover_text("90° 弯管向下引出的垂直段高度；0 按外伸参数默认绘制");
                                            ui.end_row();
                                            ui.label("穿裙座套管:");
                                            ui.checkbox(
                                                has_skirt_sleeve,
                                                "排净弯管穿裙座并配加强套管引出",
                                            );
                                            ui.end_row();
                                        }
                                    });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 200.0);
                        let is_vent = name.contains("放空") || name.contains("排气");
                        diagrams::draw_drain_vent_diagram(
                            ui.painter(),
                            rect,
                            is_vent,
                            *has_siphon_or_elbow,
                            *dn_mm,
                            *projection_mm,
                        );
                    });
                    ui.add_space(4.0);
                    if let Some(f) = std_flg {
                        gh_bottom_summary_bar(
                            ui,
                            "配对管法兰 HG/T 20592 WN",
                            &[
                                (
                                    "外径/中心圆",
                                    format!("D={:.0} K={:.0}", f.flange_od, f.bolt_circle),
                                    true,
                                ),
                                (
                                    "螺栓孔",
                                    format!(
                                        "{}-Φ{:.0} ({})",
                                        f.bolt_count, f.bolt_hole_dia, f.bolt_spec
                                    ),
                                    false,
                                ),
                                (
                                    "厚/总高/重",
                                    format!(
                                        "C={:.0} H={:.0} {:.1}kg",
                                        f.flange_thickness,
                                        f.total_height,
                                        f.mass_kg.unwrap_or(0.0)
                                    ),
                                    false,
                                ),
                            ],
                        );
                    }
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("位号不能为空".to_string());
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &[]));
                },
                |ui| {
                    dialog_footer_checked_buttons_ui(ui, is_edit, true, btn, can_confirm_cell.get())
                },
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen
                    | DialogAction::ConfirmAndContinue
                    | DialogAction::ConfirmClose
            ) {
                let kind = AttachmentKind::DrainAndVentSet {
                    dn_mm: *dn_mm,
                    outlet_dn_mm: *outlet_dn_mm,
                    projection_mm: *projection_mm,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    pn_mpa: *pn_mpa,
                    has_siphon_or_elbow: *has_siphon_or_elbow,
                    elbow_drop_height_mm: *elbow_drop_height_mm,
                    has_skirt_sleeve: *has_skirt_sleeve,
                    axial_datum: *axial_datum,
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
                        visual: PartVisual::rgb(72, 168, 186),
                    });
                }
                if act == DialogAction::ConfirmAndContinue {
                    *name = next_incremented_tag(name);
                    *axial_offset_mm += 400.0;
                } else if act == DialogAction::ConfirmClose {
                    close_clicked = true;
                }
            }
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let dv_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || dv_pid.is_some() {
                let dv_kind = AttachmentKind::DrainAndVentSet {
                    dn_mm: *dn_mm,
                    outlet_dn_mm: *outlet_dn_mm,
                    projection_mm: *projection_mm,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    pn_mpa: *pn_mpa,
                    has_siphon_or_elbow: *has_siphon_or_elbow,
                    elbow_drop_height_mm: *elbow_drop_height_mm,
                    has_skirt_sleeve: *has_skirt_sleeve,
                    axial_datum: *axial_datum,
                };
                let dv_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    dn_mm.to_bits().hash(h);
                    outlet_dn_mm.to_bits().hash(h);
                    projection_mm.to_bits().hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    angle_deg.to_bits().hash(h);
                    pn_mpa.to_bits().hash(h);
                    has_siphon_or_elbow.hash(h);
                    elbow_drop_height_mm.to_bits().hash(h);
                    has_skirt_sleeve.hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "drain_vent_param",
                    dv_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: dv_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: dv_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: dv_kind.clone(),
                        visual: PartVisual::rgb(72, 168, 186),
                    },
                );
            }
        }
        ActiveDialog::CustomPart {
            edit_id,
            name,
            part_no,
            material,
            shape_mode,
            length_mm,
            width_mm,
            height_mm,
            od_mm,
            id_mm,
            profile_text,
            mesh_path,
            mesh_scale,
            imported_brep,
            add_cylindrical_cut,
            cut_origin_mm,
            cut_radius_mm,
            cut_height_mm,
            axial_offset_mm,
            angle_deg,
            radial_offset_mm,
            rot_deg,
            use_override_weight,
            override_weight_kg,
            is_purchased,
            remark,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let title = if edit_id.is_some() {
                "编辑自定义非标部件 / 外购件"
            } else {
                "新增自定义非标部件 / 外购件（计重进 BOM/报价/DXF/STEP）"
            };
            let is_edit = edit_id.is_some();
            let can_confirm_cell = std::cell::Cell::new(true);
            let btn = "确定";
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "custom_part_param",
                title,
                [560.0, 535.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label("几何形态:");
                        ui.selectable_value(shape_mode, 0, "长方体");
                        ui.selectable_value(shape_mode, 1, "圆柱/圆管");
                        ui.selectable_value(shape_mode, 2, "2D回转截面");
                        ui.selectable_value(shape_mode, 3, "导入模型(STL/OBJ/STEP)");
                    });
                    ui.separator();
                    Grid::new("custom_part_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                        ui.label("部件名称 / 图号:");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(name).desired_width(140.0));
                            ui.add(egui::TextEdit::singleline(part_no).desired_width(140.0));
                        });
                        ui.end_row();
                        ui.label("材料牌号:");
                        material_picker_ui(ui, "cust_mat", material, shell_mat.as_deref(), 140.0);
                        ui.end_row();
                        match *shape_mode {
                            0 => {
                                ui.label("长×宽×高(mm):");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(length_mm).range(10.0..=20000.0).speed(5.0).prefix("L:"));
                                    ui.add(egui::DragValue::new(width_mm).range(10.0..=20000.0).speed(5.0).prefix("W:"));
                                    ui.add(egui::DragValue::new(height_mm).range(10.0..=20000.0).speed(5.0).prefix("H:"));
                                });
                                ui.end_row();
                            }
                            1 => {
                                ui.label("外径/内径/长(mm):");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(od_mm).range(10.0..=10000.0).speed(2.0).prefix("OD:"));
                                    ui.add(egui::DragValue::new(id_mm).range(0.0..=9990.0).speed(2.0).prefix("ID:"));
                                    ui.add(egui::DragValue::new(length_mm).range(10.0..=20000.0).speed(5.0).prefix("L:"));
                                });
                                ui.end_row();
                            }
                            2 => {
                                ui.label("回转轮廓(每行 r,z):");
                                ui.add(egui::TextEdit::multiline(profile_text).desired_rows(4).desired_width(240.0));
                                ui.end_row();
                            }
                            _ => {
                                ui.label("模型路径 (STL/OBJ/STEP):");
                                ui.add(egui::TextEdit::singleline(mesh_path).desired_width(260.0));
                                ui.end_row();
                                ui.label("网格比例:");
                                ui.horizontal(|ui| {
                                    ui.selectable_value(mesh_scale, 1.0, "1× (mm)");
                                    ui.selectable_value(mesh_scale, 1000.0, "1000× (m→mm)");
                                });
                                ui.end_row();
                                if let Some(pv_model::CustomPartShape::ImportedBrep {
                                    source_file,
                                    ..
                                }) = imported_brep.as_ref()
                                    && mesh_path.trim() == source_file.trim()
                                {
                                    ui.label("特征编辑:");
                                    ui.checkbox(add_cylindrical_cut, "追加圆柱切除");
                                    ui.end_row();
                                    if *add_cylindrical_cut {
                                        ui.label("刀具中心 X/Y/Z (mm):");
                                        ui.horizontal(|ui| {
                                            for coordinate in cut_origin_mm.iter_mut() {
                                                ui.add(egui::DragValue::new(coordinate).speed(1.0));
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("切除半径 / 高度 (mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(
                                                egui::DragValue::new(cut_radius_mm)
                                                    .range(0.1..=10000.0),
                                            );
                                            ui.add(
                                                egui::DragValue::new(cut_height_mm)
                                                    .range(0.1..=50000.0),
                                            );
                                        });
                                        ui.end_row();
                                    }
                                }
                            }
                        }
                        ui.label("轴向 / 方位 / 径向:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(axial_offset_mm).range(-5000.0..=50000.0).speed(10.0).prefix("Z:"));
                            ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(2.0).suffix("°"));
                            ui.add(egui::DragValue::new(radial_offset_mm).range(0.0..=20000.0).speed(5.0).prefix("R:"));
                        });
                        ui.end_row();
                        ui.label("局部旋转 XYZ(°):");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut rot_deg[0]).range(-180.0..=180.0).speed(1.0).prefix("X:"));
                            ui.add(egui::DragValue::new(&mut rot_deg[1]).range(-180.0..=180.0).speed(1.0).prefix("Y:"));
                            ui.add(egui::DragValue::new(&mut rot_deg[2]).range(-180.0..=180.0).speed(1.0).prefix("Z:"));
                        });
                        ui.end_row();
                        ui.label("净重与采购属性:");
                        ui.horizontal(|ui| {
                            ui.checkbox(use_override_weight, "手填净重");
                            if *use_override_weight {
                                ui.add(egui::DragValue::new(override_weight_kg).range(0.0..=50000.0).speed(0.5).suffix(" kg"));
                            }
                            ui.checkbox(is_purchased, "外购件");
                        });
                        ui.end_row();
                        ui.label("工程备注:");
                        ui.add(egui::TextEdit::singleline(remark).desired_width(260.0));
                        ui.end_row();
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("提示：挂载后可在「设置 → 企业数据库 → 自定义元件复用库」中一键存入 .pvedb 供其他设备复用。")
                            .size(10.5)
                            .color(theme::TEXT_MUTED),
                    );
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("部件名称不能为空".to_string());
                    }
                    if *add_cylindrical_cut
                        && (!cut_origin_mm.iter().all(|value| value.is_finite())
                            || !cut_radius_mm.is_finite()
                            || *cut_radius_mm <= 0.0
                            || !cut_height_mm.is_finite()
                            || *cut_height_mm <= 0.0)
                    {
                        errors.push("圆柱切除特征的中心、半径和高度必须为有效数值".to_string());
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &[]));
                },
                |ui| dialog_footer_checked_buttons_ui(ui, is_edit, true, btn, can_confirm_cell.get()),
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen
                    | DialogAction::ConfirmAndContinue
                    | DialogAction::ConfirmClose
            ) {
                let shape = custom_part_shape_from_dialog_fields(
                    *shape_mode,
                    *length_mm,
                    *width_mm,
                    *height_mm,
                    *od_mm,
                    *id_mm,
                    profile_text,
                    mesh_path,
                    *mesh_scale,
                    imported_brep.as_ref(),
                    *add_cylindrical_cut,
                    *cut_origin_mm,
                    *cut_radius_mm,
                    *cut_height_mm,
                );
                let kind = AttachmentKind::CustomPart {
                    part_no: part_no.trim().to_string(),
                    shape,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    radial_offset_mm: *radial_offset_mm,
                    rot_deg: *rot_deg,
                    override_weight_kg: (*use_override_weight).then_some(*override_weight_kg),
                    is_purchased: *is_purchased,
                    remark: remark.trim().to_string(),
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
                        visual: PartVisual::rgb(168, 122, 214),
                    });
                }
                if act == DialogAction::ConfirmAndContinue {
                    *name = next_incremented_tag(name);
                    *axial_offset_mm += 400.0;
                } else if act == DialogAction::ConfirmClose {
                    close_clicked = true;
                }
            }
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let cp_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || cp_pid.is_some() {
                let cp_shape = custom_part_shape_from_dialog_fields(
                    *shape_mode,
                    *length_mm,
                    *width_mm,
                    *height_mm,
                    *od_mm,
                    *id_mm,
                    profile_text,
                    mesh_path,
                    *mesh_scale,
                    imported_brep.as_ref(),
                    *add_cylindrical_cut,
                    *cut_origin_mm,
                    *cut_radius_mm,
                    *cut_height_mm,
                );
                let cp_kind = AttachmentKind::CustomPart {
                    part_no: part_no.trim().to_string(),
                    shape: cp_shape,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    radial_offset_mm: *radial_offset_mm,
                    rot_deg: *rot_deg,
                    override_weight_kg: (*use_override_weight).then_some(*override_weight_kg),
                    is_purchased: *is_purchased,
                    remark: remark.trim().to_string(),
                };
                let cp_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    part_no.hash(h);
                    material.hash(h);
                    shape_mode.hash(h);
                    length_mm.to_bits().hash(h);
                    width_mm.to_bits().hash(h);
                    height_mm.to_bits().hash(h);
                    od_mm.to_bits().hash(h);
                    id_mm.to_bits().hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    angle_deg.to_bits().hash(h);
                    radial_offset_mm.to_bits().hash(h);
                    for v in *rot_deg {
                        v.to_bits().hash(h);
                    }
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "custom_part_param",
                    cp_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: cp_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: cp_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: cp_kind.clone(),
                        visual: PartVisual::rgb(168, 122, 214),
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

/// 从自定义部件弹窗字段重建几何形态（提交路径共用，供字段级往返回归测试）。
/// 与「反建」（`ActiveDialog::from_attachment`）构成 CustomPart 更新链路的两端。
#[allow(clippy::too_many_arguments)]
pub(super) fn custom_part_shape_from_dialog_fields(
    shape_mode: usize,
    length_mm: f64,
    width_mm: f64,
    height_mm: f64,
    od_mm: f64,
    id_mm: f64,
    profile_text: &str,
    mesh_path: &str,
    mesh_scale: f64,
    imported_brep: Option<&pv_model::CustomPartShape>,
    add_cylindrical_cut: bool,
    cut_origin_mm: [f64; 3],
    cut_radius_mm: f64,
    cut_height_mm: f64,
) -> pv_model::CustomPartShape {
    let mut shape = match shape_mode {
        0 => pv_model::CustomPartShape::Box {
            length_mm,
            width_mm,
            height_mm,
        },
        1 => pv_model::CustomPartShape::Cylinder {
            od_mm,
            id_mm,
            length_mm,
        },
        2 => pv_model::CustomPartShape::RevolvedProfile {
            profile_rz_mm: pv_model::CustomPartShape::parse_revolved_profile_text(profile_text),
        },
        _ => match imported_brep {
            Some(existing)
                if matches!(
                    existing,
                    pv_model::CustomPartShape::ImportedBrep { source_file, .. }
                    if mesh_path.trim() == source_file.trim()
                ) =>
            {
                existing.clone()
            }
            _ => pv_model::CustomPartShape::ExternalMesh {
                mesh_path: mesh_path.trim().to_string(),
                scale: mesh_scale,
            },
        },
    };
    if let pv_model::CustomPartShape::ImportedBrep { scale, .. } = &mut shape {
        *scale = mesh_scale;
    }
    if add_cylindrical_cut {
        if let pv_model::CustomPartShape::ImportedBrep { features, .. } = &mut shape {
            features.push(pv_model::CustomPartFeature::CylindricalCut {
                origin_mm: cut_origin_mm,
                radius_mm: cut_radius_mm,
                height_mm: cut_height_mm,
            });
        }
    }
    shape
}
