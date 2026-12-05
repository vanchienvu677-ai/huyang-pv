//! 压力容器视镜三段式参数对话框（NB/T 47017-2011 / HG/T 21619~21620；表驱动骨架试点件）

use super::*;
use crate::dialog_helpers::{
    TypeDiagramParams, gh_quick_picks_row, gh_validation_banner, override_banner_ui,
    sight_glass_type_options, spec_field_row_ui, spec_form_align_standard, spec_form_notes_save,
    spec_form_session, type_picker_button_ui,
};

#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_sight_glass_dialog(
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

    if let ActiveDialog::SightGlass {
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
    } = dlg
    {
        // 命中视镜弹窗即由本处理器认领（编排器据此不再逐帧回滚预览事务）
        handled = true;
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
        // —— ② 表驱动骨架状态键与联动待刷新标记键 ——
        let spec_key = egui::Id::NULL.with(("pv_sg_spec_form", edit_id.unwrap_or(0)));
        let trig_key = egui::Id::NULL.with(("pv_sg_spec_trigger", edit_id.unwrap_or(0)));
        let spec_group = pv_standards::sight_glass_field_spec_group(
            is_ob,
            dn_mm.round() as u32,
            (*pn_mpa * 10.0).round() as u32,
        );
        // —— ② 表驱动骨架会话接入（视镜检索为最近邻恒命中，规格组直接可用） ——
        let mut spec_form = spec_form_session(
            ctx,
            spec_key,
            Some(trig_key),
            &spec_group,
            &[
                ("dn_mm", *dn_mm),
                ("pn_mpa", *pn_mpa),
                ("slot_length_mm", *slot_length_mm),
            ],
        );
        let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "sight_glass_param",
                "压力容器视镜 · NB/T 47017-2011 / HG/T 21619~21620",
                [720.0, 480.0],
                &mut keep_open,
                |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            gh_group_box(ui, "视镜选型与定位", |ui| {
                                Grid::new("sg_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                    // —— ③ 公共型式选择器：左列 NB/T 47017 / HG/T 21619~21620 真源选项
                                    //    + 右侧正视/俯视/剖视参数化示意图，替换平铺 radio ——
                                    ui.horizontal(|ui| {
                                        let tp_key = egui::Id::NULL.with(("pv_sg_type_picker", edit_id.unwrap_or(0)));
                                        let opts = sight_glass_type_options(dn_mm.round() as u32, (*pn_mpa * 10.0).round() as u32);
                                        let mut sel = if *glass_kind == SightGlassKind::Oblong {
                                            "oblong".to_string()
                                        } else {
                                            "round".to_string()
                                        };
                                        let params = TypeDiagramParams {
                                            dn_mm: *dn_mm,
                                            slot_length_mm: *slot_length_mm,
                                            projection_mm: *projection_mm,
                                            angle_deg: *angle_deg,
                                            pn_mpa: *pn_mpa,
                                            ..TypeDiagramParams::default()
                                        };
                                        if type_picker_button_ui(ui, tp_key, &opts, &mut sel, &params) {
                                            *glass_kind = if sel == "oblong" {
                                                SightGlassKind::Oblong
                                            } else {
                                                SightGlassKind::Circular
                                            };
                                            // ③ 型式变更 → 骨架联动待刷新（下一帧按新型式规格组重取标准默认值）
                                            ctx.data_mut(|d| d.insert_temp(trig_key, true));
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
                                                    // 显式选型=回归标准：骨架表单镜像并解除覆盖标记
                                                    spec_form_align_standard(
                                                        &mut spec_form,
                                                        &[("dn_mm", *dn_mm), ("pn_mpa", *pn_mpa), ("slot_length_mm", *slot_length_mm)],
                                                        &["dn_mm", "pn_mpa", "slot_length_mm"],
                                                    );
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
                                    ui.vertical(|ui| {
                                        let glass_edit = ui
                                            .add(egui::TextEdit::singleline(glass_material).desired_width(110.0));
                                        glass_edit.on_hover_text("NB/T 47017 视镜玻璃常用钢化硼硅玻璃，高温工况选石英玻璃");
                                        gh_quick_picks_row(ui, |ui| {
                                            for gm in ["钢化硼硅玻璃", "硼硅玻璃", "石英玻璃"] {
                                                let active = glass_material.trim() == gm;
                                                if ui.selectable_label(active, gm).clicked() {
                                                    *glass_material = gm.to_string();
                                                }
                                            }
                                        });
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
                                    // ② DN/PN/长圆视窗长由骨架行渲染（标准联动；组缺字段时行自动省略）
                                    let _ = spec_field_row_ui(ui, &spec_group, &mut spec_form, "dn_mm", true);
                                    ui.end_row();
                                    let _ = spec_field_row_ui(ui, &spec_group, &mut spec_form, "pn_mpa", true);
                                    ui.end_row();
                                    let _ =
                                        spec_field_row_ui(ui, &spec_group, &mut spec_form, "slot_length_mm", true);
                                    ui.end_row();
                                    ui.label("外伸高度 H(mm):");
                                    ui.add(egui::DragValue::new(projection_mm).range(250.0..=4000.0).speed(10.0));
                                    ui.end_row();
                                    ui.label("轴向距(mm):");
                                    ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                    ui.end_row();
                                    ui.label("方位角(°):");
                                    ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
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
                    // —— ② 骨架写回：联动/编辑结果落回弹窗真实字段（组缺 slot 字段时保持原值） ——
                    *dn_mm = spec_form.num("dn_mm").unwrap_or(*dn_mm);
                    *pn_mpa = spec_form.num("pn_mpa").unwrap_or(*pn_mpa);
                    if let Some(v) = spec_form.num("slot_length_mm") {
                        *slot_length_mm = v;
                    }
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
                                        // 显式同步=回归标准：骨架表单镜像并解除覆盖标记
                                        spec_form_align_standard(
                                            &mut spec_form,
                                            &[("dn_mm", *dn_mm), ("pn_mpa", *pn_mpa), ("slot_length_mm", *slot_length_mm)],
                                            &["dn_mm", "pn_mpa", "slot_length_mm"],
                                        );
                                    }
                                });
                            });
                    }
                    // —— ④ 非标覆盖横幅：列出用户手动覆盖并偏离标准联动值的字段（纯前端反馈） ——
                    override_banner_ui(ui, &spec_group, &spec_form);
                    // —— ② 参数范围校验（骨架规格组 + 位号非空）+ 备注/状态持久化 ——
                    let mut errors = spec_group.validate(&spec_form.values);
                    if name.trim().is_empty() {
                        errors.push("位号不能为空".to_string());
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &[]));
                    spec_form_notes_save(ui, ctx, spec_key, &spec_group, &spec_form);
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

    /// D1 回归：视镜弹窗打开时处理器必须认领路由（返回 true）
    #[test]
    fn sight_glass_dialog_route_claims_when_open() -> Result<(), String> {
        let mut app = PvStudioApp::new_for_test();
        let ctx = Context::default();
        let mut dlg = ActiveDialog::SightGlass {
            edit_id: None,
            name: "视镜1".to_string(),
            material: "Q235B".to_string(),
            glass_kind: SightGlassKind::Circular,
            dn_mm: 80.0,
            slot_length_mm: 0.0,
            projection_mm: 300.0,
            axial_offset_mm: 500.0,
            angle_deg: 90.0,
            pn_mpa: 0.6,
            glass_material: "钢化硼硅玻璃".to_string(),
            flange_material: "Q235B".to_string(),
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
            claimed = try_show_sight_glass_dialog(&mut dlg, &mut app, &ctx, &mut state);
        });
        out.textures_delta.clear();
        assert!(claimed, "视镜弹窗打开时处理器必须认领路由（返回 true）");
        Ok(())
    }
}
