//! 管板三区端面参数化弹窗（消费 `TubesheetFaceSpec` / `__hx_face.{node_id}` 侧表）
//!
//! 布局与交互：
//! - 左栏三区：
//!   1. ① 外圈连接区（兼作法兰延长部分 / 不兼作法兰焊接式 / 夹持式 / 双管板，绑定配对容器法兰 D/K/L/n）；
//!   2. ② 管程侧端面（FF/RF/MFM/TG 密封面、1/2/4/6 程分程隔板槽、管端接头型式与伸出长度、管程覆层厚、GB/T 151 与 TEMA RCB-7.41 管孔公差下拉链）；
//!   3. ③ 壳程侧端面（平焊 / 带对接焊颈含焊颈高与圆角 R / 夹持止口、拉杆螺纹盲孔规格与孔深且实时拦截打穿管程面、壳程覆层厚）；
//! - 右栏双切原生 2D 矢量简图：`管板径向半剖 2D 简图` / `端面布管钻孔图`，修改参数即时刷新；
//! - 底部固定校验摘要（毛重、净重、管桥宽、盲孔剩余安全壁厚及阻断错误条）。

use egui::{Grid, RichText, Ui};
use pv_engine::EngineCommand;
use pv_model::{MainComponentKind, NodeId, PartVisual, TubesheetEdgeConnection, TubesheetFaceSpec};
use pv_standards::{TubeBundleGrade, find_gb151_tube_pitch};
use pv_ui_kit::theme;

use super::std_dropdown::{DropdownOption, searchable_std_dropdown_ui};
use super::tubesheet_face_diagram::{
    TubesheetDiagramParams, draw_tubesheet_drilling_face_layout, draw_tubesheet_radial_half_section,
};
use super::tubesheet_face_rules::{
    PairedFlangeRef, lookup_paired_vessel_flange_for_tubesheet, validate_tubesheet_face,
};
use super::tubesheet_face_zones::{render_zone2_tubeside_box, render_zone3_shellside_box};
use super::{
    DialogAction, dialog_footer_checked_buttons_ui, exact_gb150_material, gh_bottom_summary_bar,
    gh_form_left_column_width, gh_group_box, gh_validation_banner, material_picker_ui,
};

/// 管板端面弹窗参数包（封装所有可变字段，避免 `too_many_arguments`）
pub struct TubesheetDialogArgs<'a> {
    pub assembly_index: usize,
    pub shell_mat: Option<&'a str>,
    pub edit_id: Option<NodeId>,
    pub name: &'a mut String,
    pub material: &'a mut String,
    pub outer_diameter_mm: &'a mut f64,
    pub thickness_mm: &'a mut f64,
    pub tube_od_mm: &'a mut f64,
    pub tube_pitch_mm: &'a mut f64,
    pub hole_count: &'a mut u32,
    pub face_spec: &'a mut TubesheetFaceSpec,
}

/// 管板弹窗瞬态交互态（右栏双切视图模式 / 管程数 / 管孔公差标准选型）
#[derive(Debug, Clone)]
pub(super) struct TubesheetDialogUiState {
    /// 0 = 管板径向半剖 2D 简图, 1 = 端面布管钻孔图
    pub(super) diagram_view: u8,
    /// 管程数：1 / 2 / 4 / 6
    pub(super) tube_passes: u32,
    /// 自定义隔板槽宽/深（可微调）
    pub(super) groove_width_mm: f64,
    pub(super) groove_depth_mm: f64,
    /// 配对法兰查询压力（bar）
    pub(super) paired_pn_bar: u32,
    /// 管孔公差体系：false = GB/T 151-2026，true = TEMA RCB-7.41
    pub(super) use_tema_hole_std: bool,
    pub(super) gb151_grade: TubeBundleGrade,
    pub(super) tema_close_fit: bool,
}

