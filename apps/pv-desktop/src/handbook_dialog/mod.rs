//! VCAD 风格「设备主材预设 (`mainmt`)」与「工程规范速查工具箱」可视化弹窗
//!
//! 吸收 VCAD-2024 最高频工程生产力功能：
//! - 主材预设与一键体系切换，新建壳体/接管/法兰/垫片/支座/内件自动继承
//! - GB/T 150.2-2024 按厚度分组许用应力 `[σ]^t` / 弹性模量 `E^t` / 线膨胀系数 `α`
//! - 无缝钢管 Ia/Ib 外径与 SCH20/40/80/160 壁厚 + HG/T 20583 接管最小外伸高度
//! - HG/T 20592-2009 管法兰不同温度下的最大允许工作压力 (MAWP)
//! - 基于当前 3D 模型的油漆/保温工程量与任意液位充液容积速算

mod huyang_tables;
mod tables;

use crate::PvStudioApp;
use egui::{Color32, Context, CornerRadius, Frame, Grid, Margin, RichText, ScrollArea, Stroke};
use pv_engine::{
    EngineCommand, FlangeMatGroup, PIPE_SCHEDULE_TABLE, audit_document_flange_mawp,
    calc_flange_bolt_torque_nm, list_gb150_materials, lookup_flange_mawp_20592,
    lookup_flange_mawp_asme_class, lookup_gb150_material, lookup_pipe_schedule,
    recommend_nozzle_projection_mm,
};
use pv_model::MaterialPreset;
use pv_ui_kit::theme;

/// 工程规范速查工具箱页签（票 4 T4-B：已移除重复 Tab 4「保温与液位」，原位提供一键跳转）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HandbookTab {
    /// GB/T 150.2 材料许用应力 / 弹模 / 线膨胀系数（按厚度分组）
    #[default]
    MaterialStress,
    /// 无缝管 SCH 壁厚与接管最小外伸高度
    PipeSchAndProj,
    /// HG/T 20592 管法兰最大允许工作压力 MAWP
    FlangeMawp,
    /// 人手孔 / 支承式支座 / 补强圈 / 垫片标准原表
    StandardTables,
    /// GB/T 151-2014 管壳式热交换器制造公差 (VCAD httol)
    HxTolerances,
    /// GB/T 150.3 法兰垫片系数 m 与最小设计压紧比压 y (VCAD gasketmy)
    GasketMy,
    /// HG/T 20583 螺栓扳手操作空间 (VCAD bskj)
    WrenchClearance,
    /// API RP 941 纳尔逊曲线抗氢选材与 TSG 21 介质危害分类 (VCAD nelson)
    NelsonAndHazard,
    /// 常用压力容器焊材推荐与 RAL 油漆色卡 (VCAD hjcl / ral)
    WeldAndRal,
    /// 过程设备设计百问与审图避坑速查（国标/行标实战问答）
    DesignQa,
    /// 企业内部防腐衬里与管件标准原表（7 张内部台账）
    EnterpriseLining,
}

/// 工程规范速查工具箱状态
#[derive(Debug, Clone)]
pub struct CodeHandbookState {
    pub active_tab: HandbookTab,
    pub mat_grade: String,
    pub mat_thickness_mm: f64,
    pub mat_temp_c: f64,
    pub pipe_dn_mm: u32,
    pub pipe_pn_mpa: f64,
    pub pipe_insul_mm: f64,
    pub flange_group: FlangeMatGroup,
    pub flange_pn_bar: u32,
    pub flange_temp_c: f64,
    /// 标准原表子页签索引（0=人手孔, 1=支承式支座, 2=补强圈, 3=垫片）
    pub std_table_idx: usize,
    /// 纳尔逊曲线查询温度 (℃)
    pub nelson_temp_c: f64,
    /// 纳尔逊曲线查询氢分压 (MPa)
    pub nelson_h2_mpa: f64,
    /// 介质危害分类检索词
    pub hazard_query: String,
    /// 设计百问关键词检索
    pub qa_query: String,
    /// 设计百问专业分类筛选（空串表示全部）
    pub qa_category: String,
    /// 企标衬里与管件子表索引（0..=6）
    pub huyang_table_idx: usize,
    /// 企标衬里与管件 DN / 工艺筛选关键词
    pub huyang_dn_filter: String,
    /// 螺栓紧固力矩速算：公称直径 d (mm)
    pub bolt_dia_mm: f64,
    /// 螺栓紧固力矩速算：目标预紧应力 (MPa)
    pub bolt_stress_mpa: f64,
    /// 螺栓紧固力矩速算：扭矩系数 K
    pub bolt_friction_k: f64,
}

