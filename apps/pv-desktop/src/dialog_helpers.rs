//! 高惠风格元件弹窗共享助手与补全的 8 大高频主构件/附属件三段式弹窗
//!
//! 对齐 GHPV-2025 说明书 4.1~4.7 节：
//! - 通用材料库快选 (`…`) + 一键引用主壳体材料
//! - 统一底部操作栏（编辑模式「应用」实时刷新 3D 不关闭 / 新建模式「确定并继续」连续布件）
//! - 依附主构件上下文与绝对标高 EL 换算 + 轴向越界提醒
//! - 补齐裙座、垫片(含径向扩大)、固定管板(毛重/净重)、平盖、立式耳座、外加强圈、塔器/卧式平台、直梯/盘梯 8 个专属弹窗

use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Grid, Margin, RichText, Stroke, Ui, Vec2};
use pv_engine::EngineCommand;
use pv_model::{
    AttachmentKind, MainComponentKind, NodeId, PartVisual, is_skirt_nested_bottom_head,
};
use pv_standards::{
    EAR_LUG_SUPPORT_STANDARDS, GASKET_STANDARDS, StandardsCatalog, find_gasket_standard,
};
use pv_ui_kit::{diagrams, theme};

/// 弹窗底部操作结果
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DialogAction {
    None,
    Cancel,
    /// 编辑模式：立即派发更新命令刷新 3D，但不关闭弹窗
    ApplyKeepOpen,
    /// 新建模式：立即派发新增命令并自动递增位号/位置，保持弹窗连续添加
    ConfirmAndContinue,
    /// 提交并关闭弹窗
    ConfirmClose,
}

/// 常用 GB/T 150 / NB/T 47008 / GB/T 24511 压力容器材料快选条目
const QUICK_MATERIALS: &[(&str, &str)] = &[
    ("Q345R", "低合金容器板 (GB/T 713)"),
    ("Q245R", "碳钢容器板 (GB/T 713)"),
    ("16MnDR", "低温容器板 -40℃"),
    ("Q370R", "高强球罐板"),
    ("S30408", "304 不锈钢 (GB/T 24511)"),
    ("S31603", "316L 耐蚀不锈钢"),
    ("S32168", "321 稳定化不锈钢"),
    ("16MnII", "II 级锻件 (法兰/接管)"),
    ("16MnIII", "III 级锻件 (管板/高压)"),
    ("20#", "承压无缝钢管 (GB/T 9948)"),
    ("Q235B", "非受压结构钢 (支座/梯台)"),
    ("Q345R+S31603", "不锈钢爆炸复合板"),
];

/// 高惠风格材料输入框 + `…` 材料库快选菜单 + 一键同主壳体（对齐 GHPV 4.1 & 4.2 注 1）
pub fn material_picker_ui(
    ui: &mut Ui,
    id_salt: &str,
    material: &mut String,
    shell_mat: Option<&str>,
    width: f32,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.add(egui::TextEdit::singleline(material).desired_width(width));
        ui.menu_button("…", |ui| {
            ui.set_min_width(210.0);
            ui.label(
                RichText::new("GB/T 150 常用材料快选")
                    .size(11.0)
                    .strong()
                    .color(theme::ACCENT_DARK),
            );
            if let Some(sm) = shell_mat
                && !sm.is_empty()
                && ui.button(format!("★ 一键同主壳体 ({sm})")).clicked()
            {
                *material = sm.to_string();
                ui.close();
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt(id_salt)
                .max_height(210.0)
                .show(ui, |ui| {
                    for (grade, desc) in QUICK_MATERIALS {
                        if ui
                            .selectable_label(
                                material.eq_ignore_ascii_case(grade),
                                format!("{grade}  —  {desc}"),
                            )
                            .clicked()
                        {
                            *material = (*grade).to_string();
                            ui.close();
                        }
                    }
                });
        })
        .response
        .on_hover_text("从 GB/T 150 材料库快速选材或同步主壳体材料");
    });
}

/// 弹窗统一底部按钮栏：支持「应用（实时预览）」与「确定并继续」
pub fn dialog_footer_ui(
    ui: &mut Ui,
    is_edit: bool,
    allow_continue: bool,
    confirm_label: &str,
) -> DialogAction {
    let mut action = DialogAction::None;
    ui.add_space(6.0);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        if ui.button("取消").on_hover_text("关闭弹窗 (Esc)").clicked() {
            action = DialogAction::Cancel;
        }
        if ui
            .add(
                egui::Button::new(RichText::new(confirm_label).color(Color32::WHITE))
                    .fill(theme::ACCENT_BLUE),
            )
            .clicked()
        {
            action = DialogAction::ConfirmClose;
        }
        if is_edit {
            if ui
                .button("应用")
                .on_hover_text("立即更新 3D 模型并保持弹窗打开，便于继续微调")
                .clicked()
            {
                action = DialogAction::ApplyKeepOpen;
            }
        } else if allow_continue
            && ui
                .button("确定并继续")
                .on_hover_text("挂载当前元件并保持弹窗打开，自动递增位号/位置")
                .clicked()
        {
            action = DialogAction::ConfirmAndContinue;
        }
    });
    action
}

/// 获取当前文档的设备主材预设（借鉴 VCAD `mainmt`）
#[must_use]
pub fn active_material_preset(app: &PvStudioApp) -> pv_model::MaterialPreset {
    app.engine
        .current()
        .map(|t| t.doc.meta.material_preset.clone())
        .unwrap_or_default()
}

/// 获取当前设备主壳体材料牌号（优先取设备主材预设，否则取第一个筒体材料）
#[must_use]
pub fn primary_shell_material(app: &PvStudioApp) -> Option<String> {
    let tab = app.engine.current()?;
    if !tab.doc.meta.material_preset.shell_plate.trim().is_empty() {
        return Some(tab.doc.meta.material_preset.shell_plate.clone());
    }
    tab.doc
        .assemblies
        .first()
        .and_then(|ap| {
            ap.main_chain
                .iter()
                .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
                .or_else(|| ap.main_chain.first())
        })
        .map(|m| m.material.clone())
}

/// 按 GB/T 150.2-2024 厚度分组与温度线性插值查询受压钢材许用应力、弹模与负偏差（与强度计算书共用单一真源）
#[must_use]
pub fn exact_gb150_material(
    material: &str,
    thickness_mm: f64,
    temp_c: f64,
) -> pv_engine::MaterialPropertyQueryResult {
    pv_engine::lookup_gb150_material(material, thickness_mm, temp_c)
}

/// 目标依附主构件的上下文信息（用于附属件弹窗实时换算绝对标高 EL 与越界预警）
#[derive(Debug, Clone)]
pub struct ParentMountContext {
    pub parent_id: NodeId,
    pub parent_name: String,
    pub parent_di_mm: f64,
    pub parent_length_mm: f64,
    pub start_el_mm: f64,
}

