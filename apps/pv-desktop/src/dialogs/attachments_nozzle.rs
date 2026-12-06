//! 工艺接管与人孔三段式参数对话框（含 HG/T 20592/20615/20623 法兰、补强圈与 DRC-3 外伸联动）

use super::*;
use crate::dialog_helpers::{
    TypeDiagramParams, manhole_type_options, override_banner_ui, spec_field_row_ui,
    spec_form_notes_save, spec_form_session, type_picker_button_ui, vessel_flange_type_options,
};
use pv_standards::{StandardConformance, check_elbow_conformance, check_pipe_flange_conformance};
use std::sync::Mutex;

/// 型式选择器设备法兰代号 → 管法兰型式对应（甲型平焊↔板式平焊 PL、乙型平焊↔带颈平焊 SO、长颈对焊↔WN 带颈对焊，型式系列对应设计惯例）
fn vessel_option_to_pipe_flange(id: &str) -> Option<FlangeType> {
    match id {
        "A" => Some(FlangeType::PlateWeld),
        "B" => Some(FlangeType::SlipOn),
        "WN" => Some(FlangeType::WeldNeck),
        _ => None,
    }
}

/// 骨架写回辅助：表单文本偏离播种基线时落回弹窗字段（行编辑/联动刷新生效，直接编辑不受影响）
fn spec_wb_text(
    form: &crate::dialog_helpers::SpecFormState,
    code: &str,
    seed: &str,
    target: &mut String,
) {
    if form.text(code) != Some(seed)
        && let Some(v) = form.text(code)
    {
        *target = v.to_string();
    }
}

/// 纯函数：解析接管/人孔弹窗首帧落地页签；当外部种子未指定且为「法兰人孔」入口时直达 Tab 3（人孔/手孔）
#[must_use]
pub(crate) fn initial_nozzle_dialog_tab(seed: Option<usize>, is_manhole: bool) -> usize {
    if let Some(t) = seed {
        t.min(3)
    } else if is_manhole {
        3
    } else {
        0
    }
}

/// 辅助：从元件参数弹窗左下角一键直达企业复用元件库入库页签（并自动聚焦当前节点）
pub(crate) fn open_enterprise_library_capture_for_node(
    app: &mut PvStudioApp,
    node_id: Option<NodeId>,
) {
    if let Some(id) = node_id
        && let Some(tab) = app.engine.current_mut()
    {
        tab.selected_node = Some(id);
    }
    let mut ent = crate::enterprise_db_dialog::EnterpriseDbDialogState::load_for_app(app);
    ent.active_tab = crate::enterprise_db_dialog::EnterpriseDbTab::ReusableComponents;
    app.dialogs.project_dialog = Some(crate::project_dialogs::ProjectDialog::EnterpriseDb(
        Box::new(ent),
    ));
}

/// VCAD 管口 5 类内附件选项映射（名称 ↔ 内核防冲/破涡/导流/缓冲结构体映射）
const VCAD_NOZZLE_INTERNALS: [(&str, InternalBaffleKind); 5] = [
    ("防涡流板", InternalBaffleKind::VortexBreaker),
    ("防冲挡板", InternalBaffleKind::ImpingementPlate),
    ("支撑筋板", InternalBaffleKind::ShellOverflowBaffle),
    ("气体出口挡板", InternalBaffleKind::HelicalGuideVane),
    ("缓冲板", InternalBaffleKind::DistributorPipe),
];

const ELBOW_STANDARD_OPTIONS: [&str; 4] = [
    "GB/T 12459-2017",
    "HG/T 20592-2009",
    "SH/T 3408-2022",
    "企标衬氟/PO弯头",
];

/// 将顶栏「执行标准」选择器选中的管法兰标准同步回管口状态字段（含大口径 HG/T 20623 前缀适配）
fn sync_pipe_flange_standard_from_code(
    selected_code: &str,
    flange_standard_code: &mut String,
    flange_standard: &mut FlangeStandard,
    flange_type: &mut FlangeType,
    flange_type_raw: &mut String,
    pn_mpa: &mut f64,
    class_rating: u32,
) {
    let trimmed = selected_code.trim();
    let matched = PIPE_FLANGE_STANDARD_OPTIONS.iter().find(|(code, _, _, _)| {
        code.eq_ignore_ascii_case(trimmed) || (trimmed.contains("20623") && code.contains("20623A"))
    });
    if let Some((code, _, raw_std, is_cls)) = matched {
        *flange_standard_code = (*code).to_string();
        *flange_standard = *raw_std;
        let allowed = flange_types_for_standard(*raw_std);
        if !allowed.contains(flange_type) || FlangeType::from_code(flange_type_raw).is_none() {
            *flange_type = FlangeType::WeldNeck;
            *flange_type_raw = "WN".to_string();
        }
        if *is_cls {
            *pn_mpa = class_to_pn_mpa(class_rating);
        } else if *pn_mpa <= 0.0 {
            *pn_mpa = 1.6;
        }
    } else if !trimmed.is_empty() {
        *flange_standard_code = trimmed.to_string();
        if *pn_mpa <= 0.0 {
            *pn_mpa = 1.6;
        }
    }
}

/// 综合几何查表与执行标准下拉生成弯头标准符合性状态（选非 GB/T 12459 时显式标非标）
fn effective_elbow_conformance(
    std_elbow: Option<&'static pv_standards::ElbowSpec>,
    elbow_standard: &str,
    is_short: bool,
    bend_r: f64,
) -> StandardConformance {
    let std_trimmed = elbow_standard.trim();
    let base_conf = check_elbow_conformance(
        std_elbow,
        if std_trimmed.is_empty() {
            "GB/T 12459-2017"
        } else {
            std_trimmed
        },
        is_short,
        false,
        None,
        Some(bend_r),
        None,
    );
    if std_trimmed.is_empty() || std_trimmed == "GB/T 12459-2017" {
        return base_conf;
    }
    if std_trimmed.contains("企标") {
        return StandardConformance::CustomNonStandard {
            reason: format!("企业标准弯头（{std_trimmed}），非国标 GB/T 12459-2017"),
            custom_drawing_no: None,
        };
    }
    let deviations = match base_conf {
        StandardConformance::ModifiedFromStandard { deviations, .. } => deviations,
        _ => Vec::new(),
    };
    StandardConformance::ModifiedFromStandard {
        base_standard: "GB/T 12459-2017".to_string(),
        deviations,
        custom_drawing_no: Some(std_trimmed.to_string()),
    }
}

/// 高惠 PV「沿用上次数据」记忆结构（跨弹窗打开保留最近一次提交的管口工艺与分材配置）
#[derive(Debug, Clone)]
struct LastNozzleRecall {
    material: String,
    dn_mm: f64,
    wall_thickness_mm: f64,
    pn_mpa: f64,
    has_repad: bool,
    flange_standard: FlangeStandard,
    flange_type: FlangeType,
    class_rating: u32,
    facing: String,
    flange_material: String,
    repad_material: String,
    internal_projection_mm: f64,
    eccentricity_mm: f64,
    has_blind_flange: bool,
    has_mating_fasteners: bool,
    has_elbow: bool,
}

static LAST_NOZZLE_RECALL: Mutex<Option<LastNozzleRecall>> = Mutex::new(None);

/// 管法兰/人孔 4 页签弹窗的瞬态 UI 状态（仅保留页签索引、图元预览模式与 H1↔L1 临时换算值，其余业务字段已持久化至 pv-model::NozzleFlangeSpec）
#[derive(Debug, Clone)]
struct NozzleDialogUiState {
    /// 0=法兰和接管, 1=几何定位/弯头, 2=配对法兰盖, 3=人孔/手孔
    tab: usize,
    /// 预览模式：0=随页签智能切换, 1=接管装配图, 2=管法兰剖面, 3=人孔双视图
    preview_mode: u8,
    manhole_h1_mm: f64,
    /// 首次打开时把焦点落到名称输入框
    focus_name: bool,
    /// 弯头执行标准下拉选择（不再写死 GB/T 12459-2017）
    elbow_standard: String,
    /// VCAD 管口 5 类内附件配置开关及型号索引（0..5）
    attach_internal_baffle: bool,
    internal_baffle_idx: usize,
    internal_baffle_size_mm: f64,
    internal_baffle_thk_mm: f64,
}

impl Default for NozzleDialogUiState {
    fn default() -> Self {
        Self {
            tab: 0,
            preview_mode: 0,
            manhole_h1_mm: 250.0,
            focus_name: true,
            elbow_standard: "GB/T 12459-2017".to_string(),
            attach_internal_baffle: false,
            internal_baffle_idx: 0,
            internal_baffle_size_mm: 200.0,
            internal_baffle_thk_mm: 8.0,
        }
    }
}

