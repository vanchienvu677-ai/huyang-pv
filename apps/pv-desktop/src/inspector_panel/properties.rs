//! 右侧属性面板「属性」页签（三联子页签：构件属性 / 整机参数 / DRC 门禁 + 工程释义联动 + 子零件/装配点详情）

use super::field_glossary::{describe_selected_sub_part, lookup_field_meaning};
use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Grid, Margin, RichText, Stroke, Ui};
use pv_engine::{EngineCommand, IssueSeverity};
use pv_model::{AssemblyPoint, AttachmentKind, MainComponentKind, NodeId, Orientation, PvDocument};
use pv_ui_kit::theme;

/// 渲染一行带国标/行标释义联动的双列 `属性 | 数值` 条目
fn glossary_prop_row(
    ui: &mut Ui,
    key: &str,
    value: &str,
    active_key: Option<&str>,
    hovered_hint: &mut Option<(String, String)>,
) {
    let meaning = lookup_field_meaning(key);
    let is_active = active_key == Some(key);
    let key_color = if is_active {
        theme::ACCENT_DARK
    } else {
        theme::TEXT_SECONDARY
    };
    let key_rt = RichText::new(key).size(11.8).color(key_color);
    let key_resp = ui
        .add(
            egui::Label::new(if is_active { key_rt.strong() } else { key_rt })
                .sense(egui::Sense::click()),
        )
        .on_hover_text(meaning.as_ref());
    let val_resp = ui
        .add(
            egui::Label::new(
                RichText::new(if value.is_empty() { "—" } else { value })
                    .size(11.8)
                    .color(theme::TEXT_PRIMARY),
            )
            .wrap()
            .sense(egui::Sense::click()),
        )
        .on_hover_text(meaning.as_ref());
    if key_resp.hovered() || key_resp.clicked() || val_resp.hovered() || val_resp.clicked() {
        *hovered_hint = Some((key.to_string(), meaning.into_owned()));
    }
    ui.end_row();
}

/// 渲染带释义联动的可编辑属性行左侧标签
fn glossary_key_label(
    ui: &mut Ui,
    key: &str,
    active_key: Option<&str>,
    hovered_hint: &mut Option<(String, String)>,
) {
    let meaning = lookup_field_meaning(key);
    let is_active = active_key == Some(key);
    let rt = RichText::new(key).size(11.8).color(if is_active {
        theme::ACCENT_DARK
    } else {
        theme::TEXT_SECONDARY
    });
    let resp = ui
        .add(
            egui::Label::new(if is_active { rt.strong() } else { rt })
                .sense(egui::Sense::click()),
        )
        .on_hover_text(meaning.as_ref());
    if resp.hovered() || resp.clicked() {
        *hovered_hint = Some((key.to_string(), meaning.into_owned()));
    }
}

/// 当右侧输入/操作控件悬停或获焦时同步更新底部国标释义条
fn track_field_hover(
    resp: &egui::Response,
    key: &str,
    hovered_hint: &mut Option<(String, String)>,
) {
    if resp.hovered() || resp.has_focus() {
        let meaning = lookup_field_meaning(key);
        *hovered_hint = Some((key.to_string(), meaning.into_owned()));
    }
}

/// 计算单个装配点的工程汇总 `(主构件数, 附属件数, 轴向总长mm, 最大包络内径mm)`
fn summarize_assembly_point(ap: &AssemblyPoint) -> (usize, usize, f64, f64) {
    let main_cnt = ap.main_chain.len();
    let att_cnt: usize = ap.main_chain.iter().map(|m| m.attachments.len()).sum();
    let total_len_mm: f64 = ap.main_chain.iter().map(|m| m.kind.axial_advance_mm()).sum();
    let max_di_mm: f64 = ap
        .main_chain
        .iter()
        .map(|m| m.kind.end_diameter_mm())
        .fold(0.0_f64, f64::max);
    (main_cnt, att_cnt, total_len_mm, max_di_mm)
}

