//! 内衬加长螺栓同源实算与管板覆层净面积适配模块（BOM 专用）
//!
//! 工程红线（第 3D-1 批）：
//! 1. 内衬翻边加长螺栓严禁使用 `2.8×C`、`1.6×H` 或 `80.0` 等经验倍数/硬编码；
//!    - 管法兰：优先消费 `pv-standards` HG/T 20592/20615 密封面 `stud_lengths` 原表
//!      经 `pv_lining::compute_extended_bolt_length` 加双侧翻边厚并按 HG/T 20613 圆整；
//!      原表缺失时调用 `pv_lining::compute_lining_bolt_length_from_geometry`（直调
//!      GB/T 6170 螺母真值表与 HG/T 20613 螺柱长度规整）；仍缺参数时返回 `None`
//!      并推送诊断告警。
//!    - 设备法兰：依次走侧表覆写 `flange_stud_length_mm` → NB/T 47023 精确记录几何
//!      实算 → 侧表几何实算（均经 `pv-lining` 实算接口）；全失源则诊断返回 `None`。
//!    - 人孔/手孔：优先消费标准原表 `bolt_length_mm`，缺失时按盘厚+盖厚走几何实算。
//! 2. 管板覆层/内衬净面积直调 `pv_calc::compute_tubesheet_lining_area_m2`（外径扣两侧
//!    8mm 垫片占位、单面、扣穿管孔），与整机衬里面积核算口径 100% 同源。

use super::{BomCategory, BomItem, WeightSource};
use crate::material::MaterialGroup;
use pv_lining::{
    BoltExtensionResult, FlangeBoltLengthInput, compute_extended_bolt_length,
    compute_lining_bolt_length_from_geometry,
};
use pv_model::{MainComponentKind, MainPartExtraMeta, NodeId};
use pv_standards::{
    CARBON_STEEL_DENSITY_KG_M3, ManholeHandholeRecord, StandardConformance, UnifiedFlangeRecord,
    VesselFlangeRecord, find_hex_nut_washer, find_nbt47027_thread,
};

/// 翻边侧数：配对法兰双侧翻边衬里（接管法兰、设备法兰与人孔统一按双侧取 2）
pub(super) const FLANGED_SIDES: u8 = 2;

/// 管法兰默认垫片厚度（mm，HG/T 20610 常规非金属/缠绕垫片）
const PIPE_FLANGE_GASKET_MM: f64 = 3.0;

/// 设备法兰默认垫片厚度（mm，NB/T 47024~47026 缠绕/包覆垫片）
const VESSEL_FLANGE_GASKET_MM: f64 = 4.5;

/// 解析公制螺栓规格的螺纹公称直径（如 `"M24"` / `"M24×2"` / `"M24x2"` → 24）
///
/// 直径域钳制在 6~100 mm；前缀缺失、越界或解析失败返回 `None`。
pub(super) fn parse_metric_bolt_dia_mm(spec: &str) -> Option<u32> {
    let s = spec.trim();
    let rest = s.strip_prefix('M').or_else(|| s.strip_prefix('m'))?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return None;
    }
    digits.parse::<u32>().ok().filter(|d| (6..=100).contains(d))
}

