//! 核心结构附属件三段式参数对话框（接管、人孔、鞍座、耳座、加强圈、平台、梯子、球罐支柱、预焊件、螺旋破风板）

use super::*;
use std::sync::Mutex;

/// 高惠 PV「沿用上次数据」记忆结构（跨弹窗打开保留最近一次提交的管口工艺与分材配置）
#[derive(Debug, Clone)]
struct LastNozzleRecall {
    material: String,
    dn_mm: f64,
    wall_thickness_mm: f64,
    pn_mpa: f64,
    has_repad: bool,
    flange_standard: FlangeStandard,
    flange_type: FlangeType,
    class_rating: u32,
    facing: String,
    flange_material: String,
    repad_material: String,
    internal_projection_mm: f64,
    eccentricity_mm: f64,
    has_blind_flange: bool,
    has_elbow: bool,
}

static LAST_NOZZLE_RECALL: Mutex<Option<LastNozzleRecall>> = Mutex::new(None);

/// 高惠管法兰/人孔 4 页签弹窗的瞬态 UI 状态（仅保留页签索引与 H1↔L1 临时换算值，其余业务字段已全部持久化至 pv-model::NozzleFlangeSpec）
#[derive(Debug, Clone)]
struct NozzleDialogUiState {
    /// 0=法兰和接管, 1=几何定位/弯头, 2=配对法兰盖, 3=人孔/手孔
    tab: usize,
    manhole_h1_mm: f64,
}

impl Default for NozzleDialogUiState {
    fn default() -> Self {
        Self {
            tab: 0,
            manhole_h1_mm: 250.0,
        }
    }
}

