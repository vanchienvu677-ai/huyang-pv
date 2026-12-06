//! 左侧元件树 4 级细粒度子零件展开清单（不改变模型节点结构）

use pv_model::{Attachment, AttachmentKind, MainComponent, MainComponentKind};

/// 高惠 PV 风格 4 级细粒度子零件展开清单（不改变模型节点结构，双击任意子件直达父级参数弹窗）
pub(super) fn attachment_sub_parts(att: &Attachment) -> Vec<(&'static str, String)> {
    match &att.kind {
        AttachmentKind::Nozzle {
            dn_mm,
            projection_mm,
            wall_thickness_mm,
            has_repad,
            pn_mpa,
            is_manhole,
            flange_spec,
            ..
        } => {
            let mut out = Vec::with_capacity(6);
            let pipe_lbl = if *is_manhole {
                "人孔筒节"
            } else {
                "接管"
            };
            let mut pipe_desc = format!(
                "Φ{dn_mm:.0}×{wall_thickness_mm:.1} H={projection_mm:.0} {}",
                att.material
            );
            if flange_spec.internal_projection_mm > 1.0 {
                pipe_desc.push_str(&format!(" L2={:.0}", flange_spec.internal_projection_mm));
            }
            out.push((pipe_lbl, pipe_desc));
            if *pn_mpa > 0.0 || flange_spec.is_class_series() || *is_manhole {
                let p_str = flange_spec.pressure_display(*pn_mpa);
                let fmat = flange_spec.effective_flange_material(&att.material);
                let mh_rec = if *is_manhole && !flange_spec.is_class_series() {
                    let std_f = (!flange_spec.manhole_standard.trim().is_empty())
                        .then_some(flange_spec.manhole_standard.as_str());
                    let face_f = if !flange_spec.manhole_facing.trim().is_empty() {
                        Some(flange_spec.manhole_facing.as_str())
                    } else if !flange_spec.facing.trim().is_empty() {
                        Some(flange_spec.facing.as_str())
                    } else {
                        None
                    };
                    pv_standards::StandardsCatalog::find_manhole_handhole_exact(
                        false,
                        std_f,
                        face_f,
                        dn_mm.round().max(100.0) as u32,
                        *pn_mpa,
                    )
                } else {
                    None
                };
                out.push((
                    "管法兰",
                    if let Some(m) = mh_rec {
                        format!("{} {p_str} {} {fmat}", m.standard, m.facing)
                    } else {
                        format!(
                            "{} {p_str} {} {fmat}",
                            flange_spec.short_standard_label(),
                            flange_spec.facing
                        )
                    },
                ));
                if flange_spec.has_effective_gasket_and_bolts(*is_manhole) {
                    let face_lbl = mh_rec.map_or(flange_spec.facing.as_str(), |m| m.facing);
                    out.push(("垫片", format!("DN{dn_mm:.0} {face_lbl} 密封垫")));
                    let bolt_info = if let Some(m) = mh_rec {
                        format!("{} ({p_str})", m.bolt_spec)
                    } else {
                        let std_enum = if flange_spec.standard.contains("20623A") {
                            pv_standards::FlangeStandard::Hgt20623A_2009
                        } else if flange_spec.standard.contains("20623B") {
                            pv_standards::FlangeStandard::Hgt20623B_2009
                        } else if flange_spec.standard.contains("20615") {
                            pv_standards::FlangeStandard::Hgt20615_2009
                        } else {
                            pv_standards::FlangeStandard::Hgt20592_2009
                        };
                        let ft_enum = if flange_spec.flange_type.contains("SO") {
                            pv_standards::FlangeType::SlipOn
                        } else if flange_spec.flange_type.contains("PL") {
                            pv_standards::FlangeType::PlateWeld
                        } else if flange_spec.flange_type.contains("LWN") {
                            pv_standards::FlangeType::LongWeldNeck
                        } else {
                            pv_standards::FlangeType::WeldNeck
                        };
                        pv_standards::StandardsCatalog::find_flange(
                            std_enum,
                            ft_enum,
                            flange_spec
                                .class_rating
                                .map(f64::from)
                                .unwrap_or(*pn_mpa * 10.0),
                            dn_mm.round(),
                        )
                        .map(|f| format!("×{} {} ({p_str})", f.bolt_count, f.bolt_spec))
                        .unwrap_or_else(|| format!("{p_str} 配对紧固件"))
                    };
                    out.push(("螺柱/螺母组", bolt_info));
                }
            }
            if flange_spec.has_effective_blind_flange(*is_manhole) {
                let p_str = flange_spec.pressure_display(*pn_mpa);
                let fmat = flange_spec.effective_flange_material(&att.material);
                out.push(("法兰盖(BL)", format!("DN{dn_mm:.0} {p_str} {fmat}")));
                if *is_manhole {
                    let dir = flange_spec.manhole_open_dir.trim();
                    let desc = if dir.is_empty() {
                        "回转/吊盖启闭机构".to_string()
                    } else {
                        format!("启闭机构 ({dir})")
                    };
                    out.push(("启闭机构", desc));
                }
            }
            if *has_repad {
                let rmat = flange_spec.effective_repad_material(&att.material);
                out.push(("补强圈", format!("NB/T 11025 DN{dn_mm:.0} {rmat}")));
            }
            if flange_spec.has_elbow {
                out.push((
                    "90°弯头",
                    format!(
                        "GB/T 12459 DN{dn_mm:.0}×{wall_thickness_mm:.1} {}",
                        att.material
                    ),
                ));
            }
            out
        }
        AttachmentKind::Saddle {
            center_height_mm,
            wrap_angle_deg,
            width_mm,
            spec,
            ..
        } => {
            let stype = if spec.saddle_type.trim().is_empty() {
                "BI"
            } else {
                spec.saddle_type.trim()
            };
            let end_lbl = if spec.is_sliding {
                "滑动端S"
            } else {
                "固定端F"
            };
            let web_lbl = if spec.web_on_left { "居左" } else { "居右" };
            let rmat = if spec.repad_material.trim().is_empty() {
                att.material.as_str()
            } else {
                spec.repad_material.trim()
            };
            vec![
                (
                    "垫板",
                    format!("{stype}型 包角>{:.0}° {rmat}", wrap_angle_deg + 12.0),
                ),
                (
                    "腹板",
                    format!("{web_lbl} H={center_height_mm:.0}mm {}", att.material),
                ),
                (
                    "筋板",
                    format!("包角{wrap_angle_deg:.0}° 肋板组 {}", att.material),
                ),
                (
                    "底板",
                    format!("{end_lbl} 宽{width_mm:.0}mm {}", att.material),
                ),
            ]
        }
        AttachmentKind::SupportLeg {
            count,
            leg_height_mm,
            section_size_mm,
            has_repad,
            ..
        } => {
            let mut out = vec![
                (
                    "型钢腿柱",
                    format!(
                        "×{count} H={leg_height_mm:.0} 规格{section_size_mm:.0} {}",
                        att.material
                    ),
                ),
                ("底板/盖板", format!("×{count} 地脚连接底板")),
            ];
            if *has_repad {
                out.push(("垫板", format!("×{count} 壳体补强垫板")));
            }
            out
        }
        AttachmentKind::BracketSupport {
            count,
            support_height_mm,
            base_width_mm,
            has_repad,
            ..
        } => {
            let mut out = vec![
                (
                    "支座本体",
                    format!("×{count} H={support_height_mm:.0} 底板宽{base_width_mm:.0}"),
                ),
                ("筋板/底板", format!("×{count} {}", att.material)),
            ];
            if *has_repad {
                out.push(("垫板", format!("×{count} 壳体补强垫板")));
            }
            out
        }
        AttachmentKind::SupportLug {
            count,
            slotted_hole,
            ..
        } => vec![
            ("耳座本体", format!("×{count} {}", att.material)),
            (
                "底板/地脚孔",
                if *slotted_hole {
                    "长圆孔防热胀".to_string()
                } else {
                    "标准圆孔".to_string()
                },
            ),
        ],
        AttachmentKind::TubeBundle {
            tube_od_mm,
            tube_wall_thickness_mm,
            pitch_mm,
            length_mm,
            baffle_count,
            tie_rod_count,
            ..
        } => {
            let wt =
                pv_model::effective_tube_wall_thickness_mm(*tube_od_mm, *tube_wall_thickness_mm);
            vec![
                (
                    "换热管组",
                    format!(
                        "Φ{tube_od_mm:.1}×{wt:.1} 管距{pitch_mm:.0} L={length_mm:.0} {}",
                        att.material
                    ),
                ),
                ("折流板组", format!("×{baffle_count} 块弓形折流板")),
                (
                    "拉杆/定距管",
                    format!("×{tie_rod_count} 组拉杆+定距管+螺母"),
                ),
            ]
        }
        AttachmentKind::Platform {
            width_mm,
            sweep_angle_deg,
            guardrail_height_mm,
            is_horizontal_vessel,
            ..
        } => {
            let bracket_count = ((sweep_angle_deg / 35.0).ceil() as u32).clamp(2, 16);
            let bracket_code = if *width_mm >= 1200.0 {
                "CTJ-15-1b"
            } else {
                "XTJ-10-2b"
            };
            vec![
                (
                    "平台格栅/花纹板",
                    format!(
                        "{} 宽 {width_mm:.0} mm",
                        if *is_horizontal_vessel {
                            "卧式钢格栅"
                        } else {
                            "扇形格栅板"
                        }
                    ),
                ),
                (
                    "托架组",
                    format!("×{bracket_count} 副 ({bracket_code} 托架梁+垫板+M16螺栓)"),
                ),
                (
                    "扶手/护栏",
                    format!("护栏高 {guardrail_height_mm:.0} mm + 踢脚板"),
                ),
            ]
        }
        AttachmentKind::Ladder {
            start_elevation_mm,
            end_elevation_mm,
            width_mm,
            has_safety_cage,
            ..
        } => {
            let climb_h = (end_elevation_mm - start_elevation_mm).abs().max(300.0);
            let rung_count = (climb_h / 300.0).ceil() as u32;
            let mut out = vec![
                (
                    "梯梁/边梁",
                    format!(
                        "×2 宽 {width_mm:.0} mm EL{start_elevation_mm:.0}~{end_elevation_mm:.0}"
                    ),
                ),
                ("踏棍组", format!("×{rung_count} 根 Φ20 踏棍 @300")),
            ];
            if *has_safety_cage {
                let hoop_count = ((climb_h - 2000.0).max(600.0) / 800.0).ceil() as u32 + 1;
                out.push((
                    "安全护笼",
                    format!("护笼箍×{hoop_count} + 竖杆×6 (HG/T 21543)"),
                ));
            }
            out.push((
                "固定支耳",
                format!(
                    "×{} 对壳体支撑耳",
                    ((climb_h / 2000.0).ceil() as u32).max(2)
                ),
            ));
            out
        }
        AttachmentKind::LevelGauge {
            dn_mm,
            center_distance_mm,
            pn_mpa,
            is_magnetic,
            ..
        } => vec![
            (
                "上/下引出管",
                format!("×2 DN{dn_mm:.0} PN{pn_mpa:.1} {}", att.material),
            ),
            (
                "液位计本体",
                format!(
                    "{} C={center_distance_mm:.0}mm",
                    if *is_magnetic {
                        "磁翻板"
                    } else {
                        "玻璃板"
                    }
                ),
            ),
        ],
        AttachmentKind::SafetyReliefDevice {
            device_kind,
            dn_mm,
            set_pressure_mpa,
            ..
        } => vec![
            ("进口接管/法兰", format!("DN{dn_mm:.0} {}", att.material)),
            (
                device_kind.label(),
                format!("整定 Pset={set_pressure_mpa:.2} MPa"),
            ),
        ],
        AttachmentKind::BreatherAndArrestor {
            dn_mm,
            has_flame_arrestor,
            ..
        } => {
            let mut out = vec![("呼吸阀本体", format!("DN{dn_mm:.0} {}", att.material))];
            if *has_flame_arrestor {
                out.push(("波纹板阻火器", format!("DN{dn_mm:.0} 防爆阻火盘")));
            }
            out
        }
        AttachmentKind::SphereColumns {
            count,
            column_od_mm,
            drop_height_mm,
        } => vec![
            (
                "赤道支柱钢管",
                format!(
                    "×{count} Φ{column_od_mm:.0} H={drop_height_mm:.0} {}",
                    att.material
                ),
            ),
            ("底板/地脚螺栓", format!("×{count} 柱脚底板与锚栓")),
            ("柱间拉杆", format!("×{count} 交叉防风抗震拉杆")),
        ],
        AttachmentKind::PreWeldClip {
            count,
            latitude_deg,
            clip_width_mm,
            clip_height_mm,
            azimuths_deg,
        } => vec![
            (
                "预焊支耳/卡子",
                format!(
                    "×{count} {clip_width_mm:.0}×{clip_height_mm:.0} {}",
                    att.material
                ),
            ),
            (
                "安装纬带",
                if azimuths_deg.is_empty() {
                    format!("纬度角 {latitude_deg:.1}° 周向均布")
                } else {
                    format!(
                        "纬度角 {latitude_deg:.1}° 方位 {}",
                        pv_model::format_azimuth_expression(azimuths_deg)
                    )
                },
            ),
        ],
        AttachmentKind::HelicalStrake {
            height_mm,
            pitch_mm,
            starts,
            width_mm,
            thickness_mm,
            ..
        } => vec![
            (
                "螺旋破风板条",
                format!(
                    "{starts}头 宽{width_mm:.0}×厚{thickness_mm:.0} {}",
                    att.material
                ),
            ),
            (
                "覆罩与螺距",
                format!("覆罩高 H={height_mm:.0} / 螺距 P={pitch_mm:.0}"),
            ),
        ],
        AttachmentKind::Handhole {
            dn_mm,
            pn_mpa,
            is_quick_open,
            ..
        } => vec![
            (
                "手孔筒节",
                format!("DN{dn_mm:.0} PN{pn_mpa:.1} {}", att.material),
            ),
            (
                "手孔盖/紧固件",
                if *is_quick_open {
                    "回转盖快开".to_string()
                } else {
                    "标准法兰盖".to_string()
                },
            ),
        ],
        AttachmentKind::SightGlass {
            glass_kind,
            dn_mm,
            pn_mpa,
            ..
        } => vec![
            (
                "视镜法兰/接管",
                format!("DN{dn_mm:.0} PN{pn_mpa:.1} {}", att.material),
            ),
            ("视镜玻璃组件", format!("{} 视窗", glass_kind.label())),
        ],
        AttachmentKind::ExternalJacketOrCoil {
            jacket_kind,
            jacket_length_mm,
            gap_or_pipe_dn_mm,
            ..
        } => vec![(
            jacket_kind.label(),
            format!("覆盖长 L={jacket_length_mm:.0} 规格{gap_or_pipe_dn_mm:.0}"),
        )],
        AttachmentKind::AgitatorAssembly {
            shaft_diameter_mm,
            shaft_length_mm,
            impeller_diameter_mm,
            impeller_stages,
            motor_power_kw,
            ..
        } => vec![
            ("驱动电机/机架", format!("{motor_power_kw:.1} kW 顶置驱动")),
            (
                "搅拌轴",
                format!(
                    "Φ{shaft_diameter_mm:.0}×L{shaft_length_mm:.0} {}",
                    att.material
                ),
            ),
            (
                "搅拌桨叶",
                format!("Φ{impeller_diameter_mm:.0} ×{impeller_stages} 层"),
            ),
        ],
        AttachmentKind::DrainAndVentSet {
            dn_mm,
            pn_mpa,
            has_siphon_or_elbow,
            ..
        } => {
            let mut out = vec![(
                "接管/法兰",
                format!("DN{dn_mm:.0} PN{pn_mpa:.1} {}", att.material),
            )];
            if *has_siphon_or_elbow {
                out.push(("90°弯头/虹吸管", format!("DN{dn_mm:.0} 引出管")));
            }
            out
        }
        AttachmentKind::InsulationSupportRing {
            ring_count,
            ring_spacing_mm,
            ring_width_mm,
            ring_thickness_mm,
            ..
        } => vec![
            (
                "保温支承圈组",
                format!("×{ring_count} 圈 间距{ring_spacing_mm:.0}mm"),
            ),
            (
                "环板截面",
                format!(
                    "{ring_width_mm:.0}×{ring_thickness_mm:.0} mm {}",
                    att.material
                ),
            ),
        ],
        AttachmentKind::StiffeningRing {
            height_mm,
            thickness_mm,
            section,
            ..
        } => {
            let spec = if !section.section_model.is_empty() {
                section.section_model.clone()
            } else {
                format!("{} {height_mm:.0}×{thickness_mm:.0}", section.profile_kind)
            };
            vec![("加强圈截面", format!("{spec} {}", att.material))]
        }
        AttachmentKind::NameplateAndGround {
            insulation_thickness_mm,
            has_ground_lug,
            ..
        } => {
            let mut out = vec![(
                "设备铭牌座",
                format!("210×140 外伸{:.0}mm", *insulation_thickness_mm + 45.0),
            )];
            if *has_ground_lug {
                out.push(("静电接地极", "M10 成套接地端子".to_string()));
            }
            out
        }
        AttachmentKind::NameplateBracket {
            plate_width_mm,
            plate_height_mm,
            insulation_thickness_mm,
            standoff_mm,
            ..
        } => {
            let standoff_text = if *standoff_mm > 0.0 {
                format!("{standoff_mm:.0}")
            } else {
                format!("自动{:.0}", insulation_thickness_mm + 40.0)
            };
            vec![
                (
                    "铭牌支架立板",
                    format!("{plate_width_mm:.0}×{plate_height_mm:.0} mm"),
                ),
                (
                    "支架外伸",
                    format!("{standoff_text}mm（保温 + 40 焊脚余量）"),
                ),
                (
                    "挂装铭牌片",
                    format!(
                        "{:.0}×{:.0}×δ{:.0} mm",
                        pv_model::NAMEPLATE_PLATE_WIDTH_MM,
                        pv_model::NAMEPLATE_PLATE_HEIGHT_MM,
                        pv_model::NAMEPLATE_PLATE_THICKNESS_MM
                    ),
                ),
            ]
        }
        AttachmentKind::GroundLug {
            count,
            effective_length_mm,
            plate_width_mm,
            plate_thickness_mm,
            bolt_spec,
            ..
        } => {
            vec![
                (
                    "接地板",
                    format!(
                        "{effective_length_mm:.0}×{plate_width_mm:.0}×δ{plate_thickness_mm:.0} mm ×{count} 处"
                    ),
                ),
                (
                    "接地螺栓副",
                    format!(
                        "{bolt_spec} 双孔 φ{:.0}",
                        pv_model::GROUND_LUG_BOLT_HOLE_DIA_MM
                    ),
                ),
            ]
        }
        _ => Vec::new(),
    }
}

