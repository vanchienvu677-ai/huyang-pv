//! 高惠三段式参数对话框（左表单 + 右蓝色矢量尺寸示意图 + 底部实时计算查询）
//! 以及 SolidCraft 风格快捷命令面板（按 S 呼出）

use crate::HuyangPvApp;
use egui::{Color32, Context, CornerRadius, Frame, Grid, Margin, RichText, Stroke, Vec2};
use pv_engine::{
    BatchNozzleSpec, EngineCommand, EquipmentWizardSpec, PvEngine, WizardEquipmentType,
};
use pv_geom::formulas;
use pv_model::{
    Attachment, AttachmentKind, MainComponent, MainComponentKind, NodeId, Orientation, PartVisual,
};
use pv_standards::{StandardsCatalog, VesselFlangeType};
use pv_ui_kit::{diagrams, theme};
use pv_viewport::BackgroundConfig;

/// 当前激活弹窗类型
#[derive(Debug, Clone)]
pub enum ActiveDialog {
    /// 1:1 复刻高惠官方手册第 9 页：椭圆封头三段式参数对话框
    EllipticalHead {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        di_mm: f64,
        straight_flange_mm: f64,
        thickness_mm: f64,
        blank_thickness_mm: f64,
        thinning_pct: f64,
        flipped: bool,
        standard: String,
    },
    /// 筒体三段式参数对话框（支持末尾顺接或指定主构件前插入）
    Cylinder {
        edit_id: Option<NodeId>,
        insert_before: Option<(usize, usize)>,
        name: String,
        material: String,
        di_mm: f64,
        thickness_mm: f64,
        length_mm: f64,
    },
    /// 锥壳变径段对话框
    Cone {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        d1_mm: f64,
        d2_mm: f64,
        thickness_mm: f64,
        length_mm: f64,
    },
    /// 设备法兰对话框
    EquipmentFlange {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        di_mm: f64,
        do_mm: f64,
        height_mm: f64,
        bolt_count: u32,
        facing: String,
        pn_mpa: f64,
    },
    /// 工艺接管 / 人孔对话框（支持新建挂载与二次编辑）
    Nozzle {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        dn_mm: f64,
        projection_mm: f64,
        wall_thickness_mm: f64,
        axial_offset_mm: f64,
        angle_deg: f64,
        has_repad: bool,
        pn_mpa: f64,
        is_manhole: bool,
    },
    /// 卧式鞍座对话框（支持新建挂载与二次编辑）
    Saddle {
        edit_id: Option<NodeId>,
        name: String,
        material: String,
        axial_offset_mm: f64,
        center_height_mm: f64,
        wrap_angle_deg: f64,
        width_mm: f64,
    },
    /// 多装配点精确定位与组合复制弹窗（汽包/液包/重叠式换热器）
    AssemblyPointEditor {
        assembly_index: usize,
        name: String,
        origin_mm: [f64; 3],
        is_vertical: bool,
        dup_offset_mm: [f64; 3],
    },
    /// 1:1 复刻高惠说明书 4.6 节：向导式设备建模弹窗
    EquipmentWizard(EquipmentWizardSpec),
    /// 1:1 复刻高惠说明书 4.6 节：批量管口表编辑与 CSV 一键导入弹窗
    BatchNozzles {
        rows: Vec<BatchNozzleSpec>,
        csv_paste: String,
    },
    /// 1:1 复刻高惠手册第 7 页 `Dlg_Config` 视口背景设置弹窗
    ViewportConfig(BackgroundConfig),
    /// 3D 干涉与 50mm 安全净距检查报告
    ClashReport,
}

impl ActiveDialog {
    /// 新建椭圆封头弹窗
    #[must_use]
    pub fn new_elliptical_head(di_mm: f64) -> Self {
        Self::EllipticalHead {
            edit_id: None,
            name: "椭圆封头".to_string(),
            material: "Q345R".to_string(),
            di_mm,
            straight_flange_mm: 25.0,
            thickness_mm: 12.0,
            blank_thickness_mm: 12.0,
            thinning_pct: 15.0,
            flipped: false,
            standard: "GB/T 25198-2023".to_string(),
        }
    }

    /// 新建筒体弹窗
    #[must_use]
    pub fn new_cylinder(di_mm: f64) -> Self {
        Self::Cylinder {
            edit_id: None,
            insert_before: None,
            name: "筒体".to_string(),
            material: "Q345R".to_string(),
            di_mm,
            thickness_mm: 14.0,
            length_mm: 2000.0,
        }
    }

