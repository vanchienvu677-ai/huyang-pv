//! 3D 制造可达性与规范间距体检四大专项规则实现

use super::*;

impl MfgAccessibilityEngine {
    /// ① 环/纵焊缝与开孔/补强圈最小净距检查（GB/T 150.4 / TSG 21）
    pub(super) fn check_weld_clearances(
        ctx: &AssemblyContext,
        findings: &mut Vec<AccessibilityFinding>,
    ) {
        for n in &ctx.nozzles {
            if !n.parent_is_shell_course || n.parent_len_mm <= 0.0 {
                continue;
            }
            let req = weld_avoidance_clearance_mm(n.shell_thk_mm, n.wall_thk_mm);
            let r_hole = (n.pipe_od_mm + 2.0) * 0.5;
            let r_pad = (n.repad_od_mm * 0.5).max(r_hole);

            // B 类环焊缝：距筒节起/止端面最近距离
            let d_axial = n.axial_in_parent.min(n.parent_len_mm - n.axial_in_parent);
            let gap_circ_hole = d_axial - r_hole;
            if gap_circ_hole < req {
                let sev = if gap_circ_hole < 0.0 {
                    AccessibilitySeverity::Error
                } else {
                    AccessibilitySeverity::Warning
                };
                findings.push(AccessibilityFinding {
                    category: AccessibilityCategory::WeldClearance,
                    severity: sev,
                    primary_node_id: n.node_id,
                    related_node_ids: vec![n.parent_id],
                    component_tag: n.name.clone(),
                    title: "开孔边缘距 B 类环焊缝净距不足".to_string(),
                    measured_clearance_mm: gap_circ_hole,
                    required_clearance_mm: req,
                    standard_clause: "GB/T 150.3-2024 6.1.2 / GB/T 150.4-2024 / TSG 21-2016"
                        .to_string(),
                    remediation: format!(
                        "建议沿筒体轴向移动至少 {:.0} mm 避开环焊缝（开孔边缘距环焊缝须 ≥{req:.0} mm）",
                        (req - gap_circ_hole).ceil()
                    ),
                });
            } else if n.has_repad {
                let gap_circ_pad = d_axial - r_pad;
                if gap_circ_pad < req {
                    findings.push(AccessibilityFinding {
                        category: AccessibilityCategory::WeldClearance,
                        severity: AccessibilitySeverity::Warning,
                        primary_node_id: n.node_id,
                        related_node_ids: vec![n.parent_id],
                        component_tag: n.name.clone(),
                        title: "补强圈焊趾距 B 类环焊缝净距不足或跨越焊缝".to_string(),
                        measured_clearance_mm: gap_circ_pad,
                        required_clearance_mm: req,
                        standard_clause: "GB/T 150.3-2024 6.1.2 / GB/T 150.4-2024".to_string(),
                        remediation: "优先轴向移位避开；若确需跨越环焊缝，须将覆焊区余高修磨平齐、两端各 100 mm 执行 100% RT/UT 并开 M10 信号检漏孔".to_string(),
                    });
                }
            }

            // A 类纵焊缝：按弧长校核开孔边缘及补强圈焊趾
            if let Some(&seam_deg) = ctx.course_seams.get(&n.parent_id) {
                let ang_gap = minimal_angle_gap_deg(n.angle_deg, seam_deg);
                let arc_d = arc_length_mm(ang_gap, n.shell_r_mid);
                let gap_long_hole = arc_d - r_hole;
                if gap_long_hole < req {
                    let sev = if gap_long_hole < 0.0 {
                        AccessibilitySeverity::Error
                    } else {
                        AccessibilitySeverity::Warning
                    };
                    findings.push(AccessibilityFinding {
                        category: AccessibilityCategory::WeldClearance,
                        severity: sev,
                        primary_node_id: n.node_id,
                        related_node_ids: vec![n.parent_id],
                        component_tag: n.name.clone(),
                        title: "开孔边缘距 A 类纵焊缝净距不足".to_string(),
                        measured_clearance_mm: gap_long_hole,
                        required_clearance_mm: req,
                        standard_clause: "GB/T 150.4-2024 / TSG 21-2016".to_string(),
                        remediation: format!(
                            "当前纵焊缝方位 {seam_deg:.0}° 与管口 {0:.0}° 弧长净距仅 {gap_long_hole:.1} mm，建议旋转管口方位或调整筒节纵缝排版角",
                            n.angle_deg
                        ),
                    });
                } else if n.has_repad {
                    let gap_long_pad = arc_d - r_pad;
                    if gap_long_pad < req {
                        findings.push(AccessibilityFinding {
                            category: AccessibilityCategory::WeldClearance,
                            severity: AccessibilitySeverity::Warning,
                            primary_node_id: n.node_id,
                            related_node_ids: vec![n.parent_id],
                            component_tag: n.name.clone(),
                            title: "补强圈焊趾距 A 类纵焊缝净距不足".to_string(),
                            measured_clearance_mm: gap_long_pad,
                            required_clearance_mm: req,
                            standard_clause: "GB/T 150.4-2024 / TSG 21-2016".to_string(),
                            remediation: format!(
                                "调整筒节纵焊缝方位（当前 {seam_deg:.0}°）避开补强圈，或对覆焊区域执行 100% RT/UT 与修磨平齐"
                            ),
                        });
                    }
                }
            }
        }
    }