/// 解析当前目标主构件的定位上下文（编辑附属件时优先解析其真实父主构件）
#[must_use]
pub fn resolve_parent_context(
    app: &PvStudioApp,
    editing_attachment_id: Option<NodeId>,
) -> Option<ParentMountContext> {
    let tab = app.engine.current()?;

    // 1. 确定目标主构件 ID
    let target_main_id = if let Some(att_id) = editing_attachment_id {
        tab.doc
            .assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .find(|m| m.attachments.iter().any(|a| a.id == att_id))
            .map(|m| m.id)
    } else {
        None
    }
    .or_else(|| tab.selected_node.filter(|id| tab.doc.find_main(*id).is_some()))
    .or_else(|| {
        tab.doc
            .assemblies
            .first()
            .and_then(|a| {
                a.main_chain
                    .iter()
                    .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
                    .or_else(|| a.main_chain.first())
            })
            .map(|m| m.id)
    })?;

    // 2. 累加该装配点沿主轴的起始标高（严格处理裙座搭接下封头零增量规则）
    for ap in &tab.doc.assemblies {
        let mut cursor_mm = 0.0_f64;
        for (idx, mc) in ap.main_chain.iter().enumerate() {
            let prev = idx.checked_sub(1).and_then(|p| ap.main_chain.get(p));
            let is_nested = is_skirt_nested_bottom_head(prev, mc);
            let adv = if is_nested {
                0.0
            } else {
                mc.kind.axial_advance_mm()
            };
            if mc.id == target_main_id {
                return Some(ParentMountContext {
                    parent_id: mc.id,
                    parent_name: mc.name.clone(),
                    parent_di_mm: mc.kind.end_diameter_mm(),
                    parent_length_mm: mc.kind.axial_advance_mm(),
                    start_el_mm: cursor_mm,
                });
            }
            cursor_mm += adv;
        }
    }
    None
}

/// 在弹窗中渲染父主构件与绝对标高 EL 换算条（含越界橙色预警）
pub fn render_parent_el_banner(
    ui: &mut Ui,
    ctx_opt: Option<&ParentMountContext>,
    axial_offset_mm: f64,
) {
    let Some(pctx) = ctx_opt else {
        return;
    };
    let abs_el = pctx.start_el_mm + axial_offset_mm;
    let out_of_range = pctx.parent_length_mm > 1.0 && axial_offset_mm > pctx.parent_length_mm;
    let (bg, border, text_col, warn) = if out_of_range {
        (
            Color32::from_rgb(255, 244, 232),
            Color32::from_rgb(218, 128, 36),
            Color32::from_rgb(176, 86, 12),
            format!(
                " ⚠ 超出父件长度 ({:.0}mm)",
                pctx.parent_length_mm
            ),
        )
    } else {
        (
            theme::SURFACE_TOP,
            theme::BORDER_LIGHT,
            theme::TEXT_SECONDARY,
            String::new(),
        )
    };
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(0.8, border))
        .corner_radius(CornerRadius::same(4))
        .inner_margin(Margin::symmetric(8, 4))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!(
                    "依附：{} (Di={:.0}, L={:.0})  |  绝对标高 EL = {:.0} + {:.0} = {:.0} mm{warn}",
                    pctx.parent_name,
                    pctx.parent_di_mm,
                    pctx.parent_length_mm,
                    pctx.start_el_mm,
                    axial_offset_mm,
                    abs_el,
                ))
                .size(10.8)
                .color(text_col),
            );
        });
}

/// 自动递增管口/元件位号（如 `N1` -> `N2`，`M1` -> `M2`，`N3(进料)` -> `N4`）
#[must_use]
pub fn next_incremented_tag(current: &str) -> String {
    let trimmed = current.trim();
    let core = trimmed.split('(').next().unwrap_or(trimmed).trim();
    let prefix_len = core
        .find(|c: char| c.is_ascii_digit())
        .unwrap_or(core.len());
    let prefix = if prefix_len == 0 {
        "N"
    } else {
        &core[..prefix_len]
    };
    let num: u32 = core[prefix_len..].parse().unwrap_or(0);
    format!("{prefix}{}", num + 1)
}

/// 扫描当前文档已有接管/人孔位号，自动推荐下一个不重复的位号（`N1..` 或 `M1..`）
#[must_use]
pub fn suggest_next_nozzle_tag(app: &PvStudioApp, is_manhole: bool) -> String {
    let prefix = if is_manhole { "M" } else { "N" };
    let mut max_n = 0_u32;
    if let Some(tab) = app.engine.current() {
        for ap in &tab.doc.assemblies {
            for mc in &ap.main_chain {
                for att in &mc.attachments {
                    let core = att.name.split('(').next().unwrap_or(&att.name).trim();
                    if let Some(rest) = core.strip_prefix(prefix)
                        && let Ok(n) = rest.parse::<u32>()
                    {
                        max_n = max_n.max(n);
                    }
                }
            }
        }
    }
    format!("{prefix}{}", max_n + 1)
}

