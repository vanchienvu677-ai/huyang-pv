//! 立式耳座三段式参数弹窗（自 `supports_and_access` 纯搬运拆出后按统一规范整改）
//!
//! 拆分原因：supports_and_access.rs 顶在行数棘轮基线（只降不升），耳座整改
//! 需要落行空间；本文件为新文件（硬上限 1500）。
//! 整改：窗口归一 S 档 720×480、标题收敛「中文名 · 主标准号」、示意图画布
//! 改自适应尺寸（替代写死 225×185），并补无头渲染冒烟测试。

use super::skirt_and_parts::{load_dialog_std_hdr, render_conformance_banner};
use super::{
    DialogAction, DialogSheetPreviewSpec, ParentMountContext, StandardDrivenHeaderState,
    build_support_leg_lug_dialog_sheet, clear_dialog_sheet_preview, dialog_footer_buttons_ui,
    dialog_sheet_toggle_ui, extra_view_kind, material_picker_ui, render_dialog_sheet_preview,
    render_parent_el_banner, render_standard_driven_header, sheet_params_hash,
};
use egui::{Grid, RichText, Vec2};
use pv_engine::EngineCommand;
use pv_model::{AttachmentKind, NodeId, PartVisual};
use pv_standards::{EAR_LUG_SUPPORT_STANDARDS, StandardConformance, StandardsCatalog};
use pv_ui_kit::{diagrams, theme};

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
        "立式耳式支座 · NB/T 47065.3-2018",
        [720.0, 480.0],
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
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 225.0, 185.0);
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

#[cfg(test)]
mod support_lug_route_tests {
    use super::*;

    /// 耳座弹窗无头渲染不 panic（连跑两帧覆盖标准头状态持久化路径）
    #[test]
    fn support_lug_dialog_renders_headless_without_panic() -> Result<(), String> {
        let ctx = egui::Context::default();
        let pctx = ParentMountContext {
            parent_id: 1,
            parent_name: "塔体".to_string(),
            parent_di_mm: 1600.0,
            parent_length_mm: 9000.0,
            start_el_mm: 0.0,
        };
        for _frame in 0..2 {
            let mut keep_open = true;
            let mut name = "耳座2个".to_string();
            let mut material = "Q345R".to_string();
            let mut axial = 750.0_f64;
            let mut count = 2_u32;
            let mut angle = 0.0_f64;
            let mut slotted = true;
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::pos2(0.0, 0.0),
                    egui::vec2(900.0, 640.0),
                )),
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |_ui| {
                let (_action, _cmd) = show_support_lug_dialog(
                    &ctx,
                    &mut keep_open,
                    Some("Q345R"),
                    Some(&pctx),
                    None,
                    &mut name,
                    &mut material,
                    &mut axial,
                    &mut count,
                    &mut angle,
                    &mut slotted,
                );
            });
            out.textures_delta.clear();
        }
        Ok(())
    }

    /// 编辑模式（名称命中标准型号代码，标准头锁定路径）整帧渲染不 panic
    #[test]
    fn support_lug_dialog_edit_mode_renders_headless() -> Result<(), String> {
        let ctx = egui::Context::default();
        let mut keep_open = true;
        let mut name = "耳式支座 A2".to_string();
        let mut material = "Q235B".to_string();
        let mut axial = 1200.0_f64;
        let mut count = 4_u32;
        let mut angle = 90.0_f64;
        let mut slotted = false;
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::pos2(0.0, 0.0),
                egui::vec2(900.0, 640.0),
            )),
            ..Default::default()
        };
        let mut out = ctx.run_ui(raw, |_ui| {
            let (_action, _cmd) = show_support_lug_dialog(
                &ctx,
                &mut keep_open,
                Some("Q235B"),
                None,
                Some(7),
                &mut name,
                &mut material,
                &mut axial,
                &mut count,
                &mut angle,
                &mut slotted,
            );
        });
        out.textures_delta.clear();
        assert!(keep_open, "编辑帧未点击按钮时 keep_open 必须保持 true");
        Ok(())
    }
}
