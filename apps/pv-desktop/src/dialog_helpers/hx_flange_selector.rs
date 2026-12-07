//! 换热器浮头法兰 / B 型对开勾圈标准选型下拉链（打通 `heat_exchanger_tables.rs`）

use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use pv_standards::{
    FLOATING_HEAD_HOOK_RING_STANDARDS, GB29465_COVER_FLANGE_STANDARDS,
    GB29465_SHELL_FLANGE_STANDARDS,
};
use pv_ui_kit::theme;

use super::form_from_spec::SpecFormState;

/// 换热器浮头法兰 / B 型勾圈套用载荷
#[derive(Debug, Clone, PartialEq)]
pub struct HxFlangeApplyPayload {
    pub label: String,
    pub di_mm: f64,
    pub do_mm: f64,
    pub height_mm: f64,
    pub ring_thickness_mm: f64,
    pub neck_height_h2_mm: f64,
    pub fillet_r_mm: f64,
    pub facing_d_mm: f64,
    pub bolt_count: u32,
    pub bolt_dia_mm: f64,
    pub pn_mpa: f64,
}

/// 解析螺栓规格文本（如 `"M24"` → `24.0`）
#[must_use]
pub fn parse_bolt_spec_dia_mm(bolt_spec: &str) -> f64 {
    bolt_spec
        .trim()
        .trim_start_matches(['M', 'm'])
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse::<f64>()
        .unwrap_or(20.0)
}

/// 将选中的浮头法兰 / B 型勾圈参数同步回设备法兰骨架表单
pub fn sync_hx_flange_to_spec_form(spec_form: &mut SpecFormState, hx: &HxFlangeApplyPayload) {
    for (k, v) in [
        ("do_mm", hx.do_mm),
        ("height_mm", hx.height_mm),
        ("bolt_count", f64::from(hx.bolt_count)),
        ("bolt_dia_mm", hx.bolt_dia_mm),
        ("ring_thickness_mm", hx.ring_thickness_mm),
        ("neck_height_h2_mm", hx.neck_height_h2_mm),
        ("fillet_r_mm", hx.fillet_r_mm),
        ("facing_d_mm", hx.facing_d_mm),
    ] {
        spec_form.values.set_num(k, v);
    }
}

