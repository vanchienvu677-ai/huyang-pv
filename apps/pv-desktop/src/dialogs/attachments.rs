//! 附属件三段式参数对话框（接管、人孔、鞍座、支腿、耳座、吊耳、视镜、塔内件、梯子平台等）

use super::*;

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
        ActiveDialog::SupportLeg {
            edit_id,
            name,
            material,
            leg_type,
            count,
            leg_height_mm,
            section_size_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("立式腿式支座 — NB/T 47065.2-2018 《容器支座 第2部分：腿式支座》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([655.0, 388.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let grp = match leg_type {
                        LegType::TypeA => "A",
                        LegType::TypeC => "C",
                    };
                    if let Some(std_leg) = StandardsCatalog::find_leg_support(grp, *section_size_mm) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{} {} ({}, Q≤{:.0}kN, 螺栓{})", std_leg.full_standard(), std_leg.model_code, std_leg.section_spec, std_leg.max_load_kn, std_leg.anchor_bolt)).size(10.8).color(theme::ACCENT_DARK));
                            if ui.small_button("按国标填充").clicked() {
                                *section_size_mm = std_leg.section_size_mm;
                                *leg_height_mm = std_leg.default_height_mm;
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        Grid::new("leg_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("支腿型式:");
                            ui.horizontal(|ui| {
                                for lt in LegType::ALL {
                                    ui.radio_value(leg_type, lt, lt.label());
                                }
                            });
                            ui.end_row();
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "leg_mat", material, shell_mat.as_deref(), 125.0);
                            ui.end_row();
                            ui.label("数量 / 起始角(°):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(count).range(2..=8));
                                ui.label("方位:");
                                ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                            ui.label("支腿高度 H(mm):");
                            ui.add(egui::DragValue::new(leg_height_mm).range(300.0..=4500.0).speed(20.0));
                            ui.end_row();
                            ui.label("型材规格(mm):");
                            ui.add(egui::DragValue::new(section_size_mm).range(60.0..=360.0).speed(5.0));
                            ui.end_row();
                            ui.label("轴向安装高(mm):");
                            ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=10000.0).speed(20.0));
                            ui.end_row();
                            ui.label("补强垫板:");
                            ui.checkbox(has_repad, "附加支腿壳体补强垫板");
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(225.0, 185.0), egui::Sense::hover());
                        diagrams::draw_support_leg_diagram(
                            ui.painter(),
                            rect,
                            leg_type.label(),
                            *count,
                            *leg_height_mm,
                            *section_size_mm,
                            *has_repad,
                        );
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::SupportLeg {
                            leg_type: *leg_type,
                            count: *count,
                            leg_height_mm: *leg_height_mm,
                            section_size_mm: *section_size_mm,
                            axial_offset_mm: *axial_offset_mm,
                            start_angle_deg: *start_angle_deg,
                            has_repad: *has_repad,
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
                                visual: PartVisual::rgb(138, 178, 62),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::LiftingLug {
            edit_id,
            name,
            material,
            lug_kind,
            count,
            rated_load_ton,
            axial_offset_mm,
            start_angle_deg,
            projection_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("吊耳 / 轴耳 / 顶板吊耳 — HG/T 21574-2018 《化工设备吊耳设计选用规范》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([655.0, 368.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let code = match lug_kind {
                        LiftingLugKind::PlateSide => "SP",
                        LiftingLugKind::TrunnionShaft => "AX",
                        LiftingLugKind::TopPlate => "TP",
                        LiftingLugKind::TailLug => "TL",
                    };
                    if let Some(std_lug) = StandardsCatalog::find_lifting_lug(code, *rated_load_ton) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{} {}-{:.0}t：外伸{:.0}mm / 单件{:.1}kg", std_lug.full_standard(), std_lug.lug_code, std_lug.rated_load_ton, std_lug.projection_mm, std_lug.unit_weight_kg)).size(10.8).color(theme::ACCENT_DARK));
                            if ui.small_button("按国标填充").clicked() {
                                *rated_load_ton = std_lug.rated_load_ton;
                                *projection_mm = std_lug.projection_mm;
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        Grid::new("lift_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("吊耳型式:");
                            ui.horizontal(|ui| {
                                for lk in LiftingLugKind::ALL {
                                    ui.radio_value(lug_kind, lk, lk.label());
                                }
                            });
                            ui.end_row();
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "lift_mat", material, shell_mat.as_deref(), 125.0);
                            ui.end_row();
                            ui.label("数量 / 起重量(t):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(count).range(1..=4));
                                ui.label("Q(t):");
                                ui.add(egui::DragValue::new(rated_load_ton).range(1.0..=200.0).speed(1.0));
                            });
                            ui.end_row();
                            ui.label("轴向位置(mm):");
                            ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                            ui.end_row();
                            ui.label("方位角 / 外伸长:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                                ui.label("外伸:");
                                ui.add(egui::DragValue::new(projection_mm).range(100.0..=600.0).speed(10.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 175.0), egui::Sense::hover());
                        diagrams::draw_lifting_lug_diagram(
                            ui.painter(),
                            rect,
                            code,
                            *count,
                            *rated_load_ton,
                            *projection_mm,
                            *start_angle_deg,
                        );
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::LiftingLug {
                            lug_kind: *lug_kind,
                            count: *count,
                            rated_load_ton: *rated_load_ton,
                            axial_offset_mm: *axial_offset_mm,
                            start_angle_deg: *start_angle_deg,
                            projection_mm: *projection_mm,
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
                                visual: PartVisual::rgb(232, 162, 42),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::SightGlass {
            edit_id,
            name,
            material,
            glass_kind,
            dn_mm,
            slot_length_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("压力容器视镜 — HG/T 21619~21620-1986 《压力容器视镜》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([660.0, 385.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let is_ob = *glass_kind == SightGlassKind::Oblong;
                    if let Some(std_sg) = StandardsCatalog::find_sight_glass(is_ob, dn_mm.round() as u32, (*pn_mpa * 10.0).round() as u32) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{} DN{} PN{} ({}×{}, {:.1}kg)", std_sg.full_standard(), std_sg.dn_mm, std_sg.pn_bar, std_sg.bolt_count, std_sg.bolt_spec, std_sg.unit_weight_kg)).size(10.8).color(theme::ACCENT_DARK));
                            if ui.small_button("按国标填充").clicked() {
                                *dn_mm = f64::from(std_sg.dn_mm);
                                *pn_mpa = f64::from(std_sg.pn_bar) / 10.0;
                                if std_sg.slot_length_mm > 0.0 {
                                    *slot_length_mm = std_sg.slot_length_mm;
                                }
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        Grid::new("sg_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("视镜型式:");
                            ui.horizontal(|ui| {
                                for gk in SightGlassKind::ALL {
                                    ui.radio_value(glass_kind, gk, gk.label());
                                }
                            });
                            ui.end_row();
                            ui.label("位号:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "sg_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("通径 DN / PN:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(dn_mm).range(50.0..=300.0).speed(5.0));
                                ui.label("PN:");
                                ui.add(egui::DragValue::new(pn_mpa).range(0.25..=4.0).speed(0.1));
                            });
                            ui.end_row();
                            if *glass_kind == SightGlassKind::Oblong {
                                ui.label("长圆视窗长(mm):");
                                ui.add(egui::DragValue::new(slot_length_mm).range(160.0..=800.0).speed(10.0));
                                ui.end_row();
                            }
                            ui.label("外伸高度 H(mm):");
                            ui.add(egui::DragValue::new(projection_mm).range(250.0..=4000.0).speed(10.0));
                            ui.end_row();
                            ui.label("轴向距 / 方位角:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(235.0, 180.0), egui::Sense::hover());
                        diagrams::draw_sight_glass_diagram(
                            ui.painter(),
                            rect,
                            is_ob,
                            *dn_mm,
                            *slot_length_mm,
                            *projection_mm,
                            *angle_deg,
                            *pn_mpa,
                        );
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::SightGlass {
                            glass_kind: *glass_kind,
                            dn_mm: *dn_mm,
                            slot_length_mm: *slot_length_mm,
                            projection_mm: *projection_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            pn_mpa: *pn_mpa,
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
                                visual: PartVisual::rgb(52, 186, 212),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *name = next_incremented_tag(name);
                            *axial_offset_mm += 500.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::TowerInternal {
            edit_id,
            name,
            material,
            internal_kind,
            axial_start_mm,
            layer_count,
            tray_spacing_mm,
            layer_thickness_mm,
            diameter_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("塔盘 / 填料层 / 丝网除沫器 — HG/T 21618-1998 《丝网除沫器》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([660.0, 385.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);
                    if *internal_kind == TowerInternalKind::MeshDemister
                        && let Some(dem) = StandardsCatalog::find_demister("SP")
                    {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{} {}型：标准厚{:.0}mm / 堆密度{:.0}kg/m³", dem.full_standard(), dem.mesh_type, dem.thickness_mm, dem.bulk_density_kg_m3)).size(10.8).color(theme::ACCENT_DARK));
                            if ui.small_button("按国标填充").clicked() {
                                *layer_thickness_mm = dem.thickness_mm;
                            }
                        });
                    }
                    let ti_code = match internal_kind {
                        TowerInternalKind::SieveTray => "TRAY",
                        TowerInternalKind::StructuredPacking => "PACK",
                        TowerInternalKind::MeshDemister => "DEMISTER",
                    };
                    ui.horizontal(|ui| {
                        Grid::new("ti_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("内件类型:");
                            ui.horizontal(|ui| {
                                for tk in TowerInternalKind::ALL {
                                    if ui.radio_value(internal_kind, tk, tk.label()).clicked() {
                                        match tk {
                                            TowerInternalKind::SieveTray => {
                                                *tray_spacing_mm = 450.0;
                                                *layer_thickness_mm = 20.0;
                                            }
                                            TowerInternalKind::StructuredPacking => {
                                                *tray_spacing_mm = 1200.0;
                                                *layer_thickness_mm = 900.0;
                                            }
                                            TowerInternalKind::MeshDemister => {
                                                *layer_count = 1;
                                                *layer_thickness_mm = 150.0;
                                            }
                                        }
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "ti_mat", material, shell_mat.as_deref(), 125.0);
                            ui.end_row();
                            ui.label("起始标高(mm):");
                            ui.add(egui::DragValue::new(axial_start_mm).range(0.0..=25000.0).speed(20.0));
                            ui.end_row();
                            ui.label("层数 / 间距(mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(layer_count).range(1..=60));
                                ui.label("间距:");
                                ui.add(egui::DragValue::new(tray_spacing_mm).range(120.0..=4000.0).speed(20.0));
                            });
                            ui.end_row();
                            ui.label("单层厚 / 外径(mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(layer_thickness_mm).range(10.0..=2500.0).speed(10.0));
                                ui.label("Φ:");
                                ui.add(egui::DragValue::new(diameter_mm).range(200.0..=10000.0).speed(10.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 180.0), egui::Sense::hover());
                        diagrams::draw_tower_internal_diagram(
                            ui.painter(),
                            rect,
                            ti_code,
                            *layer_count,
                            *tray_spacing_mm,
                            *layer_thickness_mm,
                            *diameter_mm,
                        );
                    });
                    ui.label(RichText::new("提示：按 X 切换壳体半透明模式可清晰透视内部塔盘/填料床层分布").size(11.0).color(theme::TEXT_MUTED));
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::TowerInternal {
                            internal_kind: *internal_kind,
                            axial_start_mm: *axial_start_mm,
                            layer_count: *layer_count,
                            tray_spacing_mm: *tray_spacing_mm,
                            layer_thickness_mm: *layer_thickness_mm,
                            diameter_mm: *diameter_mm,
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
                                visual: PartVisual::rgb(218, 178, 68),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::NameplateAndGround {
            edit_id,
            name,
            material,
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            has_ground_lug,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("铭牌座与静电接地极 — TSG 21-2016 《固定式压力容器安全技术监察规程》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([600.0, 325.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("np_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "np_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("轴向安装高(mm):");
                            ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                            ui.end_row();
                            ui.label("周向方位角(°):");
                            ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            ui.end_row();
                            ui.label("保温层厚度(mm):");
                            ui.add(egui::DragValue::new(insulation_thickness_mm).range(0.0..=220.0).speed(5.0));
                            ui.end_row();
                            ui.label("静电接地极:");
                            ui.checkbox(has_ground_lug, "成套配置 M10 铜/不锈钢接地端子");
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 168.0), egui::Sense::hover());
                        let lines = vec![
                            "标准铭牌幅面: 210×140 mm".to_string(),
                            format!("支架外伸: {:.0} mm (避让保温)", *insulation_thickness_mm + 45.0),
                            format!("安装方位: {angle_deg:.0}°"),
                            format!("静电接地: {}", if *has_ground_lug { "M10 成套接地极" } else { "未配置" }),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "TSG 21 铭牌座", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::NameplateAndGround {
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            insulation_thickness_mm: *insulation_thickness_mm,
                            has_ground_lug: *has_ground_lug,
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
                                visual: PartVisual::rgb(218, 178, 62),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::LevelGauge {
            edit_id,
            name,
            material,
            dn_mm,
            center_distance_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            is_magnetic,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("磁翻板 / 玻璃板液位计 — HG/T 21584-2016 《磁性液位计》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([625.0, 360.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("lg_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("液位计型式:");
                            ui.horizontal(|ui| {
                                ui.radio_value(is_magnetic, true, "磁翻板液位计");
                                ui.radio_value(is_magnetic, false, "玻璃板液位计");
                            });
                            ui.end_row();
                            ui.label("位号:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "lg_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("引出管 DN / PN:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(dn_mm).range(15.0..=80.0).speed(1.0));
                                ui.label("PN(MPa):");
                                ui.add(egui::DragValue::new(pn_mpa).range(0.6..=10.0).speed(0.1));
                            });
                            ui.end_row();
                            ui.label("上下中心距 L(mm):");
                            ui.add(egui::DragValue::new(center_distance_mm).range(300.0..=4000.0).speed(50.0));
                            ui.end_row();
                            ui.label("外伸距离 H(mm):");
                            ui.add(egui::DragValue::new(projection_mm).range(300.0..=4000.0).speed(10.0));
                            ui.end_row();
                            ui.label("下口标高 / 方位°:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 185.0), egui::Sense::hover());
                        let lines = vec![
                            format!("型式: {}", if *is_magnetic { "磁翻板液位计" } else { "玻璃板液位计" }),
                            format!("上下口 DN{dn_mm:.0} PN{pn_mpa:.1}"),
                            format!("中心距 C = {center_distance_mm:.0} mm"),
                            format!("外伸 H = {projection_mm:.0} mm @{angle_deg:.0}°"),
                            format!("上口轴向: {:.0} mm", *axial_offset_mm + *center_distance_mm),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "HG/T 21584 液位计", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::LevelGauge {
                            dn_mm: *dn_mm,
                            center_distance_mm: *center_distance_mm,
                            projection_mm: *projection_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            pn_mpa: *pn_mpa,
                            is_magnetic: *is_magnetic,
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
                                visual: PartVisual::rgb(216, 74, 68),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *name = next_incremented_tag(name);
                            *axial_offset_mm += *center_distance_mm;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::Handhole {
            edit_id,
            name,
            material,
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            is_quick_open,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("手孔 / 回转盖快开手孔 — HG/T 21528-2005 《回转盖板式平焊法兰手孔》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([620.0, 340.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("hh_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("结构型式:");
                            ui.horizontal(|ui| {
                                ui.radio_value(is_quick_open, true, "回转盖快开手孔");
                                ui.radio_value(is_quick_open, false, "标准法兰手孔");
                            });
                            ui.end_row();
                            ui.label("位号:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "hh_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("通径 DN / PN:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(dn_mm).range(100.0..=350.0).speed(10.0));
                                ui.label("PN(MPa):");
                                ui.add(egui::DragValue::new(pn_mpa).range(0.25..=6.4).speed(0.1));
                            });
                            ui.end_row();
                            ui.label("外伸高度 H(mm):");
                            ui.add(egui::DragValue::new(projection_mm).range(250.0..=4000.0).speed(10.0));
                            ui.end_row();
                            ui.label("轴向距 / 方位°:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 175.0), egui::Sense::hover());
                        let lines = vec![
                            format!("结构: {}", if *is_quick_open { "回转盖快开" } else { "标准法兰手孔" }),
                            format!("规格: DN{dn_mm:.0} PN{pn_mpa:.1}"),
                            format!("外伸 H = {projection_mm:.0} mm"),
                            format!("方位: {angle_deg:.0}°"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "HG/T 21528 手孔", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::Handhole {
                            dn_mm: *dn_mm,
                            projection_mm: *projection_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            pn_mpa: *pn_mpa,
                            is_quick_open: *is_quick_open,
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
                                visual: PartVisual::rgb(78, 176, 132),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *name = next_incremented_tag(name);
                            *axial_offset_mm += 500.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::InsulationSupportRing {
            edit_id,
            name,
            material,
            axial_start_mm,
            ring_count,
            ring_spacing_mm,
            ring_width_mm,
            ring_thickness_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("保温支承圈 — HG/T 20583-2020 《钢制化工容器结构设计规范》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([605.0, 325.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);
                    let parent_di = pctx.as_ref().map(|p| p.parent_di_mm).unwrap_or(1400.0);
                    let total_mass = f64::from(*ring_count)
                        * std::f64::consts::PI
                        * ((parent_di + *ring_width_mm) / 1000.0)
                        * (*ring_width_mm / 1000.0)
                        * (*ring_thickness_mm / 1000.0)
                        * 7850.0;
                    ui.horizontal(|ui| {
                        Grid::new("isr_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "isr_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("首圈标高(mm):");
                            ui.add(egui::DragValue::new(axial_start_mm).range(0.0..=20000.0).speed(20.0));
                            ui.end_row();
                            ui.label("圈数 / 圈间距(mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(ring_count).range(1..=32));
                                ui.label("间距:");
                                ui.add(egui::DragValue::new(ring_spacing_mm).range(400.0..=4500.0).speed(50.0));
                            });
                            ui.end_row();
                            ui.label("外伸宽 / 圈厚(mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(ring_width_mm).range(30.0..=200.0).speed(5.0));
                                ui.label("厚:");
                                ui.add(egui::DragValue::new(ring_thickness_mm).range(4.0..=20.0).speed(1.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 160.0), egui::Sense::hover());
                        let lines = vec![
                            format!("共 {ring_count} 圈  间距 {ring_spacing_mm:.0} mm"),
                            format!("截面: {ring_width_mm:.0}×{ring_thickness_mm:.0} mm"),
                            format!("总估算重: {total_mass:.1} kg"),
                            "间断 E 类角焊缝".to_string(),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "HG/T 20583 保温圈", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::InsulationSupportRing {
                            axial_start_mm: *axial_start_mm,
                            ring_count: *ring_count,
                            ring_spacing_mm: *ring_spacing_mm,
                            ring_width_mm: *ring_width_mm,
                            ring_thickness_mm: *ring_thickness_mm,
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
                                visual: PartVisual::rgb(226, 152, 64),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::InternalBaffleOrPipe {
            edit_id,
            name,
            material,
            baffle_kind,
            axial_offset_mm,
            angle_deg,
            size_mm,
            thickness_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("入口防冲板 / 破涡器 / 液体分布管 — HG/T 20583-2020")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([625.0, 340.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("baffle_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("内件型式:");
                            ui.horizontal(|ui| {
                                for bk in InternalBaffleKind::ALL {
                                    if ui.radio_value(baffle_kind, bk, bk.label()).clicked() && edit_id.is_none() {
                                        *name = bk.label().to_string();
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "baf_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("轴向位置 / 方位°:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                            ui.label("特征尺寸 / 厚度(mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(size_mm).range(80.0..=2500.0).speed(10.0));
                                ui.label("厚:");
                                ui.add(egui::DragValue::new(thickness_mm).range(4.0..=24.0).speed(1.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 165.0), egui::Sense::hover());
                        let lines = vec![
                            format!("型式: {}", baffle_kind.label()),
                            format!("特征尺寸: {size_mm:.0}×{thickness_mm:.0} mm"),
                            format!("安装方位: {angle_deg:.0}°"),
                            "按 X 透视壳内对位".to_string(),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "壳内防冲/导流件", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::InternalBaffleOrPipe {
                            baffle_kind: *baffle_kind,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            size_mm: *size_mm,
                            thickness_mm: *thickness_mm,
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
                                visual: PartVisual::rgb(132, 168, 224),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *axial_offset_mm += 500.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::BracketSupport {
            edit_id,
            name,
            material,
            count,
            support_height_mm,
            base_width_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("支承式支座 — NB/T 47065.4-2018 《容器支座 第4部分：支承式支座》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([610.0, 345.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("brk_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "brk_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("数量 / 起始角(°):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(count).range(2..=8));
                                ui.label("方位:");
                                ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                            ui.label("支座高度 H(mm):");
                            ui.add(egui::DragValue::new(support_height_mm).range(200.0..=1800.0).speed(20.0));
                            ui.end_row();
                            ui.label("底板宽度 B(mm):");
                            ui.add(egui::DragValue::new(base_width_mm).range(140.0..=480.0).speed(10.0));
                            ui.end_row();
                            ui.label("轴向安装基准(mm):");
                            ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=10000.0).speed(20.0));
                            ui.end_row();
                            ui.label("弧形补强垫板:");
                            ui.checkbox(has_repad, "附加下封头/壳体弧形补强垫板");
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 178.0), egui::Sense::hover());
                        let lines = vec![
                            format!("数量: ×{count} 均布 @{start_angle_deg:.0}°"),
                            format!("支座高 H = {support_height_mm:.0} mm"),
                            format!("底板宽 B = {base_width_mm:.0} mm"),
                            format!("补强垫板: {}", if *has_repad { "带弧形垫板" } else { "无" }),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "NB/T 47065.4 支座", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::BracketSupport {
                            count: *count,
                            support_height_mm: *support_height_mm,
                            base_width_mm: *base_width_mm,
                            axial_offset_mm: *axial_offset_mm,
                            start_angle_deg: *start_angle_deg,
                            has_repad: *has_repad,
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
                                visual: PartVisual::rgb(156, 184, 72),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::SafetyReliefDevice {
            edit_id,
            name,
            material,
            device_kind,
            dn_mm,
            set_pressure_mpa,
            projection_mm,
            axial_offset_mm,
            angle_deg,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("安全阀 / 爆破片 — GB/T 12243-2021 / GB/T 567-2012")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([630.0, 345.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("psv_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("装置型式:");
                            ui.horizontal(|ui| {
                                for dk in SafetyReliefKind::ALL {
                                    ui.radio_value(device_kind, dk, dk.label());
                                }
                            });
                            ui.end_row();
                            ui.label("位号:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "psv_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("通径 DN / 整定压力:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(dn_mm).range(20.0..=250.0).speed(5.0));
                                ui.label("Pset(MPa):");
                                ui.add(egui::DragValue::new(set_pressure_mpa).range(0.05..=35.0).speed(0.05));
                            });
                            ui.end_row();
                            ui.label("外伸高度 H(mm):");
                            ui.add(egui::DragValue::new(projection_mm).range(250.0..=4500.0).speed(10.0));
                            ui.end_row();
                            ui.label("轴向距 / 方位°:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 175.0), egui::Sense::hover());
                        let lines = vec![
                            format!("型式: {}", device_kind.label()),
                            format!("进口 DN{dn_mm:.0}  Pset={set_pressure_mpa:.2} MPa"),
                            format!("外伸 H = {projection_mm:.0} mm"),
                            format!("方位: {angle_deg:.0}°"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "超压安全泄放装置", &lines);
                    });
                    if design_p > 0.0 && *set_pressure_mpa > design_p * 1.05 {
                        ui.label(
                            RichText::new(format!("⚠ 整定压力 {set_pressure_mpa:.2} MPa 高于设计压力 {design_p:.2} MPa（TSG 21 要求 Pset ≤ Pdesign）"))
                                .size(10.8)
                                .color(Color32::from_rgb(206, 42, 42)),
                        );
                    }
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::SafetyReliefDevice {
                            device_kind: *device_kind,
                            dn_mm: *dn_mm,
                            set_pressure_mpa: *set_pressure_mpa,
                            projection_mm: *projection_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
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
                                visual: PartVisual::rgb(228, 66, 62),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *name = next_incremented_tag(name);
                            *angle_deg = (*angle_deg + 90.0) % 360.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::ExternalJacketOrCoil {
            edit_id,
            name,
            material,
            jacket_kind,
            axial_start_mm,
            jacket_length_mm,
            gap_or_pipe_dn_mm,
            wall_thickness_mm,
            coil_pitch_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("整体夹套 / 外半管盘管 — NB/T 47003.1 / HG/T 20583")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([630.0, 355.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);
                    let turns = if *jacket_kind == JacketKind::HalfPipeCoil {
                        (*jacket_length_mm / (*coil_pitch_mm).max(40.0)).round() as u32
                    } else {
                        0
                    };
                    ui.horizontal(|ui| {
                        Grid::new("jk_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("夹套型式:");
                            ui.horizontal(|ui| {
                                for jk in JacketKind::ALL {
                                    if ui.radio_value(jacket_kind, jk, jk.label()).clicked() && edit_id.is_none() {
                                        *name = jk.label().to_string();
                                    }
                                }
                            });
                            ui.end_row();
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "jk_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("起始标高 / 覆盖长:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_start_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("L:");
                                ui.add(egui::DragValue::new(jacket_length_mm).range(200.0..=20000.0).speed(50.0));
                            });
                            ui.end_row();
                            ui.label("间隙或半管DN / 壁厚:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(gap_or_pipe_dn_mm).range(25.0..=180.0).speed(5.0));
                                ui.label("δ:");
                                ui.add(egui::DragValue::new(wall_thickness_mm).range(4.0..=30.0).speed(0.5));
                            });
                            ui.end_row();
                            if *jacket_kind == JacketKind::HalfPipeCoil {
                                ui.label("半管螺距(mm):");
                                ui.add(egui::DragValue::new(coil_pitch_mm).range(80.0..=500.0).speed(10.0));
                                ui.end_row();
                            }
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 175.0), egui::Sense::hover());
                        let mut lines = vec![
                            format!("型式: {}", jacket_kind.label()),
                            format!("覆盖长 L = {jacket_length_mm:.0} mm"),
                            format!("规格: {gap_or_pipe_dn_mm:.0} × δ{wall_thickness_mm:.1}"),
                        ];
                        if turns > 0 {
                            lines.push(format!("螺旋圈数: 约 {turns} 圈 (P={coil_pitch_mm:.0})"));
                        }
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "夹套/盘管换热", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::ExternalJacketOrCoil {
                            jacket_kind: *jacket_kind,
                            axial_start_mm: *axial_start_mm,
                            jacket_length_mm: *jacket_length_mm,
                            gap_or_pipe_dn_mm: *gap_or_pipe_dn_mm,
                            wall_thickness_mm: *wall_thickness_mm,
                            coil_pitch_mm: *coil_pitch_mm,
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
                                visual: PartVisual::rgba(232, 146, 56, 210),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::AgitatorAssembly {
            edit_id,
            name,
            material,
            shaft_diameter_mm,
            shaft_length_mm,
            impeller_diameter_mm,
            impeller_stages,
            motor_power_kw,
            axial_mount_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("顶置搅拌器总成 — HG/T 20569-2013 《机械搅拌设备》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([620.0, 345.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_mount_mm);
                    ui.add_space(4.0);
                    let parent_di = pctx.as_ref().map(|p| p.parent_di_mm).unwrap_or(1600.0);
                    let d_ratio = *impeller_diameter_mm / parent_di.max(1.0);
                    ui.horizontal(|ui| {
                        Grid::new("agit_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "agit_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("轴径 Φ / 插入长 L:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(shaft_diameter_mm).range(25.0..=180.0).speed(5.0));
                                ui.label("L:");
                                ui.add(egui::DragValue::new(shaft_length_mm).range(500.0..=8000.0).speed(50.0));
                            });
                            ui.end_row();
                            ui.label("桨叶 Φ / 层数:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(impeller_diameter_mm).range(200.0..=3000.0).speed(20.0));
                                ui.label("层:");
                                ui.add(egui::DragValue::new(impeller_stages).range(1..=4));
                            });
                            ui.end_row();
                            ui.label("电机功率 / 安装标高:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(motor_power_kw).range(0.75..=250.0).speed(0.5));
                                ui.label("kW  EL:");
                                ui.add(egui::DragValue::new(axial_mount_mm).range(0.0..=20000.0).speed(50.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 170.0), egui::Sense::hover());
                        let lines = vec![
                            format!("驱动功率: {motor_power_kw:.1} kW"),
                            format!("搅拌轴: Φ{shaft_diameter_mm:.0}×L{shaft_length_mm:.0}"),
                            format!("桨叶: Φ{impeller_diameter_mm:.0} × {impeller_stages} 层"),
                            format!("桨径比 d/Di = {d_ratio:.2}"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "HG/T 20569 搅拌器", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::AgitatorAssembly {
                            shaft_diameter_mm: *shaft_diameter_mm,
                            shaft_length_mm: *shaft_length_mm,
                            impeller_diameter_mm: *impeller_diameter_mm,
                            impeller_stages: *impeller_stages,
                            motor_power_kw: *motor_power_kw,
                            axial_mount_mm: *axial_mount_mm,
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
                                visual: PartVisual::rgb(88, 128, 198),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::BreatherAndArrestor {
            edit_id,
            name,
            material,
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            has_flame_arrestor,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("呼吸阀 + 阻火器 — GB/T 13347-2010 / SY/T 0511.1-2010")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([610.0, 325.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("bv_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("位号:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "bv_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("通径 DN / 外伸 H:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(dn_mm).range(50.0..=350.0).speed(10.0));
                                ui.label("H:");
                                ui.add(egui::DragValue::new(projection_mm).range(250.0..=4500.0).speed(10.0));
                            });
                            ui.end_row();
                            ui.label("轴向距 / 方位°:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                            ui.label("成套阻火器:");
                            ui.checkbox(has_flame_arrestor, "底部串联波纹板阻火器（易燃介质标配）");
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 160.0), egui::Sense::hover());
                        let lines = vec![
                            format!("规格: DN{dn_mm:.0}"),
                            format!("外伸 H = {projection_mm:.0} mm"),
                            format!("方位: {angle_deg:.0}°"),
                            format!("阻火器: {}", if *has_flame_arrestor { "串联波纹板" } else { "仅呼吸阀" }),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "呼吸阀/阻火器", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::BreatherAndArrestor {
                            dn_mm: *dn_mm,
                            projection_mm: *projection_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            has_flame_arrestor: *has_flame_arrestor,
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
                                visual: PartVisual::rgb(64, 178, 198),
                            });
                        }
                        if act == DialogAction::ConfirmAndContinue {
                            *name = next_incremented_tag(name);
                            *angle_deg = (*angle_deg + 180.0) % 360.0;
                        } else if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::CathodicAnode {
            edit_id,
            name,
            material,
            count,
            anode_length_mm,
            unit_weight_kg,
            axial_start_mm,
            axial_spacing_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("牺牲阳极防腐块组 — GB/T 4948-2002 《铝-锌-铟系合金牺牲阳极》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([605.0, 325.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_start_mm);
                    ui.add_space(4.0);
                    let total_kg = f64::from(*count) * *unit_weight_kg;
                    ui.horizontal(|ui| {
                        Grid::new("ca_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("名称 / 合金牌号:");
                            ui.horizontal(|ui| {
                                ui.add(egui::TextEdit::singleline(name).desired_width(120.0));
                                ui.add(egui::TextEdit::singleline(material).desired_width(72.0));
                            });
                            ui.end_row();
                            ui.label("数量 / 单块重(kg):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(count).range(1..=32));
                                ui.label("单重:");
                                ui.add(egui::DragValue::new(unit_weight_kg).range(2.0..=50.0).speed(1.0));
                            });
                            ui.end_row();
                            ui.label("单块长度(mm):");
                            ui.add(egui::DragValue::new(anode_length_mm).range(150.0..=1200.0).speed(20.0));
                            ui.end_row();
                            ui.label("起始标高 / 间距:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_start_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("间距:");
                                ui.add(egui::DragValue::new(axial_spacing_mm).range(100.0..=3000.0).speed(20.0));
                            });
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 155.0), egui::Sense::hover());
                        let lines = vec![
                            format!("合金牌号: {material}"),
                            format!("数量: ×{count} 块 (L={anode_length_mm:.0})"),
                            format!("阳极总净重: {total_kg:.1} kg"),
                            format!("布设间距: {axial_spacing_mm:.0} mm"),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "GB/T 4948 牺牲阳极", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(act, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose) {
                        let kind = AttachmentKind::CathodicAnode {
                            count: *count,
                            anode_length_mm: *anode_length_mm,
                            unit_weight_kg: *unit_weight_kg,
                            axial_start_mm: *axial_start_mm,
                            axial_spacing_mm: *axial_spacing_mm,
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
                                visual: PartVisual::rgb(176, 186, 198),
                            });
                        }
                        if act == DialogAction::ConfirmClose {
                            close_clicked = true;
                        }
                    }
                });
        }
        ActiveDialog::DrainAndVentSet {
            edit_id,
            name,
            material,
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            has_siphon_or_elbow,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("排净口 / 放空口 / 虹吸弯管 — HG/T 20583-2020")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([610.0, 335.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        Grid::new("dv_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("位号:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "dv_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("通径 DN / PN:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(dn_mm).range(15.0..=150.0).speed(5.0));
                                ui.label("PN(MPa):");
                                ui.add(egui::DragValue::new(pn_mpa).range(0.25..=16.0).speed(0.1));
                            });
                            ui.end_row();
                            ui.label("外伸高度 H(mm):");
                            ui.add(egui::DragValue::new(projection_mm).range(200.0..=4000.0).speed(10.0));
                            ui.end_row();
                            ui.label("轴向距 / 方位°:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.label("°:");
                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            });
                            ui.end_row();
                            ui.label("90° 排净弯管:");
                            ui.checkbox(has_siphon_or_elbow, "附加底部 90° 引出弯管 / 虹吸管");
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 170.0), egui::Sense::hover());
                        let lines = vec![
                            format!("规格: DN{dn_mm:.0} PN{pn_mpa:.1}"),
                            format!("外伸 H = {projection_mm:.0} mm"),
                            format!("方位: {angle_deg:.0}°"),
                            format!("引出型式: {}", if *has_siphon_or_elbow { "90° 弯管/虹吸" } else { "直管排净" }),
                        ];
                        diagrams::draw_generic_part_diagram(ui.painter(), rect, "排净/放空组件", &lines);
                    });
                    let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                    let act = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
                    if act == DialogAction::Cancel {
                        close_clicked = true;
                    } else if matches!(
                        act,
                        DialogAction::ApplyKeepOpen
                            | DialogAction::ConfirmAndContinue
                            | DialogAction::ConfirmClose
                    ) {
                        let kind = AttachmentKind::DrainAndVentSet {
                            dn_mm: *dn_mm,
                            projection_mm: *projection_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            pn_mpa: *pn_mpa,
                            has_siphon_or_elbow: *has_siphon_or_elbow,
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
                                visual: PartVisual::rgb(72, 168, 186),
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
        }
        ActiveDialog::Nozzle {
            edit_id,
            name,
            material,
            dn_mm,
            projection_mm,
            wall_thickness_mm,
            axial_offset_mm,
            angle_deg,
            has_repad,
            pn_mpa,
            is_manhole,
        } => {
            let title = if *is_manhole {
                "法兰人孔 — HG/T 21515~21527 参数设置"
            } else {
                "工艺接管 — HG/T 20592 参数设置"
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
            egui::Window::new(title)
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([680.0, 435.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let std_flg = if *pn_mpa > 0.0 {
                        StandardsCatalog::find_flange_20592_wn(*pn_mpa * 10.0, *dn_mm)
                    } else {
                        None
                    };
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(415.0);
                            Grid::new("noz_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                ui.label("位号:");
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(name).desired_width(110.0));
                                    ui.checkbox(is_manhole, "标记为人孔");
                                });
                                ui.end_row();
                                ui.label("材料:");
                                material_picker_ui(ui, "noz_mat", material, shell_mat.as_deref(), 125.0);
                                ui.end_row();
                                ui.label("公称直径 DN:");
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(egui::DragValue::new(dn_mm).range(15.0..=1600.0).speed(10.0));
                                    for d in [50.0, 80.0, 100.0, 150.0, 200.0, 300.0, 450.0, 500.0] {
                                        if ui.small_button(format!("{d:.0}")).clicked() {
                                            *dn_mm = d;
                                            if d >= 450.0 {
                                                *has_repad = true;
                                            }
                                        }
                                    }
                                });
                                ui.end_row();
                                ui.label("PN(MPa) / 壁厚:");
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(egui::DragValue::new(pn_mpa).range(0.0..=25.0).speed(0.1));
                                    for (lbl, p) in [("无焊", 0.0), ("0.6", 0.6), ("1.0", 1.0), ("1.6", 1.6), ("2.5", 2.5), ("4.0", 4.0)] {
                                        if ui.small_button(lbl).clicked() {
                                            *pn_mpa = p;
                                        }
                                    }
                                    ui.label("δ:");
                                    ui.add(egui::DragValue::new(wall_thickness_mm).range(3.0..=60.0).speed(0.5));
                                });
                                ui.end_row();
                                ui.label("外伸高度(mm):");
                                ui.horizontal(|ui| {
                                    ui.label("中心H:");
                                    ui.add(egui::DragValue::new(projection_mm).range(150.0..=8000.0).speed(10.0));
                                    if parent_r_out > 10.0 {
                                        ui.label("筒壁净L1:");
                                        let mut net_l1 = (*projection_mm - parent_r_out).max(50.0);
                                        if ui
                                            .add(egui::DragValue::new(&mut net_l1).range(50.0..=5000.0).speed(10.0))
                                            .changed()
                                        {
                                            *projection_mm = parent_r_out + net_l1;
                                        }
                                    }
                                    if ui
                                        .small_button("推荐外伸")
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
                                ui.label("轴向距离 (mm):");
                                ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=30000.0).speed(20.0));
                                ui.end_row();
                                ui.label("方位角 (°):");
                                ui.horizontal(|ui| {
                                    ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                                    for a in [0.0, 90.0, 180.0, 270.0] {
                                        if ui.small_button(format!("{a:.0}°")).clicked() {
                                            *angle_deg = a;
                                        }
                                    }
                                });
                                ui.end_row();
                                ui.label("开孔补强圈:");
                                ui.checkbox(has_repad, "自动添加补强圈");
                                ui.end_row();
                            });
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(225.0, 190.0), egui::Sense::hover());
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
                    });
                    if let Some(flg) = std_flg {
                        let mass_str = flg.mass_kg.map(|m| format!(" | 理论重 {m:.1}kg")).unwrap_or_default();
                        ui.label(
                            RichText::new(format!(
                                "HG/T 20592-2009 WN {}：D={:.0} K={:.0} {}×{} ({}){mass_str}",
                                flg.pressure_str, flg.flange_od, flg.bolt_circle, flg.bolt_count, flg.bolt_spec, flg.pipe_od
                            ))
                            .size(11.0)
                            .color(theme::ACCENT_DARK),
                        );
                    } else if *pn_mpa <= 0.0 {
                        ui.label(
                            RichText::new("无焊法兰直管套管（PN=0，不计管法兰与螺栓）")
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    }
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
                        let kind = AttachmentKind::Nozzle {
                            dn_mm: *dn_mm,
                            projection_mm: *projection_mm,
                            wall_thickness_mm: *wall_thickness_mm,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            has_repad: *has_repad,
                            pn_mpa: *pn_mpa,
                            is_manhole: *is_manhole,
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
        }
        ActiveDialog::Saddle {
            edit_id,
            name,
            material,
            axial_offset_mm,
            center_height_mm,
            wrap_angle_deg,
            width_mm,
        } => {
            let pctx = resolve_parent_context(app, *edit_id);
            egui::Window::new("卧式容器鞍座 — NB/T 47065.1-2018 《容器支座 第1部分：鞍式支座》")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([595.0, 335.0])
                .show(ctx, |ui| {
                    render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                    ui.add_space(4.0);
                    let parent_di = pctx.as_ref().map(|p| p.parent_di_mm).unwrap_or_else(|| app.suggested_diameter_mm());
                    let angle_u32 = wrap_angle_deg.round() as u32;
                    let std_sad = StandardsCatalog::find_saddle("BI", angle_u32, parent_di.round() as u32)
                        .or_else(|| StandardsCatalog::find_saddle("BII", angle_u32, parent_di.round() as u32))
                        .or_else(|| StandardsCatalog::find_saddle("A", angle_u32, parent_di.round() as u32));
                    ui.horizontal(|ui| {
                        Grid::new("sad_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            material_picker_ui(ui, "sad_mat", material, shell_mat.as_deref(), 120.0);
                            ui.end_row();
                            ui.label("轴向位置 (mm):");
                            ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                            ui.end_row();
                            ui.label("中心高 H(mm):");
                            ui.add(egui::DragValue::new(center_height_mm).range(400.0..=5000.0).speed(10.0));
                            ui.end_row();
                            ui.label("包角 (°):");
                            ui.add(egui::DragValue::new(wrap_angle_deg).range(120.0..=150.0));
                            ui.end_row();
                            ui.label("底板宽 (mm):");
                            ui.add(egui::DragValue::new(width_mm).range(120.0..=600.0));
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(225.0, 175.0), egui::Sense::hover());
                        diagrams::draw_saddle_diagram(
                            ui.painter(),
                            rect,
                            parent_di,
                            *center_height_mm,
                            *wrap_angle_deg,
                            *width_mm,
                        );
                    });
                    if let Some(sad) = std_sad {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!(
                                    "NB/T 47065.1-2018 {} DN{}：许用载荷 {:.0}kN | 螺栓 {} | 重 {:.0}kg",
                                    sad.saddle_type.as_str(), sad.dn_mm, sad.allowable_load_kn, sad.bolt_spec, sad.weight_kg
                                ))
                                .size(11.0)
                                .color(theme::ACCENT_DARK),
                            );
                            if ui.small_button("套用国标").clicked() {
                                *center_height_mm = parent_di * 0.5 + sad.axis_height_h;
                                *width_mm = sad.base_plate_len_b1;
                            }
                        });
                    }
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
    let flg = StandardsCatalog::find_flange_20592_wn(pn_mpa * 10.0, dn_mm);
    let flg_thk = flg.map_or_else(|| (dn_mm * 0.11).clamp(22.0, 46.0), |f| f.flange_thickness);
    let bolt_dia: f64 = flg
        .and_then(|f| {
            let t = f.bolt_spec.trim();
            let body = t.strip_prefix('M').or_else(|| t.strip_prefix('m'))?;
            let digits: String = body.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u32>().ok()
        })
        .map(f64::from)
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