/// 查询公制螺柱标准螺距（mm）：优先查 `pv-standards` NB/T 47027-2012 表 1，
/// 表外常规公制粗牙按 GB/T 196-2003 标准螺距查表，未知规格返回 `None`。
pub(super) fn metric_thread_pitch_mm(dia_mm: u32) -> Option<f64> {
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

/// 由法兰真实几何量直接调用 `pv_lining::compute_lining_bolt_length_from_geometry` 实算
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

/// 管法兰（HG/T 20592/20615 管口配对法兰）内衬加长螺栓实算
///
/// 溯源链：① 密封面原表 `stud_lengths` + `compute_extended_bolt_length`；
/// ② 原表缺失时按盘厚 `C1=C2=flange_thickness` + 垫片 3mm + GB/T 6170 螺母厚
/// 调 `compute_lining_bolt_length_from_geometry` 实算；③ 仍缺失则推入诊断返回 `None`。
pub(super) fn pipe_flange_lining_bolt(
    frec: &UnifiedFlangeRecord,
    facing: &str,
    lining_thickness_mm: f64,
    nozzle_name: &str,
    warnings: &mut Vec<String>,
) -> Option<BoltExtensionResult> {
    if let Some(base) = frec.stud_length_for_facing(facing).filter(|v| *v > 0.0) {
        return Some(compute_extended_bolt_length(
            base,
            lining_thickness_mm,
            FLANGED_SIDES,
        ));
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
        return Some(res);
    }
    warnings.push(format!(
        "管口「{nozzle_name}」配对法兰 DN{:.0} {} 按密封面 {} 查无标准螺柱长且几何/规格「{}」无法实算，翻边加长螺栓长度待溯源（禁止经验倍数估算）",
        frec.dn_mm,
        frec.pressure_str,
        facing.trim(),
        frec.bolt_spec
    ));
    None
}

/// 设备法兰（NB/T 47021~47023 容器法兰）内衬加长螺栓实算
///
/// 溯源链：① 侧表覆写 `flange_stud_length_mm` + `compute_extended_bolt_length`；
/// ② NB/T 47023 精确标准记录经 `compute_lining_bolt_length_from_geometry` 实算；
/// ③ 侧表盘厚与螺柱直径齐备时经 `compute_lining_bolt_length_from_geometry` 实算；
/// ④ 全失源显式诊断返回 `None`（禁止 `1.6×H` / `80.0` 近似）。
pub(super) fn vessel_flange_lining_bolt(
    fl_meta: &MainPartExtraMeta,
    vf_hit: Option<&'static VesselFlangeRecord>,
    conf_exact: bool,
    lining_thickness_mm: f64,
    flange_name: &str,
    warnings: &mut Vec<String>,
) -> Option<BoltExtensionResult> {
    if let Some(base) = fl_meta.flange_stud_length_mm.filter(|v| *v > 0.0) {
        return Some(compute_extended_bolt_length(
            base,
            lining_thickness_mm,
            FLANGED_SIDES,
        ));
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
            return Some(res);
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
        return Some(res);
    }
    warnings.push(format!(
        "设备法兰「{flange_name}」侧表覆写、标准记录与几何参数均无法实算基准螺柱长，翻边加长螺栓长度待溯源（禁止经验倍数估算）"
    ));
    None
}

/// 人孔/手孔（HG/T 21515~21535）内衬加长螺栓实算
pub(super) fn manhole_lining_bolt(
    rec: &ManholeHandholeRecord,
    lining_thickness_mm: f64,
    att_name: &str,
    warnings: &mut Vec<String>,
) -> Option<BoltExtensionResult> {
    if rec.bolt_length_mm > 0.0 {
        return Some(compute_extended_bolt_length(
            rec.bolt_length_mm,
            lining_thickness_mm,
            FLANGED_SIDES,
        ));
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
        return Some(res);
    }
    warnings.push(format!(
        "人孔「{att_name}」标准记录缺失螺柱长与盘盖厚度参数，翻边加长螺栓长度待溯源"
    ));
    None
}

/// 按公称螺纹规格与螺柱实算长度计算单套（1 螺柱 + 2 只 GB/T 6170 六角螺母）质量（kg）
pub(super) fn fastener_unit_assembly_weight_kg(
    bolt_spec: &str,
    stud_length_mm: f64,
) -> Option<f64> {
    if !stud_length_mm.is_finite() || stud_length_mm <= 0.0 {
        return None;
    }
    let dia = parse_metric_bolt_dia_mm(bolt_spec)?;
    let nut = find_hex_nut_washer(dia)?;
    let d_m = f64::from(dia) / 1000.0;
    let stud_kg = std::f64::consts::PI
        * (d_m * 0.5).powi(2)
        * (stud_length_mm / 1000.0)
        * CARBON_STEEL_DENSITY_KG_M3;
    let total = stud_kg + 2.0 * nut.nut_weight_kg;
    (total.is_finite() && total > 0.0).then_some((total * 1000.0).round() / 1000.0)
}

/// 管口配对紧固件（螺柱+双螺母）BOM 行构造输入
pub(super) struct NozzleFastenerRowInput<'a> {
    pub node_id: NodeId,
    pub att_name: &'a str,
    pub dn_mm: f64,
    pub p_disp: &'a str,
    pub nb: u32,
    pub is_class_series: bool,
    pub frec: Option<&'a UnifiedFlangeRecord>,
    pub facing: &'a str,
    pub ext_len: Option<f64>,
    pub preset_bolt_material: &'a str,
    pub nozzle_group: Option<String>,
}