#[allow(unused_mut, unused_variables)]
pub(super) fn try_show_nozzle_dialog(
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
    let mut handled = true;

    match dlg {
        ActiveDialog::Nozzle {
            edit_id,
            name,
            material,
            dn_mm,
            projection_mm,
            wall_thickness_mm,
            axial_offset_mm,
            from_end,
            angle_deg,
            has_repad,
            pn_mpa,
            is_manhole,
            flange_standard,
            flange_standard_code,
            flange_type,
            flange_type_raw,
            class_rating,
            facing,
            flange_material,
            repad_material,
            internal_projection_mm,
            eccentricity_mm,
            has_blind_flange,
            has_mating_fasteners,
            has_elbow,
            service_purpose,
            reinforce_type,
            tilt_angle_deg,
            elbow_radius_kind,
            elbow_orient_deg,
            manhole_open_dir,
            manhole_open_angle_deg,
            manhole_standard,
            manhole_facing,
            generate_part_drawing,
        } => {
            #[allow(deprecated)]
            let noz_ui_id = egui::Id::new("pv_nozzle_4tab_gh_ui");
            let (mut noz_ui, noz_ui_fresh) =
                ctx.data_mut(|d| match d.get_temp::<NozzleDialogUiState>(noz_ui_id) {
                    Some(existing) => (existing, false),
                    None => (NozzleDialogUiState::default(), true),
                });
            // 二次编辑人孔时按持久化 NozzleFlangeSpec.manhole_h1_mm 回填瞬态 H1：
            // 反建（from_attachment）不携带 H1，若不回填，确认提交会用 250.0 默认值
            // 覆盖上次保存的人孔总高（E0 往返门禁发现的字段丢失，见 roundtrip_tests.rs）
            if noz_ui_fresh && let Some(id) = *edit_id {
                if let Some(att) = app.engine.current().and_then(|t| t.doc.find_attachment(id))
                    && let AttachmentKind::Nozzle { flange_spec, .. } = &att.kind
                {
                    if flange_spec.manhole_h1_mm > 0.0 {
                        noz_ui.manhole_h1_mm = flange_spec.manhole_h1_mm;
                    }
                    if !flange_spec.elbow_standard.trim().is_empty() {
                        noz_ui.elbow_standard = flange_spec.elbow_standard.clone();
                    }
                }
            }
            if noz_ui_fresh {
                noz_ui.internal_baffle_size_mm = (*dn_mm * 1.4).max(160.0);
                // 票1 E6① + 票2 T2-C：双击子件种子优先，其次从 Ribbon/菜单打开法兰人孔直达 Tab 3
                noz_ui.tab = initial_nozzle_dialog_tab(
                    app.dialogs.active_dialog_initial_tab.take(),
                    *is_manhole,
                );
            } else if let Some(seed_tab) = app.dialogs.active_dialog_initial_tab.take() {
                noz_ui.tab = seed_tab.min(3);
            }
            let title = if *is_manhole {
                "法兰人孔与开孔 · HG/T 21515~21526 / 21596"
            } else {
                "管法兰 / 工艺接管 · HG/T 20592 / GB/T 9124 / SH/T 3406"
            };
            let pctx = resolve_parent_context(app, *edit_id);
            let host_kind_label: &'static str = pctx
                .as_ref()
                .and_then(|p| {
                    app.engine
                        .current()
                        .and_then(|t| t.doc.find_main(p.parent_id))
                        .map(|m| match m.kind {
                            MainComponentKind::EllipticalHead { .. }
                            | MainComponentKind::SphericalDishedHead { .. }
                            | MainComponentKind::SphereShell { .. } => "EllipticalHead",
                            MainComponentKind::Cone { .. } => "Cone",
                            _ => "Cylinder",
                        })
                })
                .unwrap_or("Cylinder");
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
                            | MainComponentKind::SphereShell { thickness_mm, .. }
                            | MainComponentKind::Skirt { thickness_mm, .. }
                            | MainComponentKind::Cone { thickness_mm, .. } => thickness_mm,
                            _ => 0.0,
                        })
                        .unwrap_or(0.0);
                    p.parent_di_mm * 0.5 + thk
                })
                .unwrap_or(0.0);
            let is_class_std =
                is_class_flange_standard_code(flange_standard_code, *flange_standard);
            let query_pressure = if is_class_std {
                *class_rating as f64
            } else {
                *pn_mpa * 10.0
            };
            let std_flg_lookup = if (*pn_mpa > 0.0 || is_class_std)
                && FlangeType::from_code(flange_type_raw).is_some()
            {
                StandardsCatalog::find_flange_by_standard_name(
                    flange_standard_code,
                    *flange_type,
                    query_pressure,
                    *dn_mm,
                )
            } else {
                None
            };
            let std_flg = std_flg_lookup.as_ref().map(|x| x.record);
            let blind_flg = if *has_blind_flange && (*pn_mpa > 0.0 || is_class_std) {
                StandardsCatalog::find_flange_by_standard_name(
                    flange_standard_code,
                    FlangeType::Blind,
                    query_pressure,
                    *dn_mm,
                )
                .map(|x| x.record)
            } else {
                None
            };
            let active_mh_std = if manhole_standard.trim().is_empty() {
                None
            } else {
                Some(manhole_standard.as_str())
            };
            let active_mh_face = if manhole_facing.trim().is_empty() {
                None
            } else {
                Some(manhole_facing.as_str())
            };
            let matched_mh = StandardsCatalog::find_manhole_handhole_exact(
                false,
                active_mh_std,
                active_mh_face,
                dn_mm.round() as u32,
                *pn_mpa,
            );

            // ② 表驱动骨架（第二批迁移）：人孔 / 接管法兰 / 补强圈三段规格组与会话
            let noz_key = egui::Id::NULL.with(("pv_noz_spec", edit_id.unwrap_or(0)));
            let (noz_flg_key, noz_flg_trig_key) = (noz_key.with("flg"), noz_key.with("flg_t"));
            let (noz_mh_key, noz_mh_trig_key) = (noz_key.with("mh"), noz_key.with("mh_t"));
            let (noz_rp_key, noz_rp_trig_key) = (noz_key.with("rp"), noz_key.with("rp_t"));
            let dn_u = dn_mm.round() as u32;
            let mut flg_group = pv_standards::nozzle_flange_field_spec_group(
                *flange_standard,
                flange_standard_code,
                *flange_type,
                query_pressure,
                dn_u,
                flange_material,
            );
            let mut flg_form =
                spec_form_session(ctx, noz_flg_key, Some(noz_flg_trig_key), &flg_group, &[]);
            flg_form.values.set_text("flange_type", flange_type_raw);
            flg_form.values.set_text("facing", facing);
            flg_form.values.set_text("flange_material", flange_material);
            let mut mh_group = pv_standards::manhole_field_spec_group(
                manhole_standard,
                manhole_facing,
                dn_u,
                *pn_mpa,
            );
            let mut mh_form =
                spec_form_session(ctx, noz_mh_key, Some(noz_mh_trig_key), &mh_group, &[]);
            mh_form.values.set_text("manhole_facing", manhole_facing);
            mh_form
                .values
                .set_text("manhole_open_dir", manhole_open_dir);
            let mut rp_group =
                pv_standards::repad_field_spec_group(dn_u, reinforce_type, repad_material);
            let mut rp_form =
                spec_form_session(ctx, noz_rp_key, Some(noz_rp_trig_key), &rp_group, &[]);
            // 无补强 = 配置切换口径；有补强且型式为空时按既有弹窗默认补强圈口径
            let rp_mode = if *has_repad && !reinforce_type.trim().is_empty() {
                reinforce_type.as_str()
            } else if *has_repad {
                "补强圈"
            } else {
                "无补强"
            };
            rp_form.values.set_text("reinforce_type", rp_mode);
            rp_form.values.set_text("repad_material", repad_material);
            // 播种基线：骨架写回以「偏离基线」为准（行编辑/联动刷新生效，直接编辑不受影响）
            let flg_seed_type = flange_type_raw.clone();
            let flg_seed_facing = flg_form.text("facing").unwrap_or_default().to_owned();
            let flg_seed_mat = flg_form
                .text("flange_material")
                .unwrap_or_default()
                .to_owned();
            let mh_seed_facing = mh_form
                .text("manhole_facing")
                .unwrap_or_default()
                .to_owned();
            let mh_seed_dir = mh_form
                .text("manhole_open_dir")
                .unwrap_or_default()
                .to_owned();
            let rp_seed_type = rp_form
                .text("reinforce_type")
                .unwrap_or_default()
                .to_owned();
            let rp_seed_mat = rp_form
                .text("repad_material")
                .unwrap_or_default()
                .to_owned();

            let is_edit = edit_id.is_some();
            let std_id = egui::Id::NULL.with(("pv_nozzle_std_hdr", edit_id.unwrap_or(0)));
            let init_flg_conf =
                check_pipe_flange_conformance(std_flg, flange_standard_code, None, false);
            let cur_elbow_conf = if *has_elbow {
                let std_elbow = pv_standards::find_elbow(dn_mm.round() as u32);
                let is_short = elbow_radius_kind.eq_ignore_ascii_case("SR");
                let bend_r = pv_standards::elbow_bend_radius_mm(*dn_mm, elbow_radius_kind.as_str());
                Some(effective_elbow_conformance(
                    std_elbow,
                    noz_ui.elbow_standard.as_str(),
                    is_short,
                    bend_r,
                ))
            } else {
                None
            };
            let mut std_hdr = ctx
                .data_mut(|d| d.get_temp::<StandardDrivenHeaderState>(std_id))
                .unwrap_or_else(|| {
                    let mut s = StandardDrivenHeaderState::new(flange_standard_code);
                    if is_edit
                        && (init_flg_conf.is_non_standard()
                            || cur_elbow_conf
                                .as_ref()
                                .is_some_and(StandardConformance::is_non_standard))
                    {
                        s.lock_to_standard = false;
                    }
                    s
                });
            let btn_lbl = "确定";
            let can_confirm_cell = std::cell::Cell::new(true);
            let mut open_ent_capture = false;
            let act = crate::dialog_helpers::cad_floating_param_dialog(
                ctx,
                "nozzle_param",
                title,
                [720.0, 600.0],
                &mut keep_open,
                |ui| {
                    let mut errors = Vec::new();
                    if name.trim().is_empty() { errors.push("元件名称不能为空".to_string()); }
                    if *dn_mm <= 0.0 { errors.push("DN 必须大于 0".to_string()); }
                    if *wall_thickness_mm <= 0.0 { errors.push("壁厚必须大于 0".to_string()); }
                    let hdr_type_label = if *is_manhole || noz_ui.tab == 3 { "人孔" } else { "接管" };
                    let hdr_out = render_standard_driven_header(
                        ui,
                        "noz_std_hdr_cb",
                        hdr_type_label,
                        &mut std_hdr,
                        std_flg.is_some(),
                    );
                    if hdr_out.standard_applied {
                        sync_pipe_flange_standard_from_code(
                            &std_hdr.standard_code,
                            flange_standard_code,
                            flange_standard,
                            flange_type,
                            flange_type_raw,
                            pn_mpa,
                            *class_rating,
                        );
                        *wall_thickness_mm = recommended_nozzle_wall_mm(*dn_mm);
                        // 「按标准同步」= 回归标准口径：骨架镜像并解除覆盖标记，随后按新标准联动刷新
                        flg_form.values.set_text("flange_type", flange_type_raw);
                        flg_form.values.set_text("facing", facing);
                        flg_form.touched.remove("flange_type");
                        flg_form.touched.remove("facing");
                        ctx.data_mut(|d| d.insert_temp(noz_flg_trig_key, true));
                    }
                    let mut banner_warnings = Vec::new();
                    if *pn_mpa > 0.0 || is_class_std {
                        let conf = check_pipe_flange_conformance(std_flg, flange_standard_code, None, false);
                        match conf {
                            StandardConformance::ModifiedFromStandard {
                                base_standard,
                                deviations,
                                ..
                            } => {
                                banner_warnings.push(format!(
                                    "管法兰偏离 {base_standard}（BOM 将标红注明“非标(改自 {base_standard})”）：共 {} 项",
                                    deviations.len()
                                ));
                            }
                            StandardConformance::CustomNonStandard { reason, .. } => {
                                banner_warnings.push(format!(
                                    "当前规格未在 {flange_standard_code} 匹配（{reason}，BOM 将标注“非标(按图)”）"
                                ));
                            }
                            StandardConformance::StandardExact { .. } => {}
                        }
                    }
                    if let Some(ref econf) = cur_elbow_conf
                        && econf.is_non_standard()
                    {
                        let desc = econf
                            .format_deviation_summary()
                            .unwrap_or_else(|| econf.format_standard_column());
                        banner_warnings.push(format!(
                            "弯头非标准件（{}）：{desc}",
                            econf.format_standard_column()
                        ));
                    }
                    can_confirm_cell.set(gh_validation_banner(ui, &errors, &banner_warnings));
                    // 顶部母壳上下文 + 无法兰一键切换 + 沿用上次数据
                    ui.horizontal_wrapped(|ui| {
                        render_parent_el_banner(ui, pctx.as_ref(), *axial_offset_mm);
                        let mut no_flange = *pn_mpa <= 0.0 && !is_class_std;
                        if ui
                            .checkbox(&mut no_flange, "无法兰")
                            .on_hover_text("勾选后按无焊法兰直管套管建模 (PN=0)")
                            .changed()
                        {
                            if no_flange {
                                *flange_standard = FlangeStandard::Hgt20592_2009;
                                *pn_mpa = 0.0;
                                *has_blind_flange = false;
                                *has_mating_fasteners = false;
                            } else {
                                *pn_mpa = 1.6;
                            }
                        }
                        ui.checkbox(generate_part_drawing, "生成部件详图")
                            .on_hover_text("勾选后在 2D 独立部件图集（A3 DXF/DWG）中为本管口/人孔生成独立部件详图");
                        if edit_id.is_none()
                            && let Ok(guard) = LAST_NOZZLE_RECALL.lock()
                            && let Some(last) = guard.as_ref()
                            && ui
                                .small_button("沿用上次数据")
                                .on_hover_text("回填上一次提交接管的 DN/PN/壁厚/法兰标准与分材配置")
                                .clicked()
                        {
                            *material = last.material.clone();
                            *dn_mm = last.dn_mm;
                            *wall_thickness_mm = last.wall_thickness_mm;
                            *pn_mpa = last.pn_mpa;
                            *has_repad = last.has_repad;
                            *flange_standard = last.flange_standard;
                            *flange_type = last.flange_type;
                            *class_rating = last.class_rating;
                            *facing = last.facing.clone();
                            *flange_material = last.flange_material.clone();
                            *repad_material = last.repad_material.clone();
                            *internal_projection_mm = last.internal_projection_mm;
                            *eccentricity_mm = last.eccentricity_mm;
                            *has_blind_flange = last.has_blind_flange;
                            *has_mating_fasteners = last.has_mating_fasteners;
                            *has_elbow = last.has_elbow;
                        }
                    });
                    ui.add_space(4.0);

                    // 高惠 4 页签栏
                    gh_tab_bar(
                        ui,
                        &mut noz_ui.tab,
                        &["法兰和接管", "几何定位/弯头", "配对法兰盖", "人孔/手孔"],
                    );

                    ui.horizontal(|ui| {
                        // 左侧主配置区（按页签切换）
                        ui.vertical(|ui| {
                            ui.set_width(gh_form_left_column_width(ui.available_width()));
                            match noz_ui.tab {
                                0 => {
                                    gh_group_box(ui, "基本位号、用途与接管规格", |ui| {
                                        Grid::new("noz_tab0_base").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                            ui.label("位号 / 用途:");
                                            ui.horizontal(|ui| {
                                                let name_resp = ui.add(egui::TextEdit::singleline(name).desired_width(115.0));
                                                if noz_ui.focus_name {
                                                    name_resp.request_focus();
                                                    noz_ui.focus_name = false;
                                                }
                                                egui::ComboBox::from_id_salt("noz_purpose_cb")
                                                    .selected_text(if service_purpose.is_empty() {
                                                        "管口用途..."
                                                    } else {
                                                        service_purpose.as_str()
                                                    })
                                                    .width(100.0)
                                                    .show_ui(ui, |ui| {
                                                        for p in [
                                                            "物料入口", "物料出口", "气相出口", "排净口", "放空口",
                                                            "压力表口", "温度计口", "液位计口", "人孔", "安全阀口",
                                                        ] {
                                                            if ui.selectable_label(service_purpose == p, p).clicked() {
                                                                *service_purpose = p.to_string();
                                                                let base = name.split('(').next().unwrap_or(name).trim();
                                                                *name = format!("{base}({p})");
                                                                if p == "人孔" {
                                                                    *is_manhole = true;
                                                                }
                                                            }
                                                        }
                                                    });
                                                ui.checkbox(is_manhole, "人孔");
                                            });
                                            ui.end_row();
                                            ui.label("接管材料:");
                                            material_picker_ui(ui, "noz_mat", material, shell_mat.as_deref(), 145.0);
                                            ui.end_row();
                                            ui.label("公称直径 DN:");
                                            ui.vertical(|ui| {
                                                ui.add(egui::DragValue::new(dn_mm).range(15.0..=1600.0).speed(10.0));
                                                crate::dialog_helpers::gh_quick_picks_row(ui, |ui| {
                                                    for d in [50.0, 80.0, 100.0, 150.0, 200.0, 300.0, 450.0, 500.0] {
                                                        let active = (*dn_mm - d).abs() < 1.0;
                                                        if ui.selectable_label(active, format!("{d:.0}")).clicked() {
                                                            *dn_mm = d;
                                                            if d >= 450.0 { *has_repad = true; }
                                                            // DN 变更 = 法兰/人孔/补强三段联动触发键
                                                            ctx.data_mut(|dd| {
                                                                for key in [noz_flg_trig_key, noz_mh_trig_key, noz_rp_trig_key] {
                                                                    dd.insert_temp(key, true);
                                                                }
                                                            });
                                                        }
                                                    }
                                                });
                                            });
                                            ui.end_row();
                                            ui.label("接管壁厚 δ:");
                                            ui.horizontal_wrapped(|ui| {
                                                ui.add(egui::DragValue::new(wall_thickness_mm).range(3.0..=60.0).speed(0.5).suffix("mm"));
                                                if let Some(sch) = pv_engine::lookup_pipe_schedule(dn_mm.round() as u32) {
                                                    ui.menu_button("SCH>>", |ui| {
                                                        ui.label(
                                                        RichText::new(format!("DN{} 外径 Ia={:.1} / Ib={:.1}", sch.dn_mm, sch.od_ia_mm, sch.od_ib_mm))
                                                            .size(10.5)
                                                            .strong(),
                                                    );
                                                        for (slbl, wt) in [
                                                            ("SCH20", sch.sch20_mm),
                                                            ("SCH40 / STD", sch.sch40_mm),
                                                            ("SCH80 / XS", sch.sch80_mm),
                                                            ("SCH160", sch.sch160_mm),
                                                        ] {
                                                            if ui.button(format!("{slbl}: {wt:.2} mm")).clicked() {
                                                                *wall_thickness_mm = wt.ceil().max(3.0);
                                                                ui.close();
                                                            }
                                                        }
                                                    });
                                                }
                                                if ui.small_button("同步推荐壁厚").clicked() {
                                                    *wall_thickness_mm = recommended_nozzle_wall_mm(*dn_mm);
                                                }
                                            });
                                            ui.end_row();
                                        });
                                    });
                                    ui.add_space(4.0);
                                    gh_group_box(ui, "管法兰标准、压力等级与密封面", |ui| {
                        if FlangeStandard::from_standard_name(
                            flange_standard_code,
                            is_class_std,
                        )
                        .is_none()
                        {
                            ui.colored_label(
                                Color32::from_rgb(176, 82, 20),
                                format!("法兰标准「{}」未识别，保留原值且不参与标准查表。", if flange_standard_code.trim().is_empty() { "未指定" } else { flange_standard_code.as_str() }),
                            );
                        }
                        if FlangeType::from_code(flange_type_raw).is_none() {
                            ui.colored_label(
                                Color32::from_rgb(176, 82, 20),
                                format!("法兰型式「{}」未识别，保留原值且不参与标准查表。", if flange_type_raw.trim().is_empty() { "未指定" } else { flange_type_raw.as_str() }),
                            );
                        }
                                        Grid::new("noz_tab0_flg").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                            ui.label("法兰标准:");
                                            egui::ComboBox::from_id_salt("noz_flange_std_cb")
                                                .selected_text(flange_standard_label_by_code(
                                                    flange_standard_code,
                                                    *flange_standard,
                                                ))
                                                .width(178.0)
                                                .show_ui(ui, |ui| {
                                                    for (code, lbl, raw_std, is_cls) in PIPE_FLANGE_STANDARD_OPTIONS {
                                                        let sel = flange_standard_code.eq_ignore_ascii_case(code);
                                                        if ui.selectable_label(sel, lbl).clicked() {
                                                            *flange_standard_code = code.to_string();
                                                            *flange_standard = raw_std;
                                                            std_hdr.standard_code = code.to_string();
                                                            let allowed = flange_types_for_standard(raw_std);
                                                            if !allowed.contains(flange_type) || FlangeType::from_code(flange_type_raw).is_none() {
                                                                *flange_type = FlangeType::WeldNeck;
                                                                *flange_type_raw = "WN".to_string();
                                                            }
                                                            if is_cls {
                                                                *pn_mpa = class_to_pn_mpa(*class_rating);
                                                            }
                                                            ctx.data_mut(|d| {
                                                                d.insert_temp(noz_flg_trig_key, true);
                                                                d.insert_temp(noz_mh_trig_key, true);
                                                            });
                                                        }
                                                    }
                                                });
                                            ui.end_row();
                                            // 法兰型式骨架行（真源允许型式枚举集；DN/PN 变更按原表联动带出，覆盖字段不刷）
                                            if spec_field_row_ui(ui, &flg_group, &mut flg_form, "flange_type", true) {
                                                ctx.data_mut(|d| d.insert_temp(noz_flg_trig_key, true));
                                            }
                                            ui.end_row();
                                            // ③ 公共型式选择器（复用第一批设备法兰 TypeOption + 正视/俯视/剖视示意图）
                                            let ft_opts: Vec<_> = vessel_flange_type_options(
                                                (*pn_mpa * 10.0).round().max(1.0) as u32,
                                                dn_u,
                                            )
                                            .into_iter()
                                            .filter(|o| vessel_option_to_pipe_flange(&o.id).is_some_and(|ft| flange_types_for_standard(*flange_standard).contains(&ft)))
                                            .collect();
                                            if !ft_opts.is_empty()
                                                && std_flg.is_none_or(|flange| flange.total_height.is_some())
                                            {
                                                ui.label("型式示意选型:");
                                                ui.horizontal(|ui| {
                                                    let tp_key = egui::Id::NULL.with(("pv_noz_ft_type_picker", edit_id.unwrap_or(0)));
                                                    let mut sel = match *flange_type {
                                                        FlangeType::PlateWeld => "A".to_string(),
                                                        FlangeType::SlipOn => "B".to_string(),
                                                        FlangeType::WeldNeck => "WN".to_string(),
                                                        _ => String::new(),
                                                    };
                                                    let params = TypeDiagramParams {
                                                        dn_mm: *dn_mm,
                                                        pn_mpa: *pn_mpa,
                                                        facing: facing.clone(),
                                                        flange_od_mm: std_flg.map_or(*dn_mm + 90.0, |f| f.flange_od),
                                                        bolt_circle_mm: std_flg.map_or(*dn_mm * 0.92, |f| f.bolt_circle),
                                                        thickness_mm: std_flg.map_or(22.0, |f| f.flange_thickness),
                                                        total_height_mm: std_flg
                                                            .and_then(|flange| flange.total_height)
                                                            .unwrap_or(55.0),
                                                        bolt_count: std_flg.map_or(16, |f| f.bolt_count),
                                                        bolt_label: std_flg.map_or_else(|| "M16".to_string(), |f| f.bolt_spec.to_string()),
                                                        ..TypeDiagramParams::default()
                                                    };
                                                    if type_picker_button_ui(ui, tp_key, &ft_opts, &mut sel, &params)
                                                        && let Some(ft) = vessel_option_to_pipe_flange(&sel)
                                                    {
                                                        *flange_type = ft;
                                                        *flange_type_raw = flange_type_code(ft).to_string();
                                                        // 显式选型 = 回归标准选型口径（镜像骨架并解除覆盖标记）
                                                        flg_form.values.set_text("flange_type", flange_type_raw);
                                                        flg_form.touched.remove("flange_type");
                                                    }
                                                });
                                                ui.end_row();
                                            } else if !ft_opts.is_empty() {
                                                ui.label("标准表未提供总高 H，型式示意暂不可用");
                                                ui.end_row();
                                            }
                                            if is_class_std {
                                                ui.label("Class / 等效PN:");
                                                ui.horizontal_wrapped(|ui| {
                                                    for c in [150_u32, 300, 600, 900, 1500] {
                                                        if ui.selectable_label(*class_rating == c, format!("CL{c}")).clicked() {
                                                            *class_rating = c;
                                                            *pn_mpa = class_to_pn_mpa(c);
                                                            // Class 变更 = 法兰/人孔联动触发键
                                                            ctx.data_mut(|d| {
                                                                d.insert_temp(noz_flg_trig_key, true);
                                                                d.insert_temp(noz_mh_trig_key, true);
                                                            });
                                                        }
                                                    }
                                                    if ui
                                                        .add(egui::DragValue::new(pn_mpa).range(0.0..=42.0).speed(0.1).suffix("MPa"))
                                                        .changed()
                                                    {
                                                        ctx.data_mut(|d| d.insert_temp(noz_flg_trig_key, true));
                                                    }
                                                });
                                                ui.end_row();
                                            } else {
                                                ui.label("公称压力 PN:");
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.add(egui::DragValue::new(pn_mpa).range(0.0..=25.0).speed(0.1).suffix("MPa"));
                                                    for (lbl, p) in [("无", 0.0), ("0.6", 0.6), ("1.0", 1.0), ("1.6", 1.6), ("2.5", 2.5), ("4.0", 4.0)] {
                                                        if ui.selectable_label((*pn_mpa - p).abs() < 0.02, lbl).clicked() {
                                                            *pn_mpa = p;
                                                            ctx.data_mut(|dd| {
                                                                dd.insert_temp(noz_flg_trig_key, true);
                                                                dd.insert_temp(noz_mh_trig_key, true);
                                                            });
                                                        }
                                                    }
                                                });
                                                ui.end_row();
                                            }
                                            // 密封面骨架行（表驱动枚举集；DN/PN 变更按标准口径联动，覆盖字段不刷）
                                            if spec_field_row_ui(ui, &flg_group, &mut flg_form, "facing", true) {
                                                ctx.data_mut(|d| d.insert_temp(noz_flg_trig_key, true));
                                            }
                                            ui.end_row();
                                            // 法兰材料骨架行（覆盖橙行）+ GB/T 150 材料快选（选中即镜像进骨架）
                                            ui.horizontal(|ui| {
                                                let _ = spec_field_row_ui(ui, &flg_group, &mut flg_form, "flange_material", true);
                                                let mat_before = flg_form.text("flange_material").unwrap_or_default().to_owned();
                                                material_picker_ui(ui, "noz_flg_mat", flange_material, shell_mat.as_deref(), 96.0);
                                                if *flange_material != mat_before {
                                                    flg_form.values.set_text("flange_material", flange_material);
                                                    flg_form.touched.insert("flange_material".to_string());
                                                }
                                            });
                                            ui.end_row();
                                        });
                                    });
                                    ui.add_space(4.0);
                                    gh_group_box(ui, "开孔补强型式与分材（NB/T 11025-2022）", |ui| {
                                        // 补强段骨架行：补强型式为真源枚举集（无补强切换 + 补强圈/整体锻管），
                                        // 真源命中联动默认「补强圈」，DN 变更未覆盖时按 NB/T 11025 联动带出
                                        Grid::new("noz_tab0_repad").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                            let _ = spec_field_row_ui(ui, &rp_group, &mut rp_form, "reinforce_type", true);
                                            // 「无补强」为配置切换而非非标偏离：选中即解除覆盖标记
                                            if rp_form.text("reinforce_type") == Some("无补强") {
                                                rp_form.touched.remove("reinforce_type");
                                            }
                                            ui.end_row();
                                            // 补强材料骨架行（覆盖橙行）+ 材料快选（选中即镜像进骨架）
                                            ui.horizontal(|ui| {
                                                let _ = spec_field_row_ui(ui, &rp_group, &mut rp_form, "repad_material", true);
                                                let mat_before = rp_form.text("repad_material").unwrap_or_default().to_owned();
                                                material_picker_ui(ui, "noz_rp_mat", repad_material, shell_mat.as_deref(), 96.0);
                                                if *repad_material != mat_before {
                                                    rp_form.values.set_text("repad_material", repad_material);
                                                    rp_form.touched.insert("repad_material".to_string());
                                                }
                                            });
                                            ui.end_row();
                                        });
                                        if *has_repad
                                            && let Some(rp) = find_reinforcing_pad(dn_mm.round() as u32)
                                        {
                                            ui.label(
                                                RichText::new(format!(
                                                    "✓ {} 附录 A 表 A.1：DN{} D2={:.0} mm，质量按 4–30 mm 厚度档查表",
                                                    rp.standard, rp.dn_mm, rp.pad_od_mm,
                                                ))
                                                .size(10.5)
                                                .color(theme::WORKSHOP_GREEN),
                                            );
                                        }
                                        // 弹窗内实时 GB/T 150.3 等面积法开孔补强估算反馈
                                        let parent_di_calc = pctx.as_ref().map_or(1200.0, |p| p.parent_di_mm);
                                        let parent_thk_raw = parent_r_out - parent_di_calc * 0.5;
                                        let parent_thk_calc = if parent_thk_raw > 0.5 { parent_thk_raw } else { 12.0 };
                                        let mat_q_s = exact_gb150_material(shell_mat.as_deref().unwrap_or(material.as_str()), parent_thk_calc, design_t);
                                        let noz_q_s = exact_gb150_material(material, *wall_thickness_mm, design_t);
                                        let st_s = mat_q_s.sigma_t_mpa.max(50.0);
                                        let st_n = noz_q_s.sigma_t_mpa.max(50.0);
                                        let fr_s = (st_n / st_s).min(1.0);
                                        let shell_calc_t = (design_p.max(0.0) * parent_di_calc)
                                            / (2.0 * st_s * weld_phi.clamp(0.6, 1.0) - design_p.max(0.0)).max(10.0);
                                        let shell_eff_t = (parent_thk_calc - corr_a).max(0.0);
                                        let noz_eff_t = (*wall_thickness_mm - corr_a).max(0.0);
                                        let d_op = (*dn_mm + 2.0 * corr_a).max(10.0);
                                        let req_a = d_op * shell_calc_t + 2.0 * noz_eff_t * shell_calc_t * (1.0 - fr_s);
                                        let b_w = (2.0 * d_op).max(d_op + 2.0 * parent_thk_calc + 2.0 * *wall_thickness_mm);
                                        let avail_a1 = ((b_w - d_op) * (shell_eff_t - shell_calc_t)).max(0.0);
                                        let h1 = (d_op * noz_eff_t).sqrt().min(2.5 * shell_eff_t).min(2.5 * noz_eff_t);
                                        let noz_calc_t = (design_p.max(0.0) * d_op) / (2.0 * st_n - design_p.max(0.0)).max(10.0);
                                        let avail_a2 = (2.0 * h1 * (noz_eff_t - noz_calc_t) * fr_s).max(0.0);
                                        let rp_add = if *has_repad {
                                            find_reinforcing_pad(dn_mm.round() as u32)
                                                .map(|r| {
                                                    (r.pad_od_mm - *dn_mm).max(0.0)
                                                        * parent_thk_calc.clamp(8.0, 20.0)
                                                })
                                                .unwrap_or((*dn_mm * 0.45) * parent_thk_calc.min(14.0))
                                        } else {
                                            0.0
                                        };
                                        let total_avail_a = avail_a1 + avail_a2 + rp_add;
                                        let (reinf_msg, reinf_col) = if design_p <= 0.0 {
                                            ("常压开孔，免 GB/T 150.3 内压等面积补强计算".to_string(), theme::TEXT_SECONDARY)
                                        } else if shell_eff_t + 1e-6 < shell_calc_t {
                                            (
                                                format!(
                                                    "⚠ 母壳有效厚 {shell_eff_t:.1}mm < 内压计算厚 {shell_calc_t:.1}mm（母壳自身不足，须先校核增厚母壳）"
                                                ),
                                                Color32::from_rgb(206, 42, 42),
                                            )
                                        } else if total_avail_a + 1e-6 >= req_a {
                                            (
                                                format!(
                                                    "✓ GB/T 150.3 补强满足：需 A={req_a:.0}mm² ≤ 现有多余 A1+A2+Ae={total_avail_a:.0}mm²"
                                                ),
                                                theme::WORKSHOP_GREEN,
                                            )
                                        } else {
                                            (
                                                format!(
                                                    "⚠ GB/T 150.3 补强缺口 {:.0}mm²（需 A={req_a:.0}, 已有 {total_avail_a:.0}），建议加设/加厚补强圈或增厚接管",
                                                    req_a - total_avail_a
                                                ),
                                                Color32::from_rgb(206, 42, 42),
                                            )
                                        };
                                        ui.label(RichText::new(reinf_msg).size(10.4).color(reinf_col));
                                    });
                                }
                                1 => {
                                    gh_group_box(ui, "接管几何定位（轴向 / 方位 / 外伸 / 内伸 / 偏心）", |ui| {
                                        Grid::new("noz_tab1_geo").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                            let p_len = pctx.as_ref().map(|p| p.parent_length_mm).unwrap_or(0.0);
                                            ui.label("轴向定位基准:");
                                            ui.horizontal(|ui| {
                                                if p_len > 1.0 {
                                                    if ui.selectable_label(!*from_end, "起始端(+)").clicked() {
                                                        *from_end = false;
                                                    }
                                                    if ui.selectable_label(*from_end, "终止端(-)").clicked() {
                                                        *from_end = true;
                                                    }
                                                }
                                                if *from_end && p_len > 1.0 {
                                                    let mut dist_end = (p_len - *axial_offset_mm).max(0.0);
                                                    if ui.add(egui::DragValue::new(&mut dist_end).range(0.0..=p_len).speed(20.0).suffix("mm")).changed() {
                                                        *axial_offset_mm = (p_len - dist_end).clamp(0.0, p_len);
                                                    }
                                                    ui.label(RichText::new(format!("(距起点 {:.0})", *axial_offset_mm)).size(10.0).color(theme::TEXT_MUTED));
                                                } else {
                                                    ui.add(egui::DragValue::new(axial_offset_mm).range(0.0..=30000.0).speed(20.0).suffix("mm"));
                                                    if p_len > 1.0 {
                                                        ui.label(RichText::new(format!("(距终点 {:.0})", (p_len - *axial_offset_mm).max(0.0))).size(10.0).color(theme::TEXT_MUTED));
                                                    }
                                                    // 高惠「减去上一主构件长度」：先按图纸填写距设备起点的绝对距离，
                                                    // 再一键扣除本主构件之前各主构件的累计长度，换算为相对父件的轴向位置
                                                    let upstream_len = pctx.as_ref().map_or(0.0, |p| p.start_el_mm);
                                                    if upstream_len > 1.0
                                                        && ui
                                                            .small_button("−上游长度")
                                                            .on_hover_text(format!(
                                                                "减去本主构件之前各主构件累计长度 {upstream_len:.0} mm（把距设备起点的绝对距离换算为相对父件的轴向位置）"
                                                            ))
                                                            .clicked()
                                                    {
                                                        *axial_offset_mm = (*axial_offset_mm - upstream_len).max(0.0);
                                                    }
                                                }
                                            });
                                            ui.end_row();
                                            ui.label("周向方位角 (°):");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::DragValue::new(angle_deg).range(0.0..=360.0).speed(5.0));
                                                for a in [0.0, 90.0, 180.0, 270.0] {
                                                    if ui.small_button(format!("{a:.0}°")).clicked() {
                                                        *angle_deg = a;
                                                    }
                                                }
                                            });
                                            ui.end_row();
                                            ui.label("中心外伸 H / 净外伸 L1:");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::DragValue::new(projection_mm).range(150.0..=8000.0).speed(10.0).suffix("mm"));
                                                if parent_r_out > 10.0 {
                                                    ui.label("L1:");
                                                    let mut net_l1 = (*projection_mm - parent_r_out).max(50.0);
                                                    if ui
                                                        .add(egui::DragValue::new(&mut net_l1).range(50.0..=5000.0).speed(10.0).suffix("mm"))
                                                        .changed()
                                                    {
                                                        *projection_mm = parent_r_out + net_l1;
                                                    }
                                                }
                                                if ui
                                                    .small_button("★ 推荐外伸")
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
                                            ui.label("内伸长 L2 / 偏心距 E:");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::DragValue::new(internal_projection_mm).range(0.0..=3000.0).speed(10.0).suffix("mm"));
                                                ui.label("E:");
                                                ui.add(egui::DragValue::new(eccentricity_mm).range(-1500.0..=1500.0).speed(10.0).suffix("mm"));
                                            });
                                            ui.end_row();
                                            ui.label("与中心线夹角 α:");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::DragValue::new(tilt_angle_deg).range(30.0..=150.0).speed(1.0).suffix("°"));
                                                if ui.small_button("90°正交").clicked() {
                                                    *tilt_angle_deg = 90.0;
                                                }
                                            });
                                            ui.end_row();
                                        });
                                    });
                                    ui.add_space(4.0);
                                    gh_group_box(ui, "带 90° 弯头配置（支持多执行标准选择）", |ui| {
                                        ui.checkbox(has_elbow, "配置 90° 对焊弯头（穿裙座/转向引出）");
                                        if *has_elbow {
                                            let std_elbow = pv_standards::find_elbow(dn_mm.round() as u32);
                                            let is_short = elbow_radius_kind.eq_ignore_ascii_case("SR");
                                            // 与 3D 内核、BOM 同源：弹窗显示的半径就是实际建模与计重的半径
                                            let bend_r =
                                                pv_standards::elbow_bend_radius_mm(*dn_mm, elbow_radius_kind.as_str());
                                            let elbow_conf = effective_elbow_conformance(
                                                std_elbow,
                                                noz_ui.elbow_standard.as_str(),
                                                is_short,
                                                bend_r,
                                            );
                                            // 标准未作规定的规格（DN15 / DN20 短半径、DN600 以上短半径、表外 DN）
                                            // 按 D 倍数估算，界面如实标注
                                            let is_standard_radius =
                                                std_elbow.is_some_and(|e| !is_short || e.short_radius_a_mm > 0.0);
                                            let radius_note = if is_standard_radius {
                                                String::new()
                                            } else {
                                                "（标准未作规定，按 D 倍数估算）".to_owned()
                                            };
                                            Grid::new("noz_tab1_elbow").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                                ui.label("执行标准:");
                                                egui::ComboBox::from_id_salt("noz_elbow_std_cb")
                                                    .selected_text(&noz_ui.elbow_standard)
                                                    .width(178.0)
                                                    .show_ui(ui, |ui| {
                                                        for opt in ELBOW_STANDARD_OPTIONS {
                                                            ui.selectable_value(
                                                                &mut noz_ui.elbow_standard,
                                                                opt.to_string(),
                                                                opt,
                                                            );
                                                        }
                                                    });
                                                ui.end_row();
                                                ui.label("曲率半径型式:");
                                                ui.horizontal(|ui| {
                                                    if ui.radio(!is_short, "长半径 (1.5D)").clicked() {
                                                        *elbow_radius_kind = "LR".to_string();
                                                    }
                                                    if ui.radio(is_short, "短半径 (1.0D)").clicked() {
                                                        *elbow_radius_kind = "SR".to_string();
                                                    }
                                                    ui.label(
                                                        RichText::new(format!("R = A = {bend_r:.0} mm{radius_note}"))
                                                            .strong()
                                                            .color(theme::ACCENT_DARK),
                                                    );
                                                });
                                                ui.end_row();
                                                ui.label("弯头转向方位 U:");
                                                ui.horizontal(|ui| {
                                                    ui.add(egui::DragValue::new(elbow_orient_deg).range(0.0..=360.0).speed(15.0).suffix("°"));
                                                    for (lbl, u) in [("下0°", 0.0), ("右90°", 90.0), ("上180°", 180.0), ("左270°", 270.0)] {
                                                        if ui.small_button(lbl).clicked() {
                                                            *elbow_orient_deg = u;
                                                        }
                                                    }
                                                });
                                                ui.end_row();
                                            });
                                            if elbow_conf.is_non_standard() {
                                                let dev_msg = elbow_conf
                                                    .format_deviation_summary()
                                                    .unwrap_or_else(|| {
                                                        format!("已切换非 GB/T 12459 标准：{}", noz_ui.elbow_standard)
                                                    });
                                                ui.label(
                                                    RichText::new(format!(
                                                        "⚠ {dev_msg}（BOM 将注明：{}）",
                                                        elbow_conf.format_standard_column()
                                                    ))
                                                    .size(10.2)
                                                    .color(Color32::from_rgb(196, 102, 16)),
                                                );
                                            }
                                            if let Some(el) = std_elbow
                                                && noz_ui.elbow_standard == "GB/T 12459-2017"
                                                && !elbow_conf.is_non_standard()
                                            {
                                                // 标准不作规定的系列 / 规格在表里记为 0，界面显示为“—”而不是 Φ0
                                                let od_series_ii = if el.od_series_ii_mm > 0.0 {
                                                    format!("{:.0}", el.od_series_ii_mm)
                                                } else {
                                                    "—".to_owned()
                                                };
                                                let short_radius_a = if el.short_radius_a_mm > 0.0 {
                                                    format!("{}mm", el.short_radius_a_mm)
                                                } else {
                                                    "—（标准不作规定）".to_owned()
                                                };
                                                ui.label(
                                                    RichText::new(format!(
                                                        "✓ GB/T 12459-2017 DN{}：I系列 Φ{:.1} / II系列 Φ{} | 长半径 A={:.0}mm / 短半径 A={}",
                                                        el.dn_mm, el.od_series_i_mm, od_series_ii, el.long_radius_a_mm, short_radius_a
                                                    ))
                                                    .size(10.3)
                                                    .color(theme::WORKSHOP_GREEN),
                                                );
                                            }
                                            if let Some(lf) = pv_standards::find_huyang_lined_fitting(dn_mm.round() as u32) {
                                                let ptfe_face = lf
                                                    .ptfe_elbow_face_thk_mm
                                                    .map_or_else(|| "—".to_string(), |v| format!("{v:.0}mm"));
                                                ui.label(
                                                    RichText::new(format!(
                                                        "衬里弯头企标 DN{}：90° A={:.0}mm | 45° B={:.0}mm | PO厚{:.0}mm / 衬氟端面{ptfe_face}",
                                                        lf.dn_mm,
                                                        lf.elbow90_center_to_face_a_mm,
                                                        lf.elbow45_center_to_face_b_mm,
                                                        lf.po_lining_thk_mm
                                                    ))
                                                    .size(10.2)
                                                    .color(theme::TEXT_SECONDARY),
                                                );
                                            }
                                            if let Some(pe) = pv_standards::find_huyang_ptfe_elbow_tee_cross(dn_mm.round().max(0.0) as u32) {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "PN1.6 衬氟弯头细部 DN{}：铁胚 {} | 中心高 C1={:.0}mm | 衬厚 {:.1}mm | 通径 D1={:.0}",
                                                        pe.dn_mm,
                                                        pe.body_pipe_spec,
                                                        pe.center_height_c1_mm,
                                                        pe.lining_thk_mm,
                                                        pe.bore_id_mm
                                                    ))
                                                    .size(10.2)
                                                    .color(theme::TEXT_SECONDARY),
                                                );
                                                // 审核 P0-1：该表存在几何矛盾未核准，展示处必须强提示
                                                ui.label(
                                                    RichText::new(pv_standards::HUYANG_PTFE_ELBOW_TEE_CROSS_UNAPPROVED_NOTE)
                                                        .size(10.0)
                                                        .color(Color32::from_rgb(217, 119, 6)),
                                                );
                                            }
                                        }
                                    });
                                    ui.add_space(4.0);
                                    gh_group_box(ui, "管口 5 类内附件伴随挂载", |ui| {
                                        ui.checkbox(
                                            &mut noz_ui.attach_internal_baffle,
                                            "随管口同方位伴随挂载内附件（防涡/防冲/筋板/挡板/缓冲）",
                                        );
                                        if noz_ui.attach_internal_baffle {
                                            Grid::new("noz_tab1_vcad_baffle").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                                let cur_idx = noz_ui.internal_baffle_idx.min(VCAD_NOZZLE_INTERNALS.len() - 1);
                                                ui.label("内附件型式:");
                                                egui::ComboBox::from_id_salt("noz_vcad_internal_cb")
                                                    .selected_text(VCAD_NOZZLE_INTERNALS[cur_idx].0)
                                                    .width(165.0)
                                                    .show_ui(ui, |ui| {
                                                        for (idx, (lbl, _)) in VCAD_NOZZLE_INTERNALS.iter().enumerate() {
                                                            ui.selectable_value(&mut noz_ui.internal_baffle_idx, idx, *lbl);
                                                        }
                                                    });
                                                ui.end_row();
                                                ui.label("特征尺寸 / 板厚:");
                                                ui.horizontal(|ui| {
                                                    ui.add(egui::DragValue::new(&mut noz_ui.internal_baffle_size_mm).range(40.0..=1500.0).speed(10.0).suffix("mm"));
                                                    ui.label("×");
                                                    ui.add(egui::DragValue::new(&mut noz_ui.internal_baffle_thk_mm).range(4.0..=30.0).speed(0.5).suffix("mm"));
                                                });
                                                ui.end_row();
                                            });
                                        }
                                    });
                                }
                                2 => {
                                    gh_group_box(ui, "配对法兰盖与紧固件（盲板 BL / 垫片 / 螺柱）", |ui| {
                                        if *has_elbow {
                                            ui.label(
                                                RichText::new("⚠ 当前接管已启用「90° 对焊弯头」，弯头端直连外部管路，不生成配对盲板、垫片与紧固件。")
                                                    .size(10.8)
                                                    .color(Color32::from_rgb(217, 119, 6)),
                                            );
                                            ui.add_space(4.0);
                                        }
                                        ui.add_enabled_ui(!*has_elbow, |ui| {
                                            ui.checkbox(
                                                has_blind_flange,
                                                "成套配置配对法兰盖 (BL) 含紧固件与垫片",
                                            );
                                            if !*has_blind_flange && !*is_manhole {
                                                ui.checkbox(
                                                    has_mating_fasteners,
                                                    "单配密封垫片与双头螺柱/螺母（无盲板，仅随设备供货紧固件）",
                                                );
                                            } else if *is_manhole && !*has_blind_flange {
                                                ui.label(
                                                    RichText::new("✓ 人孔按成套人孔盖组件输出（含盲板盖、密封垫片与双头螺柱）")
                                                        .size(10.5)
                                                        .color(theme::WORKSHOP_GREEN),
                                                );
                                            }
                                        });
                                        ui.add_space(4.0);
                                        let effective_blind = !*has_elbow && (*has_blind_flange || *is_manhole);
                                        let effective_fasteners = !*has_elbow && (*has_blind_flange || *is_manhole || *has_mating_fasteners);
                                        if effective_blind {
                                            if let Some(bl) = blind_flg {
                                                let stud = StandardsCatalog::calc_nbt47027_stud(
                                                    bl.bolt_spec
                                                        .trim()
                                                        .trim_start_matches(['M', 'm'])
                                                        .chars()
                                                        .take_while(char::is_ascii_digit)
                                                        .collect::<String>()
                                                        .parse::<f64>()
                                                        .unwrap_or(16.0),
                                                    bl.flange_thickness,
                                                    3.0,
                                                    0.0,
                                                );
                                                gh_kv_chip(ui, "盲板标准", &format!("{} BL {} {}", flange_standard_label(*flange_standard), bl.pressure_str, facing), true);
                                                gh_kv_chip(ui, "盲板外径 D / 厚 C", &format!("D={:.0} mm  ×  C={:.0} mm", bl.flange_od, bl.flange_thickness), false);
                                                gh_kv_chip(ui, "配对紧固件", &format!("{} × {} (推荐螺柱长 L={:.0} mm)", bl.bolt_count, bl.bolt_spec, stud.standard_length_mm), false);
                                                if let Some(m) = bl.mass_kg {
                                                    gh_kv_chip(ui, "法兰盖单重", &format!("{m:.1} kg"), true);
                                                }
                                            } else {
                                                ui.label(
                                                    RichText::new("当前压力/口径未在标准库匹配盲板，建模将按配对法兰外径自动生成盲板实体")
                                                        .size(10.6)
                                                        .color(theme::TEXT_SECONDARY),
                                                );
                                            }
                                        } else if effective_fasteners {
                                            ui.label(
                                                RichText::new("✓ 已开启单配紧固件：将随管口法兰配发密封垫片与双头螺柱/螺母（无盲板法兰盖）")
                                                    .size(10.6)
                                                    .color(theme::WORKSHOP_GREEN),
                                            );
                                        } else if !*has_elbow {
                                            ui.label(
                                                RichText::new("敞口工艺接管（外接工艺管道时保持不勾选；需随设备供货紧固件时请勾选上方单配选项）")
                                                    .size(10.6)
                                                    .color(theme::TEXT_MUTED),
                                            );
                                        }
                                    });
                                }
                                _ => {
                                    gh_group_box(ui, "人孔 / 手孔成套配置（HG/T 21515~21526 · 21596~21599）", |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            if ui.checkbox(is_manhole, "按人孔/手孔成套标准件输出").changed() && *is_manhole {
                                                *generate_part_drawing = true;
                                            }
                                            ui.checkbox(generate_part_drawing, "生成独立部件详图(A3)")
                                                .on_hover_text("勾选后自动生成 1:1 人孔 A3 部件详图（DXF/DWG，含启闭机构主/俯双视图与 H1/H3/H4 标注）");
                                            if ui.small_button("自动带盲板与补强圈").clicked() {
                                                *is_manhole = true;
                                                *generate_part_drawing = true;
                                                *has_blind_flange = true;
                                                *has_repad = true;
                                                if *dn_mm < 400.0 {
                                                    *dn_mm = 450.0;
                                                }
                                            }
                                        });
                                        ui.add_space(4.0);
                                        Grid::new("noz_tab3_mh").num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
                                            // ③ 公共型式选择器：人孔标准系列（HG/T 21515~21599 真源过滤
                                            //    + 正视/俯视/剖视参数化示意图），替换平铺标准系列下拉
                                            {
                                                let tp_key = egui::Id::NULL.with(("pv_noz_mh_type_picker", edit_id.unwrap_or(0)));
                                                let opts = manhole_type_options(dn_u, *pn_mpa);
                                                let mut sel = manhole_standard.clone();
                                                let params = TypeDiagramParams {
                                                    dn_mm: *dn_mm,
                                                    pn_mpa: *pn_mpa,
                                                    projection_mm: noz_ui.manhole_h1_mm,
                                                    facing: manhole_facing.clone(),
                                                    flange_od_mm: matched_mh.map_or(*dn_mm + 160.0, |m| m.flange_od_mm),
                                                    manhole_mechanism: matched_mh.map_or("回转盖", |m| m.open_mechanism).to_string(),
                                                    manhole_open_dir: manhole_open_dir.clone(),
                                                    angle_deg: *manhole_open_angle_deg,
                                                    has_repad: *has_repad,
                                                    ..TypeDiagramParams::default()
                                                };
                                                if type_picker_button_ui(ui, tp_key, &opts, &mut sel, &params) {
                                                    *manhole_standard = sel;
                                                    // 选型后人孔密封面/开盖方向按真源记录联动默认
                                                    // （下一帧骨架刷新带出，覆盖字段不刷）
                                                    ctx.data_mut(|d| d.insert_temp(noz_mh_trig_key, true));
                                                }
                                            }
                                            ui.end_row();
                                            // 人孔密封面骨架行（真源密封面枚举集；选型后按原表记录联动）
                                            let _ = spec_field_row_ui(ui, &mh_group, &mut mh_form, "manhole_facing", true);
                                            ui.end_row();
                                            ui.label("标准规格快选:");
                                            egui::ComboBox::from_id_salt("noz_mh_std_cb")
                                                .selected_text(
                                                    matched_mh
                                                        .map(|m| {
                                                            format!("{} {} DN{} PN{:.1} (H1={:.0})", m.standard, m.facing, m.dn_mm, m.pn_mpa, m.total_height_mm)
                                                        })
                                                        .unwrap_or_else(|| "选择人孔全规格明细".to_string()),
                                                )
                                                .width(265.0)
                                                .show_ui(ui, |ui| {
                                                    for mh in MANHOLE_HANDHOLE_STANDARDS.iter().filter(|r| !r.is_handhole) {
                                                        let lbl = format!(
                                                            "{} [{}] {} DN{} PN{:.1} | D={:.0} H1={:.0} ({:.0}kg)",
                                                            mh.standard, mh.facing, mh.open_mechanism, mh.dn_mm, mh.pn_mpa,
                                                            mh.flange_od_mm, mh.total_height_mm, mh.mass_kg
                                                        );
                                                        if ui.selectable_label(false, lbl).clicked() {
                                                            *is_manhole = true;
                                                            *dn_mm = f64::from(mh.dn_mm);
                                                            *wall_thickness_mm = mh.neck_thk_mm;
                                                            *pn_mpa = mh.pn_mpa;
                                                            *manhole_standard = mh.series_code.to_string();
                                                            *manhole_facing = mh.facing.to_string();
                                                            *facing = mh.facing.to_string();
                                                            noz_ui.manhole_h1_mm = mh.total_height_mm;
                                                            *projection_mm = if parent_r_out > 10.0 { parent_r_out + mh.total_height_mm } else { mh.total_height_mm };
                                                            *has_repad = mh.repad_od_mm > 1.0;
                                                            *has_blind_flange = true;
                                                            // 显式选型=回归标准：下一帧按原表记录联动刷新人孔骨架
                                                            ctx.data_mut(|d| d.insert_temp(noz_mh_trig_key, true));
                                                        }
                                                    }
                                                });
                                            ui.end_row();
                                            ui.label("人孔高 H1 ↔ 外伸 L1:");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::DragValue::new(&mut noz_ui.manhole_h1_mm).range(120.0..=1200.0).speed(10.0).suffix("mm"));
                                                if ui.small_button("由H1算L1").clicked() {
                                                    *projection_mm = parent_r_out + noz_ui.manhole_h1_mm;
                                                }
                                                if ui.small_button("由L1算H1").clicked() {
                                                    noz_ui.manhole_h1_mm = (*projection_mm - parent_r_out).max(120.0);
                                                }
                                            });
                                            ui.end_row();
                                            // 开盖方向骨架行（水平吊盖机构 → 水平转臂 / 垂直向 → 既有弹窗默认，
                                            // 真源开启机构映射联动，覆盖橙行标注）
                                            let _ = spec_field_row_ui(ui, &mh_group, &mut mh_form, "manhole_open_dir", true);
                                            ui.end_row();
                                            ui.label("开盖动态预览 (°):");
                                            ui.horizontal(|ui| {
                                                ui.add(egui::Slider::new(manhole_open_angle_deg, 0.0..=120.0).fixed_decimals(0).suffix("°"));
                                                for deg in [0.0_f64, 45.0, 90.0, 120.0] {
                                                    if ui.selectable_label((*manhole_open_angle_deg - deg).abs() < 0.5, format!("{deg:.0}°")).clicked() {
                                                        *manhole_open_angle_deg = deg;
                                                    }
                                                }
                                            });
                                            ui.end_row();
                                        });
                                        if matched_mh.is_none() {
                                            // 审计 A4（查表收口）：人孔标准未命中时 H1/D/螺栓数按经验默认呈现，
                                            // 必须显式披露降级，禁止静默当作标准件
                                            ui.colored_label(
                                                Color32::from_rgb(176, 82, 20),
                                                "⚠ 当前 DN/PN/密封面未命中人孔标准原表（H1/法兰/螺栓为经验默认值），记录按非标自制件入 BOM；请调整规格或从「标准规格快选」拾取已收录条目。",
                                            );
                                        }
                                        if let Some(mh) = matched_mh {
                                            ui.add_space(4.0);
                                            gh_kv_chip(ui, "标准号 / 型式", &format!("{} ({}) [{}]", mh.standard, mh.kind_label, mh.open_mechanism), true);
                                            gh_kv_chip(
                                                ui,
                                                "法兰 / 螺柱圆",
                                                &format!("D={:.0} / K={:.0} / {}-Φ{:.0} ({} L={:.0})", mh.flange_od_mm, mh.bolt_circle_mm, mh.bolt_count, mh.bolt_hole_dia_mm, mh.bolt_spec, mh.bolt_length_mm),
                                                false,
                                            );
                                            gh_kv_chip(
                                                ui,
                                                "总高 / 臂轮廓",
                                                &format!("H1={:.0} | H3臂={:.0} | H4={:.0} | 法兰厚C={:.0} / 盖δc={:.0}", mh.total_height_mm, mh.h3_arm_mm, mh.h4_face_mm, mh.flange_thk_mm, mh.cover_thk_mm),
                                                false,
                                            );
                                            gh_kv_chip(ui, "补强圈 / 垫片", &format!("D2={:.0}×{:.0} | 垫片 {} | 总重≈{:.1}kg", mh.repad_od_mm, mh.repad_thk_mm, mh.gasket_std, mh.mass_kg), false);
                                        }
                                    });
                                }
                            }
                        });

                        // 右侧固定列：VCAD 蓝图矢量预览窗 + 全密封面标准法兰明细卡片
                        ui.vertical(|ui| {
                            ui.set_width(254.0);
                            let sheet_cache_id =
                                egui::Id::NULL.with(("pv_dlg_sheet_nozzle", edit_id.unwrap_or(0)));
                            let mut show_std_sheet = false;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                for (pm, lbl) in [(0_u8, "智能"), (2_u8, "法兰剖面"), (1_u8, "接管装配"), (3_u8, "人孔图")] {
                                    ui.selectable_value(&mut noz_ui.preview_mode, pm, RichText::new(lbl).size(10.0));
                                }
                            });
                            ui.horizontal(|ui| {
                                show_std_sheet =
                                    dialog_sheet_toggle_ui(ui, ctx, sheet_cache_id);
                            });
                            let effective_mode = match noz_ui.preview_mode {
                                1..=3 => noz_ui.preview_mode,
                                _ => match noz_ui.tab {
                                    3 => 3,
                                    1 => 1,
                                    _ if std_flg.is_some() => 2,
                                    _ => 1,
                                },
                            };
                            if show_std_sheet {
                                let tab_uid = app.engine.current().map_or(0, |t| t.tab_uid);
                                let ft_code = flange_type_code(*flange_type);
                                let std_lbl = flange_standard_label_by_code(
                                    flange_standard_code,
                                    *flange_standard,
                                );
                                if effective_mode == 2
                                    && let Some(flg) = std_flg
                                    && let Some(total_height_h_mm) = flg.total_height
                                    && let Some(rf_dia) = flg
                                        .facing_dims
                                        .mfmtg_dia_d
                                        .or(flg.rf_diameter)
                                    && let Some(rf_height) = flg.rf_height
                                {
                                    let params_hash = sheet_params_hash(|h| {
                                        use std::hash::Hash;
                                        2_u8.hash(h);
                                        std_lbl.hash(h);
                                        flg.pressure_str.hash(h);
                                        ft_code.hash(h);
                                        facing.hash(h);
                                        flg.dn_mm.to_bits().hash(h);
                                        flg.flange_od.to_bits().hash(h);
                                        flg.bolt_circle.to_bits().hash(h);
                                        flg.bolt_hole_dia.to_bits().hash(h);
                                        flg.bolt_count.hash(h);
                                        flg.bolt_spec.hash(h);
                                        flg.flange_thickness.to_bits().hash(h);
                                        total_height_h_mm.to_bits().hash(h);
                                        rf_dia.to_bits().hash(h);
                                        rf_height.to_bits().hash(h);
                                    });
                                    render_dialog_sheet_preview(
                                        ui,
                                        ctx,
                                        &DialogSheetPreviewSpec {
                                            cache_id: sheet_cache_id,
                                            tab_uid,
                                            params_hash,
                                            view_kind: pv_ui_kit::canvas_2d::view_kind::PIPE_FLANGE,
                                            desired_size: Vec2::new(252.0, 200.0),
                                            enlarged_title: "管法兰对接国标图纸",
                                        },
                                        || {
                                            pv_export::build_pipe_flange_sheet(
                                                &pv_export::PipeFlangeSheetParams {
                                                    standard: std_lbl,
                                                    pressure_label: &flg.pressure_str,
                                                    flange_type: ft_code,
                                                    facing,
                                                    dn_mm: flg.dn_mm,
                                                    flange_od_mm: flg.flange_od,
                                                    bolt_circle_k_mm: flg.bolt_circle,
                                                    bolt_hole_l_mm: flg.bolt_hole_dia,
                                                    bolt_count: flg.bolt_count,
                                                    bolt_spec: &flg.bolt_spec,
                                                    thickness_c_mm: flg.flange_thickness,
                                                    total_height_h_mm,
                                                    rf_dia_d_mm: rf_dia,
                                                    f1_mm: rf_height,
                                                    gasket_thk_mm: 3.0,
                                                },
                                            )
                                        },
                                    );
                                } else if effective_mode == 2 {
                                    ui.label("标准法兰缺少 H 或密封面尺寸，无法生成完整标准图");
                                } else {
                                    let is_mh_view = *is_manhole || effective_mode == 3;
                                    let mh_std_str = matched_mh.map(|m| m.standard).unwrap_or(
                                        if manhole_standard.is_empty() {
                                            "HG/T 21517-2014"
                                        } else {
                                            manhole_standard.as_str()
                                        },
                                    );
                                    let flg_std = if is_mh_view { mh_std_str } else { std_lbl };
                                    let drawing_dimensions = if is_mh_view {
                                        matched_mh.map(|manhole| {
                                            (
                                                manhole.flange_od_mm,
                                                manhole.flange_thk_mm,
                                                manhole.total_height_mm,
                                                manhole.neck_od_mm,
                                            )
                                        })
                                    } else {
                                        std_flg.and_then(|flange| {
                                            let pipe_od = match (flange.pipe_od, flange.pipe_od_b) {
                                                (Some(pipe_od), None) => Some(pipe_od),
                                                (None, Some(pipe_od)) => Some(pipe_od),
                                                _ => None,
                                            }?;
                                            Some((
                                                flange.flange_od,
                                                flange.flange_thickness,
                                                flange.total_height?,
                                                pipe_od,
                                            ))
                                        })
                                    };
                                    if let Some((flg_od, flg_c, flg_h, pipe_od)) = drawing_dimensions {
                                    let params_hash = sheet_params_hash(|h| {
                                        use std::hash::Hash;
                                        effective_mode.hash(h);
                                        name.hash(h);
                                        dn_mm.to_bits().hash(h);
                                        pn_mpa.to_bits().hash(h);
                                        projection_mm.to_bits().hash(h);
                                        internal_projection_mm.to_bits().hash(h);
                                        angle_deg.to_bits().hash(h);
                                        tilt_angle_deg.to_bits().hash(h);
                                        has_repad.hash(h);
                                        has_blind_flange.hash(h);
                                        ft_code.hash(h);
                                        facing.hash(h);
                                        flg_std.hash(h);
                                        flg_od.to_bits().hash(h);
                                        flg_c.to_bits().hash(h);
                                        flg_h.to_bits().hash(h);
                                        pipe_od.to_bits().hash(h);
                                        wall_thickness_mm.to_bits().hash(h);
                                        is_mh_view.hash(h);
                                        host_kind_label.hash(h);
                                    });
                                    render_dialog_sheet_preview(
                                        ui,
                                        ctx,
                                        &DialogSheetPreviewSpec {
                                            cache_id: sheet_cache_id,
                                            tab_uid,
                                            params_hash,
                                            view_kind: pv_ui_kit::canvas_2d::view_kind::NOZZLE_MANHOLE,
                                            desired_size: Vec2::new(252.0, 200.0),
                                            enlarged_title: if is_mh_view {
                                                "人孔装配国标图纸"
                                            } else {
                                                "接管装配国标图纸"
                                            },
                                        },
                                        || {
                                            pv_export::build_nozzle_manhole_sheet(
                                                &pv_export::NozzleManholeSheetParams {
                                                    tag: name,
                                                    dn_mm: *dn_mm,
                                                    pn_mpa: *pn_mpa,
                                                    projection_mm: *projection_mm,
                                                    internal_projection_mm: *internal_projection_mm,
                                                    angle_deg: *angle_deg,
                                                    tilt_angle_deg: *tilt_angle_deg,
                                                    has_repad: *has_repad,
                                                    has_blind: *has_blind_flange,
                                                    flange_type: ft_code,
                                                    facing,
                                                    flange_standard: flg_std,
                                                    flange_od_mm: flg_od,
                                                    flange_thickness_c_mm: flg_c,
                                                    flange_total_h_mm: flg_h,
                                                    pipe_od_mm: pipe_od,
                                                    pipe_wall_mm: *wall_thickness_mm,
                                                    is_manhole: is_mh_view,
                                                    host_label: host_kind_label,
                                                },
                                            )
                                        },
                                    );
                                    } else {
                                        ui.label("当前标准规格缺少图纸必需尺寸，无法生成标准装配图");
                                    }
                                }
                            } else {
                            // 接管 / 人孔示意图：滚轮缩放、左键拖动、双击复位
                            let canvas = diagrams::diagram_zoom_canvas(
                                ui,
                                "nozzle_manhole_diagram_zoom",
                                252.0,
                                205.0,
                            );
                            let rect = canvas.rect();
                            let painter = canvas.painter();
                            match effective_mode {
                                2 => {
                                    if let Some(flg) = std_flg {
                                        let fd = &flg.facing_dims;
                                        let ft_code = flange_type_code(*flange_type);
                                        let std_lbl = flange_standard_label_by_code(flange_standard_code, *flange_standard);
                                        if let (Some(total_height_h_mm), Some(rf_dia_d_mm), Some(f1_mm)) = (
                                            flg.total_height,
                                            fd.mfmtg_dia_d.or(flg.rf_diameter),
                                            flg.rf_height,
                                        ) {
                                            diagrams::draw_pipe_flange_detail_diagram(
                                                painter,
                                                rect,
                                                &diagrams::PipeFlangeDiagramInput {
                                                    standard: std_lbl,
                                                    flange_type: ft_code,
                                                    facing,
                                                    dn_mm: flg.dn_mm,
                                                    pressure_label: &flg.pressure_str,
                                                    flange_od_mm: flg.flange_od,
                                                    bolt_circle_k_mm: flg.bolt_circle,
                                                    bolt_hole_l_mm: flg.bolt_hole_dia,
                                                    bolt_count: flg.bolt_count,
                                                    bolt_spec: &flg.bolt_spec,
                                                    thickness_c_mm: flg.flange_thickness,
                                                    total_height_h_mm,
                                                    rf_dia_d_mm,
                                                    w_mm: fd.w,
                                                    x_mm: fd.x,
                                                    y_mm: fd.y,
                                                    z_mm: fd.z,
                                                    f1_mm: Some(f1_mm),
                                                    f2_mm: fd.f2,
                                                    rj_ring_no: fd.rj_ring_no.as_deref(),
                                                    rj_p_mm: fd.rj_p,
                                                },
                                            );
                                        } else {
                                            diagrams::draw_nozzle_detail_diagram(
                                                painter,
                                                rect,
                                                &diagrams::NozzleDetailInput {
                                                    name,
                                                    host_kind: host_kind_label,
                                                    dn_mm: *dn_mm,
                                                    proj_mm: *projection_mm,
                                                    internal_proj_mm: *internal_projection_mm,
                                                    eccentricity_mm: *eccentricity_mm,
                                                    tilt_angle_deg: *tilt_angle_deg,
                                                    angle_deg: *angle_deg,
                                                    has_repad: *has_repad,
                                                    has_blind: *has_blind_flange,
                                                    has_elbow: *has_elbow,
                                                    flange_type: ft_code,
                                                    facing,
                                                },
                                            );
                                        }
                                    } else {
                                        diagrams::draw_nozzle_detail_diagram(
                                            painter,
                                            rect,
                                            &diagrams::NozzleDetailInput {
                                                name,
                                                host_kind: host_kind_label,
                                                dn_mm: *dn_mm,
                                                proj_mm: *projection_mm,
                                                internal_proj_mm: *internal_projection_mm,
                                                eccentricity_mm: *eccentricity_mm,
                                                tilt_angle_deg: *tilt_angle_deg,
                                                angle_deg: *angle_deg,
                                                has_repad: *has_repad,
                                                has_blind: *has_blind_flange,
                                                has_elbow: *has_elbow,
                                                flange_type: flange_type_code(*flange_type),
                                                facing,
                                            },
                                        );
                                    }
                                        if manhole_standard.contains("21526") {
                                            let requested_dn = (*dn_mm).round().max(0.0) as u32;
                                            let exact_size = (*dn_mm - f64::from(requested_dn)).abs() < 1e-6
                                                && pv_standards::oblong_manhole_short_axis_mm(requested_dn)
                                                    .is_some();
                                            if !exact_size {
                                                ui.colored_label(
                                                    Color32::from_rgb(176, 82, 20),
                                                    "HG/T 21526 当前仅收录 DN450×350 与 DN500×400，未收录规格不生成长圆形标准几何。",
                                                );
                                            }
                                        }
                                }
                                3 => {
                                    let mh_std_str = matched_mh
                                        .map(|m| m.standard)
                                        .unwrap_or(if manhole_standard.is_empty() { "HG/T 21517-2014" } else { manhole_standard.as_str() });
                                    let mh_mech = matched_mh.map_or("回转盖", |m| m.open_mechanism);
                                    let mh_face_str = matched_mh.map(|m| m.facing).unwrap_or(manhole_facing.as_str());
                                    let mh_h1 = matched_mh.map(|m| m.total_height_mm).unwrap_or(noz_ui.manhole_h1_mm);
                                    let mh_h3 = matched_mh.map_or(0.0, |m| m.h3_arm_mm);
                                    let mh_h4 = matched_mh.map_or(0.0, |m| m.h4_face_mm);
                                    let mh_od = matched_mh.map(|m| m.flange_od_mm).unwrap_or(*dn_mm + 160.0);
                                    let mh_bolts = matched_mh.map_or(16, |m| m.bolt_count);
                                    diagrams::draw_manhole_handhole_detail(
                                        painter,
                                        rect,
                                        &diagrams::ManholeDiagramInput {
                                            is_handhole: false,
                                            standard: mh_std_str,
                                            open_mechanism: mh_mech,
                                            facing: mh_face_str,
                                            dn_mm: *dn_mm,
                                            pn_mpa: *pn_mpa,
                                            h1_mm: mh_h1,
                                            h3_arm_mm: mh_h3,
                                            h4_face_mm: mh_h4,
                                            flange_od_mm: mh_od,
                                            bolt_count: mh_bolts,
                                            open_dir: manhole_open_dir,
                                            has_repad: *has_repad,
                                            open_angle_deg: *manhole_open_angle_deg,
                                        },
                                    );
                                }
                                _ => {
                                    diagrams::draw_nozzle_detail_diagram(
                                        painter,
                                        rect,
                                        &diagrams::NozzleDetailInput {
                                            name,
                                            host_kind: host_kind_label,
                                            dn_mm: *dn_mm,
                                            proj_mm: *projection_mm,
                                            internal_proj_mm: *internal_projection_mm,
                                            eccentricity_mm: *eccentricity_mm,
                                            tilt_angle_deg: *tilt_angle_deg,
                                            angle_deg: *angle_deg,
                                            has_repad: *has_repad,
                                            has_blind: *has_blind_flange,
                                            has_elbow: *has_elbow,
                                            flange_type: flange_type_code(*flange_type),
                                            facing,
                                        },
                                    );
                                }
                            }
                            }
                            ui.add_space(4.0);
                            gh_group_box(ui, "标准法兰明细与全密封面数据", |ui| {
                                if let Some(flg) = std_flg {
                                    let std_cit = std_flg_lookup
                                        .as_ref()
                                        .map(|l| l.target_standard)
                                        .unwrap_or(flange_standard_code.as_str());
                                    gh_kv_chip(ui, "标准/压力", &format!("{std_cit} {} {} {}", flange_type_label(*flange_type), flg.pressure_str, facing), true);
                                    gh_kv_chip(ui, "外径 D / 孔圆 K", &format!("{:.0} / {:.0} mm", flg.flange_od, flg.bolt_circle), false);
                                    gh_kv_chip(ui, "孔数 n-ΦL", &format!("{}-Φ{:.0} ({})", flg.bolt_count, flg.bolt_hole_dia, flg.bolt_spec), false);
                                    gh_kv_chip(
                                        ui,
                                        "厚 C / 总高 H",
                                        &format!(
                                            "{:.1} / {} mm",
                                            flg.flange_thickness,
                                            flg.total_height.map_or_else(
                                                || "待核".into(),
                                                |height| format!("{height:.1}"),
                                            ),
                                        ),
                                        false,
                                    );
                                    let pipe_b_s = flg.pipe_od_b.map(|b| format!("/B:{b:.1}")).unwrap_or_default();
                                    let pipe_od_a = flg.pipe_od.map_or_else(
                                        || "待核".into(),
                                        |diameter| format!("{diameter:.1}"),
                                    );
                                    let bore = flg.effective_bore().map_or_else(
                                        || "待核".into(),
                                        |diameter| format!("{diameter:.1}"),
                                    );
                                    gh_kv_chip(
                                        ui,
                                        "管径 Ia / 通孔",
                                        &format!("Φ{pipe_od_a}{pipe_b_s} / 孔Φ{bore}"),
                                        false,
                                    );
                                    let fd = &flg.facing_dims;
                                    match facing.trim().to_ascii_uppercase().as_str() {
                                        "MFM" | "M" | "FM" | "TG" | "T" | "G" => {
                                            if fd.w.is_some() || fd.x.is_some() || fd.y.is_some() || fd.z.is_some() {
                                                gh_kv_chip(
                                                    ui,
                                                    "凹凸/榫槽 W·X·Y·Z",
                                                    &format!(
                                                        "{} / {} / {} / {}",
                                                        fd.w.map_or("—".into(), |v| format!("{v:.1}")),
                                                        fd.x.map_or("—".into(), |v| format!("{v:.1}")),
                                                        fd.y.map_or("—".into(), |v| format!("{v:.1}")),
                                                        fd.z.map_or("—".into(), |v| format!("{v:.1}")),
                                                    ),
                                                    false,
                                                );
                                                gh_kv_chip(
                                                    ui,
                                                    "凹凸高 / 槽深",
                                                    &format!(
                                                        "f2={} / f3={}",
                                                        fd.f2.map_or("—".into(), |v| format!("{v:.1}")),
                                                        fd.f3.map_or("—".into(), |v| format!("{v:.1}")),
                                                    ),
                                                    false,
                                                );
                                            }
                                        }
                                        "RJ" | "RTJ" => {
                                            gh_kv_chip(
                                                ui,
                                                "RJ环号 / 节径P",
                                                &format!(
                                                    "{} | P={} | dmin={}",
                                                    fd.rj_ring_no.as_deref().unwrap_or("—"),
                                                    fd.rj_p.map_or("—".into(), |v| format!("{v:.1}")),
                                                    fd.rj_dmin.map_or("—".into(), |v| format!("{v:.1}")),
                                                ),
                                                false,
                                            );
                                            gh_kv_chip(
                                                ui,
                                                "RJ槽 E×F / Rmax",
                                                &format!(
                                                    "{}×{} (R≤{})",
                                                    fd.rj_e.map_or("—".into(), |v| format!("{v:.2}")),
                                                    fd.rj_f.map_or("—".into(), |v| format!("{v:.2}")),
                                                    fd.rj_rmax.map_or("—".into(), |v| format!("{v:.1}")),
                                                ),
                                                false,
                                            );
                                        }
                                        _ => {
                                            if let Some(rf_d) = flg.rf_diameter {
                                                gh_kv_chip(ui, "突面 d×f1", &format!("Φ{rf_d:.1}×{:.1} mm", flg.rf_height.unwrap_or(2.0)), false);
                                            }
                                        }
                                    }
                                    if let Some(stud_l) = flg.stud_length_for_facing(facing) {
                                        let lsr = flg.stud_lengths.lsr_mm.map_or("—".into(), |v| format!("{v:.0}"));
                                        gh_kv_chip(ui, "推荐螺柱长", &format!("{stud_l:.0} mm (全螺纹LSR={lsr})"), false);
                                    }
                                    if let Some(m) = flg.mass_kg {
                                        gh_kv_chip(ui, "法兰单重", &format!("{m:.1} kg"), true);
                                    }
                                    if ui.small_button("按国标同步外伸壁厚").clicked() {
                                        *projection_mm = recommended_center_projection_with_drc(*dn_mm, *pn_mpa, parent_r_out);
                                        *wall_thickness_mm = recommended_nozzle_wall_mm(*dn_mm);
                                    }
                                } else if *pn_mpa <= 0.0 && !is_class_std {
                                    ui.label(
                                        RichText::new("无法兰直管套管（PN=0，不计管法兰与紧固件）")
                                            .size(10.5)
                                            .color(theme::TEXT_SECONDARY),
                                    );
                                } else {
                                    let pn_txt = if is_class_std { format!("Class {}", *class_rating) } else { format!("PN{:.0}", *pn_mpa * 10.0) };
                                    ui.label(
                                        RichText::new(format!("未收录 DN{:.0} / {pn_txt}，请切换法兰型式或压力等级", *dn_mm))
                                            .size(10.5)
                                            .color(Color32::from_rgb(180, 105, 20)),
                                    );
                                }
                            });
                            let dn_u = dn_mm.round().max(0.0) as u32;
                            let pn_bar_u = (*pn_mpa * 10.0).round().max(0.0) as u32;
                            let hy_lin = pv_standards::find_huyang_lining_thickness(dn_u);
                            let hy_ring = pv_standards::find_huyang_loose_flange_ring(dn_u);
                            let hy_blind = pv_standards::find_huyang_lifting_blind(dn_u);
                            let hy_ptfe_pipe = pv_standards::find_huyang_ptfe_lined_pipe(dn_u);
                            let hy_pl_wt = pv_standards::find_huyang_pl_flange_weight(pn_bar_u, dn_u);
                            if hy_lin.is_some()
                                || hy_ring.is_some()
                                || hy_blind.is_some()
                                || hy_ptfe_pipe.is_some()
                                || hy_pl_wt.is_some()
                            {
                                ui.add_space(4.0);
                                gh_group_box(ui, "企标防腐/活套参考", |ui| {
                                    if let Some(lin) = hy_lin {
                                        gh_kv_chip(
                                            ui,
                                            "PO / 模压四氟",
                                            &format!("PO {}/{} | PTFE {}/{} mm", lin.po_pipe_mm, lin.po_face_mm, lin.ptfe_mold_pipe_mm, lin.ptfe_mold_face_mm),
                                            false,
                                        );
                                    }
                                    if let Some(ring) = hy_ring {
                                        gh_kv_chip(
                                            ui,
                                            "活套环(PN1.0/1.6)",
                                            &format!("外径{:.0}/{:.0} 内{:.0}×{:.0}", ring.od_isostatic_mm, ring.od_straight_mm, ring.id_mm, ring.thickness_mm),
                                            false,
                                        );
                                    }
                                    if let Some(bl) = hy_blind {
                                        gh_kv_chip(
                                            ui,
                                            "吊装盲板",
                                            &format!("D={:.0} K={:.0} {}-Φ{:.0} δ={:.0}", bl.od_mm, bl.bcd_mm, bl.bolt_count, bl.bolt_hole_mm, bl.thickness_mm),
                                            false,
                                        );
                                    }
                                    if let Some(pl) = pv_standards::find_huyang_confirmed_pipe_liner(dn_u)
                                        && let (Some(gb_ptfe), Some(thk)) = (pl.ptfe_gb_od_mm, pl.ptfe_thk_mm)
                                    {
                                        gh_kv_chip(
                                            ui,
                                            "内衬四氟管",
                                            &format!("国标 Φ{gb_ptfe:.0}×{thk:.1} mm"),
                                            false,
                                        );
                                    }
                                    if let Some(pp) = hy_ptfe_pipe {
                                        gh_kv_chip(ui, "衬氟直管(PN16)", &format!("{} 通径{:.0} 衬厚{:.1}", pp.steel_pipe_spec, pp.bore_id_mm, pp.lining_thk_mm), false);
                                    }
                                    if let Some(wt) = hy_pl_wt {
                                        let bl_str = wt
                                            .blind_weight_rf_kg
                                            .map_or_else(String::new, |b| format!(" / 盲板{b:.2}kg"));
                                        gh_kv_chip(
                                            ui,
                                            &format!("PL法兰(PN{})", wt.pn_bar),
                                            &format!("D={:.0}×{:.0} RF {:.2}kg{bl_str}", wt.flange_od_mm, wt.thickness_mm, wt.weight_rf_series1_kg),
                                            false,
                                        );
                                    }
                                });
                            }
                        });
                    });
                    ui.add_space(4.0);
                    // —— ② 骨架写回：三段表单值偏离播种基线的字段落回弹窗真实字段 ——
                    if flg_form.text("flange_type") != Some(flg_seed_type.as_str())
                        && let Some(c) = flg_form.text("flange_type")
                        && let Some(parsed_type) = flange_type_from_code(c)
                    {
                        *flange_type = parsed_type;
                        *flange_type_raw = c.to_string();
                    }
                    spec_wb_text(&flg_form, "facing", &flg_seed_facing, facing);
                    spec_wb_text(&flg_form, "flange_material", &flg_seed_mat, flange_material);
                    spec_wb_text(&mh_form, "manhole_facing", &mh_seed_facing, manhole_facing);
                    spec_wb_text(&mh_form, "manhole_open_dir", &mh_seed_dir, manhole_open_dir);
                    if rp_form.text("reinforce_type") != Some(rp_seed_type.as_str()) {
                        match rp_form.text("reinforce_type") {
                            // 「无补强」为配置切换：撤销补强并清空型式；其余按所选型式启用补强
                            Some("补强圈" | "整体锻管") => {
                                *has_repad = true;
                                spec_wb_text(&rp_form, "reinforce_type", &rp_seed_type, reinforce_type);
                            }
                            _ => {
                                *has_repad = false;
                                reinforce_type.clear();
                            }
                        }
                    }
                    spec_wb_text(&rp_form, "repad_material", &rp_seed_mat, repad_material);
                    // —— ④ 非标覆盖横幅（接管法兰 / 人孔 / 补强圈三段；纯前端反馈不改判定逻辑） ——
                    override_banner_ui(ui, &flg_group, &flg_form);
                    override_banner_ui(ui, &mh_group, &mh_form);
                    override_banner_ui(ui, &rp_group, &rp_form);
                    // ② 三段规格组校验（越界 / 越集阻断提交）+ 备注来源行与骨架状态持久化
                    let mut spec_errs = flg_group.validate(&flg_form.values);
                    spec_errs.extend(mh_group.validate(&mh_form.values));
                    spec_errs.extend(rp_group.validate(&rp_form.values));
                    if !spec_errs.is_empty() {
                        can_confirm_cell.set(false);
                        gh_validation_banner(ui, &spec_errs, &[]);
                    }
                    spec_form_notes_save(ui, ctx, noz_flg_key, &flg_group, &flg_form);
                    spec_form_notes_save(ui, ctx, noz_mh_key, &mh_group, &mh_form);
                    spec_form_notes_save(ui, ctx, noz_rp_key, &rp_group, &rp_form);
                },
                |ui| {
                    let mut action = DialogAction::None;
                    ui.horizontal(|ui| {
                        if ui
                            .small_button("★ 存入企业元件库")
                            .on_hover_text("打开企业复用元件库，将本管口/人孔组件入库复用")
                            .clicked()
                        {
                            open_ent_capture = true;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            action = dialog_footer_checked_buttons_ui(
                                ui,
                                is_edit,
                                true,
                                btn_lbl,
                                can_confirm_cell.get(),
                            );
                        });
                    });
                    action
                },
            )
            .unwrap_or(DialogAction::None);
            if open_ent_capture {
                open_enterprise_library_capture_for_node(app, *edit_id);
            }
            // 组装本帧管口元件载荷（提交与实时预览共用同一构造，消除 25 参规格重复）
            let mut noz_spec = flange_spec_from_dialog(
                *flange_standard,
                flange_standard_code,
                *flange_type,
                flange_type_raw,
                *class_rating,
                facing,
                flange_material,
                repad_material,
                *internal_projection_mm,
                *eccentricity_mm,
                *has_blind_flange,
                *has_mating_fasteners,
                *has_elbow,
                service_purpose,
                reinforce_type,
                *tilt_angle_deg,
                elbow_radius_kind,
                *elbow_orient_deg,
                manhole_open_dir,
                *manhole_open_angle_deg,
                manhole_standard,
                manhole_facing,
                is_manhole.then_some(noz_ui.manhole_h1_mm),
                Some(*generate_part_drawing),
            );
            if *has_elbow && !noz_ui.elbow_standard.trim().is_empty() {
                noz_spec.elbow_standard = noz_ui.elbow_standard.clone();
            }
            let noz_kind = AttachmentKind::Nozzle {
                dn_mm: *dn_mm,
                projection_mm: *projection_mm,
                wall_thickness_mm: *wall_thickness_mm,
                axial_offset_mm: *axial_offset_mm,
                angle_deg: *angle_deg,
                has_repad: *has_repad,
                pn_mpa: *pn_mpa,
                is_manhole: *is_manhole,
                flange_spec: noz_spec,
            };
            if act == DialogAction::Cancel {
                close_clicked = true;
            } else if matches!(
                act,
                DialogAction::ApplyKeepOpen
                    | DialogAction::ConfirmAndContinue
                    | DialogAction::ConfirmClose
            ) {
                if let Ok(mut guard) = LAST_NOZZLE_RECALL.lock() {
                    *guard = Some(LastNozzleRecall {
                        material: material.clone(),
                        dn_mm: *dn_mm,
                        wall_thickness_mm: *wall_thickness_mm,
                        pn_mpa: *pn_mpa,
                        has_repad: *has_repad,
                        flange_standard: *flange_standard,
                        flange_type: *flange_type,
                        class_rating: *class_rating,
                        facing: facing.clone(),
                        flange_material: flange_material.clone(),
                        repad_material: repad_material.clone(),
                        internal_projection_mm: *internal_projection_mm,
                        eccentricity_mm: *eccentricity_mm,
                        has_blind_flange: *has_blind_flange,
                        has_mating_fasteners: *has_mating_fasteners,
                        has_elbow: *has_elbow,
                    });
                }
                if let Some(id) = *edit_id {
                    submit_cmd = Some(EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: noz_kind.clone(),
                    });
                } else if let Some(pid) = pctx
                    .as_ref()
                    .map(|p| p.parent_id)
                    .or_else(|| resolve_target_main_id(app))
                {
                    submit_cmd = Some(EngineCommand::AttachToMain {
                        parent_main_id: pid,
                        name: name.clone(),
                        material: material.clone(),
                        kind: noz_kind.clone(),
                        visual: PartVisual::rgb(46, 198, 92),
                    });
                }
                if noz_ui.attach_internal_baffle
                    && let Some(pid) = pctx
                        .as_ref()
                        .map(|p| p.parent_id)
                        .or_else(|| resolve_target_main_id(app))
                {
                    let (b_lbl, b_kind) = VCAD_NOZZLE_INTERNALS[noz_ui
                        .internal_baffle_idx
                        .min(VCAD_NOZZLE_INTERNALS.len() - 1)];
                    extra_cmds.push(EngineCommand::AttachToMain {
                        parent_main_id: pid,
                        name: format!("{name}-{b_lbl}"),
                        material: material.clone(),
                        kind: AttachmentKind::InternalBaffleOrPipe {
                            baffle_kind: b_kind,
                            axial_offset_mm: *axial_offset_mm,
                            angle_deg: *angle_deg,
                            size_mm: noz_ui.internal_baffle_size_mm,
                            thickness_mm: noz_ui.internal_baffle_thk_mm,
                        },
                        visual: PartVisual::rgb(220, 148, 42),
                    });
                    noz_ui.attach_internal_baffle = false;
                }
                if act == DialogAction::ConfirmAndContinue {
                    *name = next_incremented_tag(name);
                    *axial_offset_mm += 400.0;
                } else if act == DialogAction::ConfirmClose {
                    close_clicked = true;
                }
            }
            state.keep_open = keep_open;
            state.close_clicked = close_clicked;
            if submit_cmd.is_some() {
                state.submit_cmd = submit_cmd.take();
            }
            state.extra_cmds.append(&mut extra_cmds);
            let noz_pid = pctx
                .as_ref()
                .map(|p| p.parent_id)
                .or_else(|| resolve_target_main_id(app));
            if edit_id.is_some() || noz_pid.is_some() {
                let noz_hash = sheet_params_hash(|h| {
                    use std::hash::Hash;
                    name.hash(h);
                    material.hash(h);
                    dn_mm.to_bits().hash(h);
                    projection_mm.to_bits().hash(h);
                    wall_thickness_mm.to_bits().hash(h);
                    axial_offset_mm.to_bits().hash(h);
                    angle_deg.to_bits().hash(h);
                    has_repad.hash(h);
                    pn_mpa.to_bits().hash(h);
                    is_manhole.hash(h);
                    (*flange_standard as u8).hash(h);
                    (*flange_type as u8).hash(h);
                    class_rating.hash(h);
                    facing.hash(h);
                    internal_projection_mm.to_bits().hash(h);
                    eccentricity_mm.to_bits().hash(h);
                    has_blind_flange.hash(h);
                    has_elbow.hash(h);
                    tilt_angle_deg.to_bits().hash(h);
                    elbow_orient_deg.to_bits().hash(h);
                });
                sync_live_preview_tx(
                    app,
                    ctx,
                    state,
                    "nozzle_param",
                    noz_hash,
                    *edit_id,
                    |id| EngineCommand::UpdateAttachment {
                        node_id: id,
                        name: name.clone(),
                        material: material.clone(),
                        kind: noz_kind.clone(),
                    },
                    || EngineCommand::AttachToMain {
                        parent_main_id: noz_pid.unwrap_or(0),
                        name: name.clone(),
                        material: material.clone(),
                        kind: noz_kind.clone(),
                        visual: PartVisual::rgb(46, 198, 92),
                    },
                );
            }
            if !keep_open || close_clicked {
                ctx.data_mut(|d| {
                    d.remove::<NozzleDialogUiState>(noz_ui_id);
                    d.remove_temp::<StandardDrivenHeaderState>(std_id);
                });
                clear_dialog_sheet_preview(
                    ctx,
                    egui::Id::NULL.with(("pv_dlg_sheet_nozzle", edit_id.unwrap_or(0))),
                );
            } else {
                ctx.data_mut(|d| {
                    d.insert_temp(noz_ui_id, noz_ui);
                    d.insert_temp(std_id, std_hdr);
                });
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
    handled
}

