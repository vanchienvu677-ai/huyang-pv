//! 12 列化工设备管口方位表、接管规格格式化与国家/行业标准技术要求排版

use crate::dto::ExportTechSummary;
use crate::dxf::DrawingLanguage;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_calc::build_document_lining_card;
use pv_model::{
    AttachmentKind, LiningKind, MainComponentKind, PvDocument, SightGlassKind, TowerInternalKind,
};
use pv_standards::{PipeSeries, find_steel_pipe};

/// - 若模型中显式定义了有效壁厚（`wall_thickness_mm > 0.1`），则以显式壁厚为准。
pub fn format_pipe_spec(dn_mm: f64, wall_thickness_mm: f64, is_class_series: bool) -> String {
    let dn_u32 = dn_mm.round() as u32;
    let series = if is_class_series {
        PipeSeries::SeriesA
    } else {
        PipeSeries::SeriesB
    };

    // 优先判定大通径人孔/卷制接管，避免底层 find_steel_pipe 的 min_by_key 贪心兜底导致分支不可达
    let (od, default_thk) = if dn_u32 >= 500 {
        let od = match dn_u32 {
            500 => 530.0,
            600 => 630.0,
            _ => dn_mm + 30.0,
        };
        (od, 8.0)
    } else if let Some(rec) = find_steel_pipe(dn_u32, series) {
        (rec.od_mm, rec.nominal_wall_mm)
    } else {
        (dn_mm + 8.0, 4.0)
    };

    let thk = if wall_thickness_mm > 0.1 {
        wall_thickness_mm
    } else {
        default_thk
    };

    if (thk.fract()).abs() < 1e-3 {
        format!("Φ{od:.0}×{thk:.0}")
    } else {
        format!("Φ{od:.0}×{thk:.1}")
    }
}

/// 工业级标准 12 列管口方位表行记录
#[derive(Debug, Clone, PartialEq)]
pub struct NozzleTableRow {
    pub tag: String,
    pub dn_mm: f64,
    pub pn_str: String,
    pub conn_std: String,
    pub flange_type: String,
    pub face: String,
    pub pipe_spec: String,
    pub material: String,
    pub purpose: String,
    pub proj_mm: f64,
    pub elev_mm: f64,
    pub angle_deg: f64,
}

