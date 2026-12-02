//! 工具、向导与视口配置类弹窗（装配点、向导建模、批量管口、背景配置、三向剖切、2D布管、干涉报告）

mod calc_tools;
mod expr_eval;

use super::*;

/// SEC-21 管口表编辑器：编辑 `Option<f64>` 单元格。
///
/// `None`（未指定）以 `—` 占位显示，点击后落入 `Some(默认值)` 再编辑，
/// 避免把"未指定"误显示为 0 而导致用户以为该字段真的是 0。
fn drag_opt(
    ui: &mut egui::Ui,
    cell: &mut Option<f64>,
    speed: f64,
    range: std::ops::RangeInclusive<f64>,
) {
    if let Some(v) = cell.as_mut() {
        ui.add(egui::DragValue::new(v).speed(speed).range(range.clone()));
    } else {
        let mut placeholder = *range.start();
        if ui
            .add(
                egui::DragValue::new(&mut placeholder)
                    .speed(speed)
                    .range(range)
                    .custom_formatter(|_, _| "—".to_owned()),
            )
            .changed()
        {
            *cell = Some(placeholder);
        }
    }
}

/// 批量管口导入预检：默认/推断单元格橙色高亮的 DragValue（票4 X2）
///
/// `flagged` 时把数值文本染橙并附悬停说明，让「缺列自动补的值」在预览表格中逐格可见。
fn annotated_drag(ui: &mut egui::Ui, flagged: bool, dv: egui::DragValue<'_>) -> egui::Response {
    if flagged {
        let prev_stroke = ui.style().visuals.widgets.inactive.fg_stroke;
        ui.style_mut().visuals.widgets.inactive.fg_stroke =
            Stroke::new(1.2, Color32::from_rgb(196, 92, 0));
        let resp = ui.add(dv);
        ui.style_mut().visuals.widgets.inactive.fg_stroke = prev_stroke;
        resp.on_hover_text("CSV 缺列自动补的默认/推断值（橙色），请核对或修改")
    } else {
        ui.add(dv)
    }
}

/// 设备建模向导界面暂存状态（存储于 egui 临时区，不污染文档模型）
#[derive(Clone)]
struct WizardDialogUiState {
    tab: usize,
    template_name: String,
    templates_cache: Vec<String>,
    templates_loaded: bool,
    sample_seed_checked: bool,
    is_sample_seed: bool,
    preview_hash: u64,
    preview_cache: (String, f64, f64, f64),
    tpl_notice: Option<String>,
}

impl Default for WizardDialogUiState {
    fn default() -> Self {
        Self {
            tab: 0,
            template_name: "常用设备模板".to_string(),
            templates_cache: Vec::new(),
            templates_loaded: false,
            sample_seed_checked: false,
            is_sample_seed: false,
            preview_hash: 0,
            preview_cache: ("待评估".to_string(), 14.0, 8.0, 2500.0),
            tpl_notice: None,
        }
    }
}

fn hash_wizard_preview_key(spec: &EquipmentWizardSpec) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    spec.equipment_type.label().hash(&mut h);
    spec.material.hash(&mut h);
    spec.inner_diameter_mm.to_bits().hash(&mut h);
    spec.shell_length_mm.to_bits().hash(&mut h);
    spec.shell_thickness_mm.to_bits().hash(&mut h);
    spec.design_pressure_mpa.to_bits().hash(&mut h);
    spec.design_temp_c.to_bits().hash(&mut h);
    spec.corr_allow_mm.to_bits().hash(&mut h);
    spec.weld_joint_efficiency.to_bits().hash(&mut h);
    spec.medium.hash(&mut h);
    spec.tech_spec
        .working_pressure_mpa
        .map(f64::to_bits)
        .hash(&mut h);
    spec.tech_spec.medium_phase.map(|v| v.label()).hash(&mut h);
    spec.tech_spec
        .tsg21_medium_group
        .map(|v| v.label())
        .hash(&mut h);
    h.finish()
}

fn draw_wizard_vessel_sketch(ui: &mut egui::Ui, spec: &EquipmentWizardSpec, tsg21_label: &str) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(232.0, 142.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, theme::SURFACE_WHITE);
    p.rect_stroke(
        rect,
        4.0,
        Stroke::new(1.0, theme::BORDER_LIGHT),
        egui::StrokeKind::Inside,
    );
    let c = rect.center();
    let is_vert = spec.resolved_orientation() == Orientation::Vertical;
    let is_hx = matches!(
        spec.equipment_type,
        WizardEquipmentType::FixedHeatExchanger | WizardEquipmentType::UTubeHeatExchanger
    );
    let shell_stroke = Stroke::new(1.6, theme::ACCENT_DARK);
    let sup_stroke = Stroke::new(1.4, theme::WORKSHOP_GREEN);

    if is_vert {
        let w = 54.0;
        let h = 76.0;
        let body = egui::Rect::from_center_size(egui::pos2(c.x, c.y - 4.0), egui::vec2(w, h));
        p.rect_stroke(body, 14.0, shell_stroke, egui::StrokeKind::Inside);
        if spec.include_supports {
            if spec.equipment_type == WizardEquipmentType::Tower {
                p.line_segment(
                    [
                        egui::pos2(body.left() + 4.0, body.bottom()),
                        egui::pos2(body.left() - 4.0, rect.bottom() - 12.0),
                    ],
                    sup_stroke,
                );
                p.line_segment(
                    [
                        egui::pos2(body.right() - 4.0, body.bottom()),
                        egui::pos2(body.right() + 4.0, rect.bottom() - 12.0),
                    ],
                    sup_stroke,
                );
                p.line_segment(
                    [
                        egui::pos2(body.left() - 8.0, rect.bottom() - 12.0),
                        egui::pos2(body.right() + 8.0, rect.bottom() - 12.0),
                    ],
                    sup_stroke,
                );
            } else {
                p.line_segment(
                    [
                        egui::pos2(body.left() - 10.0, c.y + 8.0),
                        egui::pos2(body.left(), c.y + 8.0),
                    ],
                    sup_stroke,
                );
                p.line_segment(
                    [
                        egui::pos2(body.right(), c.y + 8.0),
                        egui::pos2(body.right() + 10.0, c.y + 8.0),
                    ],
                    sup_stroke,
                );
            }
        }
    } else {
        let w = 132.0;
        let h = 52.0;
        let body = egui::Rect::from_center_size(egui::pos2(c.x, c.y - 6.0), egui::vec2(w, h));
        p.rect_stroke(body, 14.0, shell_stroke, egui::StrokeKind::Inside);
        if is_hx {
            for dy in [-12.0, 0.0, 12.0] {
                p.line_segment(
                    [
                        egui::pos2(body.left() + 24.0, body.center().y + dy),
                        egui::pos2(body.right() - 24.0, body.center().y + dy),
                    ],
                    Stroke::new(1.0, theme::TEXT_MUTED),
                );
            }
        }
        if spec.include_supports {
            for sx in [body.left() + 30.0, body.right() - 30.0] {
                p.rect_stroke(
                    egui::Rect::from_center_size(
                        egui::pos2(sx, body.bottom() + 10.0),
                        egui::vec2(14.0, 18.0),
                    ),
                    1.0,
                    sup_stroke,
                    egui::StrokeKind::Inside,
                );
            }
        }
    }
    p.text(
        egui::pos2(rect.left() + 8.0, rect.top() + 8.0),
        egui::Align2::LEFT_TOP,
        format!("{} | {}", spec.equipment_tag, spec.elevation_datum),
        egui::FontId::proportional(10.0),
        theme::TEXT_SECONDARY,
    );
    p.text(
        egui::pos2(rect.left() + 8.0, rect.bottom() - 8.0),
        egui::Align2::LEFT_BOTTOM,
        format!(
            "Di{:.0}×L{:.0}×δ{:.1} | {}",
            spec.inner_diameter_mm, spec.shell_length_mm, spec.shell_thickness_mm, tsg21_label
        ),
        egui::FontId::proportional(9.8),
        theme::ACCENT_DARK,
    );
}

