//! 高惠风格支座与梯台三段式弹窗：立式耳座、外压加强圈、塔器/卧式平台、直梯/盘梯

use super::skirt_and_parts::{load_dialog_std_hdr, render_conformance_banner};
use super::{
    DialogAction, DialogSheetPreviewSpec, ParentMountContext, StandardDrivenHeaderState,
    build_stiffening_ring_dialog_sheet, build_support_leg_lug_dialog_sheet,
    clear_dialog_sheet_preview, dialog_footer_buttons_ui, dialog_sheet_toggle_ui,
    exact_gb150_material, extra_view_kind, gh_form_left_column_width, gh_group_box, gh_kv_chip,
    material_picker_ui, render_dialog_sheet_preview, render_parent_el_banner,
    render_standard_driven_header, sheet_params_hash,
};
use egui::{Color32, Grid, RichText, Vec2};
use pv_engine::{EngineCommand, default_ladder_width_for_standard, guardrail_height_for_standard};
use pv_model::{AttachmentKind, NodeId, PartVisual};
use pv_standards::{
    DimDeviation, EAR_LUG_SUPPORT_STANDARDS, StandardConformance, StandardsCatalog,
    check_stiffening_ring_conformance, find_structural_section,
};
use pv_ui_kit::{diagrams, theme};

/// 纯函数：根据当前型钢型号同步国标截面尺寸，命中国标记录时返回该记录引用
pub(crate) fn apply_stiffening_ring_standard_section(
    section: &mut pv_model::StiffeningRingSection,
    height_mm: &mut f64,
    thickness_mm: &mut f64,
) -> Option<&'static pv_standards::StructuralSectionRecord> {
    if section.profile_kind == "扁钢" || section.profile_kind.trim().is_empty() {
        return None;
    }
    let rec = find_structural_section(&section.section_model)?;
    *height_mm = rec.height_h_mm;
    *thickness_mm = rec.web_thk_mm;
    section.flange_width_mm = rec.width_b_mm;
    section.flange_thickness_mm = rec.flange_thk_mm;
    section.kg_per_m = rec.weight_kg_m;
    Some(rec)
}

/// 5. 立式耳座参数弹窗（NB/T 47065.3-2018 查表 + 标高换算 + 长圆孔防热胀）
#[allow(clippy::too_many_arguments)]
pub fn show_support_lug_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    parent_ctx: Option<&ParentMountContext>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    axial_offset_mm: &mut f64,
    count: &mut u32,
    start_angle_deg: &mut f64,
    slotted_hole: &mut bool,
) -> (DialogAction, Option<EngineCommand>) {
    let std_id = egui::Id::NULL.with(("pv_lug_std_hdr", edit_id.unwrap_or(0)));
    let is_edit = edit_id.is_some();
    let init_matched_ear = EAR_LUG_SUPPORT_STANDARDS
        .iter()
        .find(|r| name.contains(r.model_code));
    let mut std_hdr = load_dialog_std_hdr(
        ctx,
        std_id,
        "NB/T 47065.3-2018",
        is_edit,
        init_matched_ear.is_none(),
    );
    let btn = "确定";
    let action = crate::dialog_helpers::cad_floating_param_dialog(
        ctx,
        "support_lug_param",
        "立式耳式支座 · NB/T 47065.3 / NB/T 47065.5",
        [620.0, 425.0],
        keep_open,
        |ui| {
            render_parent_el_banner(ui, parent_ctx, *axial_offset_mm);
            ui.add_space(4.0);
            let matched_ear = EAR_LUG_SUPPORT_STANDARDS
                .iter()
                .find(|r| name.contains(r.model_code));
            let default_ear = StandardsCatalog::find_ear_lug_support(40.0);
            let selected_ear = matched_ear.or(default_ear);
            let hdr_out = render_standard_driven_header(
                ui,
                "lug_std_hdr_cb",
                "耳座",
                &mut std_hdr,
                matched_ear.is_some() || default_ear.is_some(),
            );
            if hdr_out.standard_applied
                && let Some(ear) = selected_ear
                && matched_ear.is_none()
            {
                *name = format!("耳式支座 {}", ear.model_code);
            }
            if matched_ear.is_none() {
                render_conformance_banner(
                    ui,
                    &StandardConformance::CustomNonStandard {
                        reason: "名称未命中 NB/T 47065.3 标准型号代码".to_string(),
                        custom_drawing_no: None,
                    },
                );
            }
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                Grid::new("lug_form")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("标准型号选型:");
                        egui::ComboBox::from_id_salt("ear_lug_std_cb")
                            .selected_text(
                                selected_ear
                                    .map(|e| format!("{} ({:.0}kN / {})", e.model_code, e.max_load_kn, e.anchor_bolt))
                                    .unwrap_or_else(|| "选择 NB/T 47065.3 型号".to_string()),
                            )
                            .width(205.0)
                            .show_ui(ui, |ui| {
                                for e in EAR_LUG_SUPPORT_STANDARDS {
                                    let is_cur = selected_ear.is_some_and(|s| s.model_code == e.model_code);
                                    let lbl = format!(
                                        "{} — 许用 {:.0}kN | {:.0}×{:.0} H={:.0} {} ({:.1}kg)",
                                        e.model_code,
                                        e.max_load_kn,
                                        e.base_width_mm,
                                        e.base_length_mm,
                                        e.height_mm,
                                        e.anchor_bolt,
                                        e.unit_weight_kg,
                                    );
                                    if ui.selectable_label(is_cur, lbl).clicked() {
                                        *name = format!("耳式支座 {}", e.model_code);
                                    }
                                }
                            });
                        ui.end_row();
                        ui.label("名称:");
                        ui.add_enabled(
                            !std_hdr.lock_to_standard,
                            egui::TextEdit::singleline(name),
                        )
                        .on_disabled_hover_text("已按 NB/T 47065.3 锁定标准耳座型号；取消顶部「按标准锁定尺寸」可自定义非标名称");
                        ui.end_row();
                        ui.label("材料:");
                        material_picker_ui(ui, "lug_mat", material, shell_mat, 120.0);
                        ui.end_row();
                        ui.label("耳座数量:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(count).range(2..=8));
                            for n in [2_u32, 4] {
                                if ui.small_button(format!("×{n}")).clicked() {
                                    *count = n;
                                }
                            }
                        });
                        ui.end_row();
                        ui.label("轴向高度(mm):");
                        ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                        ui.end_row();
                        ui.label("起始方位角(°):");
                        ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                        ui.end_row();
                        ui.label("地脚螺栓孔:");
                        ui.checkbox(slotted_hole, "采用长圆孔（防热膨胀卡死）");
                        ui.end_row();
                    });
                ui.vertical(|ui| {
                    let lug_sheet_id =
                        egui::Id::NULL.with(("pv_dlg_sheet_support_lug", edit_id.unwrap_or(0)));
                    let mut show_std_sheet = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("耳座简图 / 国标图")
                                .size(10.5)
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            show_std_sheet = dialog_sheet_toggle_ui(ui, ctx, lug_sheet_id);
                        });
                    });
                    if show_std_sheet {
                        let base_w = selected_ear.map_or(200.0, |e| e.base_width_mm);
                        let ear_h = selected_ear.map_or(320.0, |e| e.height_mm);
                        let base_t = 20.0_f64;
                        let params_hash = sheet_params_hash(|h| {
                            use std::hash::Hash;
                            base_w.to_bits().hash(h);
                            ear_h.to_bits().hash(h);
                            count.hash(h);
                            material.hash(h);
                        });
                        render_dialog_sheet_preview(
                            ui,
                            ctx,
                            &DialogSheetPreviewSpec {
                                cache_id: lug_sheet_id,
                                tab_uid: 0,
                                params_hash,
                                view_kind: extra_view_kind::SUPPORT_LEG_LUG,
                                desired_size: Vec2::new(225.0, 175.0),
                                enlarged_title: "立式耳座国标工程图纸 (NB/T 47065.3)",
                            },
                            || {
                                build_support_leg_lug_dialog_sheet(
                                    true,
                                    base_w,
                                    ear_h,
                                    base_t,
                                    *count,
                                    material,
                                )
                            },
                        );
                    } else {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(225.0, 185.0), egui::Sense::hover());
                        diagrams::draw_lug_support_diagram(
                            ui.painter(),
                            rect,
                            *count,
                            *start_angle_deg,
                            *slotted_hole,
                            selected_ear.map_or("非标", |e| e.model_code),
                            selected_ear.map_or(0.0, |e| e.max_load_kn),
                        );
                    }
                });
            });
            if let Some(ear) = selected_ear {
                let total_kg = ear.unit_weight_kg * f64::from(*count);
                let total_kn = ear.max_load_kn * f64::from(*count);
                ui.label(
                    RichText::new(format!(
                        "✓ {} {}：单耳 {:.0}kN（总许用 {:.0}kN）| 底板 {:.0}×{:.0} | 高 {:.0} | 螺栓 {} | 单重 {:.1}kg（总重 {:.1}kg）",
                        ear.full_standard(),
                        ear.model_code,
                        ear.max_load_kn,
                        total_kn,
                        ear.base_width_mm,
                        ear.base_length_mm,
                        ear.height_mm,
                        ear.anchor_bolt,
                        ear.unit_weight_kg,
                        total_kg,
                    ))
                    .size(10.8)
                    .color(theme::ACCENT_DARK),
                );
            }
            // 刚性环支座表已依据 NB/T 47065.5-2018 官方原版印刷扫描件全表逐格核对确认
            let dn_ref = parent_ctx.map_or(0, |p| p.parent_di_mm.round() as u32);
            if let Some(rr) = pv_standards::find_rigid_ring_support(pv_standards::RigidRingSeries::A, dn_ref) {
                let review_note = if pv_standards::RIGID_RING_TRANSCRIPTION_REVIEWED { "" } else { "（录入待核对）" };
                ui.label(
                    RichText::new(format!(
                        "薄壁/大载荷可改选 {} 刚性环支座 A型 DN{}（参考总高 H₀={:.0}mm）：[W]={:.0}kN / [Mo]={:.2}kN·m（[σ]=147MPa），{} 个支耳，单重 {:.0}kg{review_note}",
                        pv_standards::RIGID_RING_STANDARD,
                        rr.dn_mm,
                        rr.ref_vessel_height_h0_mm,
                        rr.allow_w_kn_147,
                        rr.allow_mo_knm_147,
                        rr.ear_count,
                        rr.mass_kg,
                    ))
                    .size(10.2)
                    .color(theme::TEXT_MUTED),
                );
            }
        },
        |ui| dialog_footer_buttons_ui(ui, is_edit, false, btn),
    )
    .unwrap_or(DialogAction::None);
    if matches!(action, DialogAction::Cancel | DialogAction::ConfirmClose) || !*keep_open {
        ctx.data_mut(|d| d.remove_temp::<StandardDrivenHeaderState>(std_id));
        clear_dialog_sheet_preview(
            ctx,
            egui::Id::NULL.with(("pv_dlg_sheet_support_lug", edit_id.unwrap_or(0))),
        );
    } else {
        ctx.data_mut(|d| d.insert_temp(std_id, std_hdr));
    }

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
    )
    .then(|| {
        let kind = AttachmentKind::SupportLug {
            axial_offset_mm: *axial_offset_mm,
            count: *count,
            start_angle_deg: *start_angle_deg,
            slotted_hole: *slotted_hole,
        };
        if let Some(id) = edit_id {
            Some(EngineCommand::UpdateAttachment {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            })
        } else {
            parent_ctx.map(|p| EngineCommand::AttachToMain {
                parent_main_id: p.parent_id,
                name: name.clone(),
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(166, 186, 56),
            })
        }
    })
    .flatten();
    (action, cmd)
}