impl Default for TubesheetDialogUiState {
    fn default() -> Self {
        Self {
            diagram_view: 0,
            tube_passes: 2,
            groove_width_mm: 10.0,
            groove_depth_mm: 4.0,
            paired_pn_bar: 16,
            use_tema_hole_std: false,
            gb151_grade: TubeBundleGrade::GradeII,
            tema_close_fit: false,
        }
    }
}

/// 渲染管板三区端面参数化弹窗（消费 `TubesheetFaceSpec` / `__hx_face.{node_id}`）
pub fn show_tubesheet_three_zone_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    mut args: TubesheetDialogArgs<'_>,
) -> (DialogAction, Option<EngineCommand>) {
    let ui_id = egui::Id::NULL.with(("pv_ts_three_zone_ui", args.edit_id.unwrap_or(0)));
    let mut ui_st = ctx
        .data_mut(|d| d.get_temp::<TubesheetDialogUiState>(ui_id))
        .unwrap_or_else(|| {
            let mut st = TubesheetDialogUiState::default();
            if !args.face_spec.tubeside_partition_groove {
                st.tube_passes = 1;
                st.groove_width_mm = 0.0;
                st.groove_depth_mm = 0.0;
            }
            st
        });
    let is_edit = args.edit_id.is_some();
    let can_confirm_cell = std::cell::Cell::new(true);

    let action = super::cad_floating_param_dialog(
        ctx,
        "tubesheet_param",
        "管板三区端面参数化 · GB/T 151-2026",
        [820.0, 580.0],
        keep_open,
        |ui| {
            let approx_dn =
                ((*args.outer_diameter_mm - 160.0).max(300.0) / 100.0).round() as u32 * 100;
            let paired_ref = lookup_paired_vessel_flange_for_tubesheet(
                &args.face_spec.flange_standard_key,
                approx_dn,
                ui_st.paired_pn_bar,
            );

            ui.horizontal(|ui| {
                // 左栏：基础几何 + ① 外圈连接区 + ② 管程侧端面 + ③ 壳程侧端面
                ui.vertical(|ui| {
                    ui.set_width(gh_form_left_column_width(ui.available_width()));
                    render_basic_geometry_box(ui, &mut args);
                    ui.add_space(4.0);
                    render_zone1_edge_connection_box(
                        ui,
                        &mut args,
                        &mut ui_st,
                        paired_ref.as_ref(),
                    );
                    ui.add_space(4.0);
                    render_zone2_tubeside_box(ui, &mut args, &mut ui_st);
                    ui.add_space(4.0);
                    render_zone3_shellside_box(ui, &mut args, approx_dn);
                });

                // 右栏：双切原生 2D 矢量简图
                ui.vertical(|ui| {
                    ui.set_width(265.0);
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ui_st.diagram_view, 0, "管板径向半剖 2D 简图");
                        ui.selectable_value(&mut ui_st.diagram_view, 1, "端面布管钻孔图");
                    });
                    ui.add_space(3.0);
                    let val_preview = validate_tubesheet_face(
                        args.name,
                        *args.outer_diameter_mm,
                        *args.thickness_mm,
                        *args.tube_od_mm,
                        *args.tube_pitch_mm,
                        args.face_spec,
                        ui_st.groove_depth_mm,
                    );
                    let diag_params = TubesheetDiagramParams {
                        outer_diameter_mm: *args.outer_diameter_mm,
                        thickness_mm: *args.thickness_mm,
                        tube_od_mm: *args.tube_od_mm,
                        tube_pitch_mm: *args.tube_pitch_mm,
                        hole_count: *args.hole_count,
                        tube_passes: ui_st.tube_passes,
                        groove_width_mm: ui_st.groove_width_mm,
                        groove_depth_mm: ui_st.groove_depth_mm,
                        paired_bolt_circle_mm: paired_ref.as_ref().map(|r| r.k_mm),
                        paired_bolt_count: paired_ref.as_ref().map(|r| r.bolt_count),
                        blind_hole_penetrates: val_preview.blind_hole_penetrates,
                        face: args.face_spec,
                    };
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(260.0, 265.0), egui::Sense::hover());
                    if ui_st.diagram_view == 0 {
                        draw_tubesheet_radial_half_section(ui.painter(), rect, &diag_params);
                    } else {
                        draw_tubesheet_drilling_face_layout(ui.painter(), rect, &diag_params);
                    }
                    if let Some(pf) = &paired_ref {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(format!(
                                "配对法兰 {} DN{} PN{}\nD={:.0} / K={:.0} / L=Φ{:.0} / n={}",
                                pf.standard,
                                pf.dn_mm,
                                pf.pn_bar,
                                pf.d_mm,
                                pf.k_mm,
                                pf.l_mm,
                                pf.bolt_count
                            ))
                            .size(10.0)
                            .color(theme::ACCENT_DARK),
                        );
                    }
                });
            });

            // 底部固定校验摘要
            ui.add_space(4.0);
            let ts_rho =
                exact_gb150_material(args.material, *args.thickness_mm, 20.0).density_kg_m3;
            let gross_area =
                std::f64::consts::FRAC_PI_4 * (*args.outer_diameter_mm / 1000.0).powi(2);
            let hole_area = f64::from(*args.hole_count)
                * std::f64::consts::FRAC_PI_4
                * ((*args.tube_od_mm + 0.4) / 1000.0).powi(2);
            let gross_kg = gross_area * (*args.thickness_mm / 1000.0) * ts_rho;
            let net_kg = (gross_area - hole_area).max(0.0) * (*args.thickness_mm / 1000.0) * ts_rho;
            let min_bridge = (*args.tube_pitch_mm - *args.tube_od_mm).max(0.0);
            let val = validate_tubesheet_face(
                args.name,
                *args.outer_diameter_mm,
                *args.thickness_mm,
                *args.tube_od_mm,
                *args.tube_pitch_mm,
                args.face_spec,
                ui_st.groove_depth_mm,
            );
            let rem_str = val
                .remaining_blind_wall_mm
                .map_or_else(|| "无盲孔".to_string(), |r| format!("{r:.1} mm"));
            gh_bottom_summary_bar(
                ui,
                "GB/T 151 管板三区校验摘要",
                &[
                    ("实心毛重", format!("{gross_kg:.1} kg"), false),
                    ("开孔净重", format!("{net_kg:.1} kg"), true),
                    (
                        "名义孔桥净距 (P−dₒ)",
                        format!("{min_bridge:.1} mm"),
                        min_bridge < 4.5,
                    ),
                    ("盲孔余厚", rem_str, val.blind_hole_penetrates),
                ],
            );
            can_confirm_cell.set(gh_validation_banner(ui, &val.errors, &val.warnings));
        },
        |ui| dialog_footer_checked_buttons_ui(ui, is_edit, false, "确定", can_confirm_cell.get()),
    )
    .unwrap_or(DialogAction::None);

    if matches!(action, DialogAction::Cancel | DialogAction::ConfirmClose) || !*keep_open {
        ctx.data_mut(|d| d.remove_temp::<TubesheetDialogUiState>(ui_id));
    } else {
        ctx.data_mut(|d| d.insert_temp(ui_id, ui_st));
    }

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
    )
    .then(|| {
        let kind = MainComponentKind::Tubesheet {
            outer_diameter_mm: *args.outer_diameter_mm,
            thickness_mm: *args.thickness_mm,
            tube_od_mm: *args.tube_od_mm,
            tube_pitch_mm: *args.tube_pitch_mm,
            hole_count: *args.hole_count,
        };
        if let Some(id) = args.edit_id {
            EngineCommand::UpdateMainComponent {
                node_id: id,
                name: args.name.clone(),
                material: args.material.clone(),
                kind,
            }
        } else {
            EngineCommand::AppendMainComponent {
                assembly_index: args.assembly_index,
                name: args.name.clone(),
                material: args.material.clone(),
                kind,
                visual: PartVisual::rgb(212, 54, 98),
            }
        }
    });
    // 确认提交时把端面规格写入 `pv_pending_hx_face` 暂存键（消费侧：`dialogs::mod` 轻悬浮实时预览事务结算）
    if cmd.is_some() && (!args.face_spec.is_empty() || args.edit_id.is_some()) {
        let pending = (args.edit_id, args.face_spec.clone());
        ctx.data_mut(|d| {
            d.insert_temp(egui::Id::NULL.with("pv_pending_hx_face"), pending);
        });
    }
    (action, cmd)
}