    /// 在指定装配点位置之前插入筒体弹窗
    #[must_use]
    pub fn new_cylinder_insert_before(
        di_mm: f64,
        assembly_index: usize,
        insert_index: usize,
    ) -> Self {
        Self::Cylinder {
            edit_id: None,
            insert_before: Some((assembly_index, insert_index)),
            name: "插入筒节".to_string(),
            material: "Q345R".to_string(),
            di_mm,
            thickness_mm: 14.0,
            length_mm: 1200.0,
        }
    }

    /// 新建锥壳弹窗
    #[must_use]
    pub fn new_cone(d1_mm: f64) -> Self {
        Self::Cone {
            edit_id: None,
            name: "锥壳".to_string(),
            material: "Q345R".to_string(),
            d1_mm,
            d2_mm: (d1_mm * 0.7).max(400.0),
            thickness_mm: 14.0,
            length_mm: 750.0,
        }
    }

    /// 新建设备法兰弹窗
    #[must_use]
    pub fn new_flange(di_mm: f64) -> Self {
        Self::EquipmentFlange {
            edit_id: None,
            name: "设备法兰".to_string(),
            material: "16MnII".to_string(),
            di_mm,
            do_mm: di_mm + 200.0,
            height_mm: 130.0,
            bolt_count: 32,
            facing: "RF".to_string(),
            pn_mpa: 1.6,
        }
    }

    /// 新建接管或人孔弹窗
    #[must_use]
    pub fn new_nozzle(is_manhole: bool) -> Self {
        Self::Nozzle {
            edit_id: None,
            name: if is_manhole { "M1".to_string() } else { "N4".to_string() },
            material: "Q345R".to_string(),
            dn_mm: if is_manhole { 450.0 } else { 150.0 },
            projection_mm: 1100.0,
            wall_thickness_mm: if is_manhole { 12.0 } else { 8.0 },
            axial_offset_mm: 600.0,
            angle_deg: 0.0,
            has_repad: is_manhole,
            pn_mpa: 1.6,
            is_manhole,
        }
    }

    /// 新建鞍座弹窗
    #[must_use]
    pub fn new_saddle(di_mm: f64) -> Self {
        Self::Saddle {
            edit_id: None,
            name: "鞍座".to_string(),
            material: "Q235B".to_string(),
            axial_offset_mm: 500.0,
            center_height_mm: di_mm * 0.68 + 200.0,
            wrap_angle_deg: 120.0,
            width_mm: 240.0,
        }
    }

    /// 新建批量管口表导入/编辑弹窗
    #[must_use]
    pub fn new_batch_nozzles(di_mm: f64) -> Self {
        let proj = (di_mm * 0.5 + 320.0).max(650.0);
        Self::BatchNozzles {
            rows: vec![
                BatchNozzleSpec {
                    name: "N1(进料)".to_string(),
                    dn_mm: 150.0,
                    projection_mm: proj,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 500.0,
                    angle_deg: 0.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    material: "Q345R".to_string(),
                },
                BatchNozzleSpec {
                    name: "N2(出料)".to_string(),
                    dn_mm: 150.0,
                    projection_mm: proj,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 1400.0,
                    angle_deg: 180.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    material: "Q345R".to_string(),
                },
                BatchNozzleSpec {
                    name: "L1(液位)".to_string(),
                    dn_mm: 80.0,
                    projection_mm: proj - 40.0,
                    wall_thickness_mm: 6.0,
                    axial_offset_mm: 950.0,
                    angle_deg: 90.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    material: "20#".to_string(),
                },
            ],
            csv_paste: "V1,80,950,6,300,0,0,1.6\nD1,100,950,8,1700,180,0,1.6".to_string(),
        }
    }

    /// 从已有附属件打开二次编辑弹窗（支持接管/人孔/鞍座）
    #[must_use]
    pub fn from_attachment(att: &Attachment) -> Option<Self> {
        match &att.kind {
            AttachmentKind::Nozzle {
                dn_mm,
                projection_mm,
                wall_thickness_mm,
                axial_offset_mm,
                angle_deg,
                has_repad,
                pn_mpa,
                is_manhole,
            } => Some(Self::Nozzle {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                dn_mm: *dn_mm,
                projection_mm: *projection_mm,
                wall_thickness_mm: *wall_thickness_mm,
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
                has_repad: *has_repad,
                pn_mpa: *pn_mpa,
                is_manhole: *is_manhole,
            }),
            AttachmentKind::Saddle {
                axial_offset_mm,
                center_height_mm,
                wrap_angle_deg,
                width_mm,
            } => Some(Self::Saddle {
                edit_id: Some(att.id),
                name: att.name.clone(),
                material: att.material.clone(),
                axial_offset_mm: *axial_offset_mm,
                center_height_mm: *center_height_mm,
                wrap_angle_deg: *wrap_angle_deg,
                width_mm: *width_mm,
            }),
            _ => None,
        }
    }