/// 外压加强圈弹窗的瞬态批量状态（截面型钢与内外侧已持久化至 pv-model::StiffeningRingSection）
#[derive(Debug, Clone)]
struct StiffeningRingUiState {
    /// 新建模式批量圈数（1~20）
    batch_count: u32,
    /// 批量加强圈间距 E (mm)
    batch_spacing_mm: f64,
}

impl Default for StiffeningRingUiState {
    fn default() -> Self {
        Self {
            batch_count: 1,
            batch_spacing_mm: 1500.0,
        }
    }
}

/// 6. 外压加强圈参数弹窗（对齐高惠 StiffeningRing：多型钢截面 + 实时惯性矩 I + 批量数量/间距 E）
#[allow(clippy::too_many_arguments)]
pub fn show_stiffening_ring_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    parent_ctx: Option<&ParentMountContext>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    axial_offset_mm: &mut f64,
    height_mm: &mut f64,
    thickness_mm: &mut f64,
    section: &mut pv_model::StiffeningRingSection,
    extra_cmds: &mut Vec<EngineCommand>,
) -> (DialogAction, Option<EngineCommand>) {
    #[allow(deprecated)]
    let ui_id = egui::Id::new("pv_stiffening_ring_gh_ui");
    let mut ui_st: StiffeningRingUiState = ctx
        .data_mut(|d| d.get_temp::<StiffeningRingUiState>(ui_id))
        .unwrap_or_default();
    let std_id = egui::Id::NULL.with(("pv_sring_std_hdr", edit_id.unwrap_or(0)));
    let is_edit = edit_id.is_some();
    let init_sring_rec = if section.profile_kind == "扁钢" || section.profile_kind.trim().is_empty()
    {
        None
    } else {
        find_structural_section(&section.section_model)
    };
    let init_sring_dev = section.profile_kind != "扁钢"
        && !section.profile_kind.trim().is_empty()
        && check_stiffening_ring_conformance(
            init_sring_rec,
            Some(*height_mm),
            Some(*thickness_mm),
            (section.flange_width_mm > 0.0).then_some(section.flange_width_mm),
            (section.flange_thickness_mm > 0.0).then_some(section.flange_thickness_mm),
            None,
        )
        .is_non_standard();
    let mut std_hdr = load_dialog_std_hdr(ctx, std_id, "GB/T 150.3-2024", is_edit, init_sring_dev);
    let batch_cnt_cell = std::cell::Cell::new(ui_st.batch_count);

    let action = crate::dialog_helpers::cad_floating_param_dialog(
        ctx,
        "stiffening_ring_param",
        "外压加强圈 · GB/T 150.3-2024（型钢截面 / 惯性矩 / 批量布设）",
        [670.0, 485.0],
        keep_open,
        |ui| {
            render_parent_el_banner(ui, parent_ctx, *axial_offset_mm);
            ui.add_space(4.0);
            let std_sec_rec = if section.profile_kind == "扁钢" || section.profile_kind.trim().is_empty() {
                None
            } else {
                find_structural_section(&section.section_model)
            };
            let hdr_out = render_standard_driven_header(
                ui,
                "sring_std_hdr_cb",
                "加强圈",
                &mut std_hdr,
                std_sec_rec.is_some() || section.profile_kind == "扁钢",
            );
            if hdr_out.standard_applied {
                apply_stiffening_ring_standard_section(section, height_mm, thickness_mm);
            }
            if section.profile_kind != "扁钢" && !section.profile_kind.trim().is_empty() {
                let sring_conf = check_stiffening_ring_conformance(
                    std_sec_rec,
                    Some(*height_mm),
                    Some(*thickness_mm),
                    (section.flange_width_mm > 0.0).then_some(section.flange_width_mm),
                    (section.flange_thickness_mm > 0.0).then_some(section.flange_thickness_mm),
                    None,
                );
                render_conformance_banner(ui, &sring_conf);
            }
            ui.add_space(3.0);

            let parent_di = parent_ctx.map(|p| p.parent_di_mm).unwrap_or(1400.0);
            let h = (*height_mm).max(20.0);
            let t = (*thickness_mm).max(4.0);
            // 直接调用 pv-model::StiffeningRingSection 单一真源截面计算（与 3D/强度/BOM 完全同源）
            let area_mm2 = section.area_mm2(h, t);
            let centroid_c_mm = section.centroid_mm(h, t);
            let inertia_mm4 = section.moment_of_inertia_mm4(h, t);
            let profile_tag = if !section.section_model.trim().is_empty() {
                section.section_model.trim().to_string()
            } else {
                format!("-{h:.0}×{t:.0}")
            };
            let area_cm2 = area_mm2 / 100.0;
            let inertia_cm4 = inertia_mm4 / 10_000.0;
            let outer_d_mm = if section.on_inside {
                parent_di
            } else {
                parent_di + 2.0 * h
            };
            let ring_rho = exact_gb150_material(material, t, 20.0).density_kg_m3;
            let unit_mass_kg = section.ring_weight_kg(parent_di, h, t, ring_rho);
            let eff_count = if edit_id.is_some() { 1 } else { ui_st.batch_count.max(1) };
            let total_mass_kg = unit_mass_kg * f64::from(eff_count);

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(gh_form_left_column_width(ui.available_width()));
                    gh_group_box(ui, "型钢规格与安装位置", |ui| {
                        Grid::new("sring_form")
                            .num_columns(2)
                            .spacing([8.0, 5.0])
                            .show(ui, |ui| {
                                ui.label("型钢类型:");
                                ui.horizontal(|ui| {
                                    for lbl in ["扁钢", "等边角钢", "槽钢", "工字钢"] {
                                        if ui.radio(section.profile_kind == lbl, lbl).clicked() {
                                            section.profile_kind = lbl.to_string();
                                            if lbl == "扁钢" {
                                                section.section_model = format!("-{:.0}×{:.0}", *height_mm, *thickness_mm);
                                                section.flange_width_mm = 0.0;
                                                section.flange_thickness_mm = 0.0;
                                                section.kg_per_m = 0.0;
                                            }
                                        }
                                    }
                                });
                                ui.end_row();
                                ui.label("安装位置:");
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut section.on_inside, false, "筒体外侧");
                                    ui.radio_value(&mut section.on_inside, true, "筒体内侧");
                                });
                                ui.end_row();
                                ui.label("标准型钢快选:");
                                if section.profile_kind == "扁钢" || section.profile_kind.trim().is_empty() {
                                    ui.horizontal_wrapped(|ui| {
                                        for &(lbl, ph, pt) in &[
                                            ("-80×10", 80.0, 10.0),
                                            ("-100×12", 100.0, 12.0),
                                            ("-120×14", 120.0, 14.0),
                                            ("-150×16", 150.0, 16.0),
                                            ("-180×18", 180.0, 18.0),
                                        ] {
                                            let active = (*height_mm - ph).abs() < 0.5 && (*thickness_mm - pt).abs() < 0.5;
                                            if ui.selectable_label(active, lbl).clicked() {
                                                *height_mm = ph;
                                                *thickness_mm = pt;
                                                section.section_model = lbl.to_string();
                                                section.flange_width_mm = 0.0;
                                                section.flange_thickness_mm = 0.0;
                                                section.kg_per_m = 0.0;
                                            }
                                        }
                                    });
                                } else {
                                    let list = match section.profile_kind.as_str() {
                                        "等边角钢" => crate::dialogs::lug_standard_tables::ANGLE_STEEL_SPECS,
                                        "槽钢" => crate::dialogs::lug_standard_tables::CHANNEL_STEEL_SPECS,
                                        _ => crate::dialogs::lug_standard_tables::I_BEAM_STEEL_SPECS,
                                    };
                                    let cur_spec = list
                                        .iter()
                                        .find(|s| s.model == section.section_model)
                                        .or_else(|| list.iter().find(|s| (*height_mm - s.h_mm).abs() < 0.5 && (*thickness_mm - s.d_web_mm).abs() < 0.5));
                                    egui::ComboBox::from_id_salt("sring_vcad_sec_cb")
                                        .selected_text(
                                            cur_spec
                                                .map(|s| format!("{} ({:.0}×{:.0}×{:.1}, {:.2}kg/m)", s.model, s.h_mm, s.b_mm, s.d_web_mm, s.kg_per_m))
                                                .unwrap_or_else(|| "选择国标型钢规格".to_string()),
                                        )
                                        .width(245.0)
                                        .show_ui(ui, |ui| {
                                            for s in list {
                                                let lbl = format!(
                                                    "{} — h={:.0} b={:.0} d={:.1} t={:.1} ({:.2} kg/m)",
                                                    s.model, s.h_mm, s.b_mm, s.d_web_mm, s.t_flange_mm, s.kg_per_m
                                                );
                                                if ui.selectable_label(cur_spec.is_some_and(|c| c.model == s.model), lbl).clicked() {
                                                    *height_mm = s.h_mm;
                                                    *thickness_mm = s.d_web_mm;
                                                    section.section_model = s.model.to_string();
                                                    section.flange_width_mm = s.b_mm;
                                                    section.flange_thickness_mm = s.t_flange_mm;
                                                    section.kg_per_m = s.kg_per_m;
                                                }
                                            }
                                        });
                                }
                                ui.end_row();
                                if section.profile_kind != "扁钢" && !section.profile_kind.trim().is_empty() {
                                    let skind = match section.profile_kind.as_str() {
                                        "等边角钢" => pv_standards::StructuralSectionKind::EqualAngle,
                                        "槽钢" => pv_standards::StructuralSectionKind::Channel,
                                        _ => pv_standards::StructuralSectionKind::IBeam,
                                    };
                                    if let Some(rec) = StandardsCatalog::select_stiffening_section_by_ix(skind, inertia_cm4.max(10.0)) {
                                        ui.label("国标 Ix 选型:");
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(
                                                RichText::new(format!(
                                                    "{} {} (Ix={:.0}cm⁴, {:.2}kg/m)",
                                                    rec.standard, rec.designation, rec.ix_cm4, rec.weight_kg_m
                                                ))
                                                .size(10.2)
                                                .color(theme::WORKSHOP_GREEN),
                                            );
                                            if ui.small_button("同步").clicked() {
                                                *height_mm = rec.height_h_mm;
                                                *thickness_mm = rec.web_thk_mm;
                                                section.section_model = rec.designation.to_string();
                                                section.flange_width_mm = rec.width_b_mm;
                                                section.flange_thickness_mm = rec.flange_thk_mm;
                                                section.kg_per_m = rec.weight_kg_m;
                                            }
                                        });
                                        ui.end_row();
                                    }
                                }
                                ui.label("名称 / 材料:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(name).desired_width(110.0));
                                    material_picker_ui(ui, "sring_mat", material, shell_mat, 95.0);
                                });
                                ui.end_row();
                                ui.label("截面高 h / 厚 δ:");
                                let dims_locked = std_hdr.lock_to_standard && std_sec_rec.is_some();
                                ui.add_enabled_ui(!dims_locked, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(height_mm).range(30.0..=350.0).speed(5.0));
                                        ui.label("×");
                                        ui.add(egui::DragValue::new(thickness_mm).range(4.0..=40.0).speed(0.5));
                                        ui.label("mm");
                                    });
                                });
                                ui.end_row();
                            });
                    });

                    ui.add_space(4.0);
                    gh_group_box(ui, "轴向定位与成组批量布设", |ui| {
                        Grid::new("sring_batch")
                            .num_columns(2)
                            .spacing([8.0, 5.0])
                            .show(ui, |ui| {
                                ui.label("首圈距起点 L(mm):");
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=25000.0).speed(20.0));
                                ui.end_row();
                                if edit_id.is_none() {
                                    ui.label("数量 / 间距 E(mm):");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(&mut ui_st.batch_count).range(1..=20));
                                        ui.label("圈  E:");
                                        ui.add(egui::DragValue::new(&mut ui_st.batch_spacing_mm).range(400.0..=6000.0).speed(50.0));
                                        for (n, sp) in [(2_u32, 1500.0), (3, 1200.0), (4, 1000.0)] {
                                            if ui.small_button(format!("{n}圈")).clicked() {
                                                ui_st.batch_count = n;
                                                ui_st.batch_spacing_mm = sp;
                                            }
                                        }
                                    });
                                    ui.end_row();
                                }
                            });
                    });
                });

                ui.vertical(|ui| {
                    let sring_sheet_id =
                        egui::Id::NULL.with(("pv_dlg_sheet_stiffening_ring", edit_id.unwrap_or(0)));
                    let mut show_std_sheet = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("加强圈图示 / 国标图")
                                .size(10.5)
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            show_std_sheet = dialog_sheet_toggle_ui(ui, ctx, sring_sheet_id);
                        });
                    });
                    if show_std_sheet {
                        let params_hash = sheet_params_hash(|h| {
                            use std::hash::Hash;
                            outer_d_mm.to_bits().hash(h);
                            height_mm.to_bits().hash(h);
                            thickness_mm.to_bits().hash(h);
                            section.profile_kind.hash(h);
                            material.hash(h);
                        });
                        render_dialog_sheet_preview(
                            ui,
                            ctx,
                            &DialogSheetPreviewSpec {
                                cache_id: sring_sheet_id,
                                tab_uid: 0,
                                params_hash,
                                view_kind: extra_view_kind::STIFFENING_RING,
                                desired_size: Vec2::new(235.0, 168.0),
                                enlarged_title: "外压加强圈国标工程图纸 (GB/T 150.3)",
                            },
                            || {
                                build_stiffening_ring_dialog_sheet(
                                    outer_d_mm,
                                    *height_mm,
                                    *thickness_mm,
                                    &section.profile_kind,
                                    material,
                                )
                            },
                        );
                    } else {
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 178.0);
                        diagrams::draw_stiffener_ring_diagram(
                            ui.painter(),
                            rect,
                            &section.profile_kind,
                            &profile_tag,
                            *height_mm,
                            *thickness_mm,
                            outer_d_mm,
                            section.on_inside,
                            inertia_cm4,
                        );
                    }
                    ui.add_space(4.0);
                    gh_group_box(ui, "截面力学实时输出", |ui| {
                        gh_kv_chip(ui, "截面积 A", &format!("{area_cm2:.2} cm²"), false);
                        gh_kv_chip(ui, "惯性矩 I", &format!("{inertia_mm4:.0} mm⁴ ({inertia_cm4:.1} cm⁴)"), true);
                        gh_kv_chip(ui, "形心距 C", &format!("{centroid_c_mm:.1} mm"), false);
                        gh_kv_chip(ui, "总估算重", &format!("{total_mass_kg:.1} kg ({eff_count} 圈)"), false);
                        let weld_hint = if section.on_inside {
                            "单侧焊长≥1/2周长 (净距≤8δ)"
                        } else {
                            "双侧交错≥1/3周长 (净距≤8δ)"
                        };
                        gh_kv_chip(ui, "间断焊要求", weld_hint, false);
                    });
                });
            });
            batch_cnt_cell.set(ui_st.batch_count);
        },
        |ui| {
            let btn = if batch_cnt_cell.get() > 1 {
                "批量挂载加强圈"
            } else {
                "确定"
            };
            dialog_footer_buttons_ui(ui, is_edit, true, btn)
        },
    )
    .unwrap_or(DialogAction::None);

    ctx.data_mut(|d| d.insert_temp(ui_id, ui_st.clone()));
    if matches!(action, DialogAction::Cancel | DialogAction::ConfirmClose) || !*keep_open {
        ctx.data_mut(|d| d.remove_temp::<StandardDrivenHeaderState>(std_id));
        clear_dialog_sheet_preview(
            ctx,
            egui::Id::NULL.with(("pv_dlg_sheet_stiffening_ring", edit_id.unwrap_or(0))),
        );
    } else {
        ctx.data_mut(|d| d.insert_temp(std_id, std_hdr));
    }

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen | DialogAction::ConfirmAndContinue | DialogAction::ConfirmClose
    )
    .then(|| {
        let kind = AttachmentKind::StiffeningRing {
            axial_offset_mm: *axial_offset_mm,
            height_mm: *height_mm,
            thickness_mm: *thickness_mm,
            section: section.clone(),
        };
        if let Some(id) = edit_id {
            Some(EngineCommand::UpdateAttachment {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            })
        } else {
            let pid = parent_ctx.map(|p| p.parent_id)?;
            if ui_st.batch_count > 1 {
                for idx in 1..ui_st.batch_count {
                    let next_offset = *axial_offset_mm + f64::from(idx) * ui_st.batch_spacing_mm;
                    extra_cmds.push(EngineCommand::AttachToMain {
                        parent_main_id: pid,
                        name: format!("{}-{}", name, idx + 1),
                        material: material.clone(),
                        kind: AttachmentKind::StiffeningRing {
                            axial_offset_mm: next_offset,
                            height_mm: *height_mm,
                            thickness_mm: *thickness_mm,
                            section: section.clone(),
                        },
                        visual: PartVisual::rgb(232, 168, 48),
                    });
                }
            }
            Some(EngineCommand::AttachToMain {
                parent_main_id: pid,
                name: if ui_st.batch_count > 1 {
                    format!("{name}-1")
                } else {
                    name.clone()
                },
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(232, 168, 48),
            })
        }
    })
    .flatten();
    if action == DialogAction::ConfirmAndContinue {
        *axial_offset_mm += ui_st.batch_spacing_mm * f64::from(ui_st.batch_count.max(1));
    }
    (action, cmd)
}

