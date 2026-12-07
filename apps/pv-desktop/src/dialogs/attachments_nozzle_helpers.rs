use super::*;
use crate::dialog_helpers::{PipeFlangeStdResolution, resolve_pipe_flange_standard_strict};

/// VCAD 管口 5 类内附件选项映射（名称 ↔ 内核防冲/破涡/导流/缓冲结构体映射）
pub(super) const VCAD_NOZZLE_INTERNALS: [(&str, InternalBaffleKind); 5] = [
    ("防涡流板", InternalBaffleKind::VortexBreaker),
    ("防冲挡板", InternalBaffleKind::ImpingementPlate),
    ("支撑筋板", InternalBaffleKind::ShellOverflowBaffle),
    ("气体出口挡板", InternalBaffleKind::HelicalGuideVane),
    ("缓冲板", InternalBaffleKind::DistributorPipe),
];

pub(super) const ELBOW_STANDARD_OPTIONS: [&str; 4] = [
    "GB/T 12459-2017",
    "HG/T 20592-2009",
    "SH/T 3408-2022",
    "企标衬氟/PO弯头",
];

/// 将顶栏「执行标准」选择器选中的管法兰标准同步回管口状态字段。
///
/// 精确区分 HG/T 20623A 与 20623B；模糊 `20623` 保留原值不静默归 A。
pub(super) fn sync_pipe_flange_standard_from_code(
    selected_code: &str,
    flange_standard_code: &mut String,
    flange_standard: &mut FlangeStandard,
    flange_type: &mut FlangeType,
    flange_type_raw: &mut String,
    pn_mpa: &mut f64,
    class_rating: u32,
) {
    match resolve_pipe_flange_standard_strict(selected_code) {
        PipeFlangeStdResolution::Matched {
            canonical_code,
            standard,
            is_class,
        } => {
            *flange_standard_code = canonical_code.to_string();
            *flange_standard = standard;
            let allowed = flange_types_for_standard(standard);
            if !allowed.contains(flange_type) || FlangeType::from_code(flange_type_raw).is_none() {
                *flange_type = FlangeType::WeldNeck;
                *flange_type_raw = "WN".to_string();
            }
            if is_class {
                *pn_mpa = class_to_pn_mpa(class_rating);
            } else if *pn_mpa <= 0.0 {
                *pn_mpa = 1.6;
            }
        }
        PipeFlangeStdResolution::AmbiguousHgt20623 { raw }
        | PipeFlangeStdResolution::Unknown { raw } => {
            if !raw.is_empty() {
                *flange_standard_code = raw;
            }
            if *pn_mpa <= 0.0 {
                *pn_mpa = 1.6;
            }
        }
    }
}

/// 综合几何查表与执行标准下拉生成弯头标准符合性状态（选非 GB/T 12459 时显式标非标）
pub(super) fn effective_elbow_conformance(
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

/// 计算满足 HG/T 20583 与动态螺柱/扳手装配包络的推荐中心轴外伸高度（mm）
pub(super) fn recommended_center_projection_with_drc(
    dn_mm: f64,
    pn_mpa: f64,
    shell_r_out: f64,
) -> f64 {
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
    let insertion = stud.estimated_length_mm + 30.0;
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

/// GB/T 150.3 实时开孔等面积补强估算输入
pub(super) struct RepadAreaCheckInput<'a> {
    pub shell_mat: &'a str,
    pub nozzle_mat: &'a str,
    pub parent_di_mm: f64,
    pub parent_r_out_mm: f64,
    pub dn_mm: f64,
    pub wall_thickness_mm: f64,
    pub has_repad: bool,
    pub design_p: f64,
    pub design_t: f64,
    pub corr_a: f64,
    pub weld_phi: f64,
}

/// 计算并返回 GB/T 150.3 等面积法开孔补强实时反馈 `(文案, 颜色)`
pub(super) fn evaluate_repad_area_feedback(inp: &RepadAreaCheckInput<'_>) -> (String, Color32) {
    let parent_thk_raw = inp.parent_r_out_mm - inp.parent_di_mm * 0.5;
    let parent_thk_calc = if parent_thk_raw > 0.5 {
        parent_thk_raw
    } else {
        12.0
    };
    let mat_q_s = exact_gb150_material(inp.shell_mat, parent_thk_calc, inp.design_t);
    let noz_q_s = exact_gb150_material(inp.nozzle_mat, inp.wall_thickness_mm, inp.design_t);
    let st_s = mat_q_s.sigma_t_mpa.max(50.0);
    let st_n = noz_q_s.sigma_t_mpa.max(50.0);
    let fr_s = (st_n / st_s).min(1.0);
    let shell_calc_t = (inp.design_p.max(0.0) * inp.parent_di_mm)
        / (2.0 * st_s * inp.weld_phi.clamp(0.6, 1.0) - inp.design_p.max(0.0)).max(10.0);
    let shell_eff_t = (parent_thk_calc - inp.corr_a).max(0.0);
    let noz_eff_t = (inp.wall_thickness_mm - inp.corr_a).max(0.0);
    let d_op = (inp.dn_mm + 2.0 * inp.corr_a).max(10.0);
    let req_a = d_op * shell_calc_t + 2.0 * noz_eff_t * shell_calc_t * (1.0 - fr_s);
    let b_w = (2.0 * d_op).max(d_op + 2.0 * parent_thk_calc + 2.0 * inp.wall_thickness_mm);
    let avail_a1 = ((b_w - d_op) * (shell_eff_t - shell_calc_t)).max(0.0);
    let h1 = (d_op * noz_eff_t)
        .sqrt()
        .min(2.5 * shell_eff_t)
        .min(2.5 * noz_eff_t);
    let noz_calc_t =
        (inp.design_p.max(0.0) * d_op) / (2.0 * st_n - inp.design_p.max(0.0)).max(10.0);
    let avail_a2 = (2.0 * h1 * (noz_eff_t - noz_calc_t) * fr_s).max(0.0);
    let rp_add = if inp.has_repad {
        find_reinforcing_pad(inp.dn_mm.round() as u32)
            .map(|r| (r.pad_od_mm - inp.dn_mm).max(0.0) * parent_thk_calc.clamp(8.0, 20.0))
            .unwrap_or((inp.dn_mm * 0.45) * parent_thk_calc.min(14.0))
    } else {
        0.0
    };
    let total_avail_a = avail_a1 + avail_a2 + rp_add;
    if inp.design_p <= 0.0 {
        (
            "常压开孔，免 GB/T 150.3 内压等面积补强计算".to_string(),
            theme::TEXT_SECONDARY,
        )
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
    }
}
