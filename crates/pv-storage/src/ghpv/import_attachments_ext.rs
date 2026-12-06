//! GHPV V2.1 附属件节点（kind=3）扩展类型转换器（吊耳/加强圈/支座/铭牌/梯子/平台/盘管/视镜/隔板等）

use super::*;
use pv_model::{
    AttachmentExtraSpec, AttachmentKind, InternalBaffleKind, JacketKind, LadderDetailSpec,
    LiftingLugKind, PlatformDetailSpec, SightGlassKind,
};

/// 扩展附属件节点转换完整产出（兼顾主 enum 与侧表增强三维细部规格）
pub(super) struct ExtendedAttachmentOutcome {
    pub kind: AttachmentKind,
    pub platform_spec: Option<PlatformDetailSpec>,
    pub ladder_spec: Option<LadderDetailSpec>,
    pub att_extra: Option<AttachmentExtraSpec>,
    /// 标高是否以塔器/装配点为绝对起算坐标，待 import 全链确定后扣减父壳体起始位置
    pub abs_elevation_scope: bool,
}

impl ExtendedAttachmentOutcome {
    fn plain(kind: AttachmentKind) -> Self {
        Self {
            kind,
            platform_spec: None,
            ladder_spec: None,
            att_extra: None,
            abs_elevation_scope: false,
        }
    }
}