/// 1. 塔器裙座参数弹窗（对齐高惠 4.4a：圆筒形/圆锥形裙座、搭接下封头、基础环与地脚螺栓）
#[allow(clippy::too_many_arguments)]
pub fn show_skirt_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    top_diameter_mm: &mut f64,
    bottom_diameter_mm: &mut f64,
    thickness_mm: &mut f64,
    height_mm: &mut f64,
    overlap_bottom_head: &mut bool,
    base_ring_od_mm: &mut f64,
    base_ring_thickness_mm: &mut f64,
    anchor_bolt_count: &mut u32,
    anchor_bolt_size: &mut String,
    anchor_bolt_circle_mm: &mut f64,
) -> (DialogAction, Option<EngineCommand>) {
    let mut action = DialogAction::None;
    egui::Window::new("塔器裙座 — NB/T 47041-2014 《塔式容器》")
        .open(keep_open)
        .resizable(false)
        .fixed_size([620.0, 405.0])
        .show(ctx, |ui| {
            let is_conical = (*bottom_diameter_mm - *top_diameter_mm).abs() > 1.0;
            let mean_d = 0.5 * (*top_diameter_mm + *bottom_diameter_mm);
            let slant = (*height_mm).hypot(0.5 * (*bottom_diameter_mm - *top_diameter_mm));
            let shell_mass = std::f64::consts::PI
                * (mean_d / 1000.0)
                * (slant / 1000.0)
                * (*thickness_mm / 1000.0)
                * 7850.0;
            let ring_id = (*bottom_diameter_mm - 200.0).max(200.0);
            let ring_area = std::f64::consts::FRAC_PI_4
                * ((*base_ring_od_mm / 1000.0).powi(2) - (ring_id / 1000.0).powi(2)).max(0.0);
            let ring_mass = ring_area * (*base_ring_thickness_mm / 1000.0) * 7850.0;
            let total_mass = shell_mass + ring_mass;

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(315.0);
                    Grid::new("skirt_form")
                        .num_columns(2)
                        .spacing([8.0, 5.0])
                        .show(ui, |ui| {
                            ui.label("裙座型式:");
                            ui.horizontal(|ui| {
                                if ui.selectable_label(!is_conical, "圆筒形裙座").clicked() {
                                    *bottom_diameter_mm = *top_diameter_mm;
                                }
                                if ui.selectable_label(is_conical, "圆锥形裙座").clicked()
                                    && !is_conical
                                {
                                    *bottom_diameter_mm = *top_diameter_mm + 200.0;
                                    *base_ring_od_mm = (*bottom_diameter_mm + 260.0).max(*base_ring_od_mm);
                                    *anchor_bolt_circle_mm = (*bottom_diameter_mm + 140.0).max(*anchor_bolt_circle_mm);
                                }
                            });
                            ui.end_row();
                            ui.label("元件名称:");
                            ui.text_edit_singleline(name);
                            ui.end_row();
                            ui.label("材料牌号:");
                            material_picker_ui(ui, "skirt_mat", material, shell_mat, 145.0);
                            ui.end_row();
                            ui.label("顶径 / 底径(mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(top_diameter_mm).range(400.0..=10000.0).speed(10.0));
                                ui.label("/");
                                ui.add(egui::DragValue::new(bottom_diameter_mm).range(400.0..=12000.0).speed(10.0));
                            });
                            ui.end_row();
                            ui.label("壁厚 / 高度(mm):");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(thickness_mm).range(6.0..=60.0).speed(0.5));
                                ui.label("H:");
                                ui.add(egui::DragValue::new(height_mm).range(400.0..=10000.0).speed(50.0));
                            });
                            ui.end_row();
                            ui.label("与下封头连接:");
                            ui.checkbox(overlap_bottom_head, "套入搭接焊（切线位于裙座顶）");
                            ui.end_row();
                            ui.label("基础环 OD / 厚:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(base_ring_od_mm).range(0.0..=13000.0).speed(10.0));
                                ui.label("δ:");
                                ui.add(egui::DragValue::new(base_ring_thickness_mm).range(0.0..=80.0).speed(1.0));
                            });
                            ui.end_row();
                            ui.label("地脚螺栓 / BCD:");
                            ui.horizontal(|ui| {
                                ui.add(egui::DragValue::new(anchor_bolt_count).range(0..=64));
                                ui.add(egui::TextEdit::singleline(anchor_bolt_size).desired_width(44.0));
                                ui.label("BCD:");
                                ui.add(egui::DragValue::new(anchor_bolt_circle_mm).range(0.0..=13000.0).speed(10.0));
                            });
                            ui.end_row();
                        });
                });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(265.0, 215.0), egui::Sense::hover());
                let lines = vec![
                    format!("型式: {}", if is_conical { "圆锥形裙座" } else { "圆筒形裙座" }),
                    format!("顶径 Φ{top_diameter_mm:.0} / 底径 Φ{bottom_diameter_mm:.0}"),
                    format!("壁厚 δ={thickness_mm:.0}mm  高 H={height_mm:.0}mm"),
                    format!("基础环 OD={base_ring_od_mm:.0}×{base_ring_thickness_mm:.0}"),
                    format!("地脚螺栓: {anchor_bolt_count}-{anchor_bolt_size} BCD={anchor_bolt_circle_mm:.0}"),
                ];
                diagrams::draw_generic_part_diagram(ui.painter(), rect, "塔器裙座示意图", &lines);
            });

            ui.add_space(6.0);
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!("裙座壳体重: {shell_mass:.1} kg"));
                        ui.separator();
                        ui.label(format!("基础环估算: {ring_mass:.1} kg"));
                        ui.separator();
                        ui.label(
                            RichText::new(format!("合计净重: {total_mass:.1} kg"))
                                .strong()
                                .color(theme::ACCENT_DARK),
                        );
                    });
                });

            action = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
        });

    let cmd = matches!(action, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose).then(|| {
        let kind = MainComponentKind::Skirt {
            top_diameter_mm: *top_diameter_mm,
            bottom_diameter_mm: *bottom_diameter_mm,
            thickness_mm: *thickness_mm,
            height_mm: *height_mm,
            overlap_bottom_head: *overlap_bottom_head,
            base_ring_od_mm: *base_ring_od_mm,
            base_ring_thickness_mm: *base_ring_thickness_mm,
            anchor_bolt_count: *anchor_bolt_count,
            anchor_bolt_size: anchor_bolt_size.clone(),
            anchor_bolt_circle_mm: *anchor_bolt_circle_mm,
        };
        if let Some(id) = edit_id {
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
                visual: PartVisual::rgb(112, 148, 186),
            }
        }
    });
    (action, cmd)
}