/// 渲染三联子页签「构件属性 | 整机参数 | DRC 门禁」
pub(super) fn render_properties_tab(app: &mut PvStudioApp, ui: &mut Ui) {
    let mut open_edit = false;
    let mut open_tech_spec = false;
    let mut clear_sub_part = false;
    let mut quick_att_update: Option<(NodeId, String, String, AttachmentKind)> = None;
    let mut tube_wt_draft_next: Option<(NodeId, f64)> = None;
    let mut hovered_hint: Option<(String, String)> = None;
    let active_tab_idx = app.engine.active_tab;
    let active_hint_key = app.active_field_hint.as_ref().map(|(k, _)| k.clone());

    let (drc_err_cnt, drc_total_cnt) = app
        .engine
        .current()
        .map(|tab| {
            let issues = tab.validate_engineering_gates();
            let errs = issues
                .iter()
                .filter(|i| i.severity == IssueSeverity::Error)
                .count();
            (errs, issues.len())
        })
        .unwrap_or((0, 0));

    // 顶部三联子页签条：避免「构件属性 + 整机参数 + DRC 门禁」同屏无限向下堆叠
    let mut subtab = app.prop_subtab;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.selectable_value(&mut subtab, 0, RichText::new("构件属性").size(11.0).strong());
        ui.selectable_value(&mut subtab, 1, RichText::new("整机参数").size(11.0).strong());
        let (drc_lbl, drc_col) = if drc_total_cnt == 0 {
            ("DRC ✓".to_string(), Color32::from_rgb(16, 122, 54))
        } else if drc_err_cnt > 0 {
            (format!("DRC ✖{drc_total_cnt}"), Color32::from_rgb(192, 36, 36))
        } else {
            (format!("DRC ⚠{drc_total_cnt}"), Color32::from_rgb(176, 96, 12))
        };
        ui.selectable_value(
            &mut subtab,
            2,
            RichText::new(drc_lbl).size(11.0).strong().color(drc_col),
        );
    });
    if subtab != app.prop_subtab {
        app.prop_subtab = subtab;
        app.active_field_hint = None;
    }
    ui.add_space(3.0);
    ui.separator();
    ui.add_space(4.0);

    // 1. 「构件属性」子页签（支持：4级子零件详情卡 / 单体属性表 / 装配点快速属性编辑）
    let mut ap_update_cmd: Option<EngineCommand> = None;
    let mut ap_draft_next: Option<(usize, usize, String, [f64; 3], Orientation)> = None;
    let mut ap_draft_touched = false;

    if subtab == 0
        && let Some(tab) = app.engine.current()
    {
        if let Some(sel_id) = tab.selected_node {
            // 若在左侧树选中了该构件下的 4 级子零件，顶部渲染专属子零件详情卡片
            if let Some((sub_parent_id, sub_name, sub_spec)) = &app.selected_sub_part
                && *sub_parent_id == sel_id
                && let Some(detail) =
                    describe_selected_sub_part(&tab.doc, sel_id, sub_name, sub_spec)
            {
                Frame::new()
                    .fill(Color32::from_rgb(239, 246, 255))
                    .stroke(Stroke::new(0.9, Color32::from_rgb(166, 202, 244)))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::symmetric(8, 6))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("子零件 · {}", detail.sub_name))
                                    .size(11.5)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(
                                        egui::Button::new(
                                            RichText::new("返回父件")
                                                .size(10.0)
                                                .color(theme::ACCENT_BLUE),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    clear_sub_part = true;
                                }
                            });
                        });
                        ui.label(
                            RichText::new(format!(
                                "{}  |  {}",
                                detail.category, detail.standard
                            ))
                            .size(10.2)
                            .color(theme::ACCENT_BLUE),
                        );
                        ui.label(
                            RichText::new(format!(
                                "所属父件：{}  |  材料：{}",
                                detail.parent_name, detail.parent_material
                            ))
                            .size(10.1)
                            .color(theme::TEXT_SECONDARY),
                        );
                        if !detail.spec_summary.is_empty() {
                            ui.add_space(2.0);
                            ui.label(
                                RichText::new(format!("规格：{}", detail.spec_summary))
                                    .size(10.6)
                                    .strong()
                                    .color(theme::TEXT_PRIMARY),
                            );
                        }
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(detail.description)
                                .size(10.3)
                                .color(theme::TEXT_SECONDARY),
                        );
                    });
                ui.add_space(4.0);
                ui.label(
                    RichText::new("父构件完整工程属性")
                        .size(10.3)
                        .color(theme::TEXT_MUTED),
                );
                ui.add_space(2.0);
            }

            let props = tab.scene.props_by_id.get(&sel_id).copied().unwrap_or_default();
            let ak = active_hint_key.as_deref();

            Grid::new("ghpv_prop_grid")
                .num_columns(2)
                .striped(true)
                .spacing([10.0, 4.0])
                .min_col_width(88.0)
                .max_col_width(172.0)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("属性")
                            .size(11.2)
                            .strong()
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new("数值")
                            .size(11.2)
                            .strong()
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.end_row();

                    if let Some(mc) = tab.doc.find_main(sel_id) {
                        let clad = tab.doc.get_clad(mc.id);
                        glossary_prop_row(ui, "元件名", &mc.name, ak, &mut hovered_hint);
                        glossary_prop_row(
                            ui,
                            "模型颜色",
                            &format!(
                                "[{}, {}, {}] ({})",
                                mc.visual.r, mc.visual.g, mc.visual.b, mc.visual.alpha
                            ),
                            ak,
                            &mut hovered_hint,
                        );
                        glossary_key_label(ui, "详细参数", ak, &mut hovered_hint);
                        if ui.small_button("设置").clicked() {
                            open_edit = true;
                        }
                        ui.end_row();
                        glossary_prop_row(
                            ui,
                            "元件类型",
                            mc.kind.type_label(),
                            ak,
                            &mut hovered_hint,
                        );
                        glossary_prop_row(
                            ui,
                            "材料",
                            &clad.combined_material(&mc.material),
                            ak,
                            &mut hovered_hint,
                        );
                        glossary_prop_row(
                            ui,
                            "材料密度",
                            &format!("{} g/cm³", clad.combined_density_label(mc.density_kg_m3)),
                            ak,
                            &mut hovered_hint,
                        );
                        glossary_prop_row(
                            ui,
                            "单重(kg)",
                            &format!("{:.2}", props.weight_kg),
                            ak,
                            &mut hovered_hint,
                        );
                        if clad.is_active() {
                            let clad_wt = clad.clad_weight_kg(props.inner_area_m2);
                            glossary_prop_row(
                                ui,
                                "处理方式",
                                &clad.process_kind,
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "复(覆)层厚度",
                                &format!("{:.1} mm", clad.clad_thickness_mm),
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "复(覆)层质量",
                                &format!("{clad_wt:.2} kg"),
                                ak,
                                &mut hovered_hint,
                            );
                        }
                        if let MainComponentKind::EllipticalHead {
                            blank_thickness_mm,
                            min_formed_thickness_mm,
                            straight_flange_mm,
                            inner_diameter_mm,
                            thickness_mm,
                            standard,
                            ..
                        } = &mc.kind
                        {
                            glossary_prop_row(
                                ui,
                                "投料厚度",
                                &format!("{blank_thickness_mm:.1} mm"),
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "最小成形厚度",
                                &format!("{min_formed_thickness_mm:.2} mm"),
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "直边高度",
                                &format!("{straight_flange_mm:.0} mm"),
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(ui, "封头标准", standard, ak, &mut hovered_hint);
                            glossary_prop_row(
                                ui,
                                "体积(m³)",
                                &format!("{:.4}", props.solid_volume_m3),
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "内容积(m³)",
                                &format!("{:.4}", props.internal_volume_m3),
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "外表面积(m²)",
                                &format!("{:.4}", props.outer_area_m2),
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "内表面积(m²)",
                                &format!("{:.4}", props.inner_area_m2),
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "质心(距焊缝线)",
                                &format!("{:.2} mm", props.cg_offset_mm),
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "展开尺寸(mm)",
                                &format!("{:.1}", props.unfold_length_mm),
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "规格描述",
                                &clad.head_spec_description(
                                    *inner_diameter_mm,
                                    *thickness_mm,
                                    *min_formed_thickness_mm,
                                    *straight_flange_mm,
                                ),
                                ak,
                                &mut hovered_hint,
                            );
                        } else {
                            match &mc.kind {
                                MainComponentKind::SphereShell {
                                    inner_diameter_mm,
                                    thickness_mm,
                                    petal_bands,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "球壳内径 Di",
                                        &format!("{inner_diameter_mm:.0} mm"),
                                        ak,
                                        &mut hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "名义壁厚 δn",
                                        &format!("{thickness_mm:.1} mm"),
                                        ak,
                                        &mut hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "瓜瓣分带",
                                        &format!("{petal_bands} 带 (GB/T 12337)"),
                                        ak,
                                        &mut hovered_hint,
                                    );
                                }
                                MainComponentKind::TankBottom {
                                    diameter_mm,
                                    plate_thickness_mm,
                                    annular_ring_thickness_mm,
                                    slope_ratio,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "罐底外径 D",
                                        &format!("{diameter_mm:.0} mm"),
                                        ak,
                                        &mut hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "中幅/边缘板厚",
                                        &format!(
                                            "{plate_thickness_mm:.1} / {annular_ring_thickness_mm:.1} mm"
                                        ),
                                        ak,
                                        &mut hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "底板坡度 i",
                                        &format!("{slope_ratio:.3} (GB 50341)"),
                                        ak,
                                        &mut hovered_hint,
                                    );
                                }
                                MainComponentKind::TankRoof {
                                    diameter_mm,
                                    thickness_mm,
                                    roof_kind,
                                    rise_height_mm,
                                } => {
                                    glossary_prop_row(
                                        ui,
                                        "罐顶型式",
                                        roof_kind.label(),
                                        ak,
                                        &mut hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "内径 / 顶板厚",
                                        &format!("Φ{diameter_mm:.0} × {thickness_mm:.1} mm"),
                                        ak,
                                        &mut hovered_hint,
                                    );
                                    glossary_prop_row(
                                        ui,
                                        "拱(锥)高 H",
                                        &format!("{rise_height_mm:.0} mm"),
                                        ak,
                                        &mut hovered_hint,
                                    );
                                }
                                _ => {}
                            }
                            glossary_prop_row(
                                ui,
                                "体积(m³)",
                                &format!("{:.4}", props.solid_volume_m3),
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "内容积(m³)",
                                &format!("{:.4}", props.internal_volume_m3),
                                ak,
                                &mut hovered_hint,
                            );
                            let area_lbl = if matches!(mc.kind, MainComponentKind::Skirt { .. }) {
                                "涂装总面积(m²)"
                            } else {
                                "外表面积(m²)"
                            };
                            glossary_prop_row(
                                ui,
                                area_lbl,
                                &format!("{:.3}", props.outer_area_m2),
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "内表面积(m²)",
                                &format!("{:.3}", props.inner_area_m2),
                                ak,
                                &mut hovered_hint,
                            );
                            if let Some(snap) = tab.doc.get_computed_snapshot(mc.id)
                                && snap.weight_kg > 0.1
                            {
                                let diff_pct =
                                    ((props.weight_kg - snap.weight_kg) / snap.weight_kg * 100.0)
                                        .abs();
                                if diff_pct > 3.0 {
                                    glossary_prop_row(
                                        ui,
                                        "快照核对偏差",
                                        &format!(
                                            "快照 {:.1}kg (偏差 {:.1}%)",
                                            snap.weight_kg, diff_pct
                                        ),
                                        ak,
                                        &mut hovered_hint,
                                    );
                                }
                            }
                            glossary_prop_row(
                                ui,
                                "质心(距起始点)",
                                &format!("{:.1} mm", props.cg_offset_mm),
                                ak,
                                &mut hovered_hint,
                            );
                            glossary_prop_row(
                                ui,
                                "展开尺寸(mm)",
                                &format!("{:.1}", props.unfold_length_mm),
                                ak,
                                &mut hovered_hint,
                            );
                            let spec_desc = if clad.is_active() {
                                format!(
                                    "{} [{}+{} δc={:.0}]",
                                    mc.kind.spec_description(),
                                    clad.clad_material,
                                    mc.material,
                                    clad.clad_thickness_mm
                                )
                            } else {
                                mc.kind.spec_description()
                            };
                            glossary_prop_row(ui, "规格描述", &spec_desc, ak, &mut hovered_hint);
                        }
                    } else if let Some(att) = tab.doc.find_attachment(sel_id) {
                        let can_edit_att =
                            crate::dialogs::ActiveDialog::from_attachment(att).is_some();
                        glossary_prop_row(ui, "元件名", &att.name, ak, &mut hovered_hint);
                        glossary_prop_row(
                            ui,
                            "模型颜色",
                            &format!(
                                "[{}, {}, {}] ({})",
                                att.visual.r, att.visual.g, att.visual.b, att.visual.alpha
                            ),
                            ak,
                            &mut hovered_hint,
                        );
                        if can_edit_att {
                            glossary_key_label(ui, "详细参数", ak, &mut hovered_hint);
                            if ui.small_button("设置").clicked() {
                                open_edit = true;
                            }
                            ui.end_row();
                        }
                        glossary_prop_row(
                            ui,
                            "元件类型",
                            att.kind.type_label(),
                            ak,
                            &mut hovered_hint,
                        );
                        glossary_prop_row(ui, "材料", &att.material, ak, &mut hovered_hint);
                        glossary_prop_row(
                            ui,
                            "材料密度",
                            &format!("{:.2} g/cm³", att.density_kg_m3 / 1000.0),
                            ak,
                            &mut hovered_hint,
                        );
                        glossary_prop_row(
                            ui,
                            "单重(kg)",
                            &format!("{:.2}", props.weight_kg),
                            ak,
                            &mut hovered_hint,
                        );
                        glossary_prop_row(
                            ui,
                            "体积(m³)",
                            &format!("{:.4}", props.solid_volume_m3),
                            ak,
                            &mut hovered_hint,
                        );
                        glossary_prop_row(
                            ui,
                            "外表面积(m²)",
                            &format!("{:.4}", props.outer_area_m2),
                            ak,
                            &mut hovered_hint,
                        );
                        glossary_prop_row(
                            ui,
                            "质心(世界XYZ)",
                            &format!(
                                "({:.0}, {:.0}, {:.0}) mm",
                                props.cg_world_mm[0], props.cg_world_mm[1], props.cg_world_mm[2]
                            ),
                            ak,
                            &mut hovered_hint,
                        );
                        match &att.kind {
                            AttachmentKind::TubeBundle {
                                bundle_kind,
                                layout_pattern,
                                tube_od_mm,
                                tube_wall_thickness_mm,
                                pitch_mm,
                                length_mm,
                                outer_limit_dia_mm,
                                baffle_count,
                                baffle_cut_ratio,
                                tie_rod_count,
                                tie_rod_dia_mm,
                                ..
                            } => {
                                let max_wt = (tube_od_mm * 0.4).clamp(0.8, 8.0);
                                let current_wt = pv_model::effective_tube_wall_thickness_mm(
                                    *tube_od_mm,
                                    *tube_wall_thickness_mm,
                                );
                                let mut wt = match app.inspector_tube_wt_draft {
                                    Some((nid, v)) if nid == att.id => v,
                                    _ => current_wt,
                                };
                                let tube_id = (tube_od_mm - 2.0 * wt).max(0.0);
                                glossary_prop_row(
                                    ui,
                                    "管束型式 / 排列",
                                    &format!("{} / {}", bundle_kind.label(), layout_pattern.label()),
                                    ak,
                                    &mut hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "管外径 / 内径",
                                    &format!("Φ{tube_od_mm:.1} / Φ{tube_id:.1} mm"),
                                    ak,
                                    &mut hovered_hint,
                                );
                                glossary_key_label(ui, "管壁厚 δ(mm)", ak, &mut hovered_hint);
                                let wt_resp = ui
                                    .add(
                                        egui::DragValue::new(&mut wt)
                                            .range(0.5..=max_wt)
                                            .speed(0.1)
                                            .max_decimals(1),
                                    )
                                    .on_hover_text(
                                        "拖拽或输入换热管壁厚，松手/确认后一次性提交（防刷爆撤销栈）",
                                    );
                                track_field_hover(&wt_resp, "管壁厚 δ(mm)", &mut hovered_hint);
                                if wt_resp.dragged() || wt_resp.has_focus() {
                                    tube_wt_draft_next = Some((att.id, wt));
                                }
                                let commit_wt = wt_resp.drag_stopped()
                                    || wt_resp.lost_focus()
                                    || (wt_resp.changed()
                                        && !wt_resp.dragged()
                                        && !wt_resp.has_focus());
                                if commit_wt && (wt - current_wt).abs() > 1e-4 {
                                    let mut updated_kind = att.kind.clone();
                                    if let AttachmentKind::TubeBundle {
                                        tube_wall_thickness_mm: wt_slot,
                                        ..
                                    } = &mut updated_kind
                                    {
                                        *wt_slot = wt;
                                    }
                                    quick_att_update = Some((
                                        att.id,
                                        att.name.clone(),
                                        att.material.clone(),
                                        updated_kind,
                                    ));
                                    tube_wt_draft_next = None;
                                }
                                ui.end_row();
                                glossary_prop_row(
                                    ui,
                                    "管心距 / 管长",
                                    &format!("P={pitch_mm:.1}  L={length_mm:.0} mm"),
                                    ak,
                                    &mut hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "限定圆 / 折流板",
                                    &format!(
                                        "DL={outer_limit_dia_mm:.0}  ×{baffle_count}块 ({:.0}%)",
                                        baffle_cut_ratio * 100.0
                                    ),
                                    ak,
                                    &mut hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "拉杆配置",
                                    &format!("×{tie_rod_count}根  Φ{tie_rod_dia_mm:.0} mm"),
                                    ak,
                                    &mut hovered_hint,
                                );
                            }
                            AttachmentKind::SphereColumns {
                                count,
                                column_od_mm,
                                drop_height_mm,
                            } => {
                                glossary_prop_row(
                                    ui,
                                    "支柱数 / 外径",
                                    &format!("×{count}  Φ{column_od_mm:.0} mm"),
                                    ak,
                                    &mut hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "球心至底高",
                                    &format!("{drop_height_mm:.0} mm"),
                                    ak,
                                    &mut hovered_hint,
                                );
                            }
                            AttachmentKind::PreWeldClip {
                                count,
                                latitude_deg,
                                clip_width_mm,
                                clip_height_mm,
                                azimuths_deg,
                            } => {
                                glossary_prop_row(
                                    ui,
                                    "数量 / 纬度角",
                                    &format!("×{count}  {latitude_deg:.1}°"),
                                    ak,
                                    &mut hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "单件尺寸",
                                    &format!("{clip_width_mm:.0}×{clip_height_mm:.0} mm"),
                                    ak,
                                    &mut hovered_hint,
                                );
                                if !azimuths_deg.is_empty() {
                                    glossary_prop_row(
                                        ui,
                                        "方位角表达式",
                                        &pv_model::format_azimuth_expression(azimuths_deg),
                                        ak,
                                        &mut hovered_hint,
                                    );
                                }
                            }
                            AttachmentKind::HelicalStrake {
                                height_mm,
                                pitch_mm,
                                starts,
                                width_mm,
                                thickness_mm,
                                ..
                            } => {
                                glossary_prop_row(
                                    ui,
                                    "头数 / 覆罩高",
                                    &format!("{starts}头  H={height_mm:.0} mm"),
                                    ak,
                                    &mut hovered_hint,
                                );
                                glossary_prop_row(
                                    ui,
                                    "螺距 / 截面",
                                    &format!(
                                        "P={pitch_mm:.0}  {width_mm:.0}×{thickness_mm:.0} mm"
                                    ),
                                    ak,
                                    &mut hovered_hint,
                                );
                            }
                            _ => {}
                        }
                        glossary_prop_row(
                            ui,
                            "规格描述",
                            &att.kind.spec_description(),
                            ak,
                            &mut hovered_hint,
                        );
                    }
                });

            let imported_remark = tab
                .doc
                .find_main(sel_id)
                .map(|mc| mc.mfg.remark.as_str())
                .or_else(|| tab.doc.find_attachment(sel_id).map(|att| att.mfg.remark.as_str()))
                .unwrap_or("");
            if let Some(rest) = imported_remark.strip_prefix("[GHPV:") {
                let (part_type_str, body) = match rest.split_once(']') {
                    Some((pt, b)) => (pt.trim(), b.trim()),
                    None => (rest.trim(), ""),
                };
                ui.add_space(8.0);
                egui::CollapsingHeader::new(
                    RichText::new(format!("导入工程原始全量属性 (partType={part_type_str})"))
                        .size(11.5)
                        .strong()
                        .color(theme::ACCENT_DARK),
                )
                .id_salt(("ghpv_raw_meta_hdr", sel_id))
                .default_open(true)
                .show(ui, |ui| {
                    Grid::new(("ghpv_raw_meta_grid", sel_id))
                        .num_columns(2)
                        .striped(true)
                        .spacing([10.0, 3.0])
                        .min_col_width(88.0)
                        .max_col_width(172.0)
                        .show(ui, |ui| {
                            glossary_prop_row(
                                ui,
                                "原始类型码",
                                part_type_str,
                                ak,
                                &mut hovered_hint,
                            );
                            for entry in
                                body.split(" | ").map(str::trim).filter(|s| !s.is_empty())
                            {
                                if let Some((k, v)) = entry.split_once(':') {
                                    glossary_prop_row(
                                        ui,
                                        k.trim(),
                                        v.trim(),
                                        ak,
                                        &mut hovered_hint,
                                    );
                                } else {
                                    glossary_prop_row(
                                        ui,
                                        "原始记录",
                                        entry,
                                        ak,
                                        &mut hovered_hint,
                                    );
                                }
                            }
                        });
                });
            }
        } else if let Some(ap_idx) = app.selected_assembly_idx
            && let Some(ap) = tab.doc.assemblies.get(ap_idx)
        {
            // 装配点快速属性面板（借鉴 aistudio-x 装配点选中直改体验）
            ap_draft_touched = true;
            let ak = active_hint_key.as_deref();
            let (mut ap_name, mut ap_origin, mut ap_orient) = match &app.inspector_assembly_draft {
                Some((tidx, aidx, n, o, ori)) if *tidx == active_tab_idx && *aidx == ap_idx => {
                    (n.clone(), *o, *ori)
                }
                _ => (ap.name.clone(), ap.origin_mm, ap.orientation),
            };
            let mut ap_editing = false;
            let mut ap_commit = false;
            let input_w = (ui.available_width() - 108.0).clamp(96.0, 174.0);
            let (main_cnt, att_cnt, total_len_mm, max_di_mm) = summarize_assembly_point(ap);

            Grid::new(("pv_ap_prop_grid", ap_idx))
                .num_columns(2)
                .striped(true)
                .spacing([10.0, 4.0])
                .min_col_width(88.0)
                .max_col_width(174.0)
                .show(ui, |ui| {
                    ui.label(
                        RichText::new("属性")
                            .size(11.2)
                            .strong()
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.label(
                        RichText::new("数值")
                            .size(11.2)
                            .strong()
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.end_row();

                    glossary_key_label(ui, "装配点名", ak, &mut hovered_hint);
                    let r_name =
                        ui.add(egui::TextEdit::singleline(&mut ap_name).desired_width(input_w));
                    track_field_hover(&r_name, "装配点名", &mut hovered_hint);
                    if r_name.has_focus() {
                        ap_editing = true;
                    }
                    if r_name.lost_focus() {
                        ap_commit = true;
                    }
                    ui.end_row();

                    glossary_key_label(ui, "方位型式", ak, &mut hovered_hint);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let r_h = ui.selectable_label(ap_orient == Orientation::Horizontal, "卧式");
                        track_field_hover(&r_h, "方位型式", &mut hovered_hint);
                        if r_h.clicked() && ap_orient != Orientation::Horizontal {
                            ap_orient = Orientation::Horizontal;
                            ap_commit = true;
                        }
                        let r_v = ui.selectable_label(ap_orient == Orientation::Vertical, "立式");
                        track_field_hover(&r_v, "方位型式", &mut hovered_hint);
                        if r_v.clicked() && ap_orient != Orientation::Vertical {
                            ap_orient = Orientation::Vertical;
                            ap_commit = true;
                        }
                    });
                    ui.end_row();

                    for (axis_idx, axis_lbl) in [
                        (0usize, "起始 X(mm)"),
                        (1usize, "起始 Y(mm)"),
                        (2usize, "起始 Z(mm)"),
                    ] {
                        glossary_key_label(ui, axis_lbl, ak, &mut hovered_hint);
                        let resp = ui.add(
                            egui::DragValue::new(&mut ap_origin[axis_idx])
                                .range(-500_000.0..=500_000.0)
                                .speed(25.0)
                                .max_decimals(1),
                        );
                        track_field_hover(&resp, axis_lbl, &mut hovered_hint);
                        if resp.dragged() || resp.has_focus() {
                            ap_editing = true;
                        }
                        if resp.drag_stopped()
                            || resp.lost_focus()
                            || (resp.changed() && !resp.dragged() && !resp.has_focus())
                        {
                            ap_commit = true;
                        }
                        ui.end_row();
                    }

                    glossary_prop_row(
                        ui,
                        "所含主构件",
                        &format!("{main_cnt} 项"),
                        ak,
                        &mut hovered_hint,
                    );
                    glossary_prop_row(
                        ui,
                        "所含附属件",
                        &format!("{att_cnt} 项"),
                        ak,
                        &mut hovered_hint,
                    );
                    glossary_prop_row(
                        ui,
                        "装配点轴向总长",
                        &format!("{total_len_mm:.0} mm"),
                        ak,
                        &mut hovered_hint,
                    );
                    glossary_prop_row(
                        ui,
                        "最大包络内径",
                        &format!("Φ{max_di_mm:.0} mm"),
                        ak,
                        &mut hovered_hint,
                    );
                });

            let normalized_name = if ap_name.trim().is_empty() {
                ap.name.clone()
            } else {
                ap_name.trim().to_string()
            };
            let ap_differs = ap.name != normalized_name
                || ap.orientation != ap_orient
                || (ap.origin_mm[0] - ap_origin[0]).abs() > 1e-4
                || (ap.origin_mm[1] - ap_origin[1]).abs() > 1e-4
                || (ap.origin_mm[2] - ap_origin[2]).abs() > 1e-4;
            if ap_commit && ap_differs {
                ap_update_cmd = Some(EngineCommand::UpdateAssemblyPoint {
                    assembly_index: ap_idx,
                    name: normalized_name,
                    origin_mm: ap_origin,
                    orientation: ap_orient,
                });
            } else if ap_editing {
                ap_draft_next = Some((active_tab_idx, ap_idx, ap_name, ap_origin, ap_orient));
            }
        } else {
            ui.add_space(6.0);
            ui.label(
                RichText::new("点击左侧元件树（装配点 / 构件 / 子零件）或 3D 模型拾取单体即可查看属性。")
                    .size(11.0)
                    .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            if ui.small_button("切换到整机参数 →").clicked() {
                app.prop_subtab = 1;
            }
        }
    }

    if clear_sub_part {
        app.selected_sub_part = None;
        app.active_field_hint = None;
    }
    if let Some(cmd) = ap_update_cmd {
        if app.can_mutate_geometry("修改装配点属性") {
            app.engine.dispatch(cmd);
        }
        app.inspector_assembly_draft = None;
    } else if ap_draft_touched {
        app.inspector_assembly_draft = ap_draft_next;
    }

    app.inspector_tube_wt_draft = tube_wt_draft_next;
    if let Some((node_id, name, material, kind)) = quick_att_update
        && app.can_mutate_geometry("修改换热管壁厚")
    {
        app.engine.dispatch(EngineCommand::UpdateAttachment {
            node_id,
            name,
            material,
            kind,
        });
    }

    // 2. 「整机参数」子页签
    let mut meta_to_dispatch = None;
    let mut meta_draft_next = None;
    let mut meta_draft_touched = false;
    if subtab == 1
        && let Some(tab) = app.engine.current()
    {
        meta_draft_touched = true;
        let ak = active_hint_key.as_deref();
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("整机工程参数（可直接修改）")
                    .size(11.5)
                    .strong()
                    .color(theme::TEXT_PRIMARY),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("完整特性表...").clicked() {
                    open_tech_spec = true;
                }
            });
        });
        ui.add_space(4.0);

        let mut meta = match &app.inspector_meta_draft {
            Some((tidx, draft)) if *tidx == active_tab_idx => draft.clone(),
            _ => tab.doc.meta.clone(),
        };
        let mut meta_editing = false;
        let mut meta_commit = false;
        let s = tab.scene.summary.clone();
        let input_w = (ui.available_width() - 108.0).clamp(96.0, 174.0);
        Grid::new("ghpv_doc_meta_grid")
            .num_columns(2)
            .striped(true)
            .spacing([10.0, 4.0])
            .min_col_width(88.0)
            .max_col_width(174.0)
            .show(ui, |ui| {
                glossary_key_label(ui, "设备位号", ak, &mut hovered_hint);
                let r_tag = ui.add(
                    egui::TextEdit::singleline(&mut meta.equipment_tag).desired_width(input_w),
                );
                track_field_hover(&r_tag, "设备位号", &mut hovered_hint);
                if r_tag.has_focus() {
                    meta_editing = true;
                }
                if r_tag.lost_focus() {
                    meta_commit = true;
                }
                ui.end_row();

                glossary_key_label(ui, "设备名称", ak, &mut hovered_hint);
                let r_name = ui.add(
                    egui::TextEdit::singleline(&mut meta.equipment_name).desired_width(input_w),
                );
                track_field_hover(&r_name, "设备名称", &mut hovered_hint);
                if r_name.has_focus() {
                    meta_editing = true;
                }
                if r_name.lost_focus() {
                    meta_commit = true;
                }
                ui.end_row();

                glossary_key_label(ui, "建设单位", ak, &mut hovered_hint);
                let r_cli =
                    ui.add(egui::TextEdit::singleline(&mut meta.client).desired_width(input_w));
                track_field_hover(&r_cli, "建设单位", &mut hovered_hint);
                if r_cli.has_focus() {
                    meta_editing = true;
                }
                if r_cli.lost_focus() {
                    meta_commit = true;
                }
                ui.end_row();

                glossary_prop_row(ui, "设计规范", &meta.design_code, ak, &mut hovered_hint);

                glossary_key_label(ui, "壳/管压力(MPa)", ak, &mut hovered_hint);
                ui.horizontal(|ui| {
                    let r1 = ui.add(
                        egui::DragValue::new(&mut meta.design_pressure_a_mpa)
                            .range(-0.1..=40.0)
                            .speed(0.05),
                    );
                    track_field_hover(&r1, "壳/管压力(MPa)", &mut hovered_hint);
                    if r1.dragged() || r1.has_focus() {
                        meta_editing = true;
                    }
                    if r1.drag_stopped()
                        || r1.lost_focus()
                        || (r1.changed() && !r1.dragged() && !r1.has_focus())
                    {
                        meta_commit = true;
                    }
                    ui.label("/");
                    let r2 = ui.add(
                        egui::DragValue::new(&mut meta.design_pressure_b_mpa)
                            .range(-0.1..=40.0)
                            .speed(0.05),
                    );
                    track_field_hover(&r2, "壳/管压力(MPa)", &mut hovered_hint);
                    if r2.dragged() || r2.has_focus() {
                        meta_editing = true;
                    }
                    if r2.drag_stopped()
                        || r2.lost_focus()
                        || (r2.changed() && !r2.dragged() && !r2.has_focus())
                    {
                        meta_commit = true;
                    }
                });
                ui.end_row();

                glossary_key_label(ui, "壳/管温度(℃)", ak, &mut hovered_hint);
                ui.horizontal(|ui| {
                    let r1 = ui.add(
                        egui::DragValue::new(&mut meta.design_temp_a_c)
                            .range(-196.0..=650.0)
                            .speed(2.0),
                    );
                    track_field_hover(&r1, "壳/管温度(℃)", &mut hovered_hint);
                    if r1.dragged() || r1.has_focus() {
                        meta_editing = true;
                    }
                    if r1.drag_stopped()
                        || r1.lost_focus()
                        || (r1.changed() && !r1.dragged() && !r1.has_focus())
                    {
                        meta_commit = true;
                    }
                    ui.label("/");
                    let r2 = ui.add(
                        egui::DragValue::new(&mut meta.design_temp_b_c)
                            .range(-196.0..=650.0)
                            .speed(2.0),
                    );
                    track_field_hover(&r2, "壳/管温度(℃)", &mut hovered_hint);
                    if r2.dragged() || r2.has_focus() {
                        meta_editing = true;
                    }
                    if r2.drag_stopped()
                        || r2.lost_focus()
                        || (r2.changed() && !r2.dragged() && !r2.has_focus())
                    {
                        meta_commit = true;
                    }
                });
                ui.end_row();

                glossary_key_label(ui, "腐蚀裕量(mm)", ak, &mut hovered_hint);
                ui.horizontal(|ui| {
                    let r1 = ui.add(
                        egui::DragValue::new(&mut meta.corr_allow_a_mm)
                            .range(0.0..=12.0)
                            .speed(0.5),
                    );
                    track_field_hover(&r1, "腐蚀裕量(mm)", &mut hovered_hint);
                    if r1.dragged() || r1.has_focus() {
                        meta_editing = true;
                    }
                    if r1.drag_stopped()
                        || r1.lost_focus()
                        || (r1.changed() && !r1.dragged() && !r1.has_focus())
                    {
                        meta_commit = true;
                    }
                    ui.label("/");
                    let r2 = ui.add(
                        egui::DragValue::new(&mut meta.corr_allow_b_mm)
                            .range(0.0..=12.0)
                            .speed(0.5),
                    );
                    track_field_hover(&r2, "腐蚀裕量(mm)", &mut hovered_hint);
                    if r2.dragged() || r2.has_focus() {
                        meta_editing = true;
                    }
                    if r2.drag_stopped()
                        || r2.lost_focus()
                        || (r2.changed() && !r2.dragged() && !r2.has_focus())
                    {
                        meta_commit = true;
                    }
                });
                ui.end_row();

                glossary_key_label(ui, "工作介质", ak, &mut hovered_hint);
                let r_med =
                    ui.add(egui::TextEdit::singleline(&mut meta.medium).desired_width(input_w));
                track_field_hover(&r_med, "工作介质", &mut hovered_hint);
                if r_med.has_focus() {
                    meta_editing = true;
                }
                if r_med.lost_focus() {
                    meta_commit = true;
                }
                ui.end_row();

                glossary_prop_row(
                    ui,
                    "金属总净重",
                    &format!("{:.1} kg", s.dry_weight_kg),
                    ak,
                    &mut hovered_hint,
                );
                glossary_prop_row(
                    ui,
                    "操作总重",
                    &format!("{:.1} kg", s.operating_weight_kg),
                    ak,
                    &mut hovered_hint,
                );
                glossary_prop_row(
                    ui,
                    "充水试压重",
                    &format!("{:.1} kg", s.hydro_test_weight_kg),
                    ak,
                    &mut hovered_hint,
                );
                glossary_prop_row(
                    ui,
                    "总内容积",
                    &format!("{:.3} m³", s.total_internal_vol_m3),
                    ak,
                    &mut hovered_hint,
                );
                glossary_prop_row(
                    ui,
                    "整机重心 XYZ",
                    &format!(
                        "({:.0}, {:.0}, {:.0}) mm",
                        s.cg_world_mm[0], s.cg_world_mm[1], s.cg_world_mm[2]
                    ),
                    ak,
                    &mut hovered_hint,
                );
            });

        let meta_actually_differs = {
            let cur = &tab.doc.meta;
            cur.equipment_tag != meta.equipment_tag
                || cur.equipment_name != meta.equipment_name
                || cur.client != meta.client
                || cur.medium != meta.medium
                || (cur.design_pressure_a_mpa - meta.design_pressure_a_mpa).abs() > 1e-6
                || (cur.design_pressure_b_mpa - meta.design_pressure_b_mpa).abs() > 1e-6
                || (cur.design_temp_a_c - meta.design_temp_a_c).abs() > 1e-6
                || (cur.design_temp_b_c - meta.design_temp_b_c).abs() > 1e-6
                || (cur.corr_allow_a_mm - meta.corr_allow_a_mm).abs() > 1e-6
                || (cur.corr_allow_b_mm - meta.corr_allow_b_mm).abs() > 1e-6
        };
        if meta_commit && meta_actually_differs {
            meta_to_dispatch = Some(meta);
        } else if meta_editing {
            meta_draft_next = Some((active_tab_idx, meta));
        }
    }
    if let Some(meta) = meta_to_dispatch {
        if app.can_mutate_geometry("修改整机工程参数") {
            app.engine.dispatch(EngineCommand::UpdateProjectMeta { meta });
        }
        app.inspector_meta_draft = None;
    } else if meta_draft_touched {
        app.inspector_meta_draft = meta_draft_next;
    }

    // 3. 「DRC 门禁」子页签
    let mut focus_drc_node: Option<NodeId> = None;
    let mut fix_drc_cmd: Option<EngineCommand> = None;
    if subtab == 2
        && let Some(tab) = app.engine.current()
    {
        let issues = tab.validate_engineering_gates();
        let err_cnt = issues
            .iter()
            .filter(|i| i.severity == IssueSeverity::Error)
            .count();
        let warn_cnt = issues
            .iter()
            .filter(|i| i.severity == IssueSeverity::Warning)
            .count();
        if issues.is_empty() {
            Frame::new()
                .fill(Color32::from_rgb(238, 250, 242))
                .stroke(Stroke::new(0.8, theme::WORKSHOP_GREEN))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::symmetric(8, 5))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new("✓ 实时 DRC 制造门禁：0 错误 / 0 告警")
                            .size(11.5)
                            .strong()
                            .color(Color32::from_rgb(16, 122, 54)),
                    );
                });
        } else {
            let hdr_col = if err_cnt > 0 {
                Color32::from_rgb(198, 42, 42)
            } else {
                Color32::from_rgb(186, 102, 16)
            };
            egui::CollapsingHeader::new(
                RichText::new(format!(
                    "⚠ 实时 DRC 制造门禁：{err_cnt} 错误 / {warn_cnt} 告警"
                ))
                .size(11.5)
                .strong()
                .color(hdr_col),
            )
            .id_salt("inspector_drc_gates_hdr")
            .default_open(true)
            .show(ui, |ui| {
                for issue in &issues {
                    let (bg, border, col) = match issue.severity {
                        IssueSeverity::Error => (
                            Color32::from_rgb(255, 242, 242),
                            Color32::from_rgb(220, 120, 120),
                            Color32::from_rgb(192, 36, 36),
                        ),
                        IssueSeverity::Warning => (
                            Color32::from_rgb(255, 249, 236),
                            Color32::from_rgb(226, 174, 86),
                            Color32::from_rgb(168, 92, 12),
                        ),
                        IssueSeverity::Info => (
                            theme::SURFACE_TOP,
                            theme::BORDER_LIGHT,
                            theme::TEXT_SECONDARY,
                        ),
                    };
                    let matched_id = find_issue_node_id(&tab.doc, &issue.component_tag);
                    let drc3_fix = if issue.title.contains("[DRC-3]")
                        && let Some(nid) = matched_id
                        && let Some(att) = tab.doc.find_attachment(nid)
                        && let AttachmentKind::Nozzle {
                            dn_mm,
                            projection_mm,
                            wall_thickness_mm,
                            axial_offset_mm,
                            angle_deg,
                            has_repad,
                            pn_mpa,
                            is_manhole,
                            flange_spec,
                        } = &att.kind
                    {
                        let rec = parse_recommended_projection_mm(&issue.message).unwrap_or_else(
                            || {
                                let parent_r_out =
                                    find_parent_outer_radius(&tab.doc, nid).unwrap_or(500.0);
                                parent_r_out
                                    + pv_engine::recommend_nozzle_projection_mm(
                                        *dn_mm, *pn_mpa, 0.0,
                                    )
                            },
                        );
                        Some((
                            nid,
                            att.name.clone(),
                            att.material.clone(),
                            AttachmentKind::Nozzle {
                                dn_mm: *dn_mm,
                                projection_mm: rec.max(*projection_mm),
                                wall_thickness_mm: *wall_thickness_mm,
                                axial_offset_mm: *axial_offset_mm,
                                angle_deg: *angle_deg,
                                has_repad: *has_repad,
                                pn_mpa: *pn_mpa,
                                is_manhole: *is_manhole,
                                flange_spec: flange_spec.clone(),
                            },
                        ))
                    } else {
                        None
                    };
                    let drc_coil_fix = if issue.title.contains("[DRC-COIL]")
                        && let Some(nid) = matched_id
                        && let Some(suggested_axial) = parse_suggested_coil_axial_mm(&issue.message)
                        && let Some(att) = tab.doc.find_attachment(nid)
                        && let AttachmentKind::Nozzle {
                            dn_mm,
                            projection_mm,
                            wall_thickness_mm,
                            angle_deg,
                            has_repad,
                            pn_mpa,
                            is_manhole,
                            flange_spec,
                            ..
                        } = &att.kind
                    {
                        Some((
                            nid,
                            att.name.clone(),
                            att.material.clone(),
                            AttachmentKind::Nozzle {
                                dn_mm: *dn_mm,
                                projection_mm: *projection_mm,
                                wall_thickness_mm: *wall_thickness_mm,
                                axial_offset_mm: suggested_axial,
                                angle_deg: *angle_deg,
                                has_repad: *has_repad,
                                pn_mpa: *pn_mpa,
                                is_manhole: *is_manhole,
                                flange_spec: flange_spec.clone(),
                            },
                        ))
                    } else {
                        None
                    };

                    Frame::new()
                        .fill(bg)
                        .stroke(Stroke::new(0.8, border))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(6))
                        .show(ui, |ui| {
                            ui.set_min_width(ui.available_width());
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "[{}] {}",
                                        issue.component_tag, issue.title
                                    ))
                                    .size(11.0)
                                    .strong()
                                    .color(col),
                                );
                            });
                            ui.label(
                                RichText::new(&issue.message)
                                    .size(10.5)
                                    .color(theme::TEXT_SECONDARY),
                            );
                            if matched_id.is_some()
                                || drc3_fix.is_some()
                                || drc_coil_fix.is_some()
                            {
                                ui.horizontal(|ui| {
                                    if let Some(nid) = matched_id
                                        && ui
                                            .small_button("定位")
                                            .on_hover_text("在元件树和 3D 视口中选中该构件")
                                            .clicked()
                                    {
                                        focus_drc_node = Some(nid);
                                    }
                                    if let Some(nid) = matched_id
                                        && ui
                                            .small_button("编辑")
                                            .on_hover_text("选中该构件并直接打开其参数弹窗修改")
                                            .clicked()
                                    {
                                        focus_drc_node = Some(nid);
                                        open_edit = true;
                                    }
                                    if let Some((nid, name, material, kind)) = drc3_fix
                                        && ui
                                            .small_button("一键修复外伸")
                                            .on_hover_text("按建议值更新管口外伸高度")
                                            .clicked()
                                    {
                                        focus_drc_node = Some(nid);
                                        fix_drc_cmd = Some(EngineCommand::UpdateAttachment {
                                            node_id: nid,
                                            name,
                                            material,
                                            kind,
                                        });
                                    }
                                    if let Some((nid, name, material, kind)) = drc_coil_fix
                                        && ui
                                            .small_button("一键避让盘管")
                                            .on_hover_text("将管口轴向偏移移至相邻盘管正中避让位")
                                            .clicked()
                                    {
                                        focus_drc_node = Some(nid);
                                        fix_drc_cmd = Some(EngineCommand::UpdateAttachment {
                                            node_id: nid,
                                            name,
                                            material,
                                            kind,
                                        });
                                    }
                                });
                            }
                        });
                    ui.add_space(3.0);
                }
            });
        }
    }

    if let Some(hint) = hovered_hint {
        app.active_field_hint = Some(hint);
    }

    if let Some(nid) = focus_drc_node {
        if let Some(tab) = app.engine.current_mut() {
            tab.selected_node = Some(nid);
        }
        app.selected_sub_part = None;
        app.selected_assembly_idx = None;
        app.engine.fit_selected_node();
    }
    if let Some(cmd) = fix_drc_cmd {
        app.engine.dispatch(cmd);
    }

    if open_edit {
        app.open_edit_dialog_for_selected();
    } else if open_tech_spec {
        app.open_tech_spec_dialog();
    }
}