    /// 从已有主构件打开编辑弹窗
    #[must_use]
    pub fn from_main_component(mc: &MainComponent) -> Self {
        match &mc.kind {
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            } => Self::Cylinder {
                edit_id: Some(mc.id),
                insert_before: None,
                name: mc.name.clone(),
                material: mc.material.clone(),
                di_mm: *inner_diameter_mm,
                thickness_mm: *thickness_mm,
                length_mm: *length_mm,
            },
            MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                thickness_mm,
                blank_thickness_mm,
                straight_flange_mm,
                flipped,
                standard,
                ..
            } => Self::EllipticalHead {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                di_mm: *inner_diameter_mm,
                straight_flange_mm: *straight_flange_mm,
                thickness_mm: *thickness_mm,
                blank_thickness_mm: *blank_thickness_mm,
                thinning_pct: 15.0,
                flipped: *flipped,
                standard: standard.clone(),
            },
            MainComponentKind::Cone {
                d1_mm,
                d2_mm,
                thickness_mm,
                length_mm,
            } => Self::Cone {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                d1_mm: *d1_mm,
                d2_mm: *d2_mm,
                thickness_mm: *thickness_mm,
                length_mm: *length_mm,
            },
            MainComponentKind::EquipmentFlange {
                inner_diameter_mm,
                outer_diameter_mm,
                height_mm,
                bolt_count,
                facing,
                pn_mpa,
            } => Self::EquipmentFlange {
                edit_id: Some(mc.id),
                name: mc.name.clone(),
                material: mc.material.clone(),
                di_mm: *inner_diameter_mm,
                do_mm: *outer_diameter_mm,
                height_mm: *height_mm,
                bolt_count: *bolt_count,
                facing: facing.clone(),
                pn_mpa: *pn_mpa,
            },
            _ => Self::new_cylinder(mc.kind.end_diameter_mm()),
        }
    }
}