#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_tool_dialog(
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

    match dlg {
        ActiveDialog::AssemblyPointEditor {
            assembly_index,
            name,
            origin_mm,
            orientation_mode,
            yaw_deg,
            pitch_deg,
            dup_offset_mm,
        } => {
            #[derive(Clone, Copy, PartialEq, Eq)]
            enum ApFooterAct {
                None,
                Duplicate,
                Cancel,
                Save,
            }
            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_tools_mod_1",
                "装配点坐标定位与组合件复制（汽包/重叠换热器）",
                [465.0, 325.0],
                &mut keep_open,
                |ui| {
                    Grid::new("ap_edit_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                        ui.label("装配点名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("基准姿态:");
                        ui.horizontal(|ui| {
                            ui.radio_value(orientation_mode, ApOrientationMode::Vertical, "立式 (+Z)");
                            ui.radio_value(orientation_mode, ApOrientationMode::Horizontal, "卧式 (+X)");
                            ui.radio_value(orientation_mode, ApOrientationMode::Tilted, "斜式 (倾角)");
                        });
                        ui.end_row();
                        if *orientation_mode == ApOrientationMode::Tilted {
                            ui.label("方位偏角 / 仰角 (°):");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::DragValue::new(yaw_deg)
                                        .range(-360.0..=360.0)
                                        .speed(1.0)
                                        .suffix("°"),
                                );
                                ui.label("/");
                                ui.add(
                                    egui::DragValue::new(pitch_deg)
                                        .range(-90.0..=90.0)
                                        .speed(1.0)
                                        .suffix("°"),
                                );
                            });
                            ui.end_row();
                            ui.label("");
                            ui.label(
                                RichText::new("斜式姿态按 yaw 旋转后再绕局部 Y 轴仰起 pitch")
                                    .size(10.5)
                                    .color(theme::TEXT_MUTED),
                            );
                            ui.end_row();
                        }
                        ui.label("原点坐标 X / Y / Z (mm):");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut origin_mm[0]).speed(20.0));
                            ui.add(egui::DragValue::new(&mut origin_mm[1]).speed(20.0));
                            ui.add(egui::DragValue::new(&mut origin_mm[2]).speed(20.0));
                        });
                        ui.end_row();
                        ui.label("组合复制偏移 ΔX/ΔY/ΔZ:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut dup_offset_mm[0]).speed(20.0));
                            ui.add(egui::DragValue::new(&mut dup_offset_mm[1]).speed(20.0));
                            ui.add(egui::DragValue::new(&mut dup_offset_mm[2]).speed(20.0));
                        });
                        ui.end_row();
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("提示：重叠式换热器可设 ΔZ=2600mm 点击「复制为新装配点」；汽包/液包可设偏移后顺接主构件")
                            .size(11.0)
                            .color(theme::TEXT_MUTED),
                    );
                },
                |ui| {
                    let mut res = ApFooterAct::None;
                    ui.horizontal(|ui| {
                        if ui.button("复制为新装配点").clicked() {
                            res = ApFooterAct::Duplicate;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("取消").clicked() {
                                res = ApFooterAct::Cancel;
                            }
                            if ui
                                .add(egui::Button::new(RichText::new("确定").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                .clicked()
                            {
                                res = ApFooterAct::Save;
                            }
                        });
                    });
                    res
                },
            )
            .unwrap_or(ApFooterAct::None);
            match act {
                ApFooterAct::None => {}
                ApFooterAct::Cancel => {
                    close_clicked = true;
                }
                ApFooterAct::Duplicate => {
                    submit_cmd = Some(EngineCommand::DuplicateAssemblyPoint {
                        assembly_index: *assembly_index,
                        offset_mm: *dup_offset_mm,
                    });
                    close_clicked = true;
                }
                ApFooterAct::Save => {
                    let orientation = match *orientation_mode {
                        ApOrientationMode::Vertical => Orientation::Vertical,
                        ApOrientationMode::Horizontal => Orientation::Horizontal,
                        ApOrientationMode::Tilted => Orientation::Tilted {
                            yaw_deg: *yaw_deg,
                            pitch_deg: *pitch_deg,
                        },
                    };
                    submit_cmd = Some(EngineCommand::UpdateAssemblyPoint {
                        assembly_index: *assembly_index,
                        name: name.clone(),
                        origin_mm: *origin_mm,
                        orientation,
                    });
                    close_clicked = true;
                }
            }
        }
        ActiveDialog::EquipmentWizard(spec) => {
            #[derive(Clone, Copy, PartialEq, Eq)]
            enum WizardFooterAct {
                None,
                Cancel,
                EmptyDefaults,
                BuildSkeleton,
            }

            let limits = pv_engine::WIZARD_FIELD_LIMITS;
            let is_hx = matches!(
                spec.equipment_type,
                WizardEquipmentType::FixedHeatExchanger | WizardEquipmentType::UTubeHeatExchanger
            );
            let show_wind_seismic = matches!(
                spec.equipment_type,
                WizardEquipmentType::Tower | WizardEquipmentType::VerticalVessel
            );
            let wiz_ui_id = egui::Id::NULL.with("pv_wizard_ui_state");
            let mut wiz_ui = ctx
                .data_mut(|d| d.get_temp::<WizardDialogUiState>(wiz_ui_id))
                .unwrap_or_default();
            if !wiz_ui.templates_loaded {
                wiz_ui.templates_cache = EquipmentWizardSpec::list_templates();
                wiz_ui.templates_loaded = true;
            }
            if !wiz_ui.sample_seed_checked {
                let db_path = pv_storage::app_paths::AppPaths::resolve()
                    .config_dir
                    .join("enterprise_db.pvedb");
                let out = pv_storage::enterprise_store::load_or_default(&db_path, None);
                wiz_ui.is_sample_seed = out.db.is_sample_seed;
                wiz_ui.sample_seed_checked = true;
            }
            let cur_hash = hash_wizard_preview_key(spec);
            if wiz_ui.preview_hash != cur_hash {
                wiz_ui.preview_cache = spec.recommend_thickness_and_preview();
                wiz_ui.preview_hash = cur_hash;
            }
            let (tsg_cat, rec_thk_mm, est_vol_m3, est_wt_kg) = wiz_ui.preview_cache.clone();
            let cached_names = wiz_ui.templates_cache.clone();
            let show_seed_warn = wiz_ui.is_sample_seed;
            let tpl_notice_snapshot = wiz_ui.tpl_notice.clone();
            let mut tpl_name_draft = wiz_ui.template_name.clone();
            let mut load_tpl_req: Option<String> = None;
            let mut save_tpl_req: Option<String> = None;

            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_tools_mod_2",
                "新建压力容器 / 工艺设备初始化向导",
                [790.0, 560.0],
                &mut keep_open,
                |ui| {
                    if show_seed_warn {
                        gh_validation_banner(
                            ui,
                            &[],
                            &["当前企业标准/材质库仍为示例种子库，如需应用本厂实际定额请在「项目 → 企业数据库」核验替换".to_string()],
                        );
                        ui.add_space(3.0);
                    }
                    if let Some(ref msg) = tpl_notice_snapshot {
                        ui.label(RichText::new(msg).size(10.5).color(theme::WORKSHOP_GREEN));
                    }

                    ui.horizontal(|ui| {
                        // 左栏：双页签参数配置
                        ui.vertical(|ui| {
                            ui.set_width(500.0);
                            gh_tab_bar(
                                ui,
                                &mut wiz_ui.tab,
                                &["1. 基本与工况参数", "2. 标准套系与主材预设"],
                            );
                            ui.add_space(4.0);
                            match wiz_ui.tab {
                                0 => {
                                    gh_group_box(ui, "设备身份、姿态与几何边界", |ui| {
                                        Grid::new("wiz_tab1_base")
                                            .num_columns(2)
                                            .spacing([8.0, 5.0])
                                            .show(ui, |ui| {
                                                ui.label("设备型式:");
                                                egui::ComboBox::from_id_salt("wizard_eq_type")
                                                    .width(210.0)
                                                    .selected_text(spec.equipment_type.label())
                                                    .show_ui(ui, |ui| {
                                                        for t in WizardEquipmentType::ALL {
                                                            if ui
                                                                .selectable_value(
                                                                    &mut spec.equipment_type,
                                                                    t,
                                                                    t.label(),
                                                                )
                                                                .changed()
                                                            {
                                                                spec.orientation_override = None;
                                                            }
                                                        }
                                                    });
                                                ui.end_row();
                                                ui.label("位号 / 名称:");
                                                ui.horizontal(|ui| {
                                                    ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut spec.equipment_tag,
                                                        )
                                                        .desired_width(90.0),
                                                    );
                                                    ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut spec.equipment_name,
                                                        )
                                                        .desired_width(185.0),
                                                    );
                                                });
                                                ui.end_row();
                                                ui.label("姿态 / 标高基准:");
                                                ui.horizontal(|ui| {
                                                    let cur_ori = spec.resolved_orientation();
                                                    if ui
                                                        .radio(
                                                            cur_ori == Orientation::Vertical,
                                                            "立式",
                                                        )
                                                        .clicked()
                                                    {
                                                        spec.set_orientation(Orientation::Vertical);
                                                    }
                                                    if ui
                                                        .radio(
                                                            cur_ori == Orientation::Horizontal,
                                                            "卧式",
                                                        )
                                                        .clicked()
                                                    {
                                                        spec.set_orientation(
                                                            Orientation::Horizontal,
                                                        );
                                                    }
                                                    egui::ComboBox::from_id_salt("wiz_datum_cb")
                                                        .selected_text(&spec.elevation_datum)
                                                        .width(128.0)
                                                        .show_ui(ui, |ui| {
                                                            for d in [
                                                                "下封头切线 T.L.",
                                                                "裙座底面",
                                                                "卧式中心线",
                                                                "装配基准面",
                                                            ] {
                                                                ui.selectable_value(
                                                                    &mut spec.elevation_datum,
                                                                    d.to_string(),
                                                                    d,
                                                                );
                                                            }
                                                        });
                                                });
                                                ui.end_row();
                                                ui.label("主体受压材料:");
                                                ui.horizontal(|ui| {
                                                    material_picker_ui(
                                                        ui,
                                                        "wiz_shell_mat",
                                                        &mut spec.material,
                                                        None,
                                                        160.0,
                                                    );
                                                    spec.material_preset.shell_plate =
                                                        spec.material.clone();
                                                });
                                                ui.end_row();
                                                ui.label("Di × L × δn (mm):");
                                                ui.horizontal(|ui| {
                                                    ui.add(
                                                        egui::DragValue::new(
                                                            &mut spec.inner_diameter_mm,
                                                        )
                                                        .range(
                                                            limits.inner_diameter_mm[0]
                                                                ..=limits.inner_diameter_mm[1],
                                                        )
                                                        .speed(20.0)
                                                        .prefix("Di "),
                                                    );
                                                    ui.add(
                                                        egui::DragValue::new(
                                                            &mut spec.shell_length_mm,
                                                        )
                                                        .range(
                                                            limits.shell_length_mm[0]
                                                                ..=limits.shell_length_mm[1],
                                                        )
                                                        .speed(50.0)
                                                        .prefix("L "),
                                                    );
                                                    ui.add(
                                                        egui::DragValue::new(
                                                            &mut spec.shell_thickness_mm,
                                                        )
                                                        .range(
                                                            limits.shell_thickness_mm[0]
                                                                ..=limits.shell_thickness_mm[1],
                                                        )
                                                        .speed(0.5)
                                                        .prefix("δ "),
                                                    );
                                                });
                                                ui.end_row();
                                            });
                                    });
                                    ui.add_space(4.0);
                                    gh_group_box(ui, "设计 / 工作工况与 TSG 21 介质参数", |ui| {
                                        Grid::new("wiz_tab1_cond")
                                            .num_columns(2)
                                            .spacing([8.0, 5.0])
                                            .show(ui, |ui| {
                                                ui.label("设计压力 / 温度:");
                                                ui.horizontal(|ui| {
                                                    ui.add(
                                                        egui::DragValue::new(
                                                            &mut spec.design_pressure_mpa,
                                                        )
                                                        .range(-0.1..=35.0)
                                                        .speed(0.05)
                                                        .max_decimals(3),
                                                    );
                                                    ui.label("MPa");
                                                    if ui
                                                        .small_button("FV(-0.1)")
                                                        .on_hover_text("一键设为全真空 -0.1 MPa 外压")
                                                        .clicked()
                                                    {
                                                        spec.design_pressure_mpa = -0.1;
                                                        spec.tech_spec.working_pressure_mpa =
                                                            Some(-0.08);
                                                    }
                                                    ui.add(
                                                        egui::DragValue::new(
                                                            &mut spec.design_temp_c,
                                                        )
                                                        .range(-196.0..=600.0)
                                                        .speed(5.0)
                                                        .suffix(" ℃"),
                                                    );
                                                });
                                                ui.end_row();
                                                if is_hx {
                                                    ui.label("管程 B腔 压/温:");
                                                    ui.horizontal(|ui| {
                                                        ui.add(
                                                            egui::DragValue::new(
                                                                &mut spec.design_pressure_b_mpa,
                                                            )
                                                            .range(-0.1..=35.0)
                                                            .speed(0.05)
                                                            .max_decimals(3),
                                                        );
                                                        ui.label("MPa /");
                                                        ui.add(
                                                            egui::DragValue::new(
                                                                &mut spec.design_temp_b_c,
                                                            )
                                                            .range(-196.0..=600.0)
                                                            .speed(5.0)
                                                            .suffix(" ℃"),
                                                        );
                                                    });
                                                    ui.end_row();
                                                }
                                                ui.label("最高工作压力/温:");
                                                ui.horizontal(|ui| {
                                                    let mut wp = spec
                                                        .tech_spec
                                                        .working_pressure_mpa
                                                        .unwrap_or_else(|| {
                                                            if spec.design_pressure_mpa < 0.0 {
                                                                spec.design_pressure_mpa
                                                            } else {
                                                                (spec.design_pressure_mpa * 0.85)
                                                                    .max(0.0)
                                                            }
                                                        });
                                                    if ui
                                                        .add(
                                                            egui::DragValue::new(&mut wp)
                                                                .range(-0.1..=35.0)
                                                                .speed(0.05)
                                                                .max_decimals(3)
                                                                .suffix(" MPa"),
                                                        )
                                                        .changed()
                                                    {
                                                        spec.tech_spec.working_pressure_mpa =
                                                            Some(wp);
                                                    }
                                                    let mut wt = spec
                                                        .tech_spec
                                                        .working_temp_c
                                                        .unwrap_or(spec.design_temp_c);
                                                    if ui
                                                        .add(
                                                            egui::DragValue::new(&mut wt)
                                                                .range(-196.0..=600.0)
                                                                .speed(5.0)
                                                                .suffix(" ℃"),
                                                        )
                                                        .changed()
                                                    {
                                                        spec.tech_spec.working_temp_c = Some(wt);
                                                    }
                                                });
                                                ui.end_row();
                                                ui.label("介质与典型物性:");
                                                ui.horizontal(|ui| {
                                                    ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut spec.medium,
                                                        )
                                                        .desired_width(110.0),
                                                    );
                                                    egui::ComboBox::from_id_salt("wiz_med_pick")
                                                        .selected_text("常用介质库...")
                                                        .width(110.0)
                                                        .show_ui(ui, |ui| {
                                                            for rec in pv_standards::MEDIUM_HAZARD_TABLE {
                                                                if ui
                                                                    .selectable_label(
                                                                        spec.medium == rec.medium_name,
                                                                        format!(
                                                                            "{} ({})",
                                                                            rec.medium_name,
                                                                            rec.tsg21_group
                                                                        ),
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    spec.medium = rec.medium_name.to_string();
                                                                    spec.fluid_density_kg_m3 = rec.typical_density_kg_m3;
                                                                    spec.tech_spec.tsg21_medium_group = Some(
                                                                        if rec.tsg21_group.contains("第一") {
                                                                            pv_model::TechSpecMediumGroup::Group1ToxicOrExplosive
                                                                        } else {
                                                                            pv_model::TechSpecMediumGroup::Group2General
                                                                        },
                                                                    );
                                                                    spec.tech_spec.medium_phase = Some(
                                                                        if rec.typical_density_kg_m3 < 50.0
                                                                            || rec.medium_name.contains("气")
                                                                            || rec.medium_name.contains("氨")
                                                                            || rec.medium_name.contains("氯")
                                                                        {
                                                                            pv_model::TechSpecMediumPhase::GasOrLiquefiedGas
                                                                        } else {
                                                                            pv_model::TechSpecMediumPhase::LiquidBelowBoilingPoint
                                                                        },
                                                                    );
                                                                }
                                                            }
                                                        });
                                                    ui.add(
                                                        egui::DragValue::new(
                                                            &mut spec.fluid_density_kg_m3,
                                                        )
                                                        .range(0.05..=20_000.0)
                                                        .speed(10.0)
                                                        .suffix("kg/m³"),
                                                    );
                                                });
                                                ui.end_row();
                                                ui.label("TSG21 相态/分组:");
                                                ui.horizontal(|ui| {
                                                    let cur_phase = spec
                                                        .tech_spec
                                                        .medium_phase
                                                        .unwrap_or(pv_model::TechSpecMediumPhase::LiquidBelowBoilingPoint);
                                                    egui::ComboBox::from_id_salt("wiz_phase_cb")
                                                        .selected_text(cur_phase.label())
                                                        .width(142.0)
                                                        .show_ui(ui, |ui| {
                                                            for ph in [
                                                                pv_model::TechSpecMediumPhase::LiquidBelowBoilingPoint,
                                                                pv_model::TechSpecMediumPhase::GasOrLiquefiedGas,
                                                                pv_model::TechSpecMediumPhase::LiquidAtOrAboveBoilingPoint,
                                                            ] {
                                                                if ui
                                                                    .selectable_label(cur_phase == ph, ph.label())
                                                                    .clicked()
                                                                {
                                                                    spec.tech_spec.medium_phase = Some(ph);
                                                                }
                                                            }
                                                        });
                                                    let cur_grp = spec
                                                        .tech_spec
                                                        .tsg21_medium_group
                                                        .unwrap_or(pv_model::TechSpecMediumGroup::Group2General);
                                                    egui::ComboBox::from_id_salt("wiz_grp_cb")
                                                        .selected_text(cur_grp.label())
                                                        .width(120.0)
                                                        .show_ui(ui, |ui| {
                                                            for grp in [
                                                                pv_model::TechSpecMediumGroup::Group1ToxicOrExplosive,
                                                                pv_model::TechSpecMediumGroup::Group2General,
                                                            ] {
                                                                if ui
                                                                    .selectable_label(cur_grp == grp, grp.label())
                                                                    .clicked()
                                                                {
                                                                    spec.tech_spec.tsg21_medium_group = Some(grp);
                                                                }
                                                            }
                                                        });
                                                });
                                                ui.end_row();
                                                ui.label("C2 / φ / 保温(mm):");
                                                ui.horizontal(|ui| {
                                                    ui.add(
                                                        egui::DragValue::new(&mut spec.corr_allow_mm)
                                                            .range(0.0..=12.0)
                                                            .speed(0.5)
                                                            .prefix("C2 "),
                                                    );
                                                    ui.add(
                                                        egui::DragValue::new(&mut spec.weld_joint_efficiency)
                                                            .range(0.6..=1.0)
                                                            .speed(0.01)
                                                            .max_decimals(2)
                                                            .prefix("φ "),
                                                    );
                                                    ui.add(
                                                        egui::DragValue::new(&mut spec.insulation_thickness_mm)
                                                            .range(0.0..=500.0)
                                                            .speed(5.0)
                                                            .prefix("保温 "),
                                                    );
                                                });
                                                ui.end_row();
                                                ui.label("防腐内衬 / 支座:");
                                                ui.horizontal(|ui| {
                                                    egui::ComboBox::from_id_salt("wizard_lining_kind")
                                                        .width(120.0)
                                                        .selected_text(spec.lining_kind.label())
                                                        .show_ui(ui, |ui| {
                                                            const LINING_KINDS: [pv_model::LiningKind; 9] = [
                                                                pv_model::LiningKind::None,
                                                                pv_model::LiningKind::Ptfe,
                                                                pv_model::LiningKind::Pfa,
                                                                pv_model::LiningKind::Fep,
                                                                pv_model::LiningKind::Po,
                                                                pv_model::LiningKind::PpPe,
                                                                pv_model::LiningKind::Rubber,
                                                                pv_model::LiningKind::ButylRubber,
                                                                pv_model::LiningKind::GlassFlake,
                                                            ];
                                                            for k in LINING_KINDS {
                                                                ui.selectable_value(&mut spec.lining_kind, k, k.label());
                                                            }
                                                        });
                                                    if spec.lining_kind != pv_model::LiningKind::None {
                                                        ui.add(
                                                            egui::DragValue::new(&mut spec.lining_thickness_mm)
                                                                .range(0.5..=50.0)
                                                                .speed(0.5)
                                                                .suffix(" mm"),
                                                        );
                                                    }
                                                    ui.checkbox(&mut spec.include_supports, "附带支座");
                                                });
                                                ui.end_row();
                                                ui.label("寿命(年) / B腔C2:");
                                                ui.horizontal(|ui| {
                                                    ui.add(
                                                        egui::DragValue::new(&mut spec.design_life_years)
                                                            .range(1..=50)
                                                            .speed(1.0)
                                                            .suffix(" 年"),
                                                    );
                                                    if is_hx {
                                                        ui.add(
                                                            egui::DragValue::new(&mut spec.corr_allow_b_mm)
                                                                .range(0.0..=12.0)
                                                                .speed(0.5)
                                                                .prefix("B腔C2 ")
                                                                .suffix(" mm"),
                                                        );
                                                    }
                                                });
                                                ui.end_row();
                                            });
                                    });
                                }
                                _ => {
                                    gh_group_box(ui, "设计标准套系与下游默认继承", |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label("一键套系:");
                                            for suite in ["HG/T 20592 欧标", "HG/T 20615 美标", "SH/T 3406 石化"] {
                                                if ui.button(suite).clicked() {
                                                    spec.apply_standard_suite(suite);
                                                }
                                            }
                                        });
                                        Grid::new("wiz_tab2_std")
                                            .num_columns(2)
                                            .spacing([8.0, 5.0])
                                            .show(ui, |ui| {
                                                ui.label("默认管法兰标准:");
                                                ui.horizontal(|ui| {
                                                    ui.add(
                                                        egui::TextEdit::singleline(
                                                            &mut spec.default_flange_standard,
                                                        )
                                                        .desired_width(150.0),
                                                    );
                                                    ui.label("PN:");
                                                    ui.add(
                                                        egui::DragValue::new(&mut spec.default_pn_mpa)
                                                            .range(0.25..=25.0)
                                                            .speed(0.1)
                                                            .suffix(" MPa"),
                                                    );
                                                });
                                                ui.end_row();
                                                ui.label("默认接管钢管:");
                                                ui.add(
                                                    egui::TextEdit::singleline(
                                                        &mut spec.default_pipe_standard,
                                                    )
                                                    .desired_width(190.0),
                                                );
                                                ui.end_row();
                                            });
                                    });
                                    ui.add_space(4.0);
                                    gh_group_box(ui, "7 部位默认主材预设（下发全部元件弹窗）", |ui| {
                                        Grid::new("wiz_tab2_mat")
                                            .num_columns(2)
                                            .spacing([8.0, 4.0])
                                            .show(ui, |ui| {
                                                ui.label("壳体/接管材料:");
                                                ui.horizontal(|ui| {
                                                    material_picker_ui(ui, "wiz_p_shell", &mut spec.material_preset.shell_plate, None, 115.0);
                                                    spec.material = spec.material_preset.shell_plate.clone();
                                                    material_picker_ui(ui, "wiz_p_pipe", &mut spec.material_preset.nozzle_pipe, None, 115.0);
                                                });
                                                ui.end_row();
                                                ui.label("锻件/紧固件:");
                                                ui.horizontal(|ui| {
                                                    ui.add(egui::TextEdit::singleline(&mut spec.material_preset.flange_forging).desired_width(115.0));
                                                    ui.add(egui::TextEdit::singleline(&mut spec.material_preset.fastener_bolt).desired_width(115.0));
                                                });
                                                ui.end_row();
                                                ui.label("垫片/支座钢:");
                                                ui.horizontal(|ui| {
                                                    ui.add(egui::TextEdit::singleline(&mut spec.material_preset.gasket).desired_width(115.0));
                                                    ui.add(egui::TextEdit::singleline(&mut spec.material_preset.support_steel).desired_width(115.0));
                                                });
                                                ui.end_row();
                                                ui.label("内件/复合覆层:");
                                                ui.horizontal(|ui| {
                                                    ui.add(egui::TextEdit::singleline(&mut spec.material_preset.internal_part).desired_width(115.0));
                                                    ui.add(egui::TextEdit::singleline(&mut spec.material_preset.clad_layer).hint_text("覆层(纯材空)").desired_width(115.0));
                                                });
                                                ui.end_row();
                                            });
                                    });
                                    ui.add_space(4.0);
                                    gh_group_box(ui, "无损检测、PWHT 与泄漏试验", |ui| {
                                        Grid::new("wiz_tab2_ndt")
                                            .num_columns(2)
                                            .spacing([8.0, 4.0])
                                            .show(ui, |ui| {
                                                ui.label("无损检测 / PWHT:");
                                                ui.horizontal(|ui| {
                                                    let ndt = spec.ndt_requirement.get_or_insert_with(|| "RT 20% | NB/T 47013.2-2015 III级".to_string());
                                                    ui.add(egui::TextEdit::singleline(ndt).desired_width(165.0));
                                                    let pwht = spec.pwht.get_or_insert_with(|| "不需要".to_string());
                                                    ui.add(egui::TextEdit::singleline(pwht).desired_width(95.0));
                                                });
                                                ui.end_row();
                                                ui.label("泄漏 / 气密试验:");
                                                ui.horizontal(|ui| {
                                                    let leak_default = if spec.design_pressure_mpa < 0.0 {
                                                        "按设计图执行真空氦质谱检漏或0.1MPa气密性试验"
                                                    } else {
                                                        "按GB/T 150.1水压试验；按需气密试验"
                                                    };
                                                    let leak = spec.tech_spec.leak_test.get_or_insert_with(|| leak_default.to_string());
                                                    ui.add(egui::TextEdit::singleline(leak).desired_width(268.0));
                                                });
                                                ui.end_row();
                                            });
                                    });
                                    ui.add_space(4.0);
                                    let render_wind_seismic = |ui: &mut egui::Ui, spec: &mut EquipmentWizardSpec| {
                                        Grid::new("wiz_tab2_wind")
                                            .num_columns(2)
                                            .spacing([8.0, 4.0])
                                            .show(ui, |ui| {
                                                ui.label("风压 / 烈度 / 场地:");
                                                ui.horizontal(|ui| {
                                                    let mut wind = spec.site_wind_pressure_kpa.unwrap_or(0.55);
                                                    if ui.add(egui::DragValue::new(&mut wind).range(0.1..=2.0).speed(0.05).suffix(" kPa")).changed() {
                                                        spec.site_wind_pressure_kpa = Some(wind);
                                                    }
                                                    let mut seis = spec.seismic_intensity.unwrap_or(7);
                                                    if ui.add(egui::DragValue::new(&mut seis).range(6..=9).suffix(" 度")).changed() {
                                                        spec.seismic_intensity = Some(seis);
                                                    }
                                                    let cur_sc = spec.site_soil_class.get_or_insert_with(|| "II".to_string());
                                                    egui::ComboBox::from_id_salt("wiz_soil_cb")
                                                        .selected_text(format!("{cur_sc}类"))
                                                        .width(64.0)
                                                        .show_ui(ui, |ui| {
                                                            for sc in ["I", "II", "III", "IV"] {
                                                                ui.selectable_value(cur_sc, sc.to_string(), format!("{sc}类"));
                                                            }
                                                        });
                                                    let mut mdmt = spec.mdmt_c.unwrap_or(-20.0);
                                                    if ui.add(egui::DragValue::new(&mut mdmt).range(-196.0..=50.0).prefix("MDMT ").suffix("℃")).changed() {
                                                        spec.mdmt_c = Some(mdmt);
                                                    }
                                                });
                                                ui.end_row();
                                            });
                                    };
                                    if show_wind_seismic {
                                        gh_group_box(ui, "场地风震与 MDMT（塔/立式容器自动展开）", |ui| {
                                            render_wind_seismic(ui, spec);
                                        });
                                    } else {
                                        egui::CollapsingHeader::new("场地风震与 MDMT（按需展开）")
                                            .default_open(false)
                                            .show(ui, |ui| {
                                                render_wind_seismic(ui, spec);
                                            });
                                    }
                                }
                            }
                        });

                        ui.separator();

                        // 右栏：实时工程轮廓图、TSG21预划类、GB150推荐壁厚（可采纳）与容积重量估计
                        ui.vertical(|ui| {
                            ui.set_width(240.0);
                            ui.label(RichText::new("实时工程评估与轮廓预览").strong().size(12.0));
                            draw_wizard_vessel_sketch(ui, spec, &tsg_cat);
                            ui.add_space(4.0);
                            gh_group_box(ui, "合规与壁厚试算", |ui| {
                                ui.label(
                                    RichText::new(format!("TSG 21 预划类：{tsg_cat}"))
                                        .size(11.0)
                                        .strong()
                                        .color(theme::ACCENT_DARK),
                                );
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new(format!("推荐壁厚 ≈ {rec_thk_mm:.1} mm"))
                                            .size(11.0)
                                            .color(if (spec.shell_thickness_mm - rec_thk_mm).abs() > 0.5 {
                                                theme::WARN
                                            } else {
                                                theme::WORKSHOP_GREEN
                                            }),
                                    );
                                    if ui.small_button("采用推荐壁厚").clicked() {
                                        spec.shell_thickness_mm = rec_thk_mm;
                                    }
                                });
                                ui.label(
                                    RichText::new(format!(
                                        "估算容积 ≈ {est_vol_m3:.2} m³ | 干重 ≈ {est_wt_kg:.0} kg"
                                    ))
                                    .size(10.5)
                                    .color(theme::TEXT_SECONDARY),
                                );
                            });
                            let warnings = pv_engine::wizard_clamp_warnings(spec);
                            if !warnings.is_empty() {
                                ui.add_space(3.0);
                                ui.label(
                                    RichText::new(format!("⚠ 超限收敛：{}", warnings.join("；")))
                                        .size(10.3)
                                        .color(theme::WARN),
                                );
                            }
                        });
                    });
                },
                |ui| {
                    let mut out = WizardFooterAct::None;
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("wiz_tpl_load_cb")
                            .selected_text("载入模板...")
                            .width(96.0)
                            .show_ui(ui, |ui| {
                                if cached_names.is_empty() {
                                    ui.label("（暂无模板）");
                                } else {
                                    for tname in &cached_names {
                                        if ui.selectable_label(false, tname).clicked() {
                                            load_tpl_req = Some(tname.clone());
                                        }
                                    }
                                }
                            });
                        ui.add(
                            egui::TextEdit::singleline(&mut tpl_name_draft)
                                .desired_width(92.0)
                                .hint_text("模板名..."),
                        );
                        if ui.button("存为模板").clicked() {
                            save_tpl_req = Some(tpl_name_draft.trim().to_string());
                        }

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("生成设备骨架").color(Color32::WHITE).strong(),
                                    )
                                    .fill(theme::ACCENT_BLUE),
                                )
                                .clicked()
                            {
                                out = WizardFooterAct::BuildSkeleton;
                            }
                            if ui.button("仅建空白项目（应用预设）").clicked() {
                                out = WizardFooterAct::EmptyDefaults;
                            }
                            if ui.button("取消").clicked() {
                                out = WizardFooterAct::Cancel;
                            }
                        });
                    });
                    out
                },
            )
            .unwrap_or(WizardFooterAct::None);

            wiz_ui.template_name = tpl_name_draft;
            if let Some(tname) = load_tpl_req {
                match EquipmentWizardSpec::load_template(&tname) {
                    Ok(loaded) => {
                        *spec = loaded;
                        wiz_ui.template_name = tname.clone();
                        wiz_ui.preview_hash = 0;
                        wiz_ui.tpl_notice = Some(format!("已载入模板：{tname}"));
                    }
                    Err(e) => {
                        wiz_ui.tpl_notice = Some(format!("载入失败：{e}"));
                    }
                }
            }
            if let Some(tname) = save_tpl_req {
                match spec.save_template(&tname) {
                    Ok(_) => {
                        wiz_ui.templates_cache = EquipmentWizardSpec::list_templates();
                        wiz_ui.tpl_notice = Some(format!("已存为模板：{tname}"));
                    }
                    Err(e) => {
                        wiz_ui.tpl_notice = Some(format!("保存模板失败：{e}"));
                    }
                }
            }

            match act {
                WizardFooterAct::Cancel => {
                    close_clicked = true;
                }
                WizardFooterAct::EmptyDefaults => {
                    spec.set_empty_with_defaults();
                    submit_cmd = Some(EngineCommand::GenerateFromWizard { spec: spec.clone() });
                    close_clicked = true;
                }
                WizardFooterAct::BuildSkeleton => {
                    spec.set_build_skeleton();
                    submit_cmd = Some(EngineCommand::GenerateFromWizard { spec: spec.clone() });
                    close_clicked = true;
                }
                WizardFooterAct::None => {}
            }
            if !keep_open || close_clicked {
                ctx.data_mut(|d| d.remove_temp::<WizardDialogUiState>(wiz_ui_id));
            } else {
                ctx.data_mut(|d| d.insert_temp(wiz_ui_id, wiz_ui));
            }
        }
        ActiveDialog::ReferenceMeshPose {
            index,
            name,
            offset_mm,
            scale,
        } => {
            #[derive(Clone, Copy, PartialEq, Eq)]
            enum RefPoseAct {
                None,
                Cancel,
                Save,
            }
            // 仅收集图层名，避免每帧克隆整个网格
            let layer_names: Vec<String> = app
                .engine
                .current()
                .map(|t| t.reference_meshes.iter().map(|l| l.name.clone()).collect())
                .unwrap_or_default();
            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_tools_ref_pose",
                "调整参考底模位姿（只读比对图层）",
                [465.0, 300.0],
                &mut keep_open,
                |ui| {
                    Grid::new("ref_pose_form")
                        .num_columns(2)
                        .spacing([10.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("参考底模:");
                            let before_idx = *index;
                            egui::ComboBox::from_id_salt("ref_pose_layer_cb")
                                .width(230.0)
                                .selected_text(name.as_str())
                                .show_ui(ui, |ui| {
                                    for (idx, layer_name) in layer_names.iter().enumerate() {
                                        ui.selectable_value(index, idx, layer_name.clone());
                                    }
                                });
                            // 票1 E4②：切换图层时从引擎回读该层位姿（仅索引变化帧，避免覆盖正在编辑的值）
                            if *index != before_idx
                                && let Some(layer) = app
                                    .engine
                                    .current()
                                    .and_then(|t| t.reference_meshes.get(*index))
                            {
                                *name = layer.name.clone();
                                *offset_mm = layer.offset_mm;
                                *scale = layer.scale;
                            }
                            ui.end_row();
                            ui.label("偏移 X / Y / Z (mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(&mut offset_mm[0]).speed(20.0));
                                ui.add(egui::DragValue::new(&mut offset_mm[1]).speed(20.0));
                                ui.add(egui::DragValue::new(&mut offset_mm[2]).speed(20.0));
                            });
                            ui.end_row();
                            ui.label("单位缩放:");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::DragValue::new(scale)
                                        .speed(1.0)
                                        .range(0.001..=1_000_000.0)
                                        .suffix("×"),
                                );
                                ui.label(
                                    RichText::new("1×=毫米 / 1000×=米→毫米")
                                        .size(10.5)
                                        .color(theme::TEXT_MUTED),
                                );
                            });
                            ui.end_row();
                        });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(
                            "提示：参考底模仅用于模型比对，不计入设备重量、BOM 与强度计算",
                        )
                        .size(11.0)
                        .color(theme::TEXT_MUTED),
                    );
                },
                |ui| {
                    let mut res = RefPoseAct::None;
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            res = RefPoseAct::Cancel;
                        }
                        if ui
                            .add(
                                egui::Button::new(RichText::new("确定").color(Color32::WHITE))
                                    .fill(theme::ACCENT_BLUE),
                            )
                            .clicked()
                        {
                            res = RefPoseAct::Save;
                        }
                    });
                    res
                },
            )
            .unwrap_or(RefPoseAct::None);
            match act {
                RefPoseAct::None => {}
                RefPoseAct::Cancel => {
                    close_clicked = true;
                }
                RefPoseAct::Save => {
                    submit_cmd = Some(EngineCommand::UpdateReferenceMeshPose {
                        index: *index,
                        offset_mm: *offset_mm,
                        scale: *scale,
                    });
                    close_clicked = true;
                }
            }
        }
        ActiveDialog::BatchNozzles {
            rows,
            csv_paste,
            csv_file_path,
        } => {
            let preset = active_material_preset(app);
            let default_proj = (app.suggested_diameter_mm() * 0.5 + 320.0).max(650.0);
            // 票4 X2 导入预检汇总：默认/推断单元格数与自动判人孔行数
            let mut flagged_cells = 0_usize;
            let mut inferred_manholes = 0_usize;
            for r in rows.iter() {
                let a = &r.annotations;
                flagged_cells += usize::from(a.projection_mm_is_default)
                    + usize::from(a.wall_thickness_mm_is_inferred)
                    + usize::from(a.axial_offset_mm_is_default)
                    + usize::from(a.angle_deg_is_default)
                    + usize::from(a.pn_mpa_is_default)
                    + usize::from(a.material_is_default);
                if a.manhole_is_inferred {
                    inferred_manholes += 1;
                }
            }
            crate::dialog_helpers::cad_modal_window_canvas(
                ctx,
                "pv_dlg_tools_mod_3",
                "批量管口导入与表编辑（支持 CSV / Excel）",
                [1020.0, 520.0],
                &mut keep_open,
                |ui| {
                    ui.label(
                        RichText::new("表格行编辑（支持直接修改材料与管法兰标准/型式/密封面，点击确定一次性挂载至当前主构件）：")
                            .size(11.5)
                            .strong(),
                    );
                    let mut remove_idx = None;
                    egui::ScrollArea::both().max_height(200.0).show(ui, |ui| {
                        Grid::new("batch_noz_grid")
                            .striped(true)
                            .spacing([6.0, 4.0])
                            .show(ui, |ui| {
                                ui.label("位号");
                                ui.label("DN");
                                ui.label("外伸H");
                                ui.label("壁厚");
                                ui.label("轴向距");
                                ui.label("方位°");
                                ui.label("补强");
                                ui.label("人孔");
                                ui.label("PN");
                                ui.label("材料");
                                ui.label("法兰标准");
                                ui.label("型式");
                                ui.label("密封面");
                                ui.label("删");
                                ui.end_row();
                                for (i, r) in rows.iter_mut().enumerate() {
                                    let spec = &mut r.spec;
                                    let ann = &mut r.annotations;
                                    // 位号：自动判人孔时橙色提示（悬停显示判定依据）
                                    let name_edit =
                                        egui::TextEdit::singleline(&mut spec.name)
                                            .desired_width(64.0);
                                    if ann.manhole_is_inferred && !ann.manhole_reason.is_empty() {
                                        ui.add(
                                            name_edit.text_color(Color32::from_rgb(196, 92, 0)),
                                        )
                                        .on_hover_text(format!(
                                            "自动判为人孔：{}（可在「人孔」列逐行取消）",
                                            ann.manhole_reason
                                        ));
                                    } else {
                                        ui.add(name_edit);
                                    }
                                    ui.add(
                                        egui::DragValue::new(&mut spec.dn_mm)
                                            .range(15.0..=1600.0)
                                            .speed(5.0),
                                    );
                                    annotated_drag(
                                        ui,
                                        ann.projection_mm_is_default,
                                        egui::DragValue::new(&mut spec.projection_mm)
                                            .range(200.0..=5000.0)
                                            .speed(10.0),
                                    );
                                    annotated_drag(
                                        ui,
                                        ann.wall_thickness_mm_is_inferred,
                                        egui::DragValue::new(&mut spec.wall_thickness_mm)
                                            .range(3.0..=50.0)
                                            .speed(0.5),
                                    );
                                    annotated_drag(
                                        ui,
                                        ann.axial_offset_mm_is_default,
                                        egui::DragValue::new(&mut spec.axial_offset_mm)
                                            .range(0.0..=25000.0)
                                            .speed(20.0),
                                    );
                                    annotated_drag(
                                        ui,
                                        ann.angle_deg_is_default,
                                        egui::DragValue::new(&mut spec.angle_deg)
                                            .range(0.0..=360.0)
                                            .speed(5.0),
                                    );
                                    ui.checkbox(&mut spec.has_repad, "");
                                    // 人孔：自动判定可逐行取消；取消后推断附带的强制补强一并回退
                                    let manhole_before = spec.is_manhole;
                                    let mh_cb = ui.checkbox(&mut spec.is_manhole, "");
                                    let mh_cb = if ann.manhole_is_inferred {
                                        mh_cb.on_hover_text(format!(
                                            "自动判为人孔：{}。取消勾选即关闭该行自动判定（自动补强一并回退）",
                                            ann.manhole_reason
                                        ))
                                    } else {
                                        mh_cb
                                    };
                                    if mh_cb.changed() && manhole_before {
                                        if ann.repad_forced_by_manhole {
                                            spec.has_repad = false;
                                        }
                                        ann.manhole_is_inferred = false;
                                        ann.manhole_reason = "";
                                    }
                                    annotated_drag(
                                        ui,
                                        ann.pn_mpa_is_default,
                                        egui::DragValue::new(&mut spec.pn_mpa)
                                            .range(0.0..=25.0)
                                            .speed(0.2),
                                    );
                                    // 材料：回退默认材料时橙色提示
                                    let mat_edit = egui::TextEdit::singleline(&mut spec.material)
                                        .desired_width(58.0);
                                    if ann.material_is_default {
                                        ui.add(mat_edit.text_color(Color32::from_rgb(196, 92, 0)))
                                            .on_hover_text("材料列缺失，已回退默认材料（橙色），请核对");
                                    } else {
                                        ui.add(mat_edit);
                                    }
                                    egui::ComboBox::from_id_salt(format!("bn_std_{i}"))
                                        .width(120.0)
                                        .selected_text(&spec.flange_spec.standard)
                                        .show_ui(ui, |ui| {
                                            for std in [
                                                "HG/T 20592-2009",
                                                "HG/T 20615-2009",
                                                "HG/T 20623A-2009",
                                                "HG/T 20623B-2009",
                                                "GB/T 9124.1-2019",
                                            ] {
                                                ui.selectable_value(
                                                    &mut spec.flange_spec.standard,
                                                    std.to_string(),
                                                    std,
                                                );
                                            }
                                        });
                                    egui::ComboBox::from_id_salt(format!("bn_ft_{i}"))
                                        .width(52.0)
                                        .selected_text(&spec.flange_spec.flange_type)
                                        .show_ui(ui, |ui| {
                                            for ft in ["WN", "SO", "PL", "BL", "IF", "LWN"] {
                                                ui.selectable_value(
                                                    &mut spec.flange_spec.flange_type,
                                                    ft.to_string(),
                                                    ft,
                                                );
                                            }
                                        });
                                    egui::ComboBox::from_id_salt(format!("bn_fc_{i}"))
                                        .width(52.0)
                                        .selected_text(&spec.flange_spec.facing)
                                        .show_ui(ui, |ui| {
                                            for fc in ["RF", "FM", "M", "MFM", "TG", "FF", "RJ"] {
                                                ui.selectable_value(
                                                    &mut spec.flange_spec.facing,
                                                    fc.to_string(),
                                                    fc,
                                                );
                                            }
                                        });
                                    if ui.small_button("×").clicked() {
                                        remove_idx = Some(i);
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                    if let Some(idx) = remove_idx {
                        rows.remove(idx);
                    }
                    ui.label(
                        RichText::new("橙色 = CSV 缺列自动补的默认/推断值（悬停查看说明）；「人孔」列可逐行取消自动判定，取消后自动补强一并回退。")
                            .size(10.5)
                            .color(theme::TEXT_MUTED),
                    );
                    // 票4 X2 提交前汇总告警
                    if flagged_cells > 0 || inferred_manholes > 0 {
                        ui.label(
                            RichText::new(format!(
                                "⚠ 导入预检：本批 {} 行中 {flagged_cells} 个单元格为默认/推断值，{inferred_manholes} 行自动判为人孔；请核对后确认导入。",
                                rows.len()
                            ))
                            .size(11.0)
                            .color(Color32::from_rgb(196, 92, 0)),
                        );
                    }
                    ui.horizontal(|ui| {
                        if ui.small_button("＋ 新增一行").clicked() {
                            let next_n = rows.len() + 1;
                            rows.push(pv_engine::BatchNozzleRowParsed {
                                spec: BatchNozzleSpec {
                                    name: format!("N{next_n}"),
                                    dn_mm: 100.0,
                                    projection_mm: default_proj,
                                    wall_thickness_mm: 8.0,
                                    axial_offset_mm: 400.0 * next_n as f64,
                                    angle_deg: 0.0,
                                    has_repad: false,
                                    pn_mpa: 1.6,
                                    is_manhole: false,
                                    material: preset.nozzle_pipe.clone(),
                                    flange_spec: NozzleFlangeSpec::default(),
                                },
                                annotations: pv_engine::BatchNozzleRowAnnotations::default(),
                            });
                        }
                        if ui.small_button("清空表格").clicked() {
                            rows.clear();
                        }
                        if ui.small_button("导出管口表模板 CSV").clicked() {
                            let tpl = format!(
                                "位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料,法兰标准,型式,密封面\nN1,150,{default_proj:.0},8,500,0,1,1.6,{},HG/T 20592-2009,WN,RF\nN2,150,{default_proj:.0},8,1400,180,1,1.6,{},HG/T 20592-2009,WN,RF\nM1,450,{default_proj:.0},12,950,90,1,1.6,{},HG/T 20592-2009,WN,RF\n",
                                preset.nozzle_pipe, preset.nozzle_pipe, preset.shell_plate
                            );
                            app.request_export_text_file(
                                "批量管口导入模板 (CSV)",
                                csv_file_path.clone(),
                                tpl.to_string(),
                            );
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("本地 CSV/TSV 文件:");
                        ui.add(egui::TextEdit::singleline(csv_file_path).desired_width(300.0));
                        if ui.button("读取文件并追加").clicked() {
                            match std::fs::read_to_string(csv_file_path.trim()) {
                                Ok(content) => {
                                    let outcome = pv_engine::parse_nozzle_csv_text_outcome(
                                        &content,
                                        &preset.nozzle_pipe,
                                        default_proj,
                                    );
                                    let cnt = outcome.rows.len();
                                    let skip_cnt = outcome.skipped.len();
                                    rows.extend(outcome.rows);
                                    app.engine.status_message = if skip_cnt == 0 {
                                        format!("已从 {csv_file_path} 解析并追加 {cnt} 个管口")
                                    } else {
                                        let reasons: Vec<String> = outcome
                                            .skipped
                                            .iter()
                                            .map(|s| {
                                                format!("第{}行 {}", s.line_no, s.reason)
                                            })
                                            .collect();
                                        format!(
                                            "已从 {csv_file_path} 解析并追加 {cnt} 个管口；跳过 {skip_cnt} 行：{}",
                                            reasons.join("；")
                                        )
                                    };
                                }
                                Err(e) => {
                                    app.engine.status_message =
                                        format!("读取 {csv_file_path} 失败：{e}");
                                }
                            }
                        }
                    });
                    ui.label(
                        RichText::new("直接从 Excel/CSV 粘贴导入（自动跳过表头，支持 6~13 列：位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料[,法兰标准,型式,密封面,Class]）：")
                            .size(11.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add(
                        egui::TextEdit::multiline(csv_paste)
                            .desired_rows(3)
                            .desired_width(ui.available_width()),
                    );
                    ui.horizontal(|ui| {
                        if ui.button("解析粘贴内容并追加至上表").clicked() {
                            let outcome = pv_engine::parse_nozzle_csv_text_outcome(
                                csv_paste,
                                &preset.nozzle_pipe,
                                default_proj,
                            );
                            let cnt = outcome.rows.len();
                            let skip_cnt = outcome.skipped.len();
                            rows.extend(outcome.rows);
                            app.engine.status_message = if skip_cnt == 0 {
                                format!("已从粘贴文本解析并追加 {cnt} 个管口")
                            } else {
                                let reasons: Vec<String> = outcome
                                    .skipped
                                    .iter()
                                    .map(|s| format!("第{}行 {}", s.line_no, s.reason))
                                    .collect();
                                format!(
                                    "已从粘贴文本解析并追加 {cnt} 个管口；跳过 {skip_cnt} 行：{}",
                                    reasons.join("；")
                                )
                            };
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("取消").clicked() {
                                close_clicked = true;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(format!("确认导入 ({} 个)", rows.len()))
                                            .color(Color32::WHITE),
                                    )
                                    .fill(theme::ACCENT_BLUE),
                                )
                                .clicked()
                            {
                                let parent_id = resolve_target_main_id(app);
                                if let Some(pid) = parent_id {
                                    let nozzles: Vec<BatchNozzleSpec> =
                                        rows.iter().map(|p| p.spec.clone()).collect();
                                    submit_cmd = Some(EngineCommand::BatchAttachNozzles {
                                        parent_main_id: pid,
                                        nozzles,
                                    });
                                    close_clicked = true;
                                } else {
                                    app.engine.status_message =
                                        "当前文档无主构件，请先添加筒体后再批量挂载".to_string();
                                }
                            }
                        });
                    });
                },
            );
        }
        ActiveDialog::NozzleScheduleEditor { rows, last_outcome } => {
            // SEC-21：管口表 ↔ 模型双向驱动。
            // 行数据直接来自 extract_nozzle_schedule，编辑后经
            // EngineCommand::ApplyNozzleSchedule 按位号回写（单事务撤销）。
            crate::dialog_helpers::cad_modal_window_canvas(
                ctx,
                "pv_dlg_tools_mod_4",
                "管口表双向联动（模型 ↔ 图表实时编辑）",
                [1080.0, 545.0],
                &mut keep_open,
                |ui| {
                    ui.label(
                        RichText::new(
                            "下表由当前工程模型实时提取。修改任一单元格后点击「回写并驱动图纸」，"
                            .to_owned()
                            + "系统将按位号匹配既有管口并一次性更新模型、3D 场景与工程图（可撤销）。",
                        )
                        .size(11.0)
                        .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(4.0);

                    if rows.is_empty() {
                        ui.label(
                            RichText::new("当前文档没有任何管口/人孔。请先在「批量管口」中挂载。")
                                .color(theme::ACCENT_DARK),
                        );
                    } else {
                        egui::ScrollArea::both().max_height(350.0).show(ui, |ui| {
                            Grid::new("nozzle_schedule_editor_grid")
                                .num_columns(14)
                                .spacing([6.0, 4.0])
                                .striped(true)
                                .show(ui, |ui| {
                                    ui.label(RichText::new("位号").strong());
                                    ui.label(RichText::new("用途").strong());
                                    ui.label(RichText::new("DN").strong());
                                    ui.label(RichText::new("PN").strong());
                                    ui.label(RichText::new("外伸H").strong());
                                    ui.label(RichText::new("壁厚").strong());
                                    ui.label(RichText::new("轴向距").strong());
                                    ui.label(RichText::new("方位角").strong());
                                    ui.label(RichText::new("补强").strong());
                                    ui.label(RichText::new("人孔").strong());
                                    ui.label(RichText::new("材料").strong());
                                    ui.label(RichText::new("法兰标准").strong());
                                    ui.label(RichText::new("型式").strong());
                                    ui.label(RichText::new("密封面").strong());
                                    ui.end_row();

                                    for (i, r) in rows.iter_mut().enumerate() {
                                        let tag = r.tag.clone().unwrap_or_default();
                                        ui.label(RichText::new(&tag).strong());
                                        let purpose =
                                            r.service_purpose.get_or_insert_with(String::new);
                                        ui.add(
                                            egui::TextEdit::singleline(purpose).desired_width(78.0),
                                        );
                                        drag_opt(ui, &mut r.dn_mm, 10.0, 15.0..=6000.0);
                                        drag_opt(ui, &mut r.pn_mpa, 0.1, 0.0..=42.0);
                                        drag_opt(ui, &mut r.projection_mm, 10.0, 50.0..=12000.0);
                                        drag_opt(ui, &mut r.wall_thickness_mm, 0.5, 1.0..=300.0);
                                        drag_opt(ui, &mut r.axial_offset_mm, 20.0, 0.0..=60000.0);
                                        drag_opt(ui, &mut r.angle_deg, 5.0, 0.0..=360.0);
                                        let mut rp = r.has_repad.unwrap_or(false);
                                        if ui.checkbox(&mut rp, "").changed() {
                                            r.has_repad = Some(rp);
                                        }
                                        let mut mh = r.is_manhole.unwrap_or(false);
                                        if ui.checkbox(&mut mh, "").changed() {
                                            r.is_manhole = Some(mh);
                                        }
                                        let mat = r.material.get_or_insert_with(String::new);
                                        ui.add(egui::TextEdit::singleline(mat).desired_width(64.0));
                                        let fstd = r
                                            .flange_standard
                                            .get_or_insert_with(|| "HG/T 20592-2009".to_string());
                                        egui::ComboBox::from_id_salt(format!("ns_std_{i}"))
                                            .width(120.0)
                                            .selected_text(fstd.as_str())
                                            .show_ui(ui, |ui| {
                                                for s in [
                                                    "HG/T 20592-2009",
                                                    "HG/T 20615-2009",
                                                    "HG/T 20623A-2009",
                                                    "HG/T 20623B-2009",
                                                    "GB/T 9124.1-2019",
                                                ] {
                                                    ui.selectable_value(fstd, s.to_string(), s);
                                                }
                                            });
                                        let ftype =
                                            r.flange_type.get_or_insert_with(|| "WN".to_string());
                                        egui::ComboBox::from_id_salt(format!("ns_ft_{i}"))
                                            .width(52.0)
                                            .selected_text(ftype.as_str())
                                            .show_ui(ui, |ui| {
                                                for ft in ["WN", "SO", "PL", "BL", "IF", "LWN"] {
                                                    ui.selectable_value(ftype, ft.to_string(), ft);
                                                }
                                            });
                                        let fface =
                                            r.flange_facing.get_or_insert_with(|| "RF".to_string());
                                        egui::ComboBox::from_id_salt(format!("ns_fc_{i}"))
                                            .width(52.0)
                                            .selected_text(fface.as_str())
                                            .show_ui(ui, |ui| {
                                                for fc in ["RF", "FM", "M", "MFM", "TG", "FF", "RJ"]
                                                {
                                                    ui.selectable_value(fface, fc.to_string(), fc);
                                                }
                                            });
                                        ui.end_row();
                                    }
                                });
                        });
                    }

                    if !last_outcome.is_empty() {
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(last_outcome.as_str())
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    }

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("重新提取").clicked() {
                            if let Some(tab) = app.engine.current() {
                                *rows = extract_nozzle_schedule(&tab.doc);
                                *last_outcome = format!("已从模型重新提取 {} 个管口", rows.len());
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("取消").clicked() {
                                close_clicked = true;
                            }
                            let btn = egui::Button::new(
                                RichText::new(format!("回写并驱动图纸 ({}个)", rows.len()))
                                    .color(Color32::WHITE),
                            )
                            .fill(theme::ACCENT_BLUE);
                            if ui.add(btn).clicked() {
                                app.dispatch_core_command(EngineCommand::ApplyNozzleSchedule {
                                    rows: rows.clone(),
                                });
                                // 回写完成后再从模型重新提取，确保弹窗同步显示最新状态与回写结果
                                if let Some(tab) = app.engine.current() {
                                    *rows = extract_nozzle_schedule(&tab.doc);
                                }
                                *last_outcome = app.engine.status_message.clone();
                            }
                        });
                    });
                },
            );
        }
        ActiveDialog::ViewportConfig {
            scheme,
            scheme_path,
        } => {
            // `Dlg_Config`：视口背景 + 管口字高 + 显示精度 + 工程图底色 + 配色方案持久化
            #[derive(Clone, Copy, PartialEq, Eq)]
            enum CfgFooterAct {
                None,
                ResetDefault,
                Cancel,
                Apply,
            }
            let act = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_tools_mod_5",
                "视口与显示设置 · 背景、字高与配色方案",
                [465.0, 455.0],
                &mut keep_open,
                |ui| {
                    ui.label(RichText::new("1. 视口背景模式（线框模式下建议切换纯色）").strong());
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut scheme.background.gradient, false, "纯色");
                        ui.radio_value(&mut scheme.background.gradient, true, "渐变（经典青蓝）");
                        ui.separator();
                        ui.label("顶:");
                        ui.color_edit_button_srgb(&mut scheme.background.top_rgb);
                        ui.label("底:");
                        ui.color_edit_button_srgb(&mut scheme.background.bottom_rgb);
                    });
                    ui.horizontal(|ui| {
                        if ui.small_button("经典青蓝").clicked() {
                            scheme.background = BackgroundConfig::default();
                        }
                        if ui.small_button("纯白出图").clicked() {
                            scheme.background = BackgroundConfig {
                                gradient: false,
                                top_rgb: [255, 255, 255],
                                bottom_rgb: [255, 255, 255],
                            };
                        }
                        if ui.small_button("浅灰护眼").clicked() {
                            scheme.background = BackgroundConfig {
                                gradient: false,
                                top_rgb: [236, 240, 246],
                                bottom_rgb: [236, 240, 246],
                            };
                        }
                        if ui.small_button("深空暗色").clicked() {
                            scheme.background = BackgroundConfig {
                                gradient: true,
                                top_rgb: [36, 44, 56],
                                bottom_rgb: [18, 24, 32],
                            };
                        }
                    });

                    ui.separator();
                    ui.label(RichText::new("2. 3D 管口符号、模型显示精度与工程预览底色").strong());
                    Grid::new("dlg_cfg_display_grid")
                        .num_columns(2)
                        .spacing([10.0, 6.0])
                        .show(ui, |ui| {
                            ui.label("3D 管口符号字高 (px):");
                            ui.add(
                                egui::Slider::new(&mut scheme.nozzle_label_font_size, 8.0..=24.0)
                                    .step_by(0.5),
                            );
                            ui.end_row();
                            ui.label("管口符号样式:");
                            ui.horizontal(|ui| {
                                ui.radio_value(&mut scheme.nozzle_label_pill, false, "无框黑字");
                                ui.radio_value(&mut scheme.nozzle_label_pill, true, "淡黄胶囊标牌");
                            });
                            ui.end_row();
                            ui.label("模型显示精度 (默认 3):");
                            if ui
                                .add(
                                    egui::Slider::new(&mut scheme.display_precision, 1..=5)
                                        .suffix(" 档"),
                                )
                                .changed()
                                && pv_engine::set_mesh_precision(scheme.display_precision)
                                && let Some(tab) = app.engine.current_mut()
                            {
                                tab.rebuild_scene();
                            }
                            ui.end_row();
                            ui.label("预览工程图配色:");
                            let mut dark_cad = diagrams::is_dark_cad_diagram_mode();
                            if ui
                                .checkbox(&mut dark_cad, "经典 CAD 黑底 (不选为默认蓝图白底)")
                                .changed()
                            {
                                diagrams::set_dark_cad_diagram_mode(dark_cad);
                            }
                            ui.end_row();
                            ui.label("曲面轮廓勾边:");
                            if let Some(tab) = app.engine.current_mut() {
                                ui.checkbox(
                                    &mut tab.viewport.show_silhouettes,
                                    "视角切线自动勾勒 1.5px 轮廓线 (Silhouette)",
                                );
                            }
                            ui.end_row();
                        });
                    ui.label(
                        RichText::new(
                            "注：显示精度仅影响三维曲面显示光滑度，不影响实体重量与工程计算精度。",
                        )
                        .size(10.8)
                        .color(theme::TEXT_MUTED),
                    );

                    ui.separator();
                    ui.label(RichText::new("3. 元件配色板（7 色）与方案文件保存/加载").strong());
                    ui.horizontal(|ui| {
                        for col in &mut scheme.part_palette {
                            ui.color_edit_button_srgb(col);
                        }
                        if ui.small_button("套用到全机").clicked() {
                            let pal = scheme.part_palette;
                            if let Some(tab) = app.engine.current() {
                                let mut idx = 0usize;
                                for ap in &tab.doc.assemblies {
                                    for mc in &ap.main_chain {
                                        let c = pal[idx % pal.len()];
                                        let mut v = mc.visual;
                                        v.r = c[0];
                                        v.g = c[1];
                                        v.b = c[2];
                                        extra_cmds.push(EngineCommand::SetPartVisual {
                                            node_id: mc.id,
                                            visual: v,
                                        });
                                        idx += 1;
                                        for att in &mc.attachments {
                                            let ac = pal[idx % pal.len()];
                                            let mut av = att.visual;
                                            av.r = ac[0];
                                            av.g = ac[1];
                                            av.b = ac[2];
                                            extra_cmds.push(EngineCommand::SetPartVisual {
                                                node_id: att.id,
                                                visual: av,
                                            });
                                            idx += 1;
                                        }
                                    }
                                }
                                app.engine.status_message =
                                    "已按当前 7 色配色板更新整机构件颜色".to_string();
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("方案文件:");
                        ui.add(egui::TextEdit::singleline(scheme_path).desired_width(215.0));
                        if ui.small_button("保存").clicked() {
                            match serde_json::to_string_pretty(scheme) {
                                Ok(json) => {
                                    app.request_export_text_file(
                                        "视口配色与显示方案 (JSON)",
                                        scheme_path.trim().to_string(),
                                        json,
                                    );
                                }
                                Err(e) => {
                                    app.engine.status_message = format!("序列化配色方案失败：{e}")
                                }
                            }
                        }
                        if ui.small_button("加载").clicked() {
                            match std::fs::read_to_string(scheme_path.trim()) {
                                Ok(raw) => {
                                    match serde_json::from_str::<ViewportColorScheme>(&raw) {
                                        Ok(loaded) => {
                                            *scheme = loaded;
                                            if pv_engine::set_mesh_precision(
                                                scheme.display_precision,
                                            ) && let Some(tab) = app.engine.current_mut()
                                            {
                                                tab.rebuild_scene();
                                            }
                                            app.engine.status_message =
                                                format!("已加载配色与显示方案：{scheme_path}");
                                        }
                                        Err(e) => {
                                            app.engine.status_message =
                                                format!("解析配色方案失败：{e}")
                                        }
                                    }
                                }
                                Err(e) => {
                                    app.engine.status_message = format!("读取配色方案失败：{e}")
                                }
                            }
                        }
                    });
                },
                |ui| {
                    let mut res = CfgFooterAct::None;
                    ui.horizontal(|ui| {
                        if ui.button("恢复默认").clicked() {
                            res = CfgFooterAct::ResetDefault;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("取消").clicked() {
                                res = CfgFooterAct::Cancel;
                            }
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new("确定并应用").color(Color32::WHITE),
                                    )
                                    .fill(theme::ACCENT_BLUE),
                                )
                                .clicked()
                            {
                                res = CfgFooterAct::Apply;
                            }
                        });
                    });
                    if res == CfgFooterAct::None
                        && ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter)
                        })
                    {
                        res = CfgFooterAct::Apply;
                    }
                    res
                },
            )
            .unwrap_or(CfgFooterAct::None);
            match act {
                CfgFooterAct::None => {}
                CfgFooterAct::ResetDefault => {
                    *scheme = ViewportColorScheme::default();
                    diagrams::set_dark_cad_diagram_mode(false);
                    if pv_engine::set_mesh_precision(scheme.display_precision)
                        && let Some(tab) = app.engine.current_mut()
                    {
                        tab.rebuild_scene();
                    }
                }
                CfgFooterAct::Cancel => {
                    close_clicked = true;
                }
                CfgFooterAct::Apply => {
                    apply_scheme = Some(scheme.clone());
                    close_clicked = true;
                }
            }
        }
        ActiveDialog::TriClip => {
            let close_now = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_tools_mod_6",
                "剖视图 · 多轴与任意斜剖 + Stencil 实心封口",
                [500.0, 495.0],
                &mut keep_open,
                |ui| {
                    if let Some(tab) = app.engine.current_mut() {
                        let aabb = tab.scene.total_aabb;
                        let center = if aabb.is_valid() {
                            [
                                (aabb.min[0] + aabb.max[0]) * 0.5,
                                (aabb.min[1] + aabb.max[1]) * 0.5,
                                (aabb.min[2] + aabb.max[2]) * 0.5,
                            ]
                        } else {
                            [0.0, 0.0, 0.0]
                        };
                        let tri = &mut tab.viewport.tri_clip;
                        Grid::new("tri_clip_grid")
                            .num_columns(4)
                            .spacing([8.0, 6.0])
                            .show(ui, |ui| {
                                let rows: [(&str, usize, &mut pv_viewport::AxisClipPlane); 3] = [
                                    ("X 平面", 0, &mut tri.x),
                                    ("Y 平面", 1, &mut tri.y),
                                    ("Z 平面", 2, &mut tri.z),
                                ];
                                for (label, axis, plane) in rows {
                                    ui.checkbox(&mut plane.enabled, label);
                                    let lo = if aabb.is_valid() { aabb.min[axis] } else { 0.0 };
                                    let hi = if aabb.is_valid() {
                                        aabb.max[axis]
                                    } else {
                                        1000.0
                                    };
                                    let world_mm = lo + (hi - lo) * plane.ratio.clamp(0.0, 1.0);
                                    ui.add_enabled(
                                        plane.enabled,
                                        egui::Slider::new(&mut plane.ratio, 0.02..=0.98)
                                            .show_value(false),
                                    );
                                    let mut edit_mm = world_mm;
                                    if ui
                                        .add_enabled(
                                            plane.enabled,
                                            egui::DragValue::new(&mut edit_mm)
                                                .range(lo..=hi)
                                                .speed(10.0)
                                                .suffix(" mm"),
                                        )
                                        .changed()
                                    {
                                        let span = (hi - lo).max(1.0);
                                        plane.ratio = ((edit_mm - lo) / span).clamp(0.01, 0.99);
                                    }
                                    ui.add_enabled(
                                        plane.enabled,
                                        egui::Checkbox::new(&mut plane.invert, "反向"),
                                    );
                                    ui.end_row();
                                }
                            });
                        ui.add_space(4.0);
                        ui.horizontal_wrapped(|ui| {
                            ui.checkbox(
                                &mut tab.viewport.show_section_cap,
                                "实体实心封口 (Stencil)",
                            );
                            ui.checkbox(
                                &mut tab.viewport.show_section_hatch,
                                "按零件错角剖面线 (Hatch)",
                            );
                            ui.checkbox(&mut tab.viewport.show_silhouettes, "轮廓勾边");
                        });
                        ui.checkbox(
                            &mut tab.viewport.show_clip_planes,
                            "显示半透明剖切参考平面与位置读数（截图时可取消勾选）",
                        );

                        ui.separator();
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new("任意斜剖面（最多叠加 6 个平面）")
                                    .strong()
                                    .size(11.5),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui.small_button("30° 管口斜切").clicked() {
                                        tab.viewport.custom_clip_planes =
                                            vec![pv_viewport::ArbitraryClipPlane {
                                                enabled: true,
                                                name: "30°管口斜切".to_string(),
                                                origin: center,
                                                normal: [0.5, 0.0, 0.866_025_4],
                                            }];
                                    }
                                    if ui.small_button("45° 斜剖 (X+Y)").clicked() {
                                        tab.viewport.custom_clip_planes =
                                            vec![pv_viewport::ArbitraryClipPlane {
                                                enabled: true,
                                                name: "45°斜剖面".to_string(),
                                                origin: center,
                                                normal: [0.707_106_77, 0.707_106_77, 0.0],
                                            }];
                                    }
                                },
                            );
                        });
                        if tab.viewport.custom_clip_planes.is_empty() {
                            tab.viewport
                                .custom_clip_planes
                                .push(pv_viewport::ArbitraryClipPlane {
                                    enabled: false,
                                    name: "自定义斜剖".to_string(),
                                    origin: center,
                                    normal: [0.707_106_77, 0.707_106_77, 0.0],
                                });
                        }
                        if let Some(cp) = tab.viewport.custom_clip_planes.first_mut() {
                            ui.horizontal(|ui| {
                                ui.checkbox(&mut cp.enabled, "启用斜剖面");
                                ui.add(
                                    egui::TextEdit::singleline(&mut cp.name).desired_width(96.0),
                                );
                                if ui.small_button("过模型中心").clicked() {
                                    cp.origin = center;
                                }
                                if ui.small_button("反转法向").clicked() {
                                    cp.normal = [-cp.normal[0], -cp.normal[1], -cp.normal[2]];
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("过点(mm):")
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                for (lbl, idx) in [("X", 0usize), ("Y", 1), ("Z", 2)] {
                                    ui.label(lbl);
                                    ui.add_enabled(
                                        cp.enabled,
                                        egui::DragValue::new(&mut cp.origin[idx])
                                            .speed(10.0)
                                            .fixed_decimals(0),
                                    );
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("外法向:")
                                        .size(11.0)
                                        .color(theme::TEXT_SECONDARY),
                                );
                                for (lbl, idx) in [("nx", 0usize), ("ny", 1), ("nz", 2)] {
                                    ui.label(lbl);
                                    ui.add_enabled(
                                        cp.enabled,
                                        egui::DragValue::new(&mut cp.normal[idx])
                                            .range(-1.0..=1.0)
                                            .speed(0.05)
                                            .fixed_decimals(2),
                                    );
                                }
                            });
                        }

                        ui.separator();
                        let preset_id = ui.make_persistent_id("pv_tri_clip_preset_name");
                        let mut preset_name = ui.ctx().data_mut(|d| {
                            d.get_temp::<String>(preset_id)
                                .unwrap_or_else(|| "内件检查剖面".to_string())
                        });
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("剖切方案:").size(11.0));
                            ui.add(
                                egui::TextEdit::singleline(&mut preset_name).desired_width(130.0),
                            );
                            if ui.small_button("保存当前方案").clicked() {
                                tab.viewport.save_section_preset(preset_name.clone());
                            }
                        });
                        ui.ctx().data_mut(|d| d.insert_temp(preset_id, preset_name));
                        if !tab.viewport.saved_sections.is_empty() {
                            let mut apply_name: Option<String> = None;
                            let mut remove_idx: Option<usize> = None;
                            ui.horizontal_wrapped(|ui| {
                                for (idx, sec) in tab.viewport.saved_sections.iter().enumerate() {
                                    if ui.small_button(&sec.name).clicked() {
                                        apply_name = Some(sec.name.clone());
                                    }
                                    if ui.small_button("×").on_hover_text("删除方案").clicked()
                                    {
                                        remove_idx = Some(idx);
                                    }
                                }
                            });
                            if let Some(name) = apply_name {
                                tab.viewport.apply_section_preset(&name);
                            }
                            if let Some(idx) = remove_idx
                                && idx < tab.viewport.saved_sections.len()
                            {
                                tab.viewport.saved_sections.remove(idx);
                            }
                        }

                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.small_button("1/4 经典剖切 (X+Y)").clicked() {
                                tab.viewport.tri_clip.x = pv_viewport::AxisClipPlane {
                                    enabled: true,
                                    ratio: 0.5,
                                    invert: false,
                                };
                                tab.viewport.tri_clip.y = pv_viewport::AxisClipPlane {
                                    enabled: true,
                                    ratio: 0.5,
                                    invert: false,
                                };
                                tab.viewport.tri_clip.z.enabled = false;
                            }
                            if ui.small_button("纵剖半剖 (Y=50%)").clicked() {
                                tab.viewport.tri_clip.reset();
                                tab.viewport.tri_clip.y = pv_viewport::AxisClipPlane {
                                    enabled: true,
                                    ratio: 0.5,
                                    invert: false,
                                };
                            }
                            if ui.small_button("全部复位").clicked() {
                                tab.viewport.reset_all_clips();
                            }
                        });
                    }
                },
                |ui| {
                    let mut clicked = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("参数已实时作用于三维视口")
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
        ActiveDialog::TubeLayout(state) => {
            let (still_open, cmd) = show_tube_layout_window(app, ctx, state);
            if !still_open {
                close_clicked = true;
            }
            submit_cmd = cmd;
        }
        ActiveDialog::ClashReport => {
            let mut locate_node: Option<NodeId> = None;
            let mut auto_fix_requested = false;
            let close_now = crate::dialog_helpers::cad_modal_dialog(
                ctx,
                "pv_dlg_tools_mod_7",
                "3D 干涉与 50mm 安全净距检查报告",
                [650.0, 465.0],
                &mut keep_open,
                |ui| {
                    if let Some(tab) = app.engine.current() {
                        let total_alerts = tab.scene.clash_alerts.len();
                        let hard_count = tab
                            .scene
                            .clash_alerts
                            .iter()
                            .filter(|a| a.is_hard_clash)
                            .count();
                        let soft_count = total_alerts.saturating_sub(hard_count);

                        // 顶部 3 格 KPI 摘要卡片（干涉检查看板）
                        ui.columns(3, |cols| {
                            Frame::new()
                                .fill(theme::SURFACE_WHITE)
                                .stroke(Stroke::new(0.9, theme::BORDER_LIGHT))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(10, 6))
                                .show(&mut cols[0], |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(
                                        RichText::new("检出告警总数")
                                            .size(10.5)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    ui.label(
                                        RichText::new(format!("{total_alerts} 处"))
                                            .size(16.0)
                                            .strong()
                                            .color(theme::TEXT_PRIMARY),
                                    );
                                });

                            let (hard_bg, hard_border, hard_col) = if hard_count > 0 {
                                (
                                    Color32::from_rgb(254, 242, 242),
                                    Color32::from_rgb(248, 160, 160),
                                    Color32::from_rgb(208, 36, 36),
                                )
                            } else {
                                (
                                    Color32::from_rgb(236, 253, 245),
                                    Color32::from_rgb(134, 239, 172),
                                    Color32::from_rgb(21, 128, 61),
                                )
                            };
                            Frame::new()
                                .fill(hard_bg)
                                .stroke(Stroke::new(0.9, hard_border))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(10, 6))
                                .show(&mut cols[1], |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(
                                        RichText::new("红线硬干涉")
                                            .size(10.5)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    ui.label(
                                        RichText::new(format!("{hard_count} 处"))
                                            .size(16.0)
                                            .strong()
                                            .color(hard_col),
                                    );
                                });

                            let (soft_bg, soft_border, soft_col) = if soft_count > 0 {
                                (
                                    Color32::from_rgb(255, 251, 235),
                                    Color32::from_rgb(245, 198, 102),
                                    Color32::from_rgb(180, 96, 12),
                                )
                            } else {
                                (
                                    theme::SURFACE_WHITE,
                                    theme::BORDER_LIGHT,
                                    theme::TEXT_SECONDARY,
                                )
                            };
                            Frame::new()
                                .fill(soft_bg)
                                .stroke(Stroke::new(0.9, soft_border))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(10, 6))
                                .show(&mut cols[2], |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(
                                        RichText::new("50mm 净距预警")
                                            .size(10.5)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                    ui.label(
                                        RichText::new(format!("{soft_count} 处"))
                                            .size(16.0)
                                            .strong()
                                            .color(soft_col),
                                    );
                                });
                        });

                        ui.add_space(8.0);

                        if tab.scene.clash_alerts.is_empty() {
                            Frame::new()
                                .fill(Color32::from_rgb(236, 253, 245))
                                .stroke(Stroke::new(1.0, Color32::from_rgb(134, 239, 172)))
                                .corner_radius(CornerRadius::same(2))
                                .inner_margin(Margin::symmetric(12, 10))
                                .show(ui, |ui| {
                                    ui.set_min_width(ui.available_width());
                                    ui.label(
                                        RichText::new("✓ 干涉检查全部通过（0 处冲突）")
                                            .size(13.0)
                                            .strong()
                                            .color(Color32::from_rgb(21, 128, 61)),
                                    );
                                    ui.add_space(2.0);
                                    ui.label(
                                        RichText::new(
                                            "当前三维模型的管口法兰包络与支座区域均满足 50mm 安全净距要求，可直接进行工程出图。",
                                        )
                                        .size(11.0)
                                        .color(Color32::from_rgb(22, 101, 52)),
                                    );
                                });
                        } else {
                            let mut ordered: Vec<&pv_kernel::ClashAlert> =
                                tab.scene.clash_alerts.iter().collect();
                            ordered.sort_by_key(|a| !a.is_hard_clash);

                            let resolve_node = |part_name: &str| -> Option<NodeId> {
                                tab.scene
                                    .parts
                                    .iter()
                                    .find(|p| p.name == part_name)
                                    .map(|p| p.node_id)
                            };

                            egui::ScrollArea::vertical()
                                .id_salt("clash_report_scroll")
                                .max_height(280.0)
                                .show(ui, |ui| {
                                    for alert in ordered {
                                        let (badge_txt, badge_bg, badge_col, border_col) =
                                            if alert.is_hard_clash {
                                                (
                                                    "红线干涉",
                                                    Color32::from_rgb(254, 226, 226),
                                                    Color32::from_rgb(185, 28, 28),
                                                    Color32::from_rgb(248, 160, 160),
                                                )
                                            } else {
                                                (
                                                    "净距预警",
                                                    Color32::from_rgb(254, 243, 199),
                                                    Color32::from_rgb(146, 64, 14),
                                                    Color32::from_rgb(245, 198, 102),
                                                )
                                            };
                                        let node_a = resolve_node(&alert.part_a);
                                        let node_b = resolve_node(&alert.part_b);

                                        Frame::new()
                                            .fill(theme::SURFACE_WHITE)
                                            .stroke(Stroke::new(0.8, border_col))
                                            .corner_radius(CornerRadius::same(2))
                                            .inner_margin(Margin::symmetric(8, 6))
                                            .show(ui, |ui| {
                                                ui.set_min_width(ui.available_width());
                                                ui.horizontal(|ui| {
                                                    Frame::new()
                                                        .fill(badge_bg)
                                                        .corner_radius(CornerRadius::same(3))
                                                        .inner_margin(Margin::symmetric(5, 1))
                                                        .show(ui, |ui| {
                                                            ui.label(
                                                                RichText::new(badge_txt)
                                                                    .size(10.0)
                                                                    .strong()
                                                                    .color(badge_col),
                                                            );
                                                        });
                                                    ui.label(
                                                        RichText::new(format!(
                                                            "{} ↔ {}",
                                                            alert.part_a, alert.part_b
                                                        ))
                                                        .size(11.5)
                                                        .strong()
                                                        .color(theme::TEXT_PRIMARY),
                                                    );
                                                    ui.with_layout(
                                                        egui::Layout::right_to_left(egui::Align::Center),
                                                        |ui| {
                                                            if let Some(nb) = node_b
                                                                && ui
                                                                    .small_button(format!(
                                                                        "定位 {}",
                                                                        alert.part_b
                                                                    ))
                                                                    .on_hover_text(
                                                                        "在 3D 视口中选中并居中聚焦该构件",
                                                                    )
                                                                    .clicked()
                                                            {
                                                                locate_node = Some(nb);
                                                            }
                                                            if let Some(na) = node_a
                                                                && node_a != node_b
                                                                && ui
                                                                    .small_button(format!(
                                                                        "定位 {}",
                                                                        alert.part_a
                                                                    ))
                                                                    .on_hover_text(
                                                                        "在 3D 视口中选中并居中聚焦该构件",
                                                                    )
                                                                    .clicked()
                                                            {
                                                                locate_node = Some(na);
                                                            }
                                                        },
                                                    );
                                                });
                                                ui.add_space(2.0);
                                                ui.label(
                                                    RichText::new(&alert.message)
                                                        .size(11.0)
                                                        .color(theme::TEXT_SECONDARY),
                                                );
                                            });
                                        ui.add_space(4.0);
                                    }
                                });

                            ui.add_space(6.0);
                            ui.separator();
                            ui.add_space(4.0);
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(
                                        "检查标准：三维网格精确净距 ≥ 50mm（自动避让支持 Ctrl+Z 撤销）",
                                    )
                                    .size(10.5)
                                    .color(theme::TEXT_MUTED),
                                );
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("一键自动避让")
                                                        .color(Color32::WHITE)
                                                        .strong(),
                                                )
                                                .fill(Color32::from_rgb(208, 42, 42)),
                                            )
                                            .on_hover_text(
                                                "自动平移或错开碰撞的管口/吊耳，单次事务提交，可随时 Ctrl+Z 撤销",
                                            )
                                            .clicked()
                                        {
                                            auto_fix_requested = true;
                                        }
                                    },
                                );
                            });
                        }
                    }
                },
                |ui| {
                    let mut clicked = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("点击「定位」可在三维视口聚焦对应构件")
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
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
            if auto_fix_requested && let Some(tab) = app.engine.current() {
                let (cmds, notes) = build_clash_autofix_commands(&tab.doc, &tab.scene);
                if cmds.is_empty() {
                    app.engine.status_message =
                        "当前干涉项需人工调整（仅支持自动避让管口、鞍座与吊耳冲突）".to_string();
                } else {
                    let count = cmds.len();
                    submit_cmd = Some(EngineCommand::BatchTransaction {
                        label: "干涉一键自动避让".to_string(),
                        commands: cmds,
                    });
                    app.engine.status_message =
                        format!("已自动避让 {count} 个构件：{}", notes.join("；"));
                }
            }
            if let Some(nid) = locate_node {
                if let Some(tab) = app.engine.current_mut() {
                    tab.selected_node = Some(nid);
                }
                app.engine.fit_selected_node();
            }
        }
        _ => {
            return calc_tools::try_show_calc_tool_dialog(dlg, app, ctx, state);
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

/// 查找附属件所在父主构件的有效轴向长度（mm）
fn find_attachment_parent_length_mm(doc: &pv_model::PvDocument, att_id: NodeId) -> f64 {
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if mc.attachments.iter().any(|a| a.id == att_id) {
                return mc.kind.axial_advance_mm().max(600.0);
            }
        }
    }
    2400.0
}

