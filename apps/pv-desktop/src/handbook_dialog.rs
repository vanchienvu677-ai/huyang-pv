//! VCAD 风格「设备主材预设 (`mainmt`)」与「工程规范速查工具箱」可视化弹窗
//!
//! 吸收 VCAD-2024 最高频工程生产力功能：
//! - 主材预设与一键体系切换，新建壳体/接管/法兰/垫片/支座/内件自动继承
//! - GB/T 150.2-2024 按厚度分组许用应力 `[σ]^t` / 弹性模量 `E^t` / 线膨胀系数 `α`
//! - 无缝钢管 Ia/Ib 外径与 SCH20/40/80/160 壁厚 + HG/T 20583 接管最小外伸高度
//! - HG/T 20592-2009 管法兰不同温度下的最大允许工作压力 (MAWP)
//! - 基于当前 3D 模型的油漆/保温工程量与任意液位充液容积速算

use crate::PvStudioApp;
use egui::{Color32, Context, CornerRadius, Frame, Grid, Margin, RichText, ScrollArea, Stroke};
use pv_engine::{
    EngineCommand, FlangeMatGroup, PIPE_SCHEDULE_TABLE, estimate_document_insulation_paint,
    list_gb150_materials, lookup_flange_mawp_20592, lookup_gb150_material, lookup_pipe_schedule,
    recommend_nozzle_projection_mm,
};
use pv_model::MaterialPreset;
use pv_standards::{
    ANCHOR_BOLT_SPECS, ASME_CLASS_FLANGE_STANDARDS, BRACKET_SUPPORT_STANDARDS,
    BREATHER_ARRESTOR_STANDARDS, CLASS_SPIRAL_GASKET_STANDARDS, DESIGN_QA_TABLE, ELBOW_45_SPECS,
    FLANGE_BOLT_SET_STANDARDS, FORGED_FITTING_SPECS, GASKET_MY_TABLE, GASKET_STANDARDS,
    HX_TOLERANCE_TABLE, KAMMPROFILE_GASKET_STANDARDS, LEVEL_GAUGE_STANDARDS, LINING_FLANGE_SPECS,
    MANHOLE_HANDHOLE_STANDARDS, MEDIUM_HAZARD_TABLE, NELSON_CURVE_TABLE, PIPE_CAP_SPECS,
    RAL_PAINT_TABLE, REDUCER_SPECS, REINFORCING_PAD_STANDARDS, RING_JOINT_GASKET_STANDARDS,
    RUPTURE_DISC_STANDARDS, SAFETY_VALVE_STANDARDS, SMALL_ACCESSORY_STANDARDS,
    STRUCTURAL_SECTION_STANDARDS, StandardsCatalog, TANK_HATCH_STANDARDS, TEE_SPECS,
    VENT_HOLE_BOSS_SPECS, VESSEL_GASKET_STANDARDS, WELD_CONSUMABLE_TABLE, WRENCH_CLEARANCE_TABLE,
    recommend_nelson_steel,
};
use pv_ui_kit::theme;

/// 工程规范速查工具箱 10 大页签（对齐 VCAD-2024 & GHPV-2025 工程工具箱）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HandbookTab {
    /// GB/T 150.2 材料许用应力 / 弹模 / 线膨胀系数（按厚度分组）
    #[default]
    MaterialStress,
    /// 无缝管 SCH 壁厚与接管最小外伸高度
    PipeSchAndProj,
    /// HG/T 20592 管法兰最大允许工作压力 MAWP
    FlangeMawp,
    /// 当前设备油漆/保温工程量与液位容积速算
    InsulationAndLiquid,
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
    pub insul_thickness_mm: f64,
    pub insul_density_kg_m3: f64,
    pub liquid_level_mm: f64,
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
}

impl CodeHandbookState {
    #[must_use]
    pub fn from_app(app: &PvStudioApp) -> Self {
        let (mat, temp, pn, init_lvl, flange_group) = app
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
                let max_lvl = t.max_liquid_level_mm();
                let lvl = if max_lvl > 0.0 {
                    ((max_lvl * 0.5) / 50.0).round() * 50.0
                } else {
                    1000.0
                };
                (
                    m,
                    t.doc.meta.design_temp_a_c.clamp(20.0, 400.0),
                    t.doc.meta.design_pressure_a_mpa.max(0.6),
                    lvl,
                    f_grp,
                )
            })
            .unwrap_or_else(|| {
                (
                    "Q345R".to_string(),
                    100.0,
                    1.6,
                    1000.0,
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
            insul_thickness_mm: 80.0,
            insul_density_kg_m3: 120.0,
            liquid_level_mm: init_lvl,
            std_table_idx: 0,
            nelson_temp_c: temp.max(200.0),
            nelson_h2_mpa: pn.max(2.0),
            hazard_query: String::new(),
            qa_query: String::new(),
            qa_category: String::new(),
        }
    }
}