/// 渲染「换热器浮头法兰 / B 型对开勾圈（GB/T 29465-2023）」可折叠选型下拉链
pub fn render_hx_floating_head_flange_selector_ui(
    ui: &mut Ui,
    current_pn_bar: u32,
    current_dn_mm: u32,
) -> Option<HxFlangeApplyPayload> {
    let mut applied: Option<HxFlangeApplyPayload> = None;
    egui::CollapsingHeader::new("换热器浮头法兰 / B 型勾圈标准选型（GB/T 29465-2023）")
        .id_salt("hx_floating_head_flange_selector")
        .default_open(false)
        .show(ui, |ui| {
            // 1. GB/T 29465-2023 表 4 浮头壳体法兰
            let shell_hit =
                pv_standards::find_gb29465_shell_flange(current_pn_bar, current_dn_mm);
            let shell_sel = shell_hit.map_or_else(
                || {
                    format!(
                        "选择 GB/T 29465 表 4 浮头壳法兰（共 {} 条）",
                        GB29465_SHELL_FLANGE_STANDARDS.len()
                    )
                },
                |r| {
                    format!(
                        "GB/T 29465 表4 PN{} DN{} (D={:.0})",
                        r.pn_bar, r.dn_mm, r.flange_od_mm
                    )
                },
            );
            ui.horizontal(|ui| {
                ui.label(RichText::new("浮头壳法兰:").size(10.5));
                egui::ComboBox::from_id_salt("hx_gb29465_shell_cb")
                    .selected_text(shell_sel)
                    .width(245.0)
                    .show_ui(ui, |ui| {
                        for r in GB29465_SHELL_FLANGE_STANDARDS {
                            let is_cur = r.pn_bar == current_pn_bar && r.dn_mm == current_dn_mm;
                            let txt = format!(
                                "PN{} DN{} | D={:.0} K={:.0} C={:.0} H={:.0} {}×{}",
                                r.pn_bar,
                                r.dn_mm,
                                r.flange_od_mm,
                                r.bcd_mm,
                                r.flange_thk_mm,
                                r.total_height_mm,
                                r.bolt_count,
                                r.bolt_spec
                            );
                            if ui.selectable_label(is_cur, RichText::new(txt).size(10.3)).clicked() {
                                applied = Some(HxFlangeApplyPayload {
                                    label: format!(
                                        "GB/T 29465 浮头壳法兰 PN{} DN{}",
                                        r.pn_bar, r.dn_mm
                                    ),
                                    di_mm: f64::from(r.dn_mm),
                                    do_mm: r.flange_od_mm,
                                    height_mm: r.total_height_mm,
                                    ring_thickness_mm: r.flange_thk_mm,
                                    neck_height_h2_mm: r.neck_height_mm,
                                    fillet_r_mm: r.neck_fillet_radius_mm,
                                    facing_d_mm: r.facing_diameters_mm[0],
                                    bolt_count: r.bolt_count,
                                    bolt_dia_mm: parse_bolt_spec_dia_mm(r.bolt_spec),
                                    pn_mpa: f64::from(r.pn_bar) / 10.0,
                                });
                            }
                        }
                    });
            });

            // 2. GB/T 29465-2023 表 5 浮头外头盖法兰
            let cover_hit =
                pv_standards::find_gb29465_cover_flange(current_pn_bar, current_dn_mm);
            let cover_sel = cover_hit.map_or_else(
                || {
                    format!(
                        "选择 GB/T 29465 表 5 外头盖法兰（共 {} 条）",
                        GB29465_COVER_FLANGE_STANDARDS.len()
                    )
                },
                |r| {
                    format!(
                        "GB/T 29465 表5 PN{} DN{} (D={:.0})",
                        r.pn_bar, r.dn_mm, r.flange_od_mm
                    )
                },
            );
            ui.horizontal(|ui| {
                ui.label(RichText::new("外头盖法兰:").size(10.5));
                egui::ComboBox::from_id_salt("hx_gb29465_cover_cb")
                    .selected_text(cover_sel)
                    .width(245.0)
                    .show_ui(ui, |ui| {
                        for r in GB29465_COVER_FLANGE_STANDARDS {
                            let is_cur = r.pn_bar == current_pn_bar && r.dn_mm == current_dn_mm;
                            let txt = format!(
                                "PN{} DN{} | D={:.0} K={:.0} C={:.0} H={:.0} {}×{}",
                                r.pn_bar,
                                r.dn_mm,
                                r.flange_od_mm,
                                r.bcd_mm,
                                r.flange_thk_mm,
                                r.total_height_mm,
                                r.bolt_count,
                                r.bolt_spec
                            );
                            if ui.selectable_label(is_cur, RichText::new(txt).size(10.3)).clicked() {
                                applied = Some(HxFlangeApplyPayload {
                                    label: format!(
                                        "GB/T 29465 外头盖法兰 PN{} DN{}",
                                        r.pn_bar, r.dn_mm
                                    ),
                                    di_mm: f64::from(r.dn_mm),
                                    do_mm: r.flange_od_mm,
                                    height_mm: r.total_height_mm,
                                    ring_thickness_mm: r.flange_thk_mm,
                                    neck_height_h2_mm: r.neck_height_mm,
                                    fillet_r_mm: r.neck_fillet_radius_mm,
                                    facing_d_mm: r.facing_diameters_mm[0],
                                    bolt_count: r.bolt_count,
                                    bolt_dia_mm: parse_bolt_spec_dia_mm(r.bolt_spec),
                                    pn_mpa: f64::from(r.pn_bar) / 10.0,
                                });
                            }
                        }
                    });
            });

            // 3. B 型对开勾圈参考选型
            let hook_hit = pv_standards::find_floating_head_hook_ring(current_pn_bar, current_dn_mm);
            let hook_sel = hook_hit.map_or_else(
                || {
                    format!(
                        "选择 B 型对开勾圈（共 {} 条）",
                        FLOATING_HEAD_HOOK_RING_STANDARDS.len()
                    )
                },
                |r| {
                    format!(
                        "B型勾圈 PN{} DN{} (外径{:.0}×厚{:.0})",
                        r.pn_bar, r.shell_dn_mm, r.hook_ring_od_mm, r.hook_ring_thk_mm
                    )
                },
            );
            ui.horizontal(|ui| {
                ui.label(RichText::new("B 型对开勾圈:").size(10.5));
                egui::ComboBox::from_id_salt("hx_hook_ring_cb")
                    .selected_text(hook_sel)
                    .width(235.0)
                    .show_ui(ui, |ui| {
                        for r in FLOATING_HEAD_HOOK_RING_STANDARDS {
                            let is_cur =
                                r.pn_bar == current_pn_bar && r.shell_dn_mm == current_dn_mm;
                            let txt = format!(
                                "PN{} 壳DN{} | 浮管板Φ{:.0} 勾圈Φ{:.0}×{:.0} SR={:.0} {}×{}",
                                r.pn_bar,
                                r.shell_dn_mm,
                                r.floating_tubesheet_od_mm,
                                r.hook_ring_od_mm,
                                r.hook_ring_thk_mm,
                                r.crown_radius_sr_mm,
                                r.bolt_count,
                                r.bolt_spec
                            );
                            if ui.selectable_label(is_cur, RichText::new(txt).size(10.3)).clicked() {
                                applied = Some(HxFlangeApplyPayload {
                                    label: format!("B型对开勾圈 PN{} DN{}", r.pn_bar, r.shell_dn_mm),
                                    di_mm: r.floating_tubesheet_od_mm,
                                    do_mm: r.hook_ring_od_mm,
                                    height_mm: r.hook_ring_thk_mm,
                                    ring_thickness_mm: r.hook_ring_thk_mm,
                                    neck_height_h2_mm: 0.0,
                                    fillet_r_mm: 4.0,
                                    facing_d_mm: r.bcd_mm - 20.0,
                                    bolt_count: r.bolt_count,
                                    bolt_dia_mm: parse_bolt_spec_dia_mm(r.bolt_spec),
                                    pn_mpa: f64::from(r.pn_bar) / 10.0,
                                });
                            }
                        }
                    });
            });
            if let Some(h) = hook_hit {
                Frame::new()
                    .fill(Color32::from_rgb(240, 248, 255))
                    .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                    .corner_radius(CornerRadius::same(2))
                    .inner_margin(Margin::symmetric(6, 3))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new(format!(
                                "✓ {}：浮头管板 Φ{:.0} / 勾圈 Φ{:.0}×{:.0} / 球冠 SR={:.0} / BCD={:.0} / {}×{}",
                                h.standard,
                                h.floating_tubesheet_od_mm,
                                h.hook_ring_od_mm,
                                h.hook_ring_thk_mm,
                                h.crown_radius_sr_mm,
                                h.bcd_mm,
                                h.bolt_count,
                                h.bolt_spec
                            ))
                            .size(10.0)
                            .color(theme::ACCENT_DARK),
                        );
                    });
            }
        });
    applied
}