impl CodeHandbookState {
    #[must_use]
    pub fn from_app(app: &PvStudioApp) -> Self {
        let (mat, temp, pn, flange_group) = app
            .engine
            .current()
            .map(|t| {
                let m = if t.doc.meta.material_preset.shell_plate.is_empty() {
                    "Q345R".to_string()
                } else {
                    t.doc.meta.material_preset.shell_plate.clone()
                };
                let up = m.to_uppercase();
                let f_grp = if up.contains("316") {
                    FlangeMatGroup::Stainless316L
                } else if up.contains("304") || up.contains("321") {
                    FlangeMatGroup::Stainless304
                } else {
                    FlangeMatGroup::CarbonSteel3E0
                };
                (
                    m,
                    t.doc.meta.design_temp_a_c.clamp(20.0, 400.0),
                    t.doc.meta.design_pressure_a_mpa.max(0.6),
                    f_grp,
                )
            })
            .unwrap_or_else(|| {
                (
                    "Q345R".to_string(),
                    100.0,
                    1.6,
                    FlangeMatGroup::CarbonSteel3E0,
                )
            });
        Self {
            active_tab: HandbookTab::MaterialStress,
            mat_grade: mat,
            mat_thickness_mm: 16.0,
            mat_temp_c: temp,
            pipe_dn_mm: 100,
            pipe_pn_mpa: pn,
            pipe_insul_mm: 80.0,
            flange_group,
            flange_pn_bar: 16,
            flange_temp_c: temp,
            std_table_idx: 0,
            nelson_temp_c: temp.max(200.0),
            nelson_h2_mpa: pn.max(2.0),
            hazard_query: String::new(),
            qa_query: String::new(),
            qa_category: String::new(),
            huyang_table_idx: 0,
            huyang_dn_filter: String::new(),
            bolt_dia_mm: 24.0,
            bolt_stress_mpa: 280.0,
            bolt_friction_k: 0.16,
        }
    }
}

