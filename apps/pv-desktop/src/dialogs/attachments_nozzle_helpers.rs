use super::*;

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

/// 将顶栏「执行标准」选择器选中的管法兰标准同步回管口状态字段（含大口径 HG/T 20623 前缀适配）
pub(super) fn sync_pipe_flange_standard_from_code(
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