/// 绘制 12 列化工管口方位表并返回下边界坐标 `bot_y`
#[allow(clippy::too_many_arguments)]
pub fn draw_nozzle_table(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    x: f64,
    top_y: f64,
    w: f64,
    scale: f64,
    text_h: f64,
    lang: DrawingLanguage,
) -> f64 {
    let mut nozzles: Vec<NozzleTableRow> = Vec::new();

    for ap in &doc.assemblies {
        let mut cursor_mm = 0.0_f64;
        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
            let prev_mc = mc_idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev_mc, mc);
            let advance = mc.kind.axial_advance_mm();
            let seg_cursor_mm = if nested_in_skirt {
                cursor_mm - advance
            } else {
                cursor_mm
            };
            if !nested_in_skirt {
                cursor_mm += advance;
            }

            for att in &mc.attachments {
                match &att.kind {
                    AttachmentKind::Nozzle {
                        dn_mm,
                        pn_mpa,
                        projection_mm,
                        wall_thickness_mm,
                        axial_offset_mm,
                        angle_deg,
                        is_manhole,
                        flange_spec,
                        ..
                    } => {
                        let elev_mm = seg_cursor_mm + *axial_offset_mm;
                        let (pn_str, conn_std, flange_type, face) = if *is_manhole {
                            (
                                flange_spec.pressure_display(*pn_mpa),
                                "HG/T21515".to_string(),
                                if flange_spec.flange_type.trim().is_empty() {
                                    "WN".to_string()
                                } else {
                                    flange_spec.flange_type.trim().to_string()
                                },
                                if flange_spec.facing.trim().is_empty() {
                                    "RF".to_string()
                                } else {
                                    flange_spec.facing.trim().to_string()
                                },
                            )
                        } else if *pn_mpa > 0.0 || flange_spec.is_class_series() {
                            let std_label = if flange_spec.standard.contains("20623A") {
                                "HG/T20623A"
                            } else if flange_spec.standard.contains("20623B") {
                                "HG/T20623B"
                            } else if flange_spec.standard.contains("20615") {
                                "HG/T20615"
                            } else if flange_spec.standard.contains("20592") {
                                "HG/T20592"
                            } else if !flange_spec.standard.trim().is_empty() {
                                flange_spec.standard.trim()
                            } else {
                                "HG/T20592"
                            };
                            (
                                flange_spec.pressure_display(*pn_mpa),
                                std_label.to_string(),
                                if flange_spec.flange_type.trim().is_empty() {
                                    "WN".to_string()
                                } else {
                                    flange_spec.flange_type.trim().to_string()
                                },
                                if flange_spec.facing.trim().is_empty() {
                                    "RF".to_string()
                                } else {
                                    flange_spec.facing.trim().to_string()
                                },
                            )
                        } else {
                            (
                                lang.pick("常压", "ATM").to_string(),
                                lang.pick("无焊法兰", "None").to_string(),
                                "-".to_string(),
                                "-".to_string(),
                            )
                        };

                        let pipe_spec = format_pipe_spec(
                            *dn_mm,
                            *wall_thickness_mm,
                            flange_spec.is_class_series(),
                        );
                        let material = {
                            let eff = flange_spec.effective_flange_material(&mc.material);
                            if !eff.trim().is_empty() {
                                eff.trim().to_string()
                            } else if !att.material.trim().is_empty() {
                                att.material.trim().to_string()
                            } else if !mc.material.trim().is_empty() {
                                mc.material.trim().to_string()
                            } else {
                                "Q345R".to_string()
                            }
                        };

                        let mut purpose = if !flange_spec.service_purpose.trim().is_empty() {
                            flange_spec.service_purpose.trim().to_string()
                        } else if *is_manhole {
                            lang.pick("人孔", "Manhole").to_string()
                        } else {
                            lang.pick("工艺管口", "Process Nozzle").to_string()
                        };
                        if flange_spec.has_blind_flange {
                            purpose.push_str("+BL");
                        }
                        if flange_spec.has_elbow {
                            if flange_spec.elbow_radius_kind.eq_ignore_ascii_case("SR") {
                                purpose.push_str(&lang.pick("+90°SR弯头", "+90°SR Elbow"));
                            } else {
                                purpose.push_str(&lang.pick("+90°LR弯头", "+90°LR Elbow"));
                            }
                        }
                        if flange_spec.reinforce_type.trim() == "整体锻管" {
                            purpose.push_str(&lang.pick("(锻管)", "(Forged)"));
                        }
                        if (flange_spec.tilt_angle_deg - 90.0).abs() > 0.5 {
                            purpose.push_str(&format!("(α={:.0}°)", flange_spec.tilt_angle_deg));
                        }
                        if *is_manhole && !flange_spec.manhole_open_dir.trim().is_empty() {
                            purpose.push_str(&format!("({})", flange_spec.manhole_open_dir.trim()));
                        }
                        if flange_spec.internal_projection_mm > 1.0 {
                            purpose.push_str(&format!(
                                "(内伸{:.0})",
                                flange_spec.internal_projection_mm
                            ));
                        }
                        if flange_spec.eccentricity_mm.abs() > 1.0 {
                            purpose.push_str(&format!("(偏心{:.0})", flange_spec.eccentricity_mm));
                        }

                        nozzles.push(NozzleTableRow {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pn_str,
                            conn_std,
                            flange_type,
                            face,
                            pipe_spec,
                            material,
                            purpose,
                            proj_mm: *projection_mm,
                            elev_mm,
                            angle_deg: *angle_deg,
                        });
                    }
                    AttachmentKind::Handhole {
                        dn_mm,
                        pn_mpa,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        ..
                    } => {
                        let elev_mm = seg_cursor_mm + *axial_offset_mm;
                        let material = if !att.material.trim().is_empty() {
                            att.material.trim().to_string()
                        } else if !mc.material.trim().is_empty() {
                            mc.material.trim().to_string()
                        } else {
                            "Q345R".to_string()
                        };
                        nozzles.push(NozzleTableRow {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pn_str: if *pn_mpa > 0.0 {
                                format!("{pn_mpa:.1}")
                            } else {
                                lang.pick("常压", "ATM").to_string()
                            },
                            conn_std: "HG/T21528".to_string(),
                            flange_type: "SO".to_string(),
                            face: "RF".to_string(),
                            pipe_spec: format_pipe_spec(*dn_mm, 0.0, false),
                            material,
                            purpose: lang.pick("手孔", "Handhole").to_string(),
                            proj_mm: *projection_mm,
                            elev_mm,
                            angle_deg: *angle_deg,
                        });
                    }
                    AttachmentKind::LevelGauge {
                        dn_mm,
                        pn_mpa,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        ..
                    } => {
                        let elev_mm = seg_cursor_mm + *axial_offset_mm;
                        let material = if !att.material.trim().is_empty() {
                            att.material.trim().to_string()
                        } else if !mc.material.trim().is_empty() {
                            mc.material.trim().to_string()
                        } else {
                            "S30408".to_string()
                        };
                        nozzles.push(NozzleTableRow {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pn_str: if *pn_mpa > 0.0 {
                                format!("{pn_mpa:.1}")
                            } else {
                                "1.6".to_string()
                            },
                            conn_std: "HG/T20592".to_string(),
                            flange_type: "WN".to_string(),
                            face: "RF".to_string(),
                            pipe_spec: format_pipe_spec(*dn_mm, 0.0, false),
                            material,
                            purpose: lang.pick("液位计口", "Level Gauge").to_string(),
                            proj_mm: *projection_mm,
                            elev_mm,
                            angle_deg: *angle_deg,
                        });
                    }
                    AttachmentKind::DrainAndVentSet {
                        dn_mm,
                        pn_mpa,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        ..
                    } => {
                        let elev_mm = seg_cursor_mm + *axial_offset_mm;
                        let material = if !att.material.trim().is_empty() {
                            att.material.trim().to_string()
                        } else if !mc.material.trim().is_empty() {
                            mc.material.trim().to_string()
                        } else {
                            "Q345R".to_string()
                        };
                        nozzles.push(NozzleTableRow {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pn_str: if *pn_mpa > 0.0 {
                                format!("{pn_mpa:.1}")
                            } else {
                                "1.6".to_string()
                            },
                            conn_std: "HG/T20592".to_string(),
                            flange_type: "WN".to_string(),
                            face: "RF".to_string(),
                            pipe_spec: format_pipe_spec(*dn_mm, 0.0, false),
                            material,
                            purpose: lang.pick("排净/放空", "Drain/Vent").to_string(),
                            proj_mm: *projection_mm,
                            elev_mm,
                            angle_deg: *angle_deg,
                        });
                    }
                    AttachmentKind::SafetyReliefDevice {
                        dn_mm,
                        set_pressure_mpa,
                        projection_mm,
                        axial_offset_mm,
                        angle_deg,
                        ..
                    } => {
                        let elev_mm = seg_cursor_mm + *axial_offset_mm;
                        let material = if !att.material.trim().is_empty() {
                            att.material.trim().to_string()
                        } else if !mc.material.trim().is_empty() {
                            mc.material.trim().to_string()
                        } else {
                            "16MnIII".to_string()
                        };
                        nozzles.push(NozzleTableRow {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pn_str: if *set_pressure_mpa > 0.0 {
                                format!("{set_pressure_mpa:.1}")
                            } else {
                                "1.6".to_string()
                            },
                            conn_std: "HG/T20592".to_string(),
                            flange_type: "WN".to_string(),
                            face: "RF".to_string(),
                            pipe_spec: format_pipe_spec(*dn_mm, 0.0, false),
                            material,
                            purpose: lang.pick("安全阀口", "Safety Valve").to_string(),
                            proj_mm: *projection_mm,
                            elev_mm,
                            angle_deg: *angle_deg,
                        });
                    }
                    AttachmentKind::BreatherAndArrestor {
                        dn_mm,
                        projection_mm,
                        angle_deg,
                        ..
                    } => {
                        let elev_mm = seg_cursor_mm + advance;
                        let material = if !att.material.trim().is_empty() {
                            att.material.trim().to_string()
                        } else if !mc.material.trim().is_empty() {
                            mc.material.trim().to_string()
                        } else {
                            "Q345R".to_string()
                        };
                        nozzles.push(NozzleTableRow {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pn_str: lang.pick("常压", "ATM").to_string(),
                            conn_std: "SY/T0511".to_string(),
                            flange_type: "FF".to_string(),
                            face: "FF".to_string(),
                            pipe_spec: format_pipe_spec(*dn_mm, 0.0, false),
                            material,
                            purpose: lang.pick("呼吸阀/阻火", "Breather/Arrestor").to_string(),
                            proj_mm: *projection_mm,
                            elev_mm,
                            angle_deg: *angle_deg,
                        });
                    }
                    _ => {}
                }
            }
        }
    }

    let shown = nozzles.len().min(24);
    let omitted_noz = nozzles.len().saturating_sub(shown);
    let row_h = if shown > 12 { 4.8 * scale } else { 6.2 * scale };
    // 标题行「管口表」+ 列头行 + 数据行 + 底部注记行
    let total_h = row_h * ((shown + 3) as f64);
    let bot_y = top_y - total_h;
    let col_hdr_top = top_y - row_h;
    let note_top = bot_y + row_h;
    sheet.add_rect("PV_TABLE", x, bot_y, w, total_h);
    sheet.add_line("PV_TABLE", x, col_hdr_top, x + w, col_hdr_top);
    sheet.add_line(
        "PV_TABLE",
        x,
        col_hdr_top - row_h,
        x + w,
        col_hdr_top - row_h,
    );
    sheet.add_line("PV_TABLE", x, note_top, x + w, note_top);

    let base_title = lang.pick("管  口  表", "NOZZLE SCHEDULE");
    let title = if omitted_noz > 0 {
        format!("{base_title} (+{omitted_noz})")
    } else {
        base_title
    };
    sheet.add_text(
        "PV_TEXT",
        x + w * 0.5,
        col_hdr_top + row_h * 0.28,
        text_h * 0.80,
        0.0,
        TextAlign::Center,
        title,
    );

    // 12 列国标化工设备管口方位表：
    // 1.符号 | 2.DN | 3.PN | 4.连接标准 | 5.法兰型式 | 6.密封面 | 7.接管规格 | 8.材质 | 9.用途/名称 | 10.外伸 | 11.标高 | 12.方位
    let col_fracs: [f64; 12] = [
        0.08, 0.06, 0.07, 0.13, 0.06, 0.06, 0.11, 0.09, 0.12, 0.07, 0.08, 0.07,
    ];
    let mut col_x = [0.0_f64; 13];
    col_x[0] = x;
    for i in 0..12 {
        col_x[i + 1] = col_x[i] + w * col_fracs[i];
    }
    for &cx in &col_x[1..12] {
        sheet.add_line("PV_TABLE", cx, note_top, cx, col_hdr_top);
    }

    let headers = match lang {
        DrawingLanguage::Chinese => [
            "符号",
            "DN",
            "PN",
            "连接标准",
            "法兰型式",
            "密封面",
            "接管规格",
            "材质",
            "用途/名称",
            "外伸",
            "标高",
            "方位",
        ],
        DrawingLanguage::English => [
            "Mark",
            "DN",
            "PN",
            "Standard",
            "Type",
            "Face",
            "Pipe Size",
            "Material",
            "Service",
            "Proj.",
            "Elev.",
            "Angle",
        ],
        DrawingLanguage::Bilingual => [
            "符号/Mk",
            "DN",
            "PN",
            "标准/Std",
            "型式/Typ",
            "面/Face",
            "接管/Pipe",
            "材质/Mat",
            "用途/Use",
            "外伸/H",
            "标高/EL",
            "方位/Ang",
        ],
    };
    for (ci, hdr) in headers.iter().enumerate() {
        let cx = 0.5 * (col_x[ci] + col_x[ci + 1]);
        sheet.add_text(
            "PV_TEXT",
            cx,
            col_hdr_top - row_h + row_h * 0.28,
            text_h * 0.58,
            0.0,
            TextAlign::Center,
            *hdr,
        );
    }

    for (i, n) in nozzles.iter().take(shown).enumerate() {
        let ry = col_hdr_top - row_h * ((i + 2) as f64);
        sheet.add_line("PV_TABLE", x, ry, x + w, ry);
        let short_tag: String = n.tag.chars().take(8).collect();
        let short_std: String = n.conn_std.chars().take(12).collect();
        let short_flange_type: String = n.flange_type.chars().take(6).collect();
        let short_face: String = n.face.chars().take(6).collect();
        let short_pipe: String = n.pipe_spec.chars().take(12).collect();
        let short_mat: String = n.material.chars().take(10).collect();
        let short_use: String = n.purpose.chars().take(12).collect();
        let vals = [
            short_tag,
            format!("{:.0}", n.dn_mm),
            n.pn_str.clone(),
            short_std,
            short_flange_type,
            short_face,
            short_pipe,
            short_mat,
            short_use,
            format!("{:.0}", n.proj_mm),
            format!("{:.0}", n.elev_mm),
            format!("{:.0}°", n.angle_deg),
        ];
        for (ci, val) in vals.iter().enumerate() {
            let cx = 0.5 * (col_x[ci] + col_x[ci + 1]);
            sheet.add_text(
                "PV_TEXT",
                cx,
                ry + row_h * 0.28,
                text_h * 0.52,
                0.0,
                TextAlign::Center,
                val,
            );
        }
    }

    let mut adopted_flange_stds: Vec<&str> = Vec::new();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if let AttachmentKind::Nozzle {
                    pn_mpa,
                    is_manhole,
                    flange_spec,
                    ..
                } = &att.kind
                    && !*is_manhole
                    && (*pn_mpa > 0.0 || flange_spec.is_class_series())
                {
                    let s = flange_spec.standard.trim();
                    if !s.is_empty() && !adopted_flange_stds.contains(&s) {
                        adopted_flange_stds.push(s);
                    }
                }
            }
        }
    }
    let note_prefix = lang.pick("注: 管法兰按", "Note: Flanges comply with");
    let note_suffix = lang.pick(
        "执行，外伸自壳体中心线算起，标高自基准面算起。",
        ", proj. from centerline, elev. from datum.",
    );
    let sep = if matches!(lang, DrawingLanguage::English) {
        ", "
    } else {
        "、"
    };
    let std_list = if adopted_flange_stds.is_empty() {
        "HG/T 20592-2009".to_string()
    } else {
        adopted_flange_stds.join(sep)
    };
    let footer_note = format!("{note_prefix} {std_list} {note_suffix}");
    sheet.add_text(
        "PV_TEXT",
        x + 2.5 * scale,
        bot_y + row_h * 0.28,
        text_h * 0.52,
        0.0,
        TextAlign::Left,
        &footer_note,
    );

    bot_y
}