#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_attachment_dialog(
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
        ActiveDialog::Nozzle {
            edit_id,
            name,
            material,
            dn_mm,
            projection_mm,
            wall_thickness_mm,
            axial_offset_mm,
            from_end,
            angle_deg,
            has_repad,
            pn_mpa,
            is_manhole,
            flange_standard,
            flange_type,
            class_rating,
            facing,
            flange_material,
            repad_material,
            internal_projection_mm,
            eccentricity_mm,
            has_blind_flange,
            has_elbow,
            service_purpose,
            reinforce_type,
            tilt_angle_deg,
            elbow_radius_kind,
            elbow_orient_deg,
            manhole_open_dir,
        } => {
            #[allow(deprecated)]
            let noz_ui_id = egui::Id::new("pv_nozzle_4tab_gh_ui");
            let mut noz_ui: NozzleDialogUiState =
                ctx.data_mut(|d| d.get_temp::<NozzleDialogUiState>(noz_ui_id)).unwrap_or_default();
            let title = if *is_manhole {
                "法兰人孔 — HG/T 21515~21528（高惠 4 页签参数设置）"
            } else {
                "工艺接管 / 管法兰 — HG/T 20592 / 20615 / 20623（高惠 4 页签配置）"
            };
            let pctx = resolve_parent_context(app, *edit_id);
            let parent_r_out = pctx
                .as_ref()
                .map(|p| {
                    let thk = app
                        .engine
                        .current()
                        .and_then(|t| t.doc.find_main(p.parent_id))
                        .map(|m| match m.kind {
                            MainComponentKind::Cylinder { thickness_mm, .. }
                            | MainComponentKind::EllipticalHead { thickness_mm, .. }
                            | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
                            | MainComponentKind::Skirt { thickness_mm, .. }
                            | MainComponentKind::Cone { thickness_mm, .. } => thickness_mm,
                            _ => 0.0,
                        })
                        .unwrap_or(0.0);
                    p.parent_di_mm * 0.5 + thk
                })
                .unwrap_or(0.0);
            let is_class_std = !matches!(flange_standard, FlangeStandard::Hgt20592_2009);
            let query_pressure = if is_class_std {
                *class_rating as f64
            } else {
                *pn_mpa * 10.0
            };
            let std_flg = if *pn_mpa > 0.0 || is_class_std {
                StandardsCatalog::find_flange(
                    *flange_standard,
                    *flange_type,
                    query_pressure,
                    *dn_mm,
                )
            } else {
                None
            };
            let blind_flg = if *has_blind_flange && (*pn_mpa > 0.0 || is_class_std) {
                StandardsCatalog::find_flange(
                    *flange_standard,
                    FlangeType::Blind,
                    query_pressure,
                    *dn_mm,
                )
            } else {
                None
            };

            egui::Window::new(title)
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 775.0, 580.0))
                .show(ctx, |ui| {
                    // 顶部母壳上下文 + 无法兰一键切换 + 沿用上次数据
                    ui.horizontal_wrapped(|ui| {
                        render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                        let mut no_flange = *pn_mpa <= 0.0 && !is_class_std;
                        if ui
                            .checkbox(&mut no_flange, "无法兰")
                            .on_hover_text("勾选后按无焊法兰直管套管建模 (PN=0)")
                            .changed()
                        {
                            if no_flange {
                                *flange_standard = FlangeStandard::Hgt20592_2009;
                                *pn_mpa = 0.0;
                                *has_blind_flange = false;
                            } else {
                                *pn_mpa = 1.6;
                            }
                        }
                        if edit_id.is_none()
                            && let Ok(guard) = LAST_NOZZLE_RECALL.lock()
                            && let Some(last) = guard.as_ref()
                            && ui
                                .small_button("沿用上次数据")
                                .on_hover_text("回填上一次提交接管的 DN/PN/壁厚/法兰标准与分材配置")
                                .clicked()
                        {
                            *material = last.material.clone();
                            *dn_mm = last.dn_mm;
                            *wall_thickness_mm = last.wall_thickness_mm;
                            *pn_mpa = last.pn_mpa;
                            *has_repad = last.has_repad;
                            *flange_standard = last.flange_standard;
                            *flange_type = last.flange_type;
                            *class_rating = last.class_rating;
                            *facing = last.facing.clone();
                            *flange_material = last.flange_material.clone();
                            *repad_material = last.repad_material.clone();
                            *internal_projection_mm = last.internal_projection_mm;
                            *eccentricity_mm = last.eccentricity_mm;
                            *has_blind_flange = last.has_blind_flange;
                            *has_elbow = last.has_elbow;
                        }
                    });
                    ui.add_space(4.0);

                    // 高惠 4 页签栏
                    gh_tab_bar(
                        ui,
                        &mut noz_ui.tab,
                        &["法兰和接管", "几何定位/弯头", "配对法兰盖", "人孔/手孔"],
                    );

                    ui.horizontal(|ui| {
                        // 左侧主配置区（按页签切换）
                        ui.vertical(|ui| {
                            ui.set_width(495.0);
                            match noz_ui.tab {
                                0 => {
                                    gh_group_box(ui, "基本位号、用途与接管规格", |ui| {
                                        Grid::new("noz_tab0_base").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                            ui.label("位号 / 用途:");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::TextEdit::singleline(name).desired_width(115.0));
                                                egui::ComboBox::from_id_salt("noz_purpose_cb")
                                                    .selected_text(if service_purpose.is_empty() {
                                                        "管口用途..."
                                                    } else {
                                                        service_purpose.as_str()
                                                    })
                                                    .width(100.0)
                                                    .show_ui(ui, |ui| {
                                                        for p in [
                                                            "物料入口",
                                                            "物料出口",
                                                            "气相出口",
                                                            "排净口",
                                                            "放空口",
                                                            "压力表口",
                                                            "温度计口",
                                                            "液位计口",
                                                            "人孔",
                                                            "安全阀口",
                                                        ] {
                                                            if ui.selectable_label(service_purpose == p, p).clicked() {
                                                                *service_purpose = p.to_string();
                                                                let base = name.split('(').next().unwrap_or(name).trim();
                                                                *name = format!("{base}({p})");
                                                                if p == "人孔" {
                                                                    *is_manhole = true;
                                                                }
                                                            }
                                                        }
                                                    });
                                                ui.checkbox(is_manhole, "人孔");
                                            });
                                            ui.end_row();
                                            ui.label("接管材料:");
                                            material_picker_ui(ui, "noz_mat", material, shell_mat.as_deref(), 145.0);
                                            ui.end_row();
                                            ui.label("公称直径 DN:");
                                            ui.horizontal_wrapped(|ui| {
                                                ui.add(egui::DragValue::new(dn_mm).range(15.0..=1600.0).speed(10.0));
                                                for d in [50.0, 80.0, 100.0, 150.0, 200.0, 300.0, 450.0, 500.0] {
                                                    let active = (*dn_mm - d).abs() < 1.0;
                                                    if ui.selectable_label(active, format!("{d:.0}")).clicked() {
                                                        *dn_mm = d;
                                                        if d >= 450.0 {
                                                            *has_repad = true;
                                                        }
                                                    }
                                                }
                                            });
                                            ui.end_row();
                                            ui.label("接管壁厚 δ:");
                                            ui.horizontal_wrapped(|ui| {
                                                ui.add(egui::DragValue::new(wall_thickness_mm).range(3.0..=60.0).speed(0.5).suffix("mm"));
                                                if let Some(sch) = pv_engine::lookup_pipe_schedule(dn_mm.round() as u32) {
                                                    ui.menu_button("SCH>>", |ui| {
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "DN{} 外径 Ia={:.1} / Ib={:.1}",
                                                                sch.dn_mm, sch.od_ia_mm, sch.od_ib_mm
                                                            ))
                                                            .size(10.5)
                                                            .strong(),
                                                        );
                                                        for (slbl, wt) in [
                                                            ("SCH20", sch.sch20_mm),
                                                            ("SCH40 / STD", sch.sch40_mm),
                                                            ("SCH80 / XS", sch.sch80_mm),
                                                            ("SCH160", sch.sch160_mm),
                                                        ] {
                                                            if ui.button(format!("{slbl}: {wt:.2} mm")).clicked() {
                                                                *wall_thickness_mm = wt.ceil().max(3.0);
                                                                ui.close();
                                                            }
                                                        }
                                                    });
                                                }
                                                if ui.small_button("同步推荐壁厚").clicked() {
                                                    *wall_thickness_mm = recommended_nozzle_wall_mm(*dn_mm);
                                                }
                                            });
                                            ui.end_row();
                                        });
                                    });
                                    ui.add_space(4.0);
                                    gh_group_box(ui, "管法兰标准、压力等级与密封面", |ui| {
                                        Grid::new("noz_tab0_flg").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                            ui.label("法兰标准 / 型式:");
                                            ui.horizontal(|ui| {
                                                egui::ComboBox::from_id_salt("noz_flange_std_cb")
                                                    .selected_text(flange_standard_label(*flange_standard))
                                                    .width(170.0)
                                                    .show_ui(ui, |ui| {
                                                        for std in [
                                                            FlangeStandard::Hgt20592_2009,
                                                            FlangeStandard::Hgt20615_2009,
                                                            FlangeStandard::Hgt20623A_2009,
                                                            FlangeStandard::Hgt20623B_2009,
                                                        ] {
                                                            if ui
                                                                .selectable_value(
                                                                    flange_standard,
                                                                    std,
                                                                    flange_standard_label(std),
                                                                )
                                                                .changed()
                                                            {
                                                                let allowed = flange_types_for_standard(std);
                                                                if !allowed.contains(flange_type) {
                                                                    *flange_type = FlangeType::WeldNeck;
                                                                }
                                                                if !matches!(std, FlangeStandard::Hgt20592_2009) {
                                                                    *pn_mpa = class_to_pn_mpa(*class_rating);
                                                                }
                                                            }
                                                        }
                                                    });
                                                let allowed_types = flange_types_for_standard(*flange_standard);
                                                egui::ComboBox::from_id_salt("noz_flange_type_cb")
                                                    .selected_text(flange_type_label(*flange_type))
                                                    .width(128.0)
                                                    .show_ui(ui, |ui| {
                                                        for &ft in allowed_types {
                                                            ui.selectable_value(
                                                                flange_type,
                                                                ft,
                                                                flange_type_label(ft),
                                                            );
                                                        }
                                                    });
                                            });
                                            ui.end_row();
                                            if is_class_std {
                                                ui.label("Class / 等效PN:");
                                                ui.horizontal_wrapped(|ui| {
                                                    for c in [150_u32, 300, 600, 900, 1500] {
                                                        if ui.selectable_label(*class_rating == c, format!("CL{c}")).clicked() {
                                                            *class_rating = c;
                                                            *pn_mpa = class_to_pn_mpa(c);
                                                        }
                                                    }
                                                    ui.add(egui::DragValue::new(pn_mpa).range(0.0..=42.0).speed(0.1).suffix("MPa"));
                                                });
                                                ui.end_row();
                                            } else {
                                                ui.label("公称压力 PN:");
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.add(egui::DragValue::new(pn_mpa).range(0.0..=25.0).speed(0.1).suffix("MPa"));
                                                    for (lbl, p) in [("无", 0.0), ("0.6", 0.6), ("1.0", 1.0), ("1.6", 1.6), ("2.5", 2.5), ("4.0", 4.0)] {
                                                        if ui.selectable_label((*pn_mpa - p).abs() < 0.02, lbl).clicked() {
                                                            *pn_mpa = p;
                                                        }
                                                    }
                                                });
                                                ui.end_row();
                                            }
                                            ui.label("密封面 / 法兰材料:");
                                            ui.horizontal(|ui| {
                                                egui::ComboBox::from_id_salt("noz_facing_cb")
                                                    .selected_text(flange_facing_label(facing))
                                                    .width(105.0)
                                                    .show_ui(ui, |ui| {
                                                        for (code, lbl) in [
                                                            ("RF", "RF 突面"),
                                                            ("MFM", "MFM 凹凸面"),
                                                            ("TG", "TG 榫槽面"),
                                                            ("RJ", "RJ 环连接面"),
                                                            ("FF", "FF 全平面"),
                                                        ] {
                                                            if ui.selectable_label(facing == code, lbl).clicked() {
                                                                *facing = code.to_string();
                                                            }
                                                        }
                                                    });
                                                material_picker_ui(ui, "noz_flg_mat", flange_material, shell_mat.as_deref(), 105.0);
                                            });
                                            ui.end_row();
                                        });
                                    });
                                    ui.add_space(4.0);
                                    gh_group_box(ui, "开孔补强型式与分材（NB/T 11025-2022）", |ui| {
                                        let mut cur_mode: u8 = if *has_repad {
                                            if reinforce_type == "整体锻管" { 2 } else { 1 }
                                        } else {
                                            0
                                        };
                                        ui.horizontal(|ui| {
                                            ui.label("补强型式:");
                                            if ui.radio_value(&mut cur_mode, 0, "无补强").clicked() {
                                                *has_repad = false;
                                                reinforce_type.clear();
                                            }
                                            if ui.radio_value(&mut cur_mode, 1, "补强圈").clicked() {
                                                *has_repad = true;
                                                *reinforce_type = "补强圈".to_string();
                                            }
                                            if ui.radio_value(&mut cur_mode, 2, "整体锻管").clicked() {
                                                *has_repad = true;
                                                *reinforce_type = "整体锻管".to_string();
                                            }
                                            ui.label("材料:");
                                            material_picker_ui(ui, "noz_rp_mat", repad_material, shell_mat.as_deref(), 82.0);
                                        });
                                        if *has_repad
                                            && let Some(rp) = find_reinforcing_pad(dn_mm.round() as u32)
                                        {
                                            ui.label(
                                                RichText::new(format!(
                                                    "✓ {}：内径 d1={:.0} / 外径 D2={:.0} / 推荐厚 δn={:.0} / 检漏孔 {} / 单重 {:.1}kg",
                                                    rp.standard,
                                                    rp.pad_id_mm,
                                                    rp.pad_od_mm,
                                                    rp.typical_thk_mm,
                                                    rp.telltale_hole,
                                                    rp.mass_kg,
                                                ))
                                                .size(10.5)
                                                .color(theme::WORKSHOP_GREEN),
                                            );
                                        }
                                    });
                                }
                                1 => {
                                    gh_group_box(ui, "接管几何定位（轴向 / 方位 / 外伸 / 内伸 / 偏心）", |ui| {
                                        Grid::new("noz_tab1_geo").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                            let p_len = pctx.as_ref().map(|p| p.parent_length_mm).unwrap_or(0.0);
                                            ui.label("轴向定位基准:");
                                            ui.horizontal(|ui| {
                                                if p_len > 1.0 {
                                                    if ui.selectable_label(!*from_end, "起始端(+)").clicked() {
                                                        *from_end = false;
                                                    }
                                                    if ui.selectable_label(*from_end, "终止端(-)").clicked() {
                                                        *from_end = true;
                                                    }
                                                }
                                                if *from_end && p_len > 1.0 {
                                                    let mut dist_end = (p_len - *axial_offset_mm).max(0.0);
                                                    if ui.add(egui::DragValue::new(&mut dist_end).range(0.0..=p_len).speed(20.0).suffix("mm")).changed() {
                                                        *axial_offset_mm = (p_len - dist_end).clamp(0.0, p_len);
                                                    }
                                                    ui.label(RichText::new(format!("(距起点 {:.0})", *axial_offset_mm)).size(10.0).color(theme::TEXT_MUTED));
                                                } else {
                                                    ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=30000.0).speed(20.0).suffix("mm"));
                                                    if p_len > 1.0 {
                                                        ui.label(RichText::new(format!("(距终点 {:.0})", (p_len - *axial_offset_mm).max(0.0))).size(10.0).color(theme::TEXT_MUTED));
                                                    }
                                                    // 高惠「减去上一主构件长度」：先按图纸填写距设备起点的绝对距离，
                                                    // 再一键扣除本主构件之前各主构件的累计长度，换算为相对父件的轴向位置
                                                    let upstream_len = pctx.as_ref().map_or(0.0, |p| p.start_el_mm);
                                                    if upstream_len > 1.0
                                                        && ui
                                                            .small_button("−上游长度")
                                                            .on_hover_text(format!(
                                                                "减去本主构件之前各主构件累计长度 {upstream_len:.0} mm（把距设备起点的绝对距离换算为相对父件的轴向位置）"
                                                            ))
                                                            .clicked()
                                                    {
                                                        *axial_offset_mm = (*axial_offset_mm - upstream_len).max(0.0);
                                                    }
                                                }
                                            });
                                            ui.end_row();
                                            ui.label("周向方位角 (°):");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                                                for a in [0.0, 90.0, 180.0, 270.0] {
                                                    if ui.small_button(format!("{a:.0}°")).clicked() {
                                                        *angle_deg = a;
                                                    }
                                                }
                                            });
                                            ui.end_row();
                                            ui.label("中心外伸 H / 净外伸 L1:");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::DragValue::new(projection_mm).range(150.0..=8000.0).speed(10.0).suffix("mm"));
                                                if parent_r_out > 10.0 {
                                                    ui.label("L1:");
                                                    let mut net_l1 = (*projection_mm - parent_r_out).max(50.0);
                                                    if ui
                                                        .add(egui::DragValue::new(&mut net_l1).range(50.0..=5000.0).speed(10.0).suffix("mm"))
                                                        .changed()
                                                    {
                                                        *projection_mm = parent_r_out + net_l1;
                                                    }
                                                }
                                                if ui
                                                    .small_button("★ 推荐外伸")
                                                    .on_hover_text("按 HG/T 20583 与螺柱/扳手装配包络自动计算最小推荐外伸")
                                                    .clicked()
                                                {
                                                    *projection_mm = recommended_center_projection_with_drc(
                                                        *dn_mm,
                                                        *pn_mpa,
                                                        parent_r_out,
                                                    );
                                                }
                                            });
                                            ui.end_row();
                                            ui.label("内伸长 L2 / 偏心距 E:");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::DragValue::new(internal_projection_mm).range(0.0..=3000.0).speed(10.0).suffix("mm"));
                                                ui.label("E:");
                                                ui.add(egui::DragValue::new(eccentricity_mm).range(-1500.0..=1500.0).speed(10.0).suffix("mm"));
                                            });
                                            ui.end_row();
                                            ui.label("与中心线夹角 α:");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::DragValue::new(tilt_angle_deg).range(30.0..=150.0).speed(1.0).suffix("°"));
                                                if ui.small_button("90°正交").clicked() {
                                                    *tilt_angle_deg = 90.0;
                                                }
                                            });
                                            ui.end_row();
                                        });
                                    });
                                    ui.add_space(4.0);
                                    gh_group_box(ui, "带 90° 弯头配置（GB/T 12459-2017 表 2 / 表 5）", |ui| {
                                        ui.checkbox(has_elbow, "配置 90° 对焊弯头（穿裙座/转向引出）");
                                        if *has_elbow {
                                            let std_elbow = pv_standards::find_elbow(dn_mm.round() as u32);
                                            let is_short = elbow_radius_kind.eq_ignore_ascii_case("SR");
                                            // 与 3D 内核、BOM 同源：弹窗显示的半径就是实际建模与计重的半径
                                            let bend_r =
                                                pv_standards::elbow_bend_radius_mm(*dn_mm, elbow_radius_kind.as_str());
                                            // 标准未作规定的规格（DN15 / DN20 短半径、DN600 以上短半径、表外 DN）
                                            // 按 D 倍数估算，界面如实标注
                                            let is_standard_radius =
                                                std_elbow.is_some_and(|e| !is_short || e.short_radius_a_mm > 0.0);
                                            let radius_note = if is_standard_radius {
                                                String::new()
                                            } else {
                                                "（标准未作规定，按 D 倍数估算）".to_owned()
                                            };
                                            Grid::new("noz_tab1_elbow").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                                ui.label("曲率半径型式:");
                                                ui.horizontal(|ui| {
                                                    if ui.radio(!is_short, "长半径 (1.5D)").clicked() {
                                                        *elbow_radius_kind = "LR".to_string();
                                                    }
                                                    if ui.radio(is_short, "短半径 (1.0D)").clicked() {
                                                        *elbow_radius_kind = "SR".to_string();
                                                    }
                                                    ui.label(
                                                        RichText::new(format!("R = A = {bend_r:.0} mm{radius_note}"))
                                                            .strong()
                                                            .color(theme::ACCENT_DARK),
                                                    );
                                                });
                                                ui.end_row();
                                                ui.label("弯头转向方位 U:");
                                                ui.horizontal(|ui| {
                                                    ui.add(egui::DragValue::new(elbow_orient_deg).range(0.0..=360.0).speed(15.0).suffix("°"));
                                                    for (lbl, u) in [("下0°", 0.0), ("右90°", 90.0), ("上180°", 180.0), ("左270°", 270.0)] {
                                                        if ui.small_button(lbl).clicked() {
                                                            *elbow_orient_deg = u;
                                                        }
                                                    }
                                                });
                                                ui.end_row();
                                            });
                                            if let Some(el) = std_elbow {
                                                // 标准不作规定的系列 / 规格在表里记为 0，界面显示为“—”而不是 Φ0
                                                let od_series_ii = if el.od_series_ii_mm > 0.0 {
                                                    format!("{:.0}", el.od_series_ii_mm)
                                                } else {
                                                    "—".to_owned()
                                                };
                                                let short_radius_a = if el.short_radius_a_mm > 0.0 {
                                                    format!("{}mm", el.short_radius_a_mm)
                                                } else {
                                                    "—（标准不作规定）".to_owned()
                                                };
                                                ui.label(
                                                    RichText::new(format!(
                                                        "✓ GB/T 12459-2017 DN{}：I系列 Φ{:.1} / II系列 Φ{} | 长半径 A={:.0}mm / 短半径 A={}",
                                                        el.dn_mm, el.od_series_i_mm, od_series_ii, el.long_radius_a_mm, short_radius_a
                                                    ))
                                                    .size(10.3)
                                                    .color(theme::WORKSHOP_GREEN),
                                                );
                                            }
                                        }
                                    });
                                }
                                2 => {
                                    gh_group_box(ui, "配对法兰盖（盲板 BL + 垫片 + 螺柱成套）", |ui| {
                                        ui.checkbox(has_blind_flange, "成套配置配对法兰盖 (BL) 含紧固件与垫片");
                                        ui.add_space(4.0);
                                        if *has_blind_flange {
                                            if let Some(bl) = blind_flg {
                                                let stud = StandardsCatalog::calc_nbt47027_stud(
                                                    bl.bolt_spec
                                                        .trim()
                                                        .trim_start_matches(['M', 'm'])
                                                        .chars()
                                                        .take_while(char::is_ascii_digit)
                                                        .collect::<String>()
                                                        .parse::<f64>()
                                                        .unwrap_or(16.0),
                                                    bl.flange_thickness,
                                                    3.0,
                                                    0.0,
                                                );
                                                gh_kv_chip(ui, "盲板标准", &format!("{} BL {} {}", flange_standard_label(*flange_standard), bl.pressure_str, facing), true);
                                                gh_kv_chip(ui, "盲板外径 D / 厚 C", &format!("D={:.0} mm  ×  C={:.0} mm", bl.flange_od, bl.flange_thickness), false);
                                                gh_kv_chip(ui, "配对紧固件", &format!("{} × {} (推荐螺柱长 L={:.0} mm)", bl.bolt_count, bl.bolt_spec, stud.standard_length_mm), false);
                                                if let Some(m) = bl.mass_kg {
                                                    gh_kv_chip(ui, "法兰盖单重", &format!("{m:.1} kg"), true);
                                                }
                                            } else {
                                                ui.label(
                                                    RichText::new("当前压力/口径未在标准库匹配盲板，建模将按配对法兰外径自动生成盲板实体")
                                                        .size(10.6)
                                                        .color(theme::TEXT_SECONDARY),
                                                );
                                            }
                                        } else {
                                            ui.label(
                                                RichText::new("未勾选配对法兰盖（工艺接管外接工艺管道时保持不勾选；备用口/盲口/人孔请勾选）")
                                                    .size(10.6)
                                                    .color(theme::TEXT_MUTED),
                                            );
                                        }
                                    });
                                }
                                _ => {
                                    gh_group_box(ui, "人孔 / 手孔成套配置（HG/T 21515~21528）", |ui| {
                                        ui.horizontal(|ui| {
                                            ui.checkbox(is_manhole, "按人孔/手孔成套标准件输出");
                                            if ui.small_button("自动带盲板与补强圈").clicked() {
                                                *is_manhole = true;
                                                *has_blind_flange = true;
                                                *has_repad = true;
                                                if *dn_mm < 400.0 {
                                                    *dn_mm = 450.0;
                                                }
                                            }
                                        });
                                        ui.add_space(4.0);
                                        Grid::new("noz_tab3_mh").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                            ui.label("国标人孔快选:");
                                            let cur_mh = find_manhole_handhole(false, dn_mm.round() as u32, *pn_mpa);
                                            egui::ComboBox::from_id_salt("noz_mh_std_cb")
                                                .selected_text(
                                                    cur_mh
                                                        .map(|m| format!("{} DN{} PN{:.1} (H={:.0})", m.standard, m.dn_mm, m.pn_mpa, m.total_height_mm))
                                                        .unwrap_or_else(|| "选择 HG/T 21515 人孔规格".to_string()),
                                                )
                                                .width(265.0)
                                                .show_ui(ui, |ui| {
                                                    for mh in MANHOLE_HANDHOLE_STANDARDS.iter().filter(|r| !r.is_handhole) {
                                                        let lbl = format!(
                                                            "{} {} DN{} PN{:.1} | 筒节Φ{:.0}×{:.0} | H={:.0} ({:.0}kg)",
                                                            mh.standard, mh.kind_label, mh.dn_mm, mh.pn_mpa, mh.neck_od_mm, mh.neck_thk_mm, mh.total_height_mm, mh.mass_kg
                                                        );
                                                        if ui.selectable_label(false, lbl).clicked() {
                                                            *is_manhole = true;
                                                            *dn_mm = f64::from(mh.dn_mm);
                                                            *wall_thickness_mm = mh.neck_thk_mm;
                                                            if mh.pn_mpa > 0.0 {
                                                                *pn_mpa = mh.pn_mpa;
                                                            }
                                                            noz_ui.manhole_h1_mm = mh.total_height_mm;
                                                            *projection_mm = if parent_r_out > 10.0 {
                                                                parent_r_out + mh.total_height_mm
                                                            } else {
                                                                mh.total_height_mm
                                                            };
                                                            *has_repad = true;
                                                            *has_blind_flange = true;
                                                        }
                                                    }
                                                });
                                            ui.end_row();
                                            ui.label("人孔高 H1 ↔ 外伸 L1:");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::DragValue::new(&mut noz_ui.manhole_h1_mm).range(120.0..=1200.0).speed(10.0).suffix("mm"));
                                                if ui.small_button("由H1算L1").clicked() {
                                                    *projection_mm = parent_r_out + noz_ui.manhole_h1_mm;
                                                }
                                                if ui.small_button("由L1算H1").clicked() {
                                                    noz_ui.manhole_h1_mm = (*projection_mm - parent_r_out).max(120.0);
                                                }
                                            });
                                            ui.end_row();
                                            ui.label("回转盖开盖方向:");
                                            ui.horizontal(|ui| {
                                                for dir in ["垂直左开", "垂直右开", "水平转臂"] {
                                                    if ui.radio(manhole_open_dir == dir, dir).clicked() {
                                                        *manhole_open_dir = dir.to_string();
                                                    }
                                                }
                                            });
                                            ui.end_row();
                                        });
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new("成套附件清单参考：回转盖吊环、转臂组件、定位销、垫圈、六角螺母、吊钩与支撑板")
                                                .size(10.4)
                                                .color(theme::TEXT_SECONDARY),
                                        );
                                    });
                                }
                            }
                        });

                        // 右侧固定列：高惠蓝色矢量尺寸图 + 标准法兰明细数据卡片
                        ui.vertical(|ui| {
                            ui.set_width(250.0);
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(248.0, 200.0), egui::Sense::hover());
                            diagrams::draw_nozzle_diagram(
                                ui.painter(),
                                rect,
                                name,
                                *dn_mm,
                                *projection_mm,
                                *angle_deg,
                                *has_repad,
                                *is_manhole,
                            );
                            ui.add_space(4.0);
                            gh_group_box(ui, "标准法兰明细数据", |ui| {
                                if let Some(flg) = std_flg {
                                    gh_kv_chip(ui, "标准/压力", &format!("{} {}", flg.pressure_str, facing), true);
                                    gh_kv_chip(ui, "外径 D / 孔圆 K", &format!("{:.0} / {:.0} mm", flg.flange_od, flg.bolt_circle), false);
                                    gh_kv_chip(ui, "螺栓孔 n-ΦL", &format!("{}-Φ{:.0} ({})", flg.bolt_count, flg.bolt_hole_dia, flg.bolt_spec), false);
                                    gh_kv_chip(ui, "厚 C / 总高 H", &format!("{:.0} / {:.0} mm", flg.flange_thickness, flg.total_height), false);
                                    gh_kv_chip(ui, "管外径 Ia", &format!("Φ{:.1} mm", flg.pipe_od), false);
                                    if let Some(rf_d) = flg.rf_diameter {
                                        gh_kv_chip(ui, "突面 d×f", &format!("Φ{rf_d:.0}×{:.0} mm", flg.rf_height.unwrap_or(2.0)), false);
                                    }
                                    if let Some(m) = flg.mass_kg {
                                        gh_kv_chip(ui, "法兰单重", &format!("{m:.1} kg"), true);
                                    }
                                    if ui.small_button("按标准同步外伸与壁厚").clicked() {
                                        *projection_mm = recommended_center_projection_with_drc(
                                            *dn_mm,
                                            *pn_mpa,
                                            parent_r_out,
                                        );
                                        *wall_thickness_mm = recommended_nozzle_wall_mm(*dn_mm);
                                    }
                                } else if *pn_mpa <= 0.0 && !is_class_std {
                                    ui.label(
                                        RichText::new("无法兰直管套管（PN=0，不计管法兰与紧固件）")
                                            .size(10.5)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                } else {
                                    ui.label(
                                        RichText::new(format!(
                                            "未收录 DN{:.0} / {}，请切换法兰型式或压力等级",
                                            *dn_mm,
                                            if is_class_std {
                                                format!("Class {}", *class_rating)
                                            } else {
                                                format!("PN{:.0}", *pn_mpa * 10.0)
                                            }
                                        ))
                                        .size(10.5)
                                        .color(Color32::from_rgb(180, 105, 20)),
                                    );
                                }
                            });
                        });
                    });

                    let btn_lbl = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn_lbl);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        if let Ok(mut guard) = LAST_NOZZLE_RECALL.lock() {
                            *guard = Some(LastNozzleRecall {
                                material: material.clone(),
                                dn_mm: *dn_mm,
                                wall_thickness_mm: *wall_thickness_mm,
                                pn_mpa: *pn_mpa,
                                has_repad: *has_repad,
                                flange_standard: *flange_standard,
                                flange_type: *flange_type,
                                class_rating: *class_rating,
                                facing: facing.clone(),
                                flange_material: flange_material.clone(),
                                repad_material: repad_material.clone(),
                                internal_projection_mm: *internal_projection_mm,
                                eccentricity_mm: *eccentricity_mm,
                                has_blind_flange: *has_blind_flange,
                                has_elbow: *has_elbow,
                            });
                        }
                        let kind = AttachmentKind::Nozzle {
                            dn_mm: *dn_mm,
                            projection_mm: *projection_mm,
                            wall_thickness_mm: *wall_thickness_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            has_repad: *has_repad,
                            pn_mpa: *pn_mpa,
                            is_manhole: *is_manhole,
                            flange_spec: flange_spec_from_dialog(
                                *flange_standard,
                                *flange_type,
                                *class_rating,
                                facing,
                                flange_material,
                                repad_material,
                                *internal_projection_mm,
                                *eccentricity_mm,
                                *has_blind_flange,
                                *has_elbow,
                                service_purpose,
                                reinforce_type,
                                *tilt_angle_deg,
                                elbow_radius_kind,
                                *elbow_orient_deg,
                                manhole_open_dir,
                            ),
                        };
                        if let Some(id) = *edit_id {
                            submit_cmd = Some(EngineCommand::UpdateAttachment {
                                node_id: id,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                            });
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
                            submit_cmd = Some(EngineCommand::AttachToMain {
                                parent_main_id: pid,
                                name: name.clone(),
                                material: material.clone(),
                                kind,
                                visual: PartVisual::rgb(46, 198, 92),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *name = next_incremented_tag(name);
                            *axial_offset_mm += 400.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
            ctx.data_mut(|d| d.insert_temp(noz_ui_id, noz_ui));
        }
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
            egui::Window::new("卧式容器鞍座 — NB/T 47065.1-2018 《容器支座 第1部分：鞍式支座》")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 725.0, 515.0))
                .show(ctx, |ui| {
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

                    // 顶部高惠选型控制栏：A/BI/BII + 固定端(F)/滑动端(S) + 腹板位置 + 一键推荐
                    Frame::new()
                        .fill(theme::SURFACE_SUBHEADER)
                        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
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
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(245.0, 200.0), egui::Sense::hover());
                            diagrams::draw_saddle_diagram(
                                ui.painter(),
                                rect,
                                parent_di,
                                *center_height_mm,
                                *wrap_angle_deg,
                                *width_mm,
                            );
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
                                    ui.label("轴向位置 / 中心高 H:");
                                    ui.horizontal(|ui| {
                                        ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0).suffix("mm"));
                                        ui.label("H:");
                                        ui.add(egui::DragValue::new(center_height_mm).range(400.0..=5000.0).speed(10.0).suffix("mm"));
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
                                        ui.add(egui::DragValue::new(width_mm).range(120.0..=600.0).suffix("mm"));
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
                            }
                        });
                    });

                    let btn_lbl = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn_lbl);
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
                        } else if let Some(pid) = pctx.as_ref().map(|p| p.parent_id).or_else(|| resolve_target_main_id(app)) {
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
                });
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
            let btn = if edit_id.is_some() { "应用更新" } else { "挂载到球壳" };
            egui::Window::new("球罐赤道支柱组 — GB/T 12337-2014 《钢制球形储罐》")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 645.0, 365.0))
                .show(ctx, |ui| {
                    let shell_di = pctx.as_ref().map(|p| p.parent_di_mm).unwrap_or(9200.0);
                    let col_thk = (*column_od_mm * 0.032).clamp(8.0, 24.0);
                    let rho = exact_gb150_material(material, col_thk, 20.0).density_kg_m3;
                    let area_m2 = std::f64::consts::PI
                        * (((*column_od_mm * 0.5).powi(2) - (*column_od_mm * 0.5 - col_thk).powi(2))
                            / 1_000_000.0);
                    let total_kg = area_m2 * (*drop_height_mm / 1000.0) * rho * f64::from(*count);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(375.0);
                            gh_group_box(ui, "支柱排布与截面参数", |ui| {
                                Grid::new("sphere_cols_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("支柱材料:");
                                        material_picker_ui(ui, "sphere_col_mat", material, shell_mat.as_deref(), 140.0);
                                        ui.end_row();
                                        ui.label("支柱数量(根):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(count).range(4..=24));
                                            for c in [6_u32, 8, 10, 12] {
                                                if ui.selectable_label(*count == c, format!("{c}")).clicked() {
                                                    *count = c;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("钢管外径 Do(mm):");
                                        ui.add(egui::DragValue::new(column_od_mm).range(150.0..=1200.0).speed(10.0));
                                        ui.end_row();
                                        ui.label("底端距球心高 H(mm):");
                                        ui.add(egui::DragValue::new(drop_height_mm).range(1500.0..=25000.0).speed(50.0));
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(230.0, 175.0), egui::Sense::hover());
                        let lines = vec![
                            format!("均布支柱: {count} 根"),
                            format!("钢管规格: Φ{column_od_mm:.0}×{col_thk:.0} mm"),
                            format!("距球心降高 H = {drop_height_mm:.0} mm"),
                            format!("球壳参考内径 Di = {shell_di:.0} mm"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "GB/T 12337 赤道支柱", &lines);
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(ui, "支柱汇总摘要", &[
                        ("单柱角距", format!("{:.1}°", 360.0 / f64::from((*count).max(1))), false),
                        ("估测壁厚", format!("{col_thk:.1} mm"), false),
                        ("支柱总重", format!("{total_kg:.0} kg"), true),
                    ]);
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    let can_confirm = gh_validation_banner(ui, &errors, &[]);
                    let act = dialog_footer_checked_ui(ui, edit_id.is_some(), false, btn, can_confirm);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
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
                });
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
            let btn = if edit_id.is_some() { "应用更新" } else { "挂载到壳体" };
            egui::Window::new("外壁预焊件组 — 周向均布或角度表达式批量布置")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 645.0, 420.0))
                .show(ctx, |ui| {
                    let clip_thk = 10.0_f64;
                    let rho = exact_gb150_material(material, clip_thk, 20.0).density_kg_m3;
                    let unit_kg = (*clip_width_mm / 1000.0) * (*clip_height_mm / 1000.0) * (clip_thk / 1000.0) * rho;
                    let total_kg = unit_kg * f64::from(eff_count);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(375.0);
                            gh_group_box(ui, "预焊件排布与尺寸参数", |ui| {
                                Grid::new("pre_weld_clip_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("预焊件材料:");
                                        material_picker_ui(ui, "pwc_mat", material, shell_mat.as_deref(), 140.0);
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
                                        .on_disabled_hover_text("已填写角度表达式，数量取表达式中的角度个数");
                                        ui.end_row();
                                        ui.label("布置纬度角(°):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(latitude_deg).range(-80.0..=80.0).speed(1.0));
                                            for (lbl, lat) in [("下带-35°", -35.0), ("赤道0°", 0.0), ("上带+35°", 35.0)] {
                                                if ui.selectable_label((*latitude_deg - lat).abs() < 0.5, lbl).clicked() {
                                                    *latitude_deg = lat;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("板宽 W × 板高 H(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(clip_width_mm).range(40.0..=800.0).speed(5.0));
                                            ui.label("×");
                                            ui.add(egui::DragValue::new(clip_height_mm).range(40.0..=800.0).speed(5.0));
                                        });
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(230.0, 200.0), egui::Sense::hover());
                        let layout_line = match &parsed {
                            Ok(v) if !v.is_empty() => format!("指定方位: {} 处", v.len()),
                            Ok(_) => format!("周向数量: {count} 件"),
                            Err(_) => "角度表达式格式待修正".to_string(),
                        };
                        let lines = vec![
                            layout_line,
                            format!("布置纬度角: {latitude_deg:.1}°"),
                            format!("单片尺寸: {clip_width_mm:.0} × {clip_height_mm:.0} mm"),
                            format!("组焊总重: {total_kg:.1} kg"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "外壁预焊件组", &lines);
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
                    gh_bottom_summary_bar(ui, "预焊件组摘要", &[
                        (spacing_or_expr.0, spacing_or_expr.1, false),
                        ("单件重", format!("{unit_kg:.2} kg"), false),
                        ("预焊件总重", format!("{total_kg:.1} kg"), true),
                    ]);
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    if let Err(e) = &parsed {
                        errors.push(format!("角度表达式：{e}"));
                    }
                    let can_confirm = gh_validation_banner(ui, &errors, &[]);
                    let act = dialog_footer_checked_ui(ui, edit_id.is_some(), false, btn, can_confirm);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose)
                        && let Ok(azimuths) = &parsed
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
                });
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
            let btn = if edit_id.is_some() { "应用更新" } else { "挂载到塔筒" };
            egui::Window::new("塔器防风振螺旋破风板 — NB/T 47041 《塔式容器》")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 680.0, 445.0))
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);
                    let shell_do = pctx.as_ref().map(|p| p.parent_di_mm + 24.0).unwrap_or(1600.0);
                    let turns = (*height_mm / (*pitch_mm).max(100.0)).max(0.1);
                    let helix_len_m = turns * ((std::f64::consts::PI * shell_do).hypot(*pitch_mm) / 1000.0);
                    let rho = exact_gb150_material(material, *thickness_mm, 20.0).density_kg_m3;
                    let total_kg = helix_len_m
                        * (*width_mm / 1000.0)
                        * (*thickness_mm / 1000.0)
                        * rho
                        * f64::from(*starts);

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(405.0);
                            gh_group_box(ui, "螺旋破风板几何参数", |ui| {
                                Grid::new("strake_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("名称:");
                                        ui.text_edit_singleline(name);
                                        ui.end_row();
                                        ui.label("材料:");
                                        material_picker_ui(ui, "strake_mat", material, shell_mat.as_deref(), 140.0);
                                        ui.end_row();
                                        ui.label("起始轴向偏移(mm):");
                                        ui.add(egui::DragValue::new(axial_start_mm).range(-10000.0..=50000.0).speed(50.0));
                                        ui.end_row();
                                        ui.label("覆罩总高 H / 螺距 P(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(height_mm).range(500.0..=30000.0).speed(100.0));
                                            ui.label("/");
                                            ui.add(egui::DragValue::new(pitch_mm).range(300.0..=15000.0).speed(100.0));
                                        });
                                        ui.end_row();
                                        ui.label("螺旋头数 / 起始角(°):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(starts).range(1..=6));
                                            ui.label("/");
                                            ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                                        });
                                        ui.end_row();
                                        ui.label("板宽 W × 板厚 δ(mm):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(width_mm).range(40.0..=600.0).speed(5.0));
                                            ui.label("×");
                                            ui.add(egui::DragValue::new(thickness_mm).range(4.0..=30.0).speed(0.5));
                                        });
                                        ui.end_row();
                                    });
                            });
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(235.0, 210.0), egui::Sense::hover());
                        let lines = vec![
                            format!("螺旋头数: {starts} 头 (间隔 {:.0}°)", 360.0 / f64::from((*starts).max(1))),
                            format!("覆罩总高 H = {height_mm:.0} mm"),
                            format!("螺距 P = {pitch_mm:.0} mm ({turns:.2} 圈)"),
                            format!("板幅: {width_mm:.0} × {thickness_mm:.1} mm"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "NB/T 47041 螺旋破风板", &lines);
                    });
                    ui.add_space(4.0);
                    gh_bottom_summary_bar(ui, "破风板计算摘要", &[
                        ("单条螺旋长", format!("{helix_len_m:.2} m"), false),
                        ("外伸/壳径比", format!("{:.3}", *width_mm / shell_do.max(1.0)), false),
                        ("估算总重", format!("{total_kg:.0} kg"), true),
                    ]);
                    let mut errors = Vec::new();
                    if name.trim().is_empty() {
                        errors.push("元件名称不能为空".to_string());
                    }
                    let can_confirm = gh_validation_banner(ui, &errors, &[]);
                    let act = dialog_footer_checked_ui(ui, edit_id.is_some(), false, btn, can_confirm);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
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
                });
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

