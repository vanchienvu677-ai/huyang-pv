//! 工艺与通用附属件三段式参数对话框（支腿、吊耳、视镜、塔内件、铭牌接地、液位计、手孔）

use super::*;

#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_process_attachment_dialog(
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
    let mut open_formula_report: Option<pv_engine::FormulaReport> = None;
    let mut handled = true;

    match dlg {
        ActiveDialog::SupportLeg {
            edit_id,
            name,
            material,
            leg_type,
            count,
            leg_height_mm,
            section_size_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let grp = match leg_type {
                LegType::TypeA => "A",
                LegType::TypeC => "C",
            };
            let std_leg = StandardsCatalog::find_leg_support(grp, *section_size_mm);
            let std_id = egui::Id::NULL.with(("pv_leg_std_hdr", edit_id.unwrap_or(0)));
            let mut std_hdr = ctx
                .data_mut(|d| d.get_temp::<StandardDrivenHeaderState>(std_id))
                .unwrap_or_else(|| StandardDrivenHeaderState::new("NB/T 47065.2-2018"));
            let is_edit = edit_id.is_some();
            let btn = "确定";
            let can_confirm_cell = std::cell::Cell::new(true);
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "support_leg_param",
                "立式腿式支座 · NB/T 47065.2-2018",
                [695.0, 535.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let hdr_out = render_standard_driven_header(ui, "leg_std_hdr_cb", "支腿", &mut std_hdr, std_leg.is_some());
                    ui.add_space(3.0);
                    if hdr_out.standard_applied
                        && let Some(rec) = std_leg
                    {
                        *section_size_mm = rec.section_size_mm;
                        *leg_height_mm = rec.default_height_mm;
                    }
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "支腿选型与几何参数", |ui| {
                                Grid::new("leg_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                    ui.label("支腿型式:");
                                    ui.horizontal(|ui| {
                                        for lt in LegType::ALL {
                                            if ui.radio_value(leg_type, lt, lt.label()).clicked() {
                                                let next_grp = match lt {
                                                    LegType::TypeA => "A",
                                                    LegType::TypeC => "C",
                                                };
                                                if let Some(rec) = StandardsCatalog::find_leg_support(next_grp, *section_size_mm) {
                                                    *section_size_mm = rec.section_size_mm;
                                                    *leg_height_mm = rec.default_height_mm;
                                                }
                                            }
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("标准型号选型:");
                                    egui::ComboBox::from_id_salt("leg_std_cb")
                                        .selected_text(
                                            std_leg
                                                .map(|l| format!("{} ({} / Q≤{:.0}kN)", l.model_code, l.section_spec, l.max_load_kn))
                                                .unwrap_or_else(|| "选择 NB/T 47065.2 型号".to_string()),
                                        )
                                        .width(225.0)
                                        .show_ui(ui, |ui| {
                                            for l in LEG_SUPPORT_STANDARDS.iter().filter(|r| r.series_group == grp) {
                                                let is_cur = std_leg.is_some_and(|m| m.model_code == l.model_code);
                                                let lbl = format!(
                                                    "{} — {} | Q≤{:.0}kN | H={:.0} | {} ({:.1}kg)",
                                                    l.model_code,
                                                    l.section_spec,
                                                    l.max_load_kn,
                                                    l.default_height_mm,
                                                    l.anchor_bolt,
                                                    l.unit_weight_kg,
                                                );
                                                if ui.selectable_label(is_cur, lbl).clicked() {
                                                    *section_size_mm = l.section_size_mm;
                                                    *leg_height_mm = l.default_height_mm;
                                                    *name = format!("腿式支座 {}×{}", l.model_code, *count);
                                                }
                                            }
                                        });
                                    ui.end_row();
                                    ui.label("名称:");
                                    ui.text_edit_singleline(name);
                                    ui.end_row();
                                    ui.label("材料:");
                                    material_picker_ui(ui, "leg_mat", material, shell_mat.as_deref(), 130.0);
                                    ui.end_row();
                                    ui.label("数量 / 起始角(°):");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(count).range(2..=8));
                                        for n in [3_u32, 4] {
                                            if ui.small_button(format!("×{n}")).clicked() {
                                                *count = n;
                                            }
                                        }
                                        ui.label("方位:");
                                        ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                                    });
                                    ui.end_row();
                                    if std_hdr.lock_to_standard
                                        && let Some(rec) = std_leg
                                    {
                                        *section_size_mm = rec.section_size_mm;
                                    }
                                    ui.label("支腿高度 H(mm):");
                                    ui.add(egui::DragValue::new(leg_height_mm).range(300.0..=4500.0).speed(20.0));
                                    ui.end_row();
                                    ui.label("型材规格(mm):");
                                    ui.add_enabled(
                                        !std_hdr.lock_to_standard,
                                        egui::DragValue::new(section_size_mm).range(60.0..=360.0).speed(5.0),
                                    )
                                    .on_disabled_hover_text("已按 NB/T 47065.2-2018 锁定型材规格；取消顶部「按标准锁定尺寸」可非标覆写");
                                    ui.end_row();
                                    ui.label("轴向安装高(mm):");
                                    ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=10000.0).speed(20.0));
                                    ui.end_row();
                                    ui.label("补强垫板:");
                                    ui.checkbox(has_repad, "附加支腿壳体补强垫板");
                                    ui.end_row();
                                });
                            });
                        });
                        ui.vertical(|ui| {
                            let leg_sheet_id =
                                egui::Id::NULL.with(("pv_dlg_sheet_support_leg", edit_id.unwrap_or(0)));
                            let mut show_std_sheet = false;
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("支腿简图 / 国标图")
                                        .size(10.5)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        show_std_sheet =
                                            dialog_sheet_toggle_ui(ui, ctx, leg_sheet_id);
                                    },
                                );
                            });
                            if show_std_sheet {
                                let params_hash = sheet_params_hash(|h| {
                                    use std::hash::Hash;
                                    leg_height_mm.to_bits().hash(h);
                                    section_size_mm.to_bits().hash(h);
                                    count.hash(h);
                                    material.hash(h);
                                });
                                let pad_d = (*section_size_mm * 1.6).max(200.0);
                                render_dialog_sheet_preview(
                                    ui,
                                    ctx,
                                    &DialogSheetPreviewSpec {
                                        cache_id: leg_sheet_id,
                                        tab_uid: 0,
                                        params_hash,
                                        view_kind:
                                            crate::dialog_helpers::extra_view_kind::SUPPORT_LEG_LUG,
                                        desired_size: Vec2::new(235.0, 200.0),
                                        enlarged_title: "立式支柱腿国标工程图纸 (NB/T 47065.2)",
                                    },
                                    || {
                                        crate::dialog_helpers::build_support_leg_lug_dialog_sheet(
                                            false,
                                            *section_size_mm,
                                            *leg_height_mm,
                                            pad_d,
                                            *count,
                                            material,
                                        )
                                    },
                                );
                            } else {
                                let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 215.0);
                                diagrams::draw_support_leg_diagram(
                                    ui.painter(),
                                    rect,
                                    leg_type.label(),
                                    *count,
                                    *leg_height_mm,
                                    *section_size_mm,
                                    *has_repad,
                                );
                            }
                        });
                    });
                    ui.add_space(4.0);
                    if let Some(l) = std_leg {
                        let total_kn = l.max_load_kn * f64::from(*count);
                        let total_kg = l.unit_weight_kg * f64::from(*count);
                        Frame::new()
                            .fill(theme::SURFACE_TOP)
                            .stroke(Stroke::new(0.9, theme::BORDER_LIGHT))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    gh_kv_chip(ui, "型号", &format!("{} {}", l.standard, l.model_code), true);
                                    gh_kv_chip(ui, "型材", l.section_spec, false);
                                    gh_kv_chip(ui, "总许用载荷", &format!("{total_kn:.0} kN"), true);
                                    gh_kv_chip(ui, "螺栓/总重", &format!("{} / {total_kg:.1}kg", l.anchor_bolt), false);
                                    if ui.small_button("按国标同步尺寸").clicked() {
                                        *section_size_mm = l.section_size_mm;
                                        *leg_height_mm = l.default_height_mm;
                                    }
                                });
                                if let Some(vl) = lug_standard_tables::find_vcad_leg_detail(
                                    grp,
                                    pctx.as_ref().map(|p| p.parent_di_mm.round() as u32).unwrap_or(1000),
                                ) {
                                    ui.label(
                                        RichText::new(format!(
                                            "✓ NB/T 47065.2 {}{} (DN{})：底板 B={:.0}×δb{:.0} | 垫板 {:.0}×{:.0} | 螺栓 {} (孔Φ{:.0}, Db={:.0}) | 总重 {:.1}kg",
                                            vl.series, vl.model_no, vl.dn_mm, vl.base_b_mm, vl.base_thk_mm,
                                            vl.pad_a_phi_mm, vl.pad_ax_mm, vl.bolt_spec, vl.bolt_hole_db_mm, vl.bolt_circle_d_mm, vl.total_kg
                                        ))
                                        .size(10.2)
                                        .color(theme::WORKSHOP_GREEN),
                                    );
                                }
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
                let kind = AttachmentKind::SupportLeg {
                    leg_type: *leg_type,
                    count: *count,
                    leg_height_mm: *leg_height_mm,
                    section_size_mm: *section_size_mm,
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
                        visual: PartVisual::rgb(138, 178, 62),
                    });
                }
                if act == DialogAction::ConfirmClose {
                    close_clicked = true;
                }
            }
            if close_clicked || !keep_open {
                ctx.data_mut(|d| d.remove_temp::<StandardDrivenHeaderState>(std_id));
                clear_dialog_sheet_preview(
                    ctx,
                    egui::Id::NULL.with(("pv_dlg_sheet_support_leg", edit_id.unwrap_or(0))),
                );
            } else {
                ctx.data_mut(|d| d.insert_temp(std_id, std_hdr));
            }
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let sleg_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || sleg_pid.is_some() {
                let sleg_kind = AttachmentKind::SupportLeg {
                    leg_type: *leg_type,
                    count: *count,
                    leg_height_mm: *leg_height_mm,
                    section_size_mm: *section_size_mm,
                    axial_offset_mm: *axial_offset_mm,
                    start_angle_deg: *start_angle_deg,
                    has_repad: *has_repad,
                };
                let sleg_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    (*leg_type as u8).hash(h);
                    count.hash(h);
                    leg_height_mm.to_bits().hash(h);
                    section_size_mm.to_bits().hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    start_angle_deg.to_bits().hash(h);
                    has_repad.hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "support_leg_param",
                    sleg_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: sleg_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: sleg_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: sleg_kind.clone(),
                        visual: PartVisual::rgb(138, 178, 62),
                    },
                );
            }
        }
        ActiveDialog::LiftingLug {
            edit_id,
            name,
            material,
            lug_kind,
            count,
            rated_load_ton,
            axial_offset_mm,
            start_angle_deg,
            projection_mm,
            sling_angle_deg,
            device_dn_mm,
            head_thk_mm,
            pin_shaft_dia_mm,
            head_kind_idx,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let code = match lug_kind {
                LiftingLugKind::PlateSide => "SP",
                LiftingLugKind::TrunnionShaft => "AX",
                LiftingLugKind::TopPlate => "TP",
                LiftingLugKind::TailLug => "TL",
            };
            let lookup_code = if code == "TL" { "SP" } else { code };
            let std_lug = StandardsCatalog::find_lifting_lug(lookup_code, *rated_load_ton);
            // 高惠「获取已知量」：从当前模型读取吊装质量（金属净重 + 内衬重）与整机重心
            let lift_known = app.engine.current().map(|t| {
                let s = &t.scene.summary;
                (s.dry_weight_kg, s.lining_weight_kg, s.cg_world_mm)
            });
            let is_edit = edit_id.is_some();
            let btn = "确定";
            let can_confirm_cell = std::cell::Cell::new(true);
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "lifting_lug_param",
                "吊耳 / 轴耳 / 顶板吊耳 · HG/T 21574-2018",
                [695.0, 495.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "吊耳选型与起重载荷", |ui| {
                                Grid::new("lift_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                    ui.label("吊耳型式:");
                                    ui.horizontal_wrapped(|ui| {
                                        for lk in LiftingLugKind::ALL {
                                            if ui.radio_value(lug_kind, lk, lk.label()).clicked() {
                                                let next_code = match lk {
                                                    LiftingLugKind::PlateSide | LiftingLugKind::TailLug => "SP",
                                                    LiftingLugKind::TrunnionShaft => "AX",
                                                    LiftingLugKind::TopPlate => "TP",
                                                };
                                                if let Some(rec) = StandardsCatalog::find_lifting_lug(next_code, *rated_load_ton) {
                                                    *projection_mm = rec.projection_mm;
                                                }
                                            }
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("标准型号选型:");
                                    egui::ComboBox::from_id_salt("lift_std_cb")
                                        .selected_text(
                                            std_lug
                                                .map(|l| format!("{}-{:.0}t (外伸{:.0} / {:.1}kg)", l.lug_code, l.rated_load_ton, l.projection_mm, l.unit_weight_kg))
                                                .unwrap_or_else(|| "选择 HG/T 21574 型号".to_string()),
                                        )
                                        .width(225.0)
                                        .show_ui(ui, |ui| {
                                            for l in LIFTING_LUG_STANDARDS.iter().filter(|r| r.lug_code == lookup_code) {
                                                let is_cur = std_lug.is_some_and(|m| m.lug_code == l.lug_code && (m.rated_load_ton - l.rated_load_ton).abs() < 0.1);
                                                let hole_str = if l.pin_hole_dia_mm > 0.0 {
                                                    format!("销孔Φ{:.0}", l.pin_hole_dia_mm)
                                                } else {
                                                    format!("轴径Φ{:.0}", l.thickness_or_dia_mm)
                                                };
                                                let lbl = format!(
                                                    "{}-{:.0}t — 外伸{:.0} | {} | 单重{:.1}kg",
                                                    l.lug_code, l.rated_load_ton, l.projection_mm, hole_str, l.unit_weight_kg
                                                );
                                                if ui.selectable_label(is_cur, lbl).clicked() {
                                                    *rated_load_ton = l.rated_load_ton;
                                                    *projection_mm = l.projection_mm;
                                                    *name = format!("{} {}-{:.0}t", lug_kind.label(), l.lug_code, l.rated_load_ton);
                                                }
                                            }
                                        });
                                    ui.end_row();
                                    ui.label("名称:");
                                    ui.text_edit_singleline(name);
                                    ui.end_row();
                                    ui.label("材料:");
                                    material_picker_ui(ui, "lift_mat", material, shell_mat.as_deref(), 130.0);
                                    ui.end_row();
                                    ui.label("数量 / 起重量(t):");
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(egui::DragValue::new(count).range(1..=4));
                                        ui.label("Q(t):");
                                        ui.add(egui::DragValue::new(rated_load_ton).range(1.0..=200.0).speed(1.0));
                                        for q in [5.0, 10.0, 20.0, 30.0] {
                                            if ui.small_button(format!("{q:.0}t")).clicked() {
                                                *rated_load_ton = q;
                                                if let Some(rec) = StandardsCatalog::find_lifting_lug(lookup_code, q) {
                                                    *projection_mm = rec.projection_mm;
                                                }
                                            }
                                        }
                                    });
                                    ui.end_row();
                                    if let Some((dry_kg, lining_kg, cg)) = lift_known {
                                        let lift_kg = dry_kg + lining_kg;
                                        let n_lug = f64::from((*count).max(1));
                                        // 单只所需额定起重量：总吊装质量 / 吊耳数，向上取 0.5 t
                                        let q_need = ((lift_kg / 1000.0 / n_lug) * 2.0).ceil() / 2.0;
                                        ui.label("获取已知量:");
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "吊装质量 {lift_kg:.0} kg（金属 {dry_kg:.0} + 内衬 {lining_kg:.0}）| 重心 ({:.0}, {:.0}, {:.0})",
                                                    cg[0], cg[1], cg[2]
                                                ))
                                                .size(10.4)
                                                .color(Color32::from_rgb(196, 40, 40)),
                                            );
                                            if ui
                                                .small_button("获取已知量")
                                                .on_hover_text(format!(
                                                    "按模型吊装质量填入单只起重量 Q = {lift_kg:.0}kg ÷ {} 只 ≈ {q_need:.1} t（向上取 0.5t；不含充液、保温与运输附件，请按实际吊装工况复核）",
                                                    (*count).max(1)
                                                ))
                                                .clicked()
                                            {
                                                *rated_load_ton = q_need.max(1.0);
                                                if let Some(rec) = StandardsCatalog::find_lifting_lug(lookup_code, *rated_load_ton) {
                                                    *projection_mm = rec.projection_mm;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                    }
                                    ui.label("轴向位置(mm):");
                                    ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                    ui.end_row();
                                    ui.label("方位角 / 外伸长:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                                        ui.label("外伸:");
                                        ui.add(egui::DragValue::new(projection_mm).range(100.0..=600.0).speed(10.0));
                                    });
                                    ui.end_row();
                                    ui.label("吊索夹角 θ:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(sling_angle_deg).range(0.0..=90.0).speed(1.0));
                                        ui.label("° (0=垂直起吊)");
                                    });
                                    ui.label(
                                        RichText::new("起吊载荷 F_d = K1·K2·Q·g / cos(θ)，角度越大单耳载荷越高")
                                            .size(9.4)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    ui.end_row();
                                    ui.label("设备DN / 封头δ:");
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(egui::DragValue::new(device_dn_mm).range(0.0..=10000.0).speed(50.0));
                                        ui.add(egui::DragValue::new(head_thk_mm).range(0.0..=120.0).speed(1.0));
                                    });
                                    ui.end_row();
                                    ui.label("封头型式 / 销轴Φ:");
                                    ui.horizontal_wrapped(|ui| {
                                        egui::ComboBox::from_id_salt("lug_head_kind")
                                            .selected_text(match *head_kind_idx {
                                                1 => "半球形封头",
                                                2 => "其他型式(L₂自定)",
                                                _ => "标准椭圆封头",
                                            })
                                            .width(120.0)
                                            .show_ui(ui, |ui| {
                                                ui.selectable_value(head_kind_idx, 0, "标准椭圆封头");
                                                ui.selectable_value(head_kind_idx, 1, "半球形封头");
                                                ui.selectable_value(head_kind_idx, 2, "其他型式(L₂自定)");
                                            });
                                        ui.add(egui::DragValue::new(pin_shaft_dia_mm).range(0.0..=400.0).speed(2.0));
                                    });
                                    ui.end_row();
                                });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 205.0);
                        diagrams::draw_lifting_lug_diagram(
                            ui.painter(),
                            rect,
                            code,
                            *count,
                            *rated_load_ton,
                            *projection_mm,
                            *start_angle_deg,
                        );
                    });
                    ui.add_space(4.0);
                    if let Some(l) = std_lug {
                        let total_ton = l.rated_load_ton * f64::from(*count);
                        let total_kg = l.unit_weight_kg * f64::from(*count);
                        let dim_desc = if l.pin_hole_dia_mm > 0.0 {
                            format!("δ={:.0} / 销孔Φ{:.0}", l.thickness_or_dia_mm, l.pin_hole_dia_mm)
                        } else {
                            format!("吊轴Φ{:.0}", l.thickness_or_dia_mm)
                        };
                        Frame::new()
                            .fill(theme::SURFACE_TOP)
                            .stroke(Stroke::new(0.9, theme::BORDER_LIGHT))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    gh_kv_chip(ui, "型号", &format!("{} {}-{:.0}t", l.standard, l.lug_code, l.rated_load_ton), true);
                                    gh_kv_chip(ui, "总起重", &format!("{total_ton:.0} t"), true);
                                    gh_kv_chip(ui, "构造", &dim_desc, false);
                                    gh_kv_chip(ui, "总重", &format!("{total_kg:.1} kg"), false);
                                    if ui.small_button("按国标同步尺寸").clicked() {
                                        *rated_load_ton = l.rated_load_ton;
                                        *projection_mm = l.projection_mm;
                                    }
                                });
                                if matches!(lug_kind, LiftingLugKind::PlateSide | LiftingLugKind::TailLug)
                                    && let Some(sp) = lug_standard_tables::find_vcad_sp_lug(*rated_load_ton)
                                {
                                    ui.label(
                                        RichText::new(format!(
                                            "✓ HG/T 21574 {} 细部：耳板S={:.0} | 销孔Φ{:.0} | 加强环D1={:.0}×{:.0} | 垫板{:.0}×{:.0}×{:.0} | 单重{:.2}kg",
                                            sp.code, sp.plate_s_mm, sp.pin_hole_d_mm, sp.boss_d1_mm, sp.boss_s2_mm,
                                            sp.pad_hsp_mm, sp.pad_lsp_mm, sp.pad_s1_mm, sp.mass_kg
                                        ))
                                        .size(10.2)
                                        .color(theme::WORKSHOP_GREEN),
                                    );
                                }
                            });
                    }
                    // HG/T 21574-2018 实时强度校核与公式计算书直达
                    let lug_mat_q = exact_gb150_material(material, std_lug.map_or(24.0, |l| l.thickness_or_dia_mm), 20.0);
                    let lug_t_or_d = std_lug.map_or_else(
                        || if matches!(lug_kind, LiftingLugKind::TrunnionShaft) { (*rated_load_ton * 3.2).clamp(60.0, 260.0) } else { (*rated_load_ton * 1.4).clamp(16.0, 60.0) },
                        |l| l.thickness_or_dia_mm,
                    );
                    let lug_pin_d = std_lug.map_or(0.0, |l| l.pin_hole_dia_mm);
                    // 侧壁板式吊耳：几何一律取 HG/T 21574-2018 附录 A 细部真源（缺真源则不出校核结论）
                    let sp_detail = if matches!(lug_kind, LiftingLugKind::PlateSide | LiftingLugKind::TailLug) {
                        StandardsCatalog::find_sp_lug_detail(*rated_load_ton)
                    } else {
                        None
                    };
                    // 真源优先：板厚/销孔/外伸按标准细部取值，未命中才回落到选型表
                    let lug_t_or_d = sp_detail.map_or(lug_t_or_d, |sp| sp.plate_s_mm);
                    let lug_pin_d = sp_detail.map_or(lug_pin_d, |sp| sp.pin_hole_dia_mm);
                    let lug_inp = pv_engine::LiftingLugCalcInput::new(
                        name.as_str(),
                        *lug_kind,
                        material.as_str(),
                        lug_mat_q.sigma_20_mpa,
                        *count,
                        *rated_load_ton,
                        *projection_mm,
                        lug_t_or_d,
                        lug_pin_d,
                    );
                    let mut lug_inp = lug_inp;
                    lug_inp.sp_detail = sp_detail.map(pv_engine::LiftingLugGeometry::from_standard);
                    lug_inp.sling_angle_deg = *sling_angle_deg;
                    lug_inp.device_dn_mm = *device_dn_mm;
                    lug_inp.head_thk_mm = *head_thk_mm;
                    lug_inp.head_straight_mm = 40.0;
                    lug_inp.pin_shaft_dia_mm = *pin_shaft_dia_mm;
                    lug_inp.head_kind = match *head_kind_idx {
                        1 => pv_engine::LugHeadKind::Hemispherical,
                        2 => pv_engine::LugHeadKind::Custom,
                        _ => pv_engine::LugHeadKind::StandardElliptical,
                    };
                    let lug_res = pv_engine::LiftingLugEngine::calculate(&lug_inp);
                    ui.horizontal(|ui| {
                        let col = if lug_res.passed {
                            theme::WORKSHOP_GREEN
                        } else {
                            Color32::from_rgb(206, 42, 42)
                        };
                        ui.label(
                            RichText::new(format!("HG/T 21574 校核：{}", lug_res.summary))
                                .size(10.6)
                                .strong()
                                .color(col),
                        );
                        if ui
                            .small_button("📐 吊耳公式计算书")
                            .on_hover_text("打开 HG/T 21574 吊耳强度计算书（支持导出 Word .doc / 打印 PDF）")
                            .clicked()
                        {
                            open_formula_report = Some(pv_engine::LiftingLugEngine::to_formula_report(&lug_inp, &lug_res));
                        }
                    });
                    ui.label(
                        RichText::new(format!("几何来源：{}", lug_res.geometry_source))
                            .size(9.6)
                            .color(theme::TEXT_SECONDARY),
                    );
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    let mut warnings = Vec::new();
                    if sp_detail.is_none() && matches!(lug_kind, LiftingLugKind::PlateSide | LiftingLugKind::TailLug) {
                        warnings.push(format!(
                            "起重量 {:.0}t 超出 HG/T 21574-2018 附录 A 侧壁板式吊耳细部表上限（200t），校核几何无标准真源，须人工核定",
                            *rated_load_ton
                        ));
                    }
                    if *pin_shaft_dia_mm <= 1.0 && matches!(lug_kind, LiftingLugKind::PlateSide | LiftingLugKind::TailLug) {
                        warnings.push("未填销轴直径 d₁，吊孔挤压应力（A.1.3-6）未校核，请补销轴规格".to_string());
                    }
                    if *device_dn_mm <= 0.0 && matches!(lug_kind, LiftingLugKind::PlateSide | LiftingLugKind::TailLug) {
                        warnings.push("未填设备公称直径 DN，安装距离 L₂/C 未计算，B-B 弯曲力臂偏小，请补设备规格".to_string());
                    }
                    if *sling_angle_deg > pv_engine::MAX_SLING_ANGLE_DEG {
                        warnings.push(format!(
                            "吊索角 {:.0}° 超出 HG/T 21574 常规适用范围（{:.0}°），起吊能力急剧下降，须复核起吊方案",
                            *sling_angle_deg,
                            pv_engine::MAX_SLING_ANGLE_DEG
                        ));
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
                let kind = AttachmentKind::LiftingLug {
                    lug_kind: *lug_kind,
                    count: *count,
                    rated_load_ton: *rated_load_ton,
                    axial_offset_mm: *axial_offset_mm,
                    start_angle_deg: *start_angle_deg,
                    projection_mm: *projection_mm,
                    sling_angle_deg: *sling_angle_deg,
                    device_dn_mm: *device_dn_mm,
                    head_thk_mm: *head_thk_mm,
                    pin_shaft_dia_mm: *pin_shaft_dia_mm,
                    head_kind_idx: *head_kind_idx,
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
                        visual: PartVisual::rgb(232, 162, 42),
                    });
                }
                if act == DialogAction::ConfirmClose {
                    close_clicked = true;
                }
            }
            if open_formula_report.is_none() {
                state.keep_open = keep_open;
                state.close_clicked = close_clicked;
                if submit_cmd.is_some() {
                    state.submit_cmd = submit_cmd.take();
                }
                state.extra_cmds.append(&mut extra_cmds);
                let ll_pid = pctx
                    .as_ref()
                    .map(|p| p.parent_id)
                    .or_else(|| resolve_target_main_id(app));
                if edit_id.is_some() || ll_pid.is_some() {
                    let ll_kind = AttachmentKind::LiftingLug {
                        lug_kind: *lug_kind,
                        count: *count,
                        rated_load_ton: *rated_load_ton,
                        axial_offset_mm: *axial_offset_mm,
                        start_angle_deg: *start_angle_deg,
                        projection_mm: *projection_mm,
                        sling_angle_deg: *sling_angle_deg,
                        device_dn_mm: *device_dn_mm,
                        head_thk_mm: *head_thk_mm,
                        pin_shaft_dia_mm: *pin_shaft_dia_mm,
                        head_kind_idx: *head_kind_idx,
                    };
                    let ll_hash = sheet_params_hash(|h| {
                        use std::hash::Hash;
                        name.hash(h);
                        material.hash(h);
                        (*lug_kind as u8).hash(h);
                        count.hash(h);
                        rated_load_ton.to_bits().hash(h);
                        axial_offset_mm.to_bits().hash(h);
                        start_angle_deg.to_bits().hash(h);
                        projection_mm.to_bits().hash(h);
                        sling_angle_deg.to_bits().hash(h);
                    });
                    sync_live_preview_tx(
                        app,
                        ctx,
                        state,
                        "lifting_lug_param",
                        ll_hash,
                        *edit_id,
                        |id| EngineCommand::UpdateAttachment {
                            node_id: id,
                            name: name.clone(),
                            material: material.clone(),
                            kind: ll_kind.clone(),
                        },
                        || EngineCommand::AttachToMain {
                            parent_main_id: ll_pid.unwrap_or(0),
                            name: name.clone(),
                            material: material.clone(),
                            kind: ll_kind.clone(),
                            visual: PartVisual::rgb(232, 162, 42),
                        },
                    );
                }
            }
        }
        ActiveDialog::SightGlass {
            edit_id,
            name,
            material,
            glass_kind,
            dn_mm,
            slot_length_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            glass_material,
            flange_material,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let is_ob = *glass_kind == SightGlassKind::Oblong;
            let std_sg = StandardsCatalog::find_sight_glass(
                is_ob,
                dn_mm.round() as u32,
                (*pn_mpa * 10.0).round() as u32,
            );
            let is_edit = edit_id.is_some();
            let btn = "确定";
            let can_confirm_cell = std::cell::Cell::new(true);
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "sight_glass_param",
                "压力容器视镜 · NB/T 47017-2011 / HG/T 21619~21620",
                [685.0, 480.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "视镜选型与定位", |ui| {
                                Grid::new("sg_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                    ui.label("视镜型式:");
                                    ui.horizontal(|ui| {
                                        for gk in SightGlassKind::ALL {
                                            if ui.radio_value(glass_kind, gk, gk.label()).clicked() {
                                                let next_ob = gk == SightGlassKind::Oblong;
                                                if let Some(rec) = StandardsCatalog::find_sight_glass(next_ob, dn_mm.round() as u32, (*pn_mpa * 10.0).round() as u32) {
                                                    *dn_mm = f64::from(rec.dn_mm);
                                                    *pn_mpa = f64::from(rec.pn_bar) / 10.0;
                                                    if rec.slot_length_mm > 0.0 {
                                                        *slot_length_mm = rec.slot_length_mm;
                                                    }
                                                }
                                            }
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("标准规格选型:");
                                    egui::ComboBox::from_id_salt("sg_std_cb")
                                        .selected_text(
                                            std_sg
                                                .map(|s| format!("{} DN{} PN{} ({:.1}kg)", s.standard, s.dn_mm, s.pn_bar, s.unit_weight_kg))
                                                .unwrap_or_else(|| "选择 NB/T 47017 / HG/T 21619 规格".to_string()),
                                        )
                                        .width(220.0)
                                        .show_ui(ui, |ui| {
                                            for s in SIGHT_GLASS_STANDARDS.iter().filter(|r| r.is_oblong == is_ob) {
                                                let is_cur = std_sg.is_some_and(|m| m.standard == s.standard && m.dn_mm == s.dn_mm && m.pn_bar == s.pn_bar);
                                                let slot_txt = if s.slot_length_mm > 0.0 {
                                                    format!(" | 视窗长{:.0}", s.slot_length_mm)
                                                } else {
                                                    String::new()
                                                };
                                                let lbl = format!(
                                                    "{} DN{} PN{} — 外径/宽{:.0}{} | {}×{} ({:.1}kg)",
                                                    s.standard, s.dn_mm, s.pn_bar, s.outer_dia_or_width_mm, slot_txt, s.bolt_count, s.bolt_spec, s.unit_weight_kg
                                                );
                                                if ui.selectable_label(is_cur, lbl).clicked() {
                                                    *dn_mm = f64::from(s.dn_mm);
                                                    *pn_mpa = f64::from(s.pn_bar) / 10.0;
                                                    if s.slot_length_mm > 0.0 {
                                                        *slot_length_mm = s.slot_length_mm;
                                                    }
                                                }
                                            }
                                        });
                                    ui.end_row();
                                    ui.label("位号:");
                                    ui.text_edit_singleline(name);
                                    ui.end_row();
                                    ui.label("材料:");
                                    material_picker_ui(ui, "sg_mat", material, shell_mat.as_deref(), 130.0);
                                    ui.end_row();
                                    ui.label("玻璃材质:");
                                    ui.horizontal(|ui| {
                                        ui.text_edit_singleline(glass_material)
                                            .on_hover_text("NB/T 47017 视镜玻璃常用钢化硼硅玻璃，高温工况选石英玻璃");
                                        for gm in ["钢化硼硅玻璃", "硼硅玻璃", "石英玻璃"] {
                                            let active = glass_material.trim() == gm;
                                            if ui.selectable_label(active, gm).clicked() {
                                                *glass_material = gm.to_string();
                                            }
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("法兰材质:");
                                    ui.horizontal(|ui| {
                                        let fallback_mat = if material.trim().is_empty() {
                                            shell_mat.as_deref()
                                        } else {
                                            Some(material.as_str())
                                        };
                                        material_picker_ui(
                                            ui,
                                            "sg_flange_mat",
                                            flange_material,
                                            fallback_mat,
                                            115.0,
                                        );
                                        if !material.trim().is_empty()
                                            && ui.small_button("同元件材料").clicked()
                                        {
                                            *flange_material = material.trim().to_string();
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("通径 DN / PN:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(dn_mm).range(50.0..=300.0).speed(5.0));
                                        ui.label("PN:");
                                        ui.add(egui::DragValue::new(pn_mpa).range(0.25..=4.0).speed(0.1));
                                    });
                                    ui.end_row();
                                    if *glass_kind == SightGlassKind::Oblong {
                                        ui.label("长圆视窗长(mm):");
                                        ui.add(egui::DragValue::new(slot_length_mm).range(160.0..=800.0).speed(10.0));
                                        ui.end_row();
                                    }
                                    ui.label("外伸高度 H(mm):");
                                    ui.add(egui::DragValue::new(projection_mm).range(250.0..=4000.0).speed(10.0));
                                    ui.end_row();
                                    ui.label("轴向距 / 方位角:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                        ui.label("°:");
                                        ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                                    });
                                    ui.end_row();
                                });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 205.0);
                        diagrams::draw_sight_glass_diagram(
                            ui.painter(),
                            rect,
                            is_ob,
                            *dn_mm,
                            *slot_length_mm,
                            *projection_mm,
                            *angle_deg,
                            *pn_mpa,
                        );
                    });
                    ui.add_space(4.0);
                    if let Some(s) = std_sg {
                        Frame::new()
                            .fill(theme::SURFACE_TOP)
                            .stroke(Stroke::new(0.9, theme::BORDER_LIGHT))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    gh_kv_chip(ui, "标准", &format!("{} DN{} PN{}", s.standard, s.dn_mm, s.pn_bar), true);
                                    gh_kv_chip(ui, "外径/宽", &format!("{:.0} mm", s.outer_dia_or_width_mm), false);
                                    gh_kv_chip(ui, "螺栓", &format!("{}×{}", s.bolt_count, s.bolt_spec), false);
                                    gh_kv_chip(ui, "单重", &format!("{:.1} kg", s.unit_weight_kg), true);
                                    if ui.small_button("按国标同步尺寸").clicked() {
                                        *dn_mm = f64::from(s.dn_mm);
                                        *pn_mpa = f64::from(s.pn_bar) / 10.0;
                                        if s.slot_length_mm > 0.0 {
                                            *slot_length_mm = s.slot_length_mm;
                                        }
                                    }
                                });
                            });
                    }
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("位号不能为空".to_string());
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
                let kind = AttachmentKind::SightGlass {
                    glass_kind: *glass_kind,
                    dn_mm: *dn_mm,
                    slot_length_mm: *slot_length_mm,
                    projection_mm: *projection_mm,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    pn_mpa: *pn_mpa,
                    glass_material: glass_material.trim().to_string(),
                    flange_material: flange_material.trim().to_string(),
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
                        visual: PartVisual::rgb(52, 186, 212),
                    });
                }
                if act == DialogAction::ConfirmAndContinue {
                    *name = next_incremented_tag(name);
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
            let sg_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || sg_pid.is_some() {
                let sg_kind = AttachmentKind::SightGlass {
                    glass_kind: *glass_kind,
                    dn_mm: *dn_mm,
                    slot_length_mm: *slot_length_mm,
                    projection_mm: *projection_mm,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    pn_mpa: *pn_mpa,
                    glass_material: glass_material.trim().to_string(),
                    flange_material: flange_material.trim().to_string(),
                };
                let sg_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    (*glass_kind as u8).hash(h);
                    dn_mm.to_bits().hash(h);
                    slot_length_mm.to_bits().hash(h);
                    projection_mm.to_bits().hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    angle_deg.to_bits().hash(h);
                    pn_mpa.to_bits().hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "sight_glass_param",
                    sg_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: sg_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: sg_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: sg_kind.clone(),
                        visual: PartVisual::rgb(52, 186, 212),
                    },
                );
            }
        }
        ActiveDialog::TowerInternal {
            edit_id,
            name,
            material,
            internal_kind,
            axial_start_mm,
            layer_count,
            tray_spacing_mm,
            layer_thickness_mm,
            diameter_mm,
            tray_start_no,
            tray_no_step,
            support_ring_width_mm,
            support_ring_thickness_mm,
            downcomer_thickness_mm,
            packing_material,
            packing_bulk_density_kg_m3,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let btn = "确定";
            let can_confirm_cell = std::cell::Cell::new(true);
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "tower_internal_param",
                "塔盘 / 填料层 / 丝网除沫器 · HG/T 21618-1998",
                [680.0, 455.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);
                    if *internal_kind == TowerInternalKind::MeshDemister
                        && let Some(dem) = StandardsCatalog::find_demister("SP")
                    {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{} {}型：标准厚{:.0}mm / 堆密度{:.0}kg/m³", dem.full_standard(), dem.mesh_type, dem.thickness_mm, dem.bulk_density_kg_m3)).size(10.8).color(theme::ACCENT_DARK));
                            if ui.small_button("按国标填充").clicked() {
                                *layer_thickness_mm = dem.thickness_mm;
                            }
                        });
                    }
                    let ti_code = match internal_kind {
                        TowerInternalKind::SieveTray => "TRAY",
                        TowerInternalKind::StructuredPacking => "PACK",
                        TowerInternalKind::MeshDemister => "DEMISTER",
                    };
                    let total_span_mm = if *layer_count > 1 {
                        f64::from(*layer_count - 1) * *tray_spacing_mm + *layer_thickness_mm
                    } else {
                        *layer_thickness_mm
                    };
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(410.0);
                            gh_group_box(ui, "塔内件结构与床层分布", |ui| {
                                Grid::new("ti_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                    ui.label("内件类型:");
                                    ui.horizontal_wrapped(|ui| {
                                        for tk in TowerInternalKind::ALL {
                                            if ui.radio_value(internal_kind, tk, tk.label()).clicked() {
                                                match tk {
                                                    TowerInternalKind::SieveTray => {
                                                        *tray_spacing_mm = 450.0;
                                                        *layer_thickness_mm = 20.0;
                                                    }
                                                    TowerInternalKind::StructuredPacking => {
                                                        *tray_spacing_mm = 1200.0;
                                                        *layer_thickness_mm = 900.0;
                                                    }
                                                    TowerInternalKind::MeshDemister => {
                                                        *layer_count = 1;
                                                        *layer_thickness_mm = 150.0;
                                                    }
                                                }
                                            }
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("名称:");
                                    ui.text_edit_singleline(name);
                                    ui.end_row();
                                    ui.label("材料:");
                                    material_picker_ui(ui, "ti_mat", material, shell_mat.as_deref(), 130.0);
                                    ui.end_row();
                                    ui.label("起始标高(mm):");
                                    ui.add(egui::DragValue::new(axial_start_mm).range(0.0..=25000.0).speed(20.0));
                                    ui.end_row();
                                    ui.label("层数 / 间距(mm):");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(layer_count).range(1..=60));
                                        ui.label("间距:");
                                        ui.add(egui::DragValue::new(tray_spacing_mm).range(120.0..=4000.0).speed(20.0));
                                    });
                                    ui.end_row();
                                    ui.label("单层厚 / 外径(mm):");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(layer_thickness_mm).range(10.0..=2500.0).speed(10.0));
                                        ui.label("Φ:");
                                        ui.add(egui::DragValue::new(diameter_mm).range(200.0..=10000.0).speed(10.0));
                                    });
                                    ui.end_row();
                                    if *internal_kind == TowerInternalKind::SieveTray {
                                        ui.label("起始编号 / 编号增加值:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(tray_start_no).range(0..=999));
                                            ui.label("增加值:");
                                            ui.add(egui::DragValue::new(tray_no_step).range(-99..=99))
                                                .on_hover_text("自下而上编号填正数；自上而下（塔顶为 1 号）填负数并把起始编号设为最大号");
                                        });
                                        ui.end_row();
                                    }
                                    if *internal_kind == TowerInternalKind::SieveTray
                                        || *internal_kind == TowerInternalKind::StructuredPacking
                                    {
                                        // 高惠 §五#28：塔盘支撑圈宽 W/厚 T、降液板厚 G、填料材质与堆积密度
                                        ui.label("支撑圈宽W / 厚T(mm):");
                                        let w_row = ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(support_ring_width_mm)
                                                .range(0.0..=400.0).speed(2.0));
                                            ui.label("T:");
                                            ui.add(egui::DragValue::new(support_ring_thickness_mm)
                                                .range(0.0..=60.0).speed(0.5));
                                        });
                                        w_row.response
                                            .on_hover_text("塔盘固定圈宽度与厚度；宽 0 表示未配置不单独建圈");
                                        ui.end_row();
                                        if *internal_kind == TowerInternalKind::SieveTray {
                                            ui.label("降液板厚 G(mm):");
                                            ui.add(egui::DragValue::new(downcomer_thickness_mm)
                                                .range(0.0..=20.0).speed(0.5))
                                                .on_hover_text("降液板（弓形降液管）钢板厚度，0 按内置默认绘制");
                                            ui.end_row();
                                        }
                                        if *internal_kind == TowerInternalKind::StructuredPacking {
                                            ui.label("填料材质/型号:");
                                            ui.horizontal_wrapped(|ui| {
                                                ui.text_edit_singleline(packing_material)
                                                    .on_hover_text("规整填料牌号（如 250Y 金属波纹）或散堆填料名称");
                                                for pm in ["250Y 金属波纹规整", "金属鲍尔环 DN50", "陶瓷拉西环 DN25"] {
                                                    let active = packing_material.trim() == pm;
                                                    if ui.selectable_label(active, pm).clicked() {
                                                        *packing_material = pm.to_string();
                                                    }
                                                }
                                            });
                                            ui.end_row();
                                            ui.label("堆积密度(kg/m³):");
                                            ui.add(egui::DragValue::new(packing_bulk_density_kg_m3)
                                                .range(0.0..=2000.0).speed(5.0))
                                                .on_hover_text("填料堆积密度用于床层重量计算；0 按内置默认估算");
                                            ui.end_row();
                                        }
                                    }
                                });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 195.0);
                        diagrams::draw_tower_internal_diagram(
                            ui.painter(),
                            rect,
                            ti_code,
                            *layer_count,
                            *tray_spacing_mm,
                            *layer_thickness_mm,
                            *diameter_mm,
                        );
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(ui, "塔内件分布摘要", &[
                        ("类型", internal_kind.label().to_string(), true),
                        ("层数/外径", format!("{layer_count} 层 / Φ{diameter_mm:.0}"), false),
                        ("总占高", format!("{total_span_mm:.0} mm"), true),
                        (
                            "编号",
                            if *internal_kind == TowerInternalKind::SieveTray {
                                let last = pv_model::tray_number(*tray_start_no, *tray_no_step, layer_count.saturating_sub(1));
                                format!("#{tray_start_no} → #{last}")
                            } else {
                                "—".to_string()
                            },
                            false,
                        ),
                        ("提示", "按 X 透视壳内床层".to_string(), false),
                    ]);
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
                let kind = AttachmentKind::TowerInternal {
                    internal_kind: *internal_kind,
                    axial_start_mm: *axial_start_mm,
                    layer_count: *layer_count,
                    tray_spacing_mm: *tray_spacing_mm,
                    layer_thickness_mm: *layer_thickness_mm,
                    diameter_mm: *diameter_mm,
                    tray_start_no: *tray_start_no,
                    tray_no_step: *tray_no_step,
                    support_ring_width_mm: *support_ring_width_mm,
                    support_ring_thickness_mm: *support_ring_thickness_mm,
                    downcomer_thickness_mm: *downcomer_thickness_mm,
                    packing_material: packing_material.trim().to_string(),
                    packing_bulk_density_kg_m3: *packing_bulk_density_kg_m3,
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
                        visual: PartVisual::rgb(218, 178, 68),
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
            let ti_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || ti_pid.is_some() {
                let ti_kind = AttachmentKind::TowerInternal {
                    internal_kind: *internal_kind,
                    axial_start_mm: *axial_start_mm,
                    layer_count: *layer_count,
                    tray_spacing_mm: *tray_spacing_mm,
                    layer_thickness_mm: *layer_thickness_mm,
                    diameter_mm: *diameter_mm,
                    tray_start_no: *tray_start_no,
                    tray_no_step: *tray_no_step,
                    support_ring_width_mm: *support_ring_width_mm,
                    support_ring_thickness_mm: *support_ring_thickness_mm,
                    downcomer_thickness_mm: *downcomer_thickness_mm,
                    packing_material: packing_material.trim().to_string(),
                    packing_bulk_density_kg_m3: *packing_bulk_density_kg_m3,
                };
                let ti_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    (*internal_kind as u8).hash(h);
                    axial_start_mm.to_bits().hash(h);
                    layer_count.hash(h);
                    tray_spacing_mm.to_bits().hash(h);
                    layer_thickness_mm.to_bits().hash(h);
                    diameter_mm.to_bits().hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "tower_internal_param",
                    ti_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: ti_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: ti_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: ti_kind.clone(),
                        visual: PartVisual::rgb(218, 178, 68),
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
            let pctx = resolve_parent_context(app, *edit_id);
            let is_edit = edit_id.is_some();
            let btn = "确定";
            let can_confirm_cell = std::cell::Cell::new(true);
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "nameplate_ground_param",
                "铭牌座与静电接地极 · TSG 21-2016",
                [640.0, 405.0],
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
        ActiveDialog::LevelGauge {
            edit_id,
            name,
            material,
            dn_mm,
            center_distance_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            is_magnetic,
            has_drain_valve,
            has_heat_tracing,
            has_remote_transmitter,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let upper_axial = *axial_offset_mm + *center_distance_mm;
            let upper_out_of_range = pctx
                .as_ref()
                .is_some_and(|p| p.parent_length_mm > 1.0 && upper_axial > p.parent_length_mm);
            let std_flg = StandardsCatalog::find_flange_20592_wn(*pn_mpa * 10.0, *dn_mm);
            let std_lg = StandardsCatalog::find_level_gauge(
                *is_magnetic,
                (*pn_mpa * 10.0).round().max(10.0) as u32,
                *center_distance_mm,
            );
            let is_edit = edit_id.is_some();
            let btn = "确定";
            let can_confirm_cell = std::cell::Cell::new(true);
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "level_gauge_param",
                "磁翻板 / 玻璃板液位计 · HG/T 21584 / 21588-2016",
                [680.0, 490.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "液位计选型与规格", |ui| {
                                Grid::new("lg_form_spec").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                    ui.label("液位计型式:");
                                    ui.horizontal(|ui| {
                                        ui.radio_value(is_magnetic, true, "磁翻板液位计");
                                        ui.radio_value(is_magnetic, false, "玻璃板液位计");
                                    });
                                    ui.end_row();
                                    ui.label("位号:");
                                    ui.text_edit_singleline(name);
                                    ui.end_row();
                                    ui.label("材料:");
                                    material_picker_ui(ui, "lg_mat", material, shell_mat.as_deref(), 130.0);
                                    ui.end_row();
                                    ui.label("引出管 DN:");
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(egui::DragValue::new(dn_mm).range(15.0..=80.0).speed(1.0));
                                        for d in [20.0, 25.0, 40.0] {
                                            let active = (*dn_mm - d).abs() < 0.5;
                                            if ui.selectable_label(active, format!("DN{d:.0}")).clicked() {
                                                *dn_mm = d;
                                            }
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("压力 PN(MPa):");
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(egui::DragValue::new(pn_mpa).range(0.6..=10.0).speed(0.1));
                                        for p in [1.0, 1.6, 2.5, 4.0] {
                                            let active = (*pn_mpa - p).abs() < 0.02;
                                            if ui.selectable_label(active, format!("{p}")).clicked() {
                                                *pn_mpa = p;
                                            }
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("配套选项:");
                                    ui.horizontal_wrapped(|ui| {
                                        ui.checkbox(has_drain_valve, "排污阀")
                                            .on_hover_text("下引出管底部配排污阀，便于检修排净");
                                        ui.checkbox(has_heat_tracing, "蒸汽伴热")
                                            .on_hover_text("伴热/夹套防冻防结晶（HG/T 21584 保温型）");
                                        ui.checkbox(has_remote_transmitter, "远传变送")
                                            .on_hover_text("磁翻板配远传变送器输出液位信号");
                                    });
                                    ui.end_row();
                                });
                            });
                            ui.add_space(4.0);
                            gh_group_box(ui, "中心距与空间定位", |ui| {
                                Grid::new("lg_form_loc").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                    ui.label("上下中心距 L(mm):");
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(egui::DragValue::new(center_distance_mm).range(300.0..=4000.0).speed(50.0));
                                        for c in [500.0, 800.0, 1000.0, 1200.0, 1500.0] {
                                            let active = (*center_distance_mm - c).abs() < 1.0;
                                            if ui.selectable_label(active, format!("{c:.0}")).clicked() {
                                                *center_distance_mm = c;
                                            }
                                        }
                                    });
                                    ui.end_row();
                                    ui.label("外伸距离 H(mm):");
                                    ui.add(egui::DragValue::new(projection_mm).range(300.0..=4000.0).speed(10.0));
                                    ui.end_row();
                                    ui.label("下口标高 / 方位°:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                        ui.label("°:");
                                        ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                                    });
                                    ui.end_row();
                                });
                            });
                        });
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 230.0, 235.0);
                        diagrams::draw_level_gauge_diagram(
                            ui.painter(),
                            rect,
                            *is_magnetic,
                            *dn_mm,
                            *center_distance_mm,
                            *projection_mm,
                            *pn_mpa,
                        );
                    });
                    ui.add_space(4.0);
                    if let Some(lg) = std_lg {
                        Frame::new()
                            .fill(theme::SURFACE_TOP)
                            .stroke(Stroke::new(0.9, theme::BORDER_LIGHT))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    gh_kv_chip(ui, "标准", &format!("{} ({})", lg.standard, lg.gauge_kind), true);
                                    gh_kv_chip(ui, "引出/PN", &format!("DN{} PN{}", lg.flange_dn_mm, lg.pn_bar), false);
                                    gh_kv_chip(ui, "中心距", &format!("{:.0} mm", lg.center_distance_mm), false);
                                    gh_kv_chip(ui, "整套重", &format!("{:.1} kg", lg.assembly_weight_kg), true);
                                    if ui.small_button("按国标同步").clicked() {
                                        *dn_mm = f64::from(lg.flange_dn_mm);
                                        *pn_mpa = f64::from(lg.pn_bar) / 10.0;
                                        *center_distance_mm = lg.center_distance_mm;
                                    }
                                });
                            });
                        ui.add_space(3.0);
                    }
                    if let Some(f) = std_flg {
                        gh_bottom_summary_bar(ui, "配套法兰 HG/T 20592", &[
                            ("规格", format!("WN {} DN{:.0} RF", f.pressure_str, f.dn_mm), true),
                            ("外径/中心圆", format!("D={:.0} K={:.0}", f.flange_od, f.bolt_circle), false),
                            ("双口螺栓", format!("共 {} 套 ({})", f.bolt_count * 2, f.bolt_spec), false),
                            ("上口轴向", format!("{upper_axial:.0} mm"), upper_out_of_range),
                        ]);
                    } else {
                        gh_bottom_summary_bar(ui, "液位计摘要", &[
                            ("下口轴向", format!("{axial_offset_mm:.0} mm"), false),
                            ("上口轴向", format!("{upper_axial:.0} mm"), upper_out_of_range),
                        ]);
                    }
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("位号不能为空".to_string());
                    }
                    let mut warnings = Vec::new();
                    if upper_out_of_range {
                        warnings.push(format!("上管口轴向位置 {upper_axial:.0} mm 超出当前父筒节长度，请核查标高或中心距！"));
                    }
                    if std_lg.is_none() {
                        warnings.push(format!("当前压力 {pn_mpa:.1} MPa 超出内置液位计标准表上限（PN40），未自动选型，请手动核定型号与单重"));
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
                let kind = AttachmentKind::LevelGauge {
                    dn_mm: *dn_mm,
                    center_distance_mm: *center_distance_mm,
                    projection_mm: *projection_mm,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    pn_mpa: *pn_mpa,
                    is_magnetic: *is_magnetic,
                    has_drain_valve: *has_drain_valve,
                    has_heat_tracing: *has_heat_tracing,
                    has_remote_transmitter: *has_remote_transmitter,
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
                        visual: PartVisual::rgb(216, 74, 68),
                    });
                }
                if act == DialogAction::ConfirmAndContinue {
                    *name = next_incremented_tag(name);
                    *axial_offset_mm += *center_distance_mm;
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
            let lg_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || lg_pid.is_some() {
                let lg_kind = AttachmentKind::LevelGauge {
                    dn_mm: *dn_mm,
                    center_distance_mm: *center_distance_mm,
                    projection_mm: *projection_mm,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    pn_mpa: *pn_mpa,
                    is_magnetic: *is_magnetic,
                    has_drain_valve: *has_drain_valve,
                    has_heat_tracing: *has_heat_tracing,
                    has_remote_transmitter: *has_remote_transmitter,
                };
                let lg_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    dn_mm.to_bits().hash(h);
                    center_distance_mm.to_bits().hash(h);
                    projection_mm.to_bits().hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    angle_deg.to_bits().hash(h);
                    pn_mpa.to_bits().hash(h);
                    is_magnetic.hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "level_gauge_param",
                    lg_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: lg_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: lg_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: lg_kind.clone(),
                        visual: PartVisual::rgb(216, 74, 68),
                    },
                );
            }
        }
        ActiveDialog::Handhole {
            edit_id,
            name,
            material,
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            is_quick_open,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let parent_r_out = pctx.as_ref().map(|p| p.parent_di_mm * 0.5).unwrap_or(0.0);
            let is_edit = edit_id.is_some();
            let btn = "确定";
            // 只在所属手孔分册内匹配；未命中时下方显式披露（图示为经验比例近似，标准号按所属分册标注）
            let matched_hh =
                StandardsCatalog::find_handhole(dn_mm.round() as u32, *pn_mpa, *is_quick_open);
            let can_confirm_cell = std::cell::Cell::new(true);
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "handhole_param",
                "手孔 / 回转盖快开手孔 · HG/T 21528~21535-2014",
                [680.0, 470.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "手孔规格与定位", |ui| {
                                Grid::new("hh_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("结构型式:");
                                        ui.horizontal(|ui| {
                                            ui.radio_value(is_quick_open, true, "回转盖快开手孔");
                                            ui.radio_value(is_quick_open, false, "标准法兰手孔");
                                        });
                                        ui.end_row();
                                        ui.label("位号:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("材料:");
                                        material_picker_ui(
                                            ui,
                                            "hh_mat",
                                            material,
                                            shell_mat.as_deref(),
                                            130.0,
                                        );
                                        ui.end_row();
                                        ui.label("通径 DN:");
                                        ui.horizontal_wrapped(|ui| {
                                            ui.add(
                                                egui::DragValue::new(dn_mm)
                                                    .range(100.0..=350.0)
                                                    .speed(10.0),
                                            );
                                            for d in [150.0, 200.0, 250.0] {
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
                                        ui.label("压力 PN(MPa):");
                                        ui.horizontal_wrapped(|ui| {
                                            ui.add(
                                                egui::DragValue::new(pn_mpa)
                                                    .range(0.25..=6.4)
                                                    .speed(0.1),
                                            );
                                            for p in [0.6, 1.0, 1.6, 2.5, 4.0] {
                                                let active = (*pn_mpa - p).abs() < 0.02;
                                                if ui
                                                    .selectable_label(active, format!("{p}"))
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
                                    });
                            });
                        });
                        let (rect, _) =
                            diagrams::adaptive_diagram_rect(ui, 235.0, 210.0);
                        let hh_std = matched_hh.map_or(
                            StandardsCatalog::handhole_series_standard(*pn_mpa, *is_quick_open),
                            |h| h.standard,
                        );
                        let hh_mech = matched_hh.map_or(
                            if *is_quick_open {
                                "快开"
                            } else {
                                "常压盲盖"
                            },
                            |h| h.open_mechanism,
                        );
                        let hh_face = matched_hh.map_or("RF", |h| h.facing);
                        let hh_h1 = matched_hh.map_or(110.0, |h| h.total_height_mm);
                        let hh_h3 = matched_hh.map_or(0.0, |h| h.h3_arm_mm);
                        let hh_h4 = matched_hh.map_or(0.0, |h| h.h4_face_mm);
                        let hh_od = matched_hh.map_or(*dn_mm + 120.0, |h| h.flange_od_mm);
                        let hh_bolts = matched_hh.map_or(8, |h| h.bolt_count);
                        diagrams::draw_manhole_handhole_detail(
                            ui.painter(),
                            rect,
                            &diagrams::ManholeDiagramInput {
                                is_handhole: true,
                                standard: hh_std,
                                open_mechanism: hh_mech,
                                facing: hh_face,
                                dn_mm: *dn_mm,
                                pn_mpa: *pn_mpa,
                                h1_mm: hh_h1,
                                h3_arm_mm: hh_h3,
                                h4_face_mm: hh_h4,
                                flange_od_mm: hh_od,
                                bolt_count: hh_bolts,
                                open_dir: if *is_quick_open {
                                    "水平转臂"
                                } else {
                                    "垂直左开"
                                },
                                has_repad: false,
                                open_angle_deg: 0.0,
                            },
                        );
                    });
                    ui.add_space(4.0);
                    if matched_hh.is_none() {
                        // 审计 A4（查表收口）：手孔标准未命中时图纸按经验比例绘制，必须显式披露降级，禁止静默当作标准件呈现
                        let hint = StandardsCatalog::handhole_series_hint(*pn_mpa, *is_quick_open);
                        let msg = format!(
                            "⚠ 当前 DN/PN 未命中手孔标准原表（{hint}；图示为经验比例近似），记录将按非标自制件入 BOM，请按该标准原文核对尺寸或改选已收录规格。"
                        );
                        ui.colored_label(Color32::from_rgb(176, 82, 20), msg);
                    }
                    if let Some(hh) = matched_hh {
                        Frame::new()
                            .fill(theme::SURFACE_TOP)
                            .stroke(Stroke::new(0.9, theme::BORDER_LIGHT))
                            .corner_radius(CornerRadius::same(2))
                            .inner_margin(Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    gh_kv_chip(
                                        ui,
                                        "标准/密封",
                                        &format!(
                                            "{} [{}] {}",
                                            hh.standard, hh.facing, hh.kind_label
                                        ),
                                        true,
                                    );
                                    gh_kv_chip(
                                        ui,
                                        "筒节",
                                        &format!("Φ{:.0}×{:.0}", hh.neck_od_mm, hh.neck_thk_mm),
                                        false,
                                    );
                                    gh_kv_chip(
                                        ui,
                                        "法兰/螺孔",
                                        &format!(
                                            "D={:.0} K={:.0} {}-Φ{:.0}",
                                            hh.flange_od_mm,
                                            hh.bolt_circle_mm,
                                            hh.bolt_count,
                                            hh.bolt_hole_dia_mm
                                        ),
                                        false,
                                    );
                                    gh_kv_chip(
                                        ui,
                                        "高/垫片/重",
                                        &format!(
                                            "H1={:.0} {} {:.1}kg",
                                            hh.total_height_mm, hh.gasket_std, hh.mass_kg
                                        ),
                                        true,
                                    );
                                    if ui.small_button("按手孔国标同步").clicked() {
                                        *dn_mm = f64::from(hh.dn_mm);
                                        if hh.pn_mpa > 0.0 {
                                            *pn_mpa = hh.pn_mpa;
                                        }
                                        *projection_mm = if parent_r_out > 10.0 {
                                            parent_r_out + hh.total_height_mm
                                        } else {
                                            hh.total_height_mm
                                        };
                                    }
                                });
                            });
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
                let kind = AttachmentKind::Handhole {
                    dn_mm: *dn_mm,
                    projection_mm: *projection_mm,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    pn_mpa: *pn_mpa,
                    is_quick_open: *is_quick_open,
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
                        visual: PartVisual::rgb(78, 176, 132),
                    });
                }
                if act == DialogAction::ConfirmAndContinue {
                    *name = next_incremented_tag(name);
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
            let hh_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || hh_pid.is_some() {
                let hh_kind = AttachmentKind::Handhole {
                    dn_mm: *dn_mm,
                    projection_mm: *projection_mm,
                    axial_offset_mm: *axial_offset_mm,
                    angle_deg: *angle_deg,
                    pn_mpa: *pn_mpa,
                    is_quick_open: *is_quick_open,
                };
                let hh_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    dn_mm.to_bits().hash(h);
                    projection_mm.to_bits().hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    angle_deg.to_bits().hash(h);
                    pn_mpa.to_bits().hash(h);
                    is_quick_open.hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "handhole_param",
                    hh_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: hh_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: hh_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: hh_kind.clone(),
                        visual: PartVisual::rgb(78, 176, 132),
                    },
                );
            }
        }
        _ => {
            handled = false;
        }
    }

    if let Some(report) = open_formula_report {
        rollback_pending_dialog_preview(app, Some(ctx));
        *dlg = ActiveDialog::new_formula_calculator(report, 2);
        keep_open = true;
        close_clicked = false;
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