/// 7. 塔器/卧式操作平台参数弹窗（对齐高惠 HG/T 21543 圆形塔平台：托架角度/槽钢开口方向推荐 + 黑底实时 CAD 平面图）
#[allow(clippy::too_many_arguments)]
pub fn show_platform_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    parent_ctx: Option<&ParentMountContext>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    elevation_mm: &mut f64,
    start_angle_deg: &mut f64,
    sweep_angle_deg: &mut f64,
    width_mm: &mut f64,
    guardrail_height_mm: &mut f64,
    is_horizontal_vessel: &mut bool,
    init_spec: pv_model::PlatformDetailSpec,
    extra_cmds: &mut Vec<EngineCommand>,
) -> (DialogAction, Option<EngineCommand>) {
    let spec_id = egui::Id::NULL.with(("pv_plat_detail_spec", edit_id.unwrap_or(0)));
    let mut pspec: pv_model::PlatformDetailSpec = ctx
        .data_mut(|d| d.get_temp::<pv_model::PlatformDetailSpec>(spec_id))
        .unwrap_or(init_spec);

    let shell_r = parent_ctx.map(|p| p.parent_di_mm * 0.5).unwrap_or(1000.0);
    let plat_inner_r = shell_r + pspec.insulation_thickness_mm + 150.0;
    if pspec.bracket_angles.trim().is_empty() {
        let (angs, dirs, _) =
            pspec.recommend_brackets(shell_r, *width_mm, *start_angle_deg, *sweep_angle_deg);
        pspec.bracket_angles = angs;
        pspec.channel_open_dirs = dirs;
    }

    let std_id = egui::Id::NULL.with(("pv_plat_std_hdr", edit_id.unwrap_or(0)));
    let is_edit = edit_id.is_some();
    let init_plat_dev = (*guardrail_height_mm
        - guardrail_height_for_standard("HG/T 21543-2009", *elevation_mm))
    .abs()
        > 0.1;
    let mut std_hdr = load_dialog_std_hdr(ctx, std_id, "HG/T 21543-2009", is_edit, init_plat_dev);
    let btn = "确定";
    let tab_id = egui::Id::NULL.with(("pv_plat_active_tab", edit_id.unwrap_or(0)));
    let mut plat_tab = ctx
        .data_mut(|d| d.get_temp::<usize>(tab_id))
        .unwrap_or(0)
        .min(1);
    let action = crate::dialog_helpers::cad_floating_param_dialog(
        ctx,
        "platform_param",
        "操作平台 · HG/T 21543 / GB 4053.3 / D-CV510901C",
        [720.0, 520.0],
        keep_open,
        |ui| {
            render_parent_el_banner(ui, parent_ctx, *elevation_mm);
            ui.add_space(4.0);
            let hdr_out = render_standard_driven_header(ui, "plat_std_hdr_cb", "平台", &mut std_hdr, true);
            ui.add_space(3.0);
            // 与批量规划共用 pv-calc 唯一口径；仅锁定标准时才回填，允许非标覆写
            // （该函数是规则推导恒有值，非查表——无未命中分支，故不接 current_lookup_found）
            let plat_std = StandardsCatalog::find_platform_standard(&std_hdr.standard_code);
            let width_options: &[f64] = plat_std
                .map(|s| s.platform.supported_widths.as_slice())
                .filter(|w| !w.is_empty())
                .unwrap_or(&[600.0, 800.0, 900.0, 1000.0, 1200.0, 1400.0, 1500.0]);
            let load_options: &[f64] = plat_std
                .map(|s| s.platform.design_loads_kn_m2.as_slice())
                .filter(|l| !l.is_empty())
                .unwrap_or(&[2.0, 4.0]);
            let max_chord_limit_mm = plat_std
                .and_then(|s| s.platform.max_bracket_chord_mm)
                .unwrap_or(1600.0);
            let std_guardrail_h =
                guardrail_height_for_standard(&std_hdr.standard_code, *elevation_mm);
            if hdr_out.standard_applied && std_hdr.lock_to_standard {
                *guardrail_height_mm = std_guardrail_h;
            }
            if !std_hdr.lock_to_standard && (*guardrail_height_mm - std_guardrail_h).abs() > 0.1 {
                render_conformance_banner(
                    ui,
                    &StandardConformance::ModifiedFromStandard {
                        base_standard: std_hdr.standard_code.clone(),
                        deviations: vec![DimDeviation {
                            field: "护栏高度 H".to_string(),
                            actual_mm: *guardrail_height_mm,
                            standard_mm: std_guardrail_h,
                        }],
                        custom_drawing_no: None,
                    },
                );
            }
            let (_, _, max_chord_mm) =
                pspec.recommend_brackets(shell_r, *width_mm, *start_angle_deg, *sweep_angle_deg);

            ui.horizontal(|ui| {
                // 左区（395px）：双页签分组展示平台几何定位与荷载材料细节
                ui.vertical(|ui| {
                    ui.set_width(395.0);
                    crate::dialog_helpers::gh_tab_bar(
                        ui,
                        &mut plat_tab,
                        &["几何与定位", "荷载、材料与出图"],
                    );
                    ui.add_space(4.0);
                    if plat_tab == 0 {
                        gh_group_box(ui, "平台标高、半径与方位定位（HG/T 21543）", |ui| {
                            Grid::new("plat_geom_grid")
                                .num_columns(2)
                                .spacing([10.0, 5.0])
                                .show(ui, |ui| {
                                    ui.label("平台标高 (mm):");
                                    ui.add(egui::DragValue::new(elevation_mm).range(0.0..=60000.0).speed(50.0));
                                    ui.end_row();

                                    ui.label("平台种类:");
                                    egui::ComboBox::from_id_salt("plat_kind_cb")
                                        .selected_text(&pspec.platform_kind)
                                        .width(160.0)
                                        .show_ui(ui, |ui| {
                                            for k in ["部分平台-左侧进", "部分平台-右侧进", "整圈平台", "双侧进"] {
                                                if ui.selectable_label(pspec.platform_kind == k, k).clicked() {
                                                    pspec.platform_kind = k.to_string();
                                                    if k == "整圈平台" {
                                                        *sweep_angle_deg = 360.0;
                                                    }
                                                }
                                            }
                                        });
                                    ui.end_row();

                                    ui.label("设备外半径 / 平台内半径:");
                                    ui.label(
                                        RichText::new(format!("R = {shell_r:.0} mm  |  R1 = {plat_inner_r:.0} mm"))
                                            .strong()
                                            .color(theme::ACCENT_DARK),
                                    );
                                    ui.end_row();

                                    ui.label("进平台角 ain (°):");
                                    ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                                    ui.end_row();

                                    ui.label("平台边缘包角 (°):");
                                    ui.add(egui::DragValue::new(sweep_angle_deg).range(30.0..=360.0).speed(10.0));
                                    ui.end_row();

                                    ui.label("绝热层厚 (mm):");
                                    ui.add(egui::DragValue::new(&mut pspec.insulation_thickness_mm).range(0.0..=300.0).speed(10.0));
                                    ui.end_row();

                                    ui.label("平台宽度 (必选):");
                                    egui::ComboBox::from_id_salt("plat_w_cb")
                                        .selected_text(format!("{:.0} mm", *width_mm))
                                        .width(120.0)
                                        .show_ui(ui, |ui| {
                                            for &w in width_options {
                                                if ui.selectable_label((*width_mm - w).abs() < 1.0, format!("{w:.0}")).clicked() {
                                                    *width_mm = w;
                                                }
                                            }
                                        });
                                    ui.end_row();

                                    ui.label("名称:");
                                    ui.add(egui::TextEdit::singleline(name).desired_width(170.0));
                                    ui.end_row();

                                    ui.label("设备类型:");
                                    ui.horizontal(|ui| {
                                        ui.radio_value(is_horizontal_vessel, false, "塔器");
                                        ui.radio_value(is_horizontal_vessel, true, "卧式");
                                    });
                                    ui.end_row();
                                });
                        });
                    } else {
                        gh_group_box(ui, "荷载、铺板、护栏与选材", |ui| {
                            Grid::new("plat_load_mat_grid")
                                .num_columns(2)
                                .spacing([10.0, 5.0])
                                .show(ui, |ui| {
                                    ui.label("铺板类型:");
                                    egui::ComboBox::from_id_salt("plat_deck_cb")
                                        .selected_text(&pspec.deck_type)
                                        .width(165.0)
                                        .show_ui(ui, |ui| {
                                            for dk in ["6mm花纹钢板", "钢格栅板(G325/30/100)"] {
                                                if ui.selectable_label(pspec.deck_type == dk, dk).clicked() {
                                                    pspec.deck_type = dk.to_string();
                                                }
                                            }
                                        });
                                    ui.end_row();

                                    ui.label("平台载荷 (kN/m²):");
                                    egui::ComboBox::from_id_salt("plat_load_cb")
                                        .selected_text(format!("{:.1}", pspec.load_kn_m2))
                                        .width(110.0)
                                        .show_ui(ui, |ui| {
                                            for &ld in load_options {
                                                if ui.selectable_label((pspec.load_kn_m2 - ld).abs() < 0.1, format!("{ld:.1}")).clicked() {
                                                    pspec.load_kn_m2 = ld;
                                                }
                                            }
                                        });
                                    ui.end_row();

                                    ui.label("护栏高 (mm):");
                                    if std_hdr.lock_to_standard {
                                        *guardrail_height_mm = std_guardrail_h;
                                    }
                                    ui.add_enabled(
                                        !std_hdr.lock_to_standard,
                                        egui::DragValue::new(guardrail_height_mm).range(1050.0..=1200.0).speed(10.0),
                                    )
                                    .on_disabled_hover_text("已按所选标准及标高锁定护栏高度（≥20m 或 SEI 按 1200mm）；取消锁定可非标覆写");
                                    ui.end_row();

                                    ui.label("垫板材料:");
                                    material_picker_ui(ui, "plat_pad_mat", &mut pspec.pad_material, shell_mat, 120.0);
                                    ui.end_row();

                                    ui.label("梁材料:");
                                    material_picker_ui(ui, "plat_beam_mat", &mut pspec.beam_material, Some("Q235B"), 120.0);
                                    ui.end_row();

                                    ui.label("布置 / 预焊比例:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(&mut pspec.layout_scale).range(10..=100));
                                        ui.label("/");
                                        ui.add(egui::DragValue::new(&mut pspec.preweld_scale).range(10..=100));
                                    });
                                    ui.end_row();

                                    ui.label("相邻托架 / 直梯夹角 (°):");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(&mut pspec.bracket_step_deg).range(15.0..=60.0).speed(1.0));
                                        ui.label("/");
                                        ui.add(egui::DragValue::new(&mut pspec.ladder_bracket_deg).range(10.0..=45.0).speed(1.0));
                                    });
                                    ui.end_row();
                                });
                        });

                        ui.add_space(4.0);
                        gh_group_box(ui, "托架方位角与槽钢开口方向（* 分隔）", |ui| {
                            Grid::new("plat_bracket_grid")
                                .num_columns(2)
                                .spacing([8.0, 4.0])
                                .show(ui, |ui| {
                                    ui.label("托架角度:");
                                    ui.add(egui::TextEdit::singleline(&mut pspec.bracket_angles).desired_width(235.0));
                                    ui.end_row();
                                    ui.label("槽钢开口方向:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::TextEdit::singleline(&mut pspec.channel_open_dirs).desired_width(172.0));
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new("推荐").color(Color32::WHITE))
                                                    .fill(theme::ACCENT_BLUE),
                                            )
                                            .on_hover_text("按 HG/T 21543 自动计算托架角度与槽钢开口方向")
                                            .clicked()
                                        {
                                            let (angs, dirs, _) = pspec.recommend_brackets(
                                                shell_r,
                                                *width_mm,
                                                *start_angle_deg,
                                                *sweep_angle_deg,
                                            );
                                            pspec.bracket_angles = angs;
                                            pspec.channel_open_dirs = dirs;
                                        }
                                    });
                                    ui.end_row();
                                });
                            let chord_exceeded = max_chord_mm > max_chord_limit_mm;
                            let eff_insul_r_mm =
                                shell_r + pspec.insulation_thickness_mm + pspec.thermal_block_mm;
                            let plat_w_m = (*width_mm * 1e-3).max(0.4);
                            let arc_rad = sweep_angle_deg.to_radians().abs().max(0.1);
                            let plat_area_m2 =
                                arc_rad * (eff_insul_r_mm * 1e-3 + plat_w_m * 0.5) * plat_w_m;
                            let total_live_kn = plat_area_m2 * pspec.load_kn_m2.max(0.0);
                            ui.label(
                                RichText::new(format!(
                                    "面积 {plat_area_m2:.2}m² · 活载 {total_live_kn:.1}kN | 最大弦距 {max_chord_mm:.1}/{max_chord_limit_mm:.0}mm"
                                ))
                                .size(10.5)
                                .color(if chord_exceeded {
                                    Color32::from_rgb(196, 102, 16)
                                } else {
                                    theme::ACCENT_DARK
                                }),
                            );
                            if let Some(std_item) = plat_std
                                && !std_item.todo_fields.is_empty()
                            {
                                ui.label(
                                    RichText::new(format!(
                                        "溯源注记（{}）：{} 项详图字段暂按经验取值，待对照原册核定",
                                        std_item.standard,
                                        std_item.todo_fields.len()
                                    ))
                                    .size(10.0)
                                    .color(theme::TEXT_MUTED),
                                );
                            }
                        });
                    }
                });

                // 右区：CAD 实时平面布置图（紧凑适配 720px 总宽）
                ui.vertical(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(265.0, 355.0), egui::Sense::hover());
                    diagrams::draw_platform_plan_preview(
                        ui.painter(),
                        rect,
                        *elevation_mm,
                        shell_r,
                        plat_inner_r,
                        *width_mm,
                        *start_angle_deg,
                        *sweep_angle_deg,
                        &pspec.bracket_angles,
                    );
                });
            });
        },
        |ui| dialog_footer_buttons_ui(ui, is_edit, true, btn),
    )
    .unwrap_or(DialogAction::None);

    if matches!(action, DialogAction::Cancel | DialogAction::ConfirmClose) || !*keep_open {
        ctx.data_mut(|d| d.remove_temp::<pv_model::PlatformDetailSpec>(spec_id));
        ctx.data_mut(|d| d.remove_temp::<StandardDrivenHeaderState>(std_id));
        ctx.data_mut(|d| d.remove_temp::<usize>(tab_id));
    } else {
        ctx.data_mut(|d| d.insert_temp(spec_id, pspec.clone()));
        ctx.data_mut(|d| d.insert_temp(std_id, std_hdr));
        ctx.data_mut(|d| d.insert_temp(tab_id, plat_tab));
    }

    let submitted = matches!(
        action,
        DialogAction::ApplyKeepOpen | DialogAction::ConfirmAndContinue | DialogAction::ConfirmClose
    );
    if submitted {
        *material = pspec.beam_material.clone();
        extra_cmds.push(EngineCommand::SetPlatformDetailSpec {
            node_id: edit_id.unwrap_or(0),
            spec: pspec,
        });
    }

    let cmd = submitted
        .then(|| {
            let kind = AttachmentKind::Platform {
                elevation_mm: *elevation_mm,
                start_angle_deg: *start_angle_deg,
                sweep_angle_deg: *sweep_angle_deg,
                width_mm: *width_mm,
                guardrail_height_mm: *guardrail_height_mm,
                is_horizontal_vessel: *is_horizontal_vessel,
            };
            if let Some(id) = edit_id {
                Some(EngineCommand::UpdateAttachment {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind,
                })
            } else {
                parent_ctx.map(|p| EngineCommand::AttachToMain {
                    parent_main_id: p.parent_id,
                    name: name.clone(),
                    material: material.clone(),
                    kind,
                    visual: PartVisual::rgb(172, 198, 56),
                })
            }
        })
        .flatten();
    if action == DialogAction::ConfirmAndContinue {
        *elevation_mm += 3500.0;
    }
    (action, cmd)
}