fn find_issue_node_id(doc: &PvDocument, component_tag: &str) -> Option<NodeId> {
    let raw = component_tag.strip_prefix("管口 ").unwrap_or(component_tag).trim();
    let first = raw
        .split(" / ")
        .next()
        .and_then(|s| s.split(" ↔ ").next())
        .map(str::trim)
        .unwrap_or(raw);
    if first.is_empty() {
        return None;
    }
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if mc.name == first {
                return Some(mc.id);
            }
            for att in &mc.attachments {
                if att.name == first {
                    return Some(att.id);
                }
            }
        }
    }
    None
}

fn find_parent_outer_radius(doc: &PvDocument, att_id: NodeId) -> Option<f64> {
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if mc.attachments.iter().any(|a| a.id == att_id) {
                let thk = match mc.kind {
                    MainComponentKind::Cylinder { thickness_mm, .. }
                    | MainComponentKind::EllipticalHead { thickness_mm, .. }
                    | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                    | MainComponentKind::Skirt { thickness_mm, .. }
                    | MainComponentKind::Cone { thickness_mm, .. } => thickness_mm,
                    _ => 0.0,
                };
                return Some(mc.kind.end_diameter_mm() * 0.5 + thk);
            }
        }
    }
    None
}

fn parse_recommended_projection_mm(msg: &str) -> Option<f64> {
    let idx = msg.find('≥')?;
    let rest = &msg[idx + '≥'.len_utf8()..];
    let num_str: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    num_str.parse::<f64>().ok().filter(|v| *v > 0.0)
}

