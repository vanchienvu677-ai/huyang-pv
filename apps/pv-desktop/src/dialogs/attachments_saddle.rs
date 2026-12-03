//! 卧式鞍座三段式参数对话框（NB/T 47065.1-2018；表驱动骨架 + 型式选择器试点件）

use super::*;
use crate::dialog_helpers::{
    TypeDiagramParams, gh_conformance_banner_ui, gh_validation_banner, override_banner_ui,
    saddle_type_options, spec_field_row_ui_with_disabled_hover, spec_form_align_standard,
    spec_form_notes_save, spec_form_session, type_picker_button_ui,
};
use pv_standards::{SaddleActual, check_saddle_conformance, saddle_field_spec_group};

/// 纯函数：鞍座型式切换后按标准表回正包角（新选型式未收录当前包角时切至已收录包角）
fn saddle_align_wrap_angle(series: &str, wrap_angle_deg: u32, dn: u32, current: &mut f64) {
    if StandardsCatalog::find_saddle(series, wrap_angle_deg, dn).is_some() {
        return;
    }
    for a in [150_u32, 120] {
        if StandardsCatalog::find_saddle(series, a, dn).is_some() {
            *current = f64::from(a);
            break;
        }
    }
}

/// 纯函数：根据父筒体长与首座鞍座轴向位置计算对侧对称位置（避免右端定位时反推回同侧）
#[must_use]
pub(crate) fn compute_symmetric_saddle_axial(parent_length_mm: f64, axial_offset_mm: f64) -> f64 {
    let len = if parent_length_mm > 100.0 {
        parent_length_mm
    } else {
        4000.0
    };
    let sym = (len - axial_offset_mm).clamp(0.0, len);
    if (sym - axial_offset_mm).abs() < 400.0 {
        if axial_offset_mm <= len * 0.5 {
            (axial_offset_mm + 400.0).min(len)
        } else {
            (axial_offset_mm - 400.0).max(0.0)
        }
    } else {
        sym
    }
}

/// 纯函数：根据鞍座弹窗参数生成提交命令；若勾选对称成对，在新建态同时生成配对固定端(F)/滑动端(S)鞍座
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_saddle_submit_commands(
    parent_id: NodeId,
    parent_length_mm: f64,
    edit_id: Option<NodeId>,
    name: &str,
    material: &str,
    axial_offset_mm: f64,
    center_height_mm: f64,
    wrap_angle_deg: f64,
    width_mm: f64,
    spec: &SaddleDetailSpec,
    symmetric_pair: bool,
) -> (Option<EngineCommand>, Vec<EngineCommand>) {
    let kind = AttachmentKind::Saddle {
        axial_offset_mm,
        center_height_mm,
        wrap_angle_deg,
        width_mm,
        spec: spec.clone(),
    };
    if let Some(id) = edit_id {
        return (
            Some(EngineCommand::UpdateAttachment {
                node_id: id,
                name: name.to_string(),
                material: material.to_string(),
                kind,
            }),
            Vec::new(),
        );
    }
    if !symmetric_pair {
        return (
            Some(EngineCommand::AttachToMain {
                parent_main_id: parent_id,
                name: name.to_string(),
                material: material.to_string(),
                kind,
                visual: PartVisual::rgb(138, 184, 52),
            }),
            Vec::new(),
        );
    }
    let strip_suffix = name
        .trim()
        .trim_end_matches("-F")
        .trim_end_matches("-S")
        .trim_end_matches("(F)")
        .trim_end_matches("(S)")
        .trim();
    let first_name = if spec.is_sliding {
        format!("{strip_suffix}-S")
    } else {
        format!("{strip_suffix}-F")
    };
    let mut mirror_spec = spec.clone();
    mirror_spec.is_sliding = !spec.is_sliding;
    let second_name = if mirror_spec.is_sliding {
        format!("{strip_suffix}-S")
    } else {
        format!("{strip_suffix}-F")
    };
    let mirror_axial = compute_symmetric_saddle_axial(parent_length_mm, axial_offset_mm);
    let mirror_kind = AttachmentKind::Saddle {
        axial_offset_mm: mirror_axial,
        center_height_mm,
        wrap_angle_deg,
        width_mm,
        spec: mirror_spec,
    };
    let cmd1 = EngineCommand::AttachToMain {
        parent_main_id: parent_id,
        name: first_name,
        material: material.to_string(),
        kind,
        visual: PartVisual::rgb(138, 184, 52),
    };
    let cmd2 = EngineCommand::AttachToMain {
        parent_main_id: parent_id,
        name: second_name,
        material: material.to_string(),
        kind: mirror_kind,
        visual: PartVisual::rgb(138, 184, 52),
    };
    (Some(cmd1), vec![cmd2])
}