/// 汇总当前设备所涉及的国家标准 / 行业标准完整引用（均含年号与《完整标准名称》）
fn collect_document_standard_citations(doc: &PvDocument) -> Vec<&'static str> {
    let mut refs: Vec<&'static str> = Vec::new();
    let mut push_unique = |item: &'static str| {
        if !refs.contains(&item) {
            refs.push(item);
        }
    };

    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            match &mc.kind {
                MainComponentKind::EllipticalHead { .. }
                | MainComponentKind::SphericalDishedHead { .. } => {
                    push_unique("GB/T 25198-2023 《压力容器封头》");
                }
                MainComponentKind::ExpansionJoint { .. } => {
                    push_unique("GB/T 16749-2018 《压力容器波形膨胀节》");
                }
                MainComponentKind::Tubesheet { .. } => {
                    push_unique("GB/T 151-2014 《热交换器》");
                }
                MainComponentKind::SphereShell { .. } => {
                    push_unique("GB/T 12337-2014 《钢制球形储罐》");
                }
                MainComponentKind::TankBottom { .. } | MainComponentKind::TankRoof { .. } => {
                    push_unique("GB 50341-2014 《立式圆筒形钢制焊接油罐设计规范》");
                }
                MainComponentKind::EquipmentFlange { .. } => {
                    push_unique("NB/T 47020-2012 《压力容器法兰分类与技术条件》");
                    push_unique("NB/T 47027-2012 《压力容器法兰用紧固件》");
                }
                _ => {}
            }

            for att in &mc.attachments {
                match &att.kind {
                    AttachmentKind::Nozzle {
                        pn_mpa,
                        flange_spec,
                        ..
                    } if *pn_mpa > 0.0 || flange_spec.is_class_series() => {
                        push_unique(flange_spec.full_standard_citation());
                    }
                    AttachmentKind::Saddle { .. } => {
                        push_unique("NB/T 47065.1-2018 《容器支座 第1部分：鞍式支座》");
                    }
                    AttachmentKind::SupportLeg { .. } => {
                        push_unique("NB/T 47065.2-2018 《容器支座 第2部分：腿式支座》");
                    }
                    AttachmentKind::SupportLug { .. } => {
                        push_unique("NB/T 47065.3-2018 《容器支座 第3部分：耳式支座》");
                    }
                    AttachmentKind::LiftingLug { .. } => {
                        push_unique("HG/T 21574-2018 《化工设备吊耳设计选用规范》");
                    }
                    AttachmentKind::SightGlass { glass_kind, .. } => match glass_kind {
                        SightGlassKind::Circular => {
                            push_unique("HG/T 21619-1986 《压力容器视镜（圆形带颈视镜）》");
                        }
                        SightGlassKind::Oblong => {
                            push_unique("HG/T 21620-1986 《压力容器视镜（长圆形视镜）》");
                        }
                    },
                    AttachmentKind::TowerInternal { internal_kind, .. } => {
                        if *internal_kind == TowerInternalKind::MeshDemister {
                            push_unique("HG/T 21618-1998 《丝网除沫器》");
                        }
                    }
                    AttachmentKind::Platform { .. } => {
                        push_unique("HG/T 21543-2018 《化工设备梯子、平台设计规范》");
                        push_unique(
                            "GB 4053.3-2009 《固定式钢梯及平台安全要求 第3部分：工业防护栏杆及钢平台》",
                        );
                        push_unique("YB/T 4001.1-2019 《钢格栅板及配套件 第1部分：钢格栅板》");
                    }
                    AttachmentKind::Ladder { is_spiral, .. } => {
                        if *is_spiral {
                            push_unique(
                                "GB 4053.2-2009 《固定式钢梯及平台安全要求 第2部分：钢斜梯》",
                            );
                            push_unique("HG/T 21543-2018 《化工设备梯子、平台设计规范》");
                        } else {
                            push_unique(
                                "GB 4053.1-2009 《固定式钢梯及平台安全要求 第1部分：钢直梯》",
                            );
                        }
                    }
                    AttachmentKind::TubeBundle { .. } => {
                        push_unique("GB/T 151-2014 《热交换器》");
                    }
                    AttachmentKind::LevelGauge { is_magnetic, .. } => {
                        if *is_magnetic {
                            push_unique("HG/T 21584-2016 《磁性液位计》");
                        } else {
                            push_unique("HG/T 21588-1995 《玻璃板液面计》");
                        }
                    }
                    AttachmentKind::Handhole { is_quick_open, .. } => {
                        if *is_quick_open {
                            push_unique("HG/T 21528-2005 《回转盖板式平焊法兰手孔》");
                        } else {
                            push_unique("HG/T 21527-2005 《板式平焊法兰手孔》");
                        }
                    }
                    AttachmentKind::InsulationSupportRing { .. }
                    | AttachmentKind::InternalBaffleOrPipe { .. } => {
                        push_unique("HG/T 20583-2020 《钢制化工容器结构设计规范》");
                    }
                    AttachmentKind::BracketSupport { .. } => {
                        push_unique("NB/T 47065.4-2018 《容器支座 第4部分：支承式支座》");
                    }
                    AttachmentKind::NameplateAndGround { .. } => {
                        if doc.meta.design_pressure_a_mpa <= 0.0 {
                            push_unique("NB/T 47003.1-2022 《钢制焊接常压容器》");
                        } else {
                            push_unique("TSG 21-2016 《固定式压力容器安全技术监察规程》");
                        }
                    }
                    AttachmentKind::SafetyReliefDevice { .. } => {
                        push_unique("GB/T 12243-2021 《弹簧直接载荷式安全阀》");
                        push_unique("GB/T 567-2012 《爆破片安全装置》");
                    }
                    AttachmentKind::ExternalJacketOrCoil { .. } => {
                        push_unique("NB/T 47003.1-2022 《常压容器》");
                    }
                    AttachmentKind::AgitatorAssembly { .. } => {
                        push_unique("HG/T 20569-2013 《机械搅拌设备》");
                    }
                    AttachmentKind::BreatherAndArrestor { .. } => {
                        push_unique("GB/T 13347-2010 《石油气体管道阻火器》");
                        push_unique("SY/T 0511.1-2010 《石油储罐附件 呼吸阀》");
                    }
                    AttachmentKind::CathodicAnode { .. } => {
                        push_unique("GB/T 4948-2002 《铝-锌-铟系合金牺牲阳极》");
                    }
                    AttachmentKind::DrainAndVentSet { .. } => {
                        push_unique("HG/T 20583-2020 《钢制化工容器结构设计规范》");
                    }
                    _ => {}
                }
            }
        }
    }

    refs
}

