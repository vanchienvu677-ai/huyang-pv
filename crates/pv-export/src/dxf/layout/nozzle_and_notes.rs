//! 12 列化工设备管口方位表、接管规格格式化、国家/行业标准技术要求排版
//! 与 BOM 非标件注记（消费 `standard_status` 同源口径）

use crate::dto::{ExportBomTable, ExportTechSummary};
use crate::dxf::DrawingLanguage;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_calc::{TechReqOptions, assemble_document_tech_reqs};
use pv_model::{AttachmentKind, MainComponentKind, PvDocument, SightGlassKind, TowerInternalKind};
use pv_standards::flange::{FlangeStandard, FlangeType};
use pv_standards::{
    PipeSeries, StandardConformance, StandardsCatalog, check_pipe_flange_conformance,
    find_steel_pipe,
};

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
                        is_quick_open,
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
                        // 连接标准列：按 HG/T 21514-2014 落所属手孔分册（原硬编码 21528 系标准号错位）
                        let conn_std =
                            pv_standards::select_handhole_series(*pn_mpa, *is_quick_open)
                                .map_or_else(
                                    || String::from("HG/T21514"),
                                    |s| format!("HG/T{}", s.code),
                                );
                        nozzles.push(NozzleTableRow {
                            tag: att.name.clone(),
                            dn_mm: *dn_mm,
                            pn_str: if *pn_mpa > 0.0 {
                                format!("{pn_mpa:.1}")
                            } else {
                                lang.pick("常压", "ATM").to_string()
                            },
                            conn_std,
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
                        push_unique("HG/T 21543-2009 《圆形塔平台通用图》");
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
                    AttachmentKind::Handhole {
                        pn_mpa,
                        is_quick_open,
                        ..
                    } => {
                        let citation =
                            pv_standards::select_handhole_series(*pn_mpa, *is_quick_open)
                                .map_or(pv_standards::MANHOLE_HANDHOLE_GENERIC_CITATION, |s| {
                                    s.citation
                                });
                        push_unique(citation);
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

/// 按设备类型、材料体系、介质工况与防腐内衬自动拼装国标技术要求条款
///
/// 统一委托 L2 `pv_calc::assemble_document_tech_reqs` 作为单一真源，
/// 并在第 3 条嵌入当前设备引用的国家/行业标准清单，支持中/英/双语图纸排版与附加项目注记。
#[must_use]
pub fn build_equipment_tech_notes(
    doc: &PvDocument,
    tech: Option<&ExportTechSummary>,
    lang: DrawingLanguage,
) -> Vec<String> {
    let mut lines = vec![format!("{}:", lang.pick("技术要求", "GENERAL NOTES"))];
    let clauses = assemble_document_tech_reqs(doc, &TechReqOptions::default());
    let adopted = collect_document_standard_citations(doc);

    let format_clause = |no: usize, zh: &str, en: &str| match lang {
        DrawingLanguage::Chinese => format!("{no}. {zh}"),
        DrawingLanguage::English => format!("{no}. {en}"),
        DrawingLanguage::Bilingual => format!("{no}. {zh} ({en})"),
    };

    let mut note_no = 1_usize;
    let mut citations_inserted = false;

    for clause in &clauses {
        lines.push(format_clause(note_no, &clause.text_zh, &clause.text_en));
        note_no += 1;

        // 在第 2 条（焊接与无损检测）之后自动插入当前设备主要引用标准清单
        if !citations_inserted && clause.id == "GEN-02" && !adopted.is_empty() {
            lines.push(format!(
                "{note_no}. {}",
                lang.pick(
                    "本图主要采用国家/行业标准：",
                    "Applicable National / Industry Standards:"
                )
            ));
            for chunk in adopted.chunks(2) {
                lines.push(format!("   {}", chunk.join("；")));
            }
            note_no += 1;
            citations_inserted = true;
        }
    }

    if !citations_inserted && !adopted.is_empty() {
        lines.push(format!(
            "{note_no}. {}",
            lang.pick(
                "本图主要采用国家/行业标准：",
                "Applicable National / Industry Standards:"
            )
        ));
        for chunk in adopted.chunks(2) {
            lines.push(format!("   {}", chunk.join("；")));
        }
    }

    if let Some(t) = tech {
        for note in &t.extra_tech_notes {
            lines.push(note.clone());
        }
    }
    lines
}

/// 技术要求绘制（`max_lines` 为第 1 张图幅的行数上限，`usize::MAX` 表示不限；
/// `has_continuation` 为真时在尾部追加「见第 2 张续图」指引，与超幅拆图联动）
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_tech_notes(
    sheet: &mut DrawingSheet,
    doc: &PvDocument,
    tech: Option<&ExportTechSummary>,
    x: f64,
    start_y: f64,
    text_h: f64,
    lang: DrawingLanguage,
    max_lines: usize,
    has_continuation: bool,
) {
    let lines = build_equipment_tech_notes(doc, tech, lang);
    let step = text_h * 1.65;
    let shown = lines.len().min(max_lines);
    for (idx, line) in lines[..shown].iter().enumerate() {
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
    if has_continuation && shown < lines.len() {
        let hint_y = start_y - step * (shown as f64);
        sheet.add_text(
            "PV_TEXT",
            x,
            hint_y,
            text_h * 0.85,
            0.0,
            TextAlign::Left,
            lang.pick(
                "……（其余技术要求及焊接节点详图见第 2 张续图）",
                "... (remaining general notes and welding details see sheet 2)",
            ),
        );
    }
}

// ============================================================================
// BOM 非标件注记（消费 BomItem.standard_status 同源口径）
// ============================================================================

/// 单条 BOM 非标件注记（「非标(改自 …)」标准列 + 关键偏差摘要）
#[derive(Debug, Clone)]
pub struct NonstandardBomNote {
    /// 件号（对应 BOM 球标序号）
    pub item_no: u32,
    /// 管口位号（如 `N1`；主体非标件为空）
    pub tag: String,
    /// 零部件名称
    pub name: String,
    /// 「非标(改自 …)」标准列文本（`StandardConformance::format_standard_column()`）
    pub standard_column: String,
    /// 关键偏差摘要（`StandardConformance::format_deviation_summary()`）
    pub deviation_summary: Option<String>,
}

/// 按附件模型推导管口法兰符合性结论（与 L3 报价 BOM 的 `standard_status` 同一
/// `pv_standards` 契约函数推导，避免导出层反向依赖同层 L3）
#[must_use]
fn derive_nozzle_flange_conformance(
    flange_spec: &pv_model::NozzleFlangeSpec,
    dn_mm: f64,
    pn_mpa: f64,
    ov: Option<&pv_standards::StandardDimOverride>,
) -> StandardConformance {
    let flg_std = if flange_spec.standard.contains("20623A") {
        FlangeStandard::Hgt20623A_2009
    } else if flange_spec.standard.contains("20623B") {
        FlangeStandard::Hgt20623B_2009
    } else if flange_spec.standard.contains("20615")
        || flange_spec.standard.contains("9124.2")
        || (flange_spec.standard.contains("3406") && flange_spec.is_class_series())
    {
        FlangeStandard::Hgt20615_2009
    } else {
        FlangeStandard::Hgt20592_2009
    };
    let flg_type = match flange_spec.flange_type.trim().to_ascii_uppercase().as_str() {
        "SO" => FlangeType::SlipOn,
        "PL" => FlangeType::PlateWeld,
        "BL" => FlangeType::Blind,
        "IF" => FlangeType::Integral,
        "SW" => FlangeType::SocketWeld,
        "TH" => FlangeType::Threaded,
        "LFSE" => FlangeType::LooseRingWelded,
        "PJ/SE" => FlangeType::LooseRingFlat,
        "LWN" => FlangeType::LongWeldNeck,
        _ => FlangeType::WeldNeck,
    };
    let query_p = if flange_spec.is_class_series() {
        f64::from(flange_spec.class_rating.unwrap_or(150))
    } else {
        (pn_mpa * 10.0).round()
    };
    let pipe_series_b = matches!(flange_spec.effective_pipe_series(), PipeSeries::SeriesB);
    let rec = StandardsCatalog::find_flange(flg_std, flg_type, query_p, dn_mm)
        .or_else(|| StandardsCatalog::find_flange_20592_wn((pn_mpa * 10.0).round(), dn_mm));
    let std_label = format!(
        "{} {} {} {} DN{:.0}",
        flange_spec.full_standard_citation(),
        flange_spec.flange_type,
        flange_spec.pressure_display(pn_mpa),
        flange_spec.facing,
        dn_mm
    );
    check_pipe_flange_conformance(rec, &std_label, ov, pipe_series_b)
}

/// 收集 BOM 非标件注记：
/// 1) 逐个管口附件经 `check_pipe_flange_conformance` + 文档级尺寸覆写推导符合性；
/// 2) 与 BOM 管口明细行（名称含「法兰」且位号匹配）配对，保留改制/带因非标结论；
/// 3) 主体行「标准号/图号」列已显式带「非标」字样的直接纳入。
#[must_use]
pub fn collect_nonstandard_bom_notes(
    doc: &PvDocument,
    bom: &ExportBomTable,
) -> Vec<NonstandardBomNote> {
    // 位号 -> 法兰符合性结论（附件挂在装配点主构件链上）
    let mut per_tag: Vec<(String, StandardConformance)> = Vec::new();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                let ov = doc.get_standard_override(att.id);
                if let AttachmentKind::Nozzle {
                    dn_mm,
                    pn_mpa,
                    is_manhole,
                    flange_spec,
                    ..
                } = &att.kind
                {
                    if *is_manhole {
                        continue;
                    }
                    let conf =
                        derive_nozzle_flange_conformance(flange_spec, *dn_mm, *pn_mpa, ov.as_ref());
                    if conf.is_non_standard() {
                        per_tag.push((att.name.clone(), conf));
                    }
                }
            }
        }
    }

    let mut notes: Vec<NonstandardBomNote> = Vec::new();
    for row in &bom.rows {
        let mut conf_opt: Option<StandardConformance> = None;
        if let Some(tag) = row.nozzle_tag.as_deref() {
            // 导出明细表按附件整行成套（接管含法兰），位号匹配即消费该管口法兰符合性
            conf_opt = per_tag
                .iter()
                .find(|(t, _)| t == tag)
                .map(|(_, c)| c.clone());
        }
        if let Some(conf) = conf_opt {
            // 只注记有信息量的非标：改制件、带偏差或带非标原因；无因「非标(按图)」不产生噪音
            let meaningful = conf.is_modified() || conf.format_deviation_summary().is_some();
            if meaningful {
                notes.push(NonstandardBomNote {
                    item_no: row.item_no,
                    tag: row.nozzle_tag.clone().unwrap_or_default(),
                    name: row.name.clone(),
                    standard_column: conf.format_standard_column(),
                    deviation_summary: conf.format_deviation_summary(),
                });
            }
        } else if row.standard_or_drawing.trim().starts_with("非标") {
            notes.push(NonstandardBomNote {
                item_no: row.item_no,
                tag: String::new(),
                name: row.name.clone(),
                standard_column: row.standard_or_drawing.trim().to_string(),
                deviation_summary: None,
            });
        }
    }
    notes
}

/// 在 BOM 表上方绘制非标件注记区（逐行：「件N(位号) 名称：非标(改自 …) — 偏差摘要」）
pub fn draw_nonstandard_notes(
    sheet: &mut DrawingSheet,
    notes: &[NonstandardBomNote],
    x: f64,
    top_y: f64,
    w: f64,
    text_h: f64,
    lang: DrawingLanguage,
) {
    if notes.is_empty() {
        return;
    }
    let step = text_h * 1.65;
    let title = lang.pick("非标件注记：", "NON-STANDARD ITEM NOTES:");
    sheet.add_text(
        "PV_TEXT",
        x,
        top_y,
        text_h * 0.85,
        0.0,
        TextAlign::Left,
        &title,
    );
    for (idx, n) in notes.iter().enumerate() {
        let mut line = format!(
            "件{}{} {}：{}",
            n.item_no,
            if n.tag.is_empty() {
                String::new()
            } else {
                format!("({})", n.tag)
            },
            n.name,
            n.standard_column
        );
        if let Some(dev) = &n.deviation_summary {
            line.push_str(&format!(" — {dev}"));
        }
        // 超宽行截断到表宽可容纳字数（按半角折算，中文按 2 计）
        let max_units = ((w / (text_h * 0.62)).floor() as usize).max(12);
        line = truncate_mixed_width(&line, max_units);
        sheet.add_text(
            "PV_TEXT",
            x,
            top_y - step * (idx as f64 + 1.0),
            text_h * 0.78,
            0.0,
            TextAlign::Left,
            &line,
        );
    }
}

/// 按显示宽度（半角=1、全角=2）截断文本，超出部分以「…」结尾
#[must_use]
fn truncate_mixed_width(s: &str, max_units: usize) -> String {
    let mut units = 0_usize;
    let mut out = String::new();
    for ch in s.chars() {
        let w = if ch.is_ascii() { 1 } else { 2 };
        if units + w > max_units.saturating_sub(1) {
            out.push('…');
            return out;
        }
        units += w;
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::{LiningKind, presets};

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