/// 渲染「设备主材预设 (`mainmt`)」弹窗
///
/// `dirty`：本帧弹窗内发生过编辑（文本输入由外层统一侦测，此处补充一键套用等
/// 非文本编辑路径），供关闭前「放弃未保存修改」确认使用。
pub fn show_material_preset_window(
    ctx: &Context,
    keep_open: &mut bool,
    preset: &mut MaterialPreset,
    cmds: &mut Vec<pv_engine::AppCommand>,
    dirty: &mut bool,
) -> bool {
    #[derive(Clone, Copy)]
    enum MatPresetBtn {
        None,
        Cancel,
        SaveOnly,
        SaveAndApplyShells,
    }
    let mut close_clicked =
        ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    let footer_btn = crate::dialog_helpers::cad_modal_dialog(
        ctx,
        "pv_dlg_material_preset",
        "设备主材预设（新建元件自动向下继承）",
        [590.0, 395.0],
        keep_open,
        |ui| {
            ui.label(
                RichText::new("一键套用常见压力容器材料体系：")
                    .size(11.5)
                    .strong()
                    .color(theme::ACCENT_DARK),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("碳钢 Q345R 体系").clicked() {
                    *preset = MaterialPreset::carbon_steel_q345r();
                    *dirty = true;
                }
                if ui.small_button("304 不锈钢 (S30408)").clicked() {
                    *preset = MaterialPreset::stainless_s30408();
                    *dirty = true;
                }
                if ui.small_button("316L 耐蚀 (S31603)").clicked() {
                    *preset = MaterialPreset::stainless_s31603();
                    *dirty = true;
                }
                if ui.small_button("低温容器 (16MnDR)").clicked() {
                    *preset = MaterialPreset::low_temp_16mndr();
                    *dirty = true;
                }
                if ui.small_button("不锈钢复合板").clicked() {
                    *preset = MaterialPreset::clad_q345r_s31603();
                    *dirty = true;
                }
            });
            ui.add_space(6.0);
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    Grid::new("mat_preset_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("1. 主壳体 / 封头 / 锥壳钢板:");
                            ui.add(
                                egui::TextEdit::singleline(&mut preset.shell_plate)
                                    .desired_width(220.0),
                            );
                            ui.end_row();
                            ui.label("2. 工艺接管无缝钢管:");
                            ui.add(
                                egui::TextEdit::singleline(&mut preset.nozzle_pipe)
                                    .desired_width(220.0),
                            );
                            ui.end_row();
                            ui.label("3. 设备法兰 / 管板锻件:");
                            ui.add(
                                egui::TextEdit::singleline(&mut preset.flange_forging)
                                    .desired_width(220.0),
                            );
                            ui.end_row();
                            ui.label("4. 双头螺柱 / 紧固件:");
                            ui.add(
                                egui::TextEdit::singleline(&mut preset.fastener_bolt)
                                    .desired_width(220.0),
                            );
                            ui.end_row();
                            ui.label("5. 法兰密封垫片:");
                            ui.add(
                                egui::TextEdit::singleline(&mut preset.gasket).desired_width(220.0),
                            );
                            ui.end_row();
                            ui.label("6. 支座 / 梯子平台结构钢:");
                            ui.add(
                                egui::TextEdit::singleline(&mut preset.support_steel)
                                    .desired_width(220.0),
                            );
                            ui.end_row();
                            ui.label("7. 塔内件 / 视镜 / 液位计:");
                            ui.add(
                                egui::TextEdit::singleline(&mut preset.internal_part)
                                    .desired_width(220.0),
                            );
                            ui.end_row();
                        });
                });
            ui.add_space(6.0);
            ui.label(
                RichText::new("说明：保存后，所有新建筒体、封头、法兰、接管、支座、梯台与批量管口表弹窗均自动继承上述材质。")
                    .size(11.0)
                    .color(theme::TEXT_SECONDARY),
            );
        },
        |ui| {
            let mut picked = MatPresetBtn::None;
            ui.horizontal(|ui| {
                if ui
                    .button("保存并同步替换当前全部主壳体")
                    .on_hover_text(
                        "同时将当前设备已有的筒体、封头、锥壳、球壳统一替换为第 1 项主壳体材料",
                    )
                    .clicked()
                {
                    picked = MatPresetBtn::SaveAndApplyShells;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("取消").clicked() {
                        picked = MatPresetBtn::Cancel;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("保存主材预设").color(Color32::WHITE))
                                .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        picked = MatPresetBtn::SaveOnly;
                    }
                });
            });
            picked
        },
    );
    match footer_btn.unwrap_or(MatPresetBtn::None) {
        MatPresetBtn::SaveAndApplyShells => {
            let info = lookup_gb150_material(&preset.shell_plate, 16.0, 20.0);
            cmds.push(
                EngineCommand::BatchTransaction {
                    label: format!("保存主材预设并统一替换主壳体为 {}", preset.shell_plate),
                    commands: vec![
                        EngineCommand::UpdateMaterialPreset {
                            preset: preset.clone(),
                        },
                        EngineCommand::ApplyMaterialToAllShells {
                            material: preset.shell_plate.clone(),
                            density_kg_m3: info.density_kg_m3,
                        },
                    ],
                }
                .into(),
            );
            close_clicked = true;
        }
        MatPresetBtn::SaveOnly => {
            cmds.push(
                EngineCommand::UpdateMaterialPreset {
                    preset: preset.clone(),
                }
                .into(),
            );
            close_clicked = true;
        }
        MatPresetBtn::Cancel => close_clicked = true,
        MatPresetBtn::None => {}
    }
    close_clicked || !*keep_open
}

