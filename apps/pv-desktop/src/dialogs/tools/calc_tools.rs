//! 专业工程计算与批量工具弹窗（料仓计算、公式计算书、批量换材、批量液位保温、自定义工程计算器）

use super::super::*;
use super::expr_eval::{eval_custom_expr, substitute_identifier_tokens};

/// 预填输入项来源徽标（票4 X1）：模型实测=绿，默认假设=橙，供快捷计算弹窗逐项标注
fn prefill_source_badge(ui: &mut egui::Ui, from_model: bool) {
    let src = if from_model {
        crate::quick_calc_prefill::PrefillSource::FromModel
    } else {
        crate::quick_calc_prefill::PrefillSource::DefaultAssumption
    };
    let color = if from_model {
        theme::WORKSHOP_GREEN
    } else {
        Color32::from_rgb(200, 92, 0)
    };
    ui.label(
        RichText::new(format!("〔{}〕", src.label()))
            .size(10.5)
            .color(color),
    );
}

#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_calc_tool_dialog(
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
    let mut apply_scheme: Option<ViewportColorScheme> = None;
    let mut handled = true;

    /// 快捷计算预填弹窗的统一底部动作
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum QuickCalcAct {
        None,
        Cancel,
        Run,
    }

    match dlg {
        ActiveDialog::SiloCalc {
            tab,
            input,
            synced_from_model,
        } => {
            let mut open_formula_report: Option<pv_engine::FormulaReport> = None;
            let res = pv_engine::SiloEngine::calculate_detailed(input);
            #[derive(Clone, Copy, PartialEq, Eq)]
            enum SiloFooterAct {
                None,
                OpenReport,
                Close,
                ConfirmWrite,
            }
            let ok_all = res.shell_ok && res.hopper_ok && res.anchor_bolt_ok;
            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_calc_tools_1",
                "料仓计算 · GB 50077 / GB 50011 / NB/T 47041",
                [780.0, 595.0],
                &mut keep_open,
                |ui| {
                    // 顶部 5 页签（设计主体参数 / 仓顶裙座数据 / 筒体数据 / 料斗数据 / 裙座数据）
                    ui.horizontal(|ui| {
                        for (idx, lbl) in [
                            (0usize, "设计主体参数"),
                            (1, "仓顶裙座数据"),
                            (2, "筒体数据"),
                            (3, "料斗数据"),
                            (4, "裙座数据"),
                        ] {
                            if ui.selectable_label(*tab == idx, lbl).clicked() {
                                *tab = idx;
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button("获取当前模型/裙座数据")
                                .on_hover_text(
                                    "从当前 3D 料仓模型自动抓取筒体、锥斗、仓顶与裙座实际几何尺寸",
                                )
                                .clicked()
                                && let Some(cur) = app.engine.current()
                            {
                                let mut cyl_h_sum = 0.0_f64;
                                let mut max_cyl_d = 0.0_f64;
                                let mut min_cyl_thk: Option<f64> = None;
                                let mut hopper_found = false;
                                for ap in &cur.doc.assemblies {
                                    for mc in &ap.main_chain {
                                        match &mc.kind {
                                            MainComponentKind::Cylinder {
                                                inner_diameter_mm,
                                                thickness_mm,
                                                length_mm,
                                            } => {
                                                if *inner_diameter_mm > max_cyl_d {
                                                    max_cyl_d = *inner_diameter_mm;
                                                }
                                                min_cyl_thk = Some(match min_cyl_thk {
                                                    Some(prev) => prev.min(*thickness_mm),
                                                    None => *thickness_mm,
                                                });
                                                cyl_h_sum += *length_mm;
                                            }
                                            MainComponentKind::Cone {
                                                d1_mm,
                                                d2_mm,
                                                thickness_mm,
                                                length_mm,
                                            } => {
                                                let cand_out = d1_mm.min(*d2_mm);
                                                if !hopper_found
                                                    || cand_out < input.base.outlet_diameter_mm
                                                {
                                                    input.base.outlet_diameter_mm = cand_out;
                                                    input.base.hopper_height_mm = *length_mm;
                                                    input.hopper_thickness_mm = *thickness_mm;
                                                    hopper_found = true;
                                                }
                                            }
                                            MainComponentKind::TankRoof {
                                                thickness_mm,
                                                rise_height_mm,
                                                diameter_mm,
                                                ..
                                            } => {
                                                input.roof_thickness_mm = *thickness_mm;
                                                if *diameter_mm > 10.0 {
                                                    input.roof_angle_deg = (*rise_height_mm
                                                        / (*diameter_mm * 0.5))
                                                        .atan()
                                                        .to_degrees()
                                                        .clamp(5.0, 45.0);
                                                }
                                            }
                                            MainComponentKind::Skirt {
                                                thickness_mm,
                                                height_mm,
                                                base_ring_od_mm,
                                                base_ring_thickness_mm,
                                                anchor_bolt_count,
                                                bottom_diameter_mm,
                                                ..
                                            } => {
                                                input.skirt_height_mm = *height_mm;
                                                input.skirt_thickness_mm = *thickness_mm;
                                                if *base_ring_od_mm > 100.0 {
                                                    input.skirt_base_od_mm = *base_ring_od_mm;
                                                }
                                                let raw_id =
                                                    (*bottom_diameter_mm - 180.0).max(200.0);
                                                input.skirt_base_id_mm =
                                                    if input.skirt_base_od_mm > 240.0 {
                                                        raw_id.min(input.skirt_base_od_mm - 40.0)
                                                    } else {
                                                        raw_id
                                                    };
                                                if *base_ring_thickness_mm > 6.0 {
                                                    input.skirt_base_thk_mm =
                                                        *base_ring_thickness_mm;
                                                }
                                                if *anchor_bolt_count >= 4 {
                                                    input.skirt_bolt_count = *anchor_bolt_count;
                                                }
                                            }
                                            _ => {}
                                        }
                                    }
                                }
                                if max_cyl_d > 100.0 {
                                    input.base.diameter_mm = max_cyl_d;
                                }
                                if let Some(t) = min_cyl_thk {
                                    input.shell_thickness_mm = t;
                                }
                                if cyl_h_sum > 100.0 {
                                    input.base.cylinder_height_mm = cyl_h_sum;
                                }
                                *synced_from_model = true;
                            }
                        });
                    });
                    ui.separator();

                    let hi_col = if *synced_from_model {
                        Color32::from_rgb(196, 36, 36)
                    } else {
                        theme::TEXT_PRIMARY
                    };

                    egui::ScrollArea::vertical()
                        .max_height(355.0)
                        .show(ui, |ui| match *tab {
                            0 => {
                                gh_group_box(ui, "设计主体与地震工况参数", |ui| {
                                    Grid::new("silo_tab0")
                                        .num_columns(4)
                                        .spacing([10.0, 6.0])
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("筒仓内径 D (mm):").color(hi_col),
                                            );
                                            ui.add(
                                                egui::DragValue::new(&mut input.base.diameter_mm)
                                                    .range(500.0..=20000.0)
                                                    .speed(50.0),
                                            );
                                            ui.label(
                                                RichText::new("直筒仓壁高 H (mm):").color(hi_col),
                                            );
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut input.base.cylinder_height_mm,
                                                )
                                                .range(500.0..=40000.0)
                                                .speed(100.0),
                                            );
                                            ui.end_row();
                                            ui.label("散料堆积密度 (kg/m³):");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut input.base.bulk_density_kg_m3,
                                                )
                                                .range(150.0..=3000.0)
                                                .speed(10.0),
                                            );
                                            ui.label("结构材密度 (kg/m³):");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut input.steel_density_kg_m3,
                                                )
                                                .range(2500.0..=8500.0)
                                                .speed(50.0),
                                            );
                                            ui.end_row();
                                            ui.label("壁摩擦系数 μ:");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut input.base.wall_friction_mu,
                                                )
                                                .range(0.10..=0.85)
                                                .speed(0.01),
                                            );
                                            ui.label("侧压力系数 k:");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut input.base.lateral_pressure_ratio_k,
                                                )
                                                .range(0.20..=0.85)
                                                .speed(0.01),
                                            );
                                            ui.end_row();
                                            ui.label("阻尼比 ζ:");
                                            ui.add(
                                                egui::DragValue::new(&mut input.damping_ratio)
                                                    .range(0.01..=0.15)
                                                    .speed(0.005),
                                            );
                                            ui.label("地震影响系数 αmax:");
                                            ui.add(
                                                egui::DragValue::new(&mut input.seismic_alpha_max)
                                                    .range(0.04..=0.90)
                                                    .speed(0.01),
                                            );
                                            ui.end_row();
                                            ui.label("扶梯平台总重 (kg):");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut input.ladder_platform_mass_kg,
                                                )
                                                .range(0.0..=50000.0)
                                                .speed(20.0),
                                            );
                                            ui.label("许用应力 [σ] (MPa):");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut input.base.allowable_stress_mpa,
                                                )
                                                .range(40.0..=350.0)
                                                .speed(2.0),
                                            );
                                            ui.end_row();
                                        });
                                });
                            }
                            1 => {
                                ui.columns(2, |cols| {
                                    gh_group_box(&mut cols[0], "仓顶参数", |ui| {
                                        Grid::new("silo_tab1_roof")
                                            .num_columns(2)
                                            .spacing([8.0, 5.0])
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new("仓顶板与水平夹角 (°):")
                                                        .color(hi_col),
                                                );
                                                ui.add(
                                                    egui::DragValue::new(&mut input.roof_angle_deg)
                                                        .range(5.0..=45.0)
                                                        .speed(0.5),
                                                );
                                                ui.end_row();
                                                ui.label(
                                                    RichText::new("仓顶板厚度 (mm):").color(hi_col),
                                                );
                                                ui.add(
                                                    egui::DragValue::new(
                                                        &mut input.roof_thickness_mm,
                                                    )
                                                    .range(3.0..=40.0)
                                                    .speed(0.5),
                                                );
                                                ui.end_row();
                                                ui.label("仓顶径向加强筋数量:");
                                                ui.add(
                                                    egui::DragValue::new(&mut input.roof_rib_count)
                                                        .range(0..=64),
                                                );
                                                ui.end_row();
                                                ui.label("仓顶其他附件质量 (kg):");
                                                ui.add(
                                                    egui::DragValue::new(
                                                        &mut input.roof_extra_mass_kg,
                                                    )
                                                    .range(0.0..=20000.0)
                                                    .speed(10.0),
                                                );
                                                ui.end_row();
                                            });
                                    });
                                    gh_group_box(
                                        &mut cols[1],
                                        "裙座关键参数联动预览",
                                        |ui| {
                                            Grid::new("silo_tab1_skirt")
                                                .num_columns(2)
                                                .spacing([8.0, 5.0])
                                                .show(ui, |ui| {
                                                    ui.label(
                                                        RichText::new("基础环厚度 (mm):")
                                                            .color(hi_col),
                                                    );
                                                    ui.add(
                                                        egui::DragValue::new(
                                                            &mut input.skirt_base_thk_mm,
                                                        )
                                                        .range(10.0..=120.0)
                                                        .speed(1.0),
                                                    );
                                                    ui.end_row();
                                                    ui.label(
                                                        RichText::new("基础环内径 (mm):")
                                                            .color(hi_col),
                                                    );
                                                    ui.add(
                                                        egui::DragValue::new(
                                                            &mut input.skirt_base_id_mm,
                                                        )
                                                        .range(300.0..=20000.0)
                                                        .speed(10.0),
                                                    );
                                                    ui.end_row();
                                                    ui.label(
                                                        RichText::new("基础环外径 (mm):")
                                                            .color(hi_col),
                                                    );
                                                    ui.add(
                                                        egui::DragValue::new(
                                                            &mut input.skirt_base_od_mm,
                                                        )
                                                        .range(400.0..=22000.0)
                                                        .speed(10.0),
                                                    );
                                                    ui.end_row();
                                                    ui.label(
                                                        RichText::new("螺栓座个数:").color(hi_col),
                                                    );
                                                    ui.add(
                                                        egui::DragValue::new(
                                                            &mut input.skirt_bolt_count,
                                                        )
                                                        .range(4..=96),
                                                    );
                                                    ui.end_row();
                                                });
                                        },
                                    );
                                });
                            }
                            2 => {
                                gh_group_box(ui, "仓壁筒体数据", |ui| {
                                    Grid::new("silo_tab2")
                                        .num_columns(2)
                                        .spacing([10.0, 6.0])
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("仓壁名义厚度 δn (mm):")
                                                    .color(hi_col),
                                            );
                                            ui.add(
                                                egui::DragValue::new(&mut input.shell_thickness_mm)
                                                    .range(4.0..=80.0)
                                                    .speed(0.5),
                                            );
                                            ui.end_row();
                                            ui.label("腐蚀/磨损裕量 C2 (mm):");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut input.base.wear_allowance_mm,
                                                )
                                                .range(0.0..=10.0)
                                                .speed(0.5),
                                            );
                                            ui.end_row();
                                            ui.label("材料负偏差 C1 (mm):");
                                            ui.add(
                                                egui::DragValue::new(&mut input.shell_mill_tol_mm)
                                                    .range(0.0..=3.0)
                                                    .speed(0.1),
                                            );
                                            ui.end_row();
                                        });
                                });
                            }
                            3 => {
                                gh_group_box(ui, "卸料料斗分层计算数据", |ui| {
                                    Grid::new("silo_tab3")
                                        .num_columns(2)
                                        .spacing([10.0, 6.0])
                                        .show(ui, |ui| {
                                            ui.label(
                                                RichText::new("料斗垂直高度 (mm):").color(hi_col),
                                            );
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut input.base.hopper_height_mm,
                                                )
                                                .range(300.0..=15000.0)
                                                .speed(50.0),
                                            );
                                            ui.end_row();
                                            ui.label(
                                                RichText::new("卸料口内径 (mm):").color(hi_col),
                                            );
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut input.base.outlet_diameter_mm,
                                                )
                                                .range(100.0..=5000.0)
                                                .speed(20.0),
                                            );
                                            ui.end_row();
                                            ui.label(
                                                RichText::new("料斗名义壁厚 (mm):").color(hi_col),
                                            );
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut input.hopper_thickness_mm,
                                                )
                                                .range(4.0..=80.0)
                                                .speed(0.5),
                                            );
                                            ui.end_row();
                                            ui.label("质量计算分层数:");
                                            ui.add(
                                                egui::DragValue::new(&mut input.hopper_layers)
                                                    .range(2..=12),
                                            );
                                            ui.end_row();
                                        });
                                });
                            }
                            _ => {
                                gh_group_box(ui, "裙座与地脚螺栓校核参数", |ui| {
                                    Grid::new("silo_tab4")
                                        .num_columns(4)
                                        .spacing([10.0, 6.0])
                                        .show(ui, |ui| {
                                            ui.label(RichText::new("裙座高度 (mm):").color(hi_col));
                                            ui.add(
                                                egui::DragValue::new(&mut input.skirt_height_mm)
                                                    .range(500.0..=20000.0)
                                                    .speed(50.0),
                                            );
                                            ui.label(
                                                RichText::new("裙座筒体厚 (mm):").color(hi_col),
                                            );
                                            ui.add(
                                                egui::DragValue::new(&mut input.skirt_thickness_mm)
                                                    .range(6.0..=80.0)
                                                    .speed(0.5),
                                            );
                                            ui.end_row();
                                            ui.label("地脚螺栓型号 M:");
                                            ui.add(
                                                egui::DragValue::new(&mut input.skirt_bolt_size_m)
                                                    .range(16.0..=72.0)
                                                    .speed(2.0),
                                            );
                                            ui.label("螺纹小径 (mm):");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut input.skirt_bolt_root_dia_mm,
                                                )
                                                .range(12.0..=64.0)
                                                .speed(0.5),
                                            );
                                            ui.end_row();
                                            ui.label("地脚螺栓腐蚀裕量 (mm):");
                                            ui.add(
                                                egui::DragValue::new(&mut input.skirt_bolt_corr_mm)
                                                    .range(0.0..=6.0)
                                                    .speed(0.5),
                                            );
                                            ui.label("地脚螺栓许用应力 (MPa):");
                                            ui.add(
                                                egui::DragValue::new(
                                                    &mut input.skirt_bolt_allow_mpa,
                                                )
                                                .range(80.0..=350.0)
                                                .speed(5.0),
                                            );
                                            ui.end_row();
                                        });
                                });
                            }
                        });

                    ui.add_space(4.0);
                    gh_bottom_summary_bar(
                        ui,
                        "立式料仓校核摘要",
                        &[
                            (
                                "总容积",
                                format!("{:.1} m³", res.base.total_volume_m3),
                                false,
                            ),
                            (
                                "等效质量 m_eq",
                                format!("{:.1} t", res.equivalent_mass_kg / 1000.0),
                                false,
                            ),
                            ("阻尼 η2", format!("{:.3}", res.damping_factor_eta2), false),
                            (
                                "水平地震力",
                                format!("{:.1} kN", res.horizontal_seismic_kn),
                                false,
                            ),
                            (
                                "校核状态",
                                if ok_all {
                                    "✓ 仓壁/料斗/螺栓均合格"
                                } else {
                                    "⚠ 存在超限项"
                                }
                                .to_string(),
                                !ok_all,
                            ),
                        ],
                    );
                },
                |ui| {
                    let mut out = SiloFooterAct::None;
                    ui.horizontal(|ui| {
                        if ui.button("📐 打开公式计算书").clicked() {
                            out = SiloFooterAct::OpenReport;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("关闭").clicked() {
                                out = SiloFooterAct::Close;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("确定并写入状态栏").color(Color32::WHITE),
                                    )
                                    .fill(theme::ACCENT_BLUE),
                                )
                                .clicked()
                            {
                                out = SiloFooterAct::ConfirmWrite;
                            }
                        });
                    });
                    out
                },
            )
            .unwrap_or(SiloFooterAct::None);
            match act {
                SiloFooterAct::None => {}
                SiloFooterAct::OpenReport => {
                    open_formula_report = Some(res.formula_report.clone());
                }
                SiloFooterAct::Close => {
                    close_clicked = true;
                }
                SiloFooterAct::ConfirmWrite => {
                    app.engine.status_message = format!(
                        "料仓详细校核：V={:.1}m³ | m_eq={:.1}t | F_Ek={:.1}kN | σ_b={:.1}MPa | {}",
                        res.base.total_volume_m3,
                        res.equivalent_mass_kg / 1000.0,
                        res.horizontal_seismic_kn,
                        res.anchor_bolt_stress_mpa,
                        if ok_all {
                            "仓壁/料斗/螺栓均合格"
                        } else {
                            "存在超限项"
                        }
                    );
                    close_clicked = true;
                }
            }
            if let Some(report) = open_formula_report {
                *dlg = ActiveDialog::FormulaCalcView {
                    report,
                    math_mode: true,
                    decimals: 3,
                    export_hint: String::new(),
                };
                keep_open = true;
                close_clicked = false;
            }
        }
        ActiveDialog::FormulaCalcView {
            report,
            math_mode,
            decimals,
            export_hint,
        } => {
            let close_now = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_calc_tools_2",
                &format!("公式计算书 — {}", report.title),
                [820.0, 610.0],
                &mut keep_open,
                |ui| {
                    // 顶部工具条（方程公式模式 / 保留小数 / 导出 Word）
                    ui.horizontal(|ui| {
                        ui.label("方程公式:");
                        ui.radio_value(math_mode, true, "数学公式");
                        ui.radio_value(math_mode, false, "单行");
                        ui.separator();
                        ui.label("保留小数:");
                        ui.add(egui::DragValue::new(decimals).range(1..=5));
                        ui.separator();
                        let raw_tag = app
                            .engine
                            .current()
                            .map(|t| t.doc.meta.equipment_tag.as_str())
                            .unwrap_or("PV");
                        let stem = report.suggested_file_stem(raw_tag);
                        if ui
                            .button("📘 导出 Word (.doc)")
                            .on_hover_text(
                                "导出 Word / WPS 兼容的 .doc 工程计算书（A4 页面与公式排版）",
                            )
                            .clicked()
                        {
                            let doc_html = report.to_word_doc(*decimals);
                            let out_path = app.export_file_path(&format!("{stem}.doc"));
                            app.request_export_text_file(
                                "工程计算书 (Word .doc)",
                                out_path,
                                doc_html,
                            );
                            *export_hint = "请在确认弹窗中确认导出路径".to_string();
                        }
                        if !export_hint.is_empty() {
                            ui.label(
                                RichText::new(export_hint.as_str())
                                    .size(10.5)
                                    .color(theme::WORKSHOP_GREEN),
                            );
                        }
                    });
                    ui.separator();

                    Frame::new()
                        .fill(Color32::WHITE)
                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical()
                                .max_height(460.0)
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(&report.title)
                                            .size(15.0)
                                            .strong()
                                            .color(Color32::from_rgb(24, 52, 118)),
                                    );
                                    ui.label(
                                        RichText::new(format!(
                                            "依据标准：{}  |  {}",
                                            report.standard_ref, report.summary_line
                                        ))
                                        .size(11.0)
                                        .color(theme::TEXT_MUTED),
                                    );
                                    ui.add_space(8.0);
                                    let prec = (*decimals).min(6);
                                    for sec in &report.sections {
                                        ui.add_space(6.0);
                                        ui.label(
                                            RichText::new(&sec.heading)
                                                .size(13.0)
                                                .strong()
                                                .color(Color32::from_rgb(26, 72, 148)),
                                        );
                                        ui.add_space(2.0);
                                        for st in &sec.steps {
                                            let res_str =
                                                format!("{:.prec$}", st.result_value, prec = prec);
                                            if *math_mode {
                                                ui.label(
                                                    RichText::new(format!("{}：", st.title))
                                                        .size(11.5)
                                                        .color(Color32::from_rgb(55, 65, 81)),
                                                );
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.label(
                                                        RichText::new(&st.symbol_lhs)
                                                            .italics()
                                                            .color(Color32::from_rgb(29, 78, 216)),
                                                    );
                                                    ui.label("=");
                                                    ui.label(
                                                        RichText::new(&st.symbol_rhs)
                                                            .italics()
                                                            .color(Color32::from_rgb(29, 78, 216)),
                                                    );
                                                    ui.label("=");
                                                    ui.label(
                                                        RichText::new(&st.substituted_rhs)
                                                            .color(Color32::from_rgb(31, 41, 55)),
                                                    );
                                                    ui.label("=");
                                                    ui.label(
                                                        RichText::new(&res_str)
                                                            .strong()
                                                            .color(Color32::BLACK),
                                                    );
                                                    if !st.unit.is_empty() {
                                                        ui.label(
                                                            RichText::new(&st.unit).color(
                                                                Color32::from_rgb(21, 128, 61),
                                                            ),
                                                        );
                                                    }
                                                    if let Some(ok) = st.status_ok {
                                                        ui.label(
                                                            RichText::new(if ok {
                                                                "✓ 合格"
                                                            } else {
                                                                "✗ 超限"
                                                            })
                                                            .strong()
                                                            .color(if ok {
                                                                Color32::from_rgb(21, 128, 61)
                                                            } else {
                                                                Color32::from_rgb(210, 38, 38)
                                                            }),
                                                        );
                                                    }
                                                });
                                                ui.add_space(4.0);
                                            } else {
                                                let badge = match st.status_ok {
                                                    Some(true) => "  [✓ 合格]",
                                                    Some(false) => "  [✗ 超限]",
                                                    None => "",
                                                };
                                                ui.label(format!(
                                                    "{}：{} = {} = {} {}{}",
                                                    st.title,
                                                    st.symbol_lhs,
                                                    st.substituted_rhs,
                                                    res_str,
                                                    st.unit,
                                                    badge
                                                ));
                                            }
                                        }
                                    }
                                });
                        });
                },
                |ui| {
                    let mut clicked = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("支持导出 Word (.doc) 工程计算书直接编辑")
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("关闭").size(11.5).color(theme::TEXT_PRIMARY),
                                    )
                                    .fill(theme::SURFACE_WHITE)
                                    .stroke(Stroke::new(1.0, Color32::from_rgb(148, 163, 184)))
                                    .min_size(egui::vec2(66.0, 24.0)),
                                )
                                .clicked()
                            {
                                clicked = true;
                            }
                        });
                    });
                    clicked
                },
            )
            .unwrap_or(false);
            if close_now {
                close_clicked = true;
            }
        }
        ActiveDialog::BatchMaterialEdit {
            scope,
            target_material,
            last_result,
        } => {
            // 统计当前换材范围匹配的构件列表
            let mut preview_main: Vec<(NodeId, String, MainComponentKind)> = Vec::new();
            let mut preview_att: Vec<(NodeId, String, AttachmentKind)> = Vec::new();
            if let Some(tab) = app.engine.current() {
                for ap in &tab.doc.assemblies {
                    for mc in &ap.main_chain {
                        let mc_hit = match *scope {
                            0 => true,
                            1 => matches!(
                                mc.kind,
                                MainComponentKind::Cylinder { .. }
                                    | MainComponentKind::EllipticalHead { .. }
                                    | MainComponentKind::SphericalDishedHead { .. }
                                    | MainComponentKind::Cone { .. }
                                    | MainComponentKind::SphereShell { .. }
                                    | MainComponentKind::ExpansionJoint { .. }
                                    | MainComponentKind::TankBottom { .. }
                                    | MainComponentKind::TankRoof { .. }
                            ),
                            3 => matches!(
                                mc.kind,
                                MainComponentKind::EquipmentFlange { .. }
                                    | MainComponentKind::Tubesheet { .. }
                                    | MainComponentKind::FlatCover { .. }
                            ),
                            4 => matches!(mc.kind, MainComponentKind::Skirt { .. }),
                            _ => false,
                        };
                        if mc_hit {
                            preview_main.push((mc.id, mc.name.clone(), mc.kind.clone()));
                        }
                        for att in &mc.attachments {
                            let att_hit = match *scope {
                                0 => true,
                                2 => matches!(
                                    att.kind,
                                    AttachmentKind::Nozzle { .. }
                                        | AttachmentKind::Handhole { .. }
                                        | AttachmentKind::SightGlass { .. }
                                        | AttachmentKind::LevelGauge { .. }
                                        | AttachmentKind::DrainAndVentSet { .. }
                                ),
                                4 => matches!(
                                    att.kind,
                                    AttachmentKind::Saddle { .. }
                                        | AttachmentKind::SupportLug { .. }
                                        | AttachmentKind::SupportLeg { .. }
                                        | AttachmentKind::BracketSupport { .. }
                                        | AttachmentKind::SphereColumns { .. }
                                        | AttachmentKind::Platform { .. }
                                        | AttachmentKind::Ladder { .. }
                                ),
                                _ => false,
                            };
                            if att_hit {
                                preview_att.push((att.id, att.name.clone(), att.kind.clone()));
                            }
                        }
                    }
                }
            }
            let total_hits = preview_main.len() + preview_att.len();
            let preview_main_cnt = preview_main.len();
            let preview_att_cnt = preview_att.len();
            let can_ok = total_hits > 0 && !target_material.trim().is_empty();
            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_calc_tools_3",
                "批量换材 · 按构件类别一键替换材料（自动联动密度与重算）",
                [520.0, 345.0],
                &mut keep_open,
                |ui| {
                    gh_group_box(ui, "1. 选择换材范围", |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (idx, lbl) in [
                                (0_u8, "全部构件"),
                                (1, "仅主壳体(筒/封/锥/球)"),
                                (2, "仅接管/人孔"),
                                (3, "仅法兰/管板"),
                                (4, "仅支座/梯台"),
                            ] {
                                ui.radio_value(scope, idx, lbl);
                            }
                        });
                    });
                    ui.add_space(5.0);
                    gh_group_box(ui, "2. 指定目标材料牌号（GB/T 150 材料库）", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("目标材料:");
                            material_picker_ui(ui, "batch_mat_pick", target_material, shell_mat.as_deref(), 150.0);
                            for qm in ["Q345R", "S30408", "S31603", "16MnDR", "Q235B"] {
                                if ui.small_button(qm).clicked() {
                                    *target_material = qm.to_string();
                                }
                            }
                        });
                    });
                    ui.add_space(5.0);
                    ui.label(
                        RichText::new(format!(
                            "当前范围匹配 {total_hits} 个构件（主构件 {preview_main_cnt} 个，附属件 {preview_att_cnt} 个），点击确定将批量换材并入栈 Undo",
                        ))
                        .size(11.0)
                        .color(theme::ACCENT_DARK),
                    );
                    if !last_result.is_empty() {
                        ui.label(RichText::new(last_result.as_str()).size(10.8).color(theme::WORKSHOP_GREEN));
                    }
                },
                |ui| dialog_footer_checked_buttons_ui(ui, false, false, "一键批量换材", can_ok),
            )
            .unwrap_or(DialogAction::None);
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ConfirmClose | DialogAction::ApplyKeepOpen
            ) {
                let mat_clean = target_material.trim().to_string();
                let mut batch_cmds = Vec::with_capacity(total_hits);
                for (id, nm, kind) in preview_main {
                    batch_cmds.push(EngineCommand::UpdateMainComponent {
                        node_id: id,
                        name: nm,
                        material: mat_clean.clone(),
                        kind,
                    });
                }
                for (id, nm, kind) in preview_att {
                    batch_cmds.push(EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: nm,
                        material: mat_clean.clone(),
                        kind,
                    });
                }
                if !batch_cmds.is_empty() {
                    submit_cmd = Some(EngineCommand::BatchTransaction {
                        label: format!("批量修改 {total_hits} 个构件材料为 {mat_clean}"),
                        commands: batch_cmds,
                    });
                }
                *last_result = format!("已提交 {total_hits} 个构件换材为 {mat_clean}");
                close_clicked = true;
            }
        }
        ActiveDialog::BatchLiquidInsulation {
            liquid_ratio,
            insulation_thk_mm,
            insulation_density_kg_m3,
        } => {
            let close_now = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_calc_tools_4",
                "批量液体与保温估算 · 3D 液位联动 + GB/T 8175 保温涂装",
                [560.0, 440.0],
                &mut keep_open,
                |ui| {
                    let (max_h_mm, liq_res, ins_est, fluid_rho) = if let Some(tab) = app.engine.current() {
                        let mh = tab.max_liquid_level_mm();
                        let cur_h = mh * f64::from(*liquid_ratio);
                        let lr = tab.compute_liquid_level(cur_h);
                        let ie = pv_engine::estimate_document_insulation_paint(
                            &tab.doc,
                            *insulation_thk_mm,
                            *insulation_density_kg_m3,
                        );
                        (mh, Some(lr), Some(ie), tab.doc.meta.fluid_density_kg_m3)
                    } else {
                        (0.0, None, None, 1000.0)
                    };

                    gh_group_box(ui, "1. 3D 充液液位与装料重量实时联动", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("液位高度比例:");
                            if ui
                                .add(
                                    egui::Slider::new(liquid_ratio, 0.0..=1.0)
                                        .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
                                )
                                .changed()
                                && let Some(tab) = app.engine.current_mut()
                            {
                                tab.viewport.liquid_level = *liquid_ratio;
                            }
                            for (lbl, r) in [("空", 0.0_f32), ("50%", 0.5), ("80%", 0.8), ("满", 1.0)] {
                                if ui.small_button(lbl).clicked() {
                                    *liquid_ratio = r;
                                    if let Some(tab) = app.engine.current_mut() {
                                        tab.viewport.liquid_level = r;
                                    }
                                }
                            }
                        });
                        if let Some(lr) = liq_res {
                            ui.label(
                                RichText::new(format!(
                                    "液位高: {:.0} / {:.0} mm | 充液体积: {:.3} m³ (充满率 {:.1}%) | 介质密度 {:.0} kg/m³ → 充液重: {:.1} kg",
                                    lr.level_mm,
                                    max_h_mm,
                                    lr.volume_m3,
                                    lr.fill_ratio * 100.0,
                                    fluid_rho,
                                    lr.mass_kg
                                ))
                                .size(10.8)
                                .color(theme::ACCENT_DARK),
                            );
                        }
                    });

                    ui.add_space(6.0);
                    gh_group_box(ui, "2. 整机保温层与防腐涂装批量估算", |ui| {
                        Grid::new("batch_ins_grid").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                            ui.label("保温层厚度 δ(mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(insulation_thk_mm).range(0.0..=300.0).speed(5.0));
                                for t in [50.0, 80.0, 100.0, 150.0] {
                                    if ui.small_button(format!("{t:.0}")).clicked() {
                                        *insulation_thk_mm = t;
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label("保温材密度(kg/m³):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(insulation_density_kg_m3).range(20.0..=500.0).speed(5.0));
                                for (lbl, d) in [("岩棉120", 120.0), ("硅酸铝140", 140.0), ("气凝胶180", 180.0)] {
                                    if ui.small_button(lbl).clicked() {
                                        *insulation_density_kg_m3 = d;
                                    }
                                }
                            });
                            ui.end_row();
                        });
                        if let Some(ie) = ins_est {
                            ui.add_space(4.0);
                            gh_bottom_summary_bar(ui, "整机估算", &[
                                ("裸壳油漆面", format!("{:.2} m²", ie.paint_outer_area_m2), false),
                                ("保温外护皮", format!("{:.2} m²", ie.insulation_outer_area_m2), false),
                                ("保温体积/重", format!("{:.2} m³ / {:.0} kg", ie.insulation_volume_m3, ie.insulation_weight_kg), true),
                                ("油漆用量", format!("{:.1} kg", ie.estimated_paint_kg), false),
                            ]);
                        }
                    });
                },
                |ui| {
                    let mut clicked = false;
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("滑块改动实时同步 3D 液位动画").size(11.0).color(theme::TEXT_MUTED));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(RichText::new("关闭").size(11.5).color(theme::TEXT_PRIMARY))
                                        .fill(theme::SURFACE_WHITE)
                                        .stroke(Stroke::new(1.0, Color32::from_rgb(148, 163, 184)))
                                        .min_size(egui::vec2(66.0, 24.0)),
                                )
                                .clicked()
                            {
                                clicked = true;
                            }
                        });
                    });
                    clicked
                },
            )
            .unwrap_or(false);
            if close_now {
                close_clicked = true;
            }
        }
        ActiveDialog::CustomCalc {
            title,
            formula_expr,
            unit,
            vars,
        } => {
            let mut open_formula_report: Option<pv_engine::FormulaReport> = None;
            let (shell_st, shell_s20) = app
                .engine
                .current()
                .map(|t| t.primary_shell_stresses())
                .unwrap_or((0.0, 0.0));
            let s_t = if shell_st > 0.0 { shell_st } else { 170.0 };
            let s_20 = if shell_s20 > 0.0 { shell_s20 } else { 189.0 };
            let close_now = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_calc_tools_5",
                "自定义工程计算器 · 自定义公式求值与 Word/PDF 计算书生成",
                [590.0, 480.0],
                &mut keep_open,
                |ui| {
                    gh_group_box(ui, "常用容器计算模板（1-click 载入）", |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui.small_button("筒体内压壁厚").clicked() {
                                *title = "圆筒内压计算厚度".to_string();
                                *formula_expr = "P * D / (2 * S * phi - P) + C".to_string();
                                *unit = "mm".to_string();
                                *vars = vec![
                                    ("P".to_string(), design_p.max(0.6)),
                                    ("D".to_string(), app.suggested_diameter_mm()),
                                    ("S".to_string(), s_t),
                                    ("phi".to_string(), weld_phi),
                                    ("C".to_string(), corr_a + 0.8),
                                ];
                            }
                            if ui.small_button("球壳内压壁厚").clicked() {
                                *title = "球壳内压计算厚度".to_string();
                                *formula_expr = "P * D / (4 * S * phi - P) + C".to_string();
                                *unit = "mm".to_string();
                                *vars = vec![
                                    ("P".to_string(), design_p.max(1.6)),
                                    ("D".to_string(), app.suggested_diameter_mm().max(6000.0)),
                                    ("S".to_string(), s_t),
                                    ("phi".to_string(), 1.0),
                                    ("C".to_string(), corr_a + 0.8),
                                ];
                            }
                            if ui.small_button("水压试验压力").clicked() {
                                *title = "液压试验压力 PT".to_string();
                                *formula_expr = "1.25 * P * (S20 / St)".to_string();
                                *unit = "MPa".to_string();
                                *vars = vec![
                                    ("P".to_string(), design_p.max(1.0)),
                                    ("S20".to_string(), s_20),
                                    ("St".to_string(), s_t),
                                ];
                            }
                            if ui.small_button("热膨胀伸长量").clicked() {
                                *title = "筒体轴向热膨胀量".to_string();
                                *formula_expr = "alpha * L * (T - 20) / 1000000".to_string();
                                *unit = "mm".to_string();
                                *vars = vec![
                                    ("alpha".to_string(), 12.2),
                                    ("L".to_string(), 6000.0),
                                    ("T".to_string(), design_t.max(150.0)),
                                ];
                            }
                        });
                    });

                    ui.add_space(5.0);
                    gh_group_box(
                        ui,
                        "公式与变量表（支持 + - * / ^ 及括号）",
                        |ui| {
                            Grid::new("custom_calc_hdr")
                                .num_columns(2)
                                .spacing([8.0, 4.0])
                                .show(ui, |ui| {
                                    ui.label("计算项名称:");
                                    ui.horizontal(|ui| {
                                        ui.add(
                                            egui::TextEdit::singleline(title).desired_width(240.0),
                                        );
                                        ui.label("单位:");
                                        ui.add(
                                            egui::TextEdit::singleline(unit).desired_width(64.0),
                                        );
                                    });
                                    ui.end_row();
                                    ui.label("计算表达式:");
                                    ui.add(
                                        egui::TextEdit::singleline(formula_expr)
                                            .desired_width(370.0),
                                    );
                                    ui.end_row();
                                });
                            ui.add_space(4.0);
                            let mut remove_idx: Option<usize> = None;
                            egui::ScrollArea::vertical()
                                .max_height(135.0)
                                .show(ui, |ui| {
                                    Grid::new("custom_calc_vars")
                                        .num_columns(3)
                                        .spacing([8.0, 4.0])
                                        .show(ui, |ui| {
                                            for (idx, (k, v)) in vars.iter_mut().enumerate() {
                                                ui.add(
                                                    egui::TextEdit::singleline(k)
                                                        .desired_width(90.0),
                                                );
                                                ui.add(egui::DragValue::new(v).speed(0.5));
                                                if ui.small_button("删除").clicked() {
                                                    remove_idx = Some(idx);
                                                }
                                                ui.end_row();
                                            }
                                        });
                                });
                            if let Some(rm) = remove_idx
                                && rm < vars.len()
                            {
                                vars.remove(rm);
                            }
                            if ui.small_button("+ 添加变量").clicked() {
                                vars.push((format!("x{}", vars.len() + 1), 1.0));
                            }
                        },
                    );

                    ui.add_space(5.0);
                    match eval_custom_expr(formula_expr, vars) {
                        Ok(val) => {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("计算结果：{val:.4} {unit}"))
                                        .size(13.0)
                                        .strong()
                                        .color(theme::WORKSHOP_GREEN),
                                );
                                if ui
                                    .small_button("📐 打开公式计算书 (导出 Word/PDF)")
                                    .clicked()
                                {
                                    let sub = substitute_identifier_tokens(formula_expr, vars);
                                    open_formula_report = Some(pv_engine::FormulaReport {
                                        title: format!("自定义工程计算书 — {title}"),
                                        standard_ref: "用户自定义工程公式计算".to_string(),
                                        summary_line: format!("{title} = {val:.4} {unit}"),
                                        sections: vec![pv_engine::FormulaSection {
                                            heading: "一、自定义参数代入与计算结果".to_string(),
                                            steps: vec![pv_engine::FormulaStep {
                                                title: title.clone(),
                                                symbol_lhs: "Result".to_string(),
                                                symbol_rhs: formula_expr.clone(),
                                                substituted_rhs: sub,
                                                result_value: val,
                                                unit: unit.clone(),
                                                status_ok: None,
                                            }],
                                        }],
                                    });
                                }
                            });
                        }
                        Err(err) => {
                            ui.label(
                                RichText::new(format!("表达式语法错误：{err}"))
                                    .size(11.0)
                                    .color(Color32::from_rgb(198, 46, 46)),
                            );
                        }
                    }
                },
                |ui| {
                    let mut clicked = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("可导出并生成 Word (.doc) 计算书")
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("关闭").size(11.5).color(theme::TEXT_PRIMARY),
                                    )
                                    .fill(theme::SURFACE_WHITE)
                                    .stroke(Stroke::new(1.0, Color32::from_rgb(148, 163, 184)))
                                    .min_size(egui::vec2(66.0, 24.0)),
                                )
                                .clicked()
                            {
                                clicked = true;
                            }
                        });
                    });
                    clicked
                },
            )
            .unwrap_or(false);
            if close_now {
                close_clicked = true;
            }
            if let Some(report) = open_formula_report {
                *dlg = ActiveDialog::FormulaCalcView {
                    report,
                    math_mode: true,
                    decimals: 3,
                    export_hint: String::new(),
                };
                keep_open = true;
                close_clicked = false;
            }
        }
        ActiveDialog::QuickSphereCalc {
            mode,
            inner_diameter_mm,
            design_pressure_mpa,
            band_count,
            di_from_model,
            pressure_from_model,
        } => {
            let title = if *mode == 0 {
                "瓜瓣尺寸计算预填 · GB/T 12337"
            } else {
                "球罐强度计算预填 · GB/T 12337"
            };
            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_calc_tools_sphere",
                title,
                [560.0, 320.0],
                &mut keep_open,
                |ui| {
                    gh_group_box(ui, "计算输入（逐项标注来源，确认后才计算）", |ui| {
                        Grid::new("quick_sphere_grid")
                            .num_columns(3)
                            .spacing([10.0, 6.0])
                            .show(ui, |ui| {
                                ui.label("球壳内径 Di (mm):");
                                ui.add(
                                    egui::DragValue::new(inner_diameter_mm)
                                        .range(1000.0..=40000.0)
                                        .speed(100.0),
                                );
                                prefill_source_badge(ui, *di_from_model);
                                ui.end_row();
                                ui.label("设计压力 P (MPa):");
                                ui.add(
                                    egui::DragValue::new(design_pressure_mpa)
                                        .range(0.01..=10.0)
                                        .speed(0.1),
                                );
                                prefill_source_badge(ui, *pressure_from_model);
                                ui.end_row();
                                ui.label("瓜瓣分带数:");
                                ui.add(egui::DragValue::new(band_count).range(3..=5));
                                ui.label(
                                    RichText::new("常用 3 带 / 5 带")
                                        .size(10.5)
                                        .color(theme::TEXT_MUTED),
                                );
                                ui.end_row();
                            });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "〔模型实测〕取自当前文档参数；〔默认假设〕无模型依据，请核对修改后再计算。",
                        )
                        .size(10.8)
                        .color(theme::TEXT_MUTED),
                    );
                },
                |ui| {
                    let mut out = QuickCalcAct::None;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            out = QuickCalcAct::Cancel;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("确定计算").color(Color32::WHITE),
                                )
                                .fill(theme::ACCENT_BLUE),
                            )
                            .clicked()
                        {
                            out = QuickCalcAct::Run;
                        }
                    });
                    out
                },
            )
            .unwrap_or(QuickCalcAct::None);
            match act {
                QuickCalcAct::None => {}
                QuickCalcAct::Cancel => close_clicked = true,
                QuickCalcAct::Run => {
                    submit_cmd = Some(EngineCommand::RunSphereTankCalc {
                        inner_diameter_mm: *inner_diameter_mm,
                        design_pressure_mpa: *design_pressure_mpa,
                        band_count: *band_count,
                    });
                    close_clicked = true;
                }
            }
        }
        ActiveDialog::QuickWoundCalc {
            shell_inner_diameter_mm,
            bundle_height_mm,
            di_from_model,
            height_from_model,
        } => {
            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_calc_tools_wound",
                "绕管换热器缠绕计算预填",
                [560.0, 300.0],
                &mut keep_open,
                |ui| {
                    gh_group_box(ui, "缠绕计算输入（逐项标注来源，确认后才计算）", |ui| {
                        Grid::new("quick_wound_grid")
                            .num_columns(3)
                            .spacing([10.0, 6.0])
                            .show(ui, |ui| {
                                ui.label("壳体内径 Di (mm):");
                                ui.add(
                                    egui::DragValue::new(shell_inner_diameter_mm)
                                        .range(800.0..=6000.0)
                                        .speed(50.0),
                                );
                                prefill_source_badge(ui, *di_from_model);
                                ui.end_row();
                                ui.label("有效缠绕高度 H (mm):");
                                ui.add(
                                    egui::DragValue::new(bundle_height_mm)
                                        .range(500.0..=20000.0)
                                        .speed(100.0),
                                );
                                prefill_source_badge(ui, *height_from_model);
                                ui.end_row();
                            });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "〔模型实测〕取自当前绕管模型筒体/绕管束尺寸；〔默认假设〕无模型依据，请核对修改后再计算。",
                        )
                        .size(10.8)
                        .color(theme::TEXT_MUTED),
                    );
                },
                |ui| {
                    let mut out = QuickCalcAct::None;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            out = QuickCalcAct::Cancel;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("确定计算").color(Color32::WHITE),
                                )
                                .fill(theme::ACCENT_BLUE),
                            )
                            .clicked()
                        {
                            out = QuickCalcAct::Run;
                        }
                    });
                    out
                },
            )
            .unwrap_or(QuickCalcAct::None);
            match act {
                QuickCalcAct::None => {}
                QuickCalcAct::Cancel => close_clicked = true,
                QuickCalcAct::Run => {
                    submit_cmd = Some(EngineCommand::RunWoundTubeCalc {
                        shell_inner_diameter_mm: *shell_inner_diameter_mm,
                        bundle_height_mm: *bundle_height_mm,
                    });
                    close_clicked = true;
                }
            }
        }
        ActiveDialog::QuickStorageTankCalc {
            diameter_mm,
            total_height_mm,
            di_from_model,
            height_from_model,
        } => {
            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_calc_tools_tank",
                "GB 50341 常压储罐计算预填",
                [560.0, 300.0],
                &mut keep_open,
                |ui| {
                    gh_group_box(ui, "储罐核算输入（逐项标注来源，确认后才计算）", |ui| {
                        Grid::new("quick_tank_grid")
                            .num_columns(3)
                            .spacing([10.0, 6.0])
                            .show(ui, |ui| {
                                ui.label("储罐内径 D (mm):");
                                ui.add(
                                    egui::DragValue::new(diameter_mm)
                                        .range(3000.0..=100_000.0)
                                        .speed(100.0),
                                );
                                prefill_source_badge(ui, *di_from_model);
                                ui.end_row();
                                ui.label("罐壁总高 H (mm):");
                                ui.add(
                                    egui::DragValue::new(total_height_mm)
                                        .range(3000.0..=60_000.0)
                                        .speed(100.0),
                                );
                                prefill_source_badge(ui, *height_from_model);
                                ui.end_row();
                            });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "〔模型实测〕取自当前罐壁圈板实测尺寸；〔默认假设〕无模型依据，请核对修改后再计算。",
                        )
                        .size(10.8)
                        .color(theme::TEXT_MUTED),
                    );
                },
                |ui| {
                    let mut out = QuickCalcAct::None;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            out = QuickCalcAct::Cancel;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("确定计算").color(Color32::WHITE),
                                )
                                .fill(theme::ACCENT_BLUE),
                            )
                            .clicked()
                        {
                            out = QuickCalcAct::Run;
                        }
                    });
                    out
                },
            )
            .unwrap_or(QuickCalcAct::None);
            match act {
                QuickCalcAct::None => {}
                QuickCalcAct::Cancel => close_clicked = true,
                QuickCalcAct::Run => {
                    submit_cmd = Some(EngineCommand::RunStorageTankCalc {
                        diameter_mm: *diameter_mm,
                        total_height_mm: *total_height_mm,
                    });
                    close_clicked = true;
                }
            }
        }
        ActiveDialog::BatchPlatformQuick {
            parent_main_id,
            levels,
            start_elevation_mm,
            spacing_mm,
            width_mm,
            standard_code,
        } => {
            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_calc_tools_bplatform",
                "塔器批量平台 · 层数与参数确认 (HG/T 21543)",
                [560.0, 380.0],
                &mut keep_open,
                |ui| {
                    gh_group_box(ui, "批量平台参数（确认/修改后才执行挂载）", |ui| {
                        Grid::new("batch_platform_grid")
                            .num_columns(3)
                            .spacing([10.0, 6.0])
                            .show(ui, |ui| {
                                ui.label("平台层数:");
                                ui.add(egui::DragValue::new(levels).range(1..=40));
                                prefill_source_badge(ui, false);
                                ui.end_row();
                                ui.label("首层起始标高 (mm):");
                                ui.add(
                                    egui::DragValue::new(start_elevation_mm)
                                        .range(2000.0..=80_000.0)
                                        .speed(500.0),
                                );
                                prefill_source_badge(ui, false);
                                ui.end_row();
                                ui.label("层间距 (mm):");
                                ui.add(
                                    egui::DragValue::new(spacing_mm)
                                        .range(2000.0..=20_000.0)
                                        .speed(250.0),
                                );
                                prefill_source_badge(ui, false);
                                ui.end_row();
                                ui.label("平台走道宽度 (mm):");
                                ui.add(
                                    egui::DragValue::new(width_mm)
                                        .range(500.0..=3000.0)
                                        .speed(50.0),
                                );
                                prefill_source_badge(ui, false);
                                ui.end_row();
                            });
                        ui.label(
                            RichText::new(format!("执行标准代号：{standard_code}"))
                                .size(10.8)
                                .color(theme::TEXT_MUTED),
                        );
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("〔默认假设〕取自批量平台统一默认配置，非当前模型实测值；请核对修改后再执行。")
                            .size(10.8)
                            .color(theme::TEXT_MUTED),
                    );
                },
                |ui| {
                    let mut out = QuickCalcAct::None;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            out = QuickCalcAct::Cancel;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("确定批量挂载").color(Color32::WHITE),
                                )
                                .fill(theme::ACCENT_BLUE),
                            )
                            .clicked()
                        {
                            out = QuickCalcAct::Run;
                        }
                    });
                    out
                },
            )
            .unwrap_or(QuickCalcAct::None);
            match act {
                QuickCalcAct::None => {}
                QuickCalcAct::Cancel => close_clicked = true,
                QuickCalcAct::Run => {
                    submit_cmd = Some(EngineCommand::BatchAddTowerPlatforms {
                        parent_main_id: *parent_main_id,
                        levels: *levels,
                        start_elevation_mm: *start_elevation_mm,
                        spacing_mm: *spacing_mm,
                        width_mm: *width_mm,
                        standard_code: standard_code.clone(),
                    });
                    close_clicked = true;
                }
            }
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
    if apply_scheme.is_some() {
        state.apply_scheme = apply_scheme;
    }
    handled
}