#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_saddle_dialog(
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
    let mut handled = false;

    if let ActiveDialog::Saddle {
        edit_id,
        name,
        material,
        axial_offset_mm,
        center_height_mm,
        wrap_angle_deg,
        width_mm,
        spec,
    } = dlg
    {
        // 命中鞍座弹窗即由本处理器认领（编排器据此不再逐帧回滚预览事务）
        handled = true;
        let pctx = resolve_parent_context(app, *edit_id);
        let is_edit = edit_id.is_some();
        let sym_id = egui::Id::NULL.with(("pv_saddle_symmetric_pair", edit_id.unwrap_or(0)));
        let mut symmetric_pair = ctx
            .data_mut(|d| d.get_temp::<bool>(sym_id))
            .unwrap_or(false);
        let std_id = egui::Id::NULL.with(("pv_saddle_std_hdr", edit_id.unwrap_or(0)));
        // ② 表驱动骨架状态键与联动待刷新标记键
        let spec_key = egui::Id::NULL.with(("pv_saddle_spec_form", edit_id.unwrap_or(0)));
        let trig_key = egui::Id::NULL.with(("pv_saddle_spec_trigger", edit_id.unwrap_or(0)));
        let init_di = pctx
            .as_ref()
            .map(|p| p.parent_di_mm)
            .unwrap_or_else(|| app.suggested_diameter_mm());
        let init_ang = if *wrap_angle_deg >= 135.0 { 150 } else { 120 };
        let init_series = if spec.saddle_type.trim().is_empty() {
            "BI"
        } else {
            spec.saddle_type.trim()
        };
        let init_std_sad =
            StandardsCatalog::find_saddle(init_series, init_ang, init_di.round() as u32)
                .or_else(|| StandardsCatalog::find_saddle("BI", init_ang, init_di.round() as u32))
                .or_else(|| StandardsCatalog::find_saddle("BII", init_ang, init_di.round() as u32))
                .or_else(|| StandardsCatalog::find_saddle("A", init_ang, init_di.round() as u32));
        let init_sad_dev = check_saddle_conformance(
            init_std_sad,
            SaddleActual {
                axis_height_h_mm: Some((*center_height_mm - init_di * 0.5).max(0.0)),
                wrap_angle_deg: Some(*wrap_angle_deg),
                base_plate_len_b1_mm: Some(*width_mm),
                base_plate_width_b2_mm: None,
            },
            None,
        )
        .is_non_standard();
        let mut std_hdr = ctx
            .data_mut(|d| d.get_temp::<StandardDrivenHeaderState>(std_id))
            .unwrap_or_else(|| {
                let mut s = StandardDrivenHeaderState::new("NB/T 47065.1-2018");
                if is_edit && init_sad_dev {
                    s.lock_to_standard = false;
                }
                s
            });
        let btn_lbl = if is_edit {
            "保存修改"
        } else if symmetric_pair {
            "成对挂载 F+S"
        } else {
            "确定挂载"
        };
        let can_confirm_cell = std::cell::Cell::new(true);
        let mut open_ent_capture = false;
        let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "saddle_param",
                "卧式鞍座 (NB/T 47065.1-2018)",
                [745.0, 580.0],
                &mut keep_open,
                |ui| {
                    let mut errs = Vec::new();
                    if name.trim().is_empty() {
                        errs.push("鞍座名称不能为空".to_string());
                    }
                    if *width_mm <= 0.0 || *center_height_mm <= 0.0 {
                        errs.push("鞍座底板宽度 b1 与中心高 H 必须大于 0".to_string());
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errs, &[]));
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
                    // ② 联动：标准头应用转为待刷新标记（接入件消费后按规格组重取默认值）
                    if hdr_out.standard_applied {
                        ctx.data_mut(|d| d.insert_temp(trig_key, true));
                    }
                    let sad_conf = check_saddle_conformance(
                        std_sad,
                        SaddleActual {
                            axis_height_h_mm: Some((*center_height_mm - parent_di * 0.5).max(0.0)),
                            wrap_angle_deg: Some(*wrap_angle_deg),
                            base_plate_len_b1_mm: Some(*width_mm),
                            base_plate_width_b2_mm: None,
                        },
                        None,
                    );
                    gh_conformance_banner_ui(ui, &sad_conf);

                    // 顶部高惠选型控制栏：A/BI/BII + 固定端(F)/滑动端(S) + 腹板位置 + 一键推荐
                    Frame::new()
                        .fill(theme::SURFACE_SUBHEADER)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(2))
                        .inner_margin(Margin::symmetric(8, 5))
                        .show(ui, |ui| {
                            ui.horizontal_wrapped(|ui| {
                                // ③ 公共型式选择器：左列 NB/T 47065.1 真源选项 + 右正视/俯视/剖视示意图
                                let tp_key = egui::Id::NULL.with(("pv_saddle_type_picker", edit_id.unwrap_or(0)));
                                let angle_tp = if *wrap_angle_deg >= 135.0 { 150_u32 } else { 120 };
                                let opts = saddle_type_options(angle_tp, parent_di.round() as u32);
                                let mut sel = spec.saddle_type.trim().to_string();
                                let params = TypeDiagramParams {
                                    dn_mm: parent_di,
                                    wrap_angle_deg: *wrap_angle_deg,
                                    center_height_mm: *center_height_mm,
                                    base_width_mm: *width_mm,
                                    ..TypeDiagramParams::default()
                                };
                                if type_picker_button_ui(ui, tp_key, &opts, &mut sel, &params) {
                                    spec.saddle_type = sel;
                                    saddle_align_wrap_angle(spec.saddle_type.trim(), angle_tp, parent_di.round() as u32, wrap_angle_deg);
                                    ctx.data_mut(|d| d.insert_temp(trig_key, true));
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

                    // —— ② 表驱动骨架会话接入（加载/播种/联动标记消费由接入件托管） ——
                    let spec_series = spec.saddle_type.trim().to_string();
                    let spec_angle = if *wrap_angle_deg >= 135.0 { 150_u32 } else { 120 };
                    let spec_group = saddle_field_spec_group(
                        &spec_series,
                        spec_angle,
                        parent_di.round() as u32,
                        parent_di,
                    );
                    let mut spec_form = spec_form_session(
                        ctx,
                        spec_key,
                        Some(trig_key),
                        &spec_group,
                        &[("center_height_h", *center_height_mm), ("base_width_b1", *width_mm)],
                    );
                    // ②「按标准锁定尺寸 / 按标准刷新」复位语义：覆盖字段同样回标准值并解除
                    // 覆盖标记（与法兰/视镜「按国标同步」口径一致），避免「锁定但非标」矛盾
                    if hdr_out.standard_applied {
                        let std_pairs: Vec<(&str, f64)> = spec_group
                            .fields
                            .iter()
                            .filter(|f| {
                                matches!(f.code.as_str(), "center_height_h" | "base_width_b1")
                            })
                            .filter_map(|f| match &f.default {
                                pv_standards::FieldValue::Num(v) => Some((f.code.as_str(), *v)),
                                _ => None,
                            })
                            .collect();
                        spec_form_align_standard(
                            &mut spec_form,
                            &std_pairs,
                            &["center_height_h", "base_width_b1"],
                        );
                    }

                    ui.add_space(5.0);
                    let rm = (parent_di + shell_thk) * 0.5;
                    let min_pad_arc = *wrap_angle_deg + 12.0;
                    let min_pad_thk = (0.6 * shell_thk).ceil();
                    let min_pad_width = (*width_mm + 1.56 * (rm * shell_thk).sqrt()).ceil();

                    let avail_w = ui.available_width();
                    let left_w = (avail_w * 0.35).clamp(210.0, 290.0);
                    let right_w = (avail_w - left_w - 10.0).max(320.0);
                    ui.horizontal(|ui| {
                        // 左列：三视图标注图 + 垫板三条件实时校核卡
                        ui.vertical(|ui| {
                            ui.set_width(left_w);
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
                            ui.set_width(right_w);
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
                                    ui.label("轴向位置:");
                                    ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0).suffix("mm"));
                                    ui.end_row();
                                    let _ = spec_field_row_ui_with_disabled_hover(
                                        ui,
                                        &spec_group,
                                        &mut spec_form,
                                        "center_height_h",
                                        !dim_locked,
                                        "已按 NB/T 47065.1 锁定中心高；取消「按标准锁定尺寸」可非标覆写",
                                    );
                                    ui.end_row();
                                    ui.label("包角 α:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(wrap_angle_deg).range(120.0..=150.0).suffix("°"));
                                        for a in [120.0, 150.0] {
                                            if ui.selectable_label((*wrap_angle_deg - a).abs() < 1.0, format!("{a:.0}°")).clicked() {
                                                *wrap_angle_deg = a;
                                                // ② 包角变更 → 骨架联动待刷新（下一帧按新包角重取标准默认值）
                                                ctx.data_mut(|d| d.insert_temp(trig_key, true));
                                            }
                                        }
                                    });
                                    ui.end_row();
                                    let _ = spec_field_row_ui_with_disabled_hover(
                                        ui,
                                        &spec_group,
                                        &mut spec_form,
                                        "base_width_b1",
                                        !dim_locked,
                                        "已按 NB/T 47065.1 锁定底板宽；取消「按标准锁定尺寸」可非标覆写",
                                    );
                                    ui.end_row();
                                    if !is_edit {
                                        let parent_len_show = pctx
                                            .as_ref()
                                            .map(|p| p.parent_length_mm)
                                            .filter(|l| *l > 100.0)
                                            .unwrap_or(4000.0);
                                        let mirror_x = compute_symmetric_saddle_axial(
                                            parent_len_show,
                                            *axial_offset_mm,
                                        );
                                        ui.label("对称成对:");
                                        ui.checkbox(
                                            &mut symmetric_pair,
                                            format!(
                                                "同步生成对称鞍座（自动配 F+S，对侧切线端 X={mirror_x:.0}mm）"
                                            ),
                                        );
                                        ui.end_row();
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            if let Some(sad) = std_sad {
                                let sub_card_w = ((right_w - 8.0) * 0.5).max(170.0);
                                ui.horizontal(|ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(sub_card_w);
                                        gh_group_box(ui, "底板与腹板 (NB/T 47065.1)", |ui| {
                                            gh_kv_chip(ui, "底板长 L1×宽 b1", &format!("{:.0} × {:.0} mm", sad.base_plate_width_b2, sad.base_plate_len_b1), false);
                                            gh_kv_chip(ui, "底板厚 t1 / 腹板厚 t2", &format!("{:.0} / {:.0} mm", sad.base_thickness_s2, sad.web_thickness_s1), false);
                                            gh_kv_chip(ui, "鞍座净高 h", &format!("{:.0} mm", sad.axis_height_h), true);
                                        });
                                    });
                                    ui.vertical(|ui| {
                                        ui.set_width(sub_card_w);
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
                    // —— ② 骨架写回 + ④ 非标覆盖横幅 + 参数范围校验 + 备注/状态持久化 ——
                    *center_height_mm = spec_form.num("center_height_h").unwrap_or(*center_height_mm);
                    *width_mm = spec_form.num("base_width_b1").unwrap_or(*width_mm);
                    override_banner_ui(ui, &spec_group, &spec_form);
                    let _ = gh_validation_banner(ui, &spec_group.validate(&spec_form.values), &[]);
                    spec_form_notes_save(ui, ctx, spec_key, &spec_group, &spec_form);
                },
                |ui| {
                    let mut action = DialogAction::None;
                    ui.horizontal(|ui| {
                        if ui
                            .small_button("★ 存入企业元件库")
                            .on_hover_text("打开企业复用元件库，直接将当前鞍座方案入库复用")
                            .clicked()
                        {
                            open_ent_capture = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            action = dialog_footer_checked_buttons_ui(
                                ui,
                                is_edit,
                                true,
                                btn_lbl,
                                can_confirm_cell.get(),
                            );
                        });
                    });
                    action
                },
            )
            .unwrap_or(DialogAction::None);
        if open_ent_capture {
            attachments_nozzle::open_enterprise_library_capture_for_node(app, *edit_id);
        }
        if act == DialogAction::Cancel {
            close_clicked = true;
        } else if matches!(
            act,
            DialogAction::ApplyKeepOpen
                | DialogAction::ConfirmAndContinue
                | DialogAction::ConfirmClose
        ) {
            if let Some(pid) = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app))
            {
                let p_len = pctx
                    .as_ref()
                    .map(|p| p.parent_length_mm)
                    .filter(|l| *l > 100.0)
                    .unwrap_or(4000.0);
                let (first_cmd, more_cmds) = build_saddle_submit_commands(
                    pid,
                    p_len,
                    *edit_id,
                    name,
                    material,
                    *axial_offset_mm,
                    *center_height_mm,
                    *wrap_angle_deg,
                    *width_mm,
                    spec,
                    symmetric_pair,
                );
                submit_cmd = first_cmd;
                extra_cmds.extend(more_cmds);
            }
            if act == DialogAction::ConfirmAndContinue {
                *axial_offset_mm += 2000.0;
                spec.is_sliding = !spec.is_sliding;
            } else if act == DialogAction::ConfirmClose {
                close_clicked = true;
            }
        }
        let saddle_pid = pctx
            .as_ref()
            .map(|p| p.parent_id)
            .or_else(|| resolve_target_main_id(app));
        if edit_id.is_some() || saddle_pid.is_some() {
            let sad_kind = AttachmentKind::Saddle {
                axial_offset_mm: *axial_offset_mm,
                center_height_mm: *center_height_mm,
                wrap_angle_deg: *wrap_angle_deg,
                width_mm: *width_mm,
                spec: spec.clone(),
            };
            let sad_hash = sheet_params_hash(|h| {
                use std::hash::Hash;
                name.hash(h);
                material.hash(h);
                axial_offset_mm.to_bits().hash(h);
                center_height_mm.to_bits().hash(h);
                wrap_angle_deg.to_bits().hash(h);
                width_mm.to_bits().hash(h);
                spec.saddle_type.hash(h);
                spec.is_sliding.hash(h);
            });
            sync_live_preview_tx(
                app,
                ctx,
                state,
                "saddle_param",
                sad_hash,
                *edit_id,
                |id| EngineCommand::UpdateAttachment {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind: sad_kind.clone(),
                },
                || EngineCommand::AttachToMain {
                    parent_main_id: saddle_pid.unwrap_or(0),
                    name: name.clone(),
                    material: material.clone(),
                    kind: sad_kind.clone(),
                    visual: PartVisual::rgb(232, 166, 48),
                },
            );
        }
        if !keep_open || close_clicked {
            ctx.data_mut(|d| {
                d.remove_temp::<StandardDrivenHeaderState>(std_id);
                d.remove_temp::<bool>(sym_id);
                d.remove_temp::<crate::dialog_helpers::SpecFormState>(spec_key);
            });
            clear_dialog_sheet_preview(
                ctx,
                egui::Id::NULL.with(("pv_dlg_sheet_saddle", edit_id.unwrap_or(0))),
            );
        } else {
            ctx.data_mut(|d| {
                d.insert_temp(std_id, std_hdr);
                d.insert_temp(sym_id, symmetric_pair);
            });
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

#[cfg(test)]
mod route_claim_tests {
    use super::*;

    fn route_frame_state() -> DialogFrameState {
        DialogFrameState {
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
        }
    }

    /// D1 回归：鞍座弹窗打开时处理器必须认领路由（返回 true）——
    /// 返回 false 会让编排器误判「无处理器认领」而逐帧回滚实时预览事务
    #[test]
    fn saddle_dialog_route_claims_when_open() -> Result<(), String> {
        let mut app = PvStudioApp::new_for_test();
        let ctx = Context::default();
        let mut dlg = ActiveDialog::Saddle {
            edit_id: None,
            name: "鞍座1".to_string(),
            material: "Q235B".to_string(),
            axial_offset_mm: 800.0,
            center_height_mm: 700.0,
            wrap_angle_deg: 120.0,
            width_mm: 170.0,
            spec: SaddleDetailSpec::default(),
        };
        let mut state = route_frame_state();
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(1280.0, 800.0),
            )),
            ..Default::default()
        };
        let mut claimed = false;
        let mut out = ctx.run_ui(raw, |_ui| {
            claimed = try_show_saddle_dialog(&mut dlg, &mut app, &ctx, &mut state);
        });
        out.textures_delta.clear();
        assert!(claimed, "鞍座弹窗打开时处理器必须认领路由（返回 true）");
        Ok(())
    }
}

#[cfg(test)]
mod t2c_saddle_tests {
    use super::*;

    #[test]
    fn test_saddle_symmetric_pair_generates_fixed_and_sliding() {
        let spec = SaddleDetailSpec {
            saddle_type: "BI".to_string(),
            is_sliding: false,
            ..Default::default()
        };

        let (first, extra) = build_saddle_submit_commands(
            100,
            5000.0,
            None,
            "BI 1600-F",
            "Q235B",
            800.0,
            1100.0,
            120.0,
            250.0,
            &spec,
            true,
        );
        assert!(first.is_some());
        assert_eq!(
            extra.len(),
            1,
            "勾选对称生成时应同时生成固定端与滑动端两台鞍座"
        );

        let is_valid_pair = matches!(
            (&first, extra.first()),
            (
                Some(EngineCommand::AttachToMain { .. }),
                Some(EngineCommand::AttachToMain { .. }),
            )
        );
        assert!(is_valid_pair, "返回的不是对称 Saddle AttachToMain 命令对");
        if let (
            Some(EngineCommand::AttachToMain {
                name: n1,
                kind:
                    AttachmentKind::Saddle {
                        axial_offset_mm: ax1,
                        spec: s1,
                        ..
                    },
                ..
            }),
            Some(EngineCommand::AttachToMain {
                name: n2,
                kind:
                    AttachmentKind::Saddle {
                        axial_offset_mm: ax2,
                        spec: s2,
                        ..
                    },
                ..
            }),
        ) = (first, extra.first())
        {
            assert!(!s1.is_sliding, "首座应为固定端 (F)");
            assert!(s2.is_sliding, "对称鞍座应自动配为滑动端 (S)");
            assert!(
                n1.ends_with("-F") && n2.ends_with("-S"),
                "命名须含 -F/-S：{n1} vs {n2}"
            );
            assert!((ax1 - 800.0).abs() < 1e-6);
            assert!(
                (*ax2 - 4200.0).abs() < 1e-6,
                "对称端距另一端切线应等于 A=800mm (即 L-A=4200mm)，实际 {ax2}"
            );
        }

        // 右半侧定位（L=5000, X=4200）时对称鞍座应落回左端 X=800
        let right_sym = compute_symmetric_saddle_axial(5000.0, 4200.0);
        assert!(
            (right_sym - 800.0).abs() < 1e-6,
            "右端定位 X=4200 时对侧鞍座应位于 800mm，实际 {right_sym}"
        );
    }
}
