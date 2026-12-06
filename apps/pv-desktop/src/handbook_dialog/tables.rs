//! 工程规范速查工具箱：标准件原表、GB/T 151 换热器公差、垫片 m/y、扳手空间、纳尔逊曲线、焊材/RAL 色卡与设计百问

use super::CodeHandbookState;
use egui::{Color32, CornerRadius, Frame, Grid, Margin, RichText, ScrollArea, Stroke};
use pv_standards::{
    ANCHOR_BOLT_SPECS, ASME_CLASS_FLANGE_STANDARDS, BRACKET_SUPPORT_STANDARDS,
    BREATHER_ARRESTOR_STANDARDS, CLASS_SPIRAL_GASKET_STANDARDS, DESIGN_QA_TABLE, ELBOW_45_SPECS,
    FLANGE_BOLT_SET_STANDARDS, FORGED_FITTING_SPECS, GASKET_MY_TABLE, GASKET_STANDARDS,
    GB151_TUBESHEET_HOLE_TOLERANCES, KAMMPROFILE_GASKET_STANDARDS, LEVEL_GAUGE_STANDARDS,
    LINING_FLANGE_SPECS, MANHOLE_HANDHOLE_STANDARDS, MEDIUM_HAZARD_TABLE, NELSON_CURVE_TABLE,
    PIPE_CAP_SPECS, RAL_PAINT_TABLE, REDUCER_SPECS, REINFORCING_PAD_STANDARDS,
    REINFORCING_PAD_THICKNESSES_MM, RING_JOINT_GASKET_STANDARDS, RUPTURE_DISC_STANDARDS,
    SAFETY_VALVE_STANDARDS, SMALL_ACCESSORY_STANDARDS, STRUCTURAL_SECTION_STANDARDS,
    StandardsCatalog, TANK_HATCH_STANDARDS, TEE_SPECS, TubeBundleGrade, VENT_HOLE_BOSS_SPECS,
    VESSEL_GASKET_STANDARDS, WELD_CONSUMABLE_TABLE, WRENCH_CLEARANCE_TABLE, recommend_nelson_steel,
};
use pv_ui_kit::theme;

