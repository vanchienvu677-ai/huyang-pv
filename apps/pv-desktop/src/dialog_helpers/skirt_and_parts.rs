//! 高惠风格主构件三段式弹窗：裙座（5 页签）、垫片、固定管板、平盖封头

use super::{
    DialogAction, DialogSheetPreviewSpec, StandardDrivenHeaderState, build_flat_cover_dialog_sheet,
    build_skirt_dialog_sheet, build_tubesheet_dialog_sheet, clear_dialog_sheet_preview,
    dialog_sheet_toggle_ui, exact_gb150_material, extra_view_kind, gh_bottom_summary_bar,
    gh_form_left_column_width, gh_group_box, gh_tab_bar, gh_validation_banner, material_picker_ui,
    render_dialog_sheet_preview, render_standard_driven_header, sheet_params_hash,
};
use egui::{Color32, CornerRadius, Frame, Grid, Margin, RichText, Stroke, Vec2};
use pv_engine::EngineCommand;
use pv_model::{
    AttachmentKind, MainComponentKind, NodeId, PartVisual, ReusableAttachmentMember,
    ReusableComponentItem, ReusableComponentPayload,
};
use pv_standards::{
    CLASS_SPIRAL_GASKET_STANDARDS, DimDeviation, GASKET_STANDARDS, HUYANG_PTFE_GASKET_SPECS,
    KAMMPROFILE_GASKET_STANDARDS, RING_JOINT_GASKET_STANDARDS, StandardConformance,
    StandardsCatalog, VESSEL_GASKET_STANDARDS, VesselGasketActual, VesselGasketKind,
    check_pipe_gasket_conformance, check_vessel_gasket_conformance, find_gasket_standard,
    find_gb151_tube_pitch, find_huyang_ptfe_gasket, find_skirt_chair_dim,
};

/// 通用标准偏差 / 按图非标醒目提示条（当尺寸偏离标准或按图定制时自动提醒并在 BOM 标红）
pub(super) fn render_conformance_banner(ui: &mut egui::Ui, status: &StandardConformance) {
    let mut warnings = Vec::new();
    match status {
        StandardConformance::ModifiedFromStandard {
            base_standard,
            deviations,
            ..
        } => {
            let diff_text = status
                .format_deviation_summary()
                .unwrap_or_else(|| format!("共 {} 项尺寸偏离标准", deviations.len()));
            warnings.push(format!(
                "与标准不一致（改自 {base_standard}，BOM 将标红注明“非标(改自 {base_standard})”）：{diff_text}"
            ));
        }
        StandardConformance::CustomNonStandard { reason, .. } => {
            warnings.push(format!("按图非标件（{reason}，BOM 将标注“非标(按图)”）"));
        }
        StandardConformance::StandardExact { .. } => return,
    }
    let _ = gh_validation_banner(ui, &[], &warnings);
    ui.add_space(3.0);
}

/// 统一读取/初始化标准驱动头部状态：编辑既有且已偏离标准（或带扩径）的构件时，首帧自动置 `lock_to_standard = false`，
/// 保留既有非标原值并直接亮出偏差黄牌，绝不在首帧无条件覆盖用户参数。
pub(super) fn load_dialog_std_hdr(
    ctx: &egui::Context,
    std_id: egui::Id,
    default_std: &str,
    is_edit: bool,
    has_existing_deviation: bool,
) -> StandardDrivenHeaderState {
    ctx.data_mut(|d| d.get_temp::<StandardDrivenHeaderState>(std_id))
        .unwrap_or_else(|| {
            let mut s = StandardDrivenHeaderState::new(default_std);
            if is_edit && has_existing_deviation {
                s.lock_to_standard = false;
            }
            s
        })
}
use pv_ui_kit::{diagrams, theme};

/// 高惠裙座 5 页签弹窗的瞬态 UI 状态（仅保留页签索引与一次性成组开孔挂载选项，螺栓座细部已持久化至 pv-model::SkirtChairSpec）
#[derive(Debug, Clone)]
struct SkirtDialogUiState {
    /// 0=裙座, 1=螺栓座, 2=检查孔, 3=引出管, 4=排气孔
    tab: usize,
    // 检查孔批量配置
    add_inspect_hole: bool,
    inspect_dn_mm: f64,
    inspect_el_mm: f64,
    inspect_angle_deg: f64,
    inspect_count: u32,
    // 引出管套管配置
    add_drain_sleeve: bool,
    drain_dn_mm: f64,
    drain_el_mm: f64,
    drain_angle_deg: f64,
    // 顶部防爆排气孔配置
    add_vent_holes: bool,
    vent_dn_mm: f64,
    vent_top_offset_mm: f64,
    vent_count: u32,
}

impl Default for SkirtDialogUiState {
    fn default() -> Self {
        Self {
            tab: 0,
            add_inspect_hole: false,
            inspect_dn_mm: 500.0,
            inspect_el_mm: 1200.0,
            inspect_angle_deg: 0.0,
            inspect_count: 1,
            add_drain_sleeve: false,
            drain_dn_mm: 100.0,
            drain_el_mm: 800.0,
            drain_angle_deg: 90.0,
            add_vent_holes: false,
            vent_dn_mm: 100.0,
            vent_top_offset_mm: 180.0,
            vent_count: 4,
        }
    }
}

/// 纯函数：按当前锚栓规格同步 NB/T 47041 / 企业标准的地脚螺栓座与基础环推荐尺寸
#[allow(clippy::too_many_arguments)]
pub(crate) fn apply_skirt_standard_chair(
    anchor_bolt_size: &str,
    bottom_diameter_mm: f64,
    base_ring_od_mm: &mut f64,
    base_ring_thickness_mm: &mut f64,
    anchor_bolt_circle_mm: &mut f64,
    chair_spec: &mut pv_model::SkirtChairSpec,
) -> bool {
    if let Some(c) = crate::dialogs::lug_standard_tables::find_skirt_bolt_chair(anchor_bolt_size) {
        *anchor_bolt_circle_mm = (bottom_diameter_mm + 2.0 * c.c_inner_mm).ceil();
        *base_ring_od_mm = (bottom_diameter_mm + 2.0 * (c.c_inner_mm + c.b_outer_mm)).ceil();
        *base_ring_thickness_mm = (*base_ring_thickness_mm).max(c.detb_min_base_mm);
        chair_spec.rib_thickness_mm = c.detg_rib_thk_mm;
        chair_spec.rib_height_mm = c.a_height_mm;
        chair_spec.cap_thickness_mm = c.detc_cap_thk_mm;
        chair_spec.pad_thickness_mm = c.detz_pad_thk_mm;
        return true;
    }
    if let Some(rec) = find_skirt_chair_dim(anchor_bolt_size) {
        *anchor_bolt_circle_mm = (bottom_diameter_mm + 2.0 * rec.inner_margin_c_mm).ceil();
        *base_ring_od_mm =
            (bottom_diameter_mm + 2.0 * (rec.inner_margin_c_mm + rec.outer_margin_b_mm)).ceil();
        *base_ring_thickness_mm = (*base_ring_thickness_mm).max(rec.base_ring_ref_thk_mm);
        chair_spec.rib_thickness_mm = rec.rib_thickness_mm;
        chair_spec.rib_height_mm = rec.height_a_mm;
        chair_spec.cap_thickness_mm = rec.cap_thickness_mm;
        chair_spec.pad_thickness_mm = rec.pad_thickness_mm;
        return true;
    }
    false
}

/// 纯函数：校验裙座螺栓座及基础环/BCD 与 NB/T 47041 标准记录的尺寸偏差
#[must_use]
pub(crate) fn eval_skirt_chair_conformance(
    anchor_bolt_size: &str,
    bottom_diameter_mm: f64,
    base_ring_od_mm: f64,
    base_ring_thickness_mm: f64,
    anchor_bolt_circle_mm: f64,
    chair_spec: &pv_model::SkirtChairSpec,
) -> StandardConformance {
    let Some(c) = crate::dialogs::lug_standard_tables::find_skirt_bolt_chair(anchor_bolt_size)
    else {
        return StandardConformance::CustomNonStandard {
            reason: format!("未命中标准锚栓规格 {anchor_bolt_size}"),
            custom_drawing_no: None,
        };
    };
    let std_bcd = (bottom_diameter_mm + 2.0 * c.c_inner_mm).ceil();
    let std_od = (bottom_diameter_mm + 2.0 * (c.c_inner_mm + c.b_outer_mm)).ceil();
    let mut devs = Vec::new();
    for (param, std_val, actual_val) in [
        ("螺栓中心圆 BCD", std_bcd, anchor_bolt_circle_mm),
        ("基础环外径 OD", std_od, base_ring_od_mm),
        ("筋板高度 A", c.a_height_mm, chair_spec.rib_height_mm),
        (
            "筋板厚度 δg",
            c.detg_rib_thk_mm,
            chair_spec.rib_thickness_mm,
        ),
        (
            "盖板厚度 δc",
            c.detc_cap_thk_mm,
            chair_spec.cap_thickness_mm,
        ),
        (
            "垫板厚度 δz",
            c.detz_pad_thk_mm,
            chair_spec.pad_thickness_mm,
        ),
    ] {
        if (actual_val - std_val).abs() > 0.1 {
            devs.push(DimDeviation {
                field: param.to_string(),
                actual_mm: actual_val,
                standard_mm: std_val,
            });
        }
    }
    if base_ring_thickness_mm + 0.1 < c.detb_min_base_mm {
        devs.push(DimDeviation {
            field: "基础环最小厚度 δb".to_string(),
            actual_mm: base_ring_thickness_mm,
            standard_mm: c.detb_min_base_mm,
        });
    }
    if devs.is_empty() {
        StandardConformance::StandardExact {
            standard: "NB/T 47041-2014".to_string(),
        }
    } else {
        StandardConformance::ModifiedFromStandard {
            base_standard: "NB/T 47041-2014".to_string(),
            deviations: devs,
            custom_drawing_no: None,
        }
    }
}

