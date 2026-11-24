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
use crate::nozzle_drc;
use pv_lining::LiningSystem;
use pv_model::{
    AttachmentKind, LiningKind, MainComponentKind, Orientation, PvDocument, SphericalHeadKind,
};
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
            for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
                let prev = mc_idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
                let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev, mc);
                if let MainComponentKind::Cylinder { length_mm, .. } = mc.kind {
                    total_cyl_len_mm += length_mm.max(0.0);
                    for att in &mc.attachments {
                        if let AttachmentKind::Saddle { axial_offset_mm, .. } = att.kind {
                            saddle_positions_mm.push((att.name.clone(), running_z_mm + axial_offset_mm));
                        }
                    }
                }
                if !nested_in_skirt {
                    running_z_mm += mc.kind.axial_advance_mm().max(0.0);
                }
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
                        let c2 = if is_ss { 0.0 } else { doc.meta.corr_allow_a_mm.max(0.0) };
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
                        let mut cyl_saddles: Vec<(String, f64, f64, f64)> = Vec::new();
                        for att in &mc.attachments {
                            if let AttachmentKind::Saddle {
                                axial_offset_mm,
                                width_mm,
                                spec,
                                ..
                            } = &att.kind
                            {
                                cyl_saddles.push((
                                    att.name.clone(),
                                    *axial_offset_mm,
                                    *width_mm,
                                    spec.angle_deg.rem_euclid(360.0),
                                ));
                            }
                        }

                        let shell_r_out = inner_diameter_mm * 0.5 + thickness_mm;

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

                                // SEC-13 (DRC-1): 焊缝避让分层判定
                                //   A. 相贯切孔边缘 / 角焊缝焊脚边缘 —— 必须避开筒节对接环焊缝；
                                //   B. 补强圈外边缘 —— GB/T 150.3-2011 第 6.1.2 条与 GB/T 150.4 第 10 章
                                //      明确允许其跨越/覆盖对接焊缝（成熟合规结构），严禁作为绝对阻断，
                                //      改为自动注入三项强制性工艺与检验门禁。
                                let r_out = dn_mm * 0.5 + wall_thickness_mm;
                                let hole_edge_r = hole_dia * 0.5; // 相贯切孔边缘（含焊脚外伸）
                                let repad_r = if has_repad {
                                    (r_out * 1.48).max(r_out + 45.0)
                                } else {
                                    hole_edge_r
                                };
                                // 门禁 A：相贯孔边/焊脚边净距（引入 δ_nozzle 覆盖厚壁整锻接管 HAZ）
                                let hole_edge_clear = nozzle_drc::weld_avoidance_clearance_mm(
                                    *thickness_mm,
                                    wall_thickness_mm,
                                );
                                let edge_to_start = axial_offset_mm - hole_edge_r;
                                let edge_to_end = (length_mm - axial_offset_mm) - hole_edge_r;
                                let min_hole_edge = edge_to_start.min(edge_to_end);
                                if min_hole_edge < hole_edge_clear {
                                    issues.push(ValidationIssue {
                                        severity: if min_hole_edge < 0.0 { IssueSeverity::Error } else { IssueSeverity::Warning },
                                        component_tag: format!("管口 {}", att.name),
                                        title: "[DRC-1] 相贯开孔边缘距环焊缝不足 max(2δ_shell,2δ_nozzle,40mm)".to_string(),
                                        message: format!(
                                            "相贯切孔/角焊缝边缘距相邻环焊缝净距 {min_hole_edge:.1}mm < 安全门禁 {hole_edge_clear:.0}mm（GB/T 150.3）。请沿轴向避让；若确需穿越焊缝，开孔两侧各 100mm 范围须执行 100% RT/UT 并取得总师电子特批授权"
                                        ),
                                    });
                                }
                                // 门禁 B：补强圈外缘覆盖焊缝 —— 合规放行 + 三门禁注入
                                if has_repad {
                                    let pad_to_start = axial_offset_mm - repad_r;
                                    let pad_to_end = (length_mm - axial_offset_mm) - repad_r;
                                    let min_pad = pad_to_start.min(pad_to_end);
                                    if min_pad < hole_edge_clear {
                                        let gates = nozzle_drc::ReinforcementPadWeldCoverage::default();
                                        issues.push(ValidationIssue {
                                            severity: IssueSeverity::Warning,
                                            component_tag: format!("管口 {}", att.name),
                                            title: "[SEC-13] 补强圈覆盖环焊缝——须执行三项工艺门禁".to_string(),
                                            message: format!(
                                                "补强圈外缘距相邻环焊缝净距 {min_pad:.1}mm。GB/T 150.3-2011 第 6.1.2 条与 GB/T 150.4 第 10 章允许补强圈跨越/覆盖对接焊缝，故作合规放行、不作绝对阻断；但必须在图样与制造要求中自动注入三项门禁：{}",
                                                gates.process_requirement_text()
                                            ),
                                        });
                                    }
                                }
                                // 门禁 C：外半管盘管 / 夹套与接管自动避让检测（对标 GHPV 1.9 盘管避让）
                                for other in &mc.attachments {
                                    if let AttachmentKind::ExternalJacketOrCoil {
                                        jacket_kind,
                                        axial_start_mm,
                                        jacket_length_mm,
                                        gap_or_pipe_dn_mm,
                                        coil_pitch_mm,
                                        ..
                                    } = other.kind
                                    {
                                        let is_coil = matches!(jacket_kind, pv_model::JacketKind::HalfPipeCoil);
                                        if let Some(conf) = nozzle_drc::check_coil_nozzle_avoidance(
                                            &att.name,
                                            axial_offset_mm,
                                            angle_deg,
                                            dn_mm,
                                            has_repad,
                                            &other.name,
                                            axial_start_mm,
                                            jacket_length_mm,
                                            gap_or_pipe_dn_mm,
                                            coil_pitch_mm,
                                            is_coil,
                                            25.0,
                                        ) {
                                            let turn_desc = if conf.turn_index > 0 {
                                                format!("第 {} 圈盘管 (L={:.0}mm)", conf.turn_index, conf.coil_center_mm)
                                            } else {
                                                "夹套覆罩区间".to_string()
                                            };
                                            issues.push(ValidationIssue {
                                                severity: if conf.actual_clearance_mm < 0.0 {
                                                    IssueSeverity::Error
                                                } else {
                                                    IssueSeverity::Warning
                                                },
                                                component_tag: format!("管口 {} ↔ {}", att.name, other.name),
                                                title: "[DRC-COIL] 接管与外半管盘管/夹套存在避让冲突".to_string(),
                                                message: format!(
                                                    "管口 {} (L={:.0}mm, θ={:.0}°) 与 {} 的{}净距仅 {:.1}mm（要求 ≥ {:.0}mm）。建议将管口轴向偏移调整至 L={:.0}mm 以落入相邻盘管正中避让，或按穿夹套短节结构出图",
                                                    att.name,
                                                    conf.nozzle_axial_mm,
                                                    angle_deg.rem_euclid(360.0),
                                                    other.name,
                                                    turn_desc,
                                                    conf.actual_clearance_mm,
                                                    conf.required_clearance_mm,
                                                    conf.suggested_axial_mm
                                                ),
                                            });
                                        }
                                    }
                                }

                                // SEC-15 (DRC-3): 动态扳手/螺柱行程包络模型（废除固定 120/180mm 一刀切常数）
                                push_nozzle_drc3_if_needed(
                                    &mut issues,
                                    &att.name,
                                    dn_mm,
                                    pn_mpa,
                                    projection_mm,
                                    shell_r_out,
                                );

                                // DRC-4: 卧式接管与同筒节鞍座（按各自方位角匹配，兼容双层叠放 0°/180° 鞍座）碰撞检测
                                let ang_norm = angle_deg.rem_euclid(360.0);
                                if ap.orientation == Orientation::Horizontal {
                                    for (s_name, s_z, s_w, s_ang) in &cyl_saddles {
                                        let mut da = (ang_norm - s_ang).abs();
                                        if da > 180.0 {
                                            da = 360.0 - da;
                                        }
                                        if da <= 25.0 {
                                            let z_gap = (axial_offset_mm - s_z).abs()
                                                - (s_w * 0.65 + repad_r);
                                            if z_gap < 30.0 {
                                                issues.push(ValidationIssue {
                                                    severity: IssueSeverity::Error,
                                                    component_tag: format!("{} / {}", att.name, s_name),
                                                    title: "[DRC-4] 接管与同方位鞍座发生空间干涉"
                                                        .to_string(),
                                                    message: format!(
                                                        "管口 {} (方位{ang_norm:.0}°) 与鞍座 {} (方位{s_ang:.0}°) 轴向净距仅 {z_gap:.0}mm，请避让 ≥30mm",
                                                        att.name, s_name
                                                    ),
                                                });
                                            }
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
                    } => {
                        if *inner_diameter_mm <= 0.0 || *thickness_mm <= 0.0 {
                            issues.push(ValidationIssue {
                                severity: IssueSeverity::Error,
                                component_tag: mc.name.clone(),
                                title: "[SEC-25] 封头内径或壁厚非法 (≤0)".to_string(),
                                message: format!("封头内径 {inner_diameter_mm:.1}mm 与名义壁厚 {thickness_mm:.1}mm 必须大于 0"),
                            });
                        } else if doc.meta.design_pressure_a_mpa > 0.0 {
                            check_head_effective_thickness(
                                &mut issues,
                                doc,
                                mc,
                                HeadThicknessCalc::Elliptical,
                                *inner_diameter_mm,
                                *thickness_mm,
                            );
                        }
                    }
                    MainComponentKind::SphericalDishedHead {
                        head_kind,
                        inner_diameter_mm,
                        thickness_mm,
                        crown_radius_mm,
                        knuckle_radius_mm,
                        ..
                    } => {
                        let invalid_crown = !matches!(head_kind, SphericalHeadKind::Hemispherical)
                            && *crown_radius_mm <= 0.0;
                        let invalid_knuckle = matches!(head_kind, SphericalHeadKind::Torispherical)
                            && *knuckle_radius_mm <= 0.0;
                        if *inner_diameter_mm <= 0.0
                            || *thickness_mm <= 0.0
                            || invalid_crown
                            || invalid_knuckle
                        {
                            issues.push(ValidationIssue {
                                severity: IssueSeverity::Error,
                                component_tag: mc.name.clone(),
                                title: "[SEC-25] 封头内径、壁厚或球面/折边半径非法 (≤0)".to_string(),
                                message: format!(
                                    "封头内径 {inner_diameter_mm:.1}mm、壁厚 {thickness_mm:.1}mm、球面半径 {crown_radius_mm:.1}mm 及折边半径 {knuckle_radius_mm:.1}mm 必须符合大于 0 约束"
                                ),
                            });
                        } else {
                            if *head_kind == SphericalHeadKind::Torispherical
                                && (*knuckle_radius_mm < *inner_diameter_mm * 0.06
                                    || *crown_radius_mm > *inner_diameter_mm)
                            {
                                issues.push(ValidationIssue {
                                    severity: IssueSeverity::Warning,
                                    component_tag: mc.name.clone(),
                                    title: "碟形封头几何比例超出 GB/T 150.3 常规要求".to_string(),
                                    message: format!(
                                        "碟形封头过渡半径 r={knuckle_radius_mm:.1}mm 建议 ≥0.06Di({:.1}mm) 且球面内半径 Ri={crown_radius_mm:.1}mm 建议 ≤Di({inner_diameter_mm:.1}mm)",
                                        inner_diameter_mm * 0.06
                                    ),
                                });
                            }
                            if doc.meta.design_pressure_a_mpa > 0.0 {
                                let calc = match head_kind {
                                    SphericalHeadKind::Hemispherical => HeadThicknessCalc::Hemispherical,
                                    SphericalHeadKind::Torispherical => HeadThicknessCalc::Torispherical {
                                        crown_radius_mm: *crown_radius_mm,
                                        knuckle_radius_mm: *knuckle_radius_mm,
                                    },
                                    SphericalHeadKind::SphericalCap => HeadThicknessCalc::SphericalCap {
                                        crown_radius_mm: *crown_radius_mm,
                                    },
                                };
                                check_head_effective_thickness(
                                    &mut issues,
                                    doc,
                                    mc,
                                    calc,
                                    *inner_diameter_mm,
                                    *thickness_mm,
                                );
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

                // 附属件专项门禁：高温/换热器耳座防热膨胀长圆孔提醒，以及非筒体主构件接管的 [SEC-25]/[DRC-3] 校核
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

                    if !matches!(mc.kind, MainComponentKind::Cylinder { .. })
                        && let AttachmentKind::Nozzle {
                            dn_mm,
                            projection_mm,
                            axial_offset_mm,
                            angle_deg,
                            pn_mpa,
                            flange_spec,
                            ..
                        } = &att.kind
                        && let Some((parent_di, shell_ref)) = non_cylinder_nozzle_shell_ref(
                            &mc.kind,
                            *axial_offset_mm,
                            *angle_deg,
                            flange_spec.eccentricity_mm,
                        )
                    {
                        if *dn_mm <= 0.0 || (parent_di > 0.0 && *dn_mm >= parent_di) {
                            issues.push(ValidationIssue {
                                severity: IssueSeverity::Error,
                                component_tag: format!("管口 {}", att.name),
                                title: "[SEC-25] 接管通径非法或大于等于母壳内径".to_string(),
                                message: format!(
                                    "接管 DN{dn_mm:.0} 必须满足 0 < DN < 母壳内径 {parent_di:.0}mm"
                                ),
                            });
                        }
                        if *projection_mm < 0.0 {
                            issues.push(ValidationIssue {
                                severity: IssueSeverity::Error,
                                component_tag: format!("管口 {}", att.name),
                                title: "[SEC-25] 接管外伸长度为负".to_string(),
                                message: format!("接管外伸高度 {projection_mm:.1}mm 不允许为负值"),
                            });
                        }
                        if parent_di > 0.0 {
                            push_nozzle_drc3_if_needed(
                                &mut issues,
                                &att.name,
                                *dn_mm,
                                *pn_mpa,
                                *projection_mm,
                                shell_ref,
                            );
                        }
                    }
                }
            }

            // [DRC-FLG] 配对设备法兰密封面/公称压力/螺栓数一致性检查
            check_paired_equipment_flanges(&mut issues, &ap.main_chain);
        }

        // GB/T 150.4：相邻筒节纵向焊缝错开距离校核（≥ max(3δ, 100mm)）
        // 采用高惠路线：不要求模型存储纵缝角，而是自动推荐合规排版并校验推荐结果。
        for ap in &doc.assemblies {
            let courses = crate::seam_layout::collect_shell_courses_in(ap);
            if courses.len() < 2 {
                continue;
            }
            let rec = crate::seam_layout::recommend_longitudinal_seam_layout(&courses);
            if !rec.all_compliant {
                // 推荐算法自身不达标属于内部缺陷，直接报 Error
                issues.push(ValidationIssue {
                    severity: IssueSeverity::Error,
                    component_tag: ap.name.clone(),
                    title: "[DRC-5] 筒节纵焊缝自动排版未满足 GB/T 150.4".to_string(),
                    message: format!(
                        "自动排版策略「{}」仍存在不合规相邻对，请人工介入指定纵缝方位",
                        rec.strategy.label_zh()
                    ),
                });
                continue;
            }
            // 以 Info 级呈报排版结果，供出图时标注排版依据
            issues.push(ValidationIssue {
                severity: IssueSeverity::Info,
                component_tag: ap.name.clone(),
                title: "[DRC-5] 筒节纵焊缝排版已按 GB/T 150.4 推荐".to_string(),
                message: format!(
                    "依据 GB/T 150.4（相邻筒节纵缝错开 ≥ max(3δ, 100mm)）：{}，共 {} 节，相邻纵缝错开弧长 {:.0}~{:.0}mm。推荐方位角：{}",
                    rec.strategy.label_zh(),
                    courses.len(),
                    rec.adjacent_stagger_mm.iter().copied().fold(f64::INFINITY, f64::min),
                    rec.adjacent_stagger_mm.iter().copied().fold(0.0_f64, f64::max),
                    rec.angles_deg
                        .iter()
                        .map(|a| format!("{a:.0}°"))
                        .collect::<Vec<_>>()
                        .join(" / ")
                ),
            });
        }

        issues
    }
}