/// 根据 3D 干涉与 50mm 净距告警列表生成「一键自动避让」事务命令（单节点去重，支持 Ctrl+Z 整体撤销）
fn build_clash_autofix_commands(
    doc: &pv_model::PvDocument,
    scene: &pv_kernel::EvaluatedScene,
) -> (Vec<EngineCommand>, Vec<String>) {
    let mut cmds = Vec::new();
    let mut notes = Vec::new();
    let mut touched = std::collections::HashSet::<NodeId>::new();

    let resolve_node = |part_name: &str| -> Option<NodeId> {
        scene
            .parts
            .iter()
            .find(|p| p.name == part_name)
            .map(|p| p.node_id)
    };

    for alert in &scene.clash_alerts {
        let (Some(na), Some(nb)) = (resolve_node(&alert.part_a), resolve_node(&alert.part_b))
        else {
            continue;
        };
        if na == nb {
            continue;
        }
        let (Some(att_a), Some(att_b)) = (doc.find_attachment(na), doc.find_attachment(nb)) else {
            continue;
        };

        // 1. 管口 ↔ 鞍座：保持鞍座受力跨距不动，沿远离鞍座方向平移管口
        let nozzle_saddle = match (&att_a.kind, &att_b.kind) {
            (
                AttachmentKind::Nozzle { .. },
                AttachmentKind::Saddle {
                    axial_offset_mm: sad_ax,
                    width_mm: sad_w,
                    ..
                },
            ) => Some((att_a, *sad_ax, *sad_w)),
            (
                AttachmentKind::Saddle {
                    axial_offset_mm: sad_ax,
                    width_mm: sad_w,
                    ..
                },
                AttachmentKind::Nozzle { .. },
            ) => Some((att_b, *sad_ax, *sad_w)),
            _ => None,
        };
        if let Some((noz, sad_ax, sad_w)) = nozzle_saddle {
            if touched.contains(&noz.id) {
                continue;
            }
            let mut kind = noz.kind.clone();
            if let AttachmentKind::Nozzle {
                dn_mm,
                axial_offset_mm,
                ..
            } = &mut kind
            {
                let parent_len = find_attachment_parent_length_mm(doc, noz.id);
                let margin = (sad_w * 0.5 + *dn_mm * 0.65 + 120.0).max(260.0);
                let lo = 120.0_f64;
                let hi = (parent_len - 120.0).max(lo);
                let right_pos = sad_ax + margin;
                let left_pos = sad_ax - margin;
                let next_ax = if *axial_offset_mm >= sad_ax {
                    if right_pos <= hi {
                        right_pos
                    } else {
                        left_pos.clamp(lo, hi)
                    }
                } else if left_pos >= lo {
                    left_pos
                } else {
                    right_pos.clamp(lo, hi)
                };
                *axial_offset_mm = next_ax.round();
                touched.insert(noz.id);
                notes.push(format!(
                    "{} 平移至 L={:.0}mm 避让鞍座",
                    noz.name, *axial_offset_mm
                ));
                cmds.push(EngineCommand::UpdateAttachment {
                    node_id: noz.id,
                    name: noz.name.clone(),
                    material: noz.material.clone(),
                    kind,
                });
            }
            continue;
        }

        // 2. 管口 ↔ 管口：优先轴向错开，超出壳体长度时改转方位角 45°
        if let (
            AttachmentKind::Nozzle {
                dn_mm: dn_a,
                axial_offset_mm: ax_a,
                ..
            },
            AttachmentKind::Nozzle {
                dn_mm: dn_b,
                axial_offset_mm: ax_b,
                ..
            },
        ) = (&att_a.kind, &att_b.kind)
        {
            let (mover, anchor_ax) = if *ax_b >= *ax_a && !touched.contains(&att_b.id) {
                (att_b, *ax_a)
            } else if !touched.contains(&att_a.id) {
                (att_a, *ax_b)
            } else {
                continue;
            };
            let mut kind = mover.kind.clone();
            if let AttachmentKind::Nozzle {
                axial_offset_mm,
                angle_deg,
                ..
            } = &mut kind
            {
                let parent_len = find_attachment_parent_length_mm(doc, mover.id);
                let sep = ((*dn_a + *dn_b) * 0.55 + 160.0).max(260.0);
                let lo = 120.0_f64;
                let hi = (parent_len - 120.0).max(lo);
                let cand = if *axial_offset_mm >= anchor_ax {
                    anchor_ax + sep
                } else {
                    anchor_ax - sep
                };
                if cand >= lo && cand <= hi && (cand - anchor_ax).abs() >= sep * 0.85 {
                    *axial_offset_mm = cand.round();
                    notes.push(format!("{} 平移至 L={:.0}mm", mover.name, *axial_offset_mm));
                } else {
                    *angle_deg = (*angle_deg + 45.0).rem_euclid(360.0);
                    notes.push(format!("{} 方位角转至 {:.0}°", mover.name, *angle_deg));
                }
                touched.insert(mover.id);
                cmds.push(EngineCommand::UpdateAttachment {
                    node_id: mover.id,
                    name: mover.name.clone(),
                    material: mover.material.clone(),
                    kind,
                });
            }
            continue;
        }

        // 3. 吊耳或管口与平台/梯子/吊耳冲突：优先周向旋转 30° 避让
        let rotate_target = match (&att_a.kind, &att_b.kind) {
            (AttachmentKind::LiftingLug { .. }, _) if !touched.contains(&att_a.id) => Some(att_a),
            (_, AttachmentKind::LiftingLug { .. }) if !touched.contains(&att_b.id) => Some(att_b),
            (AttachmentKind::Nozzle { .. }, _) if !touched.contains(&att_a.id) => Some(att_a),
            (_, AttachmentKind::Nozzle { .. }) if !touched.contains(&att_b.id) => Some(att_b),
            _ => None,
        };
        if let Some(target) = rotate_target {
            let mut kind = target.kind.clone();
            let rotated_deg = match &mut kind {
                AttachmentKind::LiftingLug {
                    start_angle_deg, ..
                } => {
                    *start_angle_deg = (*start_angle_deg + 30.0).rem_euclid(360.0);
                    Some(*start_angle_deg)
                }
                AttachmentKind::Nozzle { angle_deg, .. } => {
                    *angle_deg = (*angle_deg + 30.0).rem_euclid(360.0);
                    Some(*angle_deg)
                }
                _ => None,
            };
            if let Some(deg) = rotated_deg {
                touched.insert(target.id);
                notes.push(format!("{} 方位角避让至 {:.0}°", target.name, deg));
                cmds.push(EngineCommand::UpdateAttachment {
                    node_id: target.id,
                    name: target.name.clone(),
                    material: target.material.clone(),
                    kind,
                });
            }
        }
    }

    (cmds, notes)
}