/// 渲染当前打开的三段式参数对话框
pub fn show_active_dialog(app: &mut HuyangPvApp, ctx: &Context) {
    let Some(mut dlg) = app.active_dialog.take() else {
        return;
    };
    let mut keep_open = true;
    let mut close_clicked = false;
    let mut submit_cmd: Option<EngineCommand> = None;
    let mut apply_bg: Option<BackgroundConfig> = None;

    match &mut dlg {
        ActiveDialog::EllipticalHead {
            edit_id,
            name,
            material,
            di_mm,
            straight_flange_mm,
            thickness_mm,
            blank_thickness_mm,
            thinning_pct,
            flipped,
            standard,
        } => {
            egui::Window::new("椭圆封头 — 参数设置与规范查询")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([590.0, 395.0])
                .show(ctx, |ui| {
                    let min_formed = *blank_thickness_mm * (1.0 - *thinning_pct / 100.0);
                    let inner_area =
                        formulas::elliptical_head_2to1_surface_area_m2(*di_mm, *straight_flange_mm);
                    let outer_area = formulas::elliptical_head_2to1_surface_area_m2(
                        *di_mm + 2.0 * *thickness_mm,
                        *straight_flange_mm,
                    );
                    let vol_m3 = formulas::elliptical_head_2to1_volume_m3(*di_mm, *straight_flange_mm);
                    let mass_kg = 0.5 * (inner_area + outer_area) * (*thickness_mm / 1000.0) * 7850.0;
                    let blank_d = formulas::elliptical_head_blank_diameter_mm(
                        *di_mm,
                        *straight_flange_mm,
                        *thickness_mm,
                    );

                    ui.horizontal(|ui| {
                        // 左段：参数表单
                        ui.vertical(|ui| {
                            ui.set_width(250.0);
                            Grid::new("eh_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                ui.label("元件名称:");
                                ui.text_edit_singleline(name);
                                ui.end_row();
                                ui.label("材料牌号:");
                                ui.text_edit_singleline(material);
                                ui.end_row();
                                ui.label("上下翻转:");
                                ui.checkbox(flipped, "作为左/下封头");
                                ui.end_row();
                                ui.label("封头标准:");
                                ui.label(RichText::new(standard.as_str()).color(theme::ACCENT_DARK));
                                ui.end_row();
                                ui.label("封头直径 Di(mm):");
                                ui.add(egui::DragValue::new(di_mm).range(150.0..=12000.0).speed(10.0));
                                ui.end_row();
                                ui.label("直边高度 h(mm):");
                                ui.add(egui::DragValue::new(straight_flange_mm).range(15.0..=100.0));
                                ui.end_row();
                                ui.label("名义厚度 δn(mm):");
                                ui.add(egui::DragValue::new(thickness_mm).range(3.0..=150.0).speed(0.5));
                                ui.end_row();
                                ui.label("投料厚度 (mm):");
                                ui.add(egui::DragValue::new(blank_thickness_mm).range(3.0..=160.0).speed(0.5));
                                ui.end_row();
                                ui.label("厚度减薄率 (%):");
                                ui.add(egui::DragValue::new(thinning_pct).range(5.0..=25.0).speed(0.5));
                                ui.end_row();
                                ui.label("最小成形厚度:");
                                ui.label(RichText::new(format!("{min_formed:.1} mm")).strong());
                                ui.end_row();
                            });
                        });

                        // 右段：高惠标志性蓝色矢量工程尺寸图
                        ui.vertical(|ui| {
                            ui.label(RichText::new("图示 (2:1 标准椭圆封头)").size(11.5).color(theme::TEXT_SECONDARY));
                            let (rect, _) = ui.allocate_exact_size(Vec2::new(300.0, 210.0), egui::Sense::hover());
                            diagrams::draw_elliptical_head_diagram(
                                ui.painter(),
                                rect,
                                *di_mm,
                                *thickness_mm,
                                *straight_flange_mm,
                            );
                        });
                    });

                    ui.add_space(6.0);
                    // 底段：实时规范查询结果栏（1:1 对齐手册第 9 页底部框 + GB/T 25198 原表查表）
                    let std_head = StandardsCatalog::find_head_eha(di_mm.round() as u32);
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new("查询结果（依据 GB/T 25198，曲面面积 = 1.084·Di²）").size(11.0).strong());
                                if let Some(rec) = std_head {
                                    if ui.small_button(format!("套用标准直边 h={:.0}mm", rec.straight_flange_h)).clicked() {
                                        *straight_flange_mm = rec.straight_flange_h;
                                    }
                                }
                            });
                            ui.horizontal(|ui| {
                                ui.label(format!("封头容积: {vol_m3:.4} m³"));
                                ui.separator();
                                ui.label(format!("封头质量: {mass_kg:.2} kg"));
                                ui.separator();
                                ui.label(format!("曲面高度: {:.1} mm", *di_mm * 0.25));
                            });
                            ui.horizontal(|ui| {
                                ui.label(format!("内表面积: {inner_area:.4} m²"));
                                ui.separator();
                                ui.label(format!("外表面积: {outer_area:.4} m²"));
                                ui.separator();
                                let std_d0 = std_head.map(|r| r.blank_diameter_d0).unwrap_or(blank_d);
                                ui.label(format!("展开毛坯径: {std_d0:.0} mm"));
                            });
                        });

                    ui.add_space(6.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            close_clicked = true;
                        }
                        if ui
                            .add(egui::Button::new(RichText::new("确定").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                            .clicked()
                        {
                            let kind = MainComponentKind::EllipticalHead {
                                inner_diameter_mm: *di_mm,
                                thickness_mm: *thickness_mm,
                                blank_thickness_mm: *blank_thickness_mm,
                                min_formed_thickness_mm: min_formed,
                                straight_flange_mm: *straight_flange_mm,
                                flipped: *flipped,
                                standard: standard.clone(),
                            };
                            submit_cmd = Some(if let Some(id) = *edit_id {
                                EngineCommand::UpdateMainComponent {
                                    node_id: id,
                                    name: name.clone(),
                                    material: material.clone(),
                                    kind,
                                }
                            } else {
                                EngineCommand::AppendMainComponent {
                                    assembly_index: 0,
                                    name: name.clone(),
                                    material: material.clone(),
                                    kind,
                                    visual: PartVisual::rgb(78, 152, 218),
                                }
                            });
                            close_clicked = true;
                        }
                    });
                });
        }
        ActiveDialog::Cylinder {
            edit_id,
            insert_before,
            name,
            material,
            di_mm,
            thickness_mm,
            length_mm,
        } => {
            let title = if insert_before.is_some() {
                "插入主构件（筒节）— 顺推后续构件"
            } else {
                "筒体 — 三段式参数设置"
            };
            egui::Window::new(title)
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([560.0, 325.0])
                .show(ctx, |ui| {
                    let vol = formulas::cylinder_solid_volume_m3(*di_mm, *thickness_mm, *length_mm);
                    let ivol = formulas::cylinder_internal_volume_m3(*di_mm, *length_mm);
                    let weight = vol * 7850.0;
                    let unfold = std::f64::consts::PI * (*di_mm + *thickness_mm);

                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(240.0);
                            Grid::new("cyl_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                                ui.label("元件名:");
                                ui.text_edit_singleline(name);
                                ui.end_row();
                                ui.label("材料:");
                                ui.text_edit_singleline(material);
                                ui.end_row();
                                ui.label("筒体内径 Di(mm):");
                                ui.add(egui::DragValue::new(di_mm).range(150.0..=12000.0).speed(10.0));
                                ui.end_row();
                                ui.label("名义壁厚 δn(mm):");
                                ui.add(egui::DragValue::new(thickness_mm).range(3.0..=200.0).speed(0.5));
                                ui.end_row();
                                ui.label("筒体长度 L(mm):");
                                ui.add(egui::DragValue::new(length_mm).range(100.0..=30000.0).speed(25.0));
                                ui.end_row();
                            });
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(280.0, 170.0), egui::Sense::hover());
                        diagrams::draw_cylinder_diagram(ui.painter(), rect, *di_mm, *thickness_mm, *length_mm);
                    });

                    ui.add_space(6.0);
                    Frame::new()
                        .fill(theme::SURFACE_TOP)
                        .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                        .corner_radius(CornerRadius::same(4))
                        .inner_margin(Margin::same(8))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(format!("理论单重: {weight:.1} kg"));
                                ui.separator();
                                ui.label(format!("内容积: {ivol:.4} m³"));
                                ui.separator();
                                ui.label(format!("下料展开长: {unfold:.1} mm"));
                            });
                        });

                    ui.add_space(6.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            close_clicked = true;
                        }
                        if ui
                            .add(egui::Button::new(RichText::new("确定").color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                            .clicked()
                        {
                            let kind = MainComponentKind::Cylinder {
                                inner_diameter_mm: *di_mm,
                                thickness_mm: *thickness_mm,
                                length_mm: *length_mm,
                            };
                            submit_cmd = Some(if let Some(id) = *edit_id {
                                EngineCommand::UpdateMainComponent {
                                    node_id: id,
                                    name: name.clone(),
                                    material: material.clone(),
                                    kind,
                                }
                            } else if let Some((ap_idx, ins_idx)) = *insert_before {
                                EngineCommand::InsertMainComponent {
                                    assembly_index: ap_idx,
                                    insert_index: ins_idx,
                                    name: name.clone(),
                                    material: material.clone(),
                                    kind,
                                    visual: PartVisual::rgba(82, 182, 224, 210),
                                }
                            } else {
                                EngineCommand::AppendMainComponent {
                                    assembly_index: 0,
                                    name: name.clone(),
                                    material: material.clone(),
                                    kind,
                                    visual: PartVisual::rgba(82, 182, 224, 210),
                                }
                            });
                            close_clicked = true;
                        }
                    });
                });
        }
        ActiveDialog::Cone {
            edit_id,
            name,
            material,
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            egui::Window::new("锥壳变径段 — 参数设置")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([520.0, 290.0])
                .show(ctx, |ui| {
                    let (sv, iv, oa, _) = formulas::cone_props(*d1_mm, *d2_mm, *thickness_mm, *length_mm);
                    ui.horizontal(|ui| {
                        Grid::new("cone_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            ui.text_edit_singleline(material);
                            ui.end_row();
                            ui.label("起点内径 D1(mm):");
                            ui.add(egui::DragValue::new(d1_mm).range(150.0..=10000.0).speed(10.0));
                            ui.end_row();
                            ui.label("终点内径 D2(mm):");
                            ui.add(egui::DragValue::new(d2_mm).range(150.0..=10000.0).speed(10.0));
                            ui.end_row();
                            ui.label("壁厚 δn(mm):");
                            ui.add(egui::DragValue::new(thickness_mm).range(3.0..=150.0));
                            ui.end_row();
                            ui.label("轴向高度 L(mm):");
                            ui.add(egui::DragValue::new(length_mm).range(100.0..=6000.0).speed(10.0));
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 155.0), egui::Sense::hover());
                        diagrams::draw_generic_part_diagram(
                            ui.painter(),
                            rect,
                            "锥壳变径段",
                            &[format!("D1={d1_mm:.0} -> D2={d2_mm:.0}"), format!("重 {:.1}kg | 表面 {:.2}m²", sv * 7850.0, oa)],
                        );
                    });
                    ui.label(format!("计算结果：净重 {:.1} kg | 内容积 {:.3} m³", sv * 7850.0, iv));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            close_clicked = true;
                        }
                        if ui.button("确定").clicked() {
                            let kind = MainComponentKind::Cone {
                                d1_mm: *d1_mm,
                                d2_mm: *d2_mm,
                                thickness_mm: *thickness_mm,
                                length_mm: *length_mm,
                            };
                            submit_cmd = Some(if let Some(id) = *edit_id {
                                EngineCommand::UpdateMainComponent {
                                    node_id: id,
                                    name: name.clone(),
                                    material: material.clone(),
                                    kind,
                                }
                            } else {
                                EngineCommand::AppendMainComponent {
                                    assembly_index: 0,
                                    name: name.clone(),
                                    material: material.clone(),
                                    kind,
                                    visual: PartVisual::rgba(198, 92, 205, 175),
                                }
                            });
                            close_clicked = true;
                        }
                    });
                });
        }
        ActiveDialog::EquipmentFlange {
            edit_id,
            name,
            material,
            di_mm,
            do_mm,
            height_mm,
            bolt_count,
            facing,
            pn_mpa,
        } => {
            egui::Window::new("设备法兰 — NB/T 47021~47023 参数设置")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([540.0, 325.0])
                .show(ctx, |ui| {
                    let pn_bar = (*pn_mpa * 10.0).round() as u32;
                    let dn_u32 = di_mm.round() as u32;
                    let std_vf = StandardsCatalog::find_vessel_flange(VesselFlangeType::LongWeldNeck, pn_bar, dn_u32)
                        .or_else(|| StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeBFlatWeld, pn_bar, dn_u32))
                        .or_else(|| StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeAFlatWeld, pn_bar, dn_u32));
                    ui.horizontal(|ui| {
                        Grid::new("flg_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                            ui.label("名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            ui.text_edit_singleline(material);
                            ui.end_row();
                            ui.label("内径 Di(mm):");
                            ui.add(egui::DragValue::new(di_mm).range(200.0..=6000.0).speed(10.0));
                            ui.end_row();
                            ui.label("外径 Do(mm):");
                            ui.add(egui::DragValue::new(do_mm).range(260.0..=6600.0).speed(10.0));
                            ui.end_row();
                            ui.label("总高 H(mm):");
                            ui.add(egui::DragValue::new(height_mm).range(40.0..=400.0));
                            ui.end_row();
                            ui.label("螺栓数:");
                            ui.add(egui::DragValue::new(bolt_count).range(8..=64));
                            ui.end_row();
                            ui.label("密封面:");
                            ui.text_edit_singleline(facing);
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 160.0), egui::Sense::hover());
                        diagrams::draw_generic_part_diagram(
                            ui.painter(),
                            rect,
                            "带螺栓设备法兰",
                            &[format!("DN{di_mm:.0} PN{pn_mpa:.1} {facing}"), format!("外径 {do_mm:.0} / {bolt_count}孔")],
                        );
                    });
                    if let Some(vf) = std_vf {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("匹配 {}: D={:.0} H={:.0} {}孔", vf.standard, vf.flange_od, vf.total_height_h, vf.bolt_count)).size(11.0).color(theme::ACCENT_DARK));
                            if ui.small_button("按国标填充").clicked() {
                                *do_mm = vf.flange_od;
                                *height_mm = vf.total_height_h;
                                *bolt_count = vf.bolt_count;
                            }
                        });
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            close_clicked = true;
                        }
                        if ui.button("确定").clicked() {
                            let kind = MainComponentKind::EquipmentFlange {
                                inner_diameter_mm: *di_mm,
                                outer_diameter_mm: *do_mm,
                                height_mm: *height_mm,
                                bolt_count: *bolt_count,
                                facing: facing.clone(),
                                pn_mpa: *pn_mpa,
                            };
                            submit_cmd = Some(if let Some(id) = *edit_id {
                                EngineCommand::UpdateMainComponent {
                                    node_id: id,
                                    name: name.clone(),
                                    material: material.clone(),
                                    kind,
                                }
                            } else {
                                EngineCommand::AppendMainComponent {
                                    assembly_index: 0,
                                    name: name.clone(),
                                    material: material.clone(),
                                    kind,
                                    visual: PartVisual::rgb(132, 66, 206),
                                }
                            });
                            close_clicked = true;
                        }
                    });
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
                "法兰人孔 — 参数设置"
            } else {
                "工艺接管 — 参数设置"
            };
            egui::Window::new(title)
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([540.0, 345.0])
                .show(ctx, |ui| {
                    let std_flg = StandardsCatalog::find_flange_20592_wn(*pn_mpa * 10.0, *dn_mm);
                    ui.horizontal(|ui| {
                        Grid::new("noz_form").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                            ui.label("位号:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料:");
                            ui.text_edit_singleline(material);
                            ui.end_row();
                            ui.label("公称直径 DN(mm):");
                            ui.add(egui::DragValue::new(dn_mm).range(25.0..=1200.0).speed(10.0));
                            ui.end_row();
                            ui.label("外伸高度 H(mm):");
                            ui.add(egui::DragValue::new(projection_mm).range(200.0..=4000.0).speed(10.0));
                            ui.end_row();
                            ui.label("轴向距离 (mm):");
                            ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=15000.0).speed(20.0));
                            ui.end_row();
                            ui.label("方位角 (°):");
                            ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            ui.end_row();
                            ui.label("补强圈:");
                            ui.checkbox(has_repad, "自动添加补强圈");
                            ui.end_row();
                        });
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 165.0), egui::Sense::hover());
                        diagrams::draw_generic_part_diagram(
                            ui.painter(),
                            rect,
                            title,
                            &[format!("位号 {name} DN{dn_mm:.0} PN{pn_mpa:.1}"), format!("方位 {angle_deg:.0}° | 外伸 {projection_mm:.0}")],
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
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            close_clicked = true;
                        }
                        let btn_lbl = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                        if ui.button(btn_lbl).clicked() {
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
                            } else {
                                let parent_id = app.engine.current().and_then(|t| {
                                    t.selected_node
                                        .filter(|id| t.doc.find_main(*id).is_some())
                                        .or_else(|| {
                                            t.doc
                                                .assemblies
                                                .first()
                                                .and_then(|a| a.main_chain.first())
                                                .map(|m| m.id)
                                        })
                                });
                                if let Some(pid) = parent_id {
                                    submit_cmd = Some(EngineCommand::AttachToMain {
                                        parent_main_id: pid,
                                        name: name.clone(),
                                        material: material.clone(),
                                        kind,
                                        visual: PartVisual::rgb(46, 198, 92),
                                    });
                                }
                            }
                            close_clicked = true;
                        }
                    });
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
            egui::Window::new("卧式容器鞍座 — NB/T 47065.1")
                .open(&mut keep_open)
                .resizable(false)
                .fixed_size([460.0, 275.0])
                .show(ctx, |ui| {
                    let parent_di = app.suggested_diameter_mm();
                    let angle_u32 = wrap_angle_deg.round() as u32;
                    let std_sad = StandardsCatalog::find_saddle("BI", angle_u32, parent_di.round() as u32)
                        .or_else(|| StandardsCatalog::find_saddle("BII", angle_u32, parent_di.round() as u32))
                        .or_else(|| StandardsCatalog::find_saddle("A", angle_u32, parent_di.round() as u32));
                    Grid::new("sad_form").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
                        ui.label("名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("材料:");
                        ui.text_edit_singleline(material);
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
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("取消").clicked() {
                            close_clicked = true;
                        }
                        let btn_lbl = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
                        if ui.button(btn_lbl).clicked() {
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
                            } else {
                                let parent_id = app.engine.current().and_then(|t| {
                                    t.selected_node
                                        .filter(|id| t.doc.find_main(*id).is_some())
                                        .or_else(|| {
                                            t.doc
                                                .assemblies
                                                .first()
                                                .and_then(|a| a.main_chain.first())
                                                .map(|m| m.id)
                                        })
                                });
                                if let Some(pid) = parent_id {
                                    submit_cmd = Some(EngineCommand::AttachToMain {
                                        parent_main_id: pid,
                                        name: name.clone(),
                                        material: material.clone(),
                                        kind,
                                        visual: PartVisual::rgb(138, 184, 52),
                                    });
                                }
                            }
                            close_clicked = true;
                        }
                    });
                });
        }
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
        ActiveDialog::BatchNozzles { rows, csv_paste } => {
            egui::Window::new("批量管口表编辑与 CSV 一键导入（对齐高惠 4.6 节）")
                .open(&mut keep_open)
                .resizable(true)
                .default_size([690.0, 420.0])
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("表格行编辑（点击确定后一次性挂载至当前选中的主构件）：")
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
                            ui.label("删");
                            ui.end_row();
                            for (i, r) in rows.iter_mut().enumerate() {
                                ui.add(egui::TextEdit::singleline(&mut r.name).desired_width(72.0));
                                ui.add(egui::DragValue::new(&mut r.dn_mm).range(25.0..=1200.0).speed(5.0));
                                ui.add(egui::DragValue::new(&mut r.projection_mm).range(200.0..=5000.0).speed(10.0));
                                ui.add(egui::DragValue::new(&mut r.wall_thickness_mm).range(3.0..=50.0).speed(0.5));
                                ui.add(egui::DragValue::new(&mut r.axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                                ui.add(egui::DragValue::new(&mut r.angle_deg).range(0.0..=360.0).speed(5.0));
                                ui.checkbox(&mut r.has_repad, "");
                                ui.add(egui::DragValue::new(&mut r.pn_mpa).range(0.25..=16.0).speed(0.2));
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
                                projection_mm: 950.0,
                                wall_thickness_mm: 8.0,
                                axial_offset_mm: 400.0 * next_n as f64,
                                angle_deg: 0.0,
                                has_repad: false,
                                pn_mpa: 1.6,
                                is_manhole: false,
                                material: "Q345R".to_string(),
                            });
                        }
                        if ui.small_button("清空表格").clicked() {
                            rows.clear();
                        }
                    });
                    ui.separator();
                    ui.label(
                        RichText::new("从 Excel/CSV 粘贴导入（每行：位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN）：")
                            .size(11.0)
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add(egui::TextEdit::multiline(csv_paste).desired_rows(3).desired_width(ui.available_width()));
                    ui.horizontal(|ui| {
                        if ui.button("解析 CSV 并追加至上表").clicked() {
                            for line in csv_paste.lines() {
                                let parts: Vec<&str> = line
                                    .split([',', '\t', ';'])
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .collect();
                                if parts.len() >= 6 {
                                    let dn = parts[1].parse::<f64>().unwrap_or(100.0);
                                    let proj = parts[2].parse::<f64>().unwrap_or(950.0);
                                    let wt = parts[3].parse::<f64>().unwrap_or(8.0);
                                    let ax = parts[4].parse::<f64>().unwrap_or(500.0);
                                    let ang = parts[5].parse::<f64>().unwrap_or(0.0);
                                    let repad = parts.get(6).is_some_and(|v| *v == "1" || *v == "是" || v.eq_ignore_ascii_case("true"));
                                    let pn = parts.get(7).and_then(|v| v.parse::<f64>().ok()).unwrap_or(1.6);
                                    rows.push(BatchNozzleSpec {
                                        name: parts[0].to_string(),
                                        dn_mm: dn,
                                        projection_mm: proj,
                                        wall_thickness_mm: wt,
                                        axial_offset_mm: ax,
                                        angle_deg: ang,
                                        has_repad: repad,
                                        pn_mpa: pn,
                                        is_manhole: dn >= 450.0,
                                        material: "Q345R".to_string(),
                                    });
                                }
                            }
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button("取消").clicked() {
                                close_clicked = true;
                            }
                            if ui
                                .add(egui::Button::new(RichText::new(format!("批量挂载 ({}个)", rows.len())).color(Color32::WHITE)).fill(theme::ACCENT_BLUE))
                                .clicked()
                            {
                                let parent_id = app.engine.current().and_then(|t| {
                                    t.selected_node
                                        .filter(|id| t.doc.find_main(*id).is_some())
                                        .or_else(|| {
                                            t.doc
                                                .assemblies
                                                .first()
                                                .and_then(|a| a.main_chain.iter().find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. })))
                                                .or_else(|| t.doc.assemblies.first().and_then(|a| a.main_chain.first()))
                                                .map(|m| m.id)
                                        })
                                });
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
                        ui.radio_value(&mut cfg.gradient, true, "渐变（高惠经典）");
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
    }

    if let Some(bg) = apply_bg
        && let Some(tab) = app.engine.current_mut()
    {
        tab.viewport.background = bg;
    }
    if let Some(cmd) = submit_cmd {
        app.engine.dispatch(cmd);
    }
    if keep_open && !close_clicked {
        app.active_dialog = Some(dlg);
    }
}