pub(super) fn render_standard_tables_tab(ui: &mut egui::Ui, state: &mut CodeHandbookState) {
    ui.horizontal_wrapped(|ui| {
        for (idx, lbl) in [
            (0, "人孔/手孔 (HG/T 21515~21535)"),
            (1, "支承式支座 (NB/T 47065.4)"),
            (2, "补强圈 (NB/T 11025-2022)"),
            (3, "管法兰垫片 (HG/T 20610/20606)"),
            (4, "美标法兰 (HG/T 20615/ASME)"),
            (5, "设备法兰 (NB/T 47021~47023)"),
            (6, "对焊/锻制管件 (GB/T 12459/14383)"),
            (7, "紧固件/地脚螺栓 (HG/T 20613/GB/T 799)"),
            (8, "热轧型钢 (GB/T 706/11263)"),
            (9, "特种防腐衬里专用件"),
            (10, "液位计/安全泄放/呼吸阻火"),
            (11, "设备法兰垫片/小附件 (NB/T 47024~47026)"),
        ] {
            ui.selectable_value(&mut state.std_table_idx, idx, lbl);
        }
    });
    ui.add_space(6.0);
    ScrollArea::both()
        .max_height(330.0)
        .show(ui, |ui| match state.std_table_idx {
            0 => {
                Grid::new("hb_mh_grid")
                    .striped(true)
                    .num_columns(8)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        if !pv_standards::vessel_flange::VESSEL_FLANGE_TRANSCRIPTION_REVIEWED {
                            ui.label("NB/T 47021–47023 设备法兰表待原文逐格签核，当前不作为可选标准数据。");
                            return;
                        }
                        for h in [
                            "标准号",
                            "类型",
                            "DN",
                            "PN(MPa)",
                            "筒节外径×厚",
                            "法兰外径",
                            "螺栓",
                            "质量(kg)",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in MANHOLE_HANDHOLE_STANDARDS {
                            ui.label(r.standard);
                            ui.label(r.kind_label);
                            ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                            ui.label(if r.pn_mpa <= 0.0 {
                                "常压".to_string()
                            } else {
                                format!("{:.1}", r.pn_mpa)
                            });
                            ui.label(format!("Φ{:.0}×{:.0}", r.neck_od_mm, r.neck_thk_mm));
                            ui.label(format!("{:.0}", r.flange_od_mm));
                            ui.label(r.bolt_spec);
                            ui.label(format!("{:.1}", r.mass_kg));
                            ui.end_row();
                        }
                    });
            }
            1 => {
                Grid::new("hb_br_grid")
                    .striped(true)
                    .num_columns(8)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "标准号",
                            "型式/号",
                            "最大载荷(kN)",
                            "高度H",
                            "底板W×L",
                            "底板×筋板厚",
                            "地脚螺栓",
                            "单重(kg)",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in BRACKET_SUPPORT_STANDARDS {
                            ui.label(r.standard);
                            ui.label(
                                RichText::new(format!("{}型 #{}号", r.support_type, r.size_no))
                                    .strong(),
                            );
                            ui.label(format!("{:.0}", r.max_load_kn));
                            ui.label(format!("{:.0}", r.height_mm));
                            ui.label(format!("{:.0}×{:.0}", r.base_plate_w_mm, r.base_plate_l_mm));
                            ui.label(format!("{:.0}×{:.0}", r.base_thk_mm, r.web_thk_mm));
                            ui.label(r.anchor_bolt);
                            ui.label(format!("{:.1}", r.mass_kg));
                            ui.end_row();
                        }
                    });
            }
            2 => {
                Grid::new("hb_pad_grid")
                    .striped(true)
                    .num_columns(2 + REINFORCING_PAD_THICKNESSES_MM.len())
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        for h in ["标准号", "接管 DN", "补强圈外径 D2"] {
                            ui.label(RichText::new(h).strong());
                        }
                        for thickness in REINFORCING_PAD_THICKNESSES_MM {
                            ui.label(RichText::new(format!("δ={thickness} mm (kg)")).strong());
                        }
                        ui.end_row();
                        for r in REINFORCING_PAD_STANDARDS {
                            ui.label(r.standard);
                            ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                            ui.label(format!("{:.0}", r.pad_od_mm));
                            for mass in r.mass_by_thickness_kg {
                                ui.label(format!("{mass:.2}"));
                            }
                            ui.end_row();
                        }
                    });
            }
            3 => {
                Grid::new("hb_gasket_grid")
                    .striped(true)
                    .num_columns(8)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "标准号",
                            "垫片型式",
                            "DN",
                            "PN(bar)",
                            "内径d1",
                            "密封外径d2",
                            "外环d4/厚",
                            "单重(kg)",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in GASKET_STANDARDS {
                            ui.label(r.standard);
                            ui.label(r.gasket_type);
                            ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                            ui.label(format!("PN{}", r.pn_bar));
                            ui.label(format!("{:.0}", r.inner_dia_mm));
                            ui.label(format!("{:.0}", r.sealing_od_mm));
                            ui.label(format!(
                                "{:.0} / {:.1}mm",
                                r.outer_ring_od_mm, r.thickness_mm
                            ));
                            ui.label(format!("{:.2}", r.mass_kg));
                            ui.end_row();
                        }
                    });
            }
            4 => {
                Grid::new("hb_asme_flange_grid")
                    .striped(true)
                    .num_columns(9)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "标准号",
                            "磅级",
                            "NPS/DN",
                            "外径D",
                            "节圆K",
                            "孔数×孔径",
                            "美标螺柱",
                            "厚C/RF",
                            "单重(kg)",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in ASME_CLASS_FLANGE_STANDARDS {
                            ui.label(r.standard);
                            ui.label(RichText::new(format!("CL{}", r.class_rating)).strong());
                            ui.label(format!("{} (DN{})", r.nps_label, r.dn_mm));
                            ui.label(format!("{:.0}", r.flange_od_mm));
                            ui.label(format!("{:.1}", r.bcd_mm));
                            ui.label(format!("{}×Φ{:.1}", r.bolt_count, r.bolt_hole_mm));
                            ui.label(r.stud_spec);
                            ui.label(format!("{:.1}/{:.1}", r.flange_thk_mm, r.rf_od_mm));
                            ui.label(format!("{:.1}", r.mass_kg));
                            ui.end_row();
                        }
                    });
            }
            5 => {
                Grid::new("hb_vf_grid")
                    .striped(true)
                    .num_columns(10)
                    .spacing([10.0, 4.0])
                    .show(ui, |ui| {
                        for h in [
                            "标准号",
                            "代号",
                            "DN",
                            "公称压力",
                            "外径D",
                            "节圆K",
                            "螺栓数×孔径",
                            "厚C/总高H",
                            "密封面d",
                            "理论单重(kg)",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in StandardsCatalog::list_vessel_flanges() {
                            ui.label(r.standard);
                            ui.label(RichText::new(r.spec_key).strong());
                            ui.label(format!("DN{}", r.dn_mm));
                            ui.label(r.pn_label());
                            ui.label(format!("{:.0}", r.flange_od));
                            ui.label(format!("{:.0}", r.bolt_circle));
                            ui.label(format!("{}×Φ{:.0}", r.bolt_count, r.bolt_hole_dia));
                            ui.label(format!("{:.0} / {:.0}", r.thickness_c, r.total_height_h));
                            ui.label(format!("{:.0}", r.rf_dia_d));
                            ui.label(r.mass_kg("FF").map_or_else(|| "待核".to_string(), |kg| format!("{kg:.1}")));
                            ui.end_row();
                        }
                    });
            }
            6 => {
                ui.label(
                    RichText::new("一、45° 长半径弯头 (GB/T 12459-2025)")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_e45_grid")
                    .striped(true)
                    .num_columns(5)
                    .spacing([14.0, 3.0])
                    .show(ui, |ui| {
                        for h in ["DN", "A系列外径", "中心距B(mm)", "STD壁厚", "单重(kg)"]
                        {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in ELBOW_45_SPECS {
                            ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                            ui.label(format!("{:.1}", r.od_a_mm));
                            ui.label(format!("{:.1}", r.center_to_end_b_mm));
                            ui.label(format!("{:.1}", r.std_wall_mm));
                            ui.label(format!("{:.2}", r.unit_weight_kg));
                            ui.end_row();
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("二、等径/异径三通与大小头/管帽 (GB/T 12459-2025)")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_tee_red_grid")
                    .striped(true)
                    .num_columns(5)
                    .spacing([14.0, 3.0])
                    .show(ui, |ui| {
                        for h in ["品类", "规格", "结构尺寸(mm)", "单重(kg)", "执行标准"]
                        {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in TEE_SPECS {
                            ui.label("三通");
                            ui.label(
                                RichText::new(format!("DN{}×{}", r.run_dn_mm, r.branch_dn_mm))
                                    .strong(),
                            );
                            ui.label(format!(
                                "C={:.0} / M={:.0}",
                                r.run_center_to_end_c_mm, r.branch_center_to_end_m_mm
                            ));
                            ui.label(format!("{:.2}", r.unit_weight_kg));
                            ui.label(r.standard);
                            ui.end_row();
                        }
                        for r in REDUCER_SPECS {
                            ui.label("大小头");
                            ui.label(
                                RichText::new(format!("DN{}×{}", r.large_dn_mm, r.small_dn_mm))
                                    .strong(),
                            );
                            ui.label(format!("H={:.0}", r.length_h_mm));
                            ui.label(format!("{:.2}", r.unit_weight_kg));
                            ui.label(r.standard);
                            ui.end_row();
                        }
                        for r in PIPE_CAP_SPECS {
                            ui.label("对焊管帽");
                            ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                            ui.label(format!("Φ{:.1} E={:.0}", r.od_a_mm, r.length_e_mm));
                            ui.label(format!("{:.2}", r.unit_weight_kg));
                            ui.label(r.standard);
                            ui.end_row();
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("三、锻制半管接头 / 管箍 / 丝堵 (GB/T 14383-2021 Class 3000)")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_forged_fit_grid")
                    .striped(true)
                    .num_columns(6)
                    .spacing([12.0, 3.0])
                    .show(ui, |ui| {
                        for h in ["型式", "DN", "压力级", "外径D", "总长L", "单重(kg)"] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in FORGED_FITTING_SPECS {
                            ui.label(format!("{:?}", r.kind));
                            ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                            ui.label(format!("CL{}", r.class_rating));
                            ui.label(format!("{:.1}", r.outer_dia_mm));
                            ui.label(format!("{:.1}", r.length_mm));
                            ui.label(format!("{:.2}", r.unit_weight_kg));
                            ui.end_row();
                        }
                    });
            }
            7 => {
                ui.label(
                    RichText::new("一、管法兰成套紧固件 (HG/T 20613 / HG/T 20634-2009)")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_bolt_set_grid")
                    .striped(true)
                    .num_columns(7)
                    .spacing([12.0, 3.0])
                    .show(ui, |ui| {
                        for h in [
                            "体系/压力",
                            "DN",
                            "螺栓规格",
                            "数量",
                            "螺柱长L",
                            "单套/成套重(kg)",
                            "标准",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in FLANGE_BOLT_SET_STANDARDS {
                            ui.label(format!("{}{}", r.series, r.pressure_rating));
                            ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                            ui.label(r.bolt_size);
                            ui.label(format!("{}", r.bolt_count));
                            ui.label(format!("{:.0}", r.stud_length_mm));
                            ui.label(format!(
                                "{:.2} / {:.2}",
                                r.unit_set_weight_kg,
                                r.total_weight_kg()
                            ));
                            ui.label(r.standard);
                            ui.end_row();
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("二、地脚螺栓 (GB/T 799-2020)")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_anchor_grid")
                    .striped(true)
                    .num_columns(6)
                    .spacing([14.0, 3.0])
                    .show(ui, |ui| {
                        for h in [
                            "规格",
                            "推荐埋深L(mm)",
                            "有效截面积As(mm²)",
                            "底板孔径(mm)",
                            "参考单重(kg)",
                            "标准",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in ANCHOR_BOLT_SPECS {
                            ui.label(RichText::new(r.bolt_size).strong());
                            ui.label(format!("{:.0}", r.recommended_length_mm));
                            ui.label(format!("{:.0}", r.stress_area_mm2));
                            ui.label(format!("{:.0}", r.base_hole_dia_mm));
                            ui.label(format!("{:.2}", r.unit_weight_kg));
                            ui.label(r.standard);
                            ui.end_row();
                        }
                    });
            }
            8 => {
                Grid::new("hb_steel_sec_grid")
                    .striped(true)
                    .num_columns(8)
                    .spacing([12.0, 3.0])
                    .show(ui, |ui| {
                        for h in [
                            "型号",
                            "高h×宽b",
                            "腰厚×腿厚",
                            "截面积(cm²)",
                            "米重(kg/m)",
                            "Ix(cm⁴)",
                            "Wx(cm³)",
                            "标准",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in STRUCTURAL_SECTION_STANDARDS {
                            ui.label(
                                RichText::new(r.designation)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(format!("{:.0}×{:.0}", r.height_h_mm, r.width_b_mm));
                            ui.label(format!("{:.1}×{:.1}", r.web_thk_mm, r.flange_thk_mm));
                            ui.label(format!("{:.2}", r.area_cm2));
                            ui.label(format!("{:.2}", r.weight_kg_m));
                            ui.label(format!("{:.1}", r.ix_cm4));
                            ui.label(format!("{:.1}", r.wx_cm3));
                            ui.label(r.standard);
                            ui.end_row();
                        }
                    });
            }
            9 => {
                ui.label(
                    RichText::new("一、防腐衬里法兰翻边与螺栓加长 ΔL 规范")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_lining_flg_grid")
                    .striped(true)
                    .num_columns(7)
                    .spacing([12.0, 3.0])
                    .show(ui, |ui| {
                        for h in [
                            "DN",
                            "翻边外径",
                            "PTFE/PO/衬胶厚",
                            "螺栓加长ΔL",
                            "推荐垫片",
                            "翻边附重(kg)",
                            "备注",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in LINING_FLANGE_SPECS {
                            ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                            ui.label(format!("Φ{:.0}", r.flare_od_mm));
                            ui.label(format!(
                                "{:.1}/{:.1}/{:.1}mm",
                                r.ptfe_flare_thk_mm, r.po_flare_thk_mm, r.rubber_flare_thk_mm
                            ));
                            ui.label(
                                RichText::new(format!("+{:.0}mm", r.bolt_length_extra_mm))
                                    .strong()
                                    .color(Color32::from_rgb(16, 132, 58)),
                            );
                            ui.label(r.recommended_gasket);
                            ui.label(format!("{:.2}", r.flare_extra_weight_kg));
                            ui.label("翻边压覆 RF");
                            ui.end_row();
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("二、防腐衬里通气检漏孔（信号孔）工艺红线表")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_vent_grid")
                    .striped(true)
                    .num_columns(5)
                    .spacing([12.0, 3.0])
                    .show(ui, |ui| {
                        for h in ["衬里工艺", "允许开孔", "孔径/短管", "布孔规范", "单重(kg)"]
                        {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in VENT_HOLE_BOSS_SPECS {
                            ui.label(RichText::new(r.lining_code).strong());
                            let col = if r.vent_hole_allowed {
                                Color32::from_rgb(16, 132, 58)
                            } else {
                                Color32::from_rgb(198, 46, 46)
                            };
                            ui.label(
                                RichText::new(if r.vent_hole_allowed {
                                    "必须/允许"
                                } else {
                                    "严禁开孔"
                                })
                                .strong()
                                .color(col),
                            );
                            ui.label(format!("Φ{:.0} / {}", r.hole_dia_mm, r.boss_spec));
                            ui.label(r.spacing_rule);
                            ui.label(format!("{:.2}", r.unit_weight_kg));
                            ui.end_row();
                        }
                    });
            }
            10 => {
                ui.label(
                    RichText::new("一、液位计 (HG/T 21584 / 21588-2016)")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_lg_grid")
                    .striped(true)
                    .num_columns(6)
                    .spacing([12.0, 3.0])
                    .show(ui, |ui| {
                        for h in [
                            "型式",
                            "法兰DN",
                            "PN(bar)",
                            "中心距C(mm)",
                            "成套重(kg)",
                            "标准",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in LEVEL_GAUGE_STANDARDS {
                            ui.label(r.gauge_kind);
                            ui.label(format!("DN{}", r.flange_dn_mm));
                            ui.label(format!("PN{}", r.pn_bar));
                            ui.label(format!("{:.0}", r.center_distance_mm));
                            ui.label(format!("{:.1}", r.assembly_weight_kg));
                            ui.label(r.standard);
                            ui.end_row();
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("二、安全阀 (GB/T 12243-2021) 与爆破片 (GB/T 567.1-2012)")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_sv_rd_grid")
                    .striped(true)
                    .num_columns(6)
                    .spacing([12.0, 3.0])
                    .show(ui, |ui| {
                        for h in [
                            "品类",
                            "规格",
                            "PN(bar)",
                            "关键尺寸(mm)",
                            "单重(kg)",
                            "标准",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in SAFETY_VALVE_STANDARDS {
                            ui.label("弹簧安全阀");
                            ui.label(format!("DN{}×{}", r.inlet_dn_mm, r.outlet_dn_mm));
                            ui.label(format!("PN{}", r.pn_bar));
                            ui.label(format!(
                                "d0={:.0} H1={:.0} L1={:.0}",
                                r.orifice_dia_mm, r.inlet_to_center_mm, r.outlet_to_center_mm
                            ));
                            ui.label(format!("{:.1}", r.unit_weight_kg));
                            ui.label(r.standard);
                            ui.end_row();
                        }
                        for r in RUPTURE_DISC_STANDARDS {
                            ui.label("爆破片装置");
                            ui.label(format!("DN{}", r.dn_mm));
                            ui.label(format!("PN{}", r.pn_bar));
                            ui.label(format!("夹持器高H={:.0}", r.holder_height_mm));
                            ui.label(format!("{:.1}", r.assembly_weight_kg));
                            ui.label(r.standard);
                            ui.end_row();
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("三、呼吸阀/阻火器与储罐透光/量油/清扫孔")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_br_hatch_grid")
                    .striped(true)
                    .num_columns(5)
                    .spacing([12.0, 3.0])
                    .show(ui, |ui| {
                        for h in ["品类", "规格", "尺寸(mm)", "单重(kg)", "标准"] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in BREATHER_ARRESTOR_STANDARDS {
                            ui.label(r.device_kind);
                            ui.label(format!("DN{}", r.dn_mm));
                            ui.label(format!("Φ{:.0}×H{:.0}", r.outer_dia_mm, r.total_height_mm));
                            ui.label(format!("{:.1}", r.unit_weight_kg));
                            ui.label(r.standard);
                            ui.end_row();
                        }
                        for r in TANK_HATCH_STANDARDS {
                            ui.label(r.hatch_kind);
                            ui.label(r.nominal_size);
                            ui.label(format!("DN{}", r.dn_mm));
                            ui.label(format!("{:.1}", r.unit_weight_kg));
                            ui.label(r.standard);
                            ui.end_row();
                        }
                    });
            }
            _ => {
                ui.label(
                    RichText::new("一、设备法兰专用垫片 (NB/T 47024~47026-2012)")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_vg_grid")
                    .striped(true)
                    .num_columns(7)
                    .spacing([12.0, 3.0])
                    .show(ui, |ui| {
                        for h in [
                            "标准号",
                            "型式",
                            "DN",
                            "PN",
                            "内径×外径",
                            "厚度",
                            "适用法兰",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in VESSEL_GASKET_STANDARDS {
                            ui.label(r.standard);
                            ui.label(format!("{:?}", r.kind));
                            ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                            ui.label(if r.pn_bar == 2 { "PN2.5".to_string() } else { format!("PN{}", r.pn_bar) });
                            ui.label(format!("{:.0}×{:.0}", r.inner_dia_mm, r.outer_dia_mm));
                            ui.label(format!("{:.1}mm", r.thickness_mm));
                            ui.label(if r.type_a { "甲型平焊" } else { "乙型平焊 / 长颈对焊" });
                            ui.end_row();
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("二、美标 Class 缠绕式垫片 (HG/T 20631-2009 / ASME B16.20)")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_cls_spiral_grid")
                    .striped(true)
                    .num_columns(7)
                    .spacing([12.0, 3.0])
                    .show(ui, |ui| {
                        for h in [
                            "磅级",
                            "DN",
                            "内环d1",
                            "缠绕外径d3",
                            "外环d4",
                            "厚(mm)",
                            "单重(kg)",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in CLASS_SPIRAL_GASKET_STANDARDS {
                            ui.label(RichText::new(format!("CL{}", r.class_rating)).strong());
                            ui.label(format!("DN{}", r.dn_mm));
                            ui.label(format!("{:.1}", r.inner_ring_id_mm));
                            ui.label(format!("{:.1}", r.winding_od_mm));
                            ui.label(format!("{:.1}", r.outer_ring_od_mm));
                            ui.label(format!("{:.1}", r.thickness_mm));
                            ui.label(format!("{:.2}", r.unit_weight_kg));
                            ui.end_row();
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("三、金属齿形组合垫片 (HG/T 20611-2009)")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_kamm_grid")
                    .striped(true)
                    .num_columns(6)
                    .spacing([12.0, 3.0])
                    .show(ui, |ui| {
                        for h in [
                            "DN",
                            "PN(bar)",
                            "内径d1",
                            "外环d3",
                            "金属芯厚(mm)",
                            "单重(kg)",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in KAMMPROFILE_GASKET_STANDARDS {
                            ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                            ui.label(format!("PN{}", r.pn_bar));
                            ui.label(format!("{:.0}", r.inner_dia_mm));
                            ui.label(format!("{:.0}", r.outer_ring_od_mm));
                            ui.label(format!("{:.1}", r.core_thickness_mm));
                            ui.label(format!("{:.2}", r.unit_weight_kg));
                            ui.end_row();
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("四、RTJ 八角金属环垫 (HG/T 20612-2009 / ASME B16.20)")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_rtj_grid")
                    .striped(true)
                    .num_columns(7)
                    .spacing([12.0, 3.0])
                    .show(ui, |ui| {
                        for h in [
                            "环号",
                            "DN",
                            "适用磅级",
                            "节圆P(mm)",
                            "宽A(mm)",
                            "高H(mm)",
                            "单重(kg)",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in RING_JOINT_GASKET_STANDARDS {
                            ui.label(RichText::new(r.ring_number).strong());
                            ui.label(format!("DN{}", r.dn_mm));
                            ui.label(r.class_scope);
                            ui.label(format!("{:.2}", r.pitch_dia_mm));
                            ui.label(format!("{:.2}", r.width_a_mm));
                            ui.label(format!("{:.2}", r.height_h_mm));
                            ui.label(format!("{:.2}", r.unit_weight_kg));
                            ui.end_row();
                        }
                    });
                ui.add_space(6.0);
                ui.label(
                    RichText::new("五、容器常用小附件 (HG/T 20583 / SH/T 3098)")
                        .strong()
                        .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_small_acc_grid")
                    .striped(true)
                    .num_columns(6)
                    .spacing([12.0, 3.0])
                    .show(ui, |ui| {
                        for h in ["代号", "名称", "规格尺寸", "推荐材质", "单重(kg)", "标准"]
                        {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for r in SMALL_ACCESSORY_STANDARDS {
                            ui.label(RichText::new(r.code).strong());
                            ui.label(r.name);
                            ui.label(r.dimensions);
                            ui.label(r.default_material);
                            ui.label(format!("{:.3}", r.unit_weight_kg));
                            ui.label(r.standard);
                            ui.end_row();
                        }
                    });
            }
        });
}

pub(super) fn render_hx_tolerances_tab(ui: &mut egui::Ui) {
    ui.label(
        RichText::new("一、GB/T 151-2026 钢制管板管孔直径与允许偏差")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.add_space(4.0);
    ScrollArea::both().max_height(395.0).show(ui, |ui| {
        Grid::new("hb_hx_tol_grid")
            .striped(true)
            .num_columns(5)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                for h in [
                    "管束等级",
                    "原表",
                    "管外径 (mm)",
                    "管孔直径 (mm)",
                    "允许偏差 (mm)",
                ] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in GB151_TUBESHEET_HOLE_TOLERANCES {
                    let (grade, table) = match r.grade {
                        TubeBundleGrade::GradeTI => ("TI", "7-12"),
                        TubeBundleGrade::GradeI => ("I", "7-13"),
                        TubeBundleGrade::GradeII => ("II", "7-14"),
                    };
                    ui.label(RichText::new(grade).strong());
                    ui.label(table);
                    ui.label(format!("{:.0}", r.tube_od_mm));
                    ui.label(
                        RichText::new(format!("{:.2}", r.tubesheet_hole_dia_mm))
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    ui.label(format!(
                        "{:+.2} / {:+.2}",
                        r.tubesheet_hole_upper_tol_mm, r.tubesheet_hole_lower_tol_mm
                    ));
                    ui.end_row();
                }
            });

        ui.add_space(10.0);
        ui.label(
            RichText::new("二、TEMA Table RCB-7.41 管板管孔公差（标准配合 / 紧配合 / 96% / 4%）")
                .size(12.0)
                .strong()
                .color(theme::ACCENT_DARK),
        );
        ui.add_space(4.0);
        Grid::new("hb_tema_hole_grid")
            .striped(true)
            .num_columns(7)
            .spacing([14.0, 4.0])
            .show(ui, |ui| {
                for h in [
                    "管外径 d_o(mm)",
                    "标准配合孔",
                    "紧配合孔",
                    "上偏差(+)",
                    "下偏差(-)",
                    "96%超差上限",
                    "4%超差上限",
                ] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in pv_standards::TEMA_TUBESHEET_HOLE_TOLERANCES {
                    ui.label(RichText::new(format!("Φ{:.2}", r.tube_od_mm)).strong());
                    ui.label(
                        RichText::new(format!("{:.2}", r.standard_fit_hole_mm))
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    ui.label(format!("{:.2}", r.close_fit_hole_mm));
                    ui.label(format!("+{:.2}", r.upper_tol_mm));
                    ui.label(format!("-{:.2}", r.lower_tol_mm));
                    ui.label(format!("{:.2}", r.over_tol_96pct_mm));
                    ui.label(format!("{:.2}", r.over_tol_4pct_mm));
                    ui.end_row();
                }
            });

        ui.add_space(10.0);
        ui.label(
            RichText::new("三、GB/T 29465-2023 浮头外头盖侧配对法兰 & B 型对开钩圈参考系列")
                .size(12.0)
                .strong()
                .color(theme::ACCENT_DARK),
        );
        ui.add_space(4.0);
        Grid::new("hb_gb29465_sfl_grid")
            .striped(true)
            .num_columns(7)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                for h in [
                    "PN(bar)",
                    "壳体DN",
                    "外头盖DN",
                    "法兰外径D",
                    "节圆K",
                    "螺栓",
                    "厚C / 总高H",
                ] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in pv_standards::GB29465_SHELL_FLANGE_STANDARDS {
                    ui.label(format!("PN{}", r.pn_bar));
                    ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                    ui.label(match r.pair {
                        pv_standards::FloatingHeadFlangePair::Table5(dn) => format!("DN{dn}"),
                        pv_standards::FloatingHeadFlangePair::Nbt47023(dn) => {
                            format!("NB/T 47023 DN{dn}")
                        }
                        _ => "表 4 未注明".to_string(),
                    });
                    ui.label(format!("{:.0}", r.flange_od_mm));
                    ui.label(format!("{:.0}", r.bcd_mm));
                    ui.label(format!("{}×{}", r.bolt_count, r.bolt_spec));
                    ui.label(format!("{:.0} / {:.0}", r.flange_thk_mm, r.total_height_mm));
                    ui.end_row();
                }
            });
        ui.add_space(6.0);
        Grid::new("hb_hook_ring_grid")
            .striped(true)
            .num_columns(7)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                for h in [
                    "PN(bar)",
                    "壳体DN",
                    "浮头管板外径",
                    "钩圈外径",
                    "钩圈厚",
                    "球冠SR",
                    "钩圈螺栓",
                ] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in pv_standards::FLOATING_HEAD_HOOK_RING_STANDARDS {
                    ui.label(format!("PN{}", r.pn_bar));
                    ui.label(RichText::new(format!("DN{}", r.shell_dn_mm)).strong());
                    ui.label(format!("{:.0}", r.floating_tubesheet_od_mm));
                    ui.label(format!("{:.0}", r.hook_ring_od_mm));
                    ui.label(format!("{:.0}", r.hook_ring_thk_mm));
                    ui.label(format!("{:.0}", r.crown_radius_sr_mm));
                    ui.label(format!("{}×{}", r.bolt_count, r.bolt_spec));
                    ui.end_row();
                }
            });
    });
}

pub(super) fn render_gasket_my_tab(ui: &mut egui::Ui) {
    ui.label(
        RichText::new("GB/T 150.3-2024 法兰垫片系数 m 与最小设计压紧比压 y 速查")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.add_space(6.0);
    ScrollArea::both().max_height(390.0).show(ui, |ui| {
        Grid::new("hb_gasket_my_grid")
            .striped(true)
            .num_columns(7)
            .spacing([12.0, 5.0])
            .show(ui, |ui| {
                for h in [
                    "垫片型式",
                    "材料与标准",
                    "典型厚度(mm)",
                    "系数 m",
                    "比压 y(MPa)",
                    "最高温(℃)",
                    "推荐密封面",
                ] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in GASKET_MY_TABLE {
                    ui.label(RichText::new(r.gasket_name).strong());
                    ui.label(r.material_spec);
                    ui.label(r.thickness_range_mm);
                    ui.label(
                        RichText::new(format!("{:.2}", r.m_factor))
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    ui.label(
                        RichText::new(format!("{:.1}", r.y_mpa))
                            .strong()
                            .color(Color32::from_rgb(16, 132, 58)),
                    );
                    ui.label(format!("{:.0}", r.max_temp_c));
                    ui.label(r.facing_hint);
                    ui.end_row();
                }
            });
    });
}

pub(super) fn render_wrench_clearance_tab(ui: &mut egui::Ui) {
    ui.label(
        RichText::new("HG/T 20583-2020 螺栓扳手操作空间与最小螺栓中心距速查")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.add_space(6.0);
    ScrollArea::both().max_height(390.0).show(ui, |ui| {
        Grid::new("hb_wrench_grid")
            .striped(true)
            .num_columns(6)
            .spacing([16.0, 5.0])
            .show(ui, |ui| {
                for h in [
                    "螺栓规格",
                    "六角对边 S (mm)",
                    "至壁最小净距 C (mm)",
                    "最小中心距 P (mm)",
                    "常规套筒外径 (mm)",
                    "扳手回转半径 R (mm)",
                ] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in WRENCH_CLEARANCE_TABLE {
                    ui.label(
                        RichText::new(r.bolt_size)
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    ui.label(format!("{:.0}", r.across_flats_s_mm));
                    ui.label(RichText::new(format!("{:.0}", r.min_radial_c_mm)).strong());
                    ui.label(format!("{:.0}", r.min_pitch_p_mm));
                    ui.label(format!("{:.0}", r.socket_od_mm));
                    ui.label(format!("{:.0}", r.wrench_swing_r_mm));
                    ui.end_row();
                }
            });
    });
}

pub(super) fn render_nelson_and_hazard_tab(ui: &mut egui::Ui, state: &mut CodeHandbookState) {
    ui.label(
        RichText::new("一、API RP 941 纳尔逊曲线抗氢选材速查")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.horizontal_wrapped(|ui| {
        ui.label("操作温度 t (℃):");
        ui.add(
            egui::DragValue::new(&mut state.nelson_temp_c)
                .range(100.0..=600.0)
                .speed(5.0),
        );
        ui.label("氢分压 P_H2 (MPa):");
        ui.add(
            egui::DragValue::new(&mut state.nelson_h2_mpa)
                .range(0.1..=25.0)
                .speed(0.5),
        );
    });
    let rec = recommend_nelson_steel(state.nelson_temp_c, state.nelson_h2_mpa);
    let selected_grade = rec.map(|r| r.steel_grade);
    Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(1.0, theme::ACCENT_BLUE))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            let text = match rec {
                Some(rec) => format!(
                    "推荐抗氢钢种：{}（{}）",
                    rec.steel_grade, rec.typical_service
                ),
                None => "推荐抗氢钢种：无满足工况的收录钢种（超上限，待人工核定）".to_string(),
            };
            ui.label(
                RichText::new(text)
                    .size(11.5)
                    .strong()
                    .color(Color32::from_rgb(16, 132, 58)),
            );
        });
    ui.add_space(4.0);
    Grid::new("hb_nelson_grid")
        .striped(true)
        .num_columns(6)
        .spacing([12.0, 3.0])
        .show(ui, |ui| {
            for h in ["钢种", "≤1 MPa", "5 MPa", "10 MPa", "20 MPa", "典型工况"] {
                ui.label(RichText::new(h).strong());
            }
            ui.end_row();
            for r in NELSON_CURVE_TABLE {
                let hit = selected_grade == Some(r.steel_grade);
                let col = if hit {
                    Color32::from_rgb(16, 132, 58)
                } else {
                    theme::TEXT_PRIMARY
                };
                ui.label(RichText::new(r.steel_grade).color(col).strong());
                ui.label(format!("{:.0}℃", r.max_temp_c_at_1mpa));
                ui.label(format!("{:.0}℃", r.max_temp_c_at_5mpa));
                ui.label(format!("{:.0}℃", r.max_temp_c_at_10mpa));
                ui.label(format!("{:.0}℃", r.max_temp_c_at_20mpa));
                ui.label(r.typical_service);
                ui.end_row();
            }
        });

    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("二、TSG 21-2016 / HG/T 20660 常用介质危害分类")
                .size(12.0)
                .strong()
                .color(theme::ACCENT_DARK),
        );
        ui.add(
            egui::TextEdit::singleline(&mut state.hazard_query)
                .hint_text("搜索介质名称/化学式（如 液氨、H2S、苯、盐酸）...")
                .desired_width(240.0),
        );
    });
    let q = state.hazard_query.trim().to_lowercase();
    ScrollArea::vertical()
        .id_salt("hb_hazard_scroll")
        .max_height(155.0)
        .show(ui, |ui| {
            Grid::new("hb_hazard_grid")
                .striped(true)
                .num_columns(6)
                .spacing([10.0, 3.0])
                .show(ui, |ui| {
                    for h in [
                        "介质",
                        "化学式",
                        "TSG21分组",
                        "毒性危害",
                        "易燃易爆",
                        "工程选材与检验提示",
                    ] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for m in MEDIUM_HAZARD_TABLE {
                        if !q.is_empty()
                            && !m.medium_name.to_lowercase().contains(&q)
                            && !m.formula.to_lowercase().contains(&q)
                            && !m.tsg21_group.to_lowercase().contains(&q)
                            && !m.note.to_lowercase().contains(&q)
                        {
                            continue;
                        }
                        ui.label(RichText::new(m.medium_name).strong());
                        ui.label(m.formula);
                        let grp_col = if m.tsg21_group == "第一组" {
                            Color32::from_rgb(198, 46, 46)
                        } else {
                            theme::ACCENT_DARK
                        };
                        ui.label(RichText::new(m.tsg21_group).strong().color(grp_col));
                        ui.label(m.toxicity_level);
                        ui.label(if m.explosive { "是" } else { "否" });
                        ui.label(m.note);
                        ui.end_row();
                    }
                });
        });
}

pub(super) fn render_weld_and_ral_tab(ui: &mut egui::Ui) {
    ui.label(
        RichText::new("一、NB/T 47018 常用压力容器焊材推荐")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ScrollArea::both()
        .id_salt("hb_weld_scroll")
        .max_height(195.0)
        .show(ui, |ui| {
            Grid::new("hb_weld_grid")
                .striped(true)
                .num_columns(6)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    for h in [
                        "母材组合",
                        "焊条 (SMAW)",
                        "氩弧焊丝 (GTAW)",
                        "埋弧焊丝+焊剂 (SAW)",
                        "预热建议",
                        "热处理与工艺要点",
                    ] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for w in WELD_CONSUMABLE_TABLE {
                        ui.label(RichText::new(w.base_metal_pair).strong());
                        ui.label(RichText::new(w.smaw_electrode).color(theme::ACCENT_DARK));
                        ui.label(w.gtaw_wire);
                        ui.label(w.saw_wire_flux);
                        ui.label(w.preheat_temp_c);
                        ui.label(w.pwht_note);
                        ui.end_row();
                    }
                });
        });

    ui.add_space(8.0);
    ui.label(
        RichText::new("二、石化压力容器常用 RAL 油漆色卡")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ScrollArea::both()
        .id_salt("hb_ral_scroll")
        .max_height(175.0)
        .show(ui, |ui| {
            Grid::new("hb_ral_grid")
                .striped(true)
                .num_columns(4)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    for h in ["色卡预览", "RAL 色号", "中文色名", "压力容器典型涂装部位"]
                    {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for c in RAL_PAINT_TABLE {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(44.0, 16.0), egui::Sense::hover());
                        ui.painter().rect_filled(
                            rect,
                            CornerRadius::same(2),
                            Color32::from_rgb(c.rgb[0], c.rgb[1], c.rgb[2]),
                        );
                        ui.painter().rect_stroke(
                            rect,
                            CornerRadius::same(2),
                            Stroke::new(0.8, theme::BORDER_LIGHT),
                            egui::StrokeKind::Inside,
                        );
                        ui.label(RichText::new(c.ral_code).strong().color(theme::ACCENT_DARK));
                        ui.label(c.zh_name);
                        ui.label(c.typical_vessel_usage);
                        ui.end_row();
                    }
                });
        });
}

pub(super) fn render_design_qa_tab(ui: &mut egui::Ui, state: &mut CodeHandbookState) {
    ui.label(
        RichText::new("过程设备设计百问与审图避坑速查（依据 GB/T 150-2024 · TSG 21-2016 · GB/T 151 · HG/T 20583 · HG/T 21543）")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (val, lbl) in [
            ("", "全部"),
            ("壳体与封头", "壳体与封头"),
            ("开孔与人手孔", "开孔与人手孔"),
            ("支座与梯台", "支座与梯台"),
            ("法兰与换热器", "法兰与换热器"),
            ("检验与法规", "检验与法规"),
        ] {
            let selected = state.qa_category == val;
            if ui.selectable_label(selected, lbl).clicked() {
                state.qa_category = val.to_string();
            }
        }
        ui.separator();
        ui.add(
            egui::TextEdit::singleline(&mut state.qa_query)
                .hint_text("搜索关键词（如 人孔、复合板、错缝、鞍座、PWHT、信号孔）...")
                .desired_width(260.0),
        );
    });
    ui.add_space(6.0);

    let q = state.qa_query.trim().to_lowercase();
    let mut matched = 0_usize;
    ScrollArea::vertical()
        .id_salt("hb_design_qa_scroll")
        .max_height(385.0)
        .show(ui, |ui| {
            for item in DESIGN_QA_TABLE {
                if !state.qa_category.is_empty() && item.category != state.qa_category {
                    continue;
                }
                if !q.is_empty()
                    && !item.code.to_lowercase().contains(&q)
                    && !item.category.to_lowercase().contains(&q)
                    && !item.question.to_lowercase().contains(&q)
                    && !item.standard_basis.to_lowercase().contains(&q)
                    && !item.answer.to_lowercase().contains(&q)
                {
                    continue;
                }
                matched += 1;
                Frame::new()
                    .fill(theme::SURFACE_TOP)
                    .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(Margin::same(8))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(format!("[{}] {}", item.code, item.category))
                                    .size(10.8)
                                    .strong()
                                    .color(theme::ACCENT_DARK),
                            );
                            ui.label(
                                RichText::new(format!("依据：{}", item.standard_basis))
                                    .size(10.5)
                                    .color(Color32::from_rgb(16, 132, 58)),
                            );
                        });
                        ui.label(
                            RichText::new(format!("问：{}", item.question))
                                .size(11.8)
                                .strong()
                                .color(theme::TEXT_PRIMARY),
                        );
                        ui.label(
                            RichText::new(format!("答：{}", item.answer))
                                .size(11.2)
                                .color(theme::TEXT_SECONDARY),
                        );
                    });
                ui.add_space(4.0);
            }
            if matched == 0 {
                ui.label(
                    RichText::new("未检索到匹配的设计问答条目，可清空关键词或切换分类查看。")
                        .size(11.2)
                        .color(theme::TEXT_MUTED),
                );
            }
        });
}