/// 渲染「设备主材预设 (`mainmt`)」弹窗
pub fn show_material_preset_window(
    ctx: &Context,
    keep_open: &mut bool,
    preset: &mut MaterialPreset,
    cmds: &mut Vec<EngineCommand>,
) -> bool {
    let mut close_clicked = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    egui::Window::new("设备主材预设 — 借鉴 VCAD mainmt（新建元件自动向下继承）")
        .open(keep_open)
        .collapsible(false)
        .constrain(true)
        .resizable(false)
        .fixed_size(crate::dialog_helpers::gh_window_clamp_size(ctx, 560.0, 360.0))
        .show(ctx, |ui| {
            ui.label(
                RichText::new("一键套用常见压力容器材料体系：")
                    .size(11.5)
                    .strong()
                    .color(theme::ACCENT_DARK),
            );
            ui.horizontal_wrapped(|ui| {
                if ui.small_button("碳钢 Q345R 体系").clicked() {
                    *preset = MaterialPreset::carbon_steel_q345r();
                }
                if ui.small_button("304 不锈钢 (S30408)").clicked() {
                    *preset = MaterialPreset::stainless_s30408();
                }
                if ui.small_button("316L 耐蚀 (S31603)").clicked() {
                    *preset = MaterialPreset::stainless_s31603();
                }
                if ui.small_button("低温容器 (16MnDR)").clicked() {
                    *preset = MaterialPreset::low_temp_16mndr();
                }
                if ui.small_button("不锈钢复合板").clicked() {
                    *preset = MaterialPreset::clad_q345r_s31603();
                }
            });
            ui.add_space(6.0);
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(10))
                .show(ui, |ui| {
                    Grid::new("mat_preset_grid")
                        .num_columns(2)
                        .spacing([12.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("1. 主壳体 / 封头 / 锥壳钢板:");
                            ui.add(egui::TextEdit::singleline(&mut preset.shell_plate).desired_width(220.0));
                            ui.end_row();
                            ui.label("2. 工艺接管无缝钢管:");
                            ui.add(egui::TextEdit::singleline(&mut preset.nozzle_pipe).desired_width(220.0));
                            ui.end_row();
                            ui.label("3. 设备法兰 / 管板锻件:");
                            ui.add(egui::TextEdit::singleline(&mut preset.flange_forging).desired_width(220.0));
                            ui.end_row();
                            ui.label("4. 双头螺柱 / 紧固件:");
                            ui.add(egui::TextEdit::singleline(&mut preset.fastener_bolt).desired_width(220.0));
                            ui.end_row();
                            ui.label("5. 法兰密封垫片:");
                            ui.add(egui::TextEdit::singleline(&mut preset.gasket).desired_width(220.0));
                            ui.end_row();
                            ui.label("6. 支座 / 梯子平台结构钢:");
                            ui.add(egui::TextEdit::singleline(&mut preset.support_steel).desired_width(220.0));
                            ui.end_row();
                            ui.label("7. 塔内件 / 视镜 / 液位计:");
                            ui.add(egui::TextEdit::singleline(&mut preset.internal_part).desired_width(220.0));
                            ui.end_row();
                        });
                });
            ui.add_space(6.0);
            ui.label(
                RichText::new("说明：保存后，所有新建筒体、封头、法兰、接管、支座、梯台与批量管口表弹窗均自动继承上述材质。")
                    .size(11.0)
                    .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui
                    .button("保存并同步替换当前全部主壳体")
                    .on_hover_text("同时将当前设备已有的筒体、封头、锥壳、球壳统一替换为第 1 项主壳体材料")
                    .clicked()
                {
                    let info = lookup_gb150_material(&preset.shell_plate, 16.0, 20.0);
                    cmds.push(EngineCommand::BatchTransaction {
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
                    });
                    close_clicked = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("取消").clicked() {
                        close_clicked = true;
                    }
                    if ui
                        .add(
                            egui::Button::new(RichText::new("保存主材预设").color(Color32::WHITE))
                                .fill(theme::ACCENT_BLUE),
                        )
                        .clicked()
                    {
                        cmds.push(EngineCommand::UpdateMaterialPreset {
                            preset: preset.clone(),
                        });
                        close_clicked = true;
                    }
                });
            });
        });
    close_clicked
}