/// 2. 垫片参数弹窗（对齐高惠 4.3e：支持「径向扩大」快速适配非标法兰）
#[allow(clippy::too_many_arguments)]
pub fn show_gasket_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    inner_diameter_mm: &mut f64,
    outer_diameter_mm: &mut f64,
    thickness_mm: &mut f64,
    radial_expand_mm: &mut f64,
) -> (DialogAction, Option<EngineCommand>) {
    let mut action = DialogAction::None;
    egui::Window::new("法兰垫片 — HG/T 20610 / HG/T 20606 / NB/T 47024~47026（标准选型+径向扩大）")
        .open(keep_open)
        .resizable(false)
        .fixed_size([600.0, 365.0])
        .show(ctx, |ui| {
            let is_spiral = material.contains("缠绕");
            let std_gasket = find_gasket_standard(inner_diameter_mm.round() as u32, is_spiral);
            let area_m2 = std::f64::consts::FRAC_PI_4
                * ((*outer_diameter_mm / 1000.0).powi(2) - (*inner_diameter_mm / 1000.0).powi(2))
                    .max(0.0);
            let width_mm = (*outer_diameter_mm - *inner_diameter_mm) * 0.5;
            ui.horizontal(|ui| {
                Grid::new("gasket_form")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("标准垫片快选:");
                        egui::ComboBox::from_id_salt("gasket_std_picker")
                            .selected_text(
                                std_gasket
                                    .map(|g| format!("{} DN{} (PN{})", g.standard, g.dn_mm, g.pn_bar))
                                    .unwrap_or_else(|| "选择标准垫片规格".to_string()),
                            )
                            .width(215.0)
                            .show_ui(ui, |ui| {
                                for g in GASKET_STANDARDS {
                                    let lbl = format!(
                                        "{} DN{} PN{} — {} ({:.0}/{:.0}×{:.1})",
                                        g.standard,
                                        g.dn_mm,
                                        g.pn_bar,
                                        if g.is_spiral_wound { "缠绕垫" } else { "非金属平垫" },
                                        g.inner_dia_mm,
                                        g.outer_ring_od_mm,
                                        g.thickness_mm,
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = g.inner_dia_mm;
                                        *outer_diameter_mm = g.outer_ring_od_mm;
                                        *thickness_mm = g.thickness_mm;
                                        *material = if g.is_spiral_wound {
                                            "金属缠绕垫".to_string()
                                        } else {
                                            "柔性石墨复合垫".to_string()
                                        };
                                    }
                                }
                            });
                        ui.end_row();
                        ui.label("垫片材质:");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(material).desired_width(120.0));
                            ui.menu_button("…", |ui| {
                                for m in ["金属缠绕垫", "PTFE包覆垫", "柔性石墨复合垫", "金属齿形垫", "石棉橡胶垫"] {
                                    if ui.button(m).clicked() {
                                        *material = m.to_string();
                                        ui.close();
                                    }
                                }
                            });
                        });
                        ui.end_row();
                        ui.label("内径 Di (mm):");
                        ui.add(egui::DragValue::new(inner_diameter_mm).range(20.0..=8000.0).speed(5.0));
                        ui.end_row();
                        ui.label("外径 Do (mm):");
                        ui.add(egui::DragValue::new(outer_diameter_mm).range(40.0..=8500.0).speed(5.0));
                        ui.end_row();
                        ui.label("厚度 δ (mm):");
                        ui.add(egui::DragValue::new(thickness_mm).range(1.5..=25.0).speed(0.5));
                        ui.end_row();
                        ui.label("径向扩大 ΔD:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(radial_expand_mm).range(-200.0..=500.0).speed(2.0));
                            if ui.small_button("应用扩径").on_hover_text("内外径同时增减 ΔD（非标扩径）").clicked() {
                                *inner_diameter_mm = (*inner_diameter_mm + *radial_expand_mm).max(20.0);
                                *outer_diameter_mm = (*outer_diameter_mm + *radial_expand_mm).max(*inner_diameter_mm + 10.0);
                                *radial_expand_mm = 0.0;
                            }
                        });
                        ui.end_row();
                    });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 185.0), egui::Sense::hover());
                let lines = vec![
                    format!("材质: {material}"),
                    format!("内径 Di = {inner_diameter_mm:.0} mm"),
                    format!("外径 Do = {outer_diameter_mm:.0} mm"),
                    format!("单边宽 b = {width_mm:.1} mm"),
                    format!("厚度 δ = {thickness_mm:.1} mm"),
                ];
                diagrams::draw_generic_part_diagram(ui.painter(), rect, "密封垫片参数", &lines);
            });
            if let Some(g) = std_gasket {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "✓ 推荐 {} {}: DN{} PN{} d1={:.0} d2={:.0} d4={:.0} δ={:.1} ({:.2}kg)",
                            g.standard,
                            g.gasket_type,
                            g.dn_mm,
                            g.pn_bar,
                            g.inner_dia_mm,
                            g.sealing_od_mm,
                            g.outer_ring_od_mm,
                            g.thickness_mm,
                            g.mass_kg,
                        ))
                        .size(10.8)
                        .color(theme::WORKSHOP_GREEN),
                    );
                    if ui.small_button("按标准同步").clicked() {
                        *inner_diameter_mm = g.inner_dia_mm;
                        *outer_diameter_mm = g.outer_ring_od_mm;
                        *thickness_mm = g.thickness_mm;
                    }
                });
            }
            ui.label(
                RichText::new(format!(
                    "密封环面积: {area_m2:.4} m² | 单边宽度: {width_mm:.1} mm"
                ))
                .size(11.0)
                .color(theme::ACCENT_DARK),
            );
            action = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
        });

    let cmd = matches!(action, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose).then(|| {
        let kind = MainComponentKind::Gasket {
            inner_diameter_mm: *inner_diameter_mm,
            outer_diameter_mm: (*outer_diameter_mm).max(*inner_diameter_mm + 10.0),
            thickness_mm: *thickness_mm,
        };
        if let Some(id) = edit_id {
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
                visual: PartVisual::rgb(228, 76, 112),
            }
        }
    });
    (action, cmd)
}

/// 3. 固定管板参数弹窗（对齐高惠 4.5a：同时显示未开孔实心毛重与开孔后净重）
#[allow(clippy::too_many_arguments)]
pub fn show_tubesheet_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    outer_diameter_mm: &mut f64,
    thickness_mm: &mut f64,
    tube_od_mm: &mut f64,
    tube_pitch_mm: &mut f64,
    hole_count: &mut u32,
) -> (DialogAction, Option<EngineCommand>) {
    let mut action = DialogAction::None;
    egui::Window::new("固定管板 — GB/T 151-2014 《热交换器》")
        .open(keep_open)
        .resizable(false)
        .fixed_size([565.0, 325.0])
        .show(ctx, |ui| {
            let gross_area = std::f64::consts::FRAC_PI_4 * (*outer_diameter_mm / 1000.0).powi(2);
            let hole_area = f64::from(*hole_count)
                * std::f64::consts::FRAC_PI_4
                * ((*tube_od_mm + 0.4) / 1000.0).powi(2);
            let gross_kg = gross_area * (*thickness_mm / 1000.0) * 7850.0;
            let net_kg = (gross_area - hole_area).max(0.0) * (*thickness_mm / 1000.0) * 7850.0;
            let min_bridge = (*tube_pitch_mm - *tube_od_mm).max(0.0);

            ui.horizontal(|ui| {
                Grid::new("ts_form")
                    .num_columns(2)
                    .spacing([8.0, 5.0])
                    .show(ui, |ui| {
                        ui.label("名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("锻件材料:");
                        material_picker_ui(ui, "ts_mat", material, shell_mat, 120.0);
                        ui.end_row();
                        ui.label("管板外径 D(mm):");
                        ui.add(egui::DragValue::new(outer_diameter_mm).range(250.0..=6000.0).speed(10.0));
                        ui.end_row();
                        ui.label("管板厚度 δ(mm):");
                        ui.add(egui::DragValue::new(thickness_mm).range(16.0..=400.0).speed(2.0));
                        ui.end_row();
                        ui.label("管外径 / 管心距:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(tube_od_mm).range(10.0..=60.0).speed(1.0));
                            ui.label("/");
                            ui.add(egui::DragValue::new(tube_pitch_mm).range(14.0..=90.0).speed(1.0));
                        });
                        ui.end_row();
                        ui.label("钻孔数量 (孔):");
                        ui.add(egui::DragValue::new(hole_count).range(0..=30000).speed(10.0));
                        ui.end_row();
                    });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(235.0, 175.0), egui::Sense::hover());
                let lines = vec![
                    format!("管板 Φ{outer_diameter_mm:.0} × δ{thickness_mm:.0}"),
                    format!("换热管 Φ{tube_od_mm:.0}  管心距 P={tube_pitch_mm:.0}"),
                    format!("最小管桥宽: {min_bridge:.1} mm"),
                    format!("钻孔数: {hole_count} 孔"),
                    format!("开孔削弱率: {:.1}%", if gross_area > 0.0 { (hole_area / gross_area) * 100.0 } else { 0.0 }),
                ];
                diagrams::draw_generic_part_diagram(ui.painter(), rect, "固定管板示意图", &lines);
            });

            ui.add_space(6.0);
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!("实心毛重(未开孔): {gross_kg:.1} kg"));
                        ui.separator();
                        ui.label(
                            RichText::new(format!("开孔净重: {net_kg:.1} kg"))
                                .strong()
                                .color(theme::ACCENT_DARK),
                        );
                        ui.separator();
                        ui.label(format!("管桥宽: {min_bridge:.1} mm"));
                    });
                });
            action = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
        });

    let cmd = matches!(action, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose).then(|| {
        let kind = MainComponentKind::Tubesheet {
            outer_diameter_mm: *outer_diameter_mm,
            thickness_mm: *thickness_mm,
            tube_od_mm: *tube_od_mm,
            tube_pitch_mm: *tube_pitch_mm,
            hole_count: *hole_count,
        };
        if let Some(id) = edit_id {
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
                visual: PartVisual::rgb(212, 54, 98),
            }
        }
    });
    (action, cmd)
}