/// 渲染「工程规范速查工具箱」弹窗；返回 `true` 表示用户触发了跳转「液位与保温涂装」工具
pub fn show_code_handbook_window(
    app: &PvStudioApp,
    ctx: &Context,
    keep_open: &mut bool,
    state: &mut CodeHandbookState,
) -> bool {
    let mut jump_to_liquid_insul = false;
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        *keep_open = false;
    }
    crate::dialog_helpers::cad_floating_window_canvas(
        ctx,
        "pv_dlg_code_handbook",
        "工程规范速查工具箱",
        [880.0, 560.0],
        keep_open,
        |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::MaterialStress,
                    "1. GB/T 150.2 许用应力",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::PipeSchAndProj,
                    "2. 钢管 SCH 与外伸高",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::FlangeMawp,
                    "3. 法兰温压与紧固",
                );
                if ui
                    .small_button("4. 液位与保温涂装 ↗")
                    .on_hover_text("已与独立 3D「液位与保温涂装」估算工具合流，点击一键跳转")
                    .clicked()
                {
                    jump_to_liquid_insul = true;
                }
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::StandardTables,
                    "5. 标准件原表",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::HxTolerances,
                    "6. 换热器标准与公差",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::GasketMy,
                    "7. 垫片 m/y 值",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::WrenchClearance,
                    "8. 螺栓扳手空间",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::NelsonAndHazard,
                    "9. 纳尔逊曲线与介质危害",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::WeldAndRal,
                    "10. 焊材推荐与 RAL 色卡",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::DesignQa,
                    "11. 设计百问速查",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::EnterpriseLining,
                    "12. 企标衬里与管件",
                );
            });
            ui.separator();

            match state.active_tab {
                HandbookTab::MaterialStress => render_material_stress_tab(ui, state),
                HandbookTab::PipeSchAndProj => render_pipe_sch_tab(ui, state),
                HandbookTab::FlangeMawp => render_flange_mawp_tab(app, ui, state),
                HandbookTab::StandardTables => tables::render_standard_tables_tab(ui, state),
                HandbookTab::HxTolerances => tables::render_hx_tolerances_tab(ui),
                HandbookTab::GasketMy => tables::render_gasket_my_tab(ui),
                HandbookTab::WrenchClearance => tables::render_wrench_clearance_tab(ui),
                HandbookTab::NelsonAndHazard => tables::render_nelson_and_hazard_tab(ui, state),
                HandbookTab::WeldAndRal => tables::render_weld_and_ral_tab(ui),
                HandbookTab::DesignQa => tables::render_design_qa_tab(ui, state),
                HandbookTab::EnterpriseLining => {
                    huyang_tables::render_huyang_enterprise_tab(ui, state);
                }
            }
        },
    );
    jump_to_liquid_insul
}