/// 渲染「工程规范速查工具箱」弹窗
pub fn show_code_handbook_window(
    app: &PvStudioApp,
    ctx: &Context,
    keep_open: &mut bool,
    state: &mut CodeHandbookState,
) {
    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        *keep_open = false;
    }
    egui::Window::new("工程规范速查工具箱 — GB/T 150 · GB/T 151 · SCH · MAWP · 垫片m/y · 扳手空间 · 纳尔逊曲线")
        .open(keep_open)
        .collapsible(false)
        .constrain(true)
        .resizable(true)
        .default_size(crate::dialog_helpers::gh_window_clamp_size(ctx, 880.0, 550.0))
        .show(ctx, |ui| {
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
                    "3. 法兰 MAWP",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::InsulationAndLiquid,
                    "4. 保温油漆与液位",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::StandardTables,
                    "5. 标准件原表",
                );
                ui.selectable_value(
                    &mut state.active_tab,
                    HandbookTab::HxTolerances,
                    "6. 换热器公差 (GB/T 151)",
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
            });
            ui.separator();

            match state.active_tab {
                HandbookTab::MaterialStress => render_material_stress_tab(ui, state),
                HandbookTab::PipeSchAndProj => render_pipe_sch_tab(ui, state),
                HandbookTab::FlangeMawp => render_flange_mawp_tab(ui, state),
                HandbookTab::InsulationAndLiquid => render_insulation_liquid_tab(app, ui, state),
                HandbookTab::StandardTables => render_standard_tables_tab(ui, state),
                HandbookTab::HxTolerances => render_hx_tolerances_tab(ui),
                HandbookTab::GasketMy => render_gasket_my_tab(ui),
                HandbookTab::WrenchClearance => render_wrench_clearance_tab(ui),
                HandbookTab::NelsonAndHazard => render_nelson_and_hazard_tab(ui, state),
                HandbookTab::WeldAndRal => render_weld_and_ral_tab(ui),
                HandbookTab::DesignQa => render_design_qa_tab(ui, state),
            }
        });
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
                    ui.label(format!("{:.0} kg/m³ / ≤{:.0} ℃", q.density_kg_m3, q.max_temp_c));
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
                for h in ["温度(℃)", "[σ]^t (MPa)", "弹性模量 E^t (MPa)", "线膨胀系数 α (10⁻⁶/℃)", "相对常温折减"] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for t in [20.0, 100.0, 150.0, 200.0, 250.0, 300.0, 350.0, 400.0] {
                    let row = lookup_gb150_material(&state.mat_grade, state.mat_thickness_mm, t);
                    ui.label(format!("{t:.0}"));
                    ui.label(RichText::new(format!("{:.1}", row.sigma_t_mpa)).strong());
                    ui.label(format!("{:.0}", row.elastic_modulus_mpa));
                    ui.label(format!("{:.2}", row.thermal_expansion_1e6_per_c));
                    ui.label(format!("{:.1}%", (row.sigma_t_mpa / row.sigma_20_mpa.max(1.0)) * 100.0));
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
                for h in ["DN", "Ia外径(mm)", "Ib外径(mm)", "SCH20", "SCH40", "SCH80", "SCH160"] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in PIPE_SCHEDULE_TABLE {
                    let hit = r.dn_mm == state.pipe_dn_mm;
                    let col = if hit { theme::ACCENT_DARK } else { theme::TEXT_PRIMARY };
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

fn render_flange_mawp_tab(ui: &mut egui::Ui, state: &mut CodeHandbookState) {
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
    ui.add_space(6.0);
    let mawp = lookup_flange_mawp_20592(state.flange_group, state.flange_pn_bar, state.flange_temp_c);
    Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(1.0, theme::ACCENT_BLUE))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "HG/T 20592-2009 {} | PN{} @ {:.0}℃ → 最大允许工作压力 MAWP = {:.3} MPa",
                    state.flange_group.label(),
                    state.flange_pn_bar,
                    state.flange_temp_c,
                    mawp
                ))
                .size(12.5)
                .strong()
                .color(Color32::from_rgb(16, 132, 58)),
            );
        });
    ui.add_space(6.0);
    ScrollArea::vertical().max_height(250.0).show(ui, |ui| {
        Grid::new("hb_mawp_grid")
            .striped(true)
            .num_columns(8)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                for h in ["压力等级", "20℃", "100℃", "150℃", "200℃", "250℃", "300℃", "400℃"] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for pn in [6_u32, 10, 16, 25, 40, 63, 100] {
                    ui.label(RichText::new(format!("PN{pn}")).strong().color(theme::ACCENT_DARK));
                    for t in [20.0, 100.0, 150.0, 200.0, 250.0, 300.0, 400.0] {
                        let v = lookup_flange_mawp_20592(state.flange_group, pn, t);
                        ui.label(format!("{v:.2}"));
                    }
                    ui.end_row();
                }
            });
    });
}