/// 对标 GHPV 真实模型树：主构件子零件展开清单（裙座螺栓座/检查孔/引出管/排气管、设备法兰螺柱、管板孔群等）
pub(super) fn main_component_sub_parts(
    mc: &MainComponent,
    has_fasteners: bool,
) -> Vec<(&'static str, String)> {
    match &mc.kind {
        MainComponentKind::Skirt {
            top_diameter_mm,
            bottom_diameter_mm,
            thickness_mm,
            height_mm,
            base_ring_od_mm,
            anchor_bolt_count,
            anchor_bolt_size,
            anchor_bolt_circle_mm,
            ..
        } => {
            let mut out = vec![(
                "裙座筒体",
                format!(
                    "Φ{top_diameter_mm:.0}/{bottom_diameter_mm:.0}×{thickness_mm:.0} H={height_mm:.0} {}",
                    mc.material
                ),
            )];
            if *base_ring_od_mm > 1.0 || *anchor_bolt_count > 0 {
                out.push((
                    "螺栓座（基础环/筋板/盖板）",
                    format!("Do={base_ring_od_mm:.0} {anchor_bolt_count}-{anchor_bolt_size} BCD={anchor_bolt_circle_mm:.0}"),
                ));
            }
            out
        }
        MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            height_mm,
            bolt_count,
            facing,
            pn_mpa,
            flipped,
        } => {
            let mut out = vec![(
                "法兰本体",
                format!(
                    "Di={inner_diameter_mm:.0} Do={outer_diameter_mm:.0} H={height_mm:.0} PN{pn_mpa:.1} {facing} ({})",
                    if *flipped { "反向" } else { "正向" }
                ),
            )];
            if has_fasteners {
                out.push(("螺柱/螺母组", format!("×{bolt_count} 套配对紧固件")));
            }
            out
        }
        MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            tube_od_mm,
            tube_pitch_mm,
            hole_count,
        } => vec![
            (
                "管板锻件本体",
                format!("Φ{outer_diameter_mm:.0}×{thickness_mm:.0} {}", mc.material),
            ),
            (
                "换热管孔阵列",
                format!("{hole_count} 孔 Φ{tube_od_mm:.0} @ P={tube_pitch_mm:.0}"),
            ),
        ],
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            annular_ring_thickness_mm,
            ..
        } => vec![
            (
                "中幅板",
                format!("Φ{diameter_mm:.0}×{plate_thickness_mm:.0} {}", mc.material),
            ),
            (
                "边缘弓形板",
                format!("δ={annular_ring_thickness_mm:.0}mm 环形边缘板"),
            ),
        ],
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            rise_height_mm,
            ..
        } => vec![(
            "罐顶板组",
            format!(
                "Φ{diameter_mm:.0}×{thickness_mm:.0} 拱/锥高{rise_height_mm:.0} {}",
                mc.material
            ),
        )],
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            petal_bands,
        } => vec![(
            "球壳瓜瓣分带",
            format!(
                "Di={inner_diameter_mm:.0}×{thickness_mm:.0} 共{petal_bands}带 {}",
                mc.material
            ),
        )],
        _ => Vec::new(),
    }
}
