//! 衬里法兰翻边加工图（实算加长螺栓 + 翻边有效通径 + 通气检漏孔）
//!
//! 工程红线（第 3D-1 批）：
//! - 彻底消除历史 80.0mm 硬编码基准螺柱长；
//! - 设备法兰、管口管法兰、人孔紧固件的加长螺栓推导与 `pv-fab-quote/src/bom/lining_bolt_source.rs`
//!   保持 100% 同源口径（均直调 `pv-lining` 的 `compute_extended_bolt_length` 与
//!   `compute_lining_bolt_length_from_geometry`，消费 `pv-standards` 的 GB/T 6170 螺母厚与
//!   HG/T 20613 螺柱长度规整）；失源显式标注待溯源，禁止经验倍数/定值估算；
//! - 接管翻边有效内径、缩减率、圆角、展开外径与通气检漏孔布置均直调 `pv-lining` 实算接口。

use super::PartDrawOverrides;
use super::common::{draw_part_notes, setup_part_sheet_frame};
use crate::dxf::PaperSize;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_lining::{
    BoltExtensionResult, FlangeBoltLengthInput, NozzleFlaringDetail, NozzleFlaringDetailInput,
    VentNozzleEntry, VentWeepHoleInput, VentWeepHolePlan, compute_extended_bolt_length,
    compute_lining_bolt_length_from_geometry, compute_nozzle_flaring_detail,
    derive_vent_weep_holes,
};
use pv_model::{AttachmentKind, MainComponentKind, MainPartExtraMeta, NodeId, PvDocument};
use pv_standards::{
    FlangeStandard, FlangeType, ManholeHandholeRecord, StandardsCatalog, UnifiedFlangeRecord,
    VesselFlangeActual, VesselFlangeRecord, VesselFlangeType, check_vessel_flange_conformance,
    find_nbt47027_thread,
};

/// 翻边侧数：配对法兰双侧翻边衬里（与 BOM 唯一口径一致）
const FLANGED_SIDES: u8 = 2;
/// 管法兰与人孔默认垫片厚度（mm）
const PIPE_FLANGE_GASKET_MM: f64 = 3.0;
/// 设备法兰默认垫片厚度（mm）
const VESSEL_FLANGE_GASKET_MM: f64 = 4.5;

/// 单台法兰/管口的内衬加长螺栓实算记录
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LiningFlangeBoltEntry {
    /// 构件或管口位号（如 `"N1"` / `"设备法兰"`）
    pub tag: String,
    /// 法兰规格简述（如 `"DN100 PN16 WN RF"`）
    pub flange_label: String,
    /// 螺栓规格（如 `"M16"` / `"M20"`，失源为空串）
    pub bolt_spec: String,
    /// 螺栓数量
    pub bolt_count: Option<u32>,
    /// 实算加长结果（失源时为 `None`，严禁估算占位）
    pub result: Option<BoltExtensionResult>,
    /// 溯源口径或失源诊断说明
    pub source_note: String,
}

/// 衬里法兰翻边加工图完整参数载体（消除多参签名的结构体封装）
#[derive(Debug, Clone)]
pub(crate) struct LiningFlangeSheetSpec {
    /// 衬里名称标签
    pub lining_label: String,
    /// 衬里名义厚度（mm）
    pub lining_thickness_mm: f64,
    /// 主代表法兰加长螺栓（优先设备法兰，其次管口/人孔；全失源时为 `None`）
    pub primary_bolt: Option<LiningFlangeBoltEntry>,
    /// 全设备所有受内衬翻边影响的法兰螺栓清单
    pub bolt_rows: Vec<LiningFlangeBoltEntry>,
    /// 全设备内衬接管翻边细部（有效通径、圆角、展开外径、小通径告警）
    pub flaring_details: Vec<NozzleFlaringDetail>,
    /// 整机通气检漏孔布置方案
    pub vent_plan: VentWeepHolePlan,
}

/// 衬里法兰翻边加工图待挂载聚合信息
pub(super) struct LiningFlangeGroupSeed {
    pub anchor_id: NodeId,
    pub fingerprint: String,
    pub cutting_size: String,
    pub quantity: u32,
    pub spec: LiningFlangeSheetSpec,
}