fn render_material_stress_tab(ui: &mut egui::Ui, state: &mut CodeHandbookState) {
    ui.horizontal_wrapped(|ui| {
        ui.label("材料牌号:");
        egui::ComboBox::from_id_salt("hb_mat_combo")
            .width(120.0)
            .selected_text(&state.mat_grade)
            .show_ui(ui, |ui| {
                for g in list_gb150_materials() {
                    ui.selectable_value(&mut state.mat_grade, g.to_string(), g);
                }
            });
        ui.label("名义厚度 δn(mm):");
        ui.add(
            egui::DragValue::new(&mut state.mat_thickness_mm)
                .range(2.0..=300.0)
                .speed(1.0),
        );
        ui.label("设计温度 t(℃):");
        ui.add(
            egui::DragValue::new(&mut state.mat_temp_c)
                .range(-70.0..=450.0)
                .speed(5.0),
        );
    });
    ui.add_space(6.0);
    let q = lookup_gb150_material(&state.mat_grade, state.mat_thickness_mm, state.mat_temp_c);
    let mat_invalid_reason = if !q.exact_match {
        Some("输入牌号未命中 GB/T 150.2 标准表，当前展示默认 Q345R 参考值".to_string())
    } else {
        q.range_violation.clone()
    };
    Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(1.0, theme::ACCENT_BLUE))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "{} | 厚度分组：{} | 执行标准：{}",
                    q.grade, q.thickness_range_label, q.standard_full
                ))
                .size(12.0)
                .strong()
                .color(theme::ACCENT_DARK),
            );
            ui.add_space(4.0);
            Grid::new("hb_mat_res")
                .num_columns(4)
                .spacing([18.0, 5.0])
                .show(ui, |ui| {
                    ui.label("设计温许用应力 [σ]^t:");
                    let stress_col = if mat_invalid_reason.is_some() {
                        Color32::from_rgb(206, 42, 42)
                    } else {
                        Color32::from_rgb(16, 132, 58)
                    };
                    ui.label(
                        RichText::new(format!("{:.1} MPa", q.sigma_t_mpa))
                            .strong()
                            .color(stress_col),
                    );
                    ui.label("常温 20℃ 许用应力 [σ]:");
                    ui.label(RichText::new(format!("{:.1} MPa", q.sigma_20_mpa)).strong());
                    ui.end_row();

                    ui.label("弹性模量 E^t:");
                    ui.label(RichText::new(format!("{:.0} MPa", q.elastic_modulus_mpa)).strong());
                    ui.label("平均线膨胀系数 α:");
                    ui.label(
                        RichText::new(format!("{:.2} ×10⁻⁶ /℃", q.thermal_expansion_1e6_per_c))
                            .strong(),
                    );
                    ui.end_row();

                    ui.label("典型负偏差 C1:");
                    ui.label(format!("{:.1} mm", q.mill_tolerance_mm));
                    ui.label("密度 / 推荐最高温:");
                    ui.label(format!(
                        "{:.0} kg/m³ / ≤{:.0} ℃",
                        q.density_kg_m3, q.max_temp_c
                    ));
                    ui.end_row();
                });
            if let Some(reason) = &mat_invalid_reason {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("⚠ {reason}"))
                        .size(11.0)
                        .color(Color32::from_rgb(206, 42, 42)),
                );
            }
        });

    ui.add_space(8.0);
    ui.label(
        RichText::new(format!(
            "{}（当前厚度 {}）各温度点许用应力与弹模速查表：",
            q.grade, q.thickness_range_label
        ))
        .size(11.5)
        .strong(),
    );
    ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
        Grid::new("hb_mat_temp_table")
            .striped(true)
            .num_columns(5)
            .spacing([18.0, 4.0])
            .show(ui, |ui| {
                for h in [
                    "温度(℃)",
                    "[σ]^t (MPa)",
                    "弹性模量 E^t (MPa)",
                    "线膨胀系数 α (10⁻⁶/℃)",
                    "相对常温折减",
                ] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for t in [20.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0] {
                    let row = lookup_gb150_material(&state.mat_grade, state.mat_thickness_mm, t);
                    ui.label(format!("{t:.0}"));
                    ui.label(RichText::new(format!("{:.1}", row.sigma_t_mpa)).strong());
                    ui.label(format!("{:.0}", row.elastic_modulus_mpa));
                    ui.label(format!("{:.2}", row.thermal_expansion_1e6_per_c));
                    ui.label(format!(
                        "{:.1}%",
                        (row.sigma_t_mpa / row.sigma_20_mpa.max(1.0)) * 100.0
                    ));
                    ui.end_row();
                }
            });
    });
}