fn render_insulation_liquid_tab(
    app: &PvStudioApp,
    ui: &mut egui::Ui,
    state: &mut CodeHandbookState,
) {
    let Some(tab) = app.engine.current() else {
        ui.label("当前无打开的设备文档。");
        return;
    };
    ui.label(
        RichText::new("一、当前设备油漆与保温工程量估算（借鉴 VCAD baow，直接基于 3D 主壳体几何）")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.horizontal_wrapped(|ui| {
        ui.label("保温层厚 δ(mm):");
        ui.add(
            egui::DragValue::new(&mut state.insul_thickness_mm)
                .range(0.0..=250.0)
                .speed(5.0),
        );
        ui.label("保温材料密度(kg/m³):");
        ui.add(
            egui::DragValue::new(&mut state.insul_density_kg_m3)
                .range(40.0..=400.0)
                .speed(10.0),
        );
        for (lbl, rho) in [("岩棉 120", 120.0), ("硅酸铝 160", 160.0), ("聚氨酯 60", 60.0)] {
            if ui.small_button(lbl).clicked() {
                state.insul_density_kg_m3 = rho;
            }
        }
    });
    let est = estimate_document_insulation_paint(
        &tab.doc,
        state.insul_thickness_mm,
        state.insul_density_kg_m3,
    );
    Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            Grid::new("hb_insul_grid")
                .num_columns(4)
                .spacing([16.0, 4.0])
                .show(ui, |ui| {
                    ui.label("裸壳油漆外表面积:");
                    ui.label(RichText::new(format!("{:.2} m²", est.paint_outer_area_m2)).strong());
                    ui.label("估算油漆用量(两底两面):");
                    ui.label(RichText::new(format!("{:.1} kg", est.estimated_paint_kg)).strong());
                    ui.end_row();
                    ui.label("保温层外护皮面积:");
                    ui.label(
                        RichText::new(format!("{:.2} m²", est.insulation_outer_area_m2))
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    ui.label("保温体积 / 估算总重:");
                    ui.label(
                        RichText::new(format!(
                            "{:.3} m³ / {:.1} kg",
                            est.insulation_volume_m3, est.insulation_weight_kg
                        ))
                        .strong()
                        .color(Color32::from_rgb(16, 132, 58)),
                    );
                    ui.end_row();
                });
        });

    ui.add_space(10.0);
    ui.label(
        RichText::new("二、当前设备任意液位充液体积与充装系数速算（借鉴 VCAD ywtj）")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    let max_h = tab.max_liquid_level_mm();
    let slider_max = if max_h > 0.0 { max_h } else { 35000.0 };
    if max_h > 0.0 {
        state.liquid_level_mm = state.liquid_level_mm.clamp(0.0, max_h);
    }
    ui.horizontal_wrapped(|ui| {
        ui.label("设定液位高度 H(mm):");
        ui.add(
            egui::DragValue::new(&mut state.liquid_level_mm)
                .range(0.0..=slider_max)
                .speed(50.0),
        );
        if max_h > 0.0 {
            ui.label(
                RichText::new(format!("/ {max_h:.0} mm"))
                    .size(11.0)
                    .color(theme::TEXT_SECONDARY),
            );
            for (lbl, ratio) in [("空", 0.0), ("50%", 0.5), ("80%", 0.8), ("满", 1.0)] {
                if ui.small_button(lbl).clicked() {
                    state.liquid_level_mm = (max_h * ratio).round();
                }
            }
        }
        ui.label(format!("介质密度: {:.0} kg/m³", tab.doc.meta.fluid_density_kg_m3));
    });
    let liq = tab.compute_liquid_level(state.liquid_level_mm);
    let hydro_mpa = (tab.doc.meta.fluid_density_kg_m3 * 9.80665 * (liq.level_mm / 1000.0)) / 1.0e6;
    Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "充液体积: {:.3} m³ | 介质质量: {:.1} kg | 充装系数: {:.1}% | 底部静液柱压: {:.4} MPa",
                        liq.volume_m3,
                        liq.mass_kg,
                        liq.fill_ratio * 100.0,
                        hydro_mpa,
                    ))
                    .size(11.5)
                    .strong()
                    .color(theme::ACCENT_DARK),
                );
            });
        });
}