/// SolidCraft 风格快捷命令搜索面板（按 `S` 呼出，模糊搜索所有注册命令）
pub fn show_command_palette(app: &mut HuyangPvApp, ctx: &Context) {
    if !app.show_palette {
        return;
    }
    let mut triggered: Option<&'static str> = None;
    let mut open = app.show_palette;

    egui::Window::new("快捷命令面板 (按 S 呼出 / Esc 关闭)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, [0.0, 120.0])
        .fixed_size([460.0, 340.0])
        .show(ctx, |ui| {
            let te = ui.add(
                egui::TextEdit::singleline(&mut app.palette_query)
                    .hint_text("输入中文关键词或命令 ID，例如：筒体、封头、万管、报工、快照...")
                    .desired_width(ui.available_width()),
            );
            te.request_focus();

            ui.separator();
            let q = app.palette_query.trim().to_lowercase();
            egui::ScrollArea::vertical().max_height(265.0).show(ui, |ui| {
                for cmd in PvEngine::registered_commands() {
                    if !q.is_empty()
                        && !cmd.title.to_lowercase().contains(&q)
                        && !cmd.id.to_lowercase().contains(&q)
                        && !cmd.category.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    let resp = ui.add_sized(
                        [ui.available_width(), 34.0],
                        egui::Button::new(
                            RichText::new(format!("[{}] {}  —  {}", cmd.category, cmd.title, cmd.id))
                                .size(12.0),
                        )
                        .fill(theme::SURFACE_WHITE),
                    );
                    if resp.clicked() {
                        triggered = Some(cmd.id);
                    }
                }
            });
        });

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        open = false;
    }
    app.show_palette = open;

    if let Some(id) = triggered {
        app.show_palette = false;
        app.trigger_registered_command(id);
    }
}