/// 计算满足 HG/T 20583 与 SEC-15 动态螺柱/扳手装配包络的推荐中心轴外伸高度（mm）
fn recommended_center_projection_with_drc(dn_mm: f64, pn_mpa: f64, shell_r_out: f64) -> f64 {
    let hg_l1 = pv_engine::recommend_nozzle_projection_mm(dn_mm, pn_mpa, 0.0);
    if pn_mpa <= 0.0 {
        return (shell_r_out + hg_l1).ceil();
    }
    let pn_bar = pn_mpa * 10.0;
    let flg = StandardsCatalog::find_flange_20592_wn(pn_bar, dn_mm);
    let vessel_flg = if flg.is_none() {
        let pn_u = pn_bar.round().clamp(2.0, 420.0) as u32;
        let dn_u = dn_mm.round().max(0.0) as u32;
        StandardsCatalog::find_vessel_flange(VesselFlangeType::LongWeldNeck, pn_u, dn_u)
            .or_else(|| {
                StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeBFlatWeld, pn_u, dn_u)
            })
            .or_else(|| {
                StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeAFlatWeld, pn_u, dn_u)
            })
    } else {
        None
    };
    let flg_thk = flg
        .map(|f| f.flange_thickness)
        .or_else(|| vessel_flg.map(|vf| vf.thickness_c))
        .unwrap_or_else(|| (dn_mm * 0.11).clamp(22.0, 46.0));
    let bolt_dia: f64 = flg
        .and_then(|f| {
            let t = f.bolt_spec.trim();
            let body = t.strip_prefix('M').or_else(|| t.strip_prefix('m'))?;
            let digits: String = body.chars().take_while(char::is_ascii_digit).collect();
            digits.parse::<u32>().ok()
        })
        .map(f64::from)
        .or_else(|| vessel_flg.map(|vf| (vf.bolt_hole_dia / 1.1).round().clamp(12.0, 80.0)))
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