/// 解析公制螺栓规格公称直径（`"M24"` / `"M24×2"` → 24，域 6~100）
fn parse_metric_bolt_dia_mm(spec: &str) -> Option<u32> {
    let rest = spec
        .trim()
        .strip_prefix('M')
        .or_else(|| spec.trim().strip_prefix('m'))?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u32>().ok().filter(|d| (6..=100).contains(d))
}

/// 查询公制螺柱标准螺距（NB/T 47027 表 1 优先，表外取 GB/T 196 粗牙标准）
fn metric_thread_pitch_mm(dia_mm: u32) -> Option<f64> {
    if let Some(spec) = find_nbt47027_thread(dia_mm) {
        return Some(spec.pitch_mm);
    }
    match dia_mm {
        10 => Some(1.5),
        12 => Some(1.75),
        14 => Some(2.0),
        18 | 22 => Some(2.5),
        33 => Some(3.5),
        39 => Some(4.0),
        45 => Some(4.5),
        52 => Some(5.0),
        56 | 60 => Some(5.5),
        64 => Some(6.0),
        _ => None,
    }
}

/// 由法兰真实几何量直调 `pv_lining::compute_lining_bolt_length_from_geometry`
fn compute_from_geometry_strict(
    c1_mm: f64,
    c2_mm: f64,
    gasket_mm: f64,
    dia_mm: u32,
    lining_thickness_mm: f64,
) -> Option<BoltExtensionResult> {
    if !c1_mm.is_finite() || c1_mm <= 0.0 || !c2_mm.is_finite() || c2_mm <= 0.0 {
        return None;
    }
    let pitch = metric_thread_pitch_mm(dia_mm)?;
    let res = compute_lining_bolt_length_from_geometry(&FlangeBoltLengthInput {
        c1_mm,
        c2_mm,
        gasket_thickness_mm: gasket_mm,
        flanged_sides: FLANGED_SIDES,
        lining_thickness_mm,
        thread_dia_mm: dia_mm,
        thread_pitch_mm: pitch,
        nut_thickness_mm: None,
        thread_allowance_mm: None,
    });
    (res.recommended_bolt_length_mm > 0.0).then_some(res)
}

/// 管法兰内衬加长螺栓实算（与 BOM `pipe_flange_lining_bolt` 同源）
fn resolve_pipe_flange_bolt(
    frec: &UnifiedFlangeRecord,
    facing: &str,
    lining_thickness_mm: f64,
) -> (Option<BoltExtensionResult>, &'static str) {
    if let Some(base) = frec.stud_length_for_facing(facing).filter(|v| *v > 0.0) {
        return (
            Some(compute_extended_bolt_length(
                base,
                lining_thickness_mm,
                FLANGED_SIDES,
            )),
            "官标原表+HG/T 20613",
        );
    }
    if let Some(dia) = parse_metric_bolt_dia_mm(&frec.bolt_spec)
        && let Some(res) = compute_from_geometry_strict(
            frec.flange_thickness,
            frec.flange_thickness,
            PIPE_FLANGE_GASKET_MM,
            dia,
            lining_thickness_mm,
        )
    {
        return (Some(res), "几何实算(GB/T 6170+HG/T 20613)");
    }
    (None, "待溯源(缺螺柱原表与规格)")
}

