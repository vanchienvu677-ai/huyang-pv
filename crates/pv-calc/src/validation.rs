//! 压力容器与特种防腐内衬工程门禁自检引擎（适配 `PvDocument`）
//!
//! 覆盖：
//! - GB/T 150 筒节最小板宽、管口开孔削弱率与环焊缝 50mm 避让
//! - 湖阳 8 大特种内衬耐温红线、玻璃鳞片禁开通气孔红线
//! - GB/T 150.3 锥壳半顶角门禁（>30° / >45° / >60°）与平盖最小厚度初核
//! - NB/T 47023-2012 第 1 号勘误表 TG 榫槽面槽深 a1 核对提醒
//! - 附塔/高温耳座长圆孔防热膨胀卡死提醒

use crate::handbook::lookup_gb150_material;
use crate::lining_spec_to_system;
use pv_lining::LiningSystem;
use pv_model::{AttachmentKind, LiningKind, MainComponentKind, Orientation, PvDocument};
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
            // 统计卧式设备筒体总长与双鞍座全局位置，供 DRC-4 (A <= 0.2L) 校核
            let mut total_cyl_len_mm = 0.0_f64;
            let mut running_z_mm = 0.0_f64;
            let mut saddle_positions_mm: Vec<(String, f64)> = Vec::new();
            for mc in &ap.main_chain {
                if let MainComponentKind::Cylinder { length_mm, .. } = mc.kind {
                    total_cyl_len_mm += length_mm.max(0.0);
                    for att in &mc.attachments {
                        if let AttachmentKind::Saddle { axial_offset_mm, .. } = att.kind {
                            saddle_positions_mm.push((att.name.clone(), running_z_mm + axial_offset_mm));
                        }
                    }
                }
                running_z_mm += mc.kind.axial_advance_mm().max(0.0);
            }
            if ap.orientation == Orientation::Horizontal
                && saddle_positions_mm.len() == 2
                && total_cyl_len_mm > 500.0
            {
                let max_a = total_cyl_len_mm * 0.25;
                let (n1, z1) = &saddle_positions_mm[0];
                let (n2, z2) = &saddle_positions_mm[1];
                let span = (z2 - z1).abs();
                let overhang = ((total_cyl_len_mm - span) * 0.5).max(0.0);
                if overhang > max_a {
                    issues.push(ValidationIssue {
                        severity: IssueSeverity::Warning,
                        component_tag: format!("{n1}/{n2}"),
                        title: "[DRC-4] 卧式双鞍座外伸距离 A > 0.25L".to_string(),
                        message: format!(
                            "双鞍座平均外伸距 A≈{overhang:.0}mm 超出建议范围 0.2L~0.25L（上限 {max_a:.0}mm），跨中弯矩偏大，建议将鞍座向封头切线方向外移"
                        ),
                    });
                }
            }

            for mc in &ap.main_chain {
                match &mc.kind {
                    MainComponentKind::Cylinder {
                        inner_diameter_mm,
                        thickness_mm,
                        length_mm,
                    } => {
                        // SEC-25: 极值与非法几何输入前置拦截
                        if *inner_diameter_mm <= 0.0 || *thickness_mm <= 0.0 || *length_mm <= 0.0 {
                            issues.push(ValidationIssue {
                                severity: IssueSeverity::Error,
                                component_tag: mc.name.clone(),
                                title: "[SEC-25] 筒体基础几何参数非法 (≤0)".to_string(),
                                message: format!(
                                    "筒体内径 {inner_diameter_mm:.1}mm、壁厚 {thickness_mm:.1}mm 与长度 {length_mm:.1}mm 必须全部大于 0"
                                ),
                            });
                        }
                        let is_ss = mc.material.contains("304") || mc.material.contains("316") || mc.material.contains("321");
                        let c2 = if is_ss { 0.0 } else { 2.0 };
                        if *thickness_mm > 0.0 && c2 >= *thickness_mm {
                            issues.push(ValidationIssue {
                                severity: IssueSeverity::Error,
                                component_tag: mc.name.clone(),
                                title: "[SEC-25] 腐蚀裕量大于或等于名义壁厚".to_string(),
                                message: format!(
                                    "筒体名义壁厚 {thickness_mm:.1}mm ≤ 腐蚀裕量 {c2:.1}mm，有效承压厚度不足"
                                ),
                            });
                        }
                        if *length_mm > 0.0 && *length_mm < 300.0 {
                            issues.push(ValidationIssue {
                                severity: IssueSeverity::Warning,
                                component_tag: mc.name.clone(),
                                title: "筒节切线长偏小".to_string(),
                                message: format!(
                                    "筒节长度为 {length_mm:.1}mm，GB/T 150 制造通常要求单节筒节板宽不小于 300mm"
                                ),
                            });
                        }

                        // 收集同筒节接管与鞍座用于 DRC-1/2/3/4 空间求解
                        let mut cyl_nozzles: Vec<(String, f64, f64, f64, f64, bool)> = Vec::new();
                        let mut cyl_saddles: Vec<(String, f64, f64)> = Vec::new();
                        for att in &mc.attachments {
                            if let AttachmentKind::Saddle {
                                axial_offset_mm,
                                width_mm,
                                ..
                            } = att.kind
                            {
                                cyl_saddles.push((att.name.clone(), axial_offset_mm, width_mm));
                            }
                        }

                        let shell_r_out = inner_diameter_mm * 0.5 + thickness_mm;
                        let min_weld_clear = (2.0 * thickness_mm).max(40.0);

                        for att in &mc.attachments {
                            if let AttachmentKind::Nozzle {
                                dn_mm,
                                projection_mm,
                                wall_thickness_mm,
                                axial_offset_mm,
                                angle_deg,
                                has_repad,
                                pn_mpa,
                                ..
                            } = att.kind
                            {
                                // SEC-25: 接管极值非法输入拦截
                                if dn_mm <= 0.0 || (*inner_diameter_mm > 0.0 && dn_mm >= *inner_diameter_mm) {
                                    issues.push(ValidationIssue {
                                        severity: IssueSeverity::Error,
                                        component_tag: format!("管口 {}", att.name),
                                        title: "[SEC-25] 接管通径非法或大于等于筒体内径".to_string(),
                                        message: format!(
                                            "接管 DN{dn_mm:.0} 必须满足 0 < DN < 筒体内径 {inner_diameter_mm:.0}mm"
                                        ),
                                    });
                                }
                                if projection_mm < 0.0 {
                                    issues.push(ValidationIssue {
                                        severity: IssueSeverity::Error,
                                        component_tag: format!("管口 {}", att.name),
                                        title: "[SEC-25] 接管外伸长度为负".to_string(),
                                        message: format!("接管外伸高度 {projection_mm:.1}mm 不允许为负值"),
                                    });
                                }
                                if *length_mm > 0.0 && (axial_offset_mm < 0.0 || axial_offset_mm > *length_mm) {
                                    issues.push(ValidationIssue {
                                        severity: IssueSeverity::Error,
                                        component_tag: format!("管口 {}", att.name),
                                        title: "[SEC-25] 管口轴向位置超出所属筒节范围".to_string(),
                                        message: format!(
                                            "管口轴向距 {axial_offset_mm:.1}mm 超出筒节 [0, {length_mm:.1}]mm 包络"
                                        ),
                                    });
                                }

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

                                // SEC-13 (DRC-1): 焊缝与开孔/补强圈边缘最小安全净距 >= max(2δ, 40mm)
                                let r_out = dn_mm * 0.5 + wall_thickness_mm;
                                let repad_r = if has_repad {
                                    (r_out * 1.48).max(r_out + 45.0)
                                } else {
                                    hole_dia * 0.5
                                };
                                let edge_to_start = axial_offset_mm - repad_r;
                                let edge_to_end = (length_mm - axial_offset_mm) - repad_r;
                                let min_edge = edge_to_start.min(edge_to_end);
                                if min_edge < min_weld_clear {
                                    issues.push(ValidationIssue {
                                        severity: if min_edge < 0.0 { IssueSeverity::Error } else { IssueSeverity::Warning },
                                        component_tag: format!("管口 {}", att.name),
                                        title: "[DRC-1] 开孔/补强圈边缘距环焊缝不足 max(2δ,40mm)".to_string(),
                                        message: format!(
                                            "距相邻环焊缝净距 {min_edge:.1}mm < 安全门禁 {min_weld_clear:.0}mm（GB/T 150.3），请沿轴向避让或加严 100% RT/UT"
                                        ),
                                    });
                                }

                                // SEC-15 (DRC-3): 法兰背面扳手紧固操作净距 >= 120mm (DN>=300 为 180mm)
                                if pn_mpa > 0.0 && *inner_diameter_mm > 0.0 {
                                    let flg_thk = (r_out * 0.22).clamp(22.0, 46.0);
                                    let h_clear = projection_mm - shell_r_out - flg_thk;
                                    let req_clear = if dn_mm >= 300.0 { 180.0 } else { 120.0 };
                                    if h_clear < req_clear {
                                        let l_safe = (shell_r_out + flg_thk + req_clear).ceil();
                                        issues.push(ValidationIssue {
                                            severity: IssueSeverity::Warning,
                                            component_tag: format!("管口 {}", att.name),
                                            title: "[DRC-3] 法兰背面扳手操作空间不足".to_string(),
                                            message: format!(
                                                "法兰背距壳体外壁净距 {h_clear:.0}mm < 规范要求 {req_clear:.0}mm，螺栓穿入/扳手紧固困难，建议外伸增至 ≥{l_safe:.0}mm"
                                            ),
                                        });
                                    }
                                }

                                // DRC-4: 卧式底部接管与同筒节鞍座底板/腹板碰撞检测
                                let ang_norm = angle_deg.rem_euclid(360.0);
                                if ap.orientation == Orientation::Horizontal && (ang_norm - 180.0).abs() <= 25.0 {
                                    for (s_name, s_z, s_w) in &cyl_saddles {
                                        let z_gap = (axial_offset_mm - s_z).abs() - (s_w * 0.65 + repad_r);
                                        if z_gap < 30.0 {
                                            issues.push(ValidationIssue {
                                                severity: IssueSeverity::Error,
                                                component_tag: format!("{} / {}", att.name, s_name),
                                                title: "[DRC-4] 底部接管与鞍座发生空间干涉".to_string(),
                                                message: format!(
                                                    "底部管口 {} (方位{ang_norm:.0}°) 与鞍座 {} 轴向净距仅 {z_gap:.0}mm，请避让 ≥30mm",
                                                    att.name, s_name
                                                ),
                                            });
                                        }
                                    }
                                }

                                cyl_nozzles.push((att.name.clone(), axial_offset_mm, ang_norm, hole_dia, repad_r, has_repad));
                            }
                        }

                        // SEC-14 (DRC-2): 同筒节相邻开孔间距与补强圈重叠空间求解
                        let r_mid = (inner_diameter_mm + thickness_mm) * 0.5;
                        let min_repad_gap = (2.0 * thickness_mm).max(30.0);
                        for i in 0..cyl_nozzles.len() {
                            for j in (i + 1)..cyl_nozzles.len() {
                                let (n1, z1, a1, d1, pr1, rp1) = &cyl_nozzles[i];
                                let (n2, z2, a2, d2, pr2, rp2) = &cyl_nozzles[j];
                                let dz = z2 - z1;
                                let mut da = (a2 - a1).abs();
                                if da > 180.0 {
                                    da = 360.0 - da;
                                }
                                let ds = r_mid * da.to_radians();
                                let center_dist = dz.hypot(ds);
                                let edge_gap = center_dist - 0.5 * (d1 + d2);
                                if *rp1 && *rp2 && center_dist - (pr1 + pr2) < min_repad_gap {
                                    issues.push(ValidationIssue {
                                        severity: IssueSeverity::Error,
                                        component_tag: format!("{n1} / {n2}"),
                                        title: "[DRC-2] 相邻管口补强圈净距不足或重叠干涉".to_string(),
                                        message: format!(
                                            "管口 {n1} 与 {n2} 补强圈外缘净距 {:.1}mm < {min_repad_gap:.0}mm，请拉开间距或改用联合补强板",
                                            center_dist - (pr1 + pr2)
                                        ),
                                    });
                                } else if edge_gap < 0.33 * (d1 + d2) {
                                    issues.push(ValidationIssue {
                                        severity: IssueSeverity::Warning,
                                        component_tag: format!("{n1} / {n2}"),
                                        title: "[DRC-2] 相邻开孔边缘净距小于 0.33(d1+d2)".to_string(),
                                        message: format!(
                                            "管口 {n1} 与 {n2} 孔边净距 {edge_gap:.1}mm < 0.33×({d1:.0}+{d2:.0})，需按多孔联合补强核算"
                                        ),
                                    });
                                }
                            }
                        }
                    }
                    MainComponentKind::EllipticalHead {
                        inner_diameter_mm,
                        thickness_mm,
                        ..
                    }
                    | MainComponentKind::SphericalDishedHead {
                        inner_diameter_mm,
                        thickness_mm,
                        ..
                    } => {
                        // SEC-25 & SEC-08: 封头极值拦截 + GB/T 25198 冷冲压成型减薄量 C3 (12%) 强制有效厚度校核
                        if *inner_diameter_mm <= 0.0 || *thickness_mm <= 0.0 {
                            issues.push(ValidationIssue {
                                severity: IssueSeverity::Error,
                                component_tag: mc.name.clone(),
                                title: "[SEC-25] 封头内径或壁厚非法 (≤0)".to_string(),
                                message: format!("封头内径 {inner_diameter_mm:.1}mm 与名义壁厚 {thickness_mm:.1}mm 必须大于 0"),
                            });
                        } else if doc.meta.design_pressure_a_mpa > 0.0 {
                            let mat = lookup_gb150_material(&mc.material, *thickness_mm, doc.meta.design_temp_a_c);
                            let is_ss = mc.material.contains("304") || mc.material.contains("316") || mc.material.contains("321");
                            let c2 = if is_ss { 0.0 } else { 2.0 };
                            let c3 = thickness_mm * 0.12;
                            let delta_e = thickness_mm - mat.mill_tolerance_mm - c2 - c3;
                            let p = doc.meta.design_pressure_a_mpa;
                            let denom = (2.0 * mat.sigma_t_mpa * 0.85 - 0.5 * p).max(1.0);
                            let delta_d = (p * inner_diameter_mm) / denom;
                            if delta_e < delta_d {
                                issues.push(ValidationIssue {
                                    severity: IssueSeverity::Error,
                                    component_tag: mc.name.clone(),
                                    title: "[SEC-08] 封头计入冲压减薄量 C3 后有效厚度不足".to_string(),
                                    message: format!(
                                        "名义厚 {thickness_mm:.1}mm 扣除负偏差 C1={:.1}、腐蚀 C2={c2:.1}、冲压减薄 C3={c3:.1}mm 后有效厚 δe={delta_e:.2}mm < 计算厚 δd={delta_d:.2}mm（GB/T 25198）",
                                        mat.mill_tolerance_mm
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
                    }
                        if doc.meta.design_pressure_a_mpa > 0.0 => {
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

    #[test]
    fn sec08_sec25_and_drc_rules_trigger_properly() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.design_pressure_a_mpa = 2.5;
        if let Some(ap) = doc.assemblies.first_mut() {
            for mc in &mut ap.main_chain {
                if let MainComponentKind::EllipticalHead { thickness_mm, .. } = &mut mc.kind {
                    *thickness_mm = 4.0; // 计入 C3 冲压减薄后必然小于计算厚度
                }
                if let MainComponentKind::Cylinder { thickness_mm, .. } = &mut mc.kind {
                    *thickness_mm = 1.5; // 小于碳钢 C2=2.0mm
                }
            }
        }
        let issues = DocumentValidator::validate(&doc);
        assert!(issues.iter().any(|i| i.title.contains("[SEC-08]")));
        assert!(issues.iter().any(|i| i.title.contains("[SEC-25]")));
    }
}