/// 4. 平盖封头参数弹窗
#[allow(clippy::too_many_arguments)]
pub fn show_flat_cover_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    outer_diameter_mm: &mut f64,
    thickness_mm: &mut f64,
) -> (DialogAction, Option<EngineCommand>) {
    let mut action = DialogAction::None;
    egui::Window::new("平盖封头 — GB/T 150.3-2024")
        .open(keep_open)
        .resizable(false)
        .fixed_size([520.0, 295.0])
        .show(ctx, |ui| {
            let mass_kg = std::f64::consts::FRAC_PI_4
                * (*outer_diameter_mm / 1000.0).powi(2)
                * (*thickness_mm / 1000.0)
                * 7850.0;
            // GB/T 150.3-2024 第 7 章非受弯平盖参考厚度（按 1.6 MPa / [σ]=170 MPa 基准速算，K=0.25 焊接平盖，K=0.30 螺栓平盖）
            let ref_dc = (*outer_diameter_mm * 0.90).max(100.0);
            let ref_t_weld = ref_dc * (0.25 * 1.6 / 170.0_f64).sqrt();
            let ref_t_bolt = ref_dc * (0.30 * 1.6 / 170.0_f64).sqrt();
            Grid::new("fc_form")
                .num_columns(2)
                .spacing([8.0, 6.0])
                .show(ui, |ui| {
                    ui.label("名称:");
                    ui.text_edit_singleline(name);
                    ui.end_row();
                    ui.label("材料:");
                    material_picker_ui(ui, "fc_mat", material, shell_mat, 140.0);
                    ui.end_row();
                    ui.label("外径 Do (mm):");
                    ui.horizontal_wrapped(|ui| {
                        ui.add(egui::DragValue::new(outer_diameter_mm).range(150.0..=6000.0).speed(10.0));
                        for d in [400.0, 600.0, 800.0, 1000.0, 1200.0] {
                            if ui.selectable_label((*outer_diameter_mm - d).abs() < 1.0, format!("{d:.0}")).clicked() {
                                *outer_diameter_mm = d;
                            }
                        }
                    });
                    ui.end_row();
                    ui.label("厚度 δn (mm):");
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(thickness_mm).range(8.0..=300.0).speed(1.0));
                        if ui.small_button(format!("按焊接K=0.25({:.0})", ref_t_weld.ceil())).clicked() {
                            *thickness_mm = (ref_t_weld + 2.0).ceil();
                        }
                        if ui.small_button(format!("按螺栓K=0.30({:.0})", ref_t_bolt.ceil())).clicked() {
                            *thickness_mm = (ref_t_bolt + 2.0).ceil();
                        }
                    });
                    ui.end_row();
                });
            ui.add_space(6.0);
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(format!("理论单重: {mass_kg:.1} kg | 展开面积: {:.2} m²", std::f64::consts::FRAC_PI_4 * (*outer_diameter_mm / 1000.0).powi(2)))
                            .strong()
                            .color(theme::ACCENT_DARK),
                    );
                    ui.label(
                        RichText::new(format!("GB/T 150.3 参考计厚（1.6MPa/[σ]=170）：焊接平盖(K=0.25) ≥ {ref_t_weld:.1} mm | 螺栓平盖(K=0.30) ≥ {ref_t_bolt:.1} mm"))
                            .size(10.5)
                            .color(theme::TEXT_SECONDARY),
                    );
                });
            action = dialog_footer_ui(ui, edit_id.is_some(), false, "确定");
        });

    let cmd = matches!(action, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose).then(|| {
        let kind = MainComponentKind::FlatCover {
            outer_diameter_mm: *outer_diameter_mm,
            thickness_mm: *thickness_mm,
        };
        if let Some(id) = edit_id {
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
                visual: PartVisual::rgb(138, 158, 186),
            }
        }
    });
    (action, cmd)
}