fn render_basic_geometry_box(ui: &mut Ui, args: &mut TubesheetDialogArgs<'_>) {
    gh_group_box(ui, "管板基本几何与钻孔参数", |ui| {
        Grid::new("ts_3z_basic")
            .num_columns(2)
            .spacing([8.0, 4.0])
            .show(ui, |ui| {
                ui.label("名称 / 材料:");
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(args.name).desired_width(110.0));
                    material_picker_ui(ui, "ts_3z_mat", args.material, args.shell_mat, 105.0);
                });
                ui.end_row();
                ui.label("外径 D / 厚度 δ:");
                ui.horizontal(|ui| {
                    ui.add(
                        egui::DragValue::new(args.outer_diameter_mm)
                            .range(200.0..=6000.0)
                            .speed(10.0)
                            .suffix(" mm"),
                    );
                    ui.label("×");
                    ui.add(
                        egui::DragValue::new(args.thickness_mm)
                            .range(16.0..=400.0)
                            .speed(2.0)
                            .suffix(" mm"),
                    );
                });
                ui.end_row();
                ui.label("管径 / 管心距 / 孔数:");
                ui.horizontal(|ui| {
                    if ui
                        .add(
                            egui::DragValue::new(args.tube_od_mm)
                                .range(6.4..=60.0)
                                .speed(0.5)
                                .suffix(" mm"),
                        )
                        .changed()
                        && let Some(tp) = find_gb151_tube_pitch(*args.tube_od_mm)
                    {
                        *args.tube_pitch_mm = tp.min_pitch_mm;
                    }
                    ui.label("/");
                    ui.add(
                        egui::DragValue::new(args.tube_pitch_mm)
                            .range(10.0..=90.0)
                            .speed(0.5)
                            .suffix(" mm"),
                    );
                    ui.label("/");
                    ui.add(
                        egui::DragValue::new(args.hole_count)
                            .range(0..=30000)
                            .speed(10.0),
                    );
                });
                ui.end_row();
            });
    });
}