    /// ② 法兰螺柱扳手操作空间体检（背面轴向 + 邻近法兰 + 加强圈/平台）
    pub(super) fn check_wrench_clearances(
        ctx: &AssemblyContext,
        findings: &mut Vec<AccessibilityFinding>,
    ) {
        // 2a. 法兰背面距壳体/补强圈轴向净空
        for n in &ctx.nozzles {
            if n.is_end_head_nozzle {
                continue;
            }
            if n.axial_clearance_avail_mm < n.axial_clearance_req_mm {
                let sev = if n.axial_clearance_avail_mm < 0.0 {
                    AccessibilitySeverity::Error
                } else {
                    AccessibilitySeverity::Warning
                };
                findings.push(AccessibilityFinding {
                    category: AccessibilityCategory::WrenchClearance,
                    severity: sev,
                    primary_node_id: n.node_id,
                    related_node_ids: vec![n.parent_id],
                    component_tag: n.name.clone(),
                    title: "法兰背面螺柱穿入/扳手操作空间不足".to_string(),
                    measured_clearance_mm: n.axial_clearance_avail_mm,
                    required_clearance_mm: n.axial_clearance_req_mm,
                    standard_clause: "HG/T 20592 / NB/T 47027-2012 装配净空".to_string(),
                    remediation: format!(
                        "受控于{}（M{}），建议将外伸高度由 {:.0} mm 增至 ≥{:.0} mm",
                        n.governing_constraint,
                        n.bolt_dia_mm,
                        n.projection_mm,
                        n.recommended_proj_mm
                    ),
                });
            }
        }

        // 2b. 相邻接管法兰盘 3D 外缘净距
        for i in 0..ctx.nozzles.len() {
            for j in (i + 1)..ctx.nozzles.len() {
                let a = &ctx.nozzles[i];
                let b = &ctx.nozzles[j];
                let r_sum = (a.flange_od_mm + b.flange_od_mm) * 0.5;
                let gap = a.face_pt.dist(b.face_pt) - r_sum;
                let req = a.radial_wrench_req_mm.max(b.radial_wrench_req_mm);
                if gap < req {
                    let sev = if gap < 0.0 {
                        AccessibilitySeverity::Error
                    } else {
                        AccessibilitySeverity::Warning
                    };
                    findings.push(AccessibilityFinding {
                        category: AccessibilityCategory::WrenchClearance,
                        severity: sev,
                        primary_node_id: a.node_id,
                        related_node_ids: vec![b.node_id],
                        component_tag: format!("{} / {}", a.name, b.name),
                        title: if gap < 0.0 {
                            "相邻接管法兰盘外缘实体碰撞".to_string()
                        } else {
                            "相邻接管法兰间扳手操作空间不足".to_string()
                        },
                        measured_clearance_mm: gap,
                        required_clearance_mm: req,
                        standard_clause: "HG/T 20583-2020 接管布置间距".to_string(),
                        remediation: format!(
                            "增大「{}」与「{}」的轴向间距或方位角差，确保法兰外缘净距 ≥{req:.0} mm",
                            a.name, b.name
                        ),
                    });
                }
            }
        }

        // 2c. 法兰与外侧加强圈、平台板面干涉/扳手空间检查
        for n in &ctx.nozzles {
            if n.is_end_head_nozzle {
                continue;
            }
            let r_f = n.flange_od_mm * 0.5;
            for ring in &ctx.rings {
                // 仅当法兰背面径向接近加强圈外缘才存在空间干涉
                if n.projection_mm - n.flange_thk_mm <= ring.outer_r + n.radial_wrench_req_mm {
                    let gap = (n.z_global - ring.z_global).abs() - r_f - ring.thickness_mm * 0.5;
                    if gap < n.radial_wrench_req_mm {
                        let sev = if gap < 0.0 {
                            AccessibilitySeverity::Error
                        } else {
                            AccessibilitySeverity::Warning
                        };
                        findings.push(AccessibilityFinding {
                            category: AccessibilityCategory::WrenchClearance,
                            severity: sev,
                            primary_node_id: n.node_id,
                            related_node_ids: vec![ring.node_id],
                            component_tag: n.name.clone(),
                            title: format!("法兰与加强圈「{}」净距不足", ring.name),
                            measured_clearance_mm: gap,
                            required_clearance_mm: n.radial_wrench_req_mm,
                            standard_clause: "GB/T 150.3 / HG/T 20583 加强圈避让".to_string(),
                            remediation: format!(
                                "将管口或加强圈「{}」轴向错开至少 {:.0} mm，或增大管口外伸越过加强圈",
                                ring.name,
                                (n.radial_wrench_req_mm - gap).ceil()
                            ),
                        });
                    }
                }
            }
            for plat in &ctx.platforms {
                if angle_in_arc(n.angle_deg, plat.start_deg, plat.sweep_deg, 15.0)
                    && n.projection_mm >= plat.inner_r
                    && n.projection_mm - n.flange_thk_mm <= plat.outer_r + n.radial_wrench_req_mm
                {
                    let gap = (n.z_global - plat.z_global).abs() - r_f;
                    if gap < n.radial_wrench_req_mm {
                        let sev = if gap < 0.0 {
                            AccessibilitySeverity::Error
                        } else {
                            AccessibilitySeverity::Warning
                        };
                        findings.push(AccessibilityFinding {
                            category: AccessibilityCategory::WrenchClearance,
                            severity: sev,
                            primary_node_id: n.node_id,
                            related_node_ids: vec![plat.node_id],
                            component_tag: n.name.clone(),
                            title: format!("法兰与平台「{}」操作板面净距不足", plat.name),
                            measured_clearance_mm: gap,
                            required_clearance_mm: n.radial_wrench_req_mm,
                            standard_clause: "HG/T 21543-2009 / GB 4053.3-2025".to_string(),
                            remediation: format!(
                                "调整平台「{}」标高或管口轴向位置，留足 ≥{:.0} mm 螺柱拆装净空",
                                plat.name, n.radial_wrench_req_mm
                            ),
                        });
                    }
                }
            }
        }
    }