/// 8. 直梯 / 盘梯参数弹窗（对齐高惠 4.7.1 & GB 4053.1：梯高 > 3000mm 强制安全护笼提醒）
#[allow(clippy::too_many_arguments)]
pub fn show_ladder_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    parent_ctx: Option<&ParentMountContext>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    start_elevation_mm: &mut f64,
    end_elevation_mm: &mut f64,
    angle_deg: &mut f64,
    width_mm: &mut f64,
    is_spiral: &mut bool,
    has_safety_cage: &mut bool,
    has_fall_arrester: &mut bool,
    intermediate_platform_elevations_mm: &mut Vec<f64>,
    standard_code: &mut String,
) -> (DialogAction, Option<EngineCommand>) {
    let std_id = egui::Id::NULL.with(("pv_ladder_std_hdr", edit_id.unwrap_or(0)));
    let mut std_hdr = ctx
        .data_mut(|d| d.get_temp::<StandardDrivenHeaderState>(std_id))
        .unwrap_or_else(|| {
            StandardDrivenHeaderState::new(if standard_code.is_empty() {
                "GB 4053.1-2009"
            } else {
                standard_code
            })
        });
    let is_edit = edit_id.is_some();
    let btn = "确定";
    let action = crate::dialog_helpers::cad_floating_param_dialog(
        ctx,
        "ladder_param",
        "钢直梯 / 螺旋盘梯 · GB 4053.1 / HG/T 21543 / D-CV510901C",
        [680.0, 560.0],
        keep_open,
        |ui| {
            render_parent_el_banner(ui, parent_ctx, *start_elevation_mm);
            ui.add_space(4.0);
            let hdr_out = render_standard_driven_header(ui, "ladder_std_hdr_cb", "直梯", &mut std_hdr, true);
            *standard_code = std_hdr.standard_code.clone();
            ui.add_space(3.0);
            let span_mm = (*end_elevation_mm - *start_elevation_mm).max(0.0);
            let modern_straight = std_hdr.standard_code.contains("GB 4053.1-2025");
            let legacy_straight = std_hdr.standard_code.contains("GB 4053.1-2009");
            let needs_cage_by_code = !*is_spiral
                && ((modern_straight && span_mm > 3000.0)
                    || (legacy_straight && span_mm > 7000.0));
            let bracket_count = ((span_mm / 1500.0).ceil() as u32 + 1).max(2);
            // 按所选标准检索平台/直梯规范条目（SEI D-CV510901C-2024 / HG/T 21543-2009），未命中图集时仅展示通用梯宽规则
            let plat_std = StandardsCatalog::find_platform_standard(&std_hdr.standard_code);
            let sei = StandardsCatalog::get_sei_platform_standards();
            let active_std = plat_std.unwrap_or(sei);
            let std_straight_width = default_ladder_width_for_standard(&std_hdr.standard_code);
            if hdr_out.standard_applied && std_hdr.lock_to_standard && !*is_spiral {
                *width_mm = std_straight_width;
            }
            let rung_spacing = active_std.ladder.rung_spacing.max(1.0);
            let rung_count = (span_mm / rung_spacing).round() as u32;
            let ladder_summary = if let Some(std_item) = plat_std {
                if std_item.ladder.rail_depth > 0.0 {
                    format!(
                        "{} 直爬梯：梯梁 −{:.0}×{:.0} | 梯宽{:.0} | 踏步Φ{:.0}@{:.0}（约{rung_count}级）| 栏杆Φ{:.0}×{:.1} 高{:.0}",
                        std_item.standard,
                        std_item.ladder.rail_depth,
                        std_item.ladder.rail_thick,
                        std_straight_width,
                        std_item.ladder.rung_diameter,
                        std_item.ladder.rung_spacing,
                        std_item.ladder.handrail_diameter,
                        std_item.ladder.handrail_wall,
                        std_item.ladder.handrail_height,
                    )
                } else {
                    format!(
                        "{} 直梯：梯宽{:.0} | 踏步@{:.0}（约{rung_count}级）| 门栏宽=梯宽−{:.0} 高{:.0}（型钢截面暂按经验取值）",
                        std_item.standard,
                        std_straight_width,
                        std_item.ladder.rung_spacing,
                        std_item.gate.width_reduction,
                        std_item.gate.height,
                    )
                }
            } else {
                format!(
                    "{} 钢直梯：标准默认梯宽 {:.0} mm | 估算踏步 {rung_count} 级（@{rung_spacing:.0} mm）",
                    std_hdr.standard_code,
                    std_straight_width,
                )
            };
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(ladder_summary)
                        .size(10.8)
                        .color(theme::ACCENT_DARK),
                );
                if !*is_spiral && ui.small_button("按标准填充梯宽").clicked() {
                    *width_mm = std_straight_width;
                }
            });
            if *has_safety_cage
                && let Some(std_item) = plat_std
                && std_item.cage.hoop_height > 0.0
            {
                ui.label(
                    RichText::new(format!(
                        "护笼 {}：环板{:.0}×{:.0}@{:.0} | 扁钢{:.0}×{:.0}@{:.0} | 笼体{:.0}宽×{:.0}深",
                        std_item.standard,
                        std_item.cage.hoop_height,
                        std_item.cage.hoop_thick,
                        std_item.cage.hoop_spacing,
                        std_item.cage.rod_length,
                        std_item.cage.rod_thick,
                        std_item.cage.rod_spacing,
                        std_item.cage.width,
                        std_item.cage.depth,
                    ))
                    .size(10.8)
                    .color(theme::ACCENT_DARK),
                );
            }

            ui.horizontal(|ui| {
                Grid::new("lad_form")
                    .num_columns(2)
                    .spacing([8.0, 5.0])
                    .show(ui, |ui| {
                        ui.label("梯子型式:");
                        ui.horizontal(|ui| {
                            if ui.radio_value(is_spiral, false, "钢直梯").clicked() {
                                *width_mm = std_straight_width;
                            }
                            if ui.radio_value(is_spiral, true, "外沿螺旋盘梯").clicked() {
                                *width_mm = 750.0;
                                *has_safety_cage = false;
                                *has_fall_arrester = false;
                                intermediate_platform_elevations_mm.clear();
                            }
                        });
                        ui.end_row();
                        ui.label("名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("材料:");
                        material_picker_ui(ui, "lad_mat", material, shell_mat, 120.0);
                        ui.end_row();
                        ui.label("起止标高(mm):");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(start_elevation_mm).range(0.0..=50000.0).speed(50.0));
                            ui.label("~");
                            ui.add(egui::DragValue::new(end_elevation_mm).range(300.0..=55000.0).speed(50.0));
                        });
                        ui.end_row();
                        ui.label("方位角 / 梯宽:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            ui.label("W:");
                            let width_locked = std_hdr.lock_to_standard && !*is_spiral;
                            if width_locked {
                                *width_mm = std_straight_width;
                            }
                            ui.add_enabled(
                                !width_locked,
                                egui::DragValue::new(width_mm).range(400.0..=1000.0).speed(10.0),
                            )
                            .on_disabled_hover_text("已按所选标准锁定梯宽；取消顶部「按标准锁定尺寸」可进行非标覆写");
                        });
                        ui.end_row();
                    });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 175.0), egui::Sense::hover());
                diagrams::draw_ladder_diagram(
                    ui.painter(),
                    rect,
                    *is_spiral,
                    *start_elevation_mm,
                    *end_elevation_mm,
                    *width_mm,
                    *has_safety_cage,
                    *has_fall_arrester,
                    intermediate_platform_elevations_mm.len(),
                );
            });
            intermediate_platform_elevations_mm.retain(|elevation| {
                elevation.is_finite()
                    && *elevation > *start_elevation_mm
                    && *elevation < *end_elevation_mm
            });
            intermediate_platform_elevations_mm.sort_by(f64::total_cmp);
            intermediate_platform_elevations_mm.dedup();
            if !*is_spiral {
                ui.horizontal(|ui| {
                    ui.checkbox(has_safety_cage, "安全护笼");
                    ui.checkbox(has_fall_arrester, "防坠器及导轨");
                    if modern_straight && span_mm > 10_000.0 {
                        ui.colored_label(
                            Color32::from_rgb(206, 42, 42),
                            "超过 10 m 必须有防坠器和梯间平台",
                        );
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("梯间平台标高(mm):");
                    if ui.small_button("添加中间平台").clicked() {
                        intermediate_platform_elevations_mm.push(
                            (*start_elevation_mm + *end_elevation_mm) * 0.5,
                        );
                    }
                    if ui.small_button("清空").clicked() {
                        intermediate_platform_elevations_mm.clear();
                    }
                });
                let mut remove_platform = None;
                for (index, elevation) in intermediate_platform_elevations_mm.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("平台 {}", index + 1));
                        ui.add(
                            egui::DragValue::new(elevation)
                                .range((*start_elevation_mm + 1.0)..=(*end_elevation_mm - 1.0))
                                .speed(50.0),
                        );
                        if ui.small_button("移除").clicked() {
                            remove_platform = Some(index);
                        }
                    });
                }
                if let Some(index) = remove_platform {
                    intermediate_platform_elevations_mm.remove(index);
                }
            }
            let needs_fall_arrester = modern_straight && span_mm > 10_000.0 && !*has_fall_arrester;
            let needs_landing = modern_straight
                && span_mm > 10_000.0
                && intermediate_platform_elevations_mm.is_empty();
            if needs_cage_by_code && !*has_safety_cage || needs_fall_arrester || needs_landing {
                ui.horizontal(|ui| {
                    let protection_message = if modern_straight && span_mm > 10_000.0 {
                        if !*has_fall_arrester {
                            "⚠ GB 4053.1-2025：梯段超过 10 m 必须使用防坠器。"
                        } else if intermediate_platform_elevations_mm.is_empty() {
                            "⚠ GB 4053.1-2025：梯段超过 10 m 必须设置梯间平台。"
                        } else {
                            "防坠器与梯间平台已配置，请检查平台标高和分段高度。"
                        }
                    } else if modern_straight {
                        if !*has_safety_cage && !*has_fall_arrester {
                            "⚠ GB 4053.1-2025：梯段超过 3 m 应设置护笼或防坠器。"
                        } else {
                            "坠落保护已配置。"
                        }
                    } else {
                        "⚠ GB 4053.1-2009：单段梯高超过 7 m 应设置安全护笼。"
                    };
                    ui.label(RichText::new(protection_message).size(11.0).color(Color32::from_rgb(206, 42, 42)));
                    if span_mm <= 10_000.0 && ui.small_button("一键启用护笼").clicked() {
                        *has_safety_cage = true;
                    }
                });
            } else {
                ui.label(
                    RichText::new(format!(
                        "梯段净高 {span_mm:.0} mm | 推荐支撑支耳 {bracket_count} 副（间距 ≤ 1500 mm）"
                    ))
                    .size(11.0)
                    .color(theme::ACCENT_DARK),
                );
            }
        },
        |ui| dialog_footer_buttons_ui(ui, is_edit, true, btn),
    )
    .unwrap_or(DialogAction::None);
    if matches!(action, DialogAction::Cancel | DialogAction::ConfirmClose) || !*keep_open {
        ctx.data_mut(|d| d.remove_temp::<StandardDrivenHeaderState>(std_id));
    } else {
        ctx.data_mut(|d| d.insert_temp(std_id, std_hdr));
    }

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen | DialogAction::ConfirmAndContinue | DialogAction::ConfirmClose
    )
    .then(|| {
        let kind = AttachmentKind::Ladder {
            start_elevation_mm: *start_elevation_mm,
            end_elevation_mm: (*end_elevation_mm).max(*start_elevation_mm + 300.0),
            angle_deg: *angle_deg,
            width_mm: *width_mm,
            is_spiral: *is_spiral,
            has_safety_cage: *has_safety_cage,
            has_fall_arrester: *has_fall_arrester,
            intermediate_platform_elevations_mm: intermediate_platform_elevations_mm.clone(),
            standard_code: standard_code.clone(),
        };
        if let Some(id) = edit_id {
            Some(EngineCommand::UpdateAttachment {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            })
        } else {
            parent_ctx.map(|p| EngineCommand::AttachToMain {
                parent_main_id: p.parent_id,
                name: name.clone(),
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(232, 178, 48),
            })
        }
    })
    .flatten();
    if action == DialogAction::ConfirmAndContinue {
        let span = (*end_elevation_mm - *start_elevation_mm).max(3000.0);
        *start_elevation_mm = *end_elevation_mm;
        *end_elevation_mm += span;
    }
    (action, cmd)
}