/// 设备法兰内衬加长螺栓实算（与 BOM `vessel_flange_lining_bolt` 同源）
fn resolve_vessel_flange_bolt(
    fl_meta: &MainPartExtraMeta,
    vf_hit: Option<&'static VesselFlangeRecord>,
    conf_exact: bool,
    lining_thickness_mm: f64,
) -> (Option<BoltExtensionResult>, String, &'static str) {
    let spec_str = if !fl_meta.flange_bolt_spec.trim().is_empty() {
        fl_meta.flange_bolt_spec.trim().to_string()
    } else if let Some(vf) = vf_hit.filter(|_| conf_exact) {
        format!("M{:.0}", vf.bolt_diameter_mm())
    } else if let Some(d) = fl_meta.flange_bolt_dia_mm.filter(|v| *v > 0.0) {
        format!("M{d:.0}")
    } else {
        String::new()
    };
    if let Some(base) = fl_meta.flange_stud_length_mm.filter(|v| *v > 0.0) {
        return (
            Some(compute_extended_bolt_length(
                base,
                lining_thickness_mm,
                FLANGED_SIDES,
            )),
            spec_str,
            "侧表基准+HG/T 20613",
        );
    }
    let gasket = fl_meta
        .flange_gasket_thickness_mm
        .filter(|v| *v > 0.0)
        .unwrap_or(VESSEL_FLANGE_GASKET_MM);
    if let Some(vf) = vf_hit.filter(|_| conf_exact) {
        let dia = vf.bolt_diameter_mm().round().max(0.0) as u32;
        if let Some(res) = compute_from_geometry_strict(
            vf.thickness_c,
            vf.thickness_c,
            gasket,
            dia,
            lining_thickness_mm,
        ) {
            return (Some(res), spec_str, "NB/T 47023几何实算");
        }
    }
    let dia = fl_meta
        .flange_bolt_dia_mm
        .filter(|v| *v > 0.0)
        .map(|v| v.round() as u32)
        .or_else(|| parse_metric_bolt_dia_mm(&fl_meta.flange_bolt_spec));
    if let (Some(dia), Some(ring_t)) = (dia, fl_meta.flange_ring_thickness_mm.filter(|v| *v > 0.0))
        && let Some(res) =
            compute_from_geometry_strict(ring_t, ring_t, gasket, dia, lining_thickness_mm)
    {
        return (Some(res), spec_str, "侧表几何实算");
    }
    (None, spec_str, "待溯源(缺标准法兰参数)")
}

/// 人孔/手孔内衬加长螺栓实算（与 BOM `manhole_lining_bolt` 同源）
fn resolve_manhole_bolt(
    rec: &ManholeHandholeRecord,
    lining_thickness_mm: f64,
) -> (Option<BoltExtensionResult>, &'static str) {
    if rec.bolt_length_mm > 0.0 {
        return (
            Some(compute_extended_bolt_length(
                rec.bolt_length_mm,
                lining_thickness_mm,
                FLANGED_SIDES,
            )),
            "人孔原表+HG/T 20613",
        );
    }
    if let Some(dia) = parse_metric_bolt_dia_mm(rec.bolt_spec)
        && let Some(res) = compute_from_geometry_strict(
            rec.flange_thk_mm,
            rec.cover_thk_mm,
            PIPE_FLANGE_GASKET_MM,
            dia,
            lining_thickness_mm,
        )
    {
        return (Some(res), "人孔几何实算");
    }
    (None, "待溯源(缺人孔螺柱参数)")
}