enum HeadThicknessCalc {
    Elliptical,
    Hemispherical,
    Torispherical {
        crown_radius_mm: f64,
        knuckle_radius_mm: f64,
    },
    SphericalCap {
        crown_radius_mm: f64,
    },
}

fn check_head_effective_thickness(
    issues: &mut Vec<ValidationIssue>,
    doc: &PvDocument,
    mc: &pv_model::MainComponent,
    calc: HeadThicknessCalc,
    inner_diameter_mm: f64,
    thickness_mm: f64,
) {
    let mat = lookup_gb150_material(&mc.material, thickness_mm, doc.meta.design_temp_a_c);
    let is_ss =
        mc.material.contains("304") || mc.material.contains("316") || mc.material.contains("321");
    let c2 = if is_ss {
        0.0
    } else {
        doc.meta.corr_allow_a_mm.max(0.0)
    };
    let c3 = thickness_mm * 0.12;
    let delta_e = thickness_mm - mat.mill_tolerance_mm - c2 - c3;
    let p = doc.meta.design_pressure_a_mpa;
    let phi = doc.meta.weld_joint_efficiency.clamp(0.5, 1.0);
    let delta_d = match calc {
        HeadThicknessCalc::Elliptical => {
            (p * inner_diameter_mm) / (2.0 * mat.sigma_t_mpa * phi - 0.5 * p).max(1.0)
        }
        HeadThicknessCalc::Hemispherical => {
            (p * inner_diameter_mm) / (4.0 * mat.sigma_t_mpa * phi - p).max(1.0)
        }
        HeadThicknessCalc::Torispherical {
            crown_radius_mm,
            knuckle_radius_mm,
        } => {
            let ri = crown_radius_mm.max(inner_diameter_mm * 0.5);
            let r_k = knuckle_radius_mm.max(1.0);
            let m = 0.25 * (3.0 + (ri / r_k).sqrt());
            (p * ri * m) / (2.0 * mat.sigma_t_mpa * phi - 0.5 * p).max(1.0)
        }
        HeadThicknessCalc::SphericalCap { crown_radius_mm } => {
            let ri = crown_radius_mm.max(inner_diameter_mm * 0.5);
            (p * ri) / (2.0 * mat.sigma_t_mpa * phi - 0.5 * p).max(1.0)
        }
    };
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

fn push_nozzle_drc3_if_needed(
    issues: &mut Vec<ValidationIssue>,
    att_name: &str,
    dn_mm: f64,
    pn_mpa: f64,
    projection_mm: f64,
    shell_surface_ref: f64,
) {
    if pn_mpa > 0.0 && shell_surface_ref > 0.0 && dn_mm > 0.0 {
        let dem = nozzle_drc::nozzle_clearance_demand(dn_mm, pn_mpa, projection_mm, shell_surface_ref);
        if !dem.is_satisfied() {
            let l_safe = dem.recommended_projection_mm(shell_surface_ref);
            issues.push(ValidationIssue {
                severity: IssueSeverity::Warning,
                component_tag: format!("管口 {att_name}"),
                title: "[DRC-3] 装配净空不足（螺柱穿入/扳手回转）".to_string(),
                message: format!(
                    "可用净空 {:.0}mm < 动态需求 {:.0}mm。控制项：{}；M{} 双头螺柱 L={:.0}mm → 穿入行程 {:.0}mm，{}回转包络 {:.0}mm，法兰厚 {:.0}mm。建议外伸增至 ≥{:.0}mm",
                    dem.available_clearance_mm,
                    dem.required_clearance_mm(),
                    dem.governing_constraint(),
                    dem.bolt_dia_mm,
                    dem.stud_length_mm,
                    dem.insertion_stroke_mm,
                    dem.tool.label(),
                    dem.tool_envelope_mm,
                    dem.flange_thickness_mm,
                    l_safe
                ),
            });
        }
    }
}

fn non_cylinder_nozzle_shell_ref(
    kind: &MainComponentKind,
    axial_offset_mm: f64,
    angle_deg: f64,
    eccentricity_mm: f64,
) -> Option<(f64, f64)> {
    let ang = angle_deg.rem_euclid(360.0);
    let is_polar = ang < 1.0 || (360.0 - ang) < 1.0 || (ang - 180.0).abs() < 1.0;
    let is_axial = axial_offset_mm.abs() <= 80.0 && (is_polar || eccentricity_mm.abs() > 1.0);
    match kind {
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            straight_flange_mm,
            ..
        } => {
            let ro = inner_diameter_mm * 0.5 + thickness_mm;
            let shell_ref = if is_axial {
                let ratio = (eccentricity_mm.abs() / ro.max(1.0)).clamp(0.0, 0.94);
                ro * 0.5 * (1.0 - ratio * ratio).sqrt() + straight_flange_mm
            } else {
                ro
            };
            Some((*inner_diameter_mm, shell_ref))
        }
        MainComponentKind::SphericalDishedHead {
            head_kind,
            inner_diameter_mm,
            thickness_mm,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            ..
        } => {
            let ro = inner_diameter_mm * 0.5 + thickness_mm;
            let shell_ref = if is_axial {
                let dome_h = pv_model::spherical_head_dome_height_mm(
                    *head_kind,
                    *inner_diameter_mm,
                    *crown_radius_mm,
                    *knuckle_radius_mm,
                );
                let ratio = (eccentricity_mm.abs() / ro.max(1.0)).clamp(0.0, 0.94);
                (dome_h + thickness_mm) * (1.0 - ratio * ratio).sqrt() + straight_flange_mm
            } else {
                ro
            };
            Some((*inner_diameter_mm, shell_ref))
        }
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            let t = (axial_offset_mm / length_mm.max(1.0)).clamp(0.0, 1.0);
            let local_di = d1_mm + (d2_mm - d1_mm) * t;
            Some((local_di, local_di * 0.5 + thickness_mm))
        }
        MainComponentKind::Skirt {
            bottom_diameter_mm,
            top_diameter_mm,
            thickness_mm,
            height_mm,
            ..
        } => {
            let t = (axial_offset_mm / height_mm.max(1.0)).clamp(0.0, 1.0);
            let local_di = bottom_diameter_mm + (top_diameter_mm - bottom_diameter_mm) * t;
            Some((local_di, local_di * 0.5 + thickness_mm))
        }
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            ..
        } => Some((*inner_diameter_mm, inner_diameter_mm * 0.5 + thickness_mm)),
        MainComponentKind::FlatCover {
            outer_diameter_mm,
            thickness_mm,
        } => Some((
            *outer_diameter_mm,
            if axial_offset_mm.abs() <= 80.0 {
                *thickness_mm
            } else {
                outer_diameter_mm * 0.5
            },
        )),
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            rise_height_mm,
            roof_kind,
        } => {
            let ro = diameter_mm * 0.5;
            let shell_ref = if is_axial {
                let ratio = (eccentricity_mm.abs() / ro.max(1.0)).clamp(0.0, 0.94);
                let factor = match roof_kind {
                    pv_model::TankRoofKind::Cone => 1.0 - ratio,
                    pv_model::TankRoofKind::Dome => (1.0 - ratio * ratio).sqrt(),
                };
                (rise_height_mm + thickness_mm) * factor
            } else {
                ro
            };
            Some((*diameter_mm, shell_ref))
        }
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FlangeFacingRole {
    FlatSelf(u8),
    PairMfm,
    Male,
    Female,
    PairTg,
    Tongue,
    Groove,
    Unknown,
}

