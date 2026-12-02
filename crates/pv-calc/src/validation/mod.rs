//! 压力容器与特种防腐内衬工程门禁自检引擎（适配 `PvDocument`）
//!
//! 覆盖：
//! - GB/T 150 筒节最小板宽、管口开孔削弱率与环焊缝 max(2δ_shell, 2δ_nozzle, 40mm) 分层避让
//! - 湖阳 8 大特种内衬耐温红线、玻璃鳞片禁开通气孔红线
//! - GB/T 150.3 锥壳半顶角门禁（>30° / >45° / >60°）与平盖最小厚度初核
//! - NB/T 47023-2012 第 1 号勘误表 TG 榫槽面槽深 a1 核对提醒
//! - 附塔/高温耳座长圆孔防热膨胀卡死提醒

use crate::handbook::lookup_gb150_material;
use crate::lining_spec_to_system;
use crate::nozzle_drc;
use pv_lining::LiningSystem;
use pv_model::{
    AttachmentKind, LiningKind, MainComponentKind, NodeId, Orientation, PvDocument,
    SphericalHeadKind,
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
    /// 关联构件节点 ID（有值时 GUI 直接定位，避免按中文名字符串反查）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub node_id: Option<NodeId>,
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
                    node_id: None,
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
                    node_id: None,
                    severity: IssueSeverity::Error,
                    component_tag: doc.meta.equipment_tag.clone(),
                    title: "玻璃鳞片胶泥严禁开设通气孔".to_string(),
                    message:
                        "玻璃鳞片胶泥为原位整体抹涂体系，严禁在承压壳体开设通气排气孔 (Vent Hole)"
                            .to_string(),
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
                        if let AttachmentKind::Saddle {
                            axial_offset_mm, ..
                        } = att.kind
                        {
                            saddle_positions_mm
                                .push((att.name.clone(), running_z_mm + axial_offset_mm));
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
                        node_id: None,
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
                                node_id: None,
                                severity: IssueSeverity::Error,
                                component_tag: mc.name.clone(),
                                title: "[SEC-25] 筒体基础几何参数非法 (≤0)".to_string(),
                                message: format!(
                                    "筒体内径 {inner_diameter_mm:.1}mm、壁厚 {thickness_mm:.1}mm 与长度 {length_mm:.1}mm 必须全部大于 0"
                                ),
                            });
                        }
                        let is_ss = mc.material.contains("304")
                            || mc.material.contains("316")
                            || mc.material.contains("321");
                        let c2 = if is_ss {
                            0.0
                        } else {
                            doc.meta.corr_allow_a_mm.max(0.0)
                        };
                        if *thickness_mm > 0.0 && c2 >= *thickness_mm {
                            issues.push(ValidationIssue {
                                node_id: None,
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
                                node_id: None,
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
                                if dn_mm <= 0.0
                                    || (*inner_diameter_mm > 0.0 && dn_mm >= *inner_diameter_mm)
                                {
                                    issues.push(ValidationIssue {
                                        node_id: Some(att.id),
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
                                        node_id: Some(att.id),
                                        severity: IssueSeverity::Error,
                                        component_tag: format!("管口 {}", att.name),
                                        title: "[SEC-25] 接管外伸长度为负".to_string(),
                                        message: format!(
                                            "接管外伸高度 {projection_mm:.1}mm 不允许为负值"
                                        ),
                                    });
                                }
                                if *length_mm > 0.0
                                    && (axial_offset_mm < 0.0 || axial_offset_mm > *length_mm)
                                {
                                    issues.push(ValidationIssue {
                                        node_id: Some(att.id),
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
                                            node_id: Some(att.id),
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
                                        node_id: Some(att.id),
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
                                        let gates =
                                            nozzle_drc::ReinforcementPadWeldCoverage::default();
                                        issues.push(ValidationIssue {
                                            node_id: Some(att.id),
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
                                        let is_coil = matches!(
                                            jacket_kind,
                                            pv_model::JacketKind::HalfPipeCoil
                                        );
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
                                                format!(
                                                    "第 {} 圈盘管 (L={:.0}mm)",
                                                    conf.turn_index, conf.coil_center_mm
                                                )
                                            } else {
                                                "夹套覆罩区间".to_string()
                                            };
                                            issues.push(ValidationIssue {
                                                node_id: Some(att.id),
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
                                    att.id,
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
                                                    node_id: None,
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

                                cyl_nozzles.push((
                                    att.name.clone(),
                                    axial_offset_mm,
                                    ang_norm,
                                    hole_dia,
                                    repad_r,
                                    has_repad,
                                ));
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
                                        node_id: None,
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
                                        node_id: None,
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
                                node_id: None,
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
                                node_id: None,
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
                                    node_id: None,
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
                                    SphericalHeadKind::Hemispherical => {
                                        HeadThicknessCalc::Hemispherical
                                    }
                                    SphericalHeadKind::Torispherical => {
                                        HeadThicknessCalc::Torispherical {
                                            crown_radius_mm: *crown_radius_mm,
                                            knuckle_radius_mm: *knuckle_radius_mm,
                                        }
                                    }
                                    SphericalHeadKind::SphericalCap => {
                                        HeadThicknessCalc::SphericalCap {
                                            crown_radius_mm: *crown_radius_mm,
                                        }
                                    }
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
                        thickness_mm,
                        length_mm,
                    } => {
                        if !d1_mm.is_finite()
                            || !d2_mm.is_finite()
                            || !thickness_mm.is_finite()
                            || !length_mm.is_finite()
                            || *d1_mm <= 0.0
                            || *d2_mm <= 0.0
                            || *thickness_mm <= 0.0
                            || *length_mm <= 0.0
                        {
                            issues.push(ValidationIssue {
                                node_id: None,
                                severity: IssueSeverity::Error,
                                component_tag: mc.name.clone(),
                                title: "[SEC-25] 变径锥壳基础几何参数无效 (≤0)".to_string(),
                                message: format!(
                                    "锥壳大小端内径 {d1_mm:.1}/{d2_mm:.1}mm、壁厚 {thickness_mm:.1}mm 与长度 {length_mm:.1}mm 必须全部大于 0"
                                ),
                            });
                        } else {
                            let alpha_deg = (((d1_mm - d2_mm).abs() * 0.5) / length_mm)
                                .atan()
                                .to_degrees();
                            if alpha_deg > 60.0 {
                                issues.push(ValidationIssue {
                                    node_id: None,
                                    severity: IssueSeverity::Error,
                                    component_tag: mc.name.clone(),
                                    title: "锥壳半顶角严重超标 (alpha > 60°)".to_string(),
                                    message: format!(
                                        "半顶角为 {alpha_deg:.1}°，超出 GB/T 150.3 规范设计极限，应改为平板或法兰变径连接"
                                    ),
                                });
                            } else if alpha_deg > 45.0 {
                                issues.push(ValidationIssue {
                                    node_id: None,
                                    severity: IssueSeverity::Error,
                                    component_tag: mc.name.clone(),
                                    title: "大角度锥壳需折边过渡 (alpha > 45°)".to_string(),
                                    message: format!(
                                        "半顶角为 {alpha_deg:.1}°，GB/T 150.3 强制要求设置大端及小端折边过渡圆角"
                                    ),
                                });
                            } else if alpha_deg > 30.0 {
                                issues.push(ValidationIssue {
                                    node_id: None,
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
                                node_id: None,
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
                    } if doc.meta.design_pressure_a_mpa > 0.0 => {
                        // GB/T 150.3 第 7 章保守估算（按螺栓盲板 K=0.30，默认许用应力 150 MPa 提示）
                        let est_min = outer_diameter_mm
                            * ((0.30 * doc.meta.design_pressure_a_mpa) / 150.0).sqrt()
                            + doc.meta.corr_allow_a_mm;
                        if *thickness_mm < est_min {
                            issues.push(ValidationIssue {
                                    node_id: None,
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

                // 附属件专项门禁：高温/换热器耳座防热膨胀长圆孔提醒、自定义部件几何门禁，以及非筒体主构件接管的 [SEC-25]/[DRC-3] 校核
                for att in &mc.attachments {
                    if let AttachmentKind::CustomPart {
                        shape,
                        override_weight_kg,
                        ..
                    } = &att.kind
                    {
                        validate_custom_part(&mut issues, att, shape, *override_weight_kg);
                    }
                    if let AttachmentKind::SupportLug {
                        slotted_hole: false,
                        ..
                    } = att.kind
                        && doc.meta.design_temp_a_c >= 120.0
                    {
                        issues.push(ValidationIssue {
                            node_id: None,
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
                                node_id: Some(att.id),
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
                                node_id: Some(att.id),
                                severity: IssueSeverity::Error,
                                component_tag: format!("管口 {}", att.name),
                                title: "[SEC-25] 接管外伸长度为负".to_string(),
                                message: format!("接管外伸高度 {projection_mm:.1}mm 不允许为负值"),
                            });
                        }
                        if parent_di > 0.0 {
                            push_nozzle_drc3_if_needed(
                                &mut issues,
                                att.id,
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
                    node_id: None,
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
                node_id: None,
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

        // Fixed metal ladder safety requirements are controlled by the ladder's
        // selected edition. Empty fall-protection data on legacy files remains
        // visible as an incomplete design decision rather than being inferred.
        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                for att in &mc.attachments {
                    let AttachmentKind::Ladder {
                        start_elevation_mm,
                        end_elevation_mm,
                        width_mm,
                        is_spiral,
                        has_safety_cage,
                        has_fall_arrester,
                        intermediate_platform_elevations_mm,
                        ..
                    } = &att.kind
                    else {
                        continue;
                    };
                    if *is_spiral {
                        continue;
                    }
                    let standard = doc.effective_standard(att.id);
                    let span = (end_elevation_mm - start_elevation_mm).abs();
                    let modern = standard.contains("4053.1-2025");
                    let legacy = standard.contains("4053.1-2009");

                    let minimum_width = if legacy && span < 5_000.0 {
                        300.0
                    } else {
                        400.0
                    };
                    if (modern || legacy) && !(minimum_width..=600.0).contains(width_mm) {
                        issues.push(ValidationIssue {
                            node_id: Some(att.id),
                            severity: IssueSeverity::Error,
                            component_tag: att.name.clone(),
                            title: "钢直梯净宽超出标准范围".to_string(),
                            message: format!(
                                "梯宽 {width_mm:.0} mm，应为 {minimum_width:.0} mm 至 600 mm。"
                            ),
                        });
                    }

                    if modern {
                        let protected = *has_safety_cage || *has_fall_arrester;
                        let mut flight_levels = vec![*start_elevation_mm];
                        flight_levels.extend(
                            intermediate_platform_elevations_mm.iter().copied().filter(
                                |elevation| {
                                    elevation.is_finite()
                                        && *elevation > *start_elevation_mm
                                        && *elevation < *end_elevation_mm
                                },
                            ),
                        );
                        flight_levels.push(*end_elevation_mm);
                        flight_levels.sort_by(f64::total_cmp);
                        flight_levels.dedup();
                        let longest_flight = flight_levels
                            .windows(2)
                            .map(|pair| pair[1] - pair[0])
                            .fold(0.0_f64, f64::max);
                        let invalid_protection = (longest_flight > 3_000.0 && !protected)
                            || (longest_flight > 10_000.0 && !*has_fall_arrester)
                            || (longest_flight > 24_000.0 && *has_fall_arrester);
                        if invalid_protection {
                            issues.push(ValidationIssue {
                                node_id: Some(att.id),
                                severity: IssueSeverity::Error,
                                component_tag: att.name.clone(),
                                title: "直梯坠落保护或梯段长度不满足 GB 4053.1-2025".to_string(),
                                message: format!(
                                    "最长梯段高 {longest_flight:.0} mm。超过 3 m 应设置护笼或防坠器，超过 10 m 必须使用防坠器，且单个防坠器梯段不得超过 24 m。"
                                ),
                            });
                        }
                        let platform_elevations = intermediate_platform_elevations_mm;
                        let has_platform_between = platform_elevations.iter().any(|elevation| {
                            elevation.is_finite()
                                && *elevation > *start_elevation_mm
                                && *elevation < *end_elevation_mm
                        });
                        if span > 10_000.0 && !has_platform_between {
                            issues.push(ValidationIssue {
                                node_id: Some(att.id),
                                severity: IssueSeverity::Error,
                                component_tag: att.name.clone(),
                                title: "直梯超过 10 m 未设置梯间平台".to_string(),
                                message: "GB 4053.1-2025 要求攀登高度超过 10 m 时采用多梯段并设置梯间平台，请补充平台标高及梯段模型。".to_string(),
                            });
                        }
                        if platform_elevations.iter().any(|elevation| {
                            !elevation.is_finite()
                                || *elevation <= *start_elevation_mm
                                || *elevation >= *end_elevation_mm
                        }) {
                            issues.push(ValidationIssue {
                                node_id: Some(att.id),
                                severity: IssueSeverity::Error,
                                component_tag: att.name.clone(),
                                title: "梯间平台标高超出梯段范围".to_string(),
                                message: "每个梯间平台标高必须严格位于直梯起始标高与终止标高之间。"
                                    .to_string(),
                            });
                        }
                        let mut elevations = Vec::with_capacity(platform_elevations.len() + 2);
                        elevations.push(*start_elevation_mm);
                        elevations.extend(platform_elevations.iter().copied());
                        elevations.push(*end_elevation_mm);
                        elevations.sort_by(f64::total_cmp);
                        if *has_fall_arrester
                            && elevations
                                .windows(2)
                                .any(|pair| pair[1] - pair[0] > 24_000.0)
                        {
                            issues.push(ValidationIssue {
                                node_id: Some(att.id),
                                severity: IssueSeverity::Error,
                                component_tag: att.name.clone(),
                                title: "防坠器保护梯段超过 24 m".to_string(),
                                message: "GB 4053.1-2025 规定单个防坠器保护梯段高度不大于 24 m。"
                                    .to_string(),
                            });
                        }
                    } else if legacy {
                        if span > 3_000.0 && !*has_safety_cage {
                            issues.push(ValidationIssue {
                                node_id: Some(att.id),
                                severity: IssueSeverity::Warning,
                                component_tag: att.name.clone(),
                                title: "直梯护笼建议".to_string(),
                                message: format!("GB 4053.1-2009 建议梯段高度超过 3 m 时设置护笼，当前梯段为 {span:.0} mm。"),
                            });
                        }
                        let mut levels = vec![*start_elevation_mm];
                        levels.extend(intermediate_platform_elevations_mm.iter().copied().filter(
                            |level| {
                                level.is_finite()
                                    && *level > *start_elevation_mm
                                    && *level < *end_elevation_mm
                            },
                        ));
                        levels.push(*end_elevation_mm);
                        levels.sort_by(f64::total_cmp);
                        let longest_flight = levels
                            .windows(2)
                            .map(|pair| pair[1] - pair[0])
                            .fold(0.0_f64, f64::max);
                        if longest_flight > 15_000.0 {
                            issues.push(ValidationIssue {
                                node_id: Some(att.id),
                                severity: IssueSeverity::Error,
                                component_tag: att.name.clone(),
                                title: "单段直梯超过 GB 4053.1-2009 高度上限".to_string(),
                                message: format!("单段梯高 {span:.0} mm，不得超过 15 m。"),
                            });
                        }
                        if longest_flight > 7_000.0 && !*has_safety_cage {
                            issues.push(ValidationIssue {
                                node_id: Some(att.id),
                                severity: IssueSeverity::Error,
                                component_tag: att.name.clone(),
                                title: "直梯未按 GB 4053.1-2009 设置安全护笼".to_string(),
                                message: format!(
                                    "最长梯段高 {longest_flight:.0} mm，超过 7 m 时应设置安全护笼。"
                                ),
                            });
                        }
                    }
                }
            }
        }

        // [DRC-MAWP] 整机设备法兰与接管法兰在设计温度下的最大允许工作压力 (MAWP) 校核
        for item in crate::handbook::audit_document_flange_mawp(doc) {
            if !item.passed {
                issues.push(ValidationIssue {
                    node_id: Some(item.node_id),
                    severity: IssueSeverity::Error,
                    component_tag: format!("{} {}", item.kind_label, item.name),
                    title: "[DRC-MAWP] 法兰温度折减后最大允许工作压力不足".to_string(),
                    message: format!(
                        "{} {} ({} / {}) 在设计温度 {:.0}℃ 下允许 MAWP = {:.3} MPa < 设计压力 {:.3} MPa（差值 {:.3} MPa），请提高法兰压力等级或改选高温性能更高的法兰材料",
                        item.kind_label,
                        item.name,
                        item.rating_label,
                        item.material,
                        item.design_temp_c,
                        item.allowable_mawp_mpa,
                        item.design_pressure_mpa,
                        item.margin_mpa
                    ),
                });
            }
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
    if !mat.exact_match || mat.range_violation.is_some() {
        let reason = mat
            .range_violation
            .clone()
            .unwrap_or_else(|| format!("材料牌号「{}」未精确命中 GB/T 150.2 标准表", mc.material));
        issues.push(ValidationIssue {
            node_id: None,
            severity: IssueSeverity::Warning,
            component_tag: mc.name.clone(),
            title: "[SEC-08] 封头材料未命中标准表或超温超厚".to_string(),
            message: format!(
                "封头「{}」有效壁厚校核终止：{reason}（禁止静默回退默认材料）",
                mc.name
            ),
        });
        return;
    }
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
    let raw_denom = match calc {
        HeadThicknessCalc::Hemispherical => 4.0 * mat.sigma_t_mpa * phi - p,
        _ => 2.0 * mat.sigma_t_mpa * phi - 0.5 * p,
    };
    if !raw_denom.is_finite() || raw_denom <= 0.0 {
        issues.push(ValidationIssue {
            node_id: None,
            severity: IssueSeverity::Error,
            component_tag: mc.name.clone(),
            title: "[SEC-08] 封头设计压力超出强度公式适用极限".to_string(),
            message: format!(
                "设计压力 p={p:.3}MPa 使封头壁厚公式分母 ≤ 0（[σ]^t={:.1}MPa, φ={phi:.2}），公式无解，须另行设计",
                mat.sigma_t_mpa
            ),
        });
        return;
    }
    let delta_d = match calc {
        HeadThicknessCalc::Elliptical => (p * inner_diameter_mm) / raw_denom,
        HeadThicknessCalc::Hemispherical => (p * inner_diameter_mm) / raw_denom,
        HeadThicknessCalc::Torispherical {
            crown_radius_mm,
            knuckle_radius_mm,
        } => {
            let ri = crown_radius_mm.max(inner_diameter_mm * 0.5);
            let r_k = knuckle_radius_mm.max(1.0);
            let m = 0.25 * (3.0 + (ri / r_k).sqrt());
            (p * ri * m) / raw_denom
        }
        HeadThicknessCalc::SphericalCap { crown_radius_mm } => {
            let ri = crown_radius_mm.max(inner_diameter_mm * 0.5);
            (p * ri) / raw_denom
        }
    };
    if delta_e < delta_d {
        issues.push(ValidationIssue {
            node_id: None,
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
    att_id: NodeId,
    att_name: &str,
    dn_mm: f64,
    pn_mpa: f64,
    projection_mm: f64,
    shell_surface_ref: f64,
) {
    if pn_mpa > 0.0 && shell_surface_ref > 0.0 && dn_mm > 0.0 {
        let dem =
            nozzle_drc::nozzle_clearance_demand(dn_mm, pn_mpa, projection_mm, shell_surface_ref);
        if !dem.is_satisfied() {
            let l_safe = dem.recommended_projection_mm(shell_surface_ref);
            issues.push(ValidationIssue {
                node_id: Some(att_id),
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
                node_id: None,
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
                node_id: None,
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

fn validate_custom_part(
    issues: &mut Vec<ValidationIssue>,
    att: &pv_model::Attachment,
    shape: &pv_model::CustomPartShape,
    override_weight_kg: Option<f64>,
) {
    if let Some(w) = override_weight_kg
        && (!w.is_finite() || w < 0.0)
    {
        issues.push(ValidationIssue {
            node_id: None,
            severity: IssueSeverity::Error,
            component_tag: att.name.clone(),
            title: "[SEC-25] 自定义部件手填净重非法".to_string(),
            message: format!("自定义部件覆盖净重 {w:.2}kg 必须为非负有限数"),
        });
    }
    if override_weight_kg.is_none() && (!att.density_kg_m3.is_finite() || att.density_kg_m3 <= 0.0)
    {
        issues.push(ValidationIssue {
            node_id: None,
            severity: IssueSeverity::Error,
            component_tag: att.name.clone(),
            title: "[SEC-25] 自定义部件材料密度非法 (≤0)".to_string(),
            message: format!(
                "自定义部件未手填覆盖净重时，材料密度 {:.1} kg/m³ 必须大于 0",
                att.density_kg_m3
            ),
        });
    }
    match shape {
        pv_model::CustomPartShape::Box {
            length_mm,
            width_mm,
            height_mm,
        } => {
            if !length_mm.is_finite()
                || !width_mm.is_finite()
                || !height_mm.is_finite()
                || *length_mm <= 0.0
                || *width_mm <= 0.0
                || *height_mm <= 0.0
            {
                issues.push(ValidationIssue {
                    node_id: None,
                    severity: IssueSeverity::Error,
                    component_tag: att.name.clone(),
                    title: "[SEC-25] 自定义长方体尺寸非法 (≤0)".to_string(),
                    message: format!(
                        "自定义长方体长/宽/高 ({length_mm:.1}×{width_mm:.1}×{height_mm:.1}mm) 必须全部大于 0"
                    ),
                });
            }
        }
        pv_model::CustomPartShape::Cylinder {
            od_mm,
            id_mm,
            length_mm,
        } => {
            if !od_mm.is_finite()
                || !id_mm.is_finite()
                || !length_mm.is_finite()
                || *od_mm <= 0.0
                || *length_mm <= 0.0
                || *id_mm < 0.0
                || *id_mm >= *od_mm
            {
                issues.push(ValidationIssue {
                    node_id: None,
                    severity: IssueSeverity::Error,
                    component_tag: att.name.clone(),
                    title: "[SEC-25] 自定义圆柱/管尺寸非法".to_string(),
                    message: format!(
                        "自定义圆柱/管需满足外径 {od_mm:.1}mm > 0、长度 {length_mm:.1}mm > 0 且 0 ≤ 内径 {id_mm:.1}mm < 外径"
                    ),
                });
            }
        }
        pv_model::CustomPartShape::RevolvedProfile { profile_rz_mm } => {
            let bad_pt = profile_rz_mm
                .iter()
                .any(|p| !p[0].is_finite() || !p[1].is_finite() || p[0] < 0.0);
            if profile_rz_mm.len() < 2 || bad_pt {
                issues.push(ValidationIssue {
                    node_id: None,
                    severity: IssueSeverity::Error,
                    component_tag: att.name.clone(),
                    title: "[SEC-25] 自定义回转截面轮廓点非法".to_string(),
                    message: format!(
                        "回转截面至少需要 2 个有效 (r≥0, z) 轮廓点，当前共 {} 点",
                        profile_rz_mm.len()
                    ),
                });
            }
        }
        pv_model::CustomPartShape::ExternalMesh { mesh_path, scale } => {
            let extension = std::path::Path::new(mesh_path.trim())
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if mesh_path.trim().is_empty()
                || !scale.is_finite()
                || *scale <= 0.0
                || !matches!(extension.as_str(), "stl" | "obj" | "step" | "stp")
            {
                issues.push(ValidationIssue {
                    node_id: None,
                    severity: IssueSeverity::Error,
                    component_tag: att.name.clone(),
                    title: "[SEC-25] 自定义模型路径或缩放比例非法".to_string(),
                    message: format!(
                        "模型路径需为 STL、OBJ、STEP 或 STP 文件，且缩放比例 {scale:.3} 必须大于 0"
                    ),
                });
            }
        }
        pv_model::CustomPartShape::ImportedBrep {
            source_file,
            brep_record_json,
            scale,
            features,
        } => {
            let valid_record = serde_json::from_str::<serde_json::Value>(brep_record_json).is_ok();
            let valid_features = features.iter().all(|feature| match feature {
                pv_model::CustomPartFeature::CylindricalCut {
                    origin_mm,
                    radius_mm,
                    height_mm,
                } => {
                    origin_mm.iter().all(|value| value.is_finite())
                        && radius_mm.is_finite()
                        && *radius_mm > 0.0
                        && height_mm.is_finite()
                        && *height_mm > 0.0
                }
            });
            if source_file.trim().is_empty()
                || brep_record_json.is_empty()
                || !valid_record
                || !scale.is_finite()
                || *scale <= 0.0
                || !valid_features
            {
                issues.push(ValidationIssue {
                    node_id: None,
                    severity: IssueSeverity::Error,
                    component_tag: att.name.clone(),
                    title: "自定义 B-Rep 模型或特征参数非法".to_string(),
                    message: "需提供有效的 STEP 来源、B-Rep 记录、正缩放比例和有效特征参数"
                        .to_string(),
                });
            }
        }
    }
}

#[cfg(test)]
mod tests;
