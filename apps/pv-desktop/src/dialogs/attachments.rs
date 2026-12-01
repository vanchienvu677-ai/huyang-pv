//! 附属件类参数对话框（鞍座、耳座、加强圈、平台、梯子、球罐支柱、预焊件、螺旋破风板；接管/人孔委托至 `attachments_nozzle`）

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
        ActiveDialog::Saddle {
            edit_id,
            name,
            material,
            axial_offset_mm,
            center_height_mm,
            wrap_angle_deg,
            width_mm,
            spec,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            let std_id = egui::Id::NULL.with(("pv_saddle_std_hdr", edit_id.unwrap_or(0)));
            let mut std_hdr = ctx
                .data_mut(|d| d.get_temp::<StandardDrivenHeaderState>(std_id))
                .unwrap_or_else(|| StandardDrivenHeaderState::new("NB/T 47065.1-2018"));
            let is_edit = edit_id.is_some();
            let btn_lbl = if is_edit {
                "保存修改"
            } else {
                "确定挂载"
            };
            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_saddle",
                "卧式鞍座 (NB/T 47065.1-2018)",
                [745.0, 565.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let parent_di = pctx.as_ref().map(|p| p.parent_di_mm).unwrap_or_else(|| app.suggested_diameter_mm());
                    let shell_thk = pctx
                        .as_ref()
                        .and_then(|p| app.engine.current().and_then(|t| t.doc.find_main(p.parent_id)))
                        .and_then(|mc| match mc.kind {
                            MainComponentKind::Cylinder { thickness_mm, .. } => Some(thickness_mm),
                            _ => None,
                        })
                        .unwrap_or(14.0);
                    let angle_u32 = if *wrap_angle_deg >= 135.0 { 150 } else { 120 };
                    // 注意：必须取得所有权（to_string）而非持有 &str 借用——
                    // 下方 UI 闭包内要写回 spec.saddle_type，若此处借用到闭包外会触发 E0502。
                    let series_code: String = if spec.saddle_type.trim().is_empty() {
                        "BI".to_string()
                    } else {
                        spec.saddle_type.trim().to_string()
                    };
                    let sad_a = StandardsCatalog::find_saddle("A", angle_u32, parent_di.round() as u32);
                    let sad_bi = StandardsCatalog::find_saddle("BI", angle_u32, parent_di.round() as u32);
                    let sad_bii = StandardsCatalog::find_saddle("BII", angle_u32, parent_di.round() as u32);
                    let std_sad = StandardsCatalog::find_saddle(&series_code, angle_u32, parent_di.round() as u32)
                        .or(sad_bi)
                        .or(sad_bii)
                        .or(sad_a);
                    let hdr_out =
                        render_standard_driven_header(ui, "saddle_std_hdr_cb", "鞍座", &mut std_hdr, std_sad.is_some());
                    if (hdr_out.standard_applied || std_hdr.lock_to_standard)
                        && let Some(rec) = std_sad
                    {
                        *center_height_mm = parent_di * 0.5 + rec.axis_height_h;
                        *width_mm = rec.base_plate_len_b1;
                    }

                    // 顶部高惠选型控制栏：A/BI/BII + 固定端(F)/滑动端(S) + 腹板位置 + 一键推荐
                    Frame::new()
                        .fill(theme::SURFACE_SUBHEADER)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(2))
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(RichText::new("型式:").strong().size(11.0));
                                for (code, lbl) in [("A", "A型(轻型)"), ("BI", "BI型(重型)"), ("BII", "BII型(重型)")] {
                                    if ui.radio(series_code == code, lbl).clicked() {
                                        spec.saddle_type = code.to_string();
                                    }
                                }
                                ui.separator();
                                ui.radio_value(&mut spec.is_sliding, false, "固定端 (F)");
                                ui.radio_value(&mut spec.is_sliding, true, "滑动端 (S)");
                                ui.separator();
                                ui.radio_value(&mut spec.web_on_left, true, "腹板居左");
                                ui.radio_value(&mut spec.web_on_left, false, "腹板居右");
                                ui.separator();
                                ui.checkbox(&mut spec.is_transport_saddle, "运输鞍座(临时)");
                                if let Some(rec) = std_sad
                                    && ui
                                        .small_button("★ 推荐 (NB/T 47065.1)")
                                        .on_hover_text("按当前筒体内径与包角一键填充 NB/T 47065.1 标准鞍座尺寸")
                                        .clicked()
                                {
                                    *center_height_mm = parent_di * 0.5 + rec.axis_height_h;
                                    *width_mm = rec.base_plate_len_b1;
                                    let end_code = if spec.is_sliding { "S" } else { "F" };
                                    *name = format!("{} {}-{}", rec.saddle_type.as_str(), rec.dn_mm, end_code);
                                }
                            });
                        });

                    ui.add_space(5.0);
                    let rm = (parent_di + shell_thk) * 0.5;
                    let min_pad_arc = *wrap_angle_deg + 12.0;
                    let min_pad_thk = (0.6 * shell_thk).ceil();
                    let min_pad_width = (*width_mm + 1.56 * (rm * shell_thk).sqrt()).ceil();

                    ui.horizontal(|ui| {
                        // 左列：三视图标注图 + 垫板三条件实时校核卡
                        ui.vertical(|ui| {
                            ui.set_width(250.0);
                            let sheet_cache_id =
                                egui::Id::NULL.with(("pv_dlg_sheet_saddle", edit_id.unwrap_or(0)));
                            let mut show_std_sheet = false;
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("鞍座图示").size(10.8).color(theme::TEXT_SECONDARY));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    show_std_sheet =
                                        dialog_sheet_toggle_ui(ui, ctx, sheet_cache_id);
                                });
                            });
                            if show_std_sheet {
                                let tab_uid = app.engine.current().map_or(0, |t| t.tab_uid);
                                let vessel_od_mm = parent_di + 2.0 * shell_thk;
                                let saddle_height_mm = (*center_height_mm - parent_di * 0.5).max(100.0);
                                let base_plate_width_b2_mm = std_sad
                                    .map(|s| s.base_plate_width_b2)
                                    .unwrap_or((parent_di * 0.85).max(*width_mm + 120.0));
                                let web_thickness_mm = std_sad.map(|s| s.web_thickness_s1).unwrap_or(12.0);
                                let base_plate_thickness_mm =
                                    std_sad.map(|s| s.base_thickness_s2).unwrap_or(16.0);
                                let bolt_spec_str = std_sad.map(|s| s.bolt_spec).unwrap_or("M24");
                                let bolt_hole_count: u32 = if bolt_spec_str.starts_with("4-") {
                                    4
                                } else {
                                    2
                                };
                                let bolt_hole_dia_mm = std_sad.map(|s| s.bolt_hole_dia).unwrap_or(28.0);
                                let rib_count: u32 = if series_code == "A" { 2 } else { 4 };
                                let std_code = std_sad
                                    .map(|s| s.standard)
                                    .unwrap_or("NB/T 47065.1-2018");
                                let params_hash = sheet_params_hash(|h| {
                                    use std::hash::Hash;
                                    vessel_od_mm.to_bits().hash(h);
                                    series_code.hash(h);
                                    wrap_angle_deg.to_bits().hash(h);
                                    saddle_height_mm.to_bits().hash(h);
                                    width_mm.to_bits().hash(h);
                                    base_plate_width_b2_mm.to_bits().hash(h);
                                    web_thickness_mm.to_bits().hash(h);
                                    base_plate_thickness_mm.to_bits().hash(h);
                                    rib_count.hash(h);
                                    bolt_spec_str.hash(h);
                                    bolt_hole_count.hash(h);
                                    bolt_hole_dia_mm.to_bits().hash(h);
                                    std_code.hash(h);
                                });
                                render_dialog_sheet_preview(
                                    ui,
                                    ctx,
                                    &DialogSheetPreviewSpec {
                                        cache_id: sheet_cache_id,
                                        tab_uid,
                                        params_hash,
                                        view_kind: pv_ui_kit::canvas_2d::view_kind::SADDLE,
                                        desired_size: Vec2::new(245.0, 195.0),
                                        enlarged_title: "卧式鞍座国标图纸 (NB/T 47065.1-2018)",
                                    },
                                    || {
                                        pv_export::build_saddle_sheet(&pv_export::SaddleSheetParams {
                                            vessel_od_mm,
                                            saddle_type: &series_code,
                                            wrap_angle_deg: *wrap_angle_deg,
                                            saddle_height_mm,
                                            base_plate_len_b1_mm: *width_mm,
                                            base_plate_width_b2_mm,
                                            web_thickness_mm,
                                            base_plate_thickness_mm,
                                            rib_count,
                                            bolt_spec: bolt_spec_str,
                                            bolt_hole_count,
                                            bolt_hole_dia_mm,
                                            has_wear_plate: true,
                                            standard: std_code,
                                        })
                                    },
                                );
                            } else {
                                let (rect, _) = diagrams::adaptive_diagram_rect(ui, 245.0, 200.0);
                                diagrams::draw_saddle_diagram(
                                    ui.painter(),
                                    rect,
                                    parent_di,
                                    *center_height_mm,
                                    *wrap_angle_deg,
                                    *width_mm,
                                );
                            }
                            ui.add_space(4.0);
                            gh_group_box(ui, "垫板起作用三条件实时校核", |ui| {
                                let pad_t_actual = std_sad.map(|s| s.repad_thickness).unwrap_or(min_pad_thk);
                                let pad_w_actual = std_sad.map(|s| s.repad_width).unwrap_or(min_pad_width);
                                let c2_ok = pad_t_actual >= min_pad_thk;
                                let c3_ok = pad_w_actual >= min_pad_width;
                                // 鞍座标准表未录入垫板弧长/包角，无法自动校核，如实提示人工核对（不得默认打 ✓）
                                ui.label(
                                    RichText::new(format!("① 垫板包角 ≥ {min_pad_arc:.0}° (α+12°)：标准表未含垫板弧长，请人工核对"))
                                        .size(10.4)
                                        .color(Color32::from_rgb(196, 102, 16)),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "② 垫板厚 t4={pad_t_actual:.0} ≥ {min_pad_thk:.0}mm (0.6δs) {}",
                                        if c2_ok { "✓" } else { "⚠" }
                                    ))
                                    .size(10.4)
                                    .color(if c2_ok { theme::WORKSHOP_GREEN } else { Color32::from_rgb(196, 102, 16) }),
                                );
                                ui.label(
                                    RichText::new(format!(
                                        "③ 垫板宽 b4={pad_w_actual:.0} ≥ {min_pad_width:.0}mm {}",
                                        if c3_ok { "✓" } else { "⚠" }
                                    ))
                                    .size(10.4)
                                    .color(if c3_ok { theme::WORKSHOP_GREEN } else { Color32::from_rgb(196, 102, 16) }),
                                );
                                ui.label(
                                    RichText::new(format!("母壳只读：Di={parent_di:.0}mm, δs={shell_thk:.0}mm"))
                                        .size(10.2)
                                        .color(theme::TEXT_MUTED),
                                );
                            });
                        });

                        // 右列：高惠风格分组表单（基本参数 + 4 组 NB/T 47065.1 标准细部）
                        ui.vertical(|ui| {
                            ui.set_width(450.0);
                            gh_group_box(ui, "基本定位与包角", |ui| {
                                Grid::new("sad_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                    ui.label("支座名称:");
                                    ui.text_edit_singleline(name);
                                    ui.end_row();
                                    ui.label("鞍座 / 垫板材料:");
                                    ui.horizontal(|ui| {
                                        material_picker_ui(ui, "sad_mat", material, shell_mat.as_deref(), 90.0);
                                        ui.label("垫板:");
                                        material_picker_ui(ui, "sad_pad_mat", &mut spec.repad_material, shell_mat.as_deref(), 90.0);
                                    });
                                    ui.end_row();
                                    let dim_locked = std_hdr.lock_to_standard && std_sad.is_some();
                                    ui.label("轴向位置 / 中心高 H:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0).suffix("mm"));
                                        ui.label("H:");
                                        ui.add_enabled(
                                            !dim_locked,
                                            egui::DragValue::new(center_height_mm).range(400.0..=5000.0).speed(10.0).suffix("mm"),
                                        )
                                        .on_disabled_hover_text("已按 NB/T 47065.1 锁定中心高；取消「按标准锁定尺寸」可非标覆写");
                                    });
                                    ui.end_row();
                                    ui.label("包角 α / 底板宽 b1:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(wrap_angle_deg).range(120.0..=150.0).suffix("°"));
                                        for a in [120.0, 150.0] {
                                            if ui.selectable_label((*wrap_angle_deg - a).abs() < 1.0, format!("{a:.0}°")).clicked() {
                                                *wrap_angle_deg = a;
                                            }
                                        }
                                        ui.label("b1:");
                                        ui.add_enabled(
                                            !dim_locked,
                                            egui::DragValue::new(width_mm).range(120.0..=600.0).suffix("mm"),
                                        )
                                        .on_disabled_hover_text("已按 NB/T 47065.1 锁定底板宽；取消「按标准锁定尺寸」可非标覆写");
                                    });
                                    ui.end_row();
                                });
                            });
                            ui.add_space(4.0);
                            if let Some(sad) = std_sad {
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(218.0);
                                        gh_group_box(ui, "底板与腹板 (NB/T 47065.1)", |ui| {
                                            gh_kv_chip(ui, "底板长 L1×宽 b1", &format!("{:.0} × {:.0} mm", sad.base_plate_width_b2, sad.base_plate_len_b1), false);
                                            gh_kv_chip(ui, "底板厚 t1 / 腹板厚 t2", &format!("{:.0} / {:.0} mm", sad.base_thickness_s2, sad.web_thickness_s1), false);
                                            gh_kv_chip(ui, "鞍座净高 h", &format!("{:.0} mm", sad.axis_height_h), true);
                                        });
                                    });
                                    ui.vertical(|ui| {
                                        ui.set_width(218.0);
                                        gh_group_box(ui, "筋板与垫板细部", |ui| {
                                            gh_kv_chip(ui, "筋板厚 t3", &format!("{:.0} mm", sad.rib_thickness_s3), false);
                                            gh_kv_chip(ui, "垫板宽 b4 × 厚 t4", &format!("{:.0} × {:.0} mm", sad.repad_width, sad.repad_thickness), true);
                                            gh_kv_chip(ui, "垫板包角", &format!("{:.0}° (≥α+12°)", min_pad_arc), false);
                                        });
                                    });
                                });
                                ui.add_space(4.0);
                                gh_group_box(ui, "地脚螺栓与承载能力", |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        gh_kv_chip(ui, "标准型号", &format!("{} DN{} ({}°)", sad.saddle_type.as_str(), sad.dn_mm, angle_u32), true);
                                        ui.separator();
                                        gh_kv_chip(ui, "螺栓", &format!("{} (孔Φ{:.0})", sad.bolt_spec, sad.bolt_hole_dia), false);
                                        ui.separator();
                                        gh_kv_chip(ui, "孔距 L2", &format!("{:.0} mm", sad.bolt_spacing_b), false);
                                        if spec.is_sliding {
                                            ui.separator();
                                            gh_kv_chip(ui, "长圆孔 L", &format!("{:.0} mm", sad.slot_length_l), true);
                                        }
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        gh_kv_chip(ui, "允许载荷 Q", &format!("{:.0} kN", sad.allowable_load_kn), true);
                                        ui.separator();
                                        gh_kv_chip(ui, "单座重", &format!("{:.1} kg", sad.weight_kg), false);
                                        ui.separator();
                                        gh_kv_chip(ui, "端型", if spec.is_sliding { "S 滑动端" } else { "F 固定端" }, false);
                                    });
                                });
                                ui.add_space(4.0);
                                crate::dialog_helpers::cad_result_card(
                                    ui,
                                    "四部件拆解规格预览（元件树选中各子件可独立查看完整表）",
                                    |ui| {
                                        let rmat = if spec.repad_material.trim().is_empty() {
                                            material.as_str()
                                        } else {
                                            spec.repad_material.trim()
                                        };
                                        ui.label(
                                            RichText::new(format!(
                                                "垫板：{:.0}×{:.1}mm ({:.0}°, {rmat}) | 腹板：δ2={:.1}mm l1={:.0}mm | 筋板：δ3={:.1}mm | 底板：{:.0}×{:.0}×δ1={:.1}mm ({})",
                                                sad.repad_width,
                                                sad.repad_thickness,
                                                min_pad_arc,
                                                sad.web_thickness_s1,
                                                sad.base_plate_width_b2,
                                                sad.rib_thickness_s3,
                                                sad.base_plate_len_b1,
                                                sad.base_plate_width_b2,
                                                sad.base_thickness_s2,
                                                sad.bolt_spec,
                                            ))
                                            .size(10.3)
                                            .color(theme::TEXT_SECONDARY),
                                        );
                                    },
                                );
                            }
                        });
                    });
                },
                |ui| dialog_footer_buttons_ui(ui, is_edit, true, btn_lbl),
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
                let kind = AttachmentKind::Saddle {
                    axial_offset_mm: *axial_offset_mm,
                    center_height_mm: *center_height_mm,
                    wrap_angle_deg: *wrap_angle_deg,
                    width_mm: *width_mm,
                    spec: spec.clone(),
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
                        visual: PartVisual::rgb(138, 184, 52),
                    });
                }
                if act == DialogAction::ConfirmAndContinue {
                    *axial_offset_mm += 2000.0;
                    spec.is_sliding = !spec.is_sliding;
                } else if act == DialogAction::ConfirmClose {
                    close_clicked = true;
                }
            }
            if !keep_open || close_clicked {
                ctx.data_mut(|d| d.remove_temp::<StandardDrivenHeaderState>(std_id));
                clear_dialog_sheet_preview(
                    ctx,
                    egui::Id::NULL.with(("pv_dlg_sheet_saddle", edit_id.unwrap_or(0))),
                );
            } else {
                ctx.data_mut(|d| d.insert_temp(std_id, std_hdr));
            }
        }
        ActiveDialog::SupportLug {
            edit_id,
            name,
            material,
            axial_offset_mm,
            count,
            start_angle_deg,
            slotted_hole,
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
            );
            submit_cmd = cmd;
            if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                close_clicked = true;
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

            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_equatorial_col",
                "球罐赤道支柱组 (GB/T 12337-2014)",
                [650.0, 395.0],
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

            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_preweld_clip",
                "外壁预焊件组（批量角度布置）",
                [650.0, 450.0],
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

            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_helical_strake",
                "塔器防风振螺旋破风板 (NB/T 47041)",
                [685.0, 475.0],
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