/// 纯函数：根据弹窗勾选的检查孔、引出管、排气孔构造随行附属件列表
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_skirt_pending_attachments(
    add_inspect_hole: bool,
    inspect_dn_mm: f64,
    inspect_el_mm: f64,
    inspect_angle_deg: f64,
    inspect_count: u32,
    add_drain_sleeve: bool,
    drain_dn_mm: f64,
    drain_el_mm: f64,
    drain_angle_deg: f64,
    add_vent_holes: bool,
    vent_dn_mm: f64,
    vent_top_offset_mm: f64,
    vent_count: u32,
    material: &str,
    bottom_diameter_mm: f64,
    thickness_mm: f64,
    height_mm: f64,
) -> Vec<ReusableAttachmentMember> {
    let mut out = Vec::new();
    let skirt_r_out = bottom_diameter_mm * 0.5 + thickness_mm;
    if add_inspect_hole {
        for idx in 0..inspect_count.max(1) {
            let ang = (inspect_angle_deg + f64::from(idx) * 180.0) % 360.0;
            out.push(ReusableAttachmentMember {
                name: format!("裙座检查孔-{}", idx + 1),
                material: material.to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: inspect_dn_mm,
                    projection_mm: skirt_r_out + 120.0,
                    wall_thickness_mm: thickness_mm.max(10.0),
                    axial_offset_mm: inspect_el_mm.clamp(200.0, (height_mm - 200.0).max(200.0)),
                    angle_deg: ang,
                    has_repad: true,
                    pn_mpa: 0.0,
                    is_manhole: true,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(96, 152, 206),
                platform_spec: None,
            });
        }
    }
    if add_drain_sleeve {
        out.push(ReusableAttachmentMember {
            name: "裙座引出管套管".to_string(),
            material: material.to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: drain_dn_mm,
                projection_mm: skirt_r_out + 140.0,
                wall_thickness_mm: 8.0,
                axial_offset_mm: drain_el_mm.clamp(150.0, (height_mm - 150.0).max(150.0)),
                angle_deg: drain_angle_deg,
                has_repad: false,
                pn_mpa: 0.0,
                is_manhole: false,
                flange_spec: Default::default(),
            },
            visual: PartVisual::rgb(78, 178, 186),
            platform_spec: None,
        });
    }
    if add_vent_holes {
        let n = vent_count.max(2);
        let el = (height_mm - vent_top_offset_mm).max(200.0);
        for idx in 0..n {
            let ang = (45.0 + f64::from(idx) * (360.0 / f64::from(n))) % 360.0;
            out.push(ReusableAttachmentMember {
                name: format!("裙座排气孔-{}", idx + 1),
                material: material.to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: vent_dn_mm,
                    projection_mm: skirt_r_out + 60.0,
                    wall_thickness_mm: 6.0,
                    axial_offset_mm: el,
                    angle_deg: ang,
                    has_repad: false,
                    pn_mpa: 0.0,
                    is_manhole: false,
                    flange_spec: Default::default(),
                },
                visual: PartVisual::rgb(138, 172, 198),
                platform_spec: None,
            });
        }
    }
    out
}

/// 纯函数：生成裙座提交命令——新建模式勾选随行附件时通过 `BatchTransaction` 原子落盘
pub(crate) fn build_skirt_submit_command(
    assembly_index: usize,
    edit_id: Option<NodeId>,
    name: String,
    material: String,
    kind: MainComponentKind,
    pending_attachments: Vec<ReusableAttachmentMember>,
    extra_cmds: &mut Vec<EngineCommand>,
) -> EngineCommand {
    if let Some(skirt_id) = edit_id {
        for att in pending_attachments {
            extra_cmds.push(EngineCommand::AttachToMain {
                parent_main_id: skirt_id,
                name: att.name,
                material: att.material,
                kind: att.kind,
                visual: att.visual,
            });
        }
        EngineCommand::UpdateMainComponent {
            node_id: skirt_id,
            name,
            material,
            kind,
        }
    } else {
        let append_cmd = EngineCommand::AppendMainComponent {
            assembly_index,
            name,
            material,
            kind,
            visual: PartVisual::rgb(112, 148, 186),
        };
        if pending_attachments.is_empty() {
            append_cmd
        } else {
            EngineCommand::BatchTransaction {
                label: "新建裙座及检查孔/引出管/排气孔".to_string(),
                commands: vec![
                    append_cmd,
                    EngineCommand::InsertReusableComponent {
                        item: ReusableComponentItem {
                            code: "HY-SKIRT-ATTS".to_string(),
                            name: "裙座随行附件组".to_string(),
                            category: "支座结构".to_string(),
                            enterprise_drawing_no: String::new(),
                            tags: vec!["裙座附件".to_string()],
                            notes: "裙座新建向导随行生成之检查孔、引出管与排气孔".to_string(),
                            payload: ReusableComponentPayload::Composite {
                                reference_parent_di_mm: 0.0,
                                attachments: pending_attachments,
                            },
                        },
                        parent_main_id: None,
                    },
                ],
            }
        }
    }
}

