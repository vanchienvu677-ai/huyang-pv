//! 压力容器与特种防腐内衬工程门禁自检引擎（适配 `PvDocument`）
//!
//! 覆盖：
//! - GB/T 150 筒节最小板宽、管口开孔削弱率与环焊缝 50mm 避让
//! - 湖阳 8 大特种内衬耐温红线、玻璃鳞片禁开通气孔红线
//! - GB/T 150.3 锥壳半顶角门禁（>30° / >45° / >60°）与平盖最小厚度初核
//! - NB/T 47023-2012 第 1 号勘误表 TG 榫槽面槽深 a1 核对提醒
//! - 附塔/高温耳座长圆孔防热膨胀卡死提醒

use crate::lining_spec_to_system;
use pv_lining::LiningSystem;
use pv_model::{AttachmentKind, LiningKind, MainComponentKind, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 门禁告警级别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum IssueSeverity {
    Info,
    Warning,
    Error,
}

/// 单条工程门禁校验问题
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ValidationIssue {
    pub severity: IssueSeverity,
    pub component_tag: String,
    pub title: String,
    pub message: String,
}

/// `PvDocument` 工程与制造门禁校验器
pub struct DocumentValidator;

impl DocumentValidator {
    /// 对整台设备文档执行全部工程门禁校验
    #[must_use]
    pub fn validate(doc: &PvDocument) -> Vec<ValidationIssue> {
        let mut issues = Vec::new();
        let lining_sys = lining_spec_to_system(&doc.lining);

        // 1. 湖阳特种内衬全局红线校验
        if !matches!(lining_sys, LiningSystem::None) {
            let max_temp = lining_sys.max_temperature_c();
            if doc.meta.design_temp_a_c > max_temp {
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Error,
                    component_tag: doc.meta.equipment_tag.clone(),
                    title: "设计温度超出内衬耐温上限".to_string(),
                    message: format!(
                        "壳程设计温度 {:.1}℃ 超出 {} 最高长期耐温 {:.1}℃，存在衬层热分解老化失效风险",
                        doc.meta.design_temp_a_c,
                        lining_sys.name(),
                        max_temp
                    ),
                });
            }

            if doc.lining.kind == LiningKind::GlassFlake && doc.lining.vent_hole {
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Error,
                    component_tag: doc.meta.equipment_tag.clone(),
                    title: "玻璃鳞片胶泥严禁开设通气孔".to_string(),
                    message: "玻璃鳞片胶泥为原位整体抹涂体系，严禁在承压壳体开设通气排气孔 (Vent Hole)"
                        .to_string(),
                });
            } else if lining_sys.requires_vent_holes() && !doc.lining.vent_hole {
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Warning,
                    component_tag: doc.meta.equipment_tag.clone(),
                    title: "未启用防腐通气孔 (Vent Hole)".to_string(),
                    message: format!(
                        "{} 承压壳体建议开设 Φ3~Φ6mm 通气小孔，用于贴衬施工排气及运行期渗漏探测",
                        lining_sys.name()
                    ),
                });
            }
        }

        // 2. 逐装配点、主构件与附属件校验
        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                match &mc.kind {
                    MainComponentKind::Cylinder {
                        inner_diameter_mm,
                        length_mm,
                        ..
                    } => {
                        if *length_mm < 300.0 {
                            issues.push(ValidationIssue {
                                severity: IssueSeverity::Warning,
                                component_tag: mc.name.clone(),
                                title: "筒节切线长偏小".to_string(),
                                message: format!(
                                    "筒节长度为 {length_mm:.1}mm，GB/T 150 制造通常要求单节筒节板宽不小于 300mm"
                                ),
                            });
                        }

                        // 校验寄生在该筒节上的管口开孔削弱与环焊缝避让
                        for att in &mc.attachments {
                            if let AttachmentKind::Nozzle {
                                dn_mm,
                                wall_thickness_mm,
                                axial_offset_mm,
                                ..
                            } = att.kind
                            {
                                let hole_dia = dn_mm + 2.0 * wall_thickness_mm + 2.0;
                                if *inner_diameter_mm > 0.0 {
                                    let ratio = hole_dia / inner_diameter_mm;
                                    if ratio > 0.5 {
                                        issues.push(ValidationIssue {
                                            severity: IssueSeverity::Warning,
                                            component_tag: format!("管口 {}", att.name),
                                            title: "开孔削弱率过大 (d/Di > 0.5)".to_string(),
                                            message: format!(
                                                "开孔直径 {hole_dia:.1}mm / 筒体内径 {inner_diameter_mm:.1}mm = {ratio:.3}，超过 0.5 需做应力分析或特殊补强"
                                            ),
                                        });
                                    }
                                }

                                let hole_r = hole_dia * 0.5;
                                let edge_to_start = axial_offset_mm - hole_r;
                                let edge_to_end = (length_mm - axial_offset_mm) - hole_r;
                                let min_edge = edge_to_start.min(edge_to_end);
                                if min_edge < 50.0 {
                                    issues.push(ValidationIssue {
                                        severity: IssueSeverity::Warning,
                                        component_tag: format!("管口 {}", att.name),
                                        title: "开孔边缘距环焊缝净距偏小".to_string(),
                                        message: format!(
                                            "开孔边缘距相邻环焊缝净距为 {min_edge:.1}mm，建议避让至少 50mm"
                                        ),
                                    });
                                }
                            }
                        }
                    }
                    MainComponentKind::Cone {
                        d1_mm,
                        d2_mm,
                        length_mm,
                        ..
                    } => {
                        if *length_mm <= 0.0 {
                            issues.push(ValidationIssue {
                                severity: IssueSeverity::Error,
                                component_tag: mc.name.clone(),
                                title: "变径锥壳轴向长度无效".to_string(),
                                message: format!("锥壳轴向净长度 {length_mm:.1}mm 必须大于 0"),
                            });
                        } else {
                            let alpha_deg =
                                (((d1_mm - d2_mm).abs() * 0.5) / length_mm).atan().to_degrees();
                            if alpha_deg > 60.0 {
                                issues.push(ValidationIssue {
                                    severity: IssueSeverity::Error,
                                    component_tag: mc.name.clone(),
                                    title: "锥壳半顶角严重超标 (alpha > 60°)".to_string(),
                                    message: format!(
                                        "半顶角为 {alpha_deg:.1}°，超出 GB/T 150.3 规范设计极限，应改为平板或法兰变径连接"
                                    ),
                                });
                            } else if alpha_deg > 45.0 {
                                issues.push(ValidationIssue {
                                    severity: IssueSeverity::Error,
                                    component_tag: mc.name.clone(),
                                    title: "大角度锥壳需折边过渡 (alpha > 45°)".to_string(),
                                    message: format!(
                                        "半顶角为 {alpha_deg:.1}°，GB/T 150.3 强制要求设置大端及小端折边过渡圆角"
                                    ),
                                });
                            } else if alpha_deg > 30.0 {
                                issues.push(ValidationIssue {
                                    severity: IssueSeverity::Warning,
                                    component_tag: mc.name.clone(),
                                    title: "半顶角在 30°~45° 间建议采用折边过渡".to_string(),
                                    message: format!(
                                        "半顶角为 {alpha_deg:.1}°，边缘局部弯曲应力较大，建议设置过渡折边或增厚校核"
                                    ),
                                });
                            }
                        }
                    }
                    MainComponentKind::EquipmentFlange {
                        facing,
                        inner_diameter_mm,
                        pn_mpa,
                        ..
                    } => {
                        if facing.to_uppercase().contains("TG") {
                            issues.push(ValidationIssue {
                                severity: IssueSeverity::Warning,
                                component_tag: mc.name.clone(),
                                title: "TG 榫槽面需核对官方勘误表".to_string(),
                                message: format!(
                                    "{} (DN{inner_diameter_mm:.0} PN{pn_mpa:.1}) 声明 TG 密封面。NB/T 47023-2012 第 1 号勘误表修正过 TG 槽深 a1 取值（如 PN1.0 DN1000 由 16 改 14），出图前须以勘误后表值复核",
                                    mc.name
                                ),
                            });
                        }
                    }
                    MainComponentKind::FlatCover {
                        outer_diameter_mm,
                        thickness_mm,
                    } => {
                        if doc.meta.design_pressure_a_mpa > 0.0 {
                            // GB/T 150.3 第 7 章保守估算（按螺栓盲板 K=0.30，默认许用应力 150 MPa 提示）
                            let est_min = outer_diameter_mm
                                * ((0.30 * doc.meta.design_pressure_a_mpa) / 150.0).sqrt()
                                + doc.meta.corr_allow_a_mm;
                            if *thickness_mm < est_min {
                                issues.push(ValidationIssue {
                                    severity: IssueSeverity::Warning,
                                    component_tag: mc.name.clone(),
                                    title: "平盖名义壁厚可能偏薄".to_string(),
                                    message: format!(
                                        "平盖名义厚度 {thickness_mm:.1}mm 小于按 GB/T 150.3 初步估算值 {est_min:.1}mm，请结合实际材料许用应力复核"
                                    ),
                                });
                            }
                        }
                    }
                    _ => {}
                }

                // 附属件专项门禁：高温/换热器耳座防热膨胀长圆孔提醒
                for att in &mc.attachments {
                    if let AttachmentKind::SupportLug {
                        slotted_hole: false,
                        ..
                    } = att.kind
                        && doc.meta.design_temp_a_c >= 120.0
                    {
                        issues.push(ValidationIssue {
                            severity: IssueSeverity::Warning,
                            component_tag: att.name.clone(),
                            title: "高温设备耳座建议开设长圆孔防热膨胀".to_string(),
                            message: format!(
                                "设备设计温度 {:.1}℃ ≥ 120℃，耳座底板未启用长圆孔，存在径向热膨胀卡死风险",
                                doc.meta.design_temp_a_c
                            ),
                        });
                    }
                }
            }
        }

        issues
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::{LiningSpec, presets};

    #[test]
    fn glass_flake_vent_hole_and_overheat_are_blocked() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        doc.lining = LiningSpec {
            kind: LiningKind::GlassFlake,
            thickness_mm: 2.5,
            spark_test_kv: 10.0,
            vent_hole: true,
            extend_bolts: false,
        };
        doc.meta.design_temp_a_c = 150.0; // 超出玻璃鳞片 120℃ 耐温上限

        let issues = DocumentValidator::validate(&doc);
        assert!(issues
            .iter()
            .any(|i| i.severity == IssueSeverity::Error && i.title.contains("通气孔")));
        assert!(issues
            .iter()
            .any(|i| i.severity == IssueSeverity::Error && i.title.contains("温度")));
    }

    #[test]
    fn tg_flange_triggers_errata_warning() {
        let mut doc = presets::preset_3e_128_kettle_exchanger();
        if let Some(ap) = doc.assemblies.first_mut() {
            for mc in &mut ap.main_chain {
                if let MainComponentKind::EquipmentFlange { facing, .. } = &mut mc.kind {
                    *facing = "TG".to_string();
                }
            }
        }
        let issues = DocumentValidator::validate(&doc);
        assert!(issues.iter().any(|i| i.title.contains("勘误")));
    }
}