fn classify_flange_facing(raw: &str) -> FlangeFacingRole {
    let up = raw.trim().to_ascii_uppercase();
    if up.contains("MFM") {
        FlangeFacingRole::PairMfm
    } else if up.contains("TG") || (raw.contains('榫') && raw.contains('槽')) {
        FlangeFacingRole::PairTg
    } else if up.contains("RTJ") || up.contains("RJ") || raw.contains("环连接") {
        FlangeFacingRole::FlatSelf(2)
    } else if up.contains("FF") || raw.contains("全平面") {
        FlangeFacingRole::FlatSelf(1)
    } else if up.contains("RF") || raw.contains("突面") {
        FlangeFacingRole::FlatSelf(0)
    } else if up == "FM" || raw.contains("凹面") || up == "F" {
        FlangeFacingRole::Female
    } else if up == "M" || raw.contains("凸面") {
        FlangeFacingRole::Male
    } else if up == "T" || raw.contains("榫面") {
        FlangeFacingRole::Tongue
    } else if up == "G" || raw.contains("槽面") {
        FlangeFacingRole::Groove
    } else {
        FlangeFacingRole::Unknown
    }
}

const fn flange_facings_compatible(a: FlangeFacingRole, b: FlangeFacingRole) -> bool {
    match (a, b) {
        (FlangeFacingRole::Unknown, _) | (_, FlangeFacingRole::Unknown) => true,
        (FlangeFacingRole::FlatSelf(x), FlangeFacingRole::FlatSelf(y)) => x == y,
        (FlangeFacingRole::PairMfm, FlangeFacingRole::PairMfm)
        | (FlangeFacingRole::PairMfm, FlangeFacingRole::Male | FlangeFacingRole::Female)
        | (FlangeFacingRole::Male | FlangeFacingRole::Female, FlangeFacingRole::PairMfm)
        | (FlangeFacingRole::Male, FlangeFacingRole::Female)
        | (FlangeFacingRole::Female, FlangeFacingRole::Male) => true,
        (FlangeFacingRole::PairTg, FlangeFacingRole::PairTg)
        | (FlangeFacingRole::PairTg, FlangeFacingRole::Tongue | FlangeFacingRole::Groove)
        | (FlangeFacingRole::Tongue | FlangeFacingRole::Groove, FlangeFacingRole::PairTg)
        | (FlangeFacingRole::Tongue, FlangeFacingRole::Groove)
        | (FlangeFacingRole::Groove, FlangeFacingRole::Tongue) => true,
        _ => false,
    }
}

