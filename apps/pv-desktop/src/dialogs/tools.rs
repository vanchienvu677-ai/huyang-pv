//! 工具、向导与视口配置类弹窗（装配点、向导建模、批量管口、背景配置、三向剖切、2D布管、干涉报告）

use super::*;

/// SEC-21 管口表编辑器：编辑 `Option<f64>` 单元格。
///
/// `None`（未指定）以 `—` 占位显示，点击后落入 `Some(默认值)` 再编辑，
/// 避免把"未指定"误显示为 0 而导致用户以为该字段真的是 0。
fn drag_opt(ui: &mut egui::Ui, cell: &mut Option<f64>, speed: f64, range: std::ops::RangeInclusive<f64>) {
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
            is_vertical,
            dup_offset_mm,
        } => {
            egui::Window::new("装配点坐标定位与组合件复制（汽包/重叠换热器）")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 450.0, 290.0))
                .show(ctx, |ui| {
                    Grid::new("ap_edit_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                        ui.label("装配点名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("基准姿态:");
                        ui.horizontal(|ui| {
                            ui.radio_value(is_vertical, true, "立式 (+Z)");
                            ui.radio_value(is_vertical, false, "卧式 (+X)");
                        });
                        ui.end_row();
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
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("复制为新装配点").clicked() {
                            submit_cmd = Some(EngineCommand::DuplicateAssemblyPoint {
                                assembly_index: *assembly_index,
                                offset_mm: *dup_offset_mm,
                            });
                            close_clicked = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("取消").clicked() {
                                close_clicked = true;
                            }
                            if ui
                                .add(egui::Button::new(RichText::new("保存定位").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                .clicked()
                            {
                                submit_cmd = Some(EngineCommand::UpdateAssemblyPoint {
                                    assembly_index: *assembly_index,
                                    name: name.clone(),
                                    origin_mm: *origin_mm,
                                    orientation: if *is_vertical {
                                        Orientation::Vertical
                                    } else {
                                        Orientation::Horizontal
                                    },
                                });
                                close_clicked = true;
                            }
                        });
                    });
                });
        }
        ActiveDialog::EquipmentWizard(spec) => {
            egui::Window::new("设备向导式建模（立/卧容器 · 塔器 · 换热器）")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 480.0, 340.0))
                .show(ctx, |ui| {
                    Grid::new("wiz_form").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label("设备型式:");
                        egui::ComboBox::from_id_salt("wizard_eq_type")
                            .width(210.0)
                            .selected_text(spec.equipment_type.label())
                            .show_ui(ui, |ui| {
                                for t in WizardEquipmentType::ALL {
                                    ui.selectable_value(&mut spec.equipment_type, t, t.label());
                                }
                            });
                        ui.end_row();
                        ui.label("设备位号:");
                        ui.text_edit_singleline(&mut spec.equipment_tag);
                        ui.end_row();
                        ui.label("设备名称:");
                        ui.text_edit_singleline(&mut spec.equipment_name);
                        ui.end_row();
                        ui.label("主体材料:");
                        ui.text_edit_singleline(&mut spec.material);
                        ui.end_row();
                        ui.label("主壳体内径 Di (mm):");
                        ui.add(egui::DragValue::new(&mut spec.inner_diameter_mm).range(300.0..=10000.0).speed(20.0));
                        ui.end_row();
                        ui.label("直筒段长度 L (mm):");
                        ui.add(egui::DragValue::new(&mut spec.shell_length_mm).range(500.0..=30000.0).speed(50.0));
                        ui.end_row();
                        ui.label("壳体名义壁厚 δn (mm):");
                        ui.add(egui::DragValue::new(&mut spec.shell_thickness_mm).range(4.0..=120.0).speed(0.5));
                        ui.end_row();
                        ui.label("设计压力 / 温度:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(&mut spec.design_pressure_mpa).range(0.0..=35.0).speed(0.1));
                            ui.label("MPa  /");
                            ui.add(egui::DragValue::new(&mut spec.design_temp_c).range(-196.0..=600.0).speed(5.0));
                            ui.label("℃");
                        });
                        ui.end_row();
                        ui.label("自动配置支座:");
                        ui.checkbox(&mut spec.include_supports, "自动生成鞍座 / 耳座 / 裙座");
                        ui.end_row();
                    });
                    ui.add_space(10.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            close_clicked = true;
                        }
                        if ui
                            .add(egui::Button::new(RichText::new("一键生成设备模型").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                            .clicked()
                        {
                            submit_cmd = Some(EngineCommand::GenerateFromWizard {
                                spec: spec.clone(),
                            });
                            close_clicked = true;
                        }
                    });
                });
        }
        ActiveDialog::BatchNozzles {
            rows,
            csv_paste,
            csv_file_path,
        } => {
            let preset = active_material_preset(app);
            let default_proj = (app.suggested_diameter_mm() * 0.5 + 320.0).max(650.0);
            egui::Window::new("批量管口表编辑与 CSV/Excel 文件导入（借鉴 VCAD batgbfl）")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(true)
                .default_size(gh_window_clamp_size(ctx, 960.0, 490.0))
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("表格行编辑（支持直接修改材料与管法兰标准/型式/密封面，点击确定一次性挂载至当前主构件）：")
                            .size(11.5)
                            .strong(),
                    );
                    let mut remove_idx = None;
                    egui::ScrollArea::both().max_height(200.0).show(ui, |ui| {
                        Grid::new("batch_noz_grid").striped(true).spacing([6.0, 4.0]).show(ui, |ui| {
                            ui.label("位号");
                            ui.label("DN");
                            ui.label("外伸H");
                            ui.label("壁厚");
                            ui.label("轴向距");
                            ui.label("方位°");
                            ui.label("补强");
                            ui.label("PN");
                            ui.label("材料");
                            ui.label("法兰标准");
                            ui.label("型式");
                            ui.label("密封面");
                            ui.label("删");
                            ui.end_row();
                            for (i, r) in rows.iter_mut().enumerate() {
                                ui.add(egui::TextEdit::singleline(&mut r.name).desired_width(64.0));
                                ui.add(egui::DragValue::new(&mut r.dn_mm).range(15.0..=1600.0).speed(5.0));
                                ui.add(egui::DragValue::new(&mut r.projection_mm).range(200.0..=5000.0).speed(10.0));
                                ui.add(egui::DragValue::new(&mut r.wall_thickness_mm).range(3.0..=50.0).speed(0.5));
                                ui.add(egui::DragValue::new(&mut r.axial_offset_mm).range(0.0..=25000.0).speed(20.0));
                                ui.add(egui::DragValue::new(&mut r.angle_deg).range(0.0..=360.0).speed(5.0));
                                ui.checkbox(&mut r.has_repad, "");
                                ui.add(egui::DragValue::new(&mut r.pn_mpa).range(0.0..=25.0).speed(0.2));
                                ui.add(egui::TextEdit::singleline(&mut r.material).desired_width(58.0));
                                egui::ComboBox::from_id_salt(format!("bn_std_{i}"))
                                    .width(120.0)
                                    .selected_text(&r.flange_spec.standard)
                                    .show_ui(ui, |ui| {
                                        for std in ["HG/T 20592-2009", "HG/T 20615-2009", "HG/T 20623A-2009", "HG/T 20623B-2009", "GB/T 9124.1-2019"] {
                                            ui.selectable_value(&mut r.flange_spec.standard, std.to_string(), std);
                                        }
                                    });
                                egui::ComboBox::from_id_salt(format!("bn_ft_{i}"))
                                    .width(52.0)
                                    .selected_text(&r.flange_spec.flange_type)
                                    .show_ui(ui, |ui| {
                                        for ft in ["WN", "SO", "PL", "BL", "IF", "LWN"] {
                                            ui.selectable_value(&mut r.flange_spec.flange_type, ft.to_string(), ft);
                                        }
                                    });
                                egui::ComboBox::from_id_salt(format!("bn_fc_{i}"))
                                    .width(52.0)
                                    .selected_text(&r.flange_spec.facing)
                                    .show_ui(ui, |ui| {
                                        for fc in ["RF", "FM", "M", "MFM", "TG", "FF", "RJ"] {
                                            ui.selectable_value(&mut r.flange_spec.facing, fc.to_string(), fc);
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
                    ui.horizontal(|ui| {
                        if ui.small_button("＋ 新增一行").clicked() {
                            let next_n = rows.len() + 1;
                            rows.push(BatchNozzleSpec {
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
                            let p = std::path::Path::new(csv_file_path.as_str());
                            if let Some(par) = p.parent() && !par.as_os_str().is_empty() {
                                let _ = std::fs::create_dir_all(par);
                            }
                            let tpl_bom = format!("\u{feff}{tpl}");
                            match std::fs::write(p, tpl_bom.as_bytes()) {
                                Ok(()) => app.engine.status_message = format!("已导出管口表模板至 {csv_file_path}"),
                                Err(e) => app.engine.status_message = format!("导出模板失败：{e}"),
                            }
                        }
                    });
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.label("本地 CSV/TSV 文件:");
                        ui.add(egui::TextEdit::singleline(csv_file_path).desired_width(300.0));
                        if ui.button("读取文件并追加").clicked() {
                            match std::fs::read_to_string(csv_file_path.trim()) {
                                Ok(content) => {
                                    let parsed = pv_engine::parse_nozzle_csv_text(&content, &preset.nozzle_pipe, default_proj);
                                    let cnt = parsed.len();
                                    rows.extend(parsed);
                                    app.engine.status_message = format!("已从 {csv_file_path} 解析并追加 {cnt} 个管口");
                                }
                                Err(e) => {
                                    app.engine.status_message = format!("读取 {csv_file_path} 失败：{e}");
                                }
                            }
                        }
                    });
                    ui.label(
                        RichText::new("直接从 Excel/CSV 粘贴导入（自动跳过表头，支持 6~13 列：位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料[,法兰标准,型式,密封面,Class]）：")
                            .size(11.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add(egui::TextEdit::multiline(csv_paste).desired_rows(3).desired_width(ui.available_width()));
                    ui.horizontal(|ui| {
                        if ui.button("解析粘贴内容并追加至上表").clicked() {
                            let parsed = pv_engine::parse_nozzle_csv_text(csv_paste, &preset.nozzle_pipe, default_proj);
                            let cnt = parsed.len();
                            rows.extend(parsed);
                            app.engine.status_message = format!("已从粘贴文本解析并追加 {cnt} 个管口");
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("取消").clicked() {
                                close_clicked = true;
                            }
                            if ui
                                .add(egui::Button::new(RichText::new(format!("批量挂载 ({}个)", rows.len())).color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                .clicked()
                            {
                                let parent_id = resolve_target_main_id(app);
                                if let Some(pid) = parent_id {
                                    submit_cmd = Some(EngineCommand::BatchAttachNozzles {
                                        parent_main_id: pid,
                                        nozzles: rows.clone(),
                                    });
                                    close_clicked = true;
                                } else {
                                    app.engine.status_message =
                                        "当前文档无主构件，请先添加筒体后再批量挂载".to_string();
                                }
                            }
                        });
                    });
                });
        }
        ActiveDialog::NozzleScheduleEditor { rows, last_outcome } => {
            // SEC-21：管口表 ↔ 模型双向驱动。
            // 行数据直接来自 extract_nozzle_schedule，编辑后经
            // EngineCommand::ApplyNozzleSchedule 按位号回写（单事务撤销）。
            egui::Window::new("管口表双向驱动（SEC-21：模型 ↔ 图表联动）")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(true)
                .default_size(gh_window_clamp_size(ctx, 1080.0, 540.0))
                .show(ctx, |ui| {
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
                                        let purpose = r.service_purpose.get_or_insert_with(String::new);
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
                                        ui.add(
                                            egui::TextEdit::singleline(mat).desired_width(64.0),
                                        );
                                        let fstd = r.flange_standard.get_or_insert_with(|| "HG/T 20592-2009".to_string());
                                        egui::ComboBox::from_id_salt(format!("ns_std_{i}"))
                                            .width(120.0)
                                            .selected_text(fstd.as_str())
                                            .show_ui(ui, |ui| {
                                                for s in ["HG/T 20592-2009", "HG/T 20615-2009", "HG/T 20623A-2009", "HG/T 20623B-2009", "GB/T 9124.1-2019"] {
                                                    ui.selectable_value(fstd, s.to_string(), s);
                                                }
                                            });
                                        let ftype = r.flange_type.get_or_insert_with(|| "WN".to_string());
                                        egui::ComboBox::from_id_salt(format!("ns_ft_{i}"))
                                            .width(52.0)
                                            .selected_text(ftype.as_str())
                                            .show_ui(ui, |ui| {
                                                for ft in ["WN", "SO", "PL", "BL", "IF", "LWN"] {
                                                    ui.selectable_value(ftype, ft.to_string(), ft);
                                                }
                                            });
                                        let fface = r.flange_facing.get_or_insert_with(|| "RF".to_string());
                                        egui::ComboBox::from_id_salt(format!("ns_fc_{i}"))
                                            .width(52.0)
                                            .selected_text(fface.as_str())
                                            .show_ui(ui, |ui| {
                                                for fc in ["RF", "FM", "M", "MFM", "TG", "FF", "RJ"] {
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
                        ui.with_layout(
                            egui::Layout::right_to_left(egui::Align::Center),
                            |ui| {
                                if ui.button("取消").clicked() {
                                    close_clicked = true;
                                }
                                let btn = egui::Button::new(
                                    RichText::new(format!("回写并驱动图纸 ({}个)", rows.len()))
                                        .color(Color32::WHITE),
                                )
                                .fill(theme::ACCENT_BLUE);
                                if ui.add(btn).clicked() {
                                    app.engine.dispatch(EngineCommand::ApplyNozzleSchedule {
                                        rows: rows.clone(),
                                    });
                                    // 回写完成后再从模型重新提取，确保弹窗同步显示最新状态与回写结果
                                    if let Some(tab) = app.engine.current() {
                                        *rows = extract_nozzle_schedule(&tab.doc);
                                    }
                                    *last_outcome = app.engine.status_message.clone();
                                }
                            },
                        );
                    });
                });
        }
        ActiveDialog::ViewportConfig { scheme, scheme_path } => {
            // 1:1 复刻高惠手册 §3.7 & §3.10 `Dlg_Config`：背景色 + 管口字高 + 显示精度 + 配色方案持久化
            egui::Window::new("Dlg_Config — 视口背景、字高与配色方案设置")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 430.0, 385.0))
                .show(ctx, |ui| {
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
                    ui.label(RichText::new("2. 3D 管口符号与模型显示精度（对齐高惠手册 §3.7 / §3.10）").strong());
                    Grid::new("dlg_cfg_display_grid").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                        ui.label("3D 管口符号字高 (px):");
                        ui.add(egui::Slider::new(&mut scheme.nozzle_label_font_size, 8.0..=24.0).step_by(0.5));
                        ui.end_row();
                        ui.label("管口符号样式:");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut scheme.nozzle_label_pill, false, "无框黑字");
                            ui.radio_value(&mut scheme.nozzle_label_pill, true, "淡黄胶囊标牌");
                        });
                        ui.end_row();
                        ui.label("模型显示精度 (默认 3):");
                        if ui
                            .add(egui::Slider::new(&mut scheme.display_precision, 1..=5).suffix(" 档"))
                            .changed()
                            && pv_engine::set_mesh_precision(scheme.display_precision)
                            && let Some(tab) = app.engine.current_mut()
                        {
                            tab.rebuild_scene();
                        }
                        ui.end_row();
                    });
                    ui.label(
                        RichText::new("注：显示精度仅影响三维曲面显示光滑度，不影响实体重量与工程计算精度。")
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
                                        extra_cmds.push(EngineCommand::SetPartVisual { node_id: mc.id, visual: v });
                                        idx += 1;
                                        for att in &mc.attachments {
                                            let ac = pal[idx % pal.len()];
                                            let mut av = att.visual;
                                            av.r = ac[0];
                                            av.g = ac[1];
                                            av.b = ac[2];
                                            extra_cmds.push(EngineCommand::SetPartVisual { node_id: att.id, visual: av });
                                            idx += 1;
                                        }
                                    }
                                }
                                app.engine.status_message = "已按当前 7 色配色板更新整机构件颜色".to_string();
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("方案文件:");
                        ui.add(egui::TextEdit::singleline(scheme_path).desired_width(215.0));
                        if ui.small_button("保存").clicked() {
                            let p = std::path::Path::new(scheme_path.trim());
                            if let Some(par) = p.parent() && !par.as_os_str().is_empty() {
                                let _ = std::fs::create_dir_all(par);
                            }
                            match serde_json::to_string_pretty(scheme) {
                                Ok(json) => match std::fs::write(p, json.as_bytes()) {
                                    Ok(()) => app.engine.status_message = format!("已保存配色与显示方案至 {scheme_path}"),
                                    Err(e) => app.engine.status_message = format!("保存配色方案失败：{e}"),
                                },
                                Err(e) => app.engine.status_message = format!("序列化配色方案失败：{e}"),
                            }
                        }
                        if ui.small_button("加载").clicked() {
                            match std::fs::read_to_string(scheme_path.trim()) {
                                Ok(raw) => match serde_json::from_str::<ViewportColorScheme>(&raw) {
                                    Ok(loaded) => {
                                        *scheme = loaded;
                                        if pv_engine::set_mesh_precision(scheme.display_precision)
                                            && let Some(tab) = app.engine.current_mut()
                                        {
                                            tab.rebuild_scene();
                                        }
                                        app.engine.status_message = format!("已加载配色与显示方案：{scheme_path}");
                                    }
                                    Err(e) => app.engine.status_message = format!("解析配色方案失败：{e}"),
                                },
                                Err(e) => app.engine.status_message = format!("读取配色方案失败：{e}"),
                            }
                        }
                    });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("恢复原版默认").clicked() {
                            *scheme = ViewportColorScheme::default();
                            if pv_engine::set_mesh_precision(scheme.display_precision)
                                && let Some(tab) = app.engine.current_mut()
                            {
                                tab.rebuild_scene();
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new(RichText::new("确定并应用").color(Color32::WHITE)).fill(theme::ACCENT_BLUE)).clicked() {
                                apply_scheme = Some(scheme.clone());
                                close_clicked = true;
                            }
                        });
                    });
                });
        }
        ActiveDialog::TriClip => {
            egui::Window::new("剖视图 — X/Y/Z 独立三向正反向剖切")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 430.0, 260.0))
                .show(ctx, |ui| {
                    if let Some(tab) = app.engine.current_mut() {
                        let aabb = tab.scene.total_aabb;
                        let tri = &mut tab.viewport.tri_clip;
                        Grid::new("tri_clip_grid")
                            .num_columns(4)
                            .spacing([8.0, 8.0])
                            .show(ui, |ui| {
                                let rows: [(&str, usize, &mut pv_viewport::AxisClipPlane); 3] = [
                                    ("X 平面", 0, &mut tri.x),
                                    ("Y 平面", 1, &mut tri.y),
                                    ("Z 平面", 2, &mut tri.z),
                                ];
                                for (label, axis, plane) in rows {
                                    ui.checkbox(&mut plane.enabled, label);
                                    let lo = if aabb.is_valid() { aabb.min[axis] } else { 0.0 };
                                    let hi = if aabb.is_valid() { aabb.max[axis] } else { 1000.0 };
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
                        ui.add_space(6.0);
                        ui.checkbox(
                            &mut tab.viewport.show_clip_planes,
                            "显示半透明剖切参考平面与位置读数（截图时可取消勾选）",
                        );
                        ui.label(
                            RichText::new("支持 X/Y/Z 任意组合同时剖切（GPU 实时 60fps 裁剪 + 射线拾取同步过滤）")
                                .size(11.0)
                                .color(theme::TEXT_MUTED),
                        );
                        ui.separator();
                        ui.horizontal(|ui| {
                            if ui.small_button("1/4 经典剖切 (X+Y)").clicked() {
                                tab.viewport.tri_clip.x = pv_viewport::AxisClipPlane { enabled: true, ratio: 0.5, invert: false };
                                tab.viewport.tri_clip.y = pv_viewport::AxisClipPlane { enabled: true, ratio: 0.5, invert: false };
                                tab.viewport.tri_clip.z.enabled = false;
                            }
                            if ui.small_button("纵剖半剖 (Y=50%)").clicked() {
                                tab.viewport.tri_clip.reset();
                                tab.viewport.tri_clip.y = pv_viewport::AxisClipPlane { enabled: true, ratio: 0.5, invert: false };
                            }
                            if ui.small_button("全部复位").clicked() {
                                tab.viewport.tri_clip.reset();
                                tab.viewport.clip_axis = pv_viewport::ClipAxis::Off;
                            }
                        });
                    }
                });
        }
        ActiveDialog::TubeLayout(state) => {
            let (still_open, cmd) = show_tube_layout_window(app, ctx, state);
            if !still_open {
                close_clicked = true;
            }
            submit_cmd = cmd;
        }
        ActiveDialog::ClashReport => {
            egui::Window::new("3D 干涉与 50mm 安全净距检查报告")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(true)
                .default_size(gh_window_clamp_size(ctx, 540.0, 360.0))
                .show(ctx, |ui| {
                    if let Some(tab) = app.engine.current() {
                        if tab.scene.clash_alerts.is_empty() {
                            ui.label(
                                RichText::new("✅ 全机未检测到硬碰撞或小于 50mm 的安全净距告警。")
                                    .color(theme::WORKSHOP_GREEN)
                                    .strong(),
                            );
                        } else {
                            let hard_count = tab
                                .scene
                                .clash_alerts
                                .iter()
                                .filter(|a| a.is_hard_clash)
                                .count();
                            let soft_count = tab.scene.clash_alerts.len() - hard_count;
                            ui.label(
                                RichText::new(format!(
                                    "共发现 {} 处：红线硬干涉 {} 处，50mm 安全净距预警 {} 处",
                                    tab.scene.clash_alerts.len(),
                                    hard_count,
                                    soft_count
                                ))
                                .strong(),
                            );
                            ui.add_space(4.0);
                            let mut ordered: Vec<&pv_kernel::ClashAlert> =
                                tab.scene.clash_alerts.iter().collect();
                            ordered.sort_by_key(|a| !a.is_hard_clash);
                            egui::ScrollArea::vertical()
                                .id_salt("clash_report_scroll")
                                .max_height(280.0)
                                .show(ui, |ui| {
                                    for alert in ordered {
                                        let col = if alert.is_hard_clash {
                                            Color32::from_rgb(208, 42, 42)
                                        } else {
                                            Color32::from_rgb(198, 128, 18)
                                        };
                                        let prefix = if alert.is_hard_clash {
                                            "[红线干涉]"
                                        } else {
                                            "[净距预警]"
                                        };
                                        ui.label(
                                            RichText::new(format!("{prefix} {}", alert.message))
                                                .color(col),
                                        );
                                    }
                                });
                        }
                    }
                });
        }
        ActiveDialog::SiloCalc {
            tab,
            input,
            synced_from_model,
        } => {
            let mut open_formula_report: Option<pv_engine::FormulaReport> = None;
            let res = pv_engine::SiloEngine::calculate_detailed(input);
            egui::Window::new("料仓计算 — GB 50077 / GB 50011 / NB/T 47041")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(true)
                .default_size(gh_window_clamp_size(ctx, 780.0, 560.0))
                .show(ctx, |ui| {
                    // 顶部 5 页签（对标高惠料仓计算：设计主体参数 / 仓顶裙座数据 / 筒体数据 / 料斗数据 / 裙座数据）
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
                                .on_hover_text("从当前 3D 料仓模型自动抓取筒体、锥斗、仓顶与裙座实际几何尺寸")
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
                                                if !hopper_found || cand_out < input.base.outlet_diameter_mm {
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
                                                    input.roof_angle_deg = (*rise_height_mm / (*diameter_mm * 0.5))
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
                                                let raw_id = (*bottom_diameter_mm - 180.0).max(200.0);
                                                input.skirt_base_id_mm = if input.skirt_base_od_mm > 240.0 {
                                                    raw_id.min(input.skirt_base_od_mm - 40.0)
                                                } else {
                                                    raw_id
                                                };
                                                if *base_ring_thickness_mm > 6.0 {
                                                    input.skirt_base_thk_mm = *base_ring_thickness_mm;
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

                    egui::ScrollArea::vertical().max_height(355.0).show(ui, |ui| match *tab {
                        0 => {
                            gh_group_box(ui, "设计主体与地震工况参数", |ui| {
                                Grid::new("silo_tab0").num_columns(4).spacing([10.0, 6.0]).show(ui, |ui| {
                                    ui.label(RichText::new("筒仓内径 D (mm):").color(hi_col));
                                    ui.add(egui::DragValue::new(&mut input.base.diameter_mm).range(500.0..=20000.0).speed(50.0));
                                    ui.label(RichText::new("直筒仓壁高 H (mm):").color(hi_col));
                                    ui.add(egui::DragValue::new(&mut input.base.cylinder_height_mm).range(500.0..=40000.0).speed(100.0));
                                    ui.end_row();
                                    ui.label("散料堆积密度 (kg/m³):");
                                    ui.add(egui::DragValue::new(&mut input.base.bulk_density_kg_m3).range(150.0..=3000.0).speed(10.0));
                                    ui.label("结构材密度 (kg/m³):");
                                    ui.add(egui::DragValue::new(&mut input.steel_density_kg_m3).range(2500.0..=8500.0).speed(50.0));
                                    ui.end_row();
                                    ui.label("壁摩擦系数 μ:");
                                    ui.add(egui::DragValue::new(&mut input.base.wall_friction_mu).range(0.10..=0.85).speed(0.01));
                                    ui.label("侧压力系数 k:");
                                    ui.add(egui::DragValue::new(&mut input.base.lateral_pressure_ratio_k).range(0.20..=0.85).speed(0.01));
                                    ui.end_row();
                                    ui.label("阻尼比 ζ:");
                                    ui.add(egui::DragValue::new(&mut input.damping_ratio).range(0.01..=0.15).speed(0.005));
                                    ui.label("地震影响系数 αmax:");
                                    ui.add(egui::DragValue::new(&mut input.seismic_alpha_max).range(0.04..=0.90).speed(0.01));
                                    ui.end_row();
                                    ui.label("扶梯平台总重 (kg):");
                                    ui.add(egui::DragValue::new(&mut input.ladder_platform_mass_kg).range(0.0..=50000.0).speed(20.0));
                                    ui.label("许用应力 [σ] (MPa):");
                                    ui.add(egui::DragValue::new(&mut input.base.allowable_stress_mpa).range(40.0..=350.0).speed(2.0));
                                    ui.end_row();
                                });
                            });
                        }
                        1 => {
                            ui.columns(2, |cols| {
                                gh_group_box(&mut cols[0], "仓顶参数", |ui| {
                                    Grid::new("silo_tab1_roof").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                        ui.label(RichText::new("仓顶板与水平夹角 (°):").color(hi_col));
                                        ui.add(egui::DragValue::new(&mut input.roof_angle_deg).range(5.0..=45.0).speed(0.5));
                                        ui.end_row();
                                        ui.label(RichText::new("仓顶板厚度 (mm):").color(hi_col));
                                        ui.add(egui::DragValue::new(&mut input.roof_thickness_mm).range(3.0..=40.0).speed(0.5));
                                        ui.end_row();
                                        ui.label("仓顶径向加强筋数量:");
                                        ui.add(egui::DragValue::new(&mut input.roof_rib_count).range(0..=64));
                                        ui.end_row();
                                        ui.label("仓顶其他附件质量 (kg):");
                                        ui.add(egui::DragValue::new(&mut input.roof_extra_mass_kg).range(0.0..=20000.0).speed(10.0));
                                        ui.end_row();
                                    });
                                });
                                gh_group_box(&mut cols[1], "裙座关键参数联动预览", |ui| {
                                    Grid::new("silo_tab1_skirt").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                        ui.label(RichText::new("基础环厚度 (mm):").color(hi_col));
                                        ui.add(egui::DragValue::new(&mut input.skirt_base_thk_mm).range(10.0..=120.0).speed(1.0));
                                        ui.end_row();
                                        ui.label(RichText::new("基础环内径 (mm):").color(hi_col));
                                        ui.add(egui::DragValue::new(&mut input.skirt_base_id_mm).range(300.0..=20000.0).speed(10.0));
                                        ui.end_row();
                                        ui.label(RichText::new("基础环外径 (mm):").color(hi_col));
                                        ui.add(egui::DragValue::new(&mut input.skirt_base_od_mm).range(400.0..=22000.0).speed(10.0));
                                        ui.end_row();
                                        ui.label(RichText::new("螺栓座个数:").color(hi_col));
                                        ui.add(egui::DragValue::new(&mut input.skirt_bolt_count).range(4..=96));
                                        ui.end_row();
                                    });
                                });
                            });
                        }
                        2 => {
                            gh_group_box(ui, "仓壁筒体数据", |ui| {
                                Grid::new("silo_tab2").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                                    ui.label(RichText::new("仓壁名义厚度 δn (mm):").color(hi_col));
                                    ui.add(egui::DragValue::new(&mut input.shell_thickness_mm).range(4.0..=80.0).speed(0.5));
                                    ui.end_row();
                                    ui.label("腐蚀/磨损裕量 C2 (mm):");
                                    ui.add(egui::DragValue::new(&mut input.base.wear_allowance_mm).range(0.0..=10.0).speed(0.5));
                                    ui.end_row();
                                    ui.label("材料负偏差 C1 (mm):");
                                    ui.add(egui::DragValue::new(&mut input.shell_mill_tol_mm).range(0.0..=3.0).speed(0.1));
                                    ui.end_row();
                                });
                            });
                        }
                        3 => {
                            gh_group_box(ui, "卸料料斗分层计算数据", |ui| {
                                Grid::new("silo_tab3").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
                                    ui.label(RichText::new("料斗垂直高度 (mm):").color(hi_col));
                                    ui.add(egui::DragValue::new(&mut input.base.hopper_height_mm).range(300.0..=15000.0).speed(50.0));
                                    ui.end_row();
                                    ui.label(RichText::new("卸料口内径 (mm):").color(hi_col));
                                    ui.add(egui::DragValue::new(&mut input.base.outlet_diameter_mm).range(100.0..=5000.0).speed(20.0));
                                    ui.end_row();
                                    ui.label(RichText::new("料斗名义壁厚 (mm):").color(hi_col));
                                    ui.add(egui::DragValue::new(&mut input.hopper_thickness_mm).range(4.0..=80.0).speed(0.5));
                                    ui.end_row();
                                    ui.label("质量计算分层数:");
                                    ui.add(egui::DragValue::new(&mut input.hopper_layers).range(2..=12));
                                    ui.end_row();
                                });
                            });
                        }
                        _ => {
                            gh_group_box(ui, "裙座与地脚螺栓校核参数", |ui| {
                                Grid::new("silo_tab4").num_columns(4).spacing([10.0, 6.0]).show(ui, |ui| {
                                    ui.label(RichText::new("裙座高度 (mm):").color(hi_col));
                                    ui.add(egui::DragValue::new(&mut input.skirt_height_mm).range(500.0..=20000.0).speed(50.0));
                                    ui.label(RichText::new("裙座筒体厚 (mm):").color(hi_col));
                                    ui.add(egui::DragValue::new(&mut input.skirt_thickness_mm).range(6.0..=80.0).speed(0.5));
                                    ui.end_row();
                                    ui.label("地脚螺栓型号 M:");
                                    ui.add(egui::DragValue::new(&mut input.skirt_bolt_size_m).range(16.0..=72.0).speed(2.0));
                                    ui.label("螺纹小径 (mm):");
                                    ui.add(egui::DragValue::new(&mut input.skirt_bolt_root_dia_mm).range(12.0..=64.0).speed(0.5));
                                    ui.end_row();
                                    ui.label("地脚螺栓腐蚀裕量 (mm):");
                                    ui.add(egui::DragValue::new(&mut input.skirt_bolt_corr_mm).range(0.0..=6.0).speed(0.5));
                                    ui.label("地脚螺栓许用应力 (MPa):");
                                    ui.add(egui::DragValue::new(&mut input.skirt_bolt_allow_mpa).range(80.0..=350.0).speed(5.0));
                                    ui.end_row();
                                });
                            });
                        }
                    });

                    ui.add_space(4.0);
                    let ok_all = res.shell_ok && res.hopper_ok && res.anchor_bolt_ok;
                    gh_bottom_summary_bar(
                        ui,
                        "立式料仓校核摘要",
                        &[
                            ("总容积", format!("{:.1} m³", res.base.total_volume_m3), false),
                            ("等效质量 m_eq", format!("{:.1} t", res.equivalent_mass_kg / 1000.0), false),
                            ("阻尼 η2", format!("{:.3}", res.damping_factor_eta2), false),
                            ("水平地震力", format!("{:.1} kN", res.horizontal_seismic_kn), false),
                            (
                                "校核状态",
                                if ok_all { "✓ 仓壁/料斗/螺栓均合格" } else { "⚠ 存在超限项" }.to_string(),
                                !ok_all,
                            ),
                        ],
                    );
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui.button("📐 打开公式计算书 (CalculateView)").clicked() {
                            open_formula_report = Some(res.formula_report.clone());
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("关闭").clicked() {
                                close_clicked = true;
                            }
                            if ui.button("确定并写入状态栏").clicked() {
                                app.engine.status_message = format!(
                                    "料仓详细校核：V={:.1}m³ | m_eq={:.1}t | F_Ek={:.1}kN | σ_b={:.1}MPa | {}",
                                    res.base.total_volume_m3,
                                    res.equivalent_mass_kg / 1000.0,
                                    res.horizontal_seismic_kn,
                                    res.anchor_bolt_stress_mpa,
                                    if ok_all { "仓壁/料斗/螺栓均合格" } else { "存在超限项" }
                                );
                                close_clicked = true;
                            }
                        });
                    });
                });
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
            egui::Window::new(format!("CalculateView — {}", report.title))
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(true)
                .default_size(gh_window_clamp_size(ctx, 820.0, 580.0))
                .show(ctx, |ui| {
                    // 顶部工具条（对标高惠 CalculateView：方程公式模式 / 保留小数 / 导出 HTML）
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
                            .button("📄 导出 HTML / 打印 PDF")
                            .on_hover_text("导出带 A4 分页样式的 HTML 计算书，浏览器打开按 Ctrl+P / Cmd+P 即可另存为 PDF")
                            .clicked()
                        {
                            let html = report.to_html(*decimals);
                            let out_dir = std::path::Path::new("output");
                            let _ = std::fs::create_dir_all(out_dir);
                            let out_path = out_dir.join(format!("{stem}.html"));
                            match std::fs::write(&out_path, html) {
                                Ok(()) => {
                                    *export_hint = format!("已导出 HTML(可打印PDF): {}", out_path.display());
                                }
                                Err(e) => {
                                    *export_hint = format!("导出失败: {e}");
                                }
                            }
                        }
                        if ui
                            .button("📘 导出 Word (.doc)")
                            .on_hover_text("导出 Word / WPS 兼容的 .doc 工程计算书（A4 页面与公式排版）")
                            .clicked()
                        {
                            let doc_html = report.to_word_doc(*decimals);
                            let out_dir = std::path::Path::new("output");
                            let _ = std::fs::create_dir_all(out_dir);
                            let out_path = out_dir.join(format!("{stem}.doc"));
                            match std::fs::write(&out_path, doc_html) {
                                Ok(()) => {
                                    *export_hint = format!("已导出 Word: {}", out_path.display());
                                }
                                Err(e) => {
                                    *export_hint = format!("导出失败: {e}");
                                }
                            }
                        }
                        if !export_hint.is_empty() {
                            ui.label(RichText::new(export_hint.as_str()).size(10.5).color(theme::WORKSHOP_GREEN));
                        }
                    });
                    ui.separator();

                    Frame::new()
                        .fill(Color32::WHITE)
                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                        .inner_margin(Margin::same(12))
                        .show(ui, |ui| {
                            egui::ScrollArea::vertical().max_height(460.0).show(ui, |ui| {
                                ui.label(RichText::new(&report.title).size(15.0).strong().color(Color32::from_rgb(24, 52, 118)));
                                ui.label(RichText::new(format!("依据标准：{}  |  {}", report.standard_ref, report.summary_line)).size(11.0).color(theme::TEXT_MUTED));
                                ui.add_space(8.0);
                                let prec = (*decimals).min(6);
                                for sec in &report.sections {
                                    ui.add_space(6.0);
                                    ui.label(RichText::new(&sec.heading).size(13.0).strong().color(Color32::from_rgb(26, 72, 148)));
                                    ui.add_space(2.0);
                                    for st in &sec.steps {
                                        let res_str = format!("{:.prec$}", st.result_value, prec = prec);
                                        if *math_mode {
                                            ui.label(RichText::new(format!("{}：", st.title)).size(11.5).color(Color32::from_rgb(55, 65, 81)));
                                            ui.horizontal_wrapped(|ui| {
                                                ui.label(RichText::new(&st.symbol_lhs).italics().color(Color32::from_rgb(29, 78, 216)));
                                                ui.label("=");
                                                ui.label(RichText::new(&st.symbol_rhs).italics().color(Color32::from_rgb(29, 78, 216)));
                                                ui.label("=");
                                                ui.label(RichText::new(&st.substituted_rhs).color(Color32::from_rgb(31, 41, 55)));
                                                ui.label("=");
                                                ui.label(RichText::new(&res_str).strong().color(Color32::BLACK));
                                                if !st.unit.is_empty() {
                                                    ui.label(RichText::new(&st.unit).color(Color32::from_rgb(21, 128, 61)));
                                                }
                                                if let Some(ok) = st.status_ok {
                                                    ui.label(
                                                        RichText::new(if ok { "✓ 合格" } else { "✗ 超限" })
                                                            .strong()
                                                            .color(if ok { Color32::from_rgb(21, 128, 61) } else { Color32::from_rgb(210, 38, 38) }),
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
                                                st.title, st.symbol_lhs, st.substituted_rhs, res_str, st.unit, badge
                                            ));
                                        }
                                    }
                                }
                            });
                        });
                });
        }
        ActiveDialog::BatchMaterialEdit {
            scope,
            target_material,
            last_result,
        } => {
            egui::Window::new("批量修改材料 — 按构件类别一键换材（自动联动密度与重算）")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 520.0, 290.0))
                .show(ctx, |ui| {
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

                    // 统计本次匹配受影响的构件数量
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
                    ui.add_space(5.0);
                    ui.label(
                        RichText::new(format!(
                            "当前范围匹配 {} 个构件（主构件 {} 个，附属件 {} 个），点击确定将批量换材并入栈 Undo",
                            total_hits,
                            preview_main.len(),
                            preview_att.len()
                        ))
                        .size(11.0)
                        .color(theme::ACCENT_DARK),
                    );
                    if !last_result.is_empty() {
                        ui.label(RichText::new(last_result.as_str()).size(10.8).color(theme::WORKSHOP_GREEN));
                    }

                    let can_ok = total_hits > 0 && !target_material.trim().is_empty();
                    let act = dialog_footer_checked_ui(ui, false, false, "一键批量换材", can_ok);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if act == DialogAction::ConfirmClose {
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
                });
        }
        ActiveDialog::BatchLiquidInsulation {
            liquid_ratio,
            insulation_thk_mm,
            insulation_density_kg_m3,
        } => {
            egui::Window::new("批量液体与保温估算 — 3D 液位联动 + GB/T 8175 保温涂装")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 560.0, 395.0))
                .show(ctx, |ui| {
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

                    let act = dialog_footer_ui(ui, false, false, "关闭");
                    if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                        close_clicked = true;
                    }
                });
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
            egui::Window::new("自定义工程计算器 — 自定义公式求值与 Word/PDF 计算书生成")
                .open(&mut keep_open)
                .collapsible(false)
                .constrain(true)
                .resizable(false)
                .fixed_size(gh_window_clamp_size(ctx, 590.0, 430.0))
                .show(ctx, |ui| {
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
                    gh_group_box(ui, "公式与变量表（支持 + - * / ^ 及括号）", |ui| {
                        Grid::new("custom_calc_hdr").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
                            ui.label("计算项名称:");
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(title).desired_width(240.0));
                                ui.label("单位:");
                                ui.add(egui::TextEdit::singleline(unit).desired_width(64.0));
                            });
                            ui.end_row();
                            ui.label("计算表达式:");
                            ui.add(egui::TextEdit::singleline(formula_expr).desired_width(370.0));
                            ui.end_row();
                        });
                        ui.add_space(4.0);
                        let mut remove_idx: Option<usize> = None;
                        egui::ScrollArea::vertical().max_height(135.0).show(ui, |ui| {
                            Grid::new("custom_calc_vars").num_columns(3).spacing([8.0, 4.0]).show(ui, |ui| {
                                for (idx, (k, v)) in vars.iter_mut().enumerate() {
                                    ui.add(egui::TextEdit::singleline(k).desired_width(90.0));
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
                    });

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

                    let act = dialog_footer_ui(ui, false, false, "关闭");
                    if matches!(act, DialogAction::Cancel | DialogAction::ConfirmClose) {
                        close_clicked = true;
                    }
                });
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

/// 按完整标识符词边界替换公式中的变量值（防止 `P` 误替换 `PI` 或 `PT`）
fn substitute_identifier_tokens(expr: &str, vars: &[(String, f64)]) -> String {
    let bytes = expr.as_bytes();
    let mut out = String::with_capacity(expr.len() + 32);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &expr[start..i];
            if let Some((_, val)) = vars.iter().find(|(k, _)| k.trim() == ident) {
                out.push_str(&format!("{val:.3}"));
            } else {
                out.push_str(ident);
            }
        } else {
            let ch = expr[i..].chars().next().unwrap_or(' ');
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

/// 零依赖递归下降四则与幂次表达式求值器（供自定义工程计算器使用，支持变量名与括号）
fn eval_custom_expr(expr: &str, vars: &[(String, f64)]) -> Result<f64, String> {
    let bytes = expr.as_bytes();
    let mut pos = 0_usize;
    let val = parse_add_sub(bytes, &mut pos, vars)?;
    skip_ws(bytes, &mut pos);
    if pos < bytes.len() {
        return Err(format!("第 {} 字符附近存在多余符号", pos + 1));
    }
    if !val.is_finite() {
        return Err("计算结果溢出或除以 0".to_string());
    }
    Ok(val)
}

fn skip_ws(b: &[u8], pos: &mut usize) {
    while *pos < b.len() && b[*pos].is_ascii_whitespace() {
        *pos += 1;
    }
}

fn parse_add_sub(b: &[u8], pos: &mut usize, vars: &[(String, f64)]) -> Result<f64, String> {
    let mut lhs = parse_mul_div(b, pos, vars)?;
    loop {
        skip_ws(b, pos);
        if *pos >= b.len() {
            break;
        }
        match b[*pos] {
            b'+' => {
                *pos += 1;
                lhs += parse_mul_div(b, pos, vars)?;
            }
            b'-' => {
                *pos += 1;
                lhs -= parse_mul_div(b, pos, vars)?;
            }
            _ => break,
        }
    }
    Ok(lhs)
}

fn parse_mul_div(b: &[u8], pos: &mut usize, vars: &[(String, f64)]) -> Result<f64, String> {
    let mut lhs = parse_power(b, pos, vars)?;
    loop {
        skip_ws(b, pos);
        if *pos >= b.len() {
            break;
        }
        match b[*pos] {
            b'*' => {
                *pos += 1;
                lhs *= parse_power(b, pos, vars)?;
            }
            b'/' => {
                *pos += 1;
                let rhs = parse_power(b, pos, vars)?;
                if rhs.abs() < 1e-12 {
                    return Err("除数不能为 0".to_string());
                }
                lhs /= rhs;
            }
            _ => break,
        }
    }
    Ok(lhs)
}

fn parse_power(b: &[u8], pos: &mut usize, vars: &[(String, f64)]) -> Result<f64, String> {
    let base = parse_unary(b, pos, vars)?;
    skip_ws(b, pos);
    if *pos < b.len() && b[*pos] == b'^' {
        *pos += 1;
        let exp = parse_power(b, pos, vars)?;
        Ok(base.powf(exp))
    } else {
        Ok(base)
    }
}

fn parse_unary(b: &[u8], pos: &mut usize, vars: &[(String, f64)]) -> Result<f64, String> {
    skip_ws(b, pos);
    if *pos < b.len() && b[*pos] == b'-' {
        *pos += 1;
        return Ok(-parse_unary(b, pos, vars)?);
    }
    if *pos < b.len() && b[*pos] == b'+' {
        *pos += 1;
        return parse_unary(b, pos, vars);
    }
    parse_primary(b, pos, vars)
}

fn parse_primary(b: &[u8], pos: &mut usize, vars: &[(String, f64)]) -> Result<f64, String> {
    skip_ws(b, pos);
    if *pos >= b.len() {
        return Err("表达式未完整结束".to_string());
    }
    if b[*pos] == b'(' {
        *pos += 1;
        let v = parse_add_sub(b, pos, vars)?;
        skip_ws(b, pos);
        if *pos >= b.len() || b[*pos] != b')' {
            return Err("缺少右括号 ')'".to_string());
        }
        *pos += 1;
        return Ok(v);
    }
    if b[*pos].is_ascii_digit() || b[*pos] == b'.' {
        let start = *pos;
        while *pos < b.len() && (b[*pos].is_ascii_digit() || b[*pos] == b'.') {
            *pos += 1;
        }
        let s = std::str::from_utf8(&b[start..*pos]).map_err(|_| "数字编码无效".to_string())?;
        return s.parse::<f64>().map_err(|_| format!("非法数字 '{s}'"));
    }
    if b[*pos].is_ascii_alphabetic() || b[*pos] == b'_' {
        let start = *pos;
        while *pos < b.len() && (b[*pos].is_ascii_alphanumeric() || b[*pos] == b'_') {
            *pos += 1;
        }
        let name = std::str::from_utf8(&b[start..*pos]).map_err(|_| "变量名编码无效".to_string())?;
        if name.eq_ignore_ascii_case("pi") {
            return Ok(std::f64::consts::PI);
        }
        if let Some((_, val)) = vars.iter().find(|(k, _)| k.trim() == name) {
            return Ok(*val);
        }
        return Err(format!("未定义变量 '{name}'"));
    }
    Err(format!("无法识别的字符 '{}'", b[*pos] as char))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn substitute_identifier_tokens_preserves_similar_prefixes() {
        let vars = vec![("P".to_string(), 1.6), ("PT".to_string(), 2.0)];
        let res = substitute_identifier_tokens("P * PI + PT", &vars);
        assert_eq!(res, "1.600 * PI + 2.000");
    }

    #[test]
    fn eval_custom_expr_evaluates_pressure_vessel_formula_and_catches_div_zero() -> Result<(), String> {
        let vars = vec![
            ("P".to_string(), 1.6),
            ("D".to_string(), 1200.0),
            ("S".to_string(), 170.0),
            ("phi".to_string(), 1.0),
            ("C".to_string(), 2.8),
        ];
        let val = eval_custom_expr("P * D / (2 * S * phi - P) + C", &vars)?;
        assert!((val - 8.4737).abs() < 0.01, "计算厚度偏差过大: {val}");
        assert!(eval_custom_expr("10 / (2 - 2)", &[]).is_err());
        Ok(())
    }
}
