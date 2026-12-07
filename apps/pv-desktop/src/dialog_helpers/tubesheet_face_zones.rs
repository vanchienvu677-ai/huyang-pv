//! 管板三区端面弹窗——管程侧 / 壳程侧端面参数区（自 `tubesheet_face_panel` 拆出，硬上限 800 行）

use egui::{Grid, RichText, Ui};
use pv_standards::{
    GB151_TUBESHEET_HOLE_TOLERANCES, TEMA_TUBESHEET_HOLE_TOLERANCES, TubeBundleGrade,
    find_gb151_tie_rod, find_gb151_tubesheet_hole_tolerance, find_tema_tubesheet_hole_tolerance,
};
use pv_ui_kit::theme;

use super::gh_group_box;
use super::std_dropdown::{DropdownOption, searchable_std_dropdown_ui};
use super::tubesheet_face_panel::{TubesheetDialogArgs, TubesheetDialogUiState};
use super::tubesheet_face_rules::partition_groove_for_passes;

pub(super) fn render_zone2_tubeside_box(
    ui: &mut Ui,
    args: &mut TubesheetDialogArgs<'_>,
    ui_st: &mut TubesheetDialogUiState,
) {
    gh_group_box(
        ui,
        "② 管程侧端面（密封面 / 分程隔板槽 / 管端接头 / 管孔公差）",
        |ui| {
            Grid::new("ts_3z_zone2")
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    ui.label("管程密封面:");
                    let face_opts = [
                        DropdownOption {
                            code: "",
                            label: "无密封面".to_string(),
                            summary: "焊接式平端面".to_string(),
                            disabled: false,
                            disabled_reason: "",
                        },
                        DropdownOption {
                            code: "FF",
                            label: "FF 全平面".to_string(),
                            summary: "低压/非金属平垫".to_string(),
                            disabled: false,
                            disabled_reason: "",
                        },
                        DropdownOption {
                            code: "RF",
                            label: "RF 突面".to_string(),
                            summary: "常用缠绕/金属包垫".to_string(),
                            disabled: false,
                            disabled_reason: "",
                        },
                        DropdownOption {
                            code: "MFM",
                            label: "MFM 凹凸面".to_string(),
                            summary: "中高压力防垫片吹出".to_string(),
                            disabled: false,
                            disabled_reason: "",
                        },
                        DropdownOption {
                            code: "TG",
                            label: "TG 榫槽面".to_string(),
                            summary: "易燃/有毒高压密封".to_string(),
                            disabled: false,
                            disabled_reason: "",
                        },
                    ];
                    let cur_f = args.face_spec.tubeside_facing.trim();
                    let f_lbl = if cur_f.is_empty() {
                        "无密封面"
                    } else {
                        cur_f
                    };
                    if let Some(code) = searchable_std_dropdown_ui(
                        ui,
                        "ts_tubeside_facing_dd",
                        f_lbl,
                        &face_opts,
                        cur_f,
                        165.0,
                        true,
                    ) {
                        args.face_spec.tubeside_facing = code;
                    }
                    ui.end_row();

                    ui.label("分程隔板槽:");
                    ui.horizontal_wrapped(|ui| {
                        let prev_passes = ui_st.tube_passes;
                        egui::ComboBox::from_id_salt("ts_passes_cb")
                            .selected_text(format!("{} 程", ui_st.tube_passes))
                            .width(64.0)
                            .show_ui(ui, |ui| {
                                for p in [1_u32, 2, 4, 6] {
                                    ui.selectable_value(
                                        &mut ui_st.tube_passes,
                                        p,
                                        format!("{p} 程"),
                                    );
                                }
                            });
                        if ui_st.tube_passes != prev_passes {
                            let rec = partition_groove_for_passes(ui_st.tube_passes);
                            args.face_spec.tubeside_partition_groove = ui_st.tube_passes >= 2;
                            ui_st.groove_width_mm = rec.width_mm;
                            ui_st.groove_depth_mm = rec.depth_mm;
                        }
                        ui.checkbox(&mut args.face_spec.tubeside_partition_groove, "开槽");
                        if args.face_spec.tubeside_partition_groove {
                            ui.label("宽");
                            ui.add(
                                egui::DragValue::new(&mut ui_st.groove_width_mm)
                                    .range(6.0..=30.0)
                                    .speed(0.5),
                            );
                            ui.label("×深");
                            ui.add(
                                egui::DragValue::new(&mut ui_st.groove_depth_mm)
                                    .range(2.0..=15.0)
                                    .speed(0.5),
                            );
                        }
                    });
                    ui.end_row();

                    ui.label("管端接头 / 伸出:");
                    ui.horizontal_wrapped(|ui| {
                        let joint_opts = [
                            DropdownOption {
                                code: "weld",
                                label: "强度焊".to_string(),
                                summary: "推荐伸出 2~3 mm".to_string(),
                                disabled: false,
                                disabled_reason: "",
                            },
                            DropdownOption {
                                code: "expand",
                                label: "强度胀".to_string(),
                                summary: "胀接翻边/平齐".to_string(),
                                disabled: false,
                                disabled_reason: "",
                            },
                            DropdownOption {
                                code: "weld_expand",
                                label: "胀焊并用".to_string(),
                                summary: "强焊贴胀 / 强胀密焊".to_string(),
                                disabled: false,
                                disabled_reason: "",
                            },
                        ];
                        let cur_j = if args.face_spec.tube_joint_kind.trim().is_empty() {
                            "weld"
                        } else {
                            args.face_spec.tube_joint_kind.trim()
                        };
                        let j_lbl = match cur_j {
                            "expand" => "强度胀",
                            "weld_expand" => "胀焊并用",
                            _ => "强度焊",
                        };
                        if let Some(code) = searchable_std_dropdown_ui(
                            ui,
                            "ts_tube_joint_dd",
                            j_lbl,
                            &joint_opts,
                            cur_j,
                            105.0,
                            true,
                        ) {
                            args.face_spec.tube_joint_kind = code.clone();
                            if code == "weld" && args.face_spec.tube_projection_mm <= 0.0 {
                                args.face_spec.tube_projection_mm = 2.5;
                            }
                        }
                        ui.label("伸出:");
                        ui.add(
                            egui::DragValue::new(&mut args.face_spec.tube_projection_mm)
                                .range(0.0..=30.0)
                                .speed(0.5)
                                .suffix(" mm"),
                        );
                    });
                    ui.end_row();

                    ui.label("管程覆层厚:");
                    ui.add(
                        egui::DragValue::new(&mut args.face_spec.tubeside_clad_thk_mm)
                            .range(0.0..=40.0)
                            .speed(0.5)
                            .suffix(" mm"),
                    );
                    ui.end_row();

                    // 打通 heat_exchanger_tables.rs 的 GB/T 151 与 TEMA RCB-7.41 管孔公差下拉链
                    ui.label("管孔公差标准:");
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut ui_st.use_tema_hole_std, false, "GB/T 151-2026");
                            ui.radio_value(&mut ui_st.use_tema_hole_std, true, "TEMA RCB-7.41");
                        });
                        if ui_st.use_tema_hole_std {
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut ui_st.tema_close_fit, false, "标准配合");
                                ui.radio_value(&mut ui_st.tema_close_fit, true, "紧配合");
                                egui::ComboBox::from_id_salt("ts_tema_od_cb")
                                    .selected_text(format!("Φ{:.2}", *args.tube_od_mm))
                                    .width(78.0)
                                    .show_ui(ui, |ui| {
                                        for r in TEMA_TUBESHEET_HOLE_TOLERANCES {
                                            if ui
                                                .selectable_label(
                                                    (*args.tube_od_mm - r.tube_od_mm).abs() < 0.05,
                                                    format!(
                                                        "Φ{:.2} (孔{:.2})",
                                                        r.tube_od_mm, r.standard_fit_hole_mm
                                                    ),
                                                )
                                                .clicked()
                                            {
                                                *args.tube_od_mm = r.tube_od_mm;
                                            }
                                        }
                                    });
                            });
                            if let Some(tr) = find_tema_tubesheet_hole_tolerance(*args.tube_od_mm) {
                                let h = if ui_st.tema_close_fit {
                                    tr.close_fit_hole_mm
                                } else {
                                    tr.standard_fit_hole_mm
                                };
                                ui.label(
                                    RichText::new(format!(
                                        "✓ TEMA RCB-7.41：孔径 Φ{h:.2} (+{:.2}/-{:.2} mm)",
                                        tr.upper_tol_mm, tr.lower_tol_mm
                                    ))
                                    .size(9.8)
                                    .color(theme::WORKSHOP_GREEN),
                                );
                            }
                        } else {
                            ui.horizontal(|ui| {
                                for (g, lbl) in [
                                    (TubeBundleGrade::GradeTI, "TI 级"),
                                    (TubeBundleGrade::GradeI, "I 级"),
                                    (TubeBundleGrade::GradeII, "II 级"),
                                ] {
                                    ui.radio_value(&mut ui_st.gb151_grade, g, lbl);
                                }
                            });
                            if let Some(gr) = find_gb151_tubesheet_hole_tolerance(
                                *args.tube_od_mm,
                                ui_st.gb151_grade,
                            ) {
                                ui.label(
                                    RichText::new(format!(
                                        "✓ GB/T 151-2026：孔径 Φ{:.2} (+{:.2}/{:.2} mm，共 {} 档)",
                                        gr.tubesheet_hole_dia_mm,
                                        gr.tubesheet_hole_upper_tol_mm,
                                        gr.tubesheet_hole_lower_tol_mm,
                                        GB151_TUBESHEET_HOLE_TOLERANCES.len()
                                    ))
                                    .size(9.8)
                                    .color(theme::WORKSHOP_GREEN),
                                );
                            }
                        }
                    });
                    ui.end_row();
                });
        },
    );
}