/// 1. 塔器裙座参数弹窗（对齐高惠 5 页签：裙座 / 螺栓座 / 检查孔 / 引出管 / 排气孔）
#[allow(clippy::too_many_arguments)]
pub fn show_skirt_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    assembly_index: usize,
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
    chair_spec: &mut pv_model::SkirtChairSpec,
    extra_cmds: &mut Vec<EngineCommand>,
    initial_tab_seed: Option<usize>,
) -> (DialogAction, Option<EngineCommand>) {
    #[allow(deprecated)]
    let ui_id = egui::Id::new("pv_skirt_5tab_gh_ui");
    let mut ui_st: SkirtDialogUiState = ctx
        .data_mut(|d| d.get_temp::<SkirtDialogUiState>(ui_id))
        .unwrap_or_default();
    // 票1 E6①：双击「螺栓座」构造子件打开本弹窗时，首帧跳到种子页签（1=螺栓座）
    if let Some(seed_tab) = initial_tab_seed {
        ui_st.tab = seed_tab.min(4);
    }
    let std_id = egui::Id::NULL.with(("pv_skirt_std_hdr", edit_id.unwrap_or(0)));
    let is_edit = edit_id.is_some();
    let initial_conf = eval_skirt_chair_conformance(
        anchor_bolt_size,
        *bottom_diameter_mm,
        *base_ring_od_mm,
        *base_ring_thickness_mm,
        *anchor_bolt_circle_mm,
        chair_spec,
    );
    let mut std_hdr = load_dialog_std_hdr(
        ctx,
        std_id,
        "NB/T 47041-2014",
        is_edit,
        initial_conf.is_non_standard(),
    );
    let action = crate::dialog_helpers::cad_floating_param_dialog(
        ctx,
        "skirt_param",
        "塔器裙座 · NB/T 47041-2014（5 页签完整配置）",
        [700.0, 535.0],
        keep_open,
        |ui| {
            let has_skirt_std =
                crate::dialogs::lug_standard_tables::find_skirt_bolt_chair(anchor_bolt_size)
                    .is_some()
                    || find_skirt_chair_dim(anchor_bolt_size).is_some();
            let hdr_out = render_standard_driven_header(
                ui,
                "skirt_std_hdr_cb",
                "裙座",
                &mut std_hdr,
                has_skirt_std,
            );
            if hdr_out.standard_applied {
                apply_skirt_standard_chair(
                    anchor_bolt_size,
                    *bottom_diameter_mm,
                    base_ring_od_mm,
                    base_ring_thickness_mm,
                    anchor_bolt_circle_mm,
                    chair_spec,
                );
            }
            let conf = eval_skirt_chair_conformance(
                anchor_bolt_size,
                *bottom_diameter_mm,
                *base_ring_od_mm,
                *base_ring_thickness_mm,
                *anchor_bolt_circle_mm,
                chair_spec,
            );
            render_conformance_banner(ui, &conf);
            ui.add_space(3.0);
            gh_tab_bar(
                ui,
                &mut ui_st.tab,
                &["裙座主体", "螺栓座(NB/T 47041)", "检查孔", "引出管", "排气孔"],
            );

            let is_conical = (*bottom_diameter_mm - *top_diameter_mm).abs() > 1.0;
            let skirt_rho = exact_gb150_material(material, *thickness_mm, 20.0).density_kg_m3;
            let mean_d = 0.5 * (*top_diameter_mm + *bottom_diameter_mm);
            let slant = (*height_mm).hypot(0.5 * (*bottom_diameter_mm - *top_diameter_mm));
            let shell_mass = std::f64::consts::PI
                * (mean_d / 1000.0)
                * (slant / 1000.0)
                * (*thickness_mm / 1000.0)
                * skirt_rho;
            let ring_id = (*bottom_diameter_mm - 200.0).max(200.0);
            let ring_area = std::f64::consts::FRAC_PI_4
                * ((*base_ring_od_mm / 1000.0).powi(2) - (ring_id / 1000.0).powi(2)).max(0.0);
            let ring_mass = ring_area * (*base_ring_thickness_mm / 1000.0) * skirt_rho;
            let bolt_dia_num: f64 = anchor_bolt_size
                .trim()
                .trim_start_matches(['M', 'm'])
                .chars()
                .take_while(char::is_ascii_digit)
                .collect::<String>()
                .parse::<f64>()
                .unwrap_or(30.0);
            let bolt_hole_d = bolt_dia_num + 8.0;
            let ring_radial_w = ((*base_ring_od_mm - ring_id) * 0.5).max(0.0);
            let cantilever_a = ((*base_ring_od_mm - *bottom_diameter_mm) * 0.5).max(0.0);
            let rec_base_t = (cantilever_a * 0.16).clamp(20.0, 56.0).ceil();
            let chair_mass = if chair_spec.chair_type == "单环板" {
                0.0
            } else if chair_spec.chair_type == "加筋座" {
                let rib_n = (*anchor_bolt_count).max(8) * 2;
                f64::from(rib_n) * (cantilever_a / 1000.0) * (chair_spec.rib_height_mm / 1000.0) * (chair_spec.rib_thickness_mm / 1000.0) * skirt_rho
            } else {
                let cap_w = if chair_spec.same_cap_width { ring_radial_w } else { (ring_radial_w * 0.75).max(120.0) };
                let cap_a = std::f64::consts::PI * ((*bottom_diameter_mm + cap_w) / 1000.0) * (cap_w / 1000.0);
                let rib_n = (*anchor_bolt_count).max(8) * 2;
                let rib_m = f64::from(rib_n) * (cantilever_a / 1000.0) * (chair_spec.rib_height_mm / 1000.0) * (chair_spec.rib_thickness_mm / 1000.0) * skirt_rho;
                cap_a * (chair_spec.cap_thickness_mm / 1000.0) * skirt_rho + rib_m
            };
            let total_mass = shell_mass + ring_mass + chair_mass;

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(gh_form_left_column_width(ui.available_width()));
                    match ui_st.tab {
                        0 => {
                            gh_group_box(ui, "裙座主体几何与连接", |ui| {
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
                                        ui.label("壁厚 δ / 高度 H:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(thickness_mm).range(6.0..=60.0).speed(0.5));
                                            ui.label("mm  H:");
                                            ui.add(egui::DragValue::new(height_mm).range(400.0..=10000.0).speed(50.0));
                                        });
                                        ui.end_row();
                                        ui.label("与下封头连接:");
                                        ui.checkbox(overlap_bottom_head, "套入搭接焊（切线位于裙座顶）");
                                        ui.end_row();
                                        ui.label("高温隔热槽:");
                                        ui.checkbox(&mut chair_spec.has_thermal_slot, "顶部开隔热槽（T > 300℃ 塔器推荐）");
                                        ui.end_row();
                                    });
                            });
                            ui.add_space(4.0);
                            gh_group_box(ui, "NB/T 47041-2014 快捷校核", |ui| {
                                let cone_half_deg = (0.5 * (*bottom_diameter_mm - *top_diameter_mm).abs())
                                    .atan2((*height_mm).max(1.0))
                                    .to_degrees();
                                let base_ok = *base_ring_thickness_mm >= rec_base_t;
                                let bcd_ok = *anchor_bolt_circle_mm >= *bottom_diameter_mm + 80.0
                                    && *base_ring_od_mm >= *anchor_bolt_circle_mm + 2.2 * bolt_dia_num;
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(
                                        RichText::new(format!(
                                            "锥半角: {cone_half_deg:.1}° {} | 基础环悬臂 a={cantilever_a:.0}mm (建议 δb ≥ {rec_base_t:.0}mm)",
                                            if cone_half_deg <= 15.0 { "✓ ≤15°" } else { "⚠ >15°" },
                                        ))
                                        .size(10.6)
                                        .color(if base_ok && cone_half_deg <= 15.0 { theme::WORKSHOP_GREEN } else { Color32::from_rgb(196, 108, 16) }),
                                    );
                                    if !base_ok && ui.small_button(format!("套用 δb={rec_base_t:.0}")).clicked() {
                                        *base_ring_thickness_mm = rec_base_t;
                                    }
                                });
                                ui.label(
                                    RichText::new(if bcd_ok {
                                        format!("✓ 螺栓圆 BCD={anchor_bolt_circle_mm:.0} 与基础环 OD={base_ring_od_mm:.0} 满足扳手间隙")
                                    } else {
                                        "⚠ 螺栓中心圆 BCD 或基础环外径 OD 偏小，建议在「螺栓座」页签点击一键推荐".to_string()
                                    })
                                    .size(10.5)
                                    .color(if bcd_ok { theme::ACCENT_DARK } else { Color32::from_rgb(206, 42, 42) }),
                                );
                            });
                        }
                        1 => {
                            let vcad_chair = crate::dialogs::lug_standard_tables::find_skirt_bolt_chair(anchor_bolt_size);
                            gh_group_box(ui, "螺栓座型式与 NB/T 47041 查表选型", |ui| {
                                ui.horizontal_wrapped(|ui| {
                                    for (code, lbl) in [("圈座", "圈座(双环)"), ("单环板", "单环板"), ("加筋座", "加筋座")] {
                                        if ui.radio(chair_spec.chair_type == code, lbl).clicked() {
                                            chair_spec.chair_type = code.to_string();
                                        }
                                    }
                                    egui::ComboBox::from_id_salt("skirt_vcad_chair_cb")
                                        .selected_text(
                                            vcad_chair
                                                .map(|c| format!("{} (A={:.0} D={:.0})", c.spec, c.a_height_mm, c.d_ring_w_mm))
                                                .unwrap_or_else(|| "选择 NB/T 47041 螺栓座...".to_string()),
                                        )
                                        .width(142.0)
                                        .show_ui(ui, |ui| {
                                            for c in crate::dialogs::lug_standard_tables::SKIRT_BOLT_CHAIR_SPECS {
                                                let lbl = format!(
                                                    "{} — A={:.0} B={:.0} C={:.0} δg={:.0} δc={:.0} δz={:.0}",
                                                    c.spec, c.a_height_mm, c.b_outer_mm, c.c_inner_mm, c.detg_rib_thk_mm, c.detc_cap_thk_mm, c.detz_pad_thk_mm
                                                );
                                                if ui.selectable_label(vcad_chair.is_some_and(|v| v.spec == c.spec), lbl).clicked() {
                                                    *anchor_bolt_size = c.bolt_short.to_string();
                                                    *anchor_bolt_circle_mm = (*bottom_diameter_mm + 2.0 * c.c_inner_mm).ceil();
                                                    *base_ring_od_mm = (*bottom_diameter_mm + 2.0 * (c.c_inner_mm + c.b_outer_mm)).ceil();
                                                    *base_ring_thickness_mm = (*base_ring_thickness_mm).max(c.detb_min_base_mm);
                                                    chair_spec.rib_thickness_mm = c.detg_rib_thk_mm;
                                                    chair_spec.rib_height_mm = c.a_height_mm;
                                                    chair_spec.cap_thickness_mm = c.detc_cap_thk_mm;
                                                    chair_spec.pad_thickness_mm = c.detz_pad_thk_mm;
                                                }
                                            }
                                        });
                                    if ui.small_button("★ 推荐").on_hover_text("按裙座底径与 NB/T 47041 自动推荐螺栓座全套尺寸").clicked() {
                                        let rec_sz = if *bottom_diameter_mm >= 2000.0 {
                                            "M36"
                                        } else if *bottom_diameter_mm >= 1200.0 {
                                            "M30"
                                        } else {
                                            "M24"
                                        };
                                        *anchor_bolt_size = rec_sz.to_string();
                                        *anchor_bolt_count = if *bottom_diameter_mm >= 2400.0 {
                                            24
                                        } else if *bottom_diameter_mm >= 1600.0 {
                                            16
                                        } else if *bottom_diameter_mm >= 1000.0 {
                                            12
                                        } else {
                                            8
                                        };
                                        if let Some(c) = crate::dialogs::lug_standard_tables::find_skirt_bolt_chair(rec_sz) {
                                            *anchor_bolt_circle_mm = (*bottom_diameter_mm + 2.0 * c.c_inner_mm).ceil();
                                            *base_ring_od_mm = (*bottom_diameter_mm + 2.0 * (c.c_inner_mm + c.b_outer_mm)).ceil();
                                            *base_ring_thickness_mm = ((*bottom_diameter_mm / 80.0).clamp(c.detb_min_base_mm, 44.0)).ceil();
                                            chair_spec.rib_thickness_mm = c.detg_rib_thk_mm;
                                            chair_spec.rib_height_mm = c.a_height_mm;
                                            chair_spec.cap_thickness_mm = c.detc_cap_thk_mm;
                                            chair_spec.pad_thickness_mm = c.detz_pad_thk_mm;
                                        }
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            gh_group_box(ui, "基础环板 / 地脚螺栓", |ui| {
                                Grid::new("skirt_chair_base")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("基础环 OD / 厚 δb:");
                                        ui.horizontal(|ui| {
                                            ui.add_enabled(!std_hdr.lock_to_standard, egui::DragValue::new(base_ring_od_mm).range(0.0..=13000.0).speed(10.0));
                                            ui.label("×");
                                            ui.add_enabled(!std_hdr.lock_to_standard, egui::DragValue::new(base_ring_thickness_mm).range(0.0..=80.0).speed(1.0));
                                            ui.label(RichText::new(format!("(内径 D2≈{ring_id:.0})")).size(10.2).color(theme::TEXT_MUTED));
                                        });
                                        ui.end_row();
                                        ui.label("螺栓数 n / 规格 M:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(anchor_bolt_count).range(0..=64));
                                            ui.add(egui::TextEdit::singleline(anchor_bolt_size).desired_width(48.0));
                                            for sz in ["M24", "M30", "M36", "M42"] {
                                                if ui.small_button(sz).clicked() {
                                                    *anchor_bolt_size = sz.to_string();
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("螺栓中心圆 BCD:");
                                        ui.horizontal(|ui| {
                                            ui.add_enabled(!std_hdr.lock_to_standard, egui::DragValue::new(anchor_bolt_circle_mm).range(0.0..=13000.0).speed(10.0));
                                            let d4_show = vcad_chair.map(|c| c.d4_base_hole_mm).unwrap_or(bolt_hole_d);
                                            ui.label(RichText::new(format!("开槽 d4=Φ{d4_show:.0}")).size(10.4).color(theme::TEXT_SECONDARY));
                                        });
                                        ui.end_row();
                                    });
                                if let Some(ab) = StandardsCatalog::find_anchor_bolt(anchor_bolt_size) {
                                    let total_ab_kg = ab.unit_weight_kg * f64::from(*anchor_bolt_count);
                                    ui.label(
                                        RichText::new(format!(
                                            "✓ {} {}：推荐埋深 L={:.0}mm | 应力面积 As={:.0}mm² | 底板孔 Φ{:.0} | 共 {:.1}kg",
                                            ab.standard, ab.bolt_size, ab.recommended_length_mm, ab.stress_area_mm2, ab.base_hole_dia_mm, total_ab_kg
                                        ))
                                        .size(10.2)
                                        .color(theme::WORKSHOP_GREEN),
                                    );
                                }
                            });
                            ui.add_space(4.0);
                            gh_group_box(ui, "筋板 / 盖板 / 垫板细部（NB/T 47041）", |ui| {
                                Grid::new("skirt_chair_rib")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("筋板厚 δg / 高 A:");
                                        ui.horizontal(|ui| {
                                            ui.add_enabled(!std_hdr.lock_to_standard, egui::DragValue::new(&mut chair_spec.rib_thickness_mm).range(8.0..=36.0).speed(1.0));
                                            ui.label("×");
                                            ui.add_enabled(!std_hdr.lock_to_standard, egui::DragValue::new(&mut chair_spec.rib_height_mm).range(150.0..=800.0).speed(10.0));
                                            ui.label("mm");
                                        });
                                        ui.end_row();
                                        ui.label("盖板 δc / 垫板 δz:");
                                        ui.horizontal(|ui| {
                                            ui.add_enabled(!std_hdr.lock_to_standard, egui::DragValue::new(&mut chair_spec.cap_thickness_mm).range(12.0..=50.0).speed(1.0));
                                            ui.label("/");
                                            ui.add_enabled(!std_hdr.lock_to_standard, egui::DragValue::new(&mut chair_spec.pad_thickness_mm).range(8.0..=40.0).speed(1.0));
                                            ui.checkbox(&mut chair_spec.same_cap_width, "盖板同宽");
                                        });
                                        ui.end_row();
                                    });
                                if let Some(c) = vcad_chair {
                                    ui.label(
                                        RichText::new(format!(
                                            "✓ NB/T 47041 {}：B={:.0} C={:.0} L1={:.0} L3={:.0} | 垫板 δz={:.0} ({:.0}×{:.0}) | 孔 d2={:.0}/d3={:.0}/d4={:.0}",
                                            c.spec, c.b_outer_mm, c.c_inner_mm, c.l1_cap_len_mm, c.l3_rib_span_mm,
                                            c.detz_pad_thk_mm, c.l5_pad_len_mm, c.l4_pad_w_mm,
                                            c.d2_pad_hole_mm, c.d3_cap_hole_mm, c.d4_base_hole_mm,
                                        ))
                                        .size(10.2)
                                        .color(theme::ACCENT_DARK),
                                    );
                                }
                            });
                        }
                        2 => {
                            gh_group_box(ui, "裙座检查孔（人孔/进入孔）成组配置", |ui| {
                                ui.horizontal(|ui| {
                                    ui.checkbox(&mut ui_st.add_inspect_hole, "提交时在裙座上自动挂载检查孔");
                                    if ui
                                        .small_button("★ 按直径推荐")
                                        .on_hover_text("按 NB/T 47041 依裙座底径自动推荐检查孔数量、通径与中心高")
                                        .clicked()
                                    {
                                        let (rec_n, rec_dn, rec_h) =
                                            crate::dialogs::lug_standard_tables::recommend_skirt_inspection_hole(*bottom_diameter_mm);
                                        ui_st.inspect_count = rec_n;
                                        ui_st.inspect_dn_mm = rec_dn;
                                        ui_st.inspect_el_mm = rec_h;
                                    }
                                });
                                ui.add_space(4.0);
                                Grid::new("skirt_inspect_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("检查孔公称直径:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut ui_st.inspect_dn_mm).range(300.0..=800.0).speed(25.0));
                                            for d in [450.0, 500.0, 600.0] {
                                                if ui.selectable_label((ui_st.inspect_dn_mm - d).abs() < 1.0, format!("DN{d:.0}")).clicked() {
                                                    ui_st.inspect_dn_mm = d;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("距裙座底标高(mm):");
                                        ui.add(egui::DragValue::new(&mut ui_st.inspect_el_mm).range(300.0..=8000.0).speed(50.0));
                                        ui.end_row();
                                        ui.label("起始方位角 / 数量:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut ui_st.inspect_angle_deg).range(0.0..=360.0).speed(15.0));
                                            ui.label("°  数量:");
                                            ui.add(egui::DragValue::new(&mut ui_st.inspect_count).range(1..=2));
                                        });
                                        ui.end_row();
                                    });
                                ui.add_space(4.0);
                                let tip = if edit_id.is_some() {
                                    "✓ 勾选后点击「确定/应用」将直接在本裙座上挂载检查孔（带加强短节）"
                                } else {
                                    "提示：新建裙座请先确定生成，再双击裙座节点打开即可一键批量挂载开孔"
                                };
                                ui.label(RichText::new(tip).size(10.5).color(theme::ACCENT_DARK));
                            });
                        }
                        3 => {
                            gh_group_box(ui, "下封头穿裙座引出管套管配置", |ui| {
                                ui.checkbox(&mut ui_st.add_drain_sleeve, "提交时自动挂载裙座引出管套管");
                                ui.add_space(4.0);
                                Grid::new("skirt_drain_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("引出套管 DN:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut ui_st.drain_dn_mm).range(40.0..=400.0).speed(10.0));
                                            for d in [50.0, 80.0, 100.0, 150.0, 200.0] {
                                                if ui.selectable_label((ui_st.drain_dn_mm - d).abs() < 1.0, format!("{d:.0}")).clicked() {
                                                    ui_st.drain_dn_mm = d;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("距裙座底标高(mm):");
                                        ui.add(egui::DragValue::new(&mut ui_st.drain_el_mm).range(200.0..=6000.0).speed(25.0));
                                        ui.end_row();
                                        ui.label("引出方位角(°):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut ui_st.drain_angle_deg).range(0.0..=360.0).speed(15.0));
                                            for a in [0.0, 90.0, 180.0, 270.0] {
                                                if ui.small_button(format!("{a:.0}°")).clicked() {
                                                    ui_st.drain_angle_deg = a;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                    });
                                ui.label(
                                    RichText::new("NB/T 47041 规范：引出管穿裙座处需设防渗加强套管并留热膨胀间隙")
                                        .size(10.4)
                                        .color(theme::TEXT_SECONDARY),
                                );
                            });
                        }
                        _ => {
                            gh_group_box(ui, "裙座顶部排气孔（防爆/防积气）", |ui| {
                                ui.checkbox(&mut ui_st.add_vent_holes, "提交时在裙座顶部自动均布挂载排气孔");
                                ui.add_space(4.0);
                                Grid::new("skirt_vent_form")
                                    .num_columns(2)
                                    .spacing([8.0, 5.0])
                                    .show(ui, |ui| {
                                        ui.label("排气孔通径 DN:");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut ui_st.vent_dn_mm).range(50.0..=200.0).speed(10.0));
                                            for d in [80.0, 100.0, 150.0] {
                                                if ui.selectable_label((ui_st.vent_dn_mm - d).abs() < 1.0, format!("DN{d:.0}")).clicked() {
                                                    ui_st.vent_dn_mm = d;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                        ui.label("距裙座顶距离(mm):");
                                        ui.add(egui::DragValue::new(&mut ui_st.vent_top_offset_mm).range(100.0..=600.0).speed(10.0));
                                        ui.end_row();
                                        ui.label("均布数量(个):");
                                        ui.horizontal(|ui| {
                                            ui.add(egui::DragValue::new(&mut ui_st.vent_count).range(2..=8));
                                            for n in [2_u32, 4] {
                                                if ui.small_button(format!("×{n}")).clicked() {
                                                    ui_st.vent_count = n;
                                                }
                                            }
                                        });
                                        ui.end_row();
                                    });
                                ui.label(
                                    RichText::new("HG/T 20583：裙座上部应均匀设置 ≥2 个 DN80~DN100 排气孔以防可燃气体积聚")
                                        .size(10.4)
                                        .color(theme::TEXT_SECONDARY),
                                );
                            });
                        }
                    }
                });

                ui.vertical(|ui| {
                    let skirt_sheet_id =
                        egui::Id::NULL.with(("pv_dlg_sheet_skirt", edit_id.unwrap_or(0)));
                    let mut show_std_sheet = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("裙座简图 / 国标图")
                                .size(10.5)
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            show_std_sheet = dialog_sheet_toggle_ui(ui, ctx, skirt_sheet_id);
                        });
                    });
                    if show_std_sheet {
                        let params_hash = sheet_params_hash(|h| {
                            use std::hash::Hash;
                            top_diameter_mm.to_bits().hash(h);
                            bottom_diameter_mm.to_bits().hash(h);
                            height_mm.to_bits().hash(h);
                            thickness_mm.to_bits().hash(h);
                            base_ring_od_mm.to_bits().hash(h);
                            base_ring_thickness_mm.to_bits().hash(h);
                            anchor_bolt_count.hash(h);
                            anchor_bolt_circle_mm.to_bits().hash(h);
                        });
                        render_dialog_sheet_preview(
                            ui,
                            ctx,
                            &DialogSheetPreviewSpec {
                                cache_id: skirt_sheet_id,
                                tab_uid: 0,
                                params_hash,
                                view_kind: extra_view_kind::SKIRT,
                                desired_size: Vec2::new(255.0, 220.0),
                                enlarged_title: "塔器裙座国标工程图纸 (NB/T 47041)",
                            },
                            || {
                                build_skirt_dialog_sheet(
                                    *top_diameter_mm,
                                    *bottom_diameter_mm,
                                    *height_mm,
                                    *thickness_mm,
                                    *base_ring_od_mm,
                                    *base_ring_thickness_mm,
                                    *anchor_bolt_count,
                                    *anchor_bolt_circle_mm,
                                )
                            },
                        );
                    } else {
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 255.0, 235.0);
                        diagrams::draw_skirt_diagram(
                            ui.painter(),
                            rect,
                            *top_diameter_mm,
                            *bottom_diameter_mm,
                            *thickness_mm,
                            *height_mm,
                            *anchor_bolt_circle_mm,
                            *anchor_bolt_count,
                            anchor_bolt_size,
                        );
                    }
                });
            });

            ui.add_space(6.0);
            Frame::new()
                .fill(theme::SURFACE_TOP)
                .stroke(Stroke::new(1.0, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(2))
                .inner_margin(Margin::same(8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(format!("裙座壳体重: {shell_mass:.1} kg"));
                        ui.separator();
                        ui.label(format!("基础环: {ring_mass:.1} kg"));
                        ui.separator();
                        ui.label(format!("筋板/盖板估算: {chair_mass:.1} kg"));
                        ui.separator();
                        ui.label(
                            RichText::new(format!("合计净重: {total_mass:.1} kg"))
                                .strong()
                                .color(theme::ACCENT_DARK),
                        );
                    });
                });
        },
        |ui| super::dialog_footer_buttons_ui(ui, is_edit, false, "确定"),
    )
    .unwrap_or(DialogAction::None);

    let submitted = matches!(
        action,
        DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
    );
    let pending_atts = if submitted {
        let out = build_skirt_pending_attachments(
            ui_st.add_inspect_hole,
            ui_st.inspect_dn_mm,
            ui_st.inspect_el_mm,
            ui_st.inspect_angle_deg,
            ui_st.inspect_count,
            ui_st.add_drain_sleeve,
            ui_st.drain_dn_mm,
            ui_st.drain_el_mm,
            ui_st.drain_angle_deg,
            ui_st.add_vent_holes,
            ui_st.vent_dn_mm,
            ui_st.vent_top_offset_mm,
            ui_st.vent_count,
            material,
            *bottom_diameter_mm,
            *thickness_mm,
            *height_mm,
        );
        ui_st.add_inspect_hole = false;
        ui_st.add_drain_sleeve = false;
        ui_st.add_vent_holes = false;
        out
    } else {
        Vec::new()
    };

    ctx.data_mut(|d| d.insert_temp(ui_id, ui_st));
    if matches!(action, DialogAction::Cancel | DialogAction::ConfirmClose) || !*keep_open {
        ctx.data_mut(|d| d.remove_temp::<StandardDrivenHeaderState>(std_id));
        clear_dialog_sheet_preview(
            ctx,
            egui::Id::NULL.with(("pv_dlg_sheet_skirt", edit_id.unwrap_or(0))),
        );
    } else {
        ctx.data_mut(|d| d.insert_temp(std_id, std_hdr));
    }

    let cmd = submitted.then(|| {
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
            chair_spec: chair_spec.clone(),
        };
        build_skirt_submit_command(
            assembly_index,
            edit_id,
            name.clone(),
            material.clone(),
            kind,
            pending_atts,
            extra_cmds,
        )
    });
    (action, cmd)
}