/// 5. 立式耳座参数弹窗（NB/T 47065.3-2018 查表 + 标高换算 + 长圆孔防热胀）
#[allow(clippy::too_many_arguments)]
pub fn show_support_lug_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    parent_ctx: Option<&ParentMountContext>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    axial_offset_mm: &mut f64,
    count: &mut u32,
    start_angle_deg: &mut f64,
    slotted_hole: &mut bool,
) -> (DialogAction, Option<EngineCommand>) {
    let mut action = DialogAction::None;
    egui::Window::new("立式耳式支座 — NB/T 47065.3-2018 《容器支座 第3部分：耳式支座》")
        .open(keep_open)
        .resizable(false)
        .fixed_size([605.0, 365.0])
        .show(ctx, |ui| {
            render_parent_el_banner(ui, parent_ctx, *axial_offset_mm);
            ui.add_space(4.0);
            let selected_ear = EAR_LUG_SUPPORT_STANDARDS
                .iter()
                .find(|r| name.contains(r.model_code))
                .or_else(|| StandardsCatalog::find_ear_lug_support(40.0));
            ui.horizontal(|ui| {
                Grid::new("lug_form")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("标准型号选型:");
                        egui::ComboBox::from_id_salt("ear_lug_std_cb")
                            .selected_text(
                                selected_ear
                                    .map(|e| format!("{} ({:.0}kN / {})", e.model_code, e.max_load_kn, e.anchor_bolt))
                                    .unwrap_or_else(|| "选择 NB/T 47065.3 型号".to_string()),
                            )
                            .width(205.0)
                            .show_ui(ui, |ui| {
                                for e in EAR_LUG_SUPPORT_STANDARDS {
                                    let is_cur = selected_ear.is_some_and(|s| s.model_code == e.model_code);
                                    let lbl = format!(
                                        "{} — 许用 {:.0}kN | {:.0}×{:.0} H={:.0} {} ({:.1}kg)",
                                        e.model_code,
                                        e.max_load_kn,
                                        e.base_width_mm,
                                        e.base_length_mm,
                                        e.height_mm,
                                        e.anchor_bolt,
                                        e.unit_weight_kg,
                                    );
                                    if ui.selectable_label(is_cur, lbl).clicked() {
                                        *name = format!("耳式支座 {}", e.model_code);
                                    }
                                }
                            });
                        ui.end_row();
                        ui.label("名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("材料:");
                        material_picker_ui(ui, "lug_mat", material, shell_mat, 120.0);
                        ui.end_row();
                        ui.label("耳座数量:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(count).range(2..=8));
                            for n in [2_u32, 4] {
                                if ui.small_button(format!("×{n}")).clicked() {
                                    *count = n;
                                }
                            }
                        });
                        ui.end_row();
                        ui.label("轴向高度(mm):");
                        ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=20000.0).speed(20.0));
                        ui.end_row();
                        ui.label("起始方位角(°):");
                        ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                        ui.end_row();
                        ui.label("地脚螺栓孔:");
                        ui.checkbox(slotted_hole, "采用长圆孔（防热膨胀卡死）");
                        ui.end_row();
                    });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(225.0, 185.0), egui::Sense::hover());
                let mut lines = vec![
                    format!("数量: ×{count} 均布"),
                    format!("起始角: {start_angle_deg:.0}°"),
                    format!("轴向安装: {axial_offset_mm:.0} mm"),
                    format!("孔型: {}", if *slotted_hole { "长圆孔" } else { "标准圆孔" }),
                ];
                if let Some(ear) = selected_ear {
                    lines.push(format!("型号: {} ({:.0}kN)", ear.model_code, ear.max_load_kn));
                }
                diagrams::draw_generic_part_diagram(ui.painter(), rect, "NB/T 47065.3 耳座", &lines);
            });
            if let Some(ear) = selected_ear {
                let total_kg = ear.unit_weight_kg * f64::from(*count);
                let total_kn = ear.max_load_kn * f64::from(*count);
                ui.label(
                    RichText::new(format!(
                        "✓ {} {}：单耳 {:.0}kN（总许用 {:.0}kN）| 底板 {:.0}×{:.0} | 高 {:.0} | 螺栓 {} | 单重 {:.1}kg（总重 {:.1}kg）",
                        ear.full_standard(),
                        ear.model_code,
                        ear.max_load_kn,
                        total_kn,
                        ear.base_width_mm,
                        ear.base_length_mm,
                        ear.height_mm,
                        ear.anchor_bolt,
                        ear.unit_weight_kg,
                        total_kg,
                    ))
                    .size(10.8)
                    .color(theme::ACCENT_DARK),
                );
            }
            if let Some(rr) = pv_standards::find_rigid_ring_support(
                parent_ctx.map(|p| p.parent_di_mm.round() as u32).unwrap_or(1400),
            ) {
                ui.label(
                    RichText::new(format!(
                        "薄壁/大载荷替代参考 ({} 刚性环支座 DN{})：许用 {:.0}kN | 环宽 {:.0}×厚 {:.0}×高 {:.0} | 螺栓 {} | 重 {:.0}kg",
                        rr.standard,
                        rr.dn_mm,
                        rr.max_load_kn,
                        rr.ring_width_b_mm,
                        rr.ring_thk_mm,
                        rr.ring_height_h_mm,
                        rr.anchor_bolt,
                        rr.mass_kg,
                    ))
                    .size(10.2)
                    .color(theme::TEXT_SECONDARY),
                );
            }
            let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
            action = dialog_footer_ui(ui, edit_id.is_some(), false, btn);
        });

    let cmd = matches!(action, DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose)
        .then(|| {
            let kind = AttachmentKind::SupportLug {
                axial_offset_mm: *axial_offset_mm,
                count: *count,
                start_angle_deg: *start_angle_deg,
                slotted_hole: *slotted_hole,
            };
            if let Some(id) = edit_id {
                Some(EngineCommand::UpdateAttachment {
                    node_id: id,
                    name: name.clone(),
                    material: material.clone(),
                    kind,
                })
            } else {
                parent_ctx.map(|p| EngineCommand::AttachToMain {
                    parent_main_id: p.parent_id,
                    name: name.clone(),
                    material: material.clone(),
                    kind,
                    visual: PartVisual::rgb(166, 186, 56),
                })
            }
        })
        .flatten();
    (action, cmd)
}

/// 6. 外压加强圈参数弹窗（GB/T 150.3 外压稳定性）
#[allow(clippy::too_many_arguments)]
pub fn show_stiffening_ring_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    parent_ctx: Option<&ParentMountContext>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    axial_offset_mm: &mut f64,
    height_mm: &mut f64,
    thickness_mm: &mut f64,
) -> (DialogAction, Option<EngineCommand>) {
    let mut action = DialogAction::None;
    egui::Window::new("外压加强圈 — GB/T 150.3-2024（高惠型钢预设与截面力学）")
        .open(keep_open)
        .resizable(false)
        .fixed_size([590.0, 340.0])
        .show(ctx, |ui| {
            render_parent_el_banner(ui, parent_ctx, *axial_offset_mm);
            ui.add_space(4.0);
            let parent_di = parent_ctx.map(|p| p.parent_di_mm).unwrap_or(1400.0);
            let mean_d = parent_di + *height_mm;
            let area_cm2 = (*height_mm * *thickness_mm) / 100.0;
            let centroid_c_mm = *height_mm * 0.5;
            let outer_d_mm = parent_di + 2.0 * *height_mm;
            let mass_kg = std::f64::consts::PI
                * (mean_d / 1000.0)
                * (*height_mm / 1000.0)
                * (*thickness_mm / 1000.0)
                * 7850.0;
            let inertia_cm4 = (*thickness_mm * height_mm.powi(3) / 12.0) / 10_000.0;

            ui.horizontal(|ui| {
                Grid::new("sring_form")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("材料:");
                        material_picker_ui(ui, "sring_mat", material, shell_mat, 120.0);
                        ui.end_row();
                        ui.label("常用扁钢规格:");
                        ui.horizontal_wrapped(|ui| {
                            for (lbl, h, t) in [
                                ("-80×10", 80.0, 10.0),
                                ("-100×12", 100.0, 12.0),
                                ("-120×14", 120.0, 14.0),
                                ("-150×16", 150.0, 16.0),
                                ("-180×18", 180.0, 18.0),
                            ] {
                                let active = (*height_mm - h).abs() < 0.5 && (*thickness_mm - t).abs() < 0.5;
                                if ui.selectable_label(active, lbl).clicked() {
                                    *height_mm = h;
                                    *thickness_mm = t;
                                }
                            }
                        });
                        ui.end_row();
                        ui.label("轴向位置(mm):");
                        ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=25000.0).speed(20.0));
                        ui.end_row();
                        ui.label("圈高 h / 厚 δ:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(height_mm).range(30.0..=300.0).speed(5.0));
                            ui.label("×");
                            ui.add(egui::DragValue::new(thickness_mm).range(6.0..=40.0).speed(1.0));
                            ui.label("mm");
                        });
                        ui.end_row();
                    });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 160.0), egui::Sense::hover());
                let lines = vec![
                    format!("截面: -{height_mm:.0}×{thickness_mm:.0} mm"),
                    format!("截面积 A = {area_cm2:.1} cm²"),
                    format!("惯性矩 I = {inertia_cm4:.1} cm⁴"),
                    format!("形心 C = {centroid_c_mm:.1} mm | D外 = {outer_d_mm:.0}"),
                    format!("理论单重: {mass_kg:.1} kg"),
                ];
                diagrams::draw_generic_part_diagram(ui.painter(), rect, "外压加强圈", &lines);
            });
            let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
            action = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
        });

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen
            | DialogAction::ConfirmAndContinue
            | DialogAction::ConfirmClose
    )
    .then(|| {
        let kind = AttachmentKind::StiffeningRing {
            axial_offset_mm: *axial_offset_mm,
            height_mm: *height_mm,
            thickness_mm: *thickness_mm,
        };
        if let Some(id) = edit_id {
            Some(EngineCommand::UpdateAttachment {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            })
        } else {
            parent_ctx.map(|p| EngineCommand::AttachToMain {
                parent_main_id: p.parent_id,
                name: name.clone(),
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(232, 168, 48),
            })
        }
    })
    .flatten();
    if action == DialogAction::ConfirmAndContinue {
        *axial_offset_mm += 1200.0;
    }
    (action, cmd)
}