pub(super) fn render_zone3_shellside_box(
    ui: &mut Ui,
    args: &mut TubesheetDialogArgs<'_>,
    approx_dn: u32,
) {
    gh_group_box(
        ui,
        "③ 壳程侧端面（连接结构 / 焊颈与圆角 R / 拉杆螺纹盲孔）",
        |ui| {
            Grid::new("ts_3z_zone3")
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    let neck_opts = [
                        DropdownOption {
                            code: "socket",
                            label: "平焊".to_string(),
                            summary: "管板壳侧平面角焊对接".to_string(),
                            disabled: false,
                            disabled_reason: "",
                        },
                        DropdownOption {
                            code: "wn",
                            label: "带对接焊颈".to_string(),
                            summary: "锻制对接焊颈含高度与圆角 R".to_string(),
                            disabled: false,
                            disabled_reason: "",
                        },
                        DropdownOption {
                            code: "clamped",
                            label: "夹持止口".to_string(),
                            summary: "壳侧加工定位止口".to_string(),
                            disabled: false,
                            disabled_reason: "",
                        },
                    ];
                    let cur_n = if args.face_spec.shellside_neck_kind.trim().is_empty() {
                        "socket"
                    } else {
                        args.face_spec.shellside_neck_kind.trim()
                    };
                    let n_lbl = match cur_n {
                        "wn" => "带对接焊颈",
                        "clamped" => "夹持止口",
                        _ => "平焊",
                    };
                    ui.label("壳侧连接结构:");
                    if let Some(code) = searchable_std_dropdown_ui(
                        ui,
                        "ts_shell_neck_dd",
                        n_lbl,
                        &neck_opts,
                        cur_n,
                        165.0,
                        true,
                    ) {
                        args.face_spec.shellside_neck_kind = code.clone();
                        if code == "wn" {
                            if args.face_spec.neck_height_mm <= 0.0 {
                                args.face_spec.neck_height_mm = 40.0;
                            }
                            if args.face_spec.neck_fillet_r_mm <= 0.0 {
                                args.face_spec.neck_fillet_r_mm = 8.0;
                            }
                        }
                    }
                    ui.end_row();

                    if args
                        .face_spec
                        .shellside_neck_kind
                        .eq_ignore_ascii_case("wn")
                    {
                        ui.label("焊颈高 / 圆角 R:");
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::DragValue::new(&mut args.face_spec.neck_height_mm)
                                    .range(10.0..=250.0)
                                    .speed(2.0)
                                    .suffix(" mm"),
                            );
                            ui.label("R:");
                            ui.add(
                                egui::DragValue::new(&mut args.face_spec.neck_fillet_r_mm)
                                    .range(0.0..=50.0)
                                    .speed(1.0)
                                    .suffix(" mm"),
                            );
                        });
                        ui.end_row();
                    }

                    let tie_rec = find_gb151_tie_rod(*args.tube_od_mm, f64::from(approx_dn));
                    ui.label("拉杆螺纹盲孔:");
                    ui.vertical(|ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                egui::DragValue::new(
                                    &mut args.face_spec.tie_rod_blind_hole_depth_mm,
                                )
                                .range(0.0..=300.0)
                                .speed(1.0)
                                .suffix(" mm"),
                            );
                            if let Some(rec) = tie_rec {
                                if ui
                                    .small_button(format!(
                                        "套用 M{:.0} la={:.0}mm",
                                        rec.tie_rod_dia_mm, rec.thread_depth_la_mm
                                    ))
                                    .clicked()
                                {
                                    args.face_spec.tie_rod_blind_hole_depth_mm =
                                        rec.thread_depth_la_mm;
                                }
                                ui.label(
                                    RichText::new(format!("建议 ≥{} 根", rec.min_count))
                                        .size(9.8)
                                        .color(theme::TEXT_MUTED),
                                );
                            }
                        });
                    });
                    ui.end_row();

                    ui.label("壳程覆层厚:");
                    ui.add(
                        egui::DragValue::new(&mut args.face_spec.shellside_clad_thk_mm)
                            .range(0.0..=40.0)
                            .speed(0.5)
                            .suffix(" mm"),
                    );
                    ui.end_row();
                });
        },
    );
}