/// 采集整机内衬翻边加工图数据：全部螺栓实算、接管翻边有效通径与通气检漏孔方案
pub(crate) fn collect_lining_flange_spec(doc: &PvDocument) -> LiningFlangeSheetSpec {
    let lining_t = doc.lining.thickness_mm;
    let mut vessel_rows = Vec::new();
    let mut nozzle_rows = Vec::new();
    let mut flaring_details = Vec::new();
    let mut vent_nozzles = Vec::new();
    let mut shell_course_count: u32 = 0;
    let mut head_count: u32 = 0;

    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            match &mc.kind {
                MainComponentKind::Cylinder { .. } => {
                    shell_course_count = shell_course_count.saturating_add(1);
                }
                MainComponentKind::EllipticalHead { .. }
                | MainComponentKind::SphericalDishedHead { .. }
                | MainComponentKind::FlatCover { .. }
                | MainComponentKind::SphereShell { .. } => {
                    head_count = head_count.saturating_add(1);
                }
                MainComponentKind::EquipmentFlange {
                    inner_diameter_mm,
                    outer_diameter_mm,
                    pn_mpa,
                    bolt_count,
                    height_mm,
                    facing,
                    ..
                } => {
                    let fl_meta = doc.get_main_extra_meta(mc.id);
                    let mc_std_ov = doc.get_standard_override(mc.id);
                    let vf_hit = VesselFlangeType::from_designation(
                        &fl_meta.flange_type_label,
                        &fl_meta.flange_standard,
                    )
                    .and_then(|ft| {
                        StandardsCatalog::select_vessel_flange(ft, *pn_mpa, *inner_diameter_mm)
                    });
                    let conf = check_vessel_flange_conformance(
                        vf_hit,
                        VesselFlangeActual {
                            outer_diameter_mm: (*outer_diameter_mm > 0.0)
                                .then_some(*outer_diameter_mm),
                            bolt_circle_mm: (fl_meta.flange_bcd_mm > 0.0)
                                .then_some(fl_meta.flange_bcd_mm),
                            bolt_hole_dia_mm: None,
                            bolt_count: (*bolt_count > 0).then_some(*bolt_count),
                            thickness_c_mm: fl_meta.flange_ring_thickness_mm.filter(|v| *v > 0.0),
                            total_height_h_mm: (*height_mm > 0.0).then_some(*height_mm),
                            rf_dia_d_mm: fl_meta
                                .flange_facing_d_mm
                                .filter(|_| matches!(facing.as_str(), "RF" | "FF")),
                            rf_height_f1_mm: fl_meta
                                .flange_facing_f1_mm
                                .filter(|_| matches!(facing.as_str(), "RF" | "FF")),
                        },
                        mc_std_ov.as_ref(),
                    );
                    let (res, bolt_spec, note) =
                        resolve_vessel_flange_bolt(&fl_meta, vf_hit, conf.is_exact(), lining_t);
                    vessel_rows.push(LiningFlangeBoltEntry {
                        tag: mc.name.clone(),
                        flange_label: format!("设备法兰 DN{inner_diameter_mm:.0} PN{pn_mpa:.1}"),
                        bolt_spec,
                        bolt_count: (*bolt_count > 0).then_some(*bolt_count),
                        result: res,
                        source_note: note.to_string(),
                    });
                }
                _ => {}
            }

            for att in &mc.attachments {
                let AttachmentKind::Nozzle {
                    dn_mm,
                    projection_mm,
                    wall_thickness_mm,
                    pn_mpa,
                    is_manhole,
                    flange_spec,
                    ..
                } = &att.kind
                else {
                    continue;
                };
                vent_nozzles.push(VentNozzleEntry {
                    tag: att.name.clone(),
                    dn_mm: *dn_mm,
                    projection_len_mm: *projection_mm,
                });

                let (ri_mm, ro_mm) =
                    flange_spec.effective_pipe_radii_mm(*dn_mm, *wall_thickness_mm, *is_manhole);
                let pipe_di_mm = ri_mm * 2.0;
                let dn_u = dn_mm.round().max(0.0) as u32;
                let mut seal_face_od_mm = pv_standards::find_lining_flange_spec(dn_u)
                    .map_or(ro_mm * 2.0 + 24.0, |s| s.flare_od_mm);

                if *is_manhole && !flange_spec.has_elbow && !flange_spec.is_class_series() {
                    let std_f = (!flange_spec.manhole_standard.trim().is_empty())
                        .then_some(flange_spec.manhole_standard.as_str());
                    let face_f = if !flange_spec.manhole_facing.trim().is_empty() {
                        Some(flange_spec.manhole_facing.as_str())
                    } else if !flange_spec.facing.trim().is_empty() {
                        Some(flange_spec.facing.as_str())
                    } else {
                        None
                    };
                    if let Some(rec) = StandardsCatalog::find_manhole_handhole_exact(
                        false,
                        std_f,
                        face_f,
                        dn_u.max(100),
                        *pn_mpa,
                    ) {
                        let (res, note) = resolve_manhole_bolt(rec, lining_t);
                        nozzle_rows.push(LiningFlangeBoltEntry {
                            tag: att.name.clone(),
                            flange_label: format!(
                                "人孔 DN{:.0} {}",
                                dn_mm,
                                flange_spec.pressure_display(*pn_mpa)
                            ),
                            bolt_spec: rec.bolt_spec.to_string(),
                            bolt_count: Some(rec.bolt_count),
                            result: res,
                            source_note: note.to_string(),
                        });
                    }
                } else if *pn_mpa > 0.0 || flange_spec.is_class_series() {
                    let flg_std = FlangeStandard::from_standard_name(
                        &flange_spec.standard,
                        flange_spec.is_class_series(),
                    );
                    let flg_type = FlangeType::from_code(&flange_spec.flange_type);
                    let query_p = if flange_spec.is_class_series() {
                        flange_spec.class_rating.map(f64::from)
                    } else {
                        Some(*pn_mpa * 10.0)
                    };
                    if let Some(frec) =
                        flg_std
                            .zip(flg_type)
                            .zip(query_p)
                            .and_then(|((std, ty), p)| {
                                StandardsCatalog::find_flange(std, ty, p, *dn_mm)
                            })
                    {
                        if let Some(rf_od) = frec.rf_diameter.filter(|v| *v > pipe_di_mm) {
                            seal_face_od_mm = rf_od;
                        }
                        let (res, note) =
                            resolve_pipe_flange_bolt(frec, &flange_spec.facing, lining_t);
                        nozzle_rows.push(LiningFlangeBoltEntry {
                            tag: att.name.clone(),
                            flange_label: format!(
                                "DN{:.0} {} {} {}",
                                frec.dn_mm,
                                frec.pressure_str,
                                flange_spec.flange_type,
                                flange_spec.facing
                            ),
                            bolt_spec: frec.bolt_spec.clone(),
                            bolt_count: Some(frec.bolt_count),
                            result: res,
                            source_note: note.to_string(),
                        });
                    }
                }

                let seal_face_width_mm = ((seal_face_od_mm - pipe_di_mm) * 0.5).max(0.0);
                if let Some(detail) = compute_nozzle_flaring_detail(&NozzleFlaringDetailInput {
                    nozzle_tag: att.name.clone(),
                    inner_diameter_mm: pipe_di_mm,
                    flange_seal_face_od_mm: seal_face_od_mm,
                    flange_seal_face_width_mm: seal_face_width_mm,
                    lining_thickness_mm: lining_t,
                    flaring_radius_mm: None,
                }) {
                    flaring_details.push(detail);
                }
            }
        }
    }

    let mut bolt_rows = vessel_rows;
    bolt_rows.extend(nozzle_rows);
    let primary_bolt = bolt_rows
        .iter()
        .find(|r| r.result.is_some())
        .or_else(|| bolt_rows.first())
        .cloned();

    let eff_mode = pv_calc::infer_document_ptfe_mode(doc);
    let system = pv_calc::lining_spec_to_system_with_mode(&doc.lining, Some(eff_mode));
    let vent_plan = derive_vent_weep_holes(&VentWeepHoleInput {
        shell_course_count,
        head_count,
        lining: system,
        nozzles: vent_nozzles,
    });

    LiningFlangeSheetSpec {
        lining_label: doc.lining.kind.label().to_string(),
        lining_thickness_mm: lining_t,
        primary_bolt,
        bolt_rows,
        flaring_details,
        vent_plan,
    }
}