/// 推入管口配对紧固件（螺柱/双螺母）BOM 明细行（实算单重消费 GB/T 6170 双螺母重与实算螺柱长）
pub(super) fn push_nozzle_fastener_bom_item(
    items: &mut Vec<BomItem>,
    inp: NozzleFastenerRowInput<'_>,
) {
    let stud_mat = if inp.preset_bolt_material.trim().is_empty() {
        "35CrMoA".to_string()
    } else {
        inp.preset_bolt_material.trim().to_string()
    };
    let (spec, cutting_size, stud_unit_wt, stud_wt_src, std_code) = build_nozzle_fastener_fields(
        inp.dn_mm,
        inp.p_disp,
        inp.nb,
        inp.is_class_series,
        inp.frec,
        inp.facing,
        inp.ext_len,
    );
    items.push(BomItem {
        node_id: inp.node_id,
        name: format!("{} 螺柱/螺母", inp.att_name),
        category: BomCategory::StandardFlange,
        material: stud_mat,
        material_group: MaterialGroup::CarbonSteel,
        spec,
        cutting_size,
        quantity: inp.nb,
        pipe_section_mm: None,
        net_length_mm: None,
        spare_quantity: 0,
        unit_weight_kg: stud_unit_wt,
        total_weight_kg: stud_unit_wt * f64::from(inp.nb),
        weight_source: stud_wt_src,
        outer_area_m2: 0.0,
        inner_area_m2: 0.0,
        internal_volume_m3: 0.0,
        process_route: "外购入库→复验".to_string(),
        nozzle_group: inp.nozzle_group,
        is_standard_purchased: true,
        bolt_count: None,
        extended_bolt_length_mm: inp.ext_len,
        remarks: String::new(),
        standard_status: StandardConformance::StandardExact {
            standard: std_code.to_string(),
        },
    });
}

/// 组装管口配对紧固件（螺柱+双螺母）的规格、下料描述、单重、重量来源与执行标准代号
fn build_nozzle_fastener_fields(
    dn_mm: f64,
    p_disp: &str,
    nb: u32,
    is_class_series: bool,
    frec: Option<&UnifiedFlangeRecord>,
    facing: &str,
    ext_len: Option<f64>,
) -> (String, String, f64, WeightSource, &'static str) {
    let fastener_std_code = if is_class_series {
        "HG/T 20634-2009"
    } else {
        "HG/T 20613-2009"
    };
    let fastener_std_str = if is_class_series {
        "HG/T 20634-2009 《钢制管法兰用紧固件》"
    } else {
        "HG/T 20613-2009 《钢制管法兰用紧固件(PN系列)》"
    };
    let bolt_spec = frec.map(|r| r.bolt_spec.trim()).unwrap_or("");
    let eff_len = ext_len.or_else(|| frec.and_then(|r| r.stud_length_for_facing(facing)));
    let spec = if !bolt_spec.is_empty() {
        if let Some(len) = eff_len {
            format!("DN{dn_mm:.0} {p_disp} {bolt_spec}×{len:.0} 全螺纹螺柱配双螺母 ×{nb}")
        } else {
            format!("DN{dn_mm:.0} {p_disp} {bolt_spec} 全螺纹螺柱配双螺母 ×{nb}")
        }
    } else {
        format!("DN{dn_mm:.0} {p_disp} 全螺纹螺柱配双螺母 ×{nb}")
    };
    let cutting_size = match (ext_len, bolt_spec.is_empty()) {
        (Some(l), false) => format!("内衬加长 {bolt_spec}×{l:.0}mm ×{nb}"),
        (Some(l), true) => format!("内衬加长 L={l:.0}mm ×{nb}"),
        (None, false) => format!("{fastener_std_code} {bolt_spec} 成套紧固件 ×{nb}"),
        (None, true) => format!("{fastener_std_code} 成套紧固件 ×{nb}"),
    };
    if let Some(len) = eff_len
        && let Some(wt) = fastener_unit_assembly_weight_kg(bolt_spec, len)
    {
        return (
            spec,
            cutting_size,
            wt,
            WeightSource::Estimated {
                basis: format!(
                    "{fastener_std_str}（螺柱 {bolt_spec}×{len:.0} 几何体积 + GB/T 6170 双螺母实算单重）"
                ),
            },
            fastener_std_code,
        );
    }
    let fallback_wt = ((dn_mm / 150.0) * 0.45).clamp(0.15, 3.2);
    (
        spec,
        cutting_size,
        fallback_wt,
        WeightSource::Estimated {
            basis: format!("{fastener_std_str}（成套标准，未给单重，按 DN 经验公式估算）"),
        },
        fastener_std_code,
    )
}