/// 计算满足 HG/T 20583 与 SEC-15 动态螺柱/扳手装配包络的推荐中心轴外伸高度（mm）
fn recommended_center_projection_with_drc(dn_mm: f64, pn_mpa: f64, shell_r_out: f64) -> f64 {
    let hg_l1 = pv_engine::recommend_nozzle_projection_mm(dn_mm, pn_mpa, 0.0);
    if pn_mpa <= 0.0 {
        return (shell_r_out + hg_l1).ceil();
    }
    let pn_bar = pn_mpa * 10.0;
    let flg = StandardsCatalog::find_flange_20592_wn(pn_bar, dn_mm);
    let vessel_flg = if flg.is_none() {
        let pn_u = pn_bar.round().clamp(2.0, 420.0) as u32;
        let dn_u = dn_mm.round().max(0.0) as u32;
        StandardsCatalog::find_vessel_flange(VesselFlangeType::LongWeldNeck, pn_u, dn_u)
            .or_else(|| StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeBFlatWeld, pn_u, dn_u))
            .or_else(|| StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeAFlatWeld, pn_u, dn_u))
    } else {
        None
    };
    let flg_thk = flg
        .map(|f| f.flange_thickness)
        .or_else(|| vessel_flg.map(|vf| vf.thickness_c))
        .unwrap_or_else(|| (dn_mm * 0.11).clamp(22.0, 46.0));
    let bolt_dia: f64 = flg
        .and_then(|f| {
            let t = f.bolt_spec.trim();
            let body = t.strip_prefix('M').or_else(|| t.strip_prefix('m'))?;
            let digits: String = body.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u32>().ok()
        })
        .map(f64::from)
        .or_else(|| vessel_flg.map(|vf| (vf.bolt_hole_dia / 1.1).round().clamp(12.0, 80.0)))
        .unwrap_or(if dn_mm >= 600.0 {
            33.0
        } else if dn_mm >= 300.0 {
            24.0
        } else {
            16.0
        });
    let stud = StandardsCatalog::calc_nbt47027_stud(bolt_dia, flg_thk, 3.0, 0.0);
    let eff_d = f64::from(stud.bolt_dia_mm);
    let insertion = stud.standard_length_mm + 30.0;
    let nut_af = 1.5 * eff_d;
    let tool_env = if stud.bolt_dia_mm >= 30 || pn_mpa >= 6.3 {
        1.5 * nut_af + 20.0
    } else if stud.bolt_dia_mm >= 16 {
        2.5 * nut_af + 40.0
    } else {
        1.8 * nut_af
    };
    let drc_min = (shell_r_out + flg_thk + insertion.max(tool_env)).ceil();
    (shell_r_out + hg_l1).ceil().max(drc_min)
}