fn render_standard_tables_tab(ui: &mut egui::Ui, state: &mut CodeHandbookState) {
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
            (9, "防腐衬里专用件 (湖阳)"),
            (10, "液位计/安全泄放/呼吸阻火"),
            (11, "设备法兰垫片/小附件 (NB/T 47024~47026)"),
        ] {
            ui.selectable_value(&mut state.std_table_idx, idx, lbl);
        }
    });
    ui.add_space(6.0);
    ScrollArea::both().max_height(330.0).show(ui, |ui| match state.std_table_idx {
        0 => {
            Grid::new("hb_mh_grid")
                .striped(true)
                .num_columns(8)
                .spacing([12.0, 4.0])
                .show(ui, |ui| {
                    for h in ["标准号", "类型", "DN", "PN(MPa)", "筒节外径×厚", "法兰外径", "螺栓", "质量(kg)"] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for r in MANHOLE_HANDHOLE_STANDARDS {
                        ui.label(r.standard);
                        ui.label(r.kind_label);
                        ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                        ui.label(if r.pn_mpa <= 0.0 { "常压".to_string() } else { format!("{:.1}", r.pn_mpa) });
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
                    for h in ["标准号", "型式/号", "最大载荷(kN)", "高度H", "底板W×L", "底板×筋板厚", "地脚螺栓", "单重(kg)"] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for r in BRACKET_SUPPORT_STANDARDS {
                        ui.label(r.standard);
                        ui.label(RichText::new(format!("{}型 #{}号", r.support_type, r.size_no)).strong());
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
                .num_columns(7)
                .spacing([14.0, 4.0])
                .show(ui, |ui| {
                    for h in ["标准号", "接管DN", "管外径d0", "内径d1", "外径D2", "推荐厚/检漏孔", "单重(kg)"] {
                        ui.label(RichText::new(h).strong());
                    }
                    ui.end_row();
                    for r in REINFORCING_PAD_STANDARDS {
                        ui.label(r.standard);
                        ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                        ui.label(format!("{:.1}", r.nozzle_od_mm));
                        ui.label(format!("{:.0}", r.pad_id_mm));
                        ui.label(format!("{:.0}", r.pad_od_mm));
                        ui.label(format!("{:.0}mm / {}", r.typical_thk_mm, r.telltale_hole));
                        ui.label(format!("{:.2}", r.mass_kg));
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
                    for h in ["标准号", "垫片型式", "DN", "PN(bar)", "内径d1", "密封外径d2", "外环d4/厚", "单重(kg)"] {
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
                        ui.label(format!("{:.0} / {:.1}mm", r.outer_ring_od_mm, r.thickness_mm));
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
                    for h in ["标准号", "磅级", "NPS/DN", "外径D", "节圆K", "孔数×孔径", "美标螺柱", "厚C/RF", "单重(kg)"] {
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
                    for h in ["标准号", "代号", "DN", "公称压力", "外径D", "节圆K", "螺栓数×孔径", "厚C/总高H", "密封面d", "理论单重(kg)"] {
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
                        ui.label(format!("{:.1}", r.estimated_mass_kg()));
                        ui.end_row();
                    }
                });
        }
        6 => {
            ui.label(RichText::new("一、45° 长半径弯头 (GB/T 12459-2025)").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_e45_grid").striped(true).num_columns(5).spacing([14.0, 3.0]).show(ui, |ui| {
                for h in ["DN", "A系列外径", "中心距B(mm)", "STD壁厚", "单重(kg)"] { ui.label(RichText::new(h).strong()); }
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
            ui.label(RichText::new("二、等径/异径三通与大小头/管帽 (GB/T 12459-2025)").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_tee_red_grid").striped(true).num_columns(5).spacing([14.0, 3.0]).show(ui, |ui| {
                for h in ["品类", "规格", "结构尺寸(mm)", "单重(kg)", "执行标准"] { ui.label(RichText::new(h).strong()); }
                ui.end_row();
                for r in TEE_SPECS {
                    ui.label("三通");
                    ui.label(RichText::new(format!("DN{}×{}", r.run_dn_mm, r.branch_dn_mm)).strong());
                    ui.label(format!("C={:.0} / M={:.0}", r.run_center_to_end_c_mm, r.branch_center_to_end_m_mm));
                    ui.label(format!("{:.2}", r.unit_weight_kg));
                    ui.label(r.standard);
                    ui.end_row();
                }
                for r in REDUCER_SPECS {
                    ui.label("大小头");
                    ui.label(RichText::new(format!("DN{}×{}", r.large_dn_mm, r.small_dn_mm)).strong());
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
            ui.label(RichText::new("三、锻制半管接头 / 管箍 / 丝堵 (GB/T 14383-2021 Class 3000)").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_forged_fit_grid").striped(true).num_columns(6).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["型式", "DN", "压力级", "外径D", "总长L", "单重(kg)"] { ui.label(RichText::new(h).strong()); }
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
            ui.label(RichText::new("一、管法兰成套紧固件 (HG/T 20613 / HG/T 20634-2009)").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_bolt_set_grid").striped(true).num_columns(7).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["体系/压力", "DN", "螺栓规格", "数量", "螺柱长L", "单套/成套重(kg)", "标准"] { ui.label(RichText::new(h).strong()); }
                ui.end_row();
                for r in FLANGE_BOLT_SET_STANDARDS {
                    ui.label(format!("{}{}", r.series, r.pressure_rating));
                    ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                    ui.label(r.bolt_size);
                    ui.label(format!("{}", r.bolt_count));
                    ui.label(format!("{:.0}", r.stud_length_mm));
                    ui.label(format!("{:.2} / {:.2}", r.unit_set_weight_kg, r.total_weight_kg()));
                    ui.label(r.standard);
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new("二、地脚螺栓 (GB/T 799-2020)").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_anchor_grid").striped(true).num_columns(6).spacing([14.0, 3.0]).show(ui, |ui| {
                for h in ["规格", "推荐埋深L(mm)", "有效截面积As(mm²)", "底板孔径(mm)", "参考单重(kg)", "标准"] { ui.label(RichText::new(h).strong()); }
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
            Grid::new("hb_steel_sec_grid").striped(true).num_columns(8).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["型号", "高h×宽b", "腰厚×腿厚", "截面积(cm²)", "米重(kg/m)", "Ix(cm⁴)", "Wx(cm³)", "标准"] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in STRUCTURAL_SECTION_STANDARDS {
                    ui.label(RichText::new(r.designation).strong().color(theme::ACCENT_DARK));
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
            ui.label(RichText::new("一、防腐衬里法兰翻边与螺栓加长 ΔL 规范").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_lining_flg_grid").striped(true).num_columns(7).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["DN", "翻边外径", "PTFE/PO/衬胶厚", "螺栓加长ΔL", "推荐垫片", "翻边附重(kg)", "备注"] { ui.label(RichText::new(h).strong()); }
                ui.end_row();
                for r in LINING_FLANGE_SPECS {
                    ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                    ui.label(format!("Φ{:.0}", r.flare_od_mm));
                    ui.label(format!("{:.1}/{:.1}/{:.1}mm", r.ptfe_flare_thk_mm, r.po_flare_thk_mm, r.rubber_flare_thk_mm));
                    ui.label(RichText::new(format!("+{:.0}mm", r.bolt_length_extra_mm)).strong().color(Color32::from_rgb(16, 132, 58)));
                    ui.label(r.recommended_gasket);
                    ui.label(format!("{:.2}", r.flare_extra_weight_kg));
                    ui.label("翻边压覆 RF");
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new("二、防腐衬里通气检漏孔（信号孔）工艺红线表").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_vent_grid").striped(true).num_columns(5).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["衬里工艺", "允许开孔", "孔径/短管", "布孔规范", "单重(kg)"] { ui.label(RichText::new(h).strong()); }
                ui.end_row();
                for r in VENT_HOLE_BOSS_SPECS {
                    ui.label(RichText::new(r.lining_code).strong());
                    let col = if r.vent_hole_allowed { Color32::from_rgb(16, 132, 58) } else { Color32::from_rgb(198, 46, 46) };
                    ui.label(RichText::new(if r.vent_hole_allowed { "必须/允许" } else { "严禁开孔" }).strong().color(col));
                    ui.label(format!("Φ{:.0} / {}", r.hole_dia_mm, r.boss_spec));
                    ui.label(r.spacing_rule);
                    ui.label(format!("{:.2}", r.unit_weight_kg));
                    ui.end_row();
                }
            });
        }
        10 => {
            ui.label(RichText::new("一、液位计 (HG/T 21584 / 21588-2016)").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_lg_grid").striped(true).num_columns(6).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["型式", "法兰DN", "PN(bar)", "中心距C(mm)", "成套重(kg)", "标准"] { ui.label(RichText::new(h).strong()); }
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
            ui.label(RichText::new("二、安全阀 (GB/T 12243-2021) 与爆破片 (GB/T 567.1-2012)").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_sv_rd_grid").striped(true).num_columns(6).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["品类", "规格", "PN(bar)", "关键尺寸(mm)", "单重(kg)", "标准"] { ui.label(RichText::new(h).strong()); }
                ui.end_row();
                for r in SAFETY_VALVE_STANDARDS {
                    ui.label("弹簧安全阀");
                    ui.label(format!("DN{}×{}", r.inlet_dn_mm, r.outlet_dn_mm));
                    ui.label(format!("PN{}", r.pn_bar));
                    ui.label(format!("d0={:.0} H1={:.0} L1={:.0}", r.orifice_dia_mm, r.inlet_to_center_mm, r.outlet_to_center_mm));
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
            ui.label(RichText::new("三、呼吸阀/阻火器与储罐透光/量油/清扫孔").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_br_hatch_grid").striped(true).num_columns(5).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["品类", "规格", "尺寸(mm)", "单重(kg)", "标准"] { ui.label(RichText::new(h).strong()); }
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
            ui.label(RichText::new("一、设备法兰专用垫片 (NB/T 47024~47026-2012)").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_vg_grid").striped(true).num_columns(7).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["标准号", "型式", "DN", "PN上限", "内径×外径", "厚度", "单重(kg)"] { ui.label(RichText::new(h).strong()); }
                ui.end_row();
                for r in VESSEL_GASKET_STANDARDS {
                    ui.label(r.standard);
                    ui.label(format!("{:?}", r.kind));
                    ui.label(RichText::new(format!("DN{}", r.dn_mm)).strong());
                    ui.label(format!("PN{}", r.max_pn_bar));
                    ui.label(format!("{:.0}×{:.0}", r.inner_dia_mm, r.outer_dia_mm));
                    ui.label(format!("{:.1}mm", r.thickness_mm));
                    ui.label(format!("{:.2}", r.unit_weight_kg));
                    ui.end_row();
                }
            });
            ui.add_space(6.0);
            ui.label(RichText::new("二、美标 Class 缠绕式垫片 (HG/T 20631-2009 / ASME B16.20)").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_cls_spiral_grid").striped(true).num_columns(7).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["磅级", "DN", "内环d1", "缠绕外径d3", "外环d4", "厚(mm)", "单重(kg)"] { ui.label(RichText::new(h).strong()); }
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
            ui.label(RichText::new("三、金属齿形组合垫片 (HG/T 20611-2009)").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_kamm_grid").striped(true).num_columns(6).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["DN", "PN(bar)", "内径d1", "外环d3", "金属芯厚(mm)", "单重(kg)"] { ui.label(RichText::new(h).strong()); }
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
            ui.label(RichText::new("四、RTJ 八角金属环垫 (HG/T 20612-2009 / ASME B16.20)").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_rtj_grid").striped(true).num_columns(7).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["环号", "DN", "适用磅级", "节圆P(mm)", "宽A(mm)", "高H(mm)", "单重(kg)"] { ui.label(RichText::new(h).strong()); }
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
            ui.label(RichText::new("五、容器常用小附件 (HG/T 20583 / SH/T 3098)").strong().color(theme::ACCENT_DARK));
            Grid::new("hb_small_acc_grid").striped(true).num_columns(6).spacing([12.0, 3.0]).show(ui, |ui| {
                for h in ["代号", "名称", "规格尺寸", "推荐材质", "单重(kg)", "标准"] { ui.label(RichText::new(h).strong()); }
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

fn render_hx_tolerances_tab(ui: &mut egui::Ui) {
    ui.label(
        RichText::new("GB/T 151-2014 管壳式热交换器关键制造公差与间隙速查（借鉴 VCAD httol）")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.add_space(6.0);
    ScrollArea::both().max_height(390.0).show(ui, |ui| {
        Grid::new("hb_hx_tol_grid")
            .striped(true)
            .num_columns(5)
            .spacing([12.0, 5.0])
            .show(ui, |ui| {
                for h in ["检验项目", "依据条款", "适用范围", "允许公差 / 间隙 (mm)", "制造检验要点"] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in HX_TOLERANCE_TABLE {
                    ui.label(RichText::new(r.item).strong());
                    ui.label(r.standard_clause);
                    ui.label(r.nominal_range);
                    ui.label(RichText::new(r.tolerance_mm).strong().color(theme::ACCENT_DARK));
                    ui.label(r.note);
                    ui.end_row();
                }
            });
    });
}

fn render_gasket_my_tab(ui: &mut egui::Ui) {
    ui.label(
        RichText::new("GB/T 150.3-2024 法兰垫片系数 m 与最小设计压紧比压 y 速查（借鉴 VCAD gasketmy）")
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
                for h in ["垫片型式", "材料与标准", "典型厚度(mm)", "系数 m", "比压 y(MPa)", "最高温(℃)", "推荐密封面"] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for r in GASKET_MY_TABLE {
                    ui.label(RichText::new(r.gasket_name).strong());
                    ui.label(r.material_spec);
                    ui.label(r.thickness_range_mm);
                    ui.label(RichText::new(format!("{:.2}", r.m_factor)).strong().color(theme::ACCENT_DARK));
                    ui.label(RichText::new(format!("{:.1}", r.y_mpa)).strong().color(Color32::from_rgb(16, 132, 58)));
                    ui.label(format!("{:.0}", r.max_temp_c));
                    ui.label(r.facing_hint);
                    ui.end_row();
                }
            });
    });
}

fn render_wrench_clearance_tab(ui: &mut egui::Ui) {
    ui.label(
        RichText::new("HG/T 20583-2020 螺栓扳手操作空间与最小螺栓中心距速查（借鉴 VCAD bskj）")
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
                    ui.label(RichText::new(r.bolt_size).strong().color(theme::ACCENT_DARK));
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

fn render_nelson_and_hazard_tab(ui: &mut egui::Ui, state: &mut CodeHandbookState) {
    ui.label(
        RichText::new("一、API RP 941 纳尔逊曲线抗氢选材速查（借鉴 GHPV §4.1 / VCAD nelson）")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ui.horizontal_wrapped(|ui| {
        ui.label("操作温度 t (℃):");
        ui.add(egui::DragValue::new(&mut state.nelson_temp_c).range(100.0..=600.0).speed(5.0));
        ui.label("氢分压 P_H2 (MPa):");
        ui.add(egui::DragValue::new(&mut state.nelson_h2_mpa).range(0.1..=25.0).speed(0.5));
    });
    let rec = recommend_nelson_steel(state.nelson_temp_c, state.nelson_h2_mpa);
    Frame::new()
        .fill(theme::SURFACE_TOP)
        .stroke(Stroke::new(1.0, theme::ACCENT_BLUE))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "推荐抗氢钢种：{}（{}）",
                    rec.steel_grade, rec.typical_service
                ))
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
                let hit = r.steel_grade == rec.steel_grade;
                let col = if hit { Color32::from_rgb(16, 132, 58) } else { theme::TEXT_PRIMARY };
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
    ScrollArea::vertical().id_salt("hb_hazard_scroll").max_height(155.0).show(ui, |ui| {
        Grid::new("hb_hazard_grid")
            .striped(true)
            .num_columns(6)
            .spacing([10.0, 3.0])
            .show(ui, |ui| {
                for h in ["介质", "化学式", "TSG21分组", "毒性危害", "易燃易爆", "工程选材与检验提示"] {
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

fn render_weld_and_ral_tab(ui: &mut egui::Ui) {
    ui.label(
        RichText::new("一、NB/T 47018 常用压力容器焊材推荐（借鉴 VCAD hjcl）")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ScrollArea::both().id_salt("hb_weld_scroll").max_height(195.0).show(ui, |ui| {
        Grid::new("hb_weld_grid")
            .striped(true)
            .num_columns(6)
            .spacing([10.0, 4.0])
            .show(ui, |ui| {
                for h in ["母材组合", "焊条 (SMAW)", "氩弧焊丝 (GTAW)", "埋弧焊丝+焊剂 (SAW)", "预热建议", "热处理与工艺要点"] {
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
        RichText::new("二、石化压力容器常用 RAL 油漆色卡（借鉴 VCAD ral）")
            .size(12.0)
            .strong()
            .color(theme::ACCENT_DARK),
    );
    ScrollArea::both().id_salt("hb_ral_scroll").max_height(175.0).show(ui, |ui| {
        Grid::new("hb_ral_grid")
            .striped(true)
            .num_columns(4)
            .spacing([14.0, 4.0])
            .show(ui, |ui| {
                for h in ["色卡预览", "RAL 色号", "中文色名", "压力容器典型涂装部位"] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for c in RAL_PAINT_TABLE {
                    let (rect, _) = ui.allocate_exact_size(egui::vec2(44.0, 16.0), egui::Sense::hover());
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

fn render_design_qa_tab(ui: &mut egui::Ui, state: &mut CodeHandbookState) {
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