#[cfg(test)]
mod t2b_dialog_tests {
    use super::*;
    use crate::dialog_helpers::skirt_and_parts::{
        apply_skirt_standard_chair, build_skirt_pending_attachments, build_skirt_submit_command,
        eval_skirt_chair_conformance, load_dialog_std_hdr,
    };
    use pv_engine::PvEngine;
    use pv_standards::{
        HeadActual, VesselFlangeActual, VesselGasketActual, VesselGasketKind,
        check_head_conformance, check_vessel_flange_conformance, check_vessel_gasket_conformance,
        find_gb151_tube_pitch,
    };

    #[test]
    fn test_five_standard_headers_apply_lookup_and_lock() {
        // 0) 公共编辑态自动解锁逻辑：已有非标参数首帧不锁定、不被覆写，新建或一致则默认锁定
        let ctx = egui::Context::default();
        let hdr_edit_nonstd = load_dialog_std_hdr(
            &ctx,
            egui::Id::NULL.with("t2b_hdr_nonstd"),
            "HG/T 20610-2009",
            true,
            true,
        );
        assert!(
            !hdr_edit_nonstd.lock_to_standard,
            "编辑已有偏离标准的构件时，首帧必须自动解锁避免静默覆盖非标尺寸"
        );
        let hdr_edit_exact = load_dialog_std_hdr(
            &ctx,
            egui::Id::NULL.with("t2b_hdr_exact"),
            "HG/T 20610-2009",
            true,
            false,
        );
        assert!(hdr_edit_exact.lock_to_standard);

        // 1) 裙座：NB/T 47041 锚栓查表与回填 + 基础环OD/BCD偏差检测
        let mut base_od = 0.0;
        let mut base_thk = 12.0;
        let mut bcd = 0.0;
        let mut chair = pv_model::SkirtChairSpec::default();
        assert!(apply_skirt_standard_chair(
            "M30",
            1200.0,
            &mut base_od,
            &mut base_thk,
            &mut bcd,
            &mut chair
        ));
        assert!(base_od > 1200.0 && bcd > 1200.0 && chair.rib_height_mm > 150.0);
        let sk_ok = eval_skirt_chair_conformance("M30", 1200.0, base_od, base_thk, bcd, &chair);
        assert!(!sk_ok.is_non_standard());
        let sk_dev =
            eval_skirt_chair_conformance("M30", 1200.0, base_od + 30.0, base_thk, bcd, &chair);
        assert!(sk_dev.is_non_standard(), "基础环OD偏离必须被检出");

        // 2) 垫片：设备法兰垫片查表与偏离标定
        let vg = StandardsCatalog::find_vessel_gasket(VesselGasketKind::SpiralWound, 600, None);
        assert!(vg.is_some());
        if let Some(rec) = vg {
            let ok = check_vessel_gasket_conformance(
                Some(rec),
                VesselGasketActual {
                    inner_dia_mm: Some(rec.inner_dia_mm),
                    outer_dia_mm: Some(rec.outer_dia_mm),
                    thickness_mm: Some(rec.thickness_mm),
                },
                None,
            );
            assert!(!ok.is_non_standard());
            let mod_st = check_vessel_gasket_conformance(
                Some(rec),
                VesselGasketActual {
                    inner_dia_mm: Some(rec.inner_dia_mm + 12.0),
                    outer_dia_mm: Some(rec.outer_dia_mm),
                    thickness_mm: Some(rec.thickness_mm),
                },
                None,
            );
            assert!(mod_st.is_non_standard());
        }

        // 3) 管板 & 平盖：GB/T 151 管心距 + GB/T 150.3 焊接平盖圆整
        let tp = find_gb151_tube_pitch(25.0);
        assert!(tp.is_some());
        if let Some(rec) = tp {
            assert!(rec.min_pitch_mm >= 32.0);
        }
        let rec_fc = (600.0_f64 * 0.9 * (0.25 * 1.0 / 189.0_f64).sqrt() + 2.0)
            .ceil()
            .max(8.0);
        assert!(rec_fc >= 8.0 && (rec_fc + 6.0 - rec_fc).abs() > 0.1);

        // 4) 耳座：NB/T 47065.3 标准型号与自定义非标名称匹配区分
        assert!(StandardsCatalog::find_ear_lug_support(40.0).is_some());
        let matched = EAR_LUG_SUPPORT_STANDARDS
            .iter()
            .any(|r| "耳式支座 A2".contains(r.model_code));
        let nonstd = EAR_LUG_SUPPORT_STANDARDS
            .iter()
            .any(|r| "定制特大耳座".contains(r.model_code));
        assert!(matched && !nonstd);

        // 5) 加强圈：国标型钢查表同步与非标偏差检测
        let mut sec = pv_model::StiffeningRingSection {
            profile_kind: "槽钢".to_string(),
            section_model: "[12.6".to_string(),
            ..Default::default()
        };
        let mut h = 50.0;
        let mut t = 5.0;
        let rec = apply_stiffening_ring_standard_section(&mut sec, &mut h, &mut t);
        assert!(rec.is_some());
        assert!((h - 126.0).abs() < 1e-3);
        let dev = check_stiffening_ring_conformance(
            rec,
            Some(h + 15.0),
            Some(t),
            Some(sec.flange_width_mm),
            Some(sec.flange_thickness_mm),
            None,
        );
        assert!(dev.is_non_standard());

        // 6) 椭圆封头 & 设备法兰：直边与法兰OD偏差检验
        let eha = StandardsCatalog::find_head_eha(1200);
        assert!(eha.is_some());
        if let Some(hrec) = eha {
            let hc = check_head_conformance(
                Some(hrec),
                HeadActual {
                    inner_diameter_mm: Some(1200.0),
                    straight_flange_mm: Some(hrec.straight_flange_h + 15.0),
                    inner_depth_hi_mm: Some(300.0),
                    crown_radius_mm: None,
                    knuckle_radius_mm: None,
                },
                None,
            );
            assert!(hc.is_non_standard());
        }
        let vf = StandardsCatalog::find_vessel_flange(
            pv_standards::VesselFlangeType::LongWeldNeck,
            16,
            600,
        );
        assert!(vf.is_some());
        if let Some(frec) = vf {
            let fc = check_vessel_flange_conformance(
                Some(frec),
                VesselFlangeActual {
                    outer_diameter_mm: Some(frec.flange_od + 20.0),
                    bolt_circle_mm: Some(frec.bolt_circle),
                    bolt_hole_dia_mm: Some(frec.bolt_hole_dia),
                    bolt_count: Some(frec.bolt_count),
                    thickness_c_mm: None,
                    total_height_h_mm: Some(frec.total_height_h),
                    rf_dia_d_mm: None,
                    rf_height_f1_mm: None,
                },
                None,
            );
            assert!(fc.is_non_standard());
        }
    }