#[cfg(test)]
mod t2c_nozzle_tests {
    use super::*;

    #[test]
    fn test_manhole_entry_opens_tab3() {
        // 1) 从 Ribbon/菜单点「法兰人孔」(is_manhole=true, 无外部种子) 必须直达 Tab 3（人孔/手孔）
        assert_eq!(
            initial_nozzle_dialog_tab(None, true),
            3,
            "法兰人孔入口必须直达页签 3（人孔/手孔）"
        );
        // 2) 普通工艺接管默认打开 Tab 0
        assert_eq!(initial_nozzle_dialog_tab(None, false), 0);
        // 3) 显式种子页签（如双击树构造子件跳转弯头/配对法兰盖）保留并限幅于 0..=3
        assert_eq!(initial_nozzle_dialog_tab(Some(2), true), 2);
        assert_eq!(initial_nozzle_dialog_tab(Some(9), false), 3);
        // 4) 校验 5 类 VCAD 内附件及多种弯头标准选项齐全
        assert_eq!(VCAD_NOZZLE_INTERNALS.len(), 5);
        assert!(ELBOW_STANDARD_OPTIONS.len() >= 3);
    }

    #[test]
    fn test_nonstandard_elbow_and_flange_header_sync() {
        let std_el = pv_standards::find_elbow(100);
        let gb_conf = effective_elbow_conformance(std_el, "GB/T 12459-2017", false, 152.0);
        assert!(!gb_conf.is_non_standard());

        let ent_conf = effective_elbow_conformance(std_el, "企标衬氟/PO弯头", false, 152.0);
        assert!(ent_conf.is_non_standard());
        assert_eq!(ent_conf.format_standard_column(), "非标(按图)");

        let mut code = "HG/T 20592-2009".to_string();
        let mut flg_std = FlangeStandard::Hgt20592_2009;
        let mut flg_type = FlangeType::WeldNeck;
        let mut flg_type_raw = "WN".to_string();
        let mut pn = 0.0;
        sync_pipe_flange_standard_from_code(
            "HG/T 20615-2009",
            &mut code,
            &mut flg_std,
            &mut flg_type,
            &mut flg_type_raw,
            &mut pn,
            300,
        );
        assert_eq!(code, "HG/T 20615-2009");
        assert_eq!(flg_std, FlangeStandard::Hgt20615_2009);
        assert!(pn > 0.0);
    }
}