fn render_pipe_sch_tab(ui: &mut egui::Ui, state: &mut CodeHandbookState) {
    ui.horizontal_wrapped(|ui| {
        ui.label("公称通径 DN:");
        ui.add(egui::DragValue::new(&mut state.pipe_dn_mm).range(15..=600));
        ui.label("公称压力 PN(MPa):");
        ui.add(
            egui::DragValue::new(&mut state.pipe_pn_mpa)
                .range(0.25..=16.0)
                .speed(0.2),
        );
        ui.label("保温层厚度(mm):");
        ui.add(
            egui::DragValue::new(&mut state.pipe_insul_mm)
                .range(0.0..=200.0)
                .speed(10.0),
        );
    });
    ui.add_space(6.0);
    let rec_proj = recommend_nozzle_projection_mm(
        f64::from(state.pipe_dn_mm),
        state.pipe_pn_mpa,
        state.pipe_insul_mm,
    );
    if let Some(p) = lookup_pipe_schedule(state.pipe_dn_mm) {
        Frame::new()
            .fill(theme::SURFACE_TOP)
            .stroke(Stroke::new(1.0, theme::ACCENT_BLUE))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "DN{} → Ia大外径 Φ{:.1} / Ib小外径 Φ{:.1} | SCH20={:.2} / SCH40={:.2} / SCH80={:.2} / SCH160={:.2} mm",
                        p.dn_mm, p.od_ia_mm, p.od_ib_mm, p.sch20_mm, p.sch40_mm, p.sch80_mm, p.sch160_mm
                    ))
                    .size(11.5)
                    .strong()
                    .color(theme::ACCENT_DARK),
                );
                ui.label(
                    RichText::new(format!(
                        "HG/T 20583-2020 推荐最小外伸高度（壳体外壁至法兰密封面）：{rec_proj:.0} mm（已计入保温 {:.0}mm 与螺栓拆卸空间）",
                        state.pipe_insul_mm
                    ))
                    .size(11.0)
                    .color(Color32::from_rgb(16, 132, 58)),
                );
            });
    }
    ui.add_space(6.0);
    ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
        Grid::new("hb_pipe_sch_grid")
            .striped(true)
            .num_columns(7)
            .spacing([14.0, 3.0])
            .show(ui, |ui| {
                for h in [
                    "DN",
                    "Ia外径(mm)",
                    "Ib外径(mm)",
                    "SCH20",
                    "SCH40",
                    "SCH80",
                    "SCH160",
                ] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in PIPE_SCHEDULE_TABLE {
                    let hit = r.dn_mm == state.pipe_dn_mm;
                    let col = if hit {
                        theme::ACCENT_DARK
                    } else {
                        theme::TEXT_PRIMARY
                    };
                    ui.label(RichText::new(format!("DN{}", r.dn_mm)).color(col).strong());
                    ui.label(format!("{:.1}", r.od_ia_mm));
                    ui.label(format!("{:.1}", r.od_ib_mm));
                    ui.label(format!("{:.2}", r.sch20_mm));
                    ui.label(RichText::new(format!("{:.2}", r.sch40_mm)).color(col));
                    ui.label(format!("{:.2}", r.sch80_mm));
                    ui.label(format!("{:.2}", r.sch160_mm));
                    ui.end_row();
                }
            });
    });
}