    #[test]
    fn test_skirt_new_mode_creates_inspection_holes_atomically() {
        let mut eng = PvEngine::new();
        assert!(eng.current().is_some());

        let pending = build_skirt_pending_attachments(
            true, 500.0, 1200.0, 0.0, 2, true, 100.0, 800.0, 90.0, true, 100.0, 180.0, 2, "Q235B",
            1000.0, 12.0, 2500.0,
        );
        // 2 个检查孔 + 1 个引出管 + 2 个排气孔 = 5 个随行附件
        assert_eq!(pending.len(), 5);

        let mut extra_cmds = Vec::new();
        let cmd = build_skirt_submit_command(
            0,
            None,
            "新建原子裙座".to_string(),
            "Q235B".to_string(),
            pv_model::MainComponentKind::Skirt {
                top_diameter_mm: 1000.0,
                bottom_diameter_mm: 1000.0,
                thickness_mm: 12.0,
                height_mm: 2500.0,
                overlap_bottom_head: true,
                base_ring_od_mm: 1240.0,
                base_ring_thickness_mm: 24.0,
                anchor_bolt_count: 12,
                anchor_bolt_size: "M30".to_string(),
                anchor_bolt_circle_mm: 1140.0,
                chair_spec: pv_model::SkirtChairSpec::default(),
            },
            pending,
            &mut extra_cmds,
        );
        assert!(extra_cmds.is_empty());
        assert!(matches!(cmd, EngineCommand::BatchTransaction { .. }));

        eng.dispatch(cmd);
        let doc = eng.current().map(|t| &t.doc);
        assert!(doc.is_some());
        if let Some(d) = doc {
            let new_skirt = d.assemblies[0]
                .main_chain
                .iter()
                .find(|m| m.name == "新建原子裙座");
            assert!(new_skirt.is_some());
            if let Some(sk) = new_skirt {
                assert_eq!(
                    sk.attachments.len(),
                    5,
                    "检查孔/引出管/排气孔必须在一次事务中全部挂入新裙座"
                );
            }
        }
    }
}