/// 7. 塔器/卧式操作平台参数弹窗（对齐高惠 4.7.2：宽度快选与悬臂式/角撑式托架自动推荐）
#[allow(clippy::too_many_arguments)]
pub fn show_platform_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    parent_ctx: Option<&ParentMountContext>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    elevation_mm: &mut f64,
    start_angle_deg: &mut f64,
    sweep_angle_deg: &mut f64,
    width_mm: &mut f64,
    guardrail_height_mm: &mut f64,
    is_horizontal_vessel: &mut bool,
) -> (DialogAction, Option<EngineCommand>) {
    let mut action = DialogAction::None;
    egui::Window::new("操作平台 — HG/T 21543-2018 《化工设备梯子、平台设计规范》")
        .open(keep_open)
        .resizable(false)
        .fixed_size([595.0, 355.0])
        .show(ctx, |ui| {
            render_parent_el_banner(ui, parent_ctx, *elevation_mm);
            ui.add_space(4.0);
            // 高惠 4.7.2 规则：宽度 >= 1400mm 推荐角撑式托架，<= 1200mm 推荐悬臂式托架
            let bracket_rec = if *width_mm >= 1400.0 {
                "角撑式托架（宽平台重载推荐）"
            } else {
                "悬臂式托架（标准轻中型推荐）"
            };
            let bracket_count = ((*sweep_angle_deg / 45.0).ceil() as u32).max(2);
            // SEI D-CV510901C-2024 设备平台标准图：格栅踏步 / 栏杆 / 平台门 / 托架成套参数
            let sei = StandardsCatalog::get_sei_platform_standards();
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} 平台：格栅踏步深{:.0} | 栏杆Φ{:.0}×{:.1} 高{:.0}@立柱{:.0} | 平台门减窄{:.0}",
                        sei.standard,
                        sei.platform.tread_depth,
                        sei.platform.rail_tube_diameter,
                        sei.platform.rail_tube_wall,
                        sei.platform.rail_height,
                        sei.platform.post_spacing,
                        sei.gate.width_reduction,
                    ))
                    .size(10.8)
                    .color(theme::ACCENT_DARK),
                );
                if ui.small_button("按国标填充栏高").clicked() {
                    *guardrail_height_mm = sei.platform.rail_height;
                }
            });

            ui.horizontal(|ui| {
                Grid::new("plat_form")
                    .num_columns(2)
                    .spacing([8.0, 5.0])
                    .show(ui, |ui| {
                        ui.label("平台型式:");
                        ui.horizontal(|ui| {
                            ui.radio_value(is_horizontal_vessel, false, "塔器周围平台");
                            ui.radio_value(is_horizontal_vessel, true, "卧式顶部平台");
                        });
                        ui.end_row();
                        ui.label("名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("材料:");
                        material_picker_ui(ui, "plat_mat", material, shell_mat, 120.0);
                        ui.end_row();
                        ui.label("平台标高(mm):");
                        ui.add(egui::DragValue::new(elevation_mm).range(0.0..=50000.0).speed(50.0));
                        ui.end_row();
                        ui.label("起始角 / 包角(°):");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(start_angle_deg).range(0.0..=360.0).speed(5.0));
                            ui.label("包角:");
                            ui.add(egui::DragValue::new(sweep_angle_deg).range(30.0..=360.0).speed(10.0));
                        });
                        ui.end_row();
                        ui.label("平台净宽 W(mm):");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(width_mm).range(600.0..=2200.0).speed(50.0));
                            for w in [900.0, 1000.0, 1200.0, 1500.0] {
                                if ui.small_button(format!("{w:.0}")).clicked() {
                                    *width_mm = w;
                                }
                            }
                        });
                        ui.end_row();
                        ui.label("护栏高度(mm):");
                        ui.add(egui::DragValue::new(guardrail_height_mm).range(1050.0..=1200.0).speed(10.0));
                        ui.end_row();
                    });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 175.0), egui::Sense::hover());
                let lines = vec![
                    format!("标高 EL+{elevation_mm:.0} mm"),
                    format!("方位 {start_angle_deg:.0}° ~ {:.0}°", *start_angle_deg + *sweep_angle_deg),
                    format!("净宽 {width_mm:.0} / 护栏 {guardrail_height_mm:.0}"),
                    format!("推荐托架: {bracket_count} 个"),
                ];
                diagrams::draw_generic_part_diagram(ui.painter(), rect, "HG/T 21543 平台", &lines);
            });
            ui.label(
                RichText::new(format!(
                    "规范联动推荐：{bracket_rec} | 建议托架数：{bracket_count} 副 | {} 托架板{:.0}×{:.0}、筋板{:.0}×{:.0}、螺栓M{:.0}@{:.0}",
                    sei.standard,
                    sei.bracket.plate_width,
                    sei.bracket.plate_thick,
                    sei.bracket.side_height,
                    sei.bracket.side_thick,
                    sei.bracket.bolt_diameter,
                    sei.bracket.bolt_spacing,
                ))
                .size(11.0)
                .color(theme::ACCENT_DARK),
            );
            let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
            action = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
        });

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen
            | DialogAction::ConfirmAndContinue
            | DialogAction::ConfirmClose
    )
    .then(|| {
        let kind = AttachmentKind::Platform {
            elevation_mm: *elevation_mm,
            start_angle_deg: *start_angle_deg,
            sweep_angle_deg: *sweep_angle_deg,
            width_mm: *width_mm,
            guardrail_height_mm: *guardrail_height_mm,
            is_horizontal_vessel: *is_horizontal_vessel,
        };
        if let Some(id) = edit_id {
            Some(EngineCommand::UpdateAttachment {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            })
        } else {
            parent_ctx.map(|p| EngineCommand::AttachToMain {
                parent_main_id: p.parent_id,
                name: name.clone(),
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(172, 198, 56),
            })
        }
    })
    .flatten();
    if action == DialogAction::ConfirmAndContinue {
        *elevation_mm += 3500.0;
    }
    (action, cmd)
}