/// 若文档启用内衬加长螺栓，生成部件图聚合种子（完全替代原 L2659~2713 的 80.0 硬编码）
pub(super) fn build_lining_flange_group_seed(doc: &PvDocument) -> Option<LiningFlangeGroupSeed> {
    if doc.lining.kind == pv_model::LiningKind::None
        || !doc.lining.extend_bolts
        || doc.lining.thickness_mm <= 0.0
    {
        return None;
    }
    let anchor = doc
        .assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .find(|m| matches!(m.kind, MainComponentKind::EquipmentFlange { .. }))
        .or_else(|| {
            doc.assemblies
                .iter()
                .flat_map(|a| a.main_chain.iter())
                .next()
        })?;
    let spec = collect_lining_flange_spec(doc);
    let flange_qty = spec.bolt_rows.len().max(1);
    let bolt_tag = match spec.primary_bolt.as_ref() {
        Some(row) if let Some(res) = row.result => {
            if row.bolt_spec.is_empty() {
                format!("L={:.0}", res.recommended_bolt_length_mm)
            } else {
                format!("{}×{:.0}", row.bolt_spec, res.recommended_bolt_length_mm)
            }
        }
        _ => "待溯源".to_string(),
    };
    Some(LiningFlangeGroupSeed {
        anchor_id: anchor.id,
        fingerprint: format!(
            "LiningFlg|{}|t{:.1}|{}|x{}",
            spec.lining_label, spec.lining_thickness_mm, bolt_tag, flange_qty
        ),
        cutting_size: format!("翻边厚 {:.1} 螺栓→{bolt_tag}", spec.lining_thickness_mm),
        quantity: u32::try_from(flange_qty).unwrap_or(1),
        spec,
    })
}