fn render_zone1_edge_connection_box(
    ui: &mut Ui,
    args: &mut TubesheetDialogArgs<'_>,
    ui_st: &mut TubesheetDialogUiState,
    paired_ref: Option<&PairedFlangeRef>,
) {
    gh_group_box(
        ui,
        "① 外圈连接区（绑定配对容器法兰 D/K/L/n）",
        |ui| {
            Grid::new("ts_3z_zone1")
                .num_columns(2)
                .spacing([8.0, 4.0])
                .show(ui, |ui| {
                    let edge_opts = [
                        DropdownOption {
                            code: "flange_integral",
                            label: "兼作法兰延长部分".to_string(),
                            summary: "管板外缘延长并钻螺栓孔".to_string(),
                            disabled: false,
                            disabled_reason: "",
                        },
                        DropdownOption {
                            code: "welded",
                            label: "不兼作法兰焊接式".to_string(),
                            summary: "管板与壳体/管箱直接对接焊".to_string(),
                            disabled: false,
                            disabled_reason: "",
                        },
                        DropdownOption {
                            code: "clamped",
                            label: "夹持式".to_string(),
                            summary: "管板夹持于壳体与管箱法兰间".to_string(),
                            disabled: false,
                            disabled_reason: "",
                        },
                        DropdownOption {
                            code: "double_tubesheet",
                            label: "双管板".to_string(),
                            summary: "防管壳程介质交叉污染".to_string(),
                            disabled: false,
                            disabled_reason: "",
                        },
                    ];
                    let (cur_code, cur_lbl) = match args.face_spec.edge_connection {
                        TubesheetEdgeConnection::FlangeIntegral => {
                            ("flange_integral", "兼作法兰延长部分")
                        }
                        TubesheetEdgeConnection::Welded => ("welded", "不兼作法兰焊接式"),
                        TubesheetEdgeConnection::Clamped => ("clamped", "夹持式"),
                        TubesheetEdgeConnection::DoubleTubesheet => ("double_tubesheet", "双管板"),
                    };
                    ui.label("外圈连接型式:");
                    if let Some(code) = searchable_std_dropdown_ui(
                        ui,
                        "ts_edge_conn_dd",
                        cur_lbl,
                        &edge_opts,
                        cur_code,
                        215.0,
                        true,
                    ) {
                        args.face_spec.edge_connection = match code.as_str() {
                            "welded" => TubesheetEdgeConnection::Welded,
                            "clamped" => TubesheetEdgeConnection::Clamped,
                            "double_tubesheet" => TubesheetEdgeConnection::DoubleTubesheet,
                            _ => TubesheetEdgeConnection::FlangeIntegral,
                        };
                    }
                    ui.end_row();

                    ui.label("配对容器法兰标准:");
                    ui.horizontal_wrapped(|ui| {
                        let flg_opts = [
                            DropdownOption {
                                code: "",
                                label: "不绑定标准法兰".to_string(),
                                summary: "自由输入外径".to_string(),
                                disabled: false,
                                disabled_reason: "",
                            },
                            DropdownOption {
                                code: "NB/T 47021-2012",
                                label: "NB/T 47021-2012 (甲型平焊)".to_string(),
                                summary: "PN0.25~1.6 设备法兰".to_string(),
                                disabled: false,
                                disabled_reason: "",
                            },
                            DropdownOption {
                                code: "NB/T 47022-2012",
                                label: "NB/T 47022-2012 (乙型平焊)".to_string(),
                                summary: "PN0.25~4.0 设备法兰".to_string(),
                                disabled: false,
                                disabled_reason: "",
                            },
                            DropdownOption {
                                code: "NB/T 47023-2012",
                                label: "NB/T 47023-2012 (长颈对焊)".to_string(),
                                summary: "PN0.6~6.4 高压设备法兰".to_string(),
                                disabled: false,
                                disabled_reason: "",
                            },
                            DropdownOption {
                                code: "GB/T 29465-2023",
                                label: "GB/T 29465-2023 (浮头法兰)".to_string(),
                                summary: "浮头式热交换器壳体法兰".to_string(),
                                disabled: false,
                                disabled_reason: "",
                            },
                        ];
                        let sel_std = if args.face_spec.flange_standard_key.trim().is_empty() {
                            "不绑定标准法兰"
                        } else {
                            args.face_spec.flange_standard_key.as_str()
                        };
                        if let Some(code) = searchable_std_dropdown_ui(
                            ui,
                            "ts_paired_flg_dd",
                            sel_std,
                            &flg_opts,
                            args.face_spec.flange_standard_key.as_str(),
                            178.0,
                            true,
                        ) {
                            args.face_spec.flange_standard_key = code;
                        }
                        egui::ComboBox::from_id_salt("ts_paired_pn_cb")
                            .selected_text(format!("PN{}", ui_st.paired_pn_bar))
                            .width(62.0)
                            .show_ui(ui, |ui| {
                                for pn in [6_u32, 10, 16, 25, 40] {
                                    ui.selectable_value(
                                        &mut ui_st.paired_pn_bar,
                                        pn,
                                        format!("PN{pn}"),
                                    );
                                }
                            });
                        if let Some(pf) = paired_ref
                            && ui.small_button("同步外径 D").clicked()
                        {
                            *args.outer_diameter_mm = pf.d_mm;
                        }
                    });
                    ui.end_row();
                });
        },
    );
}