/// 转换扩展附属件类型（3060 及以上各类型及兜底占位，带侧表增强字段）
pub(super) fn convert_extended_attachment_kind_full(
    part_type: u32,
    name: &str,
    props: &HashMap<String, GhpvProperty>,
    contrast: Option<&HashMap<String, String>>,
    parent_cylinder_len: Option<f64>,
    parent_radius: Option<f64>,
) -> ExtendedAttachmentOutcome {
    match part_type {
        // 3060 / 3110 / 3340 / 3350: 侧壁吊耳 / 轴耳 / 零部件吊耳 / 尾部吊耳 (LiftingLug)
        3060 | 3110 | 3340 | 3350 => {
            let lug_kind = match part_type {
                3110 => LiftingLugKind::TrunnionShaft,
                3350 => LiftingLugKind::TailLug,
                _ => LiftingLugKind::PlateSide,
            };
            let rated_load_ton = extract_f64_any(
                props,
                contrast,
                &[
                    "i_LiftingWeight",
                    "sp_LiftingLoad",
                    "lp_ratedWeight",
                    "tl_ratedWeight",
                    "load_ton",
                ],
                &["单个吊重(吨)", "额定吊重"],
            )
            .unwrap_or(10.0);
            let default_count = if part_type == 3350 { 1 } else { 2 };
            let count = extract_f64_any(props, contrast, &["lp_num", "tl_num", "count"], &["数量"])
                .map_or(default_count, |v| (v.round() as u32).clamp(1, 16));
            let direct_axial = extract_f64_any(
                props,
                contrast,
                &[
                    "ax_loc",
                    "lp_startl",
                    "tl_startl",
                    "sp_startl",
                    "axial_offset",
                ],
                &["轴向位置", "安装位置"],
            );
            let shh_derived = extract_f64_any(props, contrast, &["sp_h"], &[]).and_then(|sp_h| {
                extract_f64_any(props, contrast, &["sp_shh"], &[])
                    .or(parent_cylinder_len)
                    .map(|shh| (shh - sp_h).max(0.0))
            });
            let axial_offset_mm = direct_axial.or(shh_derived).unwrap_or(600.0);
            let start_angle_deg = extract_f64_any(
                props,
                contrast,
                &[
                    "ax_alf",
                    "lp_angle2",
                    "tl_angle",
                    "sp_start_angle",
                    "start_angle",
                ],
                &["起始角度", "角度"],
            )
            .unwrap_or(0.0);
            let projection_mm = extract_f64_any(
                props,
                contrast,
                &["ax_l", "sp_l2", "lp_L", "tl_L", "projection_mm"],
                &["外伸长度"],
            )
            .unwrap_or(220.0);
            ExtendedAttachmentOutcome::plain(AttachmentKind::LiftingLug {
                lug_kind,
                count,
                rated_load_ton,
                axial_offset_mm,
                start_angle_deg,
                projection_mm,
                sling_angle_deg: 0.0,
                device_dn_mm: 0.0,
                head_thk_mm: 16.0,
                pin_shaft_dia_mm: 0.0,
                head_kind_idx: 0,
            })
        }
        // 3070: 外压加强圈 (StiffeningRing)
        3070 => {
            let size_raw = extract_str_any(
                props,
                contrast,
                &["g_size", "sr_size", "sr_DB", "size"],
                &["规格"],
            );
            let (h, t) = size_raw
                .as_deref()
                .and_then(|s| {
                    let trimmed = s.trim();
                    // 兼容 `*-120x12*120*12*14.4` 与 `-120x12`
                    let token = trimmed
                        .split('*')
                        .find(|seg| seg.contains('x') || seg.contains('×'))
                        .unwrap_or(trimmed);
                    let clean = token.trim().trim_start_matches('-').to_lowercase();
                    let mut sp = clean.split(['x', '×']);
                    let a = sp.next().and_then(parse_first_f64_str)?;
                    let b = sp.next().and_then(parse_first_f64_str)?;
                    Some((a, b))
                })
                .unwrap_or((120.0, 12.0));
            let axial_offset_mm =
                extract_str_any(props, contrast, &["sr_E", "axial_offset"], &["轴向位置"])
                    .and_then(|s| parse_first_f64_str(&s))
                    .unwrap_or(500.0);
            let profile_kind = extract_str_any(props, contrast, &["sr_type"], &["型钢类型"])
                .unwrap_or_else(|| "扁钢".to_string());
            let section_model =
                extract_str_any(props, contrast, &["sr_size", "g_size", "size"], &["规格"])
                    .unwrap_or_default();
            let on_inside = extract_str_any(
                props,
                contrast,
                &["sr_location", "on_inside"],
                &["安装位置"],
            )
            .is_some_and(|v| v.contains('内'));
            let section = pv_model::StiffeningRingSection {
                profile_kind,
                section_model,
                on_inside,
                ..Default::default()
            };
            ExtendedAttachmentOutcome::plain(AttachmentKind::StiffeningRing {
                axial_offset_mm,
                height_mm: h,
                thickness_mm: t,
                section,
            })
        }
        // 3160: 支承式支座 (BracketSupport)
        3160 => {
            let support_height_mm = extract_f64_any(
                props,
                contrast,
                &["l_bs_h", "la_bs_h", "support_h"],
                &["支座高度", "高度"],
            )
            .unwrap_or(350.0);
            let start_angle_deg = extract_f64_any(
                props,
                contrast,
                &["m_bs_startangle", "start_angle"],
                &["起始角度", "角度"],
            )
            .unwrap_or(30.0);
            ExtendedAttachmentOutcome::plain(AttachmentKind::BracketSupport {
                count: 4,
                support_height_mm,
                base_width_mm: 200.0,
                axial_offset_mm: 250.0,
                start_angle_deg,
                has_repad: true,
            })
        }
        // 3190: 铭牌 (NameplateAndGround)
        3190 => {
            let axial_offset_mm =
                extract_f64_any(props, contrast, &["np_loc", "axial_offset"], &["轴向位置"])
                    .unwrap_or(1200.0);
            let angle_deg =
                extract_f64_any(props, contrast, &["np_angle", "angle"], &["方位角", "角度"])
                    .unwrap_or(0.0);
            let insulation_thickness_mm = extract_f64_any(
                props,
                contrast,
                &["np_H", "ea_tt", "insulation_thk"],
                &["保温厚度"],
            )
            .unwrap_or(60.0);
            ExtendedAttachmentOutcome::plain(AttachmentKind::NameplateAndGround {
                axial_offset_mm,
                angle_deg,
                insulation_thickness_mm,
                has_ground_lug: true,
            })
        }
        // 3240 / 3270: 立式直梯/盘梯 与 卧式容器梯子 (Ladder)
        3240 | 3270 => {
            let is_horiz_3270 = part_type == 3270;
            let raw_start = extract_f64_any(
                props,
                contrast,
                &["g_startHeight", "ld_start", "start_h"],
                &["起始标高", "标高"],
            )
            .unwrap_or(0.0);
            let raw_end = extract_f64_any(
                props,
                contrast,
                &["h_endHeight", "ld_end", "end_h"],
                &["结束标高"],
            )
            .unwrap_or(4000.0);
            let width_mm = extract_f64_any(props, contrast, &["ld_W", "width"], &["梯宽", "宽度"])
                .unwrap_or(500.0);

            let (start_elevation_mm, end_elevation_mm, angle_deg, ladder_spec, abs_elevation_scope) =
                if is_horiz_3270 {
                    // 卧式梯子标高相对于地坪，扣除中心基准标高 f_startEl 后得到相对容器中心轴 X 坐标
                    let start_el = extract_f64_any(
                        props,
                        contrast,
                        &["f_startEl", "ld_startEl"],
                        &["起始基准标高"],
                    )
                    .unwrap_or(0.0);
                    let yp =
                        extract_f64_any(props, contrast, &["ec_Yp", "ld_Yp"], &[]).unwrap_or(0.0);
                    let xp = extract_f64_any(props, contrast, &["eb_Xp", "ld_Xp"], &[])
                        .unwrap_or(1000.0);
                    let raw_dir = extract_f64_any(
                        props,
                        contrast,
                        &["ed_Direction", "ld_ladderDirection"],
                        &[],
                    )
                    .map(|v| v.round() as i32);
                    let horiz_dir = match raw_dir {
                        Some(3) => -1,
                        Some(1) => 1,
                        _ if yp < 0.0 => -1,
                        _ => 1,
                    };
                    let ang = if yp < 0.0 { 270.0 } else { 90.0 };
                    let spec = LadderDetailSpec {
                        is_horizontal_vessel: true,
                        horiz_z_mm: xp,
                        horiz_y_mm: yp,
                        horiz_dir,
                        ..Default::default()
                    };
                    (
                        raw_start - start_el,
                        raw_end - start_el,
                        ang,
                        Some(spec),
                        false,
                    )
                } else {
                    let ang = extract_f64_any(
                        props,
                        contrast,
                        &["ed_angle", "ld_angle", "angle"],
                        &["起始角度", "角度"],
                    )
                    .unwrap_or(0.0);
                    let start_od = extract_f64_any(props, contrast, &["ld_startod", "ld_od"], &[])
                        .filter(|&d| (100.0..=50_000.0).contains(&d))
                        .map_or(0.0, |d| d * 0.5);
                    let end_od = extract_f64_any(props, contrast, &["ld_endod"], &[])
                        .filter(|&d| (100.0..=50_000.0).contains(&d))
                        .map_or(0.0, |d| d * 0.5);
                    let spec = if start_od > 0.0 || end_od > 0.0 {
                        Some(LadderDetailSpec {
                            start_shell_radius_mm: start_od,
                            end_shell_radius_mm: if end_od > 0.0 { end_od } else { start_od },
                            ..Default::default()
                        })
                    } else {
                        None
                    };
                    (raw_start, raw_end, ang, spec, true)
                };

            let has_safety_cage =
                extract_str_any(props, contrast, &["ld_isHavePCH", "has_safety_cage"], &[])
                    .map_or(end_elevation_mm - start_elevation_mm > 2200.0, |v| {
                        v == "1" || v.eq_ignore_ascii_case("true")
                    });
            let has_fall_arrester =
                extract_str_any(props, contrast, &["pv_ladder_fall_arrester"], &["防坠器"])
                    .is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"));
            let intermediate_platform_elevations_mm =
                extract_str_any(props, contrast, &["pv_ladder_platforms"], &["梯间平台标高"])
                    .map(|value| {
                        value
                            .split(',')
                            .filter_map(|part| part.trim().parse::<f64>().ok())
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
            let standard_code =
                extract_str_any(props, contrast, &["pv_ladder_standard"], &["梯子安全标准"])
                    .unwrap_or_default();
            ExtendedAttachmentOutcome {
                kind: AttachmentKind::Ladder {
                    start_elevation_mm,
                    end_elevation_mm,
                    angle_deg,
                    width_mm,
                    is_spiral: name.contains("盘梯"),
                    has_safety_cage,
                    has_fall_arrester,
                    intermediate_platform_elevations_mm,
                    standard_code,
                },
                platform_spec: None,
                ladder_spec,
                att_extra: None,
                abs_elevation_scope,
            }
        }
        // 3250 / 3260 / 3520: 立式操作平台 & 顶平台 & 卧式容器平台 (Platform)
        3250 | 3260 | 3520 => {
            let is_horizontal_vessel = part_type == 3520;
            let is_top_platform = part_type == 3260;
            let elevation_mm = extract_f64_any(
                props,
                contrast,
                &[
                    "g_startHeight",
                    "ld_plateStartHeight",
                    "hc_height",
                    "ld_topHeight",
                    "f_Distance",
                    "HCP_H",
                    "hd_EL",
                    "platform_h",
                ],
                &["平台标高", "标高"],
            )
            .unwrap_or(if is_horizontal_vessel { 700.0 } else { 3000.0 });
            let raw_start = extract_f64_any(
                props,
                contrast,
                &["ed_angle", "ld_plate_StartAngle", "j_angle", "start_angle"],
                &["起始角度", "角度"],
            )
            .unwrap_or(0.0);
            let end_angle = extract_f64_any(
                props,
                contrast,
                &["eda_endAngle", "ld_plate_endAngle", "end_angle"],
                &["结束角度"],
            )
            .unwrap_or(raw_start + 135.0);
            let end_angle2 = extract_f64_any(
                props,
                contrast,
                &["edb_endAangle2", "ld_plate_endAngle2", "end_angle2"],
                &["第二结束角度"],
            );
            let in_type = extract_str_any(
                props,
                contrast,
                &["ec_inType", "ld_inType", "platform_kind"],
                &["入口型式", "平台型式"],
            )
            .unwrap_or_default();
            let (start_angle_deg, sweep_angle_deg) = if is_top_platform || in_type.contains("整圈")
            {
                (raw_start, 360.0)
            } else if in_type.contains("两侧") {
                // 部分平台-两侧进：一翼由 raw_start 正向至 end_angle，另一翼由 raw_start 反向至 end_angle2
                if let Some(ea2) = end_angle2 {
                    let cw = (end_angle - raw_start).rem_euclid(360.0);
                    let ccw = (raw_start - ea2).rem_euclid(360.0);
                    let total = cw + ccw;
                    if total >= 359.0 || (cw < 1e-3 && ccw < 1e-3) {
                        (raw_start, 360.0)
                    } else {
                        (ea2, total.max(45.0))
                    }
                } else {
                    (raw_start, 360.0)
                }
            } else if in_type.contains("右侧进") {
                // 高惠「右侧进」从 ed_angle 顺时针画至 eda_endAngle（如 225° -> 135°），逆时针起角应为 eda_endAngle
                let raw_sw = (raw_start - end_angle).rem_euclid(360.0);
                let sw = if ((raw_start - end_angle).abs() - 360.0).abs() < 1.0 {
                    360.0
                } else {
                    raw_sw.max(45.0)
                };
                (end_angle, sw)
            } else {
                let sw = if ((end_angle - raw_start).abs() - 360.0).abs() < 1.0 {
                    360.0
                } else {
                    (end_angle - raw_start).rem_euclid(360.0).max(45.0)
                };
                (raw_start, sw)
            };

            let hcp_bounds = if is_horizontal_vessel {
                extract_str_any(props, contrast, &["HCP_platformInformation"], &[])
                    .and_then(|s| parse_hcp_platform_bounds(&s))
            } else {
                None
            };
            let width_mm = if is_horizontal_vessel {
                hcp_bounds
                    .map(|(_, _, y0, y1)| (y1 - y0).abs())
                    .or_else(|| {
                        extract_f64_any(
                            props,
                            contrast,
                            &["i_W", "g_W1", "HCP_dpLength", "width"],
                            &["实际宽度", "平台宽", "宽度"],
                        )
                    })
                    .map(|w| w.clamp(600.0, 2600.0))
                    .unwrap_or(1000.0)
            } else {
                extract_f64_any(
                    props,
                    contrast,
                    &[
                        "i_W",
                        "ld_sideLength2",
                        "g_W1",
                        "ld_topW1",
                        "HCP_dpLength",
                        "width",
                    ],
                    &["实际宽度", "平台宽", "宽度"],
                )
                .unwrap_or(1000.0)
            };
            let guardrail_height_mm = extract_f64_any(
                props,
                contrast,
                &["ld_hrHeight", "guardrail_h"],
                &["护栏高度"],
            )
            .unwrap_or(1050.0);

            let top_inner_r = if is_top_platform {
                extract_f64_any(props, contrast, &["f_R1", "ld_topR1"], &["内圈半径"])
                    .filter(|&r| r > 50.0)
                    .unwrap_or(0.0)
            } else {
                0.0
            };
            let ps_angles =
                extract_str_any(props, contrast, &["ld_psAngle"], &[]).unwrap_or_default();
            let ps_dirs =
                extract_str_any(props, contrast, &["ld_psDirection"], &[]).unwrap_or_default();
            let need_plat_spec = is_top_platform
                || hcp_bounds.is_some()
                || !in_type.is_empty()
                || !ps_angles.is_empty();
            let platform_spec = if need_plat_spec {
                let mut spec = PlatformDetailSpec {
                    is_top_platform,
                    top_inner_radius_mm: top_inner_r,
                    ..Default::default()
                };
                if !in_type.is_empty() {
                    spec.platform_kind = in_type;
                }
                if !ps_angles.is_empty() {
                    spec.bracket_angles = ps_angles;
                }
                if !ps_dirs.is_empty() {
                    spec.channel_open_dirs = ps_dirs;
                }
                if let Some((ax0, ax1, y0, y1)) = hcp_bounds {
                    spec.horiz_has_bounds = true;
                    spec.horiz_axial_start_mm = ax0;
                    spec.horiz_axial_end_mm = ax1;
                    spec.horiz_y_min_mm = y0;
                    spec.horiz_y_max_mm = y1;
                }
                Some(spec)
            } else {
                None
            };
            ExtendedAttachmentOutcome {
                kind: AttachmentKind::Platform {
                    elevation_mm,
                    start_angle_deg,
                    sweep_angle_deg,
                    width_mm,
                    guardrail_height_mm,
                    is_horizontal_vessel,
                },
                platform_spec,
                ladder_spec: None,
                att_extra: None,
                abs_elevation_scope: !is_horizontal_vessel,
            }
        }
        // 3310 / 3510: 卧式平台托架梁 / 卧式平台支耳
        3310 | 3510 => {
            let axial_offset_mm =
                extract_f64_any(props, contrast, &["HCPS_X1", "h_lc"], &["定位"]).unwrap_or(1000.0);
            let raw_w = extract_f64_any(
                props,
                contrast,
                &["HCPS_W", "j_W", "HCPS_Length1"],
                &["宽度"],
            )
            .unwrap_or(300.0);
            let support_height_mm = extract_f64_any(
                props,
                contrast,
                &["i_H", "HCPS_distance", "HCPS_Length2"],
                &["高度"],
            )
            .unwrap_or(700.0);
            let y1 = extract_f64_any(props, contrast, &["HCPS_Y1"], &[]);
            let y2 = extract_f64_any(props, contrast, &["HCPS_Y2"], &[]);
            let (bracket_y_mm, span_y) = match (y1, y2) {
                (Some(a), Some(b)) => (0.5 * (a + b), (b - a).abs().max(200.0)),
                _ => (raw_w, raw_w.abs().max(180.0)),
            };
            let extra = AttachmentExtraSpec {
                sub_mode: "HORIZ_BRACKET".to_string(),
                channel_width_mm: span_y,
                pitch_mm: extract_f64_any(props, contrast, &["HCPS_Length2"], &[]).unwrap_or(140.0),
                bracket_y_mm,
                bracket_height_mm: support_height_mm,
                ..Default::default()
            };
            ExtendedAttachmentOutcome {
                kind: AttachmentKind::BracketSupport {
                    count: 1,
                    support_height_mm,
                    base_width_mm: span_y,
                    axial_offset_mm,
                    start_angle_deg: if bracket_y_mm < 0.0 { 270.0 } else { 90.0 },
                    has_repad: true,
                },
                platform_spec: None,
                ladder_spec: None,
                att_extra: Some(extra),
                abs_elevation_scope: false,
            }
        }
        // 3320: 保温支承圈 (InsulationSupportRing)
        3320 => {
            let nh_raw = extract_str_any(
                props,
                contrast,
                &["n_h", "insu_h1", "axial_start"],
                &["起始标高"],
            );
            let axial_start_mm = nh_raw
                .as_deref()
                .and_then(parse_first_f64_str)
                .unwrap_or(1000.0);
            let ring_count =
                extract_f64_any(props, contrast, &["insu_count", "ring_count"], &["圈数"])
                    .map_or(3, |v| (v.round() as u32).clamp(1, 100));
            let ring_spacing_mm =
                extract_f64_any(props, contrast, &["ring_spacing", "insu_h1"], &["圈间距"])
                    .unwrap_or(2500.0);
            let ring_width_mm = extract_f64_any(
                props,
                contrast,
                &["i_w", "insu_detsi"],
                &["支承圈宽度", "宽度"],
            )
            .unwrap_or(60.0);
            let ring_thickness_mm =
                extract_f64_any(props, contrast, &["ia_t1", "thk"], &["厚度"]).unwrap_or(6.0);
            ExtendedAttachmentOutcome::plain(AttachmentKind::InsulationSupportRing {
                axial_start_mm,
                ring_count,
                ring_spacing_mm,
                ring_width_mm,
                ring_thickness_mm,
            })
        }
        // 3370: 基础模板 (BracketSupport)
        3370 => {
            let count = extract_f64_any(
                props,
                contrast,
                &["i_boltnum", "basict_boltNum"],
                &["螺栓数量"],
            )
            .map_or(16, |v| (v.round() as u32).clamp(1, 128));
            let support_height_mm = extract_f64_any(
                props,
                contrast,
                &["l_bottomHeight", "basict_bottomHeight"],
                &["底座高度"],
            )
            .unwrap_or(400.0);
            let start_angle_deg = extract_f64_any(
                props,
                contrast,
                &["basict_lsAngle", "start_angle"],
                &["起始角度"],
            )
            .unwrap_or(0.0);
            ExtendedAttachmentOutcome::plain(AttachmentKind::BracketSupport {
                count,
                support_height_mm,
                base_width_mm: 200.0,
                axial_offset_mm: 0.0,
                start_angle_deg,
                has_repad: true,
            })
        }
        // 3390: 盘管（兼容外半管 / 外螺旋圆管 / 内螺旋盘管）
        3390 => {
            let e1 = extract_f64_any(
                props,
                contrast,
                &["ine", "coil_e1", "axial_start"],
                &["入口定位", "起始位置"],
            );
            let e2 = extract_f64_any(props, contrast, &["oute", "coil_e2"], &["出口定位"]);
            let (axial_start_mm, jacket_length_mm) = match (e1, e2) {
                (Some(a), Some(b)) => (a.min(b), (b - a).abs().max(200.0)),
                (Some(a), None) | (None, Some(a)) => (
                    a,
                    extract_f64_any(props, contrast, &["length"], &["覆盖长度"]).unwrap_or(1800.0),
                ),
                (None, None) => (
                    300.0,
                    extract_f64_any(props, contrast, &["length"], &["覆盖长度"]).unwrap_or(1800.0),
                ),
            };
            let gap_or_pipe_dn_mm = extract_f64_any(
                props,
                contrast,
                &["pipeD", "coil_D", "dn"],
                &["管外径", "公称直径"],
            )
            .unwrap_or(80.0);
            let wall_thickness_mm = extract_f64_any(
                props,
                contrast,
                &["pipet", "coil_t", "abt", "thk"],
                &["壁厚"],
            )
            .unwrap_or(5.0);
            let coil_pitch_mm =
                extract_f64_any(props, contrast, &["pipeDistance", "pitch"], &["螺距"])
                    .unwrap_or(140.0);
            let coil_radius_mm = extract_f64_any(
                props,
                contrast,
                &["coil_R", "R"],
                &["盘管中心半径", "盘管半径"],
            )
            .filter(|&r| r > 40.0)
            .unwrap_or(0.0);
            let face_str = extract_str_any(props, contrast, &["coil_facetype", "facetype"], &[])
                .unwrap_or_default();
            let coil_half_pipe = !(face_str.contains('圆') && !face_str.contains('半'));
            // 根据盘管轨道中心半径与母壳外半径比对区分内盘管 vs 外贴壁盘管
            let coil_inside =
                parent_radius.is_some_and(|r| coil_radius_mm > 40.0 && coil_radius_mm < r - 18.0);
            let in_ang =
                extract_f64_any(props, contrast, &["coil_a1", "inang"], &[]).unwrap_or(0.0);
            let out_ang =
                extract_f64_any(props, contrast, &["coil_a2", "outang"], &[]).unwrap_or(in_ang);
            let extra = AttachmentExtraSpec {
                coil_inside,
                coil_half_pipe,
                coil_radius_mm,
                coil_inlet_angle_deg: in_ang,
                coil_outlet_angle_deg: out_ang,
                ..Default::default()
            };
            ExtendedAttachmentOutcome {
                kind: AttachmentKind::ExternalJacketOrCoil {
                    jacket_kind: JacketKind::HalfPipeCoil,
                    axial_start_mm,
                    jacket_length_mm,
                    gap_or_pipe_dn_mm,
                    wall_thickness_mm,
                    coil_pitch_mm,
                    jacket_radial_gap_mm: None,
                    half_pipe_dn_mm: None,
                },
                platform_spec: None,
                ladder_spec: None,
                att_extra: Some(extra),
                abs_elevation_scope: false,
            }
        }
        // 3401: 储罐盘梯 (Ladder is_spiral=true)
        3401 => {
            let end_elevation_mm = extract_f64_any(
                props,
                contrast,
                &[
                    "topPlatformHeight",
                    "intermediatePlatformHeight",
                    "tkldm_h2",
                    "h_endHeight",
                ],
                &["顶平台高度", "中间平台高度", "结束标高"],
            )
            .unwrap_or(4000.0);
            let angle_deg = extract_f64_any(
                props,
                contrast,
                &["stairEntranceAngle", "ed_angle", "angle"],
                &["盘梯入口角度", "起始角度"],
            )
            .unwrap_or(0.0);
            let width_mm = extract_f64_any(
                props,
                contrast,
                &["stairWidth", "width"],
                &["盘梯宽度", "梯宽"],
            )
            .unwrap_or(600.0);
            let end_angle = extract_f64_any(
                props,
                contrast,
                &["stairEndAngle", "tkldm_stairendangle"],
                &["盘梯出口角度"],
            );
            let ccw_spiral = extract_str_any(props, contrast, &["stairDirection"], &[])
                .is_some_and(|s| s.contains('逆'));
            let rise_angle =
                extract_f64_any(props, contrast, &["stairRiseAngle", "tkldm_stairphi"], &[])
                    .unwrap_or(45.0);
            let ladder_spec = Some(LadderDetailSpec {
                end_angle_deg: end_angle.unwrap_or(0.0),
                has_custom_end_angle: end_angle.is_some(),
                ccw_spiral,
                slope_or_span_hint: rise_angle,
                ..Default::default()
            });
            ExtendedAttachmentOutcome {
                kind: AttachmentKind::Ladder {
                    start_elevation_mm: 0.0,
                    end_elevation_mm,
                    angle_deg,
                    width_mm,
                    is_spiral: true,
                    has_safety_cage: false,
                    has_fall_arrester: false,
                    intermediate_platform_elevations_mm: Vec::new(),
                    standard_code: String::new(),
                },
                platform_spec: None,
                ladder_spec,
                att_extra: None,
                abs_elevation_scope: false,
            }
        }
        // 3430: 储罐螺栓座 (Tkskirt -> BracketSupport)
        3430 => {
            let count = extract_f64_any(
                props,
                contrast,
                &["Tkskirt_boltnumb", "count"],
                &["螺栓数量"],
            )
            .map_or(8, |v| (v.round() as u32).clamp(1, 64));
            let support_height_mm =
                extract_f64_any(props, contrast, &["Tkskirt_l1", "support_h"], &["高度"])
                    .unwrap_or(130.0);
            let base_width_mm =
                extract_f64_any(props, contrast, &["Tkskirt_l2", "base_width"], &["宽度"])
                    .unwrap_or(150.0);
            let start_angle_deg = extract_f64_any(
                props,
                contrast,
                &["ga_StartAngle", "Tkskirt_OOA", "start_angle"],
                &["起始角度"],
            )
            .unwrap_or(22.5);
            let has_repad =
                extract_str_any(props, contrast, &["Tkskirt_isPad"], &[]).is_none_or(|v| v != "0");
            ExtendedAttachmentOutcome::plain(AttachmentKind::BracketSupport {
                count,
                support_height_mm,
                base_width_mm,
                axial_offset_mm: 0.0,
                start_angle_deg,
                has_repad,
            })
        }
        // 3460: 内部斜梯 (InsideLadder -> 容器内部检修斜梯)
        3460 => {
            let axial_offset_mm = extract_f64_any(
                props,
                contrast,
                &["InsideLadder_startL", "axial_offset"],
                &["起始位置", "定位"],
            )
            .unwrap_or(500.0);
            let angle_deg = extract_f64_any(props, contrast, &["angle"], &["方位角", "安装角度"])
                .unwrap_or(0.0);
            let size_mm = extract_f64_any(
                props,
                contrast,
                &["DInsideLadder_W1", "width"],
                &["梯宽", "宽度"],
            )
            .unwrap_or(450.0);
            let thickness_mm =
                extract_f64_any(props, contrast, &["InsideLadder_MT", "thk"], &["厚度"])
                    .unwrap_or(10.0);
            let slope_deg = extract_f64_any(props, contrast, &["InsideLadder_alf"], &[])
                .unwrap_or(45.0)
                .clamp(20.0, 75.0);
            let extra = AttachmentExtraSpec {
                slope_deg,
                channel_width_mm: parent_radius.map_or(1200.0, |r| (r * 1.55).clamp(400.0, 3200.0)),
                ..Default::default()
            };
            ExtendedAttachmentOutcome {
                kind: AttachmentKind::InternalBaffleOrPipe {
                    baffle_kind: InternalBaffleKind::InternalSlopeLadder,
                    axial_offset_mm,
                    angle_deg,
                    size_mm,
                    thickness_mm,
                },
                platform_spec: None,
                ladder_spec: None,
                att_extra: Some(extra),
                abs_elevation_scope: false,
            }
        }
        // 3490: 内部梯子把手 (PreWeldClip)
        3490 => {
            let n1 =
                extract_f64_any(props, contrast, &["insideh_n1"], &["上部梯棍数量"]).unwrap_or(2.0);
            let n2 =
                extract_f64_any(props, contrast, &["insideh_n2"], &["下部梯棍数量"]).unwrap_or(2.0);
            let count = ((n1 + n2).round() as u32).clamp(1, 32);
            let clip_width_mm =
                extract_f64_any(props, contrast, &["insideh_W1"], &[]).unwrap_or(200.0);
            let clip_height_mm =
                extract_f64_any(props, contrast, &["insideh_H1"], &[]).unwrap_or(100.0);
            ExtendedAttachmentOutcome::plain(AttachmentKind::PreWeldClip {
                count,
                latitude_deg: 0.0,
                clip_width_mm,
                clip_height_mm,
                azimuths_deg: Vec::new(),
            })
        }
        // 3550: 螺旋板 (夹套螺旋导流板)
        3550 => {
            let angle_deg = extract_f64_any(
                props,
                contrast,
                &["SpiralBaffle_startang", "angle"],
                &["起始角度"],
            )
            .unwrap_or(0.0);
            let size_mm = extract_f64_any(
                props,
                contrast,
                &["SpiralBaffle_B", "SpiralBaffle_p", "size"],
                &["宽度", "螺距"],
            )
            .unwrap_or(60.0);
            let thickness_mm =
                extract_f64_any(props, contrast, &["SpiralBaffle_T", "thk"], &["厚度"])
                    .unwrap_or(8.0);
            let pitch_mm =
                extract_f64_any(props, contrast, &["SpiralBaffle_p"], &[]).unwrap_or(120.0);
            let channel_width_mm = extract_f64_any(props, contrast, &["SpiralBaffle_L"], &[])
                .or(parent_cylinder_len)
                .unwrap_or(2000.0);
            let count_hint = extract_f64_any(props, contrast, &["SpiralBaffle_nc"], &[])
                .map_or(8, |v| (v.round() as u32).clamp(1, 100));
            let secondary_od_mm =
                extract_f64_any(props, contrast, &["SpiralBaffle_od"], &[]).unwrap_or(0.0);
            let extra = AttachmentExtraSpec {
                pitch_mm,
                channel_width_mm,
                count_hint,
                secondary_od_mm,
                ..Default::default()
            };
            ExtendedAttachmentOutcome {
                kind: AttachmentKind::InternalBaffleOrPipe {
                    baffle_kind: InternalBaffleKind::JacketHelicalBaffle,
                    axial_offset_mm: 0.0,
                    angle_deg,
                    size_mm,
                    thickness_mm,
                },
                platform_spec: None,
                ladder_spec: None,
                att_extra: Some(extra),
                abs_elevation_scope: false,
            }
        }
        // 3600: 圆形视镜 (SightGlass Circular)
        3600 => {
            let dn_mm = extract_f64_any(props, contrast, &["CSG_DN", "dn"], &["DN", "公称直径"])
                .unwrap_or(150.0);
            let pn_mpa = extract_f64_any(props, contrast, &["CSG_PN", "pn"], &["PN", "公称压力"])
                .unwrap_or(0.6);
            let angle_deg =
                extract_f64_any(props, contrast, &["CSG_angle", "angle"], &["角度"]).unwrap_or(0.0);
            let axial_offset_mm = extract_f64_any(
                props,
                contrast,
                &["CSG_start", "CSG_assemblyY", "axial_offset"],
                &["距离起始", "轴向位置"],
            )
            .unwrap_or(350.0);
            let projection_mm = extract_f64_any(props, contrast, &["CSG_assemblyX"], &[])
                .or_else(|| {
                    let l1 = extract_f64_any(props, contrast, &["CSG_L1"], &[]).unwrap_or(75.0);
                    parent_radius.map(|r| r + l1)
                })
                .unwrap_or(1000.0);
            let glass_material = extract_str_any(
                props,
                contrast,
                &["pv_glass_material"],
                &["视镜玻璃材质", "玻璃材质"],
            )
            .unwrap_or_default();
            let flange_material = extract_str_any(
                props,
                contrast,
                &["pv_flange_material"],
                &["视镜法兰材质", "法兰材质"],
            )
            .unwrap_or_default();
            ExtendedAttachmentOutcome::plain(AttachmentKind::SightGlass {
                glass_kind: SightGlassKind::Circular,
                dn_mm,
                slot_length_mm: 0.0,
                projection_mm,
                axial_offset_mm,
                angle_deg,
                pn_mpa,
                glass_material,
                flange_material,
            })
        }
        // 3640: 筒体隔板 (ShellOverflowBaffle)
        3640 => {
            let axial_offset_mm = extract_f64_any(
                props,
                contrast,
                &["Liquidbaffle_loc", "axial_offset"],
                &["定位", "轴向位置"],
            )
            .unwrap_or(500.0);
            let angle_deg =
                extract_f64_any(props, contrast, &["Liquidbaffle_angle", "angle"], &["角度"])
                    .unwrap_or(180.0);
            let size_mm = extract_f64_any(
                props,
                contrast,
                &["Liquidbaffle_H", "Liquidbaffle_id", "size"],
                &["高度", "直径"],
            )
            .unwrap_or(500.0);
            let thickness_mm =
                extract_f64_any(props, contrast, &["Liquidbaffle_THK", "thk"], &["厚度"])
                    .unwrap_or(10.0);
            ExtendedAttachmentOutcome::plain(AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::ShellOverflowBaffle,
                axial_offset_mm,
                angle_deg,
                size_mm,
                thickness_mm,
            })
        }
        // 3670: 纵向分程隔板 (LongitudinalBaffle)
        3670 => {
            // 保留负向搭接偏移（如 -155 使分程板紧贴前端管板端面），不能随意 .abs() 反转偏移方向
            let axial_offset_mm =
                extract_f64_any(props, contrast, &["ltb_loc", "axial_offset"], &["定位"])
                    .unwrap_or(0.0);
            let size_mm = extract_f64_any(
                props,
                contrast,
                &["ltb_W1", "ltb_id", "size"],
                &["宽度", "直径"],
            )
            .unwrap_or(500.0);
            let thickness_mm =
                extract_f64_any(props, contrast, &["ltb_T1", "thk"], &["厚度"]).unwrap_or(10.0);
            let length_mm = extract_f64_any(
                props,
                contrast,
                &["ltb_L1", "ltb_L5", "ltb_len"],
                &["隔板长度", "长度"],
            )
            .or(parent_cylinder_len)
            .unwrap_or(2000.0);
            let angle_deg =
                extract_str_any(props, contrast, &["ltb_orientation"], &[]).map_or(0.0, |s| {
                    if s.contains('横') || s.contains('平') {
                        0.0
                    } else {
                        90.0
                    }
                });
            let extra = AttachmentExtraSpec {
                channel_width_mm: length_mm,
                ..Default::default()
            };
            ExtendedAttachmentOutcome {
                kind: AttachmentKind::InternalBaffleOrPipe {
                    baffle_kind: InternalBaffleKind::LongitudinalBaffle,
                    axial_offset_mm,
                    angle_deg,
                    size_mm,
                    thickness_mm,
                },
                platform_spec: None,
                ladder_spec: None,
                att_extra: Some(extra),
                abs_elevation_scope: false,
            }
        }
        _ => ExtendedAttachmentOutcome::plain(AttachmentKind::Nozzle {
            dn_mm: 50.0,
            projection_mm: 200.0,
            wall_thickness_mm: 4.5,
            axial_offset_mm: 100.0,
            angle_deg: 0.0,
            has_repad: false,
            pn_mpa: 2.5,
            is_manhole: false,
            flange_spec: Default::default(),
        }),
    }
}