fn render_flange_mawp_tab(app: &PvStudioApp, ui: &mut egui::Ui, state: &mut CodeHandbookState) {
    ScrollArea::vertical().max_height(430.0).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label("法兰材料组:");
            for g in FlangeMatGroup::ALL {
                ui.radio_value(&mut state.flange_group, g, g.label());
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label("公称压力 PN(bar):");
            for pn in [6_u32, 10, 16, 25, 40, 63, 100] {
                ui.selectable_value(&mut state.flange_pn_bar, pn, format!("PN{pn}"));
            }
            ui.separator();
            ui.label("工作温度(℃):");
            ui.add(
                egui::DragValue::new(&mut state.flange_temp_c)
                    .range(20.0..=400.0)
                    .speed(5.0),
            );
        });
        ui.add_space(4.0);
        let mawp =
            lookup_flange_mawp_20592(state.flange_group, state.flange_pn_bar, state.flange_temp_c);
        Frame::new()
            .fill(theme::SURFACE_TOP)
            .stroke(Stroke::new(1.0, theme::ACCENT_BLUE))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::same(8))
            .show(ui, |ui| {
                ui.label(
                    RichText::new(format!(
                        "HG/T 20592-2009 {} | PN{} @ {:.0}℃ → 最大允许工作压力 MAWP = {:.3} MPa",
                        state.flange_group.label(),
                        state.flange_pn_bar,
                        state.flange_temp_c,
                        mawp
                    ))
                    .size(12.0)
                    .strong()
                    .color(Color32::from_rgb(16, 132, 58)),
                );
            });
        ui.add_space(6.0);
        ui.label(
            RichText::new("一、HG/T 20592 PN 系列 & ASME B16.5 / HG/T 20615 Class 系列压力-温度额定值 (MPa)")
                .size(11.5)
                .strong()
                .color(theme::ACCENT_DARK),
        );
        Grid::new("hb_mawp_grid")
            .striped(true)
            .num_columns(8)
            .spacing([12.0, 3.0])
            .show(ui, |ui| {
                for h in [
                    "压力等级",
                    "20℃",
                    "100℃",
                    "150℃",
                    "200℃",
                    "250℃",
                    "300℃",
                    "400℃",
                ] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for pn in [6_u32, 10, 16, 25, 40, 63, 100] {
                    ui.label(
                        RichText::new(format!("PN{pn}"))
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    for t in [20.0, 100.0, 150.0, 200.0, 250.0, 300.0, 400.0] {
                        let v = lookup_flange_mawp_20592(state.flange_group, pn, t);
                        ui.label(format!("{v:.2}"));
                    }
                    ui.end_row();
                }
                for cl in [150_u32, 300, 600, 900, 1500, 2500] {
                    ui.label(
                        RichText::new(format!("CL{cl}"))
                            .strong()
                            .color(Color32::from_rgb(140, 74, 18)),
                    );
                    for t in [20.0, 100.0, 150.0, 200.0, 250.0, 300.0, 400.0] {
                        let v = lookup_flange_mawp_asme_class(state.flange_group, cl, t)
                            .unwrap_or(0.0);
                        ui.label(format!("{v:.2}"));
                    }
                    ui.end_row();
                }
            });

        ui.add_space(10.0);
        ui.label(
            RichText::new("二、法兰螺栓预紧力矩参考估算 (T = K · F · d)")
                .size(11.5)
                .strong()
                .color(theme::ACCENT_DARK),
        );
        ui.horizontal_wrapped(|ui| {
            ui.label("螺栓公称直径 M(mm):");
            ui.add(
                egui::DragValue::new(&mut state.bolt_dia_mm)
                    .range(10.0..=64.0)
                    .speed(2.0),
            );
            ui.label("预紧应力 σ0(MPa):");
            ui.add(
                egui::DragValue::new(&mut state.bolt_stress_mpa)
                    .range(80.0..=450.0)
                    .speed(10.0),
            );
            ui.label("扭矩系数 K:");
            ui.add(
                egui::DragValue::new(&mut state.bolt_friction_k)
                    .range(0.10..=0.25)
                    .speed(0.01),
            );
        });
        if let Some(est) = calc_flange_bolt_torque_nm(
            state.bolt_dia_mm,
            state.bolt_stress_mpa,
            state.bolt_friction_k,
        ) {
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!(
                            "M{:.0} (螺距 {:.2}mm, 应力截面积 {:.1}mm²) → 轴向预紧力 F = {:.1} kN | 推荐紧固力矩 T = {:.0} N·m | 推荐工具：{}",
                            est.bolt_dia_mm,
                            est.pitch_mm,
                            est.tensile_stress_area_mm2,
                            est.axial_preload_kn,
                            est.tightening_torque_nm,
                            est.recommended_tool
                        ))
                        .size(11.2)
                        .strong()
                        .color(theme::ACCENT_DARK),
                    );
                });
        }

        if let Some(tab) = app.engine.current() {
            let audit = audit_document_flange_mawp(&tab.doc);
            if !audit.is_empty() {
                ui.add_space(10.0);
                ui.label(
                    RichText::new(format!(
                        "三、当前设备整机法兰 MAWP 自动校核明细（共 {} 处）",
                        audit.len()
                    ))
                    .size(11.5)
                    .strong()
                    .color(theme::ACCENT_DARK),
                );
                Grid::new("hb_mawp_audit_grid")
                    .striped(true)
                    .num_columns(7)
                    .spacing([10.0, 3.0])
                    .show(ui, |ui| {
                        for h in [
                            "构件",
                            "类别",
                            "压力级",
                            "材质",
                            "设计P/T",
                            "允许MAWP",
                            "判定",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        for row in &audit {
                            ui.label(&row.name);
                            ui.label(&row.kind_label);
                            ui.label(&row.rating_label);
                            ui.label(&row.material);
                            ui.label(format!(
                                "{:.2}MPa / {:.0}℃",
                                row.design_pressure_mpa, row.design_temp_c
                            ));
                            ui.label(format!("{:.3} MPa", row.allowable_mawp_mpa));
                            let (txt, col) = if row.passed {
                                (
                                    format!("合格 (+{:.2})", row.margin_mpa),
                                    Color32::from_rgb(16, 132, 58),
                                )
                            } else {
                                (
                                    format!("超压 ({:.2})", row.margin_mpa),
                                    Color32::from_rgb(206, 42, 42),
                                )
                            };
                            ui.label(RichText::new(txt).strong().color(col));
                            ui.end_row();
                        }
                    });
            }
        }
    });
}