    /// ③ 人孔旋转开盖包络干涉体检（HG/T 21514~21527）
    pub(super) fn check_manhole_swing_envelopes(
        ctx: &AssemblyContext,
        findings: &mut Vec<AccessibilityFinding>,
    ) {
        for mh in ctx.nozzles.iter().filter(|n| n.is_manhole_or_quick) {
            // 回转盖绕铰链销开启 120°~180° 扫掠半径 ≈ 法兰外径 + 80 mm 铰链臂偏置
            let swing_r = mh.flange_od_mm + 80.0;
            let req = MIN_MANHOLE_SWING_CLEARANCE_MM;
            let r_env_min = (mh.projection_mm - mh.flange_thk_mm - 40.0).max(mh.shell_r_out);
            let r_env_max = mh.projection_mm + mh.flange_od_mm * 0.65;

            // 3a. 撞相邻接管/法兰
            for other in &ctx.nozzles {
                if other.node_id == mh.node_id {
                    continue;
                }
                let radial_overlap = other.projection_mm + other.flange_thk_mm >= r_env_min
                    && other.shell_r_out <= r_env_max;
                if !radial_overlap {
                    continue;
                }
                let dz = (other.z_global - mh.z_global).abs();
                let ang_gap = minimal_angle_gap_deg(mh.angle_deg, other.angle_deg);
                let tangent_d = arc_length_mm(ang_gap, mh.projection_mm);
                let dist_in_plane = dz.hypot(tangent_d);
                let gap = dist_in_plane - swing_r - other.flange_od_mm * 0.5;
                if gap < req {
                    let sev = if gap < 0.0 {
                        AccessibilitySeverity::Error
                    } else {
                        AccessibilitySeverity::Warning
                    };
                    findings.push(AccessibilityFinding {
                        category: AccessibilityCategory::ManholeSwingEnvelope,
                        severity: sev,
                        primary_node_id: mh.node_id,
                        related_node_ids: vec![other.node_id],
                        component_tag: mh.name.clone(),
                        title: format!("人孔开盖旋转包络与管口「{}」干涉", other.name),
                        measured_clearance_mm: gap,
                        required_clearance_mm: req,
                        standard_clause: "HG/T 21514-2014 人孔回转开盖检修空间".to_string(),
                        remediation: format!(
                            "人孔「{}」开盖扫掠半径 {swing_r:.0} mm 侵入管口「{}」包络，建议拉开间距 ≥{:.0} mm 或反向布置铰链开启侧",
                            mh.name,
                            other.name,
                            (req - gap).ceil()
                        ),
                    });
                }
            }

            // 3b. 撞直梯/护笼
            for lad in &ctx.ladders {
                let z_overlap =
                    mh.z_global + swing_r >= lad.z_min && mh.z_global - swing_r <= lad.z_max;
                if !z_overlap || r_env_min > lad.outer_r {
                    continue;
                }
                let ang_gap = minimal_angle_gap_deg(mh.angle_deg, lad.angle_deg);
                let tangent_d = arc_length_mm(ang_gap, mh.projection_mm);
                let gap = tangent_d - swing_r - lad.half_width_mm;
                if gap < req {
                    let sev = if gap < 0.0 {
                        AccessibilitySeverity::Error
                    } else {
                        AccessibilitySeverity::Warning
                    };
                    findings.push(AccessibilityFinding {
                        category: AccessibilityCategory::ManholeSwingEnvelope,
                        severity: sev,
                        primary_node_id: mh.node_id,
                        related_node_ids: vec![lad.node_id],
                        component_tag: mh.name.clone(),
                        title: format!("人孔开盖包络与梯子「{}」干涉", lad.name),
                        measured_clearance_mm: gap,
                        required_clearance_mm: req,
                        standard_clause: "HG/T 21514-2014 / GB 4053.1-2025".to_string(),
                        remediation: format!(
                            "调整人孔「{}」或梯子「{}」方位角，确保人孔回转盖开启时距梯框/护笼净距 ≥{req:.0} mm",
                            mh.name, lad.name
                        ),
                    });
                }
            }

            // 3c. 撞平台护栏/立柱
            for plat in &ctx.platforms {
                let in_guard_z =
                    mh.z_global >= plat.z_global && mh.z_global <= plat.z_global + plat.guardrail_h;
                if in_guard_z && angle_in_arc(mh.angle_deg, plat.start_deg, plat.sweep_deg, 10.0) {
                    // 人孔外伸面靠近平台外侧护栏立柱时，开盖向外摆动将撞击护栏
                    let gap = plat.outer_r - r_env_max;
                    if gap < req {
                        let sev = if gap < 0.0 {
                            AccessibilitySeverity::Error
                        } else {
                            AccessibilitySeverity::Warning
                        };
                        findings.push(AccessibilityFinding {
                            category: AccessibilityCategory::ManholeSwingEnvelope,
                            severity: sev,
                            primary_node_id: mh.node_id,
                            related_node_ids: vec![plat.node_id],
                            component_tag: mh.name.clone(),
                            title: format!("人孔开盖包络撞击平台「{}」护栏/立柱", plat.name),
                            measured_clearance_mm: gap,
                            required_clearance_mm: req,
                            standard_clause: "HG/T 21543-2009 / GB 4053.3-2025".to_string(),
                            remediation: format!(
                                "加宽平台「{}」或局部外扩操作台至少 {:.0} mm，确保人孔盖在护栏内侧完全打开",
                                plat.name,
                                (req - gap).ceil()
                            ),
                        });
                    }
                }
            }

            // 3d. 撞支座（鞍座/耳座/支腿）
            for sup in &ctx.supports {
                let z_gap = if mh.z_global < sup.z_min {
                    sup.z_min - mh.z_global
                } else if mh.z_global > sup.z_max {
                    mh.z_global - sup.z_max
                } else {
                    0.0
                };
                let ang_gap = (minimal_angle_gap_deg(mh.angle_deg, sup.angle_deg)
                    - sup.half_angle_deg)
                    .max(0.0);
                let tang_gap = arc_length_mm(ang_gap, mh.shell_r_out);
                let gap = z_gap.hypot(tang_gap) - swing_r;
                if gap < req && r_env_min <= sup.outer_r {
                    let sev = if gap < 0.0 {
                        AccessibilitySeverity::Error
                    } else {
                        AccessibilitySeverity::Warning
                    };
                    findings.push(AccessibilityFinding {
                        category: AccessibilityCategory::ManholeSwingEnvelope,
                        severity: sev,
                        primary_node_id: mh.node_id,
                        related_node_ids: vec![sup.node_id],
                        component_tag: mh.name.clone(),
                        title: format!("人孔开盖包络与支座「{}」干涉", sup.name),
                        measured_clearance_mm: gap,
                        required_clearance_mm: req,
                        standard_clause: "HG/T 21514-2014 / NB/T 47065".to_string(),
                        remediation: format!(
                            "调整人孔「{}」轴向位置或方位角，避开支座「{}」腹板/支腿区域",
                            mh.name, sup.name
                        ),
                    });
                }
            }
        }
    }