/// 2. 垫片参数弹窗（对齐高惠 4.3e：支持「径向扩大」快速适配非标法兰）
#[allow(clippy::too_many_arguments)]
pub fn show_gasket_dialog(
    ctx: &egui::Context,
    keep_open: &mut bool,
    assembly_index: usize,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    inner_diameter_mm: &mut f64,
    outer_diameter_mm: &mut f64,
    thickness_mm: &mut f64,
    radial_expand_mm: &mut f64,
) -> (DialogAction, Option<EngineCommand>) {
    let std_id = egui::Id::NULL.with(("pv_gasket_std_hdr", edit_id.unwrap_or(0)));
    let is_edit = edit_id.is_some();
    let dn_u = inner_diameter_mm.round().max(0.0) as u32;
    let is_spiral = material.contains("缠绕");
    let vg_kind = if is_spiral {
        VesselGasketKind::SpiralWound
    } else if material.contains("金属包") {
        VesselGasketKind::MetalJacketed
    } else {
        VesselGasketKind::NonMetallicSoft
    };
    let std_vessel_gasket = (dn_u >= 300)
        .then(|| StandardsCatalog::find_vessel_gasket(vg_kind, dn_u))
        .flatten();
    let std_gasket = find_gasket_standard(dn_u, is_spiral);
    let init_has_std = std_vessel_gasket.is_some() || std_gasket.is_some();
    let init_gasket_dev = if !init_has_std || radial_expand_mm.abs() > 0.1 {
        true
    } else if let Some(vg) = std_vessel_gasket {
        check_vessel_gasket_conformance(
            Some(vg),
            VesselGasketActual {
                inner_dia_mm: Some(*inner_diameter_mm + *radial_expand_mm),
                outer_dia_mm: Some(*outer_diameter_mm + *radial_expand_mm),
                thickness_mm: Some(*thickness_mm),
            },
            None,
        )
        .is_non_standard()
    } else if let Some(g) = std_gasket {
        (*inner_diameter_mm - g.inner_dia_mm).abs() > 0.1
            || (*outer_diameter_mm - g.outer_ring_od_mm).abs() > 0.1
            || (*thickness_mm - g.thickness_mm).abs() > 0.1
    } else {
        false
    };
    let mut std_hdr = load_dialog_std_hdr(ctx, std_id, "HG/T 20610-2009", is_edit, init_gasket_dev);
    // 票 4 T4-B：垫片弹窗接入无暗幕轻悬浮外壳（默认停靠 3D 视口右缘、按类型记忆位置、
    // 边缘拖拽缩放），编辑态配合撤销事务实现边调参边旋转缩放 3D 视口的实时预览。
    let action = crate::dialog_helpers::cad_floating_param_dialog(
        ctx,
        "gasket_param",
        "法兰垫片 · HG/T 20610 / HG/T 20606 / NB/T 47024~47026（标准选型+径向扩大）",
        [620.0, 440.0],
        keep_open,
        |ui| {
            let dn_u = inner_diameter_mm.round().max(0.0) as u32;
            let is_spiral = material.contains("缠绕");
            let vg_kind = if is_spiral {
                VesselGasketKind::SpiralWound
            } else if material.contains("金属包") {
                VesselGasketKind::MetalJacketed
            } else {
                VesselGasketKind::NonMetallicSoft
            };
            let std_vessel_gasket = (dn_u >= 300)
                .then(|| StandardsCatalog::find_vessel_gasket(vg_kind, dn_u))
                .flatten();
            let std_gasket = find_gasket_standard(dn_u, is_spiral);
            let has_std_gasket = std_vessel_gasket.is_some() || std_gasket.is_some();
            let hdr_out = render_standard_driven_header(
                ui,
                "gasket_std_hdr_cb",
                "垫片",
                &mut std_hdr,
                has_std_gasket,
            );
            if hdr_out.standard_applied {
                if let Some(vg) = std_vessel_gasket {
                    *inner_diameter_mm = vg.inner_dia_mm;
                    *outer_diameter_mm = vg.outer_dia_mm;
                    *thickness_mm = vg.thickness_mm;
                    *radial_expand_mm = 0.0;
                } else if let Some(g) = std_gasket {
                    *inner_diameter_mm = g.inner_dia_mm;
                    *outer_diameter_mm = g.outer_ring_od_mm;
                    *thickness_mm = g.thickness_mm;
                    *radial_expand_mm = 0.0;
                }
            }
            let lock_gasket_dims = std_hdr.lock_to_standard && has_std_gasket;
            let gasket_conf = if std_vessel_gasket.is_some() {
                check_vessel_gasket_conformance(
                    std_vessel_gasket,
                    VesselGasketActual {
                        inner_dia_mm: Some(*inner_diameter_mm + *radial_expand_mm),
                        outer_dia_mm: Some(*outer_diameter_mm + *radial_expand_mm),
                        thickness_mm: Some(*thickness_mm),
                    },
                    None,
                )
            } else {
                let ov = (radial_expand_mm.abs() > 0.1
                    || std_gasket.is_some_and(|g| {
                        (*inner_diameter_mm - g.inner_dia_mm).abs() > 0.1
                            || (*outer_diameter_mm - g.outer_ring_od_mm).abs() > 0.1
                            || (*thickness_mm - g.thickness_mm).abs() > 0.1
                    }))
                .then(|| pv_standards::StandardDimOverride {
                    inner_diameter_mm: Some(*inner_diameter_mm + *radial_expand_mm),
                    outer_diameter_mm: Some(*outer_diameter_mm + *radial_expand_mm),
                    thickness_mm: Some(*thickness_mm),
                    ..Default::default()
                });
                check_pipe_gasket_conformance(
                    std_gasket,
                    std_gasket
                        .map(|g| g.standard)
                        .unwrap_or(std_hdr.standard_code.as_str()),
                    ov.as_ref(),
                )
            };
            render_conformance_banner(ui, &gasket_conf);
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
                        let selected_lbl = if let Some(vg) = std_vessel_gasket {
                            format!("{} DN{} (≤PN{})", vg.standard, vg.dn_mm, vg.max_pn_bar)
                        } else if let Some(g) = std_gasket {
                            format!("{} DN{} (PN{})", g.standard, g.dn_mm, g.pn_bar)
                        } else {
                            "选择标准垫片规格".to_string()
                        };
                        egui::ComboBox::from_id_salt("gasket_std_picker")
                            .selected_text(selected_lbl)
                            .width(215.0)
                            .show_ui(ui, |ui| {
                                ui.label(RichText::new("— 设备法兰垫片 (NB/T 47024~47026) —").size(10.5).strong());
                                for vg in VESSEL_GASKET_STANDARDS {
                                    let kind_zh = match vg.kind {
                                        VesselGasketKind::NonMetallicSoft => "非金属软垫",
                                        VesselGasketKind::SpiralWound => "金属缠绕垫",
                                        VesselGasketKind::MetalJacketed => "金属包垫片",
                                    };
                                    let lbl = format!(
                                        "{} DN{} — {} ({:.0}/{:.0}×{:.1})",
                                        vg.standard, vg.dn_mm, kind_zh, vg.inner_dia_mm, vg.outer_dia_mm, vg.thickness_mm
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = vg.inner_dia_mm;
                                        *outer_diameter_mm = vg.outer_dia_mm;
                                        *thickness_mm = vg.thickness_mm;
                                        *material = kind_zh.to_string();
                                    }
                                }
                                ui.separator();
                                ui.label(RichText::new("— 管法兰垫片 (HG/T 20610/20606) —").size(10.5).strong());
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
                                ui.separator();
                                ui.label(RichText::new("— 美标 Class 缠绕垫 (HG/T 20631) —").size(10.5).strong());
                                for cg in CLASS_SPIRAL_GASKET_STANDARDS {
                                    let lbl = format!(
                                        "{} CL{} DN{} ({:.1}/{:.1}×{:.1})",
                                        cg.standard, cg.class_rating, cg.dn_mm, cg.inner_ring_id_mm, cg.outer_ring_od_mm, cg.thickness_mm
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = cg.inner_ring_id_mm;
                                        *outer_diameter_mm = cg.outer_ring_od_mm;
                                        *thickness_mm = cg.thickness_mm;
                                        *material = "金属缠绕垫(Class)".to_string();
                                    }
                                }
                                ui.separator();
                                ui.label(RichText::new("— 金属齿形垫 / RTJ 环垫 (HG/T 20611/20612) —").size(10.5).strong());
                                for kp in KAMMPROFILE_GASKET_STANDARDS {
                                    let lbl = format!(
                                        "{} DN{} PN{} 齿形垫 ({:.0}/{:.0}×{:.1})",
                                        kp.standard, kp.dn_mm, kp.pn_bar, kp.inner_dia_mm, kp.outer_ring_od_mm, kp.core_thickness_mm + 1.0
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = kp.inner_dia_mm;
                                        *outer_diameter_mm = kp.outer_ring_od_mm;
                                        *thickness_mm = kp.core_thickness_mm + 1.0;
                                        *material = "金属齿形垫".to_string();
                                    }
                                }
                                for rtj in RING_JOINT_GASKET_STANDARDS {
                                    let r_id = (rtj.pitch_dia_mm - rtj.width_a_mm).max(20.0);
                                    let r_od = rtj.pitch_dia_mm + rtj.width_a_mm;
                                    let lbl = format!(
                                        "{} {} DN{} {} (P={:.1}×H{:.1})",
                                        rtj.standard, rtj.ring_number, rtj.dn_mm, rtj.class_scope, rtj.pitch_dia_mm, rtj.height_h_mm
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = r_id;
                                        *outer_diameter_mm = r_od;
                                        *thickness_mm = rtj.height_h_mm;
                                        *material = format!("RTJ八角金属环垫({})", rtj.ring_number);
                                    }
                                }
                                ui.separator();
                                ui.label(RichText::new("— 企标衬氟垫片 (PN1.0/1.6) —").size(10.5).strong());
                                for hy in HUYANG_PTFE_GASKET_SPECS {
                                    let lbl = format!(
                                        "企标 DN{} PN1.0/1.6 衬氟垫 ({:.0}/{:.0})",
                                        hy.dn_mm, hy.id_mm, hy.od_mm
                                    );
                                    if ui.selectable_label(false, lbl).clicked() {
                                        *inner_diameter_mm = hy.id_mm;
                                        *outer_diameter_mm = hy.od_mm;
                                        *material = "PTFE衬氟垫片(企标)".to_string();
                                    }
                                }
                            });
                        ui.end_row();
                        ui.label("垫片材质:");
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(material).desired_width(120.0));
                            ui.menu_button("…", |ui| {
                                for m in ["金属缠绕垫", "金属包垫片", "PTFE包覆垫", "柔性石墨复合垫", "金属齿形垫", "RTJ八角金属环垫", "石棉橡胶垫"] {
                                    if ui.button(m).clicked() {
                                        *material = m.to_string();
                                        ui.close();
                                    }
                                }
                            });
                        });
                        ui.end_row();
                        ui.label("内径 Di (mm):");
                        ui.add_enabled(
                            !lock_gasket_dims,
                            egui::DragValue::new(inner_diameter_mm).range(20.0..=8000.0).speed(5.0),
                        );
                        ui.end_row();
                        ui.label("外径 Do (mm):");
                        ui.add_enabled(
                            !lock_gasket_dims,
                            egui::DragValue::new(outer_diameter_mm).range(40.0..=8500.0).speed(5.0),
                        );
                        ui.end_row();
                        ui.label("厚度 δ (mm):");
                        ui.add_enabled(
                            !lock_gasket_dims,
                            egui::DragValue::new(thickness_mm).range(1.5..=25.0).speed(0.5),
                        );
                        ui.end_row();
                        ui.label("径向扩大 ΔD:");
                        ui.add_enabled_ui(!lock_gasket_dims, |ui| {
                            ui.horizontal(|ui| {
                                let resp = ui.add(
                                    egui::DragValue::new(radial_expand_mm).range(-200.0..=500.0).speed(2.0),
                                );
                                resp.on_hover_text("径向扩大随构件持久化，几何按「内外径 + ΔD」计算；点「应用扩径」则立即折算进内外径并清零 ΔD");
                                if ui.small_button("应用扩径").on_hover_text("内外径同时增减 ΔD（非标扩径），折算后 ΔD 清零").clicked() {
                                    *inner_diameter_mm = (*inner_diameter_mm + *radial_expand_mm).max(20.0);
                                    *outer_diameter_mm = (*outer_diameter_mm + *radial_expand_mm).max(*inner_diameter_mm + 10.0);
                                    *radial_expand_mm = 0.0;
                                }
                            });
                        });
                        ui.end_row();
                    });
                let (rect, _) = ui.allocate_exact_size(Vec2::new(220.0, 185.0), egui::Sense::hover());
                diagrams::draw_gasket_diagram(
                    ui.painter(),
                    rect,
                    *inner_diameter_mm,
                    *outer_diameter_mm,
                    *thickness_mm,
                    material,
                );
            });
            if let Some(vg) = std_vessel_gasket {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "✓ 推荐设备法兰垫片 {}: DN{} (≤PN{}) d1={:.0} d2={:.0} δ={:.1} ({:.2}kg)",
                            vg.standard, vg.dn_mm, vg.max_pn_bar, vg.inner_dia_mm, vg.outer_dia_mm, vg.thickness_mm, vg.unit_weight_kg,
                        ))
                        .size(10.8)
                        .color(theme::WORKSHOP_GREEN),
                    );
                    if ui.small_button("按标准同步").clicked() {
                        *inner_diameter_mm = vg.inner_dia_mm;
                        *outer_diameter_mm = vg.outer_dia_mm;
                        *thickness_mm = vg.thickness_mm;
                    }
                });
            } else if let Some(g) = std_gasket {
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
            if let Some(hy) = find_huyang_ptfe_gasket(dn_u) {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "企标衬氟垫 DN{} (PN1.0/1.6): d={:.0} / D={:.0} mm",
                            hy.dn_mm, hy.id_mm, hy.od_mm
                        ))
                        .size(10.5)
                        .color(theme::TEXT_SECONDARY),
                    );
                    if ui.small_button("套用衬氟垫").clicked() {
                        *inner_diameter_mm = hy.id_mm;
                        *outer_diameter_mm = hy.od_mm;
                        *material = "PTFE衬氟垫片(企标)".to_string();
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
        },
        |ui| super::dialog_footer_buttons_ui(ui, is_edit, false, "确定"),
    )
    .unwrap_or(DialogAction::None);
    if matches!(action, DialogAction::Cancel | DialogAction::ConfirmClose) || !*keep_open {
        ctx.data_mut(|d| d.remove_temp::<StandardDrivenHeaderState>(std_id));
        clear_dialog_sheet_preview(
            ctx,
            egui::Id::NULL.with(("pv_dlg_sheet_tubesheet", edit_id.unwrap_or(0))),
        );
    } else {
        ctx.data_mut(|d| d.insert_temp(std_id, std_hdr));
    }

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
    )
    .then(|| {
        let kind = MainComponentKind::Gasket {
            inner_diameter_mm: *inner_diameter_mm,
            outer_diameter_mm: (*outer_diameter_mm).max(*inner_diameter_mm + 10.0),
            thickness_mm: *thickness_mm,
            radial_expand_mm: *radial_expand_mm,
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
                assembly_index,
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
    assembly_index: usize,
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
    let std_id = egui::Id::NULL.with(("pv_tubesheet_std_hdr", edit_id.unwrap_or(0)));
    let is_edit = edit_id.is_some();
    let init_tp = find_gb151_tube_pitch(*tube_od_mm);
    let init_ts_dev = init_tp.is_none_or(|tp| (*tube_pitch_mm - tp.min_pitch_mm).abs() > 0.1);
    let mut std_hdr = load_dialog_std_hdr(ctx, std_id, "GB/T 151-2014", is_edit, init_ts_dev);
    let action = crate::dialog_helpers::cad_floating_param_dialog(
        ctx,
        "tubesheet_param",
        "固定管板 · GB/T 151-2014",
        [650.0, 445.0],
        keep_open,
        |ui| {
            let std_tp = find_gb151_tube_pitch(*tube_od_mm);
            let hdr_out = render_standard_driven_header(
                ui,
                "ts_std_hdr_cb",
                "管板",
                &mut std_hdr,
                std_tp.is_some(),
            );
            if hdr_out.standard_applied
                && let Some(tp) = std_tp
            {
                *tube_pitch_mm = tp.min_pitch_mm;
            }
            let lock_ts_pitch = std_hdr.lock_to_standard && std_tp.is_some();
            let ts_conf = match std_tp {
                Some(tp) if (*tube_pitch_mm - tp.min_pitch_mm).abs() > 0.1 => {
                    StandardConformance::ModifiedFromStandard {
                        base_standard: "GB/T 151-2014".to_string(),
                        deviations: vec![DimDeviation {
                            field: "换热管最小中心距 S".to_string(),
                            actual_mm: *tube_pitch_mm,
                            standard_mm: tp.min_pitch_mm,
                        }],
                        custom_drawing_no: None,
                    }
                }
                Some(_) => StandardConformance::StandardExact {
                    standard: "GB/T 151-2014".to_string(),
                },
                None => StandardConformance::CustomNonStandard {
                    reason: format!("换热管外径 {:.1}mm 未命中 GB/T 151 常用管距表", *tube_od_mm),
                    custom_drawing_no: None,
                },
            };
            render_conformance_banner(ui, &ts_conf);
            ui.add_space(3.0);
            let ts_rho = exact_gb150_material(material, *thickness_mm, 20.0).density_kg_m3;
            let gross_area = std::f64::consts::FRAC_PI_4 * (*outer_diameter_mm / 1000.0).powi(2);
            let hole_area = f64::from(*hole_count)
                * std::f64::consts::FRAC_PI_4
                * ((*tube_od_mm + 0.4) / 1000.0).powi(2);
            let gross_kg = gross_area * (*thickness_mm / 1000.0) * ts_rho;
            let net_kg = (gross_area - hole_area).max(0.0) * (*thickness_mm / 1000.0) * ts_rho;
            let min_bridge = (*tube_pitch_mm - *tube_od_mm).max(0.0);

            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(gh_form_left_column_width(ui.available_width()));
                    gh_group_box(ui, "管板几何与钻孔参数", |ui| {
                        Grid::new("ts_form")
                            .num_columns(2)
                            .spacing([8.0, 5.0])
                            .show(ui, |ui| {
                                ui.label("名称:");
                                ui.text_edit_singleline(name);
                                ui.end_row();
                                ui.label("锻件材料:");
                                material_picker_ui(ui, "ts_mat", material, shell_mat, 130.0);
                                ui.end_row();
                                ui.label("管板外径 D(mm):");
                                ui.add(
                                    egui::DragValue::new(outer_diameter_mm)
                                        .range(250.0..=6000.0)
                                        .speed(10.0),
                                );
                                ui.end_row();
                                ui.label("管板厚度 δ(mm):");
                                ui.add(
                                    egui::DragValue::new(thickness_mm)
                                        .range(16.0..=400.0)
                                        .speed(2.0),
                                );
                                ui.end_row();
                                ui.label("管外径 / 管心距:");
                                ui.horizontal(|ui| {
                                    ui.add(
                                        egui::DragValue::new(tube_od_mm)
                                            .range(10.0..=60.0)
                                            .speed(1.0),
                                    );
                                    ui.label("/");
                                    ui.add_enabled(
                                        !lock_ts_pitch,
                                        egui::DragValue::new(tube_pitch_mm)
                                            .range(14.0..=90.0)
                                            .speed(1.0),
                                    );
                                });
                                ui.end_row();
                                ui.label("钻孔数量 (孔):");
                                ui.add(
                                    egui::DragValue::new(hole_count)
                                        .range(0..=30000)
                                        .speed(10.0),
                                );
                                ui.end_row();
                            });
                    });
                });
                ui.vertical(|ui| {
                    let ts_sheet_id =
                        egui::Id::NULL.with(("pv_dlg_sheet_tubesheet", edit_id.unwrap_or(0)));
                    let mut show_std_sheet = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("管板图示 / 国标图")
                                .size(10.5)
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            show_std_sheet = dialog_sheet_toggle_ui(ui, ctx, ts_sheet_id);
                        });
                    });
                    if show_std_sheet {
                        let params_hash = sheet_params_hash(|h| {
                            use std::hash::Hash;
                            name.hash(h);
                            outer_diameter_mm.to_bits().hash(h);
                            tube_od_mm.to_bits().hash(h);
                            tube_pitch_mm.to_bits().hash(h);
                            hole_count.hash(h);
                        });
                        render_dialog_sheet_preview(
                            ui,
                            ctx,
                            &DialogSheetPreviewSpec {
                                cache_id: ts_sheet_id,
                                tab_uid: 0,
                                params_hash,
                                view_kind: extra_view_kind::TUBESHEET,
                                desired_size: Vec2::new(235.0, 175.0),
                                enlarged_title: "固定管板与布管国标工程图纸 (GB/T 151)",
                            },
                            || {
                                build_tubesheet_dialog_sheet(
                                    name,
                                    *outer_diameter_mm,
                                    *tube_od_mm,
                                    *tube_pitch_mm,
                                    *hole_count,
                                )
                            },
                        );
                    } else {
                        let (rect, _) = diagrams::adaptive_diagram_rect(ui, 235.0, 185.0);
                        diagrams::draw_tubesheet_diagram(
                            ui.painter(),
                            rect,
                            *outer_diameter_mm,
                            *thickness_mm,
                            *tube_od_mm,
                            *tube_pitch_mm,
                            *hole_count,
                        );
                    }
                });
            });

            ui.add_space(4.0);
            gh_bottom_summary_bar(
                ui,
                "GB/T 151 管板摘要",
                &[
                    ("实心毛重", format!("{gross_kg:.1} kg"), false),
                    ("开孔净重", format!("{net_kg:.1} kg"), true),
                    ("管桥宽", format!("{min_bridge:.1} mm"), min_bridge < 4.5),
                ],
            );
            let mut errors = Vec::new();
            if name.trim().is_empty() {
                errors.push("元件名称不能为空".to_string());
            }
            if *tube_pitch_mm <= *tube_od_mm {
                errors.push("管心距必须大于换热管外径".to_string());
            }
            let mut warnings = Vec::new();
            if *tube_pitch_mm > *tube_od_mm && min_bridge < 4.5 {
                warnings.push(format!(
                    "管桥宽 {min_bridge:.1} mm 偏窄，注意 GB/T 151 最小管桥要求"
                ));
            }
            let can_confirm = gh_validation_banner(ui, &errors, &warnings);
            ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("pv_ts_can_confirm"), can_confirm));
        },
        |ui| {
            let can_confirm = ctx
                .data(|d| d.get_temp::<bool>(egui::Id::NULL.with("pv_ts_can_confirm")))
                .unwrap_or(true);
            super::dialog_footer_checked_buttons_ui(ui, is_edit, false, "确定", can_confirm)
        },
    )
    .unwrap_or(DialogAction::None);
    if matches!(action, DialogAction::Cancel | DialogAction::ConfirmClose) || !*keep_open {
        ctx.data_mut(|d| d.remove_temp::<StandardDrivenHeaderState>(std_id));
        clear_dialog_sheet_preview(
            ctx,
            egui::Id::NULL.with(("pv_dlg_sheet_tubesheet", edit_id.unwrap_or(0))),
        );
    } else {
        ctx.data_mut(|d| d.insert_temp(std_id, std_hdr));
    }

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
    )
    .then(|| {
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
                assembly_index,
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
    assembly_index: usize,
    design_p: f64,
    design_t: f64,
    shell_mat: Option<&str>,
    edit_id: Option<NodeId>,
    name: &mut String,
    material: &mut String,
    outer_diameter_mm: &mut f64,
    thickness_mm: &mut f64,
) -> (DialogAction, Option<EngineCommand>) {
    let std_id = egui::Id::NULL.with(("pv_flat_cover_std_hdr", edit_id.unwrap_or(0)));
    let is_edit = edit_id.is_some();
    let mat_q = exact_gb150_material(material, *thickness_mm, design_t);
    let area_m2 = std::f64::consts::FRAC_PI_4 * (*outer_diameter_mm / 1000.0).powi(2);
    let mass_kg = area_m2 * (*thickness_mm / 1000.0) * mat_q.density_kg_m3;
    // GB/T 150.3-2024 第 7 章非受弯平盖参考厚度（按当前文档设计压力 p 与材料 [σ]^t 速算，K=0.25 焊接平盖，K=0.30 螺栓平盖）
    let eff_p = design_p.max(0.1);
    let eff_st = mat_q.sigma_t_mpa.max(50.0);
    let ref_dc = (*outer_diameter_mm * 0.90).max(100.0);
    let ref_t_weld = ref_dc * (0.25 * eff_p / eff_st).sqrt();
    let ref_t_bolt = ref_dc * (0.30 * eff_p / eff_st).sqrt();
    let rec_std_thk = (ref_t_weld + 2.0).ceil().max(8.0);
    let mut std_hdr = load_dialog_std_hdr(
        ctx,
        std_id,
        "GB/T 150.3-2024",
        is_edit,
        (*thickness_mm - rec_std_thk).abs() > 0.1,
    );
    let action = crate::dialog_helpers::cad_floating_param_dialog(
        ctx,
        "flat_cover_param",
        "平盖封头 · GB/T 150.3-2024",
        [655.0, 425.0],
        keep_open,
        |ui| {
            let hdr_out =
                render_standard_driven_header(ui, "fc_std_hdr_cb", "封头", &mut std_hdr, true);
            if hdr_out.standard_applied {
                *thickness_mm = rec_std_thk;
            }
            if (*thickness_mm - rec_std_thk).abs() > 0.1 {
                render_conformance_banner(
                    ui,
                    &StandardConformance::ModifiedFromStandard {
                        base_standard: std_hdr.standard_code.clone(),
                        deviations: vec![DimDeviation {
                            field: "焊接平盖名义厚 δn".to_string(),
                            actual_mm: *thickness_mm,
                            standard_mm: rec_std_thk,
                        }],
                        custom_drawing_no: None,
                    },
                );
            }
            ui.add_space(3.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(gh_form_left_column_width(ui.available_width()));
                    gh_group_box(ui, "平盖几何与强度校核", |ui| {
                        Grid::new("fc_form")
                            .num_columns(2)
                            .spacing([8.0, 5.0])
                            .show(ui, |ui| {
                                ui.label("名称:");
                                ui.text_edit_singleline(name);
                                ui.end_row();
                                ui.label("材料:");
                                material_picker_ui(ui, "fc_mat", material, shell_mat, 140.0);
                                ui.end_row();
                                ui.label("外径 Do (mm):");
                                ui.horizontal_wrapped(|ui| {
                                    ui.add(
                                        egui::DragValue::new(outer_diameter_mm)
                                            .range(150.0..=6000.0)
                                            .speed(10.0),
                                    );
                                    for d in [400.0, 600.0, 800.0, 1000.0, 1200.0] {
                                        if ui
                                            .selectable_label(
                                                (*outer_diameter_mm - d).abs() < 1.0,
                                                format!("{d:.0}"),
                                            )
                                            .clicked()
                                        {
                                            *outer_diameter_mm = d;
                                        }
                                    }
                                });
                                ui.end_row();
                                ui.label("厚度 δn (mm):");
                                ui.add_enabled_ui(!std_hdr.lock_to_standard, |ui| {
                                    ui.horizontal_wrapped(|ui| {
                                        ui.add(
                                            egui::DragValue::new(thickness_mm)
                                                .range(8.0..=300.0)
                                                .speed(1.0),
                                        );
                                        if ui
                                            .small_button(format!(
                                                "焊接K=0.25({:.0})",
                                                ref_t_weld.ceil()
                                            ))
                                            .clicked()
                                        {
                                            *thickness_mm = (ref_t_weld + 2.0).ceil();
                                        }
                                        if ui
                                            .small_button(format!(
                                                "螺栓K=0.30({:.0})",
                                                ref_t_bolt.ceil()
                                            ))
                                            .clicked()
                                        {
                                            *thickness_mm = (ref_t_bolt + 2.0).ceil();
                                        }
                                    });
                                });
                                ui.end_row();
                            });
                    });
                });
                ui.vertical(|ui| {
                    let fc_sheet_id =
                        egui::Id::NULL.with(("pv_dlg_sheet_flat_cover", edit_id.unwrap_or(0)));
                    let mut show_std_sheet = false;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("平盖简图 / 国标图")
                                .size(10.5)
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            show_std_sheet = dialog_sheet_toggle_ui(ui, ctx, fc_sheet_id);
                        });
                    });
                    if show_std_sheet {
                        let params_hash = sheet_params_hash(|h| {
                            use std::hash::Hash;
                            outer_diameter_mm.to_bits().hash(h);
                            thickness_mm.to_bits().hash(h);
                            rec_std_thk.to_bits().hash(h);
                            material.hash(h);
                        });
                        render_dialog_sheet_preview(
                            ui,
                            ctx,
                            &DialogSheetPreviewSpec {
                                cache_id: fc_sheet_id,
                                tab_uid: 0,
                                params_hash,
                                view_kind: extra_view_kind::FLAT_COVER,
                                desired_size: Vec2::new(225.0, 150.0),
                                enlarged_title: "平盖封头与坡口国标工程图纸 (GB/T 150.3)",
                            },
                            || {
                                build_flat_cover_dialog_sheet(
                                    *outer_diameter_mm,
                                    *thickness_mm,
                                    rec_std_thk,
                                    "对接/焊接坡口",
                                    material,
                                )
                            },
                        );
                    } else {
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(225.0, 160.0), egui::Sense::hover());
                        diagrams::draw_flat_cover_diagram(
                            ui.painter(),
                            rect,
                            *outer_diameter_mm,
                            *thickness_mm,
                            ref_t_weld,
                        );
                    }
                });
            });
            ui.add_space(4.0);
            gh_bottom_summary_bar(
                ui,
                "GB/T 150.3 平盖摘要",
                &[
                    ("理论单重", format!("{mass_kg:.1} kg"), true),
                    ("展开面积", format!("{area_m2:.2} m²"), false),
                    (
                        "焊接计厚",
                        format!("≥ {ref_t_weld:.1} mm"),
                        *thickness_mm < ref_t_weld,
                    ),
                    ("许用应力", format!("[σ]^t={eff_st:.0} MPa"), false),
                ],
            );
            let mut errors = Vec::new();
            if name.trim().is_empty() {
                errors.push("元件名称不能为空".to_string());
            }
            let mut warnings = Vec::new();
            if *thickness_mm < ref_t_weld {
                warnings.push(format!(
                    "当前厚度 {thickness_mm:.1}mm 低于焊接平盖参考计算厚度 {ref_t_weld:.1}mm"
                ));
            }
            let can_confirm = gh_validation_banner(ui, &errors, &warnings);
            ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("pv_fc_can_confirm"), can_confirm));
        },
        |ui| {
            let can_confirm = ctx
                .data(|d| d.get_temp::<bool>(egui::Id::NULL.with("pv_fc_can_confirm")))
                .unwrap_or(true);
            super::dialog_footer_checked_buttons_ui(ui, is_edit, false, "确定", can_confirm)
        },
    )
    .unwrap_or(DialogAction::None);
    if matches!(action, DialogAction::Cancel | DialogAction::ConfirmClose) || !*keep_open {
        ctx.data_mut(|d| d.remove_temp::<StandardDrivenHeaderState>(std_id));
        clear_dialog_sheet_preview(
            ctx,
            egui::Id::NULL.with(("pv_dlg_sheet_flat_cover", edit_id.unwrap_or(0))),
        );
    } else {
        ctx.data_mut(|d| d.insert_temp(std_id, std_hdr));
    }

    let cmd = matches!(
        action,
        DialogAction::ApplyKeepOpen | DialogAction::ConfirmClose
    )
    .then(|| {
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
                assembly_index,
                name: name.clone(),
                material: material.clone(),
                kind,
                visual: PartVisual::rgb(138, 158, 186),
            }
        }
    });
    (action, cmd)
}
