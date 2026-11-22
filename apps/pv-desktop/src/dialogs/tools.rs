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
                .resizable(false)
                .fixed_size([450.0, 290.0])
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
                .resizable(false)
                .fixed_size([480.0, 340.0])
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
                .resizable(true)
                .default_size([760.0, 475.0])
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("表格行编辑（支持直接修改材料，点击确定一次性挂载至当前主构件）：")
                            .size(11.5)
                            .strong(),
                    );
                    let mut remove_idx = None;
                    egui::ScrollArea::vertical().max_height(190.0).show(ui, |ui| {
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
                            ui.label("删");
                            ui.end_row();
                            for (i, r) in rows.iter_mut().enumerate() {
                                ui.add(egui::TextEdit::singleline(&mut r.name).desired_width(68.0));
                                ui.add(egui::DragValue::new(&mut r.dn_mm).range(15.0..=1600.0).speed(5.0));
                                ui.add(egui::DragValue::new(&mut r.projection_mm).range(200.0..=5000.0).speed(10.0));
                                ui.add(egui::DragValue::new(&mut r.wall_thickness_mm).range(3.0..=50.0).speed(0.5));
                                ui.add(egui::DragValue::new(&mut r.axial_offset_mm).range(0.0..=25000.0).speed(20.0));
                                ui.add(egui::DragValue::new(&mut r.angle_deg).range(0.0..=360.0).speed(5.0));
                                ui.checkbox(&mut r.has_repad, "");
                                ui.add(egui::DragValue::new(&mut r.pn_mpa).range(0.0..=25.0).speed(0.2));
                                ui.add(egui::TextEdit::singleline(&mut r.material).desired_width(64.0));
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
                            });
                        }
                        if ui.small_button("清空表格").clicked() {
                            rows.clear();
                        }
                        if ui.small_button("导出管口表模板 CSV").clicked() {
                            let tpl = format!(
                                "位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料\nN1,150,{default_proj:.0},8,500,0,1,1.6,{}\nN2,150,{default_proj:.0},8,1400,180,1,1.6,{}\nM1,450,{default_proj:.0},12,950,90,1,1.6,{}\n",
                                preset.nozzle_pipe, preset.nozzle_pipe, preset.shell_plate
                            );
                            let p = std::path::Path::new(csv_file_path.as_str());
                            if let Some(par) = p.parent() && !par.as_os_str().is_empty() {
                                let _ = std::fs::create_dir_all(par);
                            }
                            match std::fs::write(p, tpl.as_bytes()) {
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
                        RichText::new("直接从 Excel/CSV 粘贴导入（自动跳过表头，列：位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料）：")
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
                                }
                                close_clicked = true;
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
                .resizable(true)
                .default_size([880.0, 520.0])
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
                        egui::ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
                            Grid::new("nozzle_schedule_editor_grid")
                                .num_columns(10)
                                .spacing([8.0, 4.0])
                                .striped(true)
                                .show(ui, |ui| {
                                    ui.label(RichText::new("位号").strong());
                                    ui.label(RichText::new("DN").strong());
                                    ui.label(RichText::new("PN").strong());
                                    ui.label(RichText::new("外伸H").strong());
                                    ui.label(RichText::new("壁厚").strong());
                                    ui.label(RichText::new("轴向距").strong());
                                    ui.label(RichText::new("方位角").strong());
                                    ui.label(RichText::new("补强").strong());
                                    ui.label(RichText::new("人孔").strong());
                                    ui.label(RichText::new("材料").strong());
                                    ui.end_row();

                                    for (i, r) in rows.iter_mut().enumerate() {
                                        let tag = r.tag.clone().unwrap_or_default();
                                        ui.label(RichText::new(&tag).strong());
                                        drag_opt(ui, &mut r.dn_mm, 10.0, 0.0..=6000.0);
                                        drag_opt(ui, &mut r.pn_mpa, 0.1, 0.0..=42.0);
                                        drag_opt(ui, &mut r.projection_mm, 10.0, 0.0..=12000.0);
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
                                            egui::TextEdit::singleline(mat).desired_width(72.0),
                                        );
                                        ui.end_row();
                                        let _ = i;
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
                                    submit_cmd = Some(EngineCommand::ApplyNozzleSchedule {
                                        rows: rows.clone(),
                                    });
                                    // 回写后从模型重新提取，让用户立刻看到驱动结果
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
        ActiveDialog::ViewportConfig(cfg) => {
            // 1:1 复刻高惠官方手册第 7 页 `Dlg_Config`
            egui::Window::new("Dlg_Config — 视口背景设置")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([320.0, 175.0])
                .show(ctx, |ui| {
                    ui.label(RichText::new("视口背景模式").strong());
                    ui.horizontal(|ui| {
                        ui.radio_value(&mut cfg.gradient, false, "纯色");
                        ui.radio_value(&mut cfg.gradient, true, "渐变（经典青蓝）");
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label("顶部颜色:");
                        ui.color_edit_button_srgb(&mut cfg.top_rgb);
                        ui.label("底部颜色:");
                        ui.color_edit_button_srgb(&mut cfg.bottom_rgb);
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("恢复原版 #FFFFFF → #38C8CD").clicked() {
                            *cfg = BackgroundConfig::default();
                        }
                        if ui.button("应用").clicked() {
                            apply_bg = Some(*cfg);
                            close_clicked = true;
                        }
                    });
                    apply_bg = Some(*cfg);
                });
        }
        ActiveDialog::TriClip => {
            egui::Window::new("剖视图 — X/Y/Z 独立三向正反向剖切")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([430.0, 260.0])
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
                                    ui.label(
                                        RichText::new(format!("{world_mm:.0} mm"))
                                            .size(11.0)
                                            .color(if plane.enabled {
                                                theme::ACCENT_DARK
                                            } else {
                                                theme::TEXT_MUTED
                                            }),
                                    );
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
                .fixed_size([460.0, 260.0])
                .show(ctx, |ui| {
                    if let Some(tab) = app.engine.current() {
                        if tab.scene.clash_alerts.is_empty() {
                            ui.label(
                                RichText::new("✅ 全机未检测到硬碰撞或小于 50mm 的安全净距告警。")
                                    .color(theme::WORKSHOP_GREEN)
                                    .strong(),
                            );
                        } else {
                            ui.label(
                                RichText::new(format!(
                                    "共发现 {} 处干涉 / 净距提醒：",
                                    tab.scene.clash_alerts.len()
                                ))
                                .strong(),
                            );
                            ui.add_space(4.0);
                            for alert in &tab.scene.clash_alerts {
                                let col = if alert.is_hard_clash {
                                    Color32::from_rgb(208, 42, 42)
                                } else {
                                    Color32::from_rgb(198, 128, 18)
                                };
                                let prefix = if alert.is_hard_clash { "[红线干涉]" } else { "[净距预警]" };
                                ui.label(RichText::new(format!("{prefix} {}", alert.message)).color(col));
                            }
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