/// 绘制简单双列/四列参数表（辅助子函数，避免主渲染函数臃肿）
fn draw_compact_table(
    sheet: &mut DrawingSheet,
    x: f64,
    y_top: f64,
    w: f64,
    scale: f64,
    title: &str,
    rows: &[String],
) -> f64 {
    let th = 2.6 * scale;
    let row_h = 6.2 * scale;
    let total_rows = rows.len() + 1;
    let h = total_rows as f64 * row_h;
    let y0 = y_top - h;
    sheet.add_rect("PV_TABLE", x, y0, w, h);
    for r in 1..total_rows {
        let ry = y0 + r as f64 * row_h;
        sheet.add_line("PV_TABLE", x, ry, x + w, ry);
    }
    sheet.add_text(
        "PV_TABLE",
        x + 2.0 * scale,
        y_top - row_h * 0.68,
        th,
        0.0,
        TextAlign::Left,
        title,
    );
    for (i, line) in rows.iter().enumerate() {
        let ry = y_top - (i + 2) as f64 * row_h + row_h * 0.30;
        sheet.add_text(
            "PV_TEXT",
            x + 2.0 * scale,
            ry,
            th * 0.92,
            0.0,
            TextAlign::Left,
            line,
        );
    }
    y0
}

/// 衬里法兰翻边加工图（翻边剖面 + 实算加长螺栓明细表 + 翻边有效通径表 + 通气检漏孔技术要求）
pub(super) fn build_lining_flange_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    spec: &LiningFlangeSheetSpec,
    quantity: u32,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    let paper = over.paper.unwrap_or(PaperSize::A3);
    let scale = over.forced_scale.unwrap_or(4.0);
    let vm = |v: f64| v * scale;
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        scale,
        doc,
        part_no,
        part_name,
        &format!("衬里 {}", spec.lining_label),
        quantity,
        "HG/T 20613-2009",
        over.lang,
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.30;
    let base_y = iy0 + (iy1 - iy0) * 0.30;

    // 翻边剖面示意：法兰盘 + 螺柱 + 衬里翻边包覆线
    let fl_w = vm(60.0);
    let fl_h = vm(24.0);
    sheet.add_rect("PV_OUTLINE", cx - fl_w * 0.5, base_y + fl_h, fl_w, fl_h);
    sheet.add_rect("PV_OUTLINE", cx - fl_w * 0.5, base_y, fl_w * 0.32, fl_h);
    sheet.add_polyline(
        "PV_LINING",
        vec![
            (cx - fl_w * 0.5 - vm(10.0), base_y + fl_h + vm(6.0)),
            (cx - fl_w * 0.5 - vm(10.0), base_y + fl_h + vm(2.0)),
            (cx + fl_w * 0.5 + vm(10.0), base_y + fl_h + vm(2.0)),
            (cx + fl_w * 0.5 + vm(10.0), base_y + fl_h + vm(6.0)),
        ],
        false,
    );
    let bolt_top = base_y + fl_h * 2.0 + vm(18.0);
    sheet.add_line("PV_HOLE", cx, base_y, cx, bolt_top);
    let added_vis = spec
        .primary_bolt
        .as_ref()
        .and_then(|b| b.result)
        .map_or(6.0, |r| (r.added_length_mm * 0.5).max(6.0));
    sheet.add_line(
        "PV_WELD",
        cx - vm(3.0),
        bolt_top - vm(added_vis),
        cx + vm(3.0),
        bolt_top - vm(added_vis),
    );
    let dim_label = match spec.primary_bolt.as_ref() {
        Some(row) if let Some(res) = row.result => {
            let prefix = if row.bolt_spec.is_empty() {
                "螺栓".to_string()
            } else {
                format!("螺栓 {}", row.bolt_spec)
            };
            format!(
                "{prefix}×{:.0}(原{:.0}+{:.0})",
                res.recommended_bolt_length_mm, res.base_bolt_length_mm, res.added_length_mm
            )
        }
        _ => "螺栓长度待溯源".to_string(),
    };
    sheet.add_vertical_dim(
        base_y + fl_h * 2.0,
        bolt_top,
        cx + fl_w * 0.5 + vm(22.0),
        cx + fl_w * 0.5 + vm(36.0),
        th,
        dim_label,
    );
    let min_flare_r = (1.5 * spec.lining_thickness_mm).max(6.0);
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - vm(22.0),
        th * 1.0,
        0.0,
        TextAlign::Center,
        format!(
            "{} 翻边厚 {:.1}mm  最小翻边圆角 R≥{min_flare_r:.1}mm",
            spec.lining_label, spec.lining_thickness_mm
        ),
    );

    // 右侧上方：加长螺栓实算明细表
    let tbl_w = 136.0 * scale;
    let tbl_x = ix1 - tbl_w - 8.0 * scale;
    let bolt_lines: Vec<String> = if spec.bolt_rows.is_empty() {
        vec!["未检出法兰/接管紧固件，加长螺栓待溯源".to_string()]
    } else {
        spec.bolt_rows
            .iter()
            .take(8)
            .map(|r| match r.result {
                Some(res) => format!(
                    "{} {}×{:.0} (n={} 原{:.0}→{:.0})",
                    r.tag,
                    if r.bolt_spec.is_empty() {
                        "螺柱"
                    } else {
                        &r.bolt_spec
                    },
                    res.recommended_bolt_length_mm,
                    r.bolt_count.unwrap_or(0),
                    res.base_bolt_length_mm,
                    res.recommended_bolt_length_mm
                ),
                None => format!("{} {} {}", r.tag, r.flange_label, r.source_note),
            })
            .collect()
    };
    let mut cursor_y = draw_compact_table(
        &mut sheet,
        tbl_x,
        iy1 - 8.0 * scale,
        tbl_w,
        scale,
        "加长螺栓实算明细（与 BOM 同源 / HG/T 20613）",
        &bolt_lines,
    );

    // 右侧中部：接管翻边有效内径明细表
    if !spec.flaring_details.is_empty() {
        let flare_lines: Vec<String> = spec
            .flaring_details
            .iter()
            .take(6)
            .map(|d| {
                let warn = if d.min_bore_warning {
                    " [小通径预警]"
                } else {
                    ""
                };
                format!(
                    "{} 有效内径 Φ{:.1} (缩{:.1}%) R={:.1} 展开Φ{:.1}{warn}",
                    d.nozzle_tag,
                    d.effective_bore_mm,
                    d.bore_reduction_pct,
                    d.flaring_radius_mm,
                    d.flaring_expanded_od_mm
                )
            })
            .collect();
        cursor_y = draw_compact_table(
            &mut sheet,
            tbl_x,
            cursor_y - 5.0 * scale,
            tbl_w,
            scale,
            "接管翻边有效内径与圆角明细（pv-lining 实算）",
            &flare_lines,
        );
    }

    // 技术要求：翻边、螺栓、通气检漏孔与电火花检测
    let mut notes = vec![format!(
        "衬里在配对法兰密封面处翻边包覆，翻边厚 {:.1}mm，翻边圆角 R≥{min_flare_r:.1}mm。",
        spec.lining_thickness_mm
    )];
    if let Some(row) = spec.primary_bolt.as_ref()
        && let Some(res) = row.result
    {
        notes.push(format!(
            "主控法兰「{}」螺栓 {} 由原 {:.0}mm 加长至 {:.0}mm（+{:.1}mm，{}）。",
            row.tag,
            if row.bolt_spec.is_empty() {
                "螺柱"
            } else {
                &row.bolt_spec
            },
            res.base_bolt_length_mm,
            res.recommended_bolt_length_mm,
            res.added_length_mm,
            row.source_note
        ));
    } else {
        notes
            .push("本设备未检出可溯源基准法兰参数，加长螺栓长度待补录标准法兰后复核。".to_string());
    }
    if spec.vent_plan.required {
        let dia = spec.vent_plan.holes.first().map_or(6.0, |h| h.hole_dia_mm);
        notes.push(format!(
            "通气检漏孔：共 {} 处（孔径 Φ{:.0}），焊前钻孔、严禁焊后封堵，出厂前吹扫复验。",
            spec.vent_plan.total_count, dia
        ));
    } else if let Some(reason) = &spec.vent_plan.exempt_reason {
        notes.push(format!("通气检漏孔豁免：{reason}。"));
    }
    if spec.vent_plan.requires_spark_leak_test {
        notes.push(
            "翻边面不得有接缝与修补痕迹；出厂前按规定电压做电火花检漏及气密复验。".to_string(),
        );
    }
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy1 - 8.0 * scale,
        scale,
        &notes,
    );
    let _ = cursor_y;
    sheet
}