/// 判断材料牌号是否属于奥氏体/双相不锈钢（需酸洗钝化与氯离子限制）
fn is_stainless_material(mat: &str) -> bool {
    let u = mat.to_ascii_uppercase();
    u.contains("S304")
        || u.contains("S316")
        || u.contains("S321")
        || u.contains("S310")
        || u.contains("S2205")
        || u.contains("304")
        || u.contains("316")
        || u.contains("2205")
        || u.contains("06CR19NI10")
        || u.contains("022CR17NI12MO2")
}

/// 判断材料牌号是否属于低温压力容器专用钢
fn is_low_temp_steel(mat: &str) -> bool {
    let u = mat.to_ascii_uppercase();
    u.contains("16MNDR") || u.contains("09MNNIDR") || u.contains("16MNDG") || u.contains("16MND")
}

/// 按设备类型、材料体系、介质工况与防腐内衬自动拼装国标技术要求条款
///
/// 覆盖 8 大工程分类：通用制造检验、引用标准、设备专有（换热器/塔器/常压储罐/球罐/鞍座/夹套盘管/搅拌）、
/// 材料专有（不锈钢/复合板/低温钢）、介质专有（湿 H2S / 极高度危害或易爆）、特种防腐内衬、涂装包装运输与扩展注记。
#[must_use]
pub fn build_equipment_tech_notes(
    doc: &PvDocument,
    tech: Option<&ExportTechSummary>,
    lang: DrawingLanguage,
) -> Vec<String> {
    let note_1 = match lang {
        DrawingLanguage::English => format!(
            "1. Fabrication, inspection and acceptance per {} and TSG 21-2016.",
            doc.meta.design_code
        ),
        _ if doc.meta.design_pressure_a_mpa <= 0.0 => format!(
            "1. 本设备按 {} 制造、检验和验收，制造完毕后进行盛水试漏。",
            doc.meta.design_code
        ),
        _ => format!(
            "1. 本设备按 {} 及 TSG 21-2016 《固定式压力容器安全技术监察规程》 制造、检验和验收。",
            doc.meta.design_code
        ),
    };
    let note_2 = match lang {
        DrawingLanguage::English => {
            "2. Welding per NB/T 47015-2023; NDT per NB/T 47013.2~5 (UT per NB/T 47013.3-2023)."
                .to_string()
        }
        _ => {
            "2. 焊接按 NB/T 47015-2023 《压力容器焊接规程》 执行，无损检测按 NB/T 47013.2~5（超声检测按 NB/T 47013.3-2023）执行。".to_string()
        }
    };
    let mut lines = vec![
        format!("{}:", lang.pick("技术要求", "GENERAL NOTES")),
        note_1,
        note_2,
    ];

    let mut note_no = 3_usize;
    let adopted = collect_document_standard_citations(doc);
    if !adopted.is_empty() {
        lines.push(format!("{note_no}. 本图主要采用国家/行业标准："));
        for chunk in adopted.chunks(2) {
            lines.push(format!("   {}", chunk.join("；")));
        }
        note_no += 1;
    }

    // 按设备类型、材料体系与附属件自动识别专有技术要求
    let mut is_hx = false;
    let mut is_tower = false;
    let mut is_tank = false;
    let mut is_sphere = false;
    let mut has_saddle = false;
    let mut has_jacket_or_coil = false;
    let mut has_agitator = false;
    let mut has_stainless = is_stainless_material(&doc.meta.material_preset.shell_plate);
    let mut has_clad = doc.meta.material_preset.shell_plate.contains('+');
    let mut has_low_temp_mat = is_low_temp_steel(&doc.meta.material_preset.shell_plate);

    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if is_stainless_material(&mc.material) {
                has_stainless = true;
            }
            if mc.material.contains('+') || doc.get_clad(mc.id).enabled {
                has_clad = true;
            }
            if is_low_temp_steel(&mc.material) {
                has_low_temp_mat = true;
            }
            match &mc.kind {
                MainComponentKind::Tubesheet { .. } => is_hx = true,
                MainComponentKind::Skirt { .. } => is_tower = true,
                MainComponentKind::TankBottom { .. } | MainComponentKind::TankRoof { .. } => {
                    is_tank = true;
                }
                MainComponentKind::SphereShell { .. } => is_sphere = true,
                _ => {}
            }
            for att in &mc.attachments {
                match &att.kind {
                    AttachmentKind::TubeBundle { .. } => is_hx = true,
                    AttachmentKind::TowerInternal { .. } => is_tower = true,
                    AttachmentKind::Saddle { .. } => has_saddle = true,
                    AttachmentKind::ExternalJacketOrCoil { .. } => has_jacket_or_coil = true,
                    AttachmentKind::AgitatorAssembly { .. } => has_agitator = true,
                    _ => {}
                }
            }
        }
    }

    // 一、设备专有技术要求
    if is_hx {
        lines.push(format!(
            "{note_no}. 换热器管板钻孔、折流板最小厚度及间距、换热管与管板胀焊及壳/管程分级耐压试验按 GB/T 151-2014 执行。"
        ));
        note_no += 1;
    }
    if is_tower {
        lines.push(format!(
            "{note_no}. 塔器制造、铅垂度偏差与裙座基础环平面度按 NB/T 47041-2014 验收，梯台预焊件须在耐压试验前焊妥。"
        ));
        note_no += 1;
    }
    if is_tank {
        lines.push(format!(
            "{note_no}. 常压储罐罐底焊缝采用真空箱法检漏，充水试验及基础沉降观测按 GB 50341-2014 执行。"
        ));
        note_no += 1;
    }
    if is_sphere {
        lines.push(format!(
            "{note_no}. 球形储罐球壳板拼焊、支柱组焊、无损检测及充水沉降试验按 GB/T 12337-2014 执行。"
        ));
        note_no += 1;
    }
    if has_saddle {
        lines.push(format!(
            "{note_no}. 卧式鞍座安装按 NB/T 47065.1-2018 执行，滑动端地脚螺栓应置于长圆孔中部并留出热膨胀间隙。"
        ));
        note_no += 1;
    }
    if has_jacket_or_coil {
        lines.push(format!(
            "{note_no}. 夹套/外半管盘管结构制造按 HG/T 20582-2020 执行，须先对内筒进行耐压试验合格后再焊装外夹套并分级试压。"
        ));
        note_no += 1;
    }
    if has_agitator {
        lines.push(format!(
            "{note_no}. 机械搅拌装置机架安装法兰平面度、搅拌轴径向跳动及空载/水介质试运转按 HG/T 20569-2013 验收。"
        ));
        note_no += 1;
    }

    // 二、材料专有技术要求（不锈钢 / 复合板 / 低温）
    if has_stainless {
        lines.push(format!(
            "{note_no}. 奥氏体不锈钢受压元件制造完毕后须进行酸洗钝化及蓝点法游离铁检验，水压试验用水氯离子含量 <= 25 mg/L，试压后应立即排净并吹干。"
        ));
        note_no += 1;
    }
    if has_clad {
        lines.push(format!(
            "{note_no}. 复合钢板基层、过渡层及复层焊接按 NB/T 47015-2023 执行，耐蚀复层焊缝表面须进行 100% 渗透检测（NB/T 47013.5 I 级合格）。"
        ));
        note_no += 1;
    }
    let is_low_temp = doc.meta.design_temp_a_c <= -20.0
        || (doc.meta.design_pressure_b_mpa > 0.0 && doc.meta.design_temp_b_c <= -20.0)
        || has_low_temp_mat;
    if is_low_temp {
        lines.push(format!(
            "{note_no}. 低温压力容器受压元件及焊缝按 GB/T 150.4-2024 进行低温夏比冲击试验，焊缝表面应打磨圆滑过渡，严禁在受压件表面随意引弧。"
        ));
        note_no += 1;
    }

    // 三、介质与热处理专有技术要求（湿 H2S / 极高度危害或易爆）
    let medium_upper = doc.meta.medium.to_ascii_uppercase();
    let media_prop = doc
        .meta
        .extra_params
        .get("介质特性")
        .map(String::as_str)
        .unwrap_or("");
    let is_wet_h2s = medium_upper.contains("H2S")
        || doc.meta.medium.contains("硫化氢")
        || media_prop.contains("硫化氢")
        || media_prop.contains("H2S")
        || media_prop.contains("应力腐蚀");
    if is_wet_h2s {
        lines.push(format!(
            "{note_no}. 湿硫化氢/应力腐蚀工况受压对接焊缝应进行 100% 射线或超声检测，焊缝及热影响区硬度控制 <= 200 HB，并按工艺评定执行焊后消除应力热处理。"
        ));
        note_no += 1;
    }
    let is_hazardous_or_explosive = (media_prop.contains("极度")
        || media_prop.contains("高度")
        || media_prop.contains("易爆")
        || (media_prop.contains("有毒") && !media_prop.contains("无毒")))
        && !media_prop.contains("无毒不易爆");
    if is_hazardous_or_explosive {
        lines.push(format!(
            "{note_no}. 极度/高度危害或易燃易爆介质容器在耐压试验合格后，须按 TSG 21-2016 及 GB/T 150.4-2024 进行气密性试验，保压期间无泄漏为合格。"
        ));
        note_no += 1;
    }

    // 四、特种防腐内衬技术要求（按实际衬里类别与通气孔选配精准输出标准）
    if let Some(card) = build_document_lining_card(doc) {
        lines.push(format!(
            "{note_no}. 防腐内衬钢壳预处理按 HG/T 20678-2023 《化工设备衬里钢壳设计标准》 执行，采用 {}，内焊缝打磨余高 <= {:.1}mm，基体转角 R >= {:.0}mm。",
            card.lining_system_category,
            card.surface_prep_gate.max_weld_reinforcement_mm,
            card.surface_prep_gate.min_internal_corner_radius_r_mm
        ));
        note_no += 1;
        match doc.lining.kind {
            LiningKind::GlassFlake => {
                lines.push(format!(
                    "{note_no}. 玻璃鳞片胶泥内衬严禁在壳体开设通气孔，免除抽真空负压试验。"
                ));
                note_no += 1;
            }
            LiningKind::Rubber | LiningKind::ButylRubber => {
                lines.push(format!(
                    "{note_no}. 橡胶衬里硫化、电火花检验、邵氏硬度及粘结强度验收按 HG/T 20677-2013 《橡胶衬里化工设备设计规范》 执行。"
                ));
                note_no += 1;
            }
            LiningKind::Ptfe
            | LiningKind::Pfa
            | LiningKind::Fep
            | LiningKind::Po
            | LiningKind::PpPe => {
                lines.push(format!(
                    "{note_no}. 塑料/氟塑料衬里制造与成品电火花、耐温及耐负压检验按 HG/T 4088-2024、HG/T 4089~4092-2022 及 GB/T 23711.1~7-2019 对应条款执行。"
                ));
                note_no += 1;
                if doc.lining.vent_hole {
                    lines.push(format!(
                        "{note_no}. 本设备选配衬里检漏通气孔（衬塑管件按 HG/T 20538-2016 要求），在指定位置开设 Φ6 通气孔，涂装时严禁封堵。"
                    ));
                    note_no += 1;
                }
            }
            LiningKind::None => {}
        }
    }

    // 五、涂装、包装与运输
    if let Some(paint_std) = doc.meta.extra_params.get("油漆包装运输") {
        let trimmed = paint_std.trim();
        if !trimmed.is_empty() {
            lines.push(format!(
                "{note_no}. 设备表面除锈涂装、管口封堵、包装与运输按 {trimmed} 执行。"
            ));
        }
    }

    if let Some(t) = tech {
        for note in &t.extra_tech_notes {
            lines.push(note.clone());
        }
    }
    lines
}