fn parse_suggested_coil_axial_mm(msg: &str) -> Option<f64> {
    let key = "调整至 L=";
    let idx = msg.find(key)?;
    let rest = &msg[idx + key.len()..];
    let num_str: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    num_str.parse::<f64>().ok().filter(|v| *v >= 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drc_parsers_extract_coil_axial_and_projection_values() {
        let coil_msg =
            "管口 N1 (θ=180°) 与外半管盘管干涉，建议将轴向偏移调整至 L=1125.5mm 避开盘管";
        assert_eq!(parse_suggested_coil_axial_mm(coil_msg), Some(1125.5));
        assert_eq!(parse_suggested_coil_axial_mm("调整至 L=0mm"), Some(0.0));
        assert_eq!(parse_suggested_coil_axial_mm("无建议位"), None);

        let drc3_msg = "接管外伸不足，按 SEC-15 建议外伸 ≥285mm";
        assert_eq!(parse_recommended_projection_mm(drc3_msg), Some(285.0));
        assert_eq!(parse_recommended_projection_mm("外伸不足"), None);
    }

    #[test]
    fn find_issue_node_id_resolves_single_slash_and_coil_tags() -> Result<(), &'static str> {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let (nozzle_id, nozzle_name) = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .flat_map(|mc| mc.attachments.iter())
            .find(|a| matches!(a.kind, AttachmentKind::Nozzle { .. }))
            .map(|a| (a.id, a.name.clone()))
            .ok_or("preset should contain at least one nozzle")?;

        assert_eq!(
            find_issue_node_id(&doc, &format!("管口 {nozzle_name}")),
            Some(nozzle_id)
        );
        assert_eq!(
            find_issue_node_id(&doc, &format!("管口 {nozzle_name} / 鞍座1")),
            Some(nozzle_id)
        );
        assert_eq!(
            find_issue_node_id(&doc, &format!("管口 {nozzle_name} ↔ 半管盘管1")),
            Some(nozzle_id)
        );
        assert_eq!(find_issue_node_id(&doc, "不存在的构件"), None);
        Ok(())
    }

    #[test]
    fn summarize_assembly_point_computes_counts_length_and_max_diameter() -> Result<(), &'static str> {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let ap = doc
            .assemblies
            .first()
            .ok_or("preset should have at least one assembly point")?;
        let (main_cnt, att_cnt, total_len, max_di) = summarize_assembly_point(ap);
        assert!(main_cnt > 0, "主构件数应大于 0");
        assert!(att_cnt > 0, "附属件数应大于 0");
        assert!(total_len > 1000.0, "轴向总长应大于 1000 mm");
        assert!(max_di >= 600.0, "最大包络内径应不小于 600 mm");
        Ok(())
    }
}