fn check_paired_equipment_flanges(
    issues: &mut Vec<ValidationIssue>,
    chain: &[pv_model::MainComponent],
) {
    for i in 0..chain.len() {
        let MainComponentKind::EquipmentFlange {
            facing: f1,
            pn_mpa: pn1,
            bolt_count: b1,
            inner_diameter_mm: di1,
            ..
        } = &chain[i].kind
        else {
            continue;
        };
        let partner_idx = if i + 1 < chain.len()
            && matches!(chain[i + 1].kind, MainComponentKind::EquipmentFlange { .. })
        {
            Some(i + 1)
        } else if i + 2 < chain.len()
            && matches!(chain[i + 1].kind, MainComponentKind::Gasket { .. })
            && matches!(chain[i + 2].kind, MainComponentKind::EquipmentFlange { .. })
        {
            Some(i + 2)
        } else {
            None
        };
        let Some(j) = partner_idx else {
            continue;
        };
        let MainComponentKind::EquipmentFlange {
            facing: f2,
            pn_mpa: pn2,
            bolt_count: b2,
            inner_diameter_mm: di2,
            ..
        } = &chain[j].kind
        else {
            continue;
        };
        if (di1 - di2).abs() > 1.0 {
            continue;
        }
        let tag = format!("{} ↔ {}", chain[i].name, chain[j].name);
        if !flange_facings_compatible(classify_flange_facing(f1), classify_flange_facing(f2)) {
            issues.push(ValidationIssue {
                severity: IssueSeverity::Error,
                component_tag: tag.clone(),
                title: "[DRC-FLG] 配对设备法兰密封面不匹配".to_string(),
                message: format!(
                    "配对法兰 {} (密封面 {f1}) 与 {} (密封面 {f2}) 无法有效配合压紧垫片，请成对选用 RF/RF、M/F(MFM)、T/G(TG) 或 RJ/RJ",
                    chain[i].name, chain[j].name
                ),
            });
        }
        let pn_diff = (*pn1 - *pn2).abs() > 0.01;
        let bolt_diff = *b1 > 0 && *b2 > 0 && *b1 != *b2;
        if pn_diff || bolt_diff {
            issues.push(ValidationIssue {
                severity: IssueSeverity::Error,
                component_tag: tag,
                title: "[DRC-FLG] 配对设备法兰公称压力或螺栓数量不一致".to_string(),
                message: format!(
                    "配对法兰 {} (PN{pn1:.2} / {b1}孔) 与 {} (PN{pn2:.2} / {b2}孔) 连接参数不一致，无法正常装配",
                    chain[i].name, chain[j].name
                ),
            });
        }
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

    /// SEC-13 回归：补强圈外缘覆盖焊缝必须**放行**（仅告警注入三门禁），
    /// 而相贯切孔边缘净距不足仍须阻断。
    ///
    /// 构造依据（V1101 筒体 Di=1200, δ=12, L=2600，人孔 DN450/壁 12/带补强圈）：
    /// * 相贯孔边半径 = (450+2×12+2)/2 = 238mm，门禁 = max(2×12, 2×12, 40) = 40mm
    /// * 补强圈外缘半径 = max(237×1.48, 237+45) = 350.8mm
    /// * 取 ao = 380mm：孔边净距 142mm ≥ 40mm（合规）；补强圈净距 29.2mm < 40mm（触发门禁 B）
    #[test]
    fn sec13_repad_weld_coverage_is_released_with_three_gates() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        if let Some(ap) = doc.assemblies.first_mut() {
            for mc in &mut ap.main_chain {
                if let MainComponentKind::Cylinder { .. } = mc.kind {
                    for att in &mut mc.attachments {
                        if let AttachmentKind::Nozzle { axial_offset_mm, has_repad, .. } =
                            &mut att.kind
                            && *has_repad
                        {
                            *axial_offset_mm = 380.0;
                        }
                    }
                }
            }
        }

        let issues = DocumentValidator::validate(&doc);

        // 门禁 B：补强圈覆盖焊缝 —— 必须放行（不得为 Error/Fatal）且注入三项工艺门禁
        let repad_issue = issues
            .iter()
            .find(|i| i.title.contains("[SEC-13]") && i.title.contains("补强圈覆盖"));
        assert!(repad_issue.is_some(), "应触发 SEC-13 补强圈覆盖门禁，实际：{issues:?}");
        if let Some(repad_issue) = repad_issue {
            assert_eq!(
                repad_issue.severity,
                IssueSeverity::Warning,
                "补强圈覆盖焊缝属合规结构，严禁升级为 Error/Fatal 阻断出图"
            );
            assert!(repad_issue.message.contains("GB/T 150.3"), "应引用规范依据");
            assert!(repad_issue.message.contains("修磨平齐"), "应含余高磨平门禁");
            assert!(repad_issue.message.contains("100%"), "应含 100% 探伤门禁");
            assert!(repad_issue.message.contains("M10x1"), "应含试漏螺孔门禁");
        }

        // 门禁 A：相贯孔边净距 142mm ≥ 40mm，不得再报 DRC-1 阻断
        assert!(
            !issues.iter().any(|i| i.title.contains("[DRC-1]")),
            "孔边净距合规时不应触发 DRC-1，实际：{:?}",
            issues.iter().map(|i| &i.title).collect::<Vec<_>>()
        );
    }

    /// SEC-13 回归：相贯切孔边缘净距不足仍必须阻断（分层判定不能把孔边也一起放行）。
    #[test]
    fn sec13_hole_edge_violation_still_blocks() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        if let Some(ap) = doc.assemblies.first_mut() {
            for mc in &mut ap.main_chain {
                if let MainComponentKind::Cylinder { .. } = mc.kind {
                    for att in &mut mc.attachments {
                        if let AttachmentKind::Nozzle { axial_offset_mm, has_repad, .. } =
                            &mut att.kind
                            && *has_repad
                        {
                            // 孔边净距 = 100 − 238 < 0，压过筒节环焊缝，必须绝对阻断
                            *axial_offset_mm = 100.0;
                        }
                    }
                }
            }
        }

        let issues = DocumentValidator::validate(&doc);
        let drc1 = issues.iter().find(|i| i.title.contains("[DRC-1]"));
        assert!(drc1.is_some(), "应触发 DRC-1 阻断，实际：{issues:?}");
        if let Some(drc1) = drc1 {
            assert_eq!(
                drc1.severity,
                IssueSeverity::Error,
                "开孔直接压焊缝必须为 Error 级绝对阻断"
            );
        }
    }

    /// SEC-15 回归：动态包络模型接入后，外伸不足须报 DRC-3 且告警含实盘推导链。
    #[test]
    fn sec15_dynamic_drc3_reports_full_derivation_chain() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        if let Some(ap) = doc.assemblies.first_mut() {
            for mc in &mut ap.main_chain {
                if let MainComponentKind::Cylinder { .. } = mc.kind {
                    for att in &mut mc.attachments {
                        if let AttachmentKind::Nozzle { projection_mm, .. } = &mut att.kind {
                            *projection_mm = 660.0; // 可用净空仅 2mm，远不足
                        }
                    }
                }
            }
        }

        let issues = DocumentValidator::validate(&doc);
        let drc3: Vec<_> = issues.iter().filter(|i| i.title.contains("[DRC-3]")).collect();
        assert!(!drc3.is_empty(), "外伸不足应触发 DRC-3，实际：{:?}", issues);

        // 告警必须包含完整的动态推导链，而非旧式的固定常数
        let msg = &drc3[0].message;
        assert!(msg.contains("动态需求"), "应说明为动态需求：{msg}");
        assert!(msg.contains("控制项"), "应指出控制性约束：{msg}");
        assert!(msg.contains("穿入行程"), "应给出穿入行程：{msg}");
        assert!(msg.contains("回转包络"), "应给出工具包络：{msg}");
        assert!(
            !msg.contains("120") && !msg.contains("180"),
            "告警不得再出现旧固定常数 120/180：{msg}"
        );

        // 外伸恢复到充足值后应不再触发
        if let Some(ap) = doc.assemblies.first_mut() {
            for mc in &mut ap.main_chain {
                if let MainComponentKind::Cylinder { .. } = mc.kind {
                    for att in &mut mc.attachments {
                        if let AttachmentKind::Nozzle { projection_mm, .. } = &mut att.kind {
                            *projection_mm = 1400.0;
                        }
                    }
                }
            }
        }
        let relaxed = DocumentValidator::validate(&doc);
        assert!(
            !relaxed.iter().any(|i| i.title.contains("[DRC-3]")),
            "外伸充足后不应再触发 DRC-3"
        );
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

    #[test]
    fn spherical_dished_head_uses_gb150_formulas_without_false_positive() {
        use pv_model::{AssemblyPoint, LiningSpec, MainComponent, MfgStatus, PartVisual, ProjectMeta, WorkMode};

        // 1. 半球形封头按 4[σ]^t φ - P 计算（计算厚度约椭圆封头一半），取适当壁厚不应误报 SEC-08
        let make_hemi_doc = |thk: f64| PvDocument {
            schema_version: 1,
            title: "HEMI.pvdoc".to_string(),
            dirty: false,
            work_mode: WorkMode::Design,
            meta: ProjectMeta {
                design_pressure_a_mpa: 4.0,
                design_temp_a_c: 100.0,
                corr_allow_a_mm: 2.0,
                weld_joint_efficiency: 1.0,
                ..ProjectMeta::default()
            },
            lining: LiningSpec::default(),
            assemblies: vec![AssemblyPoint {
                id: 1,
                name: "装配点1".to_string(),
                origin_mm: [0.0, 0.0, 0.0],
                orientation: Orientation::Vertical,
                custom_frame: None,
                main_chain: vec![MainComponent {
                    id: 2,
                    name: "半球顶封头".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::SphericalDishedHead {
                        head_kind: SphericalHeadKind::Hemispherical,
                        inner_diameter_mm: 2000.0,
                        thickness_mm: thk,
                        crown_radius_mm: 1000.0,
                        knuckle_radius_mm: 0.0,
                        straight_flange_mm: 0.0,
                        flipped: false,
                        standard: "GB/T 25198-2023".to_string(),
                    },
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                    attachments: Vec::new(),
                }],
            }],
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 10,
        };
        let ok_issues = DocumentValidator::validate(&make_hemi_doc(16.0));
        assert!(
            !ok_issues.iter().any(|i| i.title.contains("[SEC-08]")),
            "半球封头 16mm 应满足 4MPa 计算要求，不应误报 SEC-08：{ok_issues:?}"
        );
        let thin_issues = DocumentValidator::validate(&make_hemi_doc(8.0));
        assert!(
            thin_issues.iter().any(|i| i.title.contains("[SEC-08]")),
            "过薄半球封头 8mm 应准确触发 SEC-08"
        );

        // 2. 碟形封头几何参数异常时触发 SEC-25 / 比例告警
        let mut tori_doc = make_hemi_doc(18.0);
        if let Some(mc) = tori_doc.assemblies[0].main_chain.first_mut() {
            mc.kind = MainComponentKind::SphericalDishedHead {
                head_kind: SphericalHeadKind::Torispherical,
                inner_diameter_mm: 2000.0,
                thickness_mm: 18.0,
                crown_radius_mm: 2200.0,
                knuckle_radius_mm: 80.0,
                straight_flange_mm: 40.0,
                flipped: false,
                standard: "GB/T 25198-2023".to_string(),
            };
        }
        let ratio_issues = DocumentValidator::validate(&tori_doc);
        assert!(ratio_issues.iter().any(|i| i.title.contains("碟形封头几何比例")));

        if let Some(mc) = tori_doc.assemblies[0].main_chain.first_mut() {
            mc.kind = MainComponentKind::SphericalDishedHead {
                head_kind: SphericalHeadKind::Torispherical,
                inner_diameter_mm: 2000.0,
                thickness_mm: 18.0,
                crown_radius_mm: 1800.0,
                knuckle_radius_mm: 0.0,
                straight_flange_mm: 40.0,
                flipped: false,
                standard: "GB/T 25198-2023".to_string(),
            };
        }
        let invalid_issues = DocumentValidator::validate(&tori_doc);
        assert!(invalid_issues.iter().any(|i| i.title.contains("[SEC-25]")));
    }

    #[test]
    fn head_and_cone_nozzles_trigger_sec25_and_drc3() {
        use pv_model::{AssemblyPoint, Attachment, LiningSpec, MainComponent, MfgStatus, PartVisual, ProjectMeta, WorkMode};

        // 1. 默认 V-1101 预设顶/底封头管口不应误报 [DRC-3]
        let base_doc = presets::preset_v1101_vertical_ptfe_tank();
        let base_issues = DocumentValidator::validate(&base_doc);
        assert!(
            !base_issues.iter().any(|i| i.title.contains("[DRC-3]")),
            "默认 V-1101 不应触发封头 DRC-3：{base_issues:?}"
        );

        // 2. 缩短上封头 N1(进料) 外伸至 380mm 时必须触发 [DRC-3]，恢复至 580mm 后消除
        let mut short_head_noz = base_doc.clone();
        for mc in &mut short_head_noz.assemblies[0].main_chain {
            if let MainComponentKind::EllipticalHead { flipped: false, .. } = mc.kind {
                for att in &mut mc.attachments {
                    if let AttachmentKind::Nozzle { projection_mm, .. } = &mut att.kind {
                        *projection_mm = 380.0;
                    }
                }
            }
        }
        let drc_issues = DocumentValidator::validate(&short_head_noz);
        assert!(
            drc_issues
                .iter()
                .any(|i| i.title.contains("[DRC-3]") && i.component_tag.contains("N1")),
            "封头接管外伸过短应触发 DRC-3：{drc_issues:?}"
        );

        // 3. 锥壳接管 DN 超出局部内径应触发 [SEC-25]
        let cone_doc = PvDocument {
            schema_version: 1,
            title: "CONE-VAL.pvdoc".to_string(),
            dirty: false,
            work_mode: WorkMode::Design,
            meta: ProjectMeta::default(),
            lining: LiningSpec::default(),
            assemblies: vec![AssemblyPoint {
                id: 1,
                name: "装配点1".to_string(),
                origin_mm: [0.0, 0.0, 0.0],
                orientation: Orientation::Vertical,
                custom_frame: None,
                main_chain: vec![MainComponent {
                    id: 2,
                    name: "变径锥壳".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Cone {
                        d1_mm: 1200.0,
                        d2_mm: 600.0,
                        thickness_mm: 12.0,
                        length_mm: 800.0,
                    },
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                    attachments: vec![Attachment {
                        id: 3,
                        name: "NC_OVERSIZE".to_string(),
                        material: "S30408".to_string(),
                        density_kg_m3: 7930.0,
                        kind: AttachmentKind::Nozzle {
                            dn_mm: 700.0,
                            projection_mm: 700.0,
                            wall_thickness_mm: 8.0,
                            axial_offset_mm: 720.0,
                            angle_deg: 0.0,
                            has_repad: false,
                            pn_mpa: 1.6,
                            is_manhole: false,
                            flange_spec: Default::default(),
                        },
                        visual: PartVisual::default(),
                        mfg: MfgStatus::default(),
                    }],
                }],
            }],
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 10,
        };
        let cone_issues = DocumentValidator::validate(&cone_doc);
        assert!(
            cone_issues
                .iter()
                .any(|i| i.title.contains("[SEC-25]") && i.component_tag.contains("NC_OVERSIZE")),
            "锥壳局部小端超径开孔应触发 SEC-25：{cone_issues:?}"
        );
    }

    /// GB/T 150.4 DRC-5：筒节纵焊缝排版必须在多筒节预置上给出合规推荐，
    /// 且 Info 级告警应包含排版依据与方位角序列。
    ///
    /// 单筒节设备无相邻对，正确行为是**不产生** DRC-5 记录——一并断言。
    #[test]
    fn drc5_seam_layout_recommendation_is_reported() {
        // 单筒节：不得呈报（无相邻对需要错开）
        let single = DocumentValidator::validate(&presets::preset_v1101_vertical_ptfe_tank());
        assert!(
            !single.iter().any(|i| i.title.contains("[DRC-5]")),
            "单筒节设备不应呈报纵焊缝排版"
        );

        // 多筒节：必须呈报且合规
        let multi = DocumentValidator::validate(&presets::preset_3e_128_kettle_exchanger());
        let seam: Vec<_> = multi
            .iter()
            .filter(|i| i.title.contains("[DRC-5]"))
            .collect();
        assert!(!seam.is_empty(), "多筒节设备应呈报纵焊缝排版");
        assert!(
            !seam.iter().any(|i| i.severity == IssueSeverity::Error),
            "自动排版不应失败"
        );
        let info = seam.iter().find(|i| i.severity == IssueSeverity::Info);
        assert!(info.is_some(), "应有 Info 级排版呈报");
        if let Some(info) = info {
            assert!(info.message.contains("GB/T 150.4"), "应引用规范");
            assert!(info.message.contains("方位角"), "应给出方位角序列");
            assert!(info.message.contains("均匀分布"), "5 筒节应走均匀分布策略");
        }
    }

    /// DRC-5：厚壁多筒节必须仍满足 3δ 主导的错开要求。
    #[test]
    fn drc5_thick_wall_multi_course_still_compliant() {
        use crate::seam_layout::{
            ShellCourseSeamInput, recommend_longitudinal_seam_layout,
        };
        let courses: Vec<_> = (0..6)
            .map(|i| ShellCourseSeamInput {
                name: format!("筒体{}", i + 1),
                inner_diameter_mm: 900.0,
                thickness_mm: 40.0, // 3δ = 120mm 主导
                length_mm: 1800.0,
                seam_angle_deg: 0.0,
            })
            .collect();
        let rec = recommend_longitudinal_seam_layout(&courses);
        assert!(rec.all_compliant, "6 节 δ=40 应合规");
        for &gap in &rec.adjacent_stagger_mm {
            assert!(gap >= 120.0, "弧长 {gap} 应 ≥3δ=120mm");
        }
    }

    #[test]
    fn drc_flg_paired_equipment_flange_checks_facing_pn_and_bolts() {
        use pv_model::{AssemblyPoint, LiningSpec, MainComponent, MfgStatus, PartVisual, ProjectMeta, WorkMode};

        let make_flange = |id: u64, name: &str, facing: &str, pn: f64, bolts: u32| MainComponent {
            id,
            name: name.to_string(),
            material: "16MnII".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::EquipmentFlange {
                inner_diameter_mm: 800.0,
                outer_diameter_mm: 940.0,
                height_mm: 100.0,
                bolt_count: bolts,
                facing: facing.to_string(),
                pn_mpa: pn,
                flipped: false,
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        };
        let wrap = |chain: Vec<MainComponent>| PvDocument {
            schema_version: 1,
            title: "FLG-PAIR.pvdoc".to_string(),
            dirty: false,
            work_mode: WorkMode::Design,
            meta: ProjectMeta::default(),
            lining: LiningSpec::default(),
            assemblies: vec![AssemblyPoint {
                id: 1,
                name: "装配点1".to_string(),
                origin_mm: [0.0, 0.0, 0.0],
                orientation: Orientation::Horizontal,
                custom_frame: None,
                main_chain: chain,
            }],
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 20,
        };

        // 1. T 与 G 正确配对且同 PN/螺栓数 → 不报 [DRC-FLG]
        let ok_issues = DocumentValidator::validate(&wrap(vec![
            make_flange(2, "法兰A", "T", 1.6, 24),
            make_flange(3, "法兰B", "G", 1.6, 24),
        ]));
        assert!(
            !ok_issues.iter().any(|i| i.title.contains("[DRC-FLG]")),
            "T/G 正确配对不应触发 [DRC-FLG]：{ok_issues:?}"
        );

        // 2. RF 与 TG 混配 + 螺栓数不一致 → 必须触发两条 [DRC-FLG] Error
        let bad_issues = DocumentValidator::validate(&wrap(vec![
            make_flange(2, "法兰A", "RF", 1.6, 24),
            MainComponent {
                id: 3,
                name: "垫片1".to_string(),
                material: "缠绕垫".to_string(),
                density_kg_m3: 2500.0,
                kind: MainComponentKind::Gasket {
                    inner_diameter_mm: 810.0,
                    outer_diameter_mm: 860.0,
                    thickness_mm: 4.5,
                },
                visual: PartVisual::default(),
                mfg: MfgStatus::default(),
                attachments: Vec::new(),
            },
            make_flange(4, "法兰B", "TG", 2.5, 28),
        ]));
        assert!(
            bad_issues
                .iter()
                .any(|i| i.severity == IssueSeverity::Error && i.title.contains("密封面不匹配")),
            "RF/TG 混配应报密封面不匹配 Error：{bad_issues:?}"
        );
        assert!(
            bad_issues
                .iter()
                .any(|i| i.severity == IssueSeverity::Error && i.title.contains("螺栓数量不一致")),
            "PN/螺栓数不一致应报 Error：{bad_issues:?}"
        );
    }

    #[test]
    fn top_saddle_does_not_falsely_trigger_drc4_against_bottom_nozzle() {
        use pv_model::{
            AssemblyPoint, Attachment, LiningSpec, MainComponent, MfgStatus, PartVisual, ProjectMeta,
            SaddleDetailSpec, WorkMode,
        };
        let doc = PvDocument {
            schema_version: 1,
            title: "TOP-SADDLE-DRC4.pvdoc".to_string(),
            dirty: false,
            work_mode: WorkMode::Design,
            meta: ProjectMeta::default(),
            lining: LiningSpec::default(),
            assemblies: vec![AssemblyPoint {
                id: 1,
                name: "装配点1".to_string(),
                origin_mm: [0.0, 0.0, 0.0],
                orientation: Orientation::Horizontal,
                custom_frame: None,
                main_chain: vec![MainComponent {
                    id: 2,
                    name: "筒体1".to_string(),
                    material: "Q345R".to_string(),
                    density_kg_m3: 7850.0,
                    kind: MainComponentKind::Cylinder {
                        inner_diameter_mm: 800.0,
                        thickness_mm: 10.0,
                        length_mm: 2000.0,
                    },
                    visual: PartVisual::default(),
                    mfg: MfgStatus::default(),
                    attachments: vec![
                        Attachment {
                            id: 3,
                            name: "顶鞍座".to_string(),
                            material: "Q235B".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Saddle {
                                axial_offset_mm: 500.0,
                                center_height_mm: 600.0,
                                wrap_angle_deg: 120.0,
                                width_mm: 150.0,
                                spec: SaddleDetailSpec {
                                    angle_deg: 0.0,
                                    ..Default::default()
                                },
                            },
                            visual: PartVisual::default(),
                            mfg: MfgStatus::default(),
                        },
                        Attachment {
                            id: 4,
                            name: "N_BOT".to_string(),
                            material: "20#".to_string(),
                            density_kg_m3: 7850.0,
                            kind: AttachmentKind::Nozzle {
                                dn_mm: 50.0,
                                projection_mm: 650.0,
                                wall_thickness_mm: 5.0,
                                axial_offset_mm: 500.0,
                                angle_deg: 180.0,
                                has_repad: false,
                                pn_mpa: 1.6,
                                is_manhole: false,
                                flange_spec: Default::default(),
                            },
                            visual: PartVisual::default(),
                            mfg: MfgStatus::default(),
                        },
                    ],
                }],
            }],
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 10,
        };
        let issues = DocumentValidator::validate(&doc);
        assert!(
            !issues.iter().any(|i| i.title.contains("[DRC-4]")),
            "0° 顶部鞍座与 180° 底部接管不应误报 DRC-4：{issues:?}"
        );
    }
}