/// 8. 直梯 / 盘梯参数弹窗（对齐高惠 4.7.1 & GB 4053.1：梯高 > 3000mm 强制安全护笼提醒）
#[allow(clippy::too_many_arguments)]
pub fn show_ladder_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    shell_mat: Option<&str>,
    parent_ctx: Option<&ParentMountContext>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    start_elevation_mm: &mut f64,
    end_elevation_mm: &mut f64,
    angle_deg: &mut f64,
    width_mm: &mut f64,
    is_spiral: &mut bool,
    has_safety_cage: &mut bool,
) -> (DialogAction, Option<EngineCommand>) {
    let mut action = DialogAction::None;
    egui::Window::new("钢直梯 / 螺旋盘梯 — GB 4053.1-2009 / HG/T 21543-2018")
        .open(keep_open)
        .resizable(false)
        .fixed_size([580.0, 340.0])
        .show(ctx, |ui| {
            render_parent_el_banner(ui, parent_ctx, *start_elevation_mm);
            ui.add_space(4.0);
            let span_mm = (*end_elevation_mm - *start_elevation_mm).max(0.0);
            let needs_cage_by_code = !*is_spiral && span_mm > 3000.0;
            let bracket_count = ((span_mm / 1500.0).ceil() as u32 + 1).max(2);
            // SEI D-CV510901C-2024 平台直爬梯 LD5n：梯梁 / 踏步 / 栏杆 / 护笼标准参数
            let sei = StandardsCatalog::get_sei_platform_standards();
            let rung_count = (span_mm / sei.ladder.rung_spacing.max(1.0)).round() as u32;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} 直爬梯：梯梁 −{:.0}×{:.0} | 梯宽{:.0} | 踏步Φ{:.0}@{:.0}（约{rung_count}级）| 栏杆Φ{:.0}×{:.1} 高{:.0}",
                        sei.standard,
                        sei.ladder.rail_depth,
                        sei.ladder.rail_thick,
                        sei.ladder.width,
                        sei.ladder.rung_diameter,
                        sei.ladder.rung_spacing,
                        sei.ladder.handrail_diameter,
                        sei.ladder.handrail_wall,
                        sei.ladder.handrail_height,
                    ))
                    .size(10.8)
                    .color(theme::ACCENT_DARK),
                );
                if !*is_spiral && ui.small_button("按国标填充梯宽").clicked() {
                    *width_mm = sei.ladder.width;
                }
            });
            if *has_safety_cage {
                ui.label(
                    RichText::new(format!(
                        "护笼 {}：环板{:.0}×{:.0}@{:.0} | 扁钢{:.0}×{:.0}@{:.0} | 笼体{:.0}宽×{:.0}深",
                        sei.standard,
                        sei.cage.hoop_height,
                        sei.cage.hoop_thick,
                        sei.cage.hoop_spacing,
                        sei.cage.rod_length,
                        sei.cage.rod_thick,
                        sei.cage.rod_spacing,
                        sei.cage.width,
                        sei.cage.depth,
                    ))
                    .size(10.8)
                    .color(theme::ACCENT_DARK),
                );
            }

            ui.horizontal(|ui| {
                Grid::new("lad_form")
                    .num_columns(2)
                    .spacing([8.0, 5.0])
                    .show(ui, |ui| {
                        ui.label("梯子型式:");
                        ui.horizontal(|ui| {
                            if ui.radio_value(is_spiral, false, "钢直梯").clicked() {
                                *width_mm = 450.0;
                            }
                            if ui.radio_value(is_spiral, true, "外沿螺旋盘梯").clicked() {
                                *width_mm = 750.0;
                                *has_safety_cage = false;
                            }
                        });
                        ui.end_row();
                        ui.label("名称:");
                        ui.text_edit_singleline(name);
                        ui.end_row();
                        ui.label("材料:");
                        material_picker_ui(ui, "lad_mat", material, shell_mat, 120.0);
                        ui.end_row();
                        ui.label("起止标高(mm):");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(start_elevation_mm).range(0.0..=50000.0).speed(50.0));
                            ui.label("~");
                            ui.add(egui::DragValue::new(end_elevation_mm).range(300.0..=55000.0).speed(50.0));
                        });
                        ui.end_row();
                        ui.label("方位角 / 梯宽:");
                        ui.horizontal(|ui| {
                            ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                            ui.label("W:");
                            ui.add(egui::DragValue::new(width_mm).range(400.0..=1000.0).speed(10.0));
                        });
                        ui.end_row();
                        ui.label("安全护笼:");
                        ui.checkbox(has_safety_cage, "配置安全护笼（直梯高 > 3m 强制）");
                        ui.end_row();
                    });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(215.0, 170.0), egui::Sense::hover());
                let lines = vec![
                    format!("梯段净高: {span_mm:.0} mm"),
                    format!("安装方位: {angle_deg:.0}°"),
                    format!("推荐支耳: {bracket_count} 副 (≤1.5m)"),
                    format!("安全护笼: {}", if *has_safety_cage { "已配置" } else { "未配置" }),
                ];
                diagrams::draw_generic_part_diagram(ui.painter(), rect, "GB 4053.1 梯子", &lines);
            });
            if needs_cage_by_code && !*has_safety_cage {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("⚠ GB 4053.1 强条：直梯高度 > 3000mm 必须设置安全护笼！")
                            .size(11.0)
                            .color(Color32::from_rgb(206, 42, 42)),
                    );
                    if ui.small_button("一键启用护笼").clicked() {
                        *has_safety_cage = true;
                    }
                });
            } else {
                ui.label(
                    RichText::new(format!(
                        "梯段净高 {span_mm:.0} mm | 推荐支撑支耳 {bracket_count} 副（间距 ≤ 1500 mm）"
                    ))
                    .size(11.0)
                    .color(theme::ACCENT_DARK),
                );
            }
            let btn = if edit_id.is_some() { "保存修改" } else { "确定挂载" };
            action = dialog_footer_ui(ui, edit_id.is_some(), true, btn);
        });

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen
            | DialogAction::ConfirmAndContinue
            | DialogAction::ConfirmClose
    )
    .then(|| {
        let kind = AttachmentKind::Ladder {
            start_elevation_mm: *start_elevation_mm,
            end_elevation_mm: (*end_elevation_mm).max(*start_elevation_mm + 300.0),
            angle_deg: *angle_deg,
            width_mm: *width_mm,
            is_spiral: *is_spiral,
            has_safety_cage: *has_safety_cage,
        };
        if let Some(id) = edit_id {
            Some(EngineCommand::UpdateAttachment {
                node_id: id,
                name: name.clone(),
                material: material.clone(),
                kind,
            })
        } else {
            parent_ctx.map(|p| EngineCommand::AttachToMain {
                parent_main_id: p.parent_id,
                name: name.clone(),
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(232, 178, 48),
            })
        }
    })
    .flatten();
    if action == DialogAction::ConfirmAndContinue {
        let span = (*end_elevation_mm - *start_elevation_mm).max(3000.0);
        *start_elevation_mm = *end_elevation_mm;
        *end_elevation_mm += span;
    }
    (action, cmd)
}