/// 换热器管板内衬/覆层净面积（m²）：直调 `pv-calc::lining_tubesheet` 唯一口径
///
/// 按外径保守扣两侧 8mm 垫片占位宽、单面覆层（管程侧），扣除穿管孔（孔径 +0.5mm 裕量），
/// 与 `pv_calc::evaluate_document_lining_area_with_mode` 100% 同源。
pub(super) fn tubesheet_lining_net_area_m2(kind: &MainComponentKind) -> Option<f64> {
    let MainComponentKind::Tubesheet {
        outer_diameter_mm,
        tube_od_mm,
        hole_count,
        ..
    } = kind
    else {
        return None;
    };
    Some(pv_calc::compute_tubesheet_lining_area_m2(
        &pv_calc::TubesheetLiningAreaInput {
            effective_diameter_mm: pv_calc::tubesheet_effective_diameter_mm(
                *outer_diameter_mm,
                8.0,
            ),
            lining_sides: 1,
            tube_od_mm: *tube_od_mm,
            tube_pitch_mm: 0.0,
            hole_count: *hole_count,
        },
    ))
}

/// 生成管板内衬备注（非复合钢板且设备启用防腐内衬时，输出净面积与单面衬层理论重量）
pub(super) fn tubesheet_lining_remark(
    doc: &pv_model::PvDocument,
    ts_net_area: Option<f64>,
) -> String {
    if doc.lining.kind == pv_model::LiningKind::None || doc.lining.thickness_mm <= 0.0 {
        return String::new();
    }
    let Some(area) = ts_net_area.filter(|a| *a > 0.0) else {
        return String::new();
    };
    let sys = pv_calc::lining_spec_to_system_with_mode(
        &doc.lining,
        Some(pv_calc::infer_document_ptfe_mode(doc)),
    );
    let wt = area * (doc.lining.thickness_mm / 1000.0) * sys.density_kg_m3();
    format!("管板内衬净面积 {area:.3} m²，衬层重 {wt:.2} kg（扣垫片占位与穿管孔）")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_standards::StandardsCatalog;

    fn blank_record(bolt_spec: &str) -> UnifiedFlangeRecord {
        UnifiedFlangeRecord {
            standard: pv_standards::FlangeStandard::Hgt20592_2009,
            flange_type: pv_standards::FlangeType::WeldNeck,
            pressure_str: "PN16".to_string(),
            pressure_value: 16.0,
            dn_mm: 100.0,
            nps_inch: None,
            pipe_od: None,
            pipe_od_b: None,
            flange_od: 220.0,
            bolt_circle: 170.0,
            bolt_count: 8,
            bolt_hole_dia: 18.0,
            bolt_spec: bolt_spec.to_string(),
            flange_thickness: 22.0,
            total_height: Some(52.0),
            neck_diameter: None,
            rf_diameter: Some(158.0),
            rf_height: Some(2.0),
            mass_kg: Some(5.8),
            bore_a: None,
            bore_b: None,
            neck_wall_s: None,
            bevel_b: None,
            neck_radius_r: None,
            spiral_d2: None,
            spiral_d3: None,
            facing_dims: pv_standards::FlangeFacingDims::default(),
            stud_lengths: pv_standards::FlangeStudLengths::default(),
        }
    }

    #[test]
    fn parse_metric_bolt_dia_accepts_coarse_and_fine_threads() {
        assert_eq!(parse_metric_bolt_dia_mm("M24"), Some(24));
        assert_eq!(parse_metric_bolt_dia_mm("M24x2"), Some(24));
        assert_eq!(parse_metric_bolt_dia_mm(" m16 "), Some(16));
        assert_eq!(parse_metric_bolt_dia_mm("24"), None);
        assert_eq!(parse_metric_bolt_dia_mm(""), None);
        assert_eq!(parse_metric_bolt_dia_mm("M4"), None);
        assert_eq!(parse_metric_bolt_dia_mm("M"), None);
    }

    #[test]
    fn pipe_flange_prefers_standard_table_then_pv_lining_geometry() {
        let frec = StandardsCatalog::find_flange(
            pv_standards::FlangeStandard::Hgt20592_2009,
            pv_standards::FlangeType::WeldNeck,
            16.0,
            100.0,
        );
        assert!(frec.is_some());
        if let Some(frec) = frec
            && let Some(rec) = frec.stud_length_for_facing("RF")
        {
            let mut warns = Vec::new();
            let out = pipe_flange_lining_bolt(frec, "RF", 4.0, "N1", &mut warns);
            let expected = compute_extended_bolt_length(rec, 4.0, FLANGED_SIDES);
            assert_eq!(out, Some(expected));
            assert!(warns.is_empty());
            assert_ne!(
                out.map(|r| r.recommended_bolt_length_mm),
                Some(frec.flange_thickness * 2.8)
            );
        }

        // 原表缺失时必须走 pv_lining::compute_lining_bolt_length_from_geometry
        let blank = blank_record("M16");
        let mut warns = Vec::new();
        let out = pipe_flange_lining_bolt(&blank, "RF", 4.0, "N1", &mut warns);
        let expected = compute_lining_bolt_length_from_geometry(&FlangeBoltLengthInput {
            c1_mm: 22.0,
            c2_mm: 22.0,
            gasket_thickness_mm: 3.0,
            flanged_sides: 2,
            lining_thickness_mm: 4.0,
            thread_dia_mm: 16,
            thread_pitch_mm: 2.0,
            nut_thickness_mm: None,
            thread_allowance_mm: None,
        });
        assert_eq!(out, Some(expected));
        assert!(warns.is_empty());
        assert_ne!(out.map(|r| r.recommended_bolt_length_mm), Some(22.0 * 2.8));
    }

    #[test]
    fn unsourceable_pipe_and_vessel_flange_emit_diagnosis() {
        let blank = blank_record("");
        let mut warns = Vec::new();
        assert!(pipe_flange_lining_bolt(&blank, "RF", 4.0, "N2", &mut warns).is_none());
        assert!(warns.len() == 1 && warns[0].contains("待溯源") && warns[0].contains("N2"));

        let meta = MainPartExtraMeta::default();
        let mut vwarns = Vec::new();
        assert!(vessel_flange_lining_bolt(&meta, None, false, 4.0, "法兰A", &mut vwarns).is_none());
        assert!(vwarns.len() == 1 && vwarns[0].contains("待溯源") && vwarns[0].contains("法兰A"));
    }

    #[test]
    fn vessel_flange_geometry_consumes_pv_lining_engine() {
        let meta = MainPartExtraMeta {
            flange_bolt_spec: "M24".to_string(),
            flange_ring_thickness_mm: Some(28.0),
            ..MainPartExtraMeta::default()
        };
        let mut warns = Vec::new();
        let out = vessel_flange_lining_bolt(&meta, None, false, 4.0, "设备法兰1", &mut warns);
        let expected = compute_lining_bolt_length_from_geometry(&FlangeBoltLengthInput {
            c1_mm: 28.0,
            c2_mm: 28.0,
            gasket_thickness_mm: 4.5,
            flanged_sides: 2,
            lining_thickness_mm: 4.0,
            thread_dia_mm: 24,
            thread_pitch_mm: 3.0,
            nut_thickness_mm: None,
            thread_allowance_mm: None,
        });
        assert_eq!(out, Some(expected));
        assert!(warns.is_empty());
    }
}