    /// ④ 吊耳起吊钢丝绳包角、上部构件避让与重心/底口稳定性体检（HG/T 21574-2018）
    pub(super) fn check_lifting_slings(
        ctx: &AssemblyContext,
        findings: &mut Vec<AccessibilityFinding>,
    ) {
        for lug in &ctx.lugs {
            // 4a. 吊索与铅垂线夹角限值校核
            if lug.sling_angle_deg > MAX_SLING_ANGLE_DEG {
                findings.push(AccessibilityFinding {
                    category: AccessibilityCategory::LiftingSlingClearance,
                    severity: AccessibilitySeverity::Error,
                    primary_node_id: lug.node_id,
                    related_node_ids: Vec::new(),
                    component_tag: lug.name.clone(),
                    title: "吊索与铅垂线夹角超出 HG/T 21574 适用上限".to_string(),
                    measured_clearance_mm: lug.sling_angle_deg,
                    required_clearance_mm: MAX_SLING_ANGLE_DEG,
                    standard_clause: "HG/T 21574-2018 吊装受力工况".to_string(),
                    remediation: "增大吊索长度或配置吊装平衡梁，将吊索倾角控制在 ≤45°（严禁 >60°）"
                        .to_string(),
                });
            } else if lug.sling_angle_deg > WARN_SLING_ANGLE_DEG {
                findings.push(AccessibilityFinding {
                    category: AccessibilityCategory::LiftingSlingClearance,
                    severity: AccessibilitySeverity::Warning,
                    primary_node_id: lug.node_id,
                    related_node_ids: Vec::new(),
                    component_tag: lug.name.clone(),
                    title: "吊索与铅垂线夹角偏大（>45°）".to_string(),
                    measured_clearance_mm: lug.sling_angle_deg,
                    required_clearance_mm: WARN_SLING_ANGLE_DEG,
                    standard_clause: "HG/T 21574-2018 吊装工程实践".to_string(),
                    remediation: "建议加长钢丝绳或加设平衡梁，降低水平分力与壳体局部弯矩"
                        .to_string(),
                });
            }

            // 4b. 尾耳翻转底口避让检查
            if lug.lug_kind == LiftingLugKind::TailLug {
                for n in &ctx.nozzles {
                    if n.z_global <= lug.z_global + 300.0 {
                        let ang_gap = minimal_angle_gap_deg(lug.start_angle_deg, n.angle_deg);
                        let dist = (n.z_global - lug.z_global)
                            .abs()
                            .hypot(arc_length_mm(ang_gap, n.shell_r_out))
                            - n.flange_od_mm * 0.5;
                        if dist < MIN_TAIL_LUG_BOTTOM_NOZZLE_CLEARANCE_MM {
                            let sev = if dist < 0.0 {
                                AccessibilitySeverity::Error
                            } else {
                                AccessibilitySeverity::Warning
                            };
                            findings.push(AccessibilityFinding {
                                category: AccessibilityCategory::LiftingSlingClearance,
                                severity: sev,
                                primary_node_id: lug.node_id,
                                related_node_ids: vec![n.node_id],
                                component_tag: lug.name.clone(),
                                title: format!("尾耳翻转区与底口管口「{}」避让不足", n.name),
                                measured_clearance_mm: dist,
                                required_clearance_mm: MIN_TAIL_LUG_BOTTOM_NOZZLE_CLEARANCE_MM,
                                standard_clause: "HG/T 21574-2018 尾耳翻转吊装避让".to_string(),
                                remediation: format!(
                                    "调整尾耳方位或底口「{}」朝向，保持翻转吊装净距 ≥{:.0} mm",
                                    n.name, MIN_TAIL_LUG_BOTTOM_NOZZLE_CLEARANCE_MM
                                ),
                            });
                        }
                    }
                }
                continue;
            }

            // 4c. 立式设备主吊耳重心稳定性：吊点必须高于整机重心
            if ctx.orientation == Orientation::Vertical && ctx.total_len_mm > 100.0 {
                let margin = lug.z_global - ctx.cg_z_mm;
                if margin <= 0.0 {
                    findings.push(AccessibilityFinding {
                        category: AccessibilityCategory::LiftingSlingClearance,
                        severity: AccessibilitySeverity::Error,
                        primary_node_id: lug.node_id,
                        related_node_ids: Vec::new(),
                        component_tag: lug.name.clone(),
                        title: "立式主吊耳安装高度低于设备重心（存在倾覆倒立风险）".to_string(),
                        measured_clearance_mm: margin,
                        required_clearance_mm: 200.0,
                        standard_clause: "HG/T 21574-2018 吊装稳定性要求".to_string(),
                        remediation: format!(
                            "当前吊耳高度 {:.0} mm ≤ 估算重心 {:.0} mm，须将主吊耳上移至重心上方 ≥200 mm 处",
                            lug.z_global, ctx.cg_z_mm
                        ),
                    });
                }
            }

            // 4d. 钢丝绳向上汇聚射线与上部接管法兰 / 梯子护笼干涉检查
            let eff_angle = if lug.sling_angle_deg > 1.0 {
                lug.sling_angle_deg.min(75.0)
            } else {
                30.0
            };
            let tan_a = eff_angle.to_radians().tan().max(0.15);
            let hook_dz = (lug.lug_r / tan_a).clamp(500.0, 8000.0);

            for i in 0..lug.count {
                let ang = (lug.start_angle_deg + 360.0 * f64::from(i) / f64::from(lug.count))
                    .rem_euclid(360.0);
                let (p_lug, p_hook) = if ctx.orientation == Orientation::Vertical {
                    (
                        Pt3::from_cyl(lug.lug_r, ang, lug.z_global),
                        Pt3 {
                            x: 0.0,
                            y: 0.0,
                            z: lug.z_global + hook_dz,
                        },
                    )
                } else {
                    // 卧式容器沿正上方（0° / +X 方向）汇聚至吊钩
                    let p0 = Pt3::from_cyl(lug.lug_r, ang, lug.z_global);
                    let ph = Pt3 {
                        x: ctx.max_shell_r_out + hook_dz,
                        y: 0.0,
                        z: ctx.cg_z_mm,
                    };
                    (p0, ph)
                };

                // 检查沿钢丝绳路径碰撞接管法兰与管体（覆盖壳外壁根部、中段管身与法兰盘外缘）
                for n in &ctx.nozzles {
                    let is_above = if ctx.orientation == Orientation::Vertical {
                        n.z_global > lug.z_global + 10.0 && n.z_global <= p_hook.z + n.flange_od_mm
                    } else {
                        n.face_pt.x > p_lug.x - n.flange_od_mm * 0.5
                    };
                    if !is_above {
                        continue;
                    }
                    let d_face =
                        point_to_segment_distance(n.face_pt, p_lug, p_hook) - n.flange_od_mm * 0.5;
                    let r_root = n.shell_r_out;
                    let r_mid = (n.shell_r_out + n.projection_mm) * 0.5;
                    let p_root = Pt3::from_cyl(r_root, n.angle_deg, n.z_global);
                    let p_mid = Pt3::from_cyl(r_mid, n.angle_deg, n.z_global);
                    let d_body = point_to_segment_distance(p_root, p_lug, p_hook)
                        .min(point_to_segment_distance(p_mid, p_lug, p_hook))
                        - n.pipe_od_mm * 0.5;
                    let gap = d_face.min(d_body);
                    if gap < MIN_SLING_CLEARANCE_MM {
                        let sev = if gap < 0.0 {
                            AccessibilitySeverity::Error
                        } else {
                            AccessibilitySeverity::Warning
                        };
                        findings.push(AccessibilityFinding {
                            category: AccessibilityCategory::LiftingSlingClearance,
                            severity: sev,
                            primary_node_id: lug.node_id,
                            related_node_ids: vec![n.node_id],
                            component_tag: lug.name.clone(),
                            title: format!("起吊钢丝绳包角与管口「{}」法兰干涉", n.name),
                            measured_clearance_mm: gap,
                            required_clearance_mm: MIN_SLING_CLEARANCE_MM,
                            standard_clause: "HG/T 21574-2018 吊装钢丝绳避让".to_string(),
                            remediation: format!(
                                "吊索（包角 {eff_angle:.0}°）与管口「{}」法兰净距仅 {gap:.1} mm，建议加装平衡梁、旋转吊耳方位或减小吊索倾角",
                                n.name
                            ),
                        });
                    }
                }

                // 检查立式钢丝绳与梯子护笼碰撞
                if ctx.orientation == Orientation::Vertical {
                    for lad in &ctx.ladders {
                        if lad.z_max <= lug.z_global {
                            continue;
                        }
                        let z_sample =
                            ((lug.z_global + lad.z_max) * 0.5).clamp(lad.z_min, lad.z_max);
                        let p_lad = Pt3::from_cyl(lad.outer_r, lad.angle_deg, z_sample);
                        let d = point_to_segment_distance(p_lad, p_lug, p_hook);
                        let gap = d - lad.half_width_mm;
                        if gap < MIN_SLING_CLEARANCE_MM {
                            let sev = if gap < 0.0 {
                                AccessibilitySeverity::Error
                            } else {
                                AccessibilitySeverity::Warning
                            };
                            findings.push(AccessibilityFinding {
                                category: AccessibilityCategory::LiftingSlingClearance,
                                severity: sev,
                                primary_node_id: lug.node_id,
                                related_node_ids: vec![lad.node_id],
                                component_tag: lug.name.clone(),
                                title: format!(
                                    "起吊钢丝绳与梯子{}「{}」干涉",
                                    if lad.has_cage { "护笼" } else { "框体" },
                                    lad.name
                                ),
                                measured_clearance_mm: gap,
                                required_clearance_mm: MIN_SLING_CLEARANCE_MM,
                                standard_clause: "HG/T 21574-2018 / GB 4053.1-2025".to_string(),
                                remediation: format!(
                                    "将吊耳与梯子「{}」错开方位角，或使用吊装横梁避免钢丝绳压损护笼",
                                    lad.name
                                ),
                            });
                        }
                    }
                }
            }
        }
    }
}

/// 判断目标方位角是否落入 `[start_deg, start_deg + sweep_deg]` 圆弧区间（含两端裕量 `pad_deg`）
fn angle_in_arc(target_deg: f64, start_deg: f64, sweep_deg: f64, pad_deg: f64) -> bool {
    if sweep_deg + 2.0 * pad_deg >= 360.0 {
        return true;
    }
    let rel = (target_deg - (start_deg - pad_deg)).rem_euclid(360.0);
    rel <= sweep_deg + 2.0 * pad_deg
}