pub(super) fn draw_tech_notes(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    tech: Option<&ExportTechSummary>,
    x: f64,
    start_y: f64,
    text_h: f64,
    lang: DrawingLanguage,
) {
    let lines = build_equipment_tech_notes(doc, tech, lang);
    let step = text_h * 1.65;
    for (idx, line) in lines.iter().enumerate() {
        sheet.add_text(
            "PV_TEXT",
            x,
            start_y - step * (idx as f64),
            text_h * 0.85,
            0.0,
            TextAlign::Left,
            line,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::presets;

    #[test]
    fn equipment_tech_notes_match_exchanger_tower_and_lining_templates() {
        let hx = presets::preset_3e_128_kettle_exchanger();
        let hx_notes = build_equipment_tech_notes(&hx, None, DrawingLanguage::Chinese).join("\n");
        assert!(hx_notes.contains("GB/T 151-2014"));
        assert!(hx_notes.contains("NB/T 47065.1-2018"));

        let tower = presets::preset_y101_spray_tower();
        let tower_notes =
            build_equipment_tech_notes(&tower, None, DrawingLanguage::Chinese).join("\n");
        assert!(tower_notes.contains("NB/T 47041-2014"));

        let ptfe = presets::preset_v1101_vertical_ptfe_tank();
        let ptfe_notes =
            build_equipment_tech_notes(&ptfe, None, DrawingLanguage::Chinese).join("\n");
        assert!(ptfe_notes.contains("HG/T 20678-2023"));
        assert!(ptfe_notes.contains("HG/T 4088-2024"));
        assert!(ptfe_notes.contains("GB/T 23711.1~7-2019"));
        assert!(ptfe_notes.contains("HG/T 20538-2016"));

        let mut ptfe_no_vent = ptfe.clone();
        ptfe_no_vent.lining.vent_hole = false;
        let ptfe_no_vent_notes =
            build_equipment_tech_notes(&ptfe_no_vent, None, DrawingLanguage::Chinese).join("\n");
        assert!(!ptfe_no_vent_notes.contains("HG/T 20538-2016"));
    }

    #[test]
    fn tech_notes_cover_stainless_low_temp_wet_h2s_clad_and_rubber_lining() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.material_preset.shell_plate = "Q345R+S31603".to_string();
        doc.meta.design_temp_a_c = -40.0;
        doc.meta.medium = "湿H2S酸性气".to_string();
        doc.meta
            .extra_params
            .insert("介质特性".to_string(), "高度危害、易爆".to_string());
        doc.lining.kind = LiningKind::Rubber;

        let notes = build_equipment_tech_notes(&doc, None, DrawingLanguage::Chinese).join("\n");
        assert!(notes.contains("氯离子含量 <= 25 mg/L"));
        assert!(notes.contains("复合钢板"));
        assert!(notes.contains("低温夏比冲击试验"));
        assert!(notes.contains("<= 200 HB"));
        assert!(notes.contains("气密性试验"));
        assert!(notes.contains("HG/T 20677-2013"));
    }
}
