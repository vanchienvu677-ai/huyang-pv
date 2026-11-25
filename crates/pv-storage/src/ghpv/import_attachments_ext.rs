//! GHPV V2.1 附属件节点（kind=3）扩展类型转换器（吊耳/加强圈/支座/铭牌/梯子/平台/盘管/视镜/隔板等）

use super::*;
use pv_model::{
    AttachmentKind, InternalBaffleKind, JacketKind, LiftingLugKind, SightGlassKind,
};

/// 转换扩展附属件类型（3060 及以上各类型及兜底占位）
pub(super) fn convert_extended_attachment_kind(
    part_type: u32,
    name: &str,
    props: &HashMap<String, GhpvProperty>,
    contrast: Option<&HashMap<String, String>>,
    parent_cylinder_len: Option<f64>,
    parent_radius: Option<f64>,
) -> AttachmentKind {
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
                &["i_LiftingWeight", "sp_LiftingLoad", "lp_ratedWeight", "tl_ratedWeight", "load_ton"],
                &["单个吊重(吨)", "额定吊重"],
            )
            .unwrap_or(10.0);
            let default_count = if part_type == 3350 { 1 } else { 2 };
            let count = extract_f64_any(
                props,
                contrast,
                &["lp_num", "tl_num", "count"],
                &["数量"],
            )
            .map_or(default_count, |v| (v.round() as u32).clamp(1, 16));
            let direct_axial = extract_f64_any(
                props,
                contrast,
                &["ax_loc", "lp_startl", "tl_startl", "sp_startl", "axial_offset"],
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
                &["ax_alf", "lp_angle2", "tl_angle", "sp_start_angle", "start_angle"],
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
            AttachmentKind::LiftingLug {
                lug_kind,
                count,
                rated_load_ton,
                axial_offset_mm,
                start_angle_deg,
                projection_mm,
            }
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
            let axial_offset_mm = extract_str_any(
                props,
                contrast,
                &["sr_E", "axial_offset"],
                &["轴向位置"],
            )
            .and_then(|s| parse_first_f64_str(&s))
            .unwrap_or(500.0);
            let profile_kind = extract_str_any(props, contrast, &["sr_type"], &["型钢类型"])
                .unwrap_or_else(|| "扁钢".to_string());
            let section_model = extract_str_any(props, contrast, &["sr_size", "g_size", "size"], &["规格"])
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
            AttachmentKind::StiffeningRing {
                axial_offset_mm,
                height_mm: h,
                thickness_mm: t,
                section,
            }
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
            AttachmentKind::BracketSupport {
                count: 4,
                support_height_mm,
                base_width_mm: 200.0,
                axial_offset_mm: 250.0,
                start_angle_deg,
                has_repad: true,
            }
        }
        // 3190: 铭牌 (NameplateAndGround)
        3190 => {
            let axial_offset_mm = extract_f64_any(
                props,
                contrast,
                &["np_loc", "axial_offset"],
                &["轴向位置"],
            )
            .unwrap_or(1200.0);
            let angle_deg = extract_f64_any(
                props,
                contrast,
                &["np_angle", "angle"],
                &["方位角", "角度"],
            )
            .unwrap_or(0.0);
            let insulation_thickness_mm = extract_f64_any(
                props,
                contrast,
                &["np_H", "ea_tt", "insulation_thk"],
                &["保温厚度"],
            )
            .unwrap_or(60.0);
            AttachmentKind::NameplateAndGround {
                axial_offset_mm,
                angle_deg,
                insulation_thickness_mm,
                has_ground_lug: true,
            }
        }
        // 3240 / 3270: 立式直梯/盘梯 与 卧式容器梯子 (Ladder)
        3240 | 3270 => {
            let start_elevation_mm = extract_f64_any(
                props,
                contrast,
                &["g_startHeight", "start_h"],
                &["起始标高", "标高"],
            )
            .unwrap_or(0.0);
            let end_elevation_mm = extract_f64_any(
                props,
                contrast,
                &["h_endHeight", "end_h"],
                &["结束标高"],
            )
            .unwrap_or(4000.0);
            let width_mm = extract_f64_any(props, contrast, &["ld_W", "width"], &["梯宽", "宽度"])
                .unwrap_or(500.0);
            let angle_deg = if part_type == 3270 {
                // 卧式梯子按 ed_Direction (1/3) 与 ec_Yp 符号映射至前/后侧方位
                let yp = extract_f64_any(props, contrast, &["ec_Yp", "ld_Yp"], &[]).unwrap_or(0.0);
                if yp < 0.0 { 270.0 } else { 90.0 }
            } else {
                extract_f64_any(props, contrast, &["ed_angle", "ld_angle", "angle"], &["起始角度", "角度"])
                    .unwrap_or(0.0)
            };
            let has_safety_cage = extract_str_any(
                props,
                contrast,
                &["ld_isHavePCH", "has_safety_cage"],
                &[],
            )
            .map_or(end_elevation_mm - start_elevation_mm > 2200.0, |v| {
                v == "1" || v.eq_ignore_ascii_case("true")
            });
            AttachmentKind::Ladder {
                start_elevation_mm,
                end_elevation_mm,
                angle_deg,
                width_mm,
                is_spiral: name.contains("盘梯"),
                has_safety_cage,
            }
        }
        // 3250 / 3260 / 3520: 立式操作平台 & 卧式容器平台 (Platform)
        3250 | 3260 | 3520 => {
            let is_horizontal_vessel = part_type == 3520;
            let elevation_mm = extract_f64_any(
                props,
                contrast,
                &["g_startHeight", "f_Distance", "HCP_H", "hc_height", "hd_EL", "platform_h"],
                &["平台标高", "标高"],
            )
            .unwrap_or(if is_horizontal_vessel { 700.0 } else { 3000.0 });
            let raw_start = extract_f64_any(
                props,
                contrast,
                &["ed_angle", "j_angle", "start_angle"],
                &["起始角度", "角度"],
            )
            .unwrap_or(0.0);
            let end_angle = extract_f64_any(
                props,
                contrast,
                &["eda_endAngle", "end_angle"],
                &["结束角度"],
            )
            .unwrap_or(raw_start + 135.0);
            let in_type = extract_str_any(
                props,
                contrast,
                &["ec_inType", "platform_kind"],
                &["入口型式", "平台型式"],
            )
            .unwrap_or_default();
            let (start_angle_deg, sweep_angle_deg) = if in_type.contains("整圈") {
                (raw_start, 360.0)
            } else if in_type.contains("右侧进") {
                // 高惠「右侧进」从 ed_angle 顺时针画至 eda_endAngle（如 225° -> 135°），逆时针起角应为 eda_endAngle
                let sw = (raw_start - end_angle).rem_euclid(360.0).max(45.0);
                (end_angle, sw)
            } else {
                let sw = (end_angle - raw_start).rem_euclid(360.0).max(45.0);
                (raw_start, sw)
            };
            let width_mm = if is_horizontal_vessel {
                extract_str_any(props, contrast, &["HCP_platformInformation"], &[])
                    .and_then(|s| parse_hcp_platform_width(&s))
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
                    &["i_W", "g_W1", "HCP_dpLength", "width"],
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
            AttachmentKind::Platform {
                elevation_mm,
                start_angle_deg,
                sweep_angle_deg,
                width_mm,
                guardrail_height_mm,
                is_horizontal_vessel,
            }
        }
        // 3310 / 3510: 卧式平台托架梁 / 卧式平台支耳
        3310 | 3510 => {
            let axial_offset_mm = extract_f64_any(props, contrast, &["HCPS_X1", "h_lc"], &["定位"]).unwrap_or(1000.0);
            let base_width_mm = extract_f64_any(props, contrast, &["HCPS_W", "j_W"], &["宽度"]).unwrap_or(300.0);
            let support_height_mm = extract_f64_any(props, contrast, &["i_H", "HCPS_Length2"], &["高度"]).unwrap_or(400.0);
            AttachmentKind::BracketSupport {
                count: 1,
                support_height_mm,
                base_width_mm,
                axial_offset_mm,
                start_angle_deg: 0.0,
                has_repad: true,
            }
        }
        // 3320: 保温支承圈 (InsulationSupportRing)
        3320 => {
            let nh_raw = extract_str_any(props, contrast, &["n_h", "insu_h1", "axial_start"], &["起始标高"]);
            let axial_start_mm = nh_raw
                .as_deref()
                .and_then(parse_first_f64_str)
                .unwrap_or(1000.0);
            let ring_count = extract_f64_any(
                props,
                contrast,
                &["insu_count", "ring_count"],
                &["圈数"],
            )
            .map_or(3, |v| (v.round() as u32).clamp(1, 100));
            let ring_spacing_mm = extract_f64_any(
                props,
                contrast,
                &["ring_spacing", "insu_h1"],
                &["圈间距"],
            )
            .unwrap_or(2500.0);
            let ring_width_mm = extract_f64_any(
                props,
                contrast,
                &["i_w", "insu_detsi"],
                &["支承圈宽度", "宽度"],
            )
            .unwrap_or(60.0);
            let ring_thickness_mm = extract_f64_any(
                props,
                contrast,
                &["ia_t1", "thk"],
                &["厚度"],
            )
            .unwrap_or(6.0);
            AttachmentKind::InsulationSupportRing {
                axial_start_mm,
                ring_count,
                ring_spacing_mm,
                ring_width_mm,
                ring_thickness_mm,
            }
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
            AttachmentKind::BracketSupport {
                count,
                support_height_mm,
                base_width_mm: 200.0,
                axial_offset_mm: 0.0,
                start_angle_deg,
                has_repad: true,
            }
        }
        // 3390: 外半管盘管/夹套 (ExternalJacketOrCoil)
        3390 => {
            let axial_start_mm = extract_f64_any(
                props,
                contrast,
                &["ine", "axial_start"],
                &["入口定位", "起始位置"],
            )
            .unwrap_or(300.0);
            let axial_end = extract_f64_any(
                props,
                contrast,
                &["oute"],
                &["出口定位"],
            );
            let jacket_length_mm = axial_end
                .map(|e| (e - axial_start_mm).abs().max(300.0))
                .or_else(|| extract_f64_any(props, contrast, &["length"], &["覆盖长度"]))
                .unwrap_or(1800.0);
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
                &["pipet", "abt", "thk"],
                &["壁厚"],
            )
            .unwrap_or(5.0);
            let coil_pitch_mm = extract_f64_any(
                props,
                contrast,
                &["pipeDistance", "pitch"],
                &["螺距"],
            )
            .unwrap_or(140.0);
            AttachmentKind::ExternalJacketOrCoil {
                jacket_kind: JacketKind::HalfPipeCoil,
                axial_start_mm,
                jacket_length_mm,
                gap_or_pipe_dn_mm,
                wall_thickness_mm,
                coil_pitch_mm,
            }
        }
        // 3401: 储罐盘梯 (Ladder is_spiral=true)
        3401 => {
            let end_elevation_mm = extract_f64_any(
                props,
                contrast,
                &["topPlatformHeight", "intermediatePlatformHeight", "h_endHeight"],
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
            AttachmentKind::Ladder {
                start_elevation_mm: 0.0,
                end_elevation_mm,
                angle_deg,
                width_mm,
                is_spiral: true,
                has_safety_cage: false,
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
            let support_height_mm = extract_f64_any(
                props,
                contrast,
                &["Tkskirt_l1", "support_h"],
                &["高度"],
            )
            .unwrap_or(130.0);
            let base_width_mm = extract_f64_any(
                props,
                contrast,
                &["Tkskirt_l2", "base_width"],
                &["宽度"],
            )
            .unwrap_or(150.0);
            let start_angle_deg = extract_f64_any(
                props,
                contrast,
                &["ga_StartAngle", "Tkskirt_OOA", "start_angle"],
                &["起始角度"],
            )
            .unwrap_or(22.5);
            let has_repad = extract_str_any(props, contrast, &["Tkskirt_isPad"], &[])
                .is_none_or(|v| v != "0");
            AttachmentKind::BracketSupport {
                count,
                support_height_mm,
                base_width_mm,
                axial_offset_mm: 0.0,
                start_angle_deg,
                has_repad,
            }
        }
        // 3460: 内部斜梯 (InsideLadder -> 容器内件，不画到壳体外壁)
        3460 => {
            let axial_offset_mm = extract_f64_any(
                props,
                contrast,
                &["InsideLadder_startL", "axial_offset"],
                &["起始位置", "定位"],
            )
            .unwrap_or(500.0);
            let angle_deg = extract_f64_any(
                props,
                contrast,
                &["InsideLadder_alf", "angle"],
                &["角度", "方位角"],
            )
            .unwrap_or(0.0);
            let size_mm = extract_f64_any(
                props,
                contrast,
                &["DInsideLadder_W1", "width"],
                &["梯宽", "宽度"],
            )
            .unwrap_or(450.0);
            let thickness_mm = extract_f64_any(
                props,
                contrast,
                &["InsideLadder_MT", "thk"],
                &["厚度"],
            )
            .unwrap_or(10.0);
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::ImpingementPlate,
                axial_offset_mm,
                angle_deg,
                size_mm,
                thickness_mm,
            }
        }
        // 3490: 内部梯子把手 (PreWeldClip)
        3490 => {
            let n1 = extract_f64_any(props, contrast, &["insideh_n1"], &["上部梯棍数量"]).unwrap_or(2.0);
            let n2 = extract_f64_any(props, contrast, &["insideh_n2"], &["下部梯棍数量"]).unwrap_or(2.0);
            let count = ((n1 + n2).round() as u32).clamp(1, 32);
            let clip_width_mm = extract_f64_any(props, contrast, &["insideh_W1"], &[]).unwrap_or(200.0);
            let clip_height_mm = extract_f64_any(props, contrast, &["insideh_H1"], &[]).unwrap_or(100.0);
            AttachmentKind::PreWeldClip {
                count,
                latitude_deg: 0.0,
                clip_width_mm,
                clip_height_mm,
                azimuths_deg: Vec::new(),
            }
        }
        // 3550: 螺旋板 (InternalBaffleOrPipe HelicalGuideVane)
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
            let thickness_mm = extract_f64_any(
                props,
                contrast,
                &["SpiralBaffle_T", "thk"],
                &["厚度"],
            )
            .unwrap_or(8.0);
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::HelicalGuideVane,
                axial_offset_mm: 0.0,
                angle_deg,
                size_mm,
                thickness_mm,
            }
        }
        // 3600: 圆形视镜 (SightGlass Circular)
        3600 => {
            let dn_mm = extract_f64_any(props, contrast, &["CSG_DN", "dn"], &["DN", "公称直径"])
                .unwrap_or(150.0);
            let pn_mpa = extract_f64_any(props, contrast, &["CSG_PN", "pn"], &["PN", "公称压力"])
                .unwrap_or(0.6);
            let angle_deg = extract_f64_any(props, contrast, &["CSG_angle", "angle"], &["角度"])
                .unwrap_or(0.0);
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
            AttachmentKind::SightGlass {
                glass_kind: SightGlassKind::Circular,
                dn_mm,
                slot_length_mm: 0.0,
                projection_mm,
                axial_offset_mm,
                angle_deg,
                pn_mpa,
            }
        }
        // 3640: 筒体隔板 (Liquidbaffle)
        3640 => {
            let axial_offset_mm = extract_f64_any(
                props,
                contrast,
                &["Liquidbaffle_loc", "axial_offset"],
                &["定位", "轴向位置"],
            )
            .unwrap_or(500.0);
            let angle_deg = extract_f64_any(
                props,
                contrast,
                &["Liquidbaffle_angle", "angle"],
                &["角度"],
            )
            .unwrap_or(0.0);
            let size_mm = extract_f64_any(
                props,
                contrast,
                &["Liquidbaffle_H", "Liquidbaffle_id", "size"],
                &["高度", "直径"],
            )
            .unwrap_or(500.0);
            let thickness_mm = extract_f64_any(
                props,
                contrast,
                &["Liquidbaffle_THK", "thk"],
                &["厚度"],
            )
            .unwrap_or(10.0);
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::ImpingementPlate,
                axial_offset_mm,
                angle_deg,
                size_mm,
                thickness_mm,
            }
        }
        // 3670: 纵向分程隔板 (LongitudinalBaffle)
        3670 => {
            let axial_offset_mm = extract_f64_any(
                props,
                contrast,
                &["ltb_loc", "axial_offset"],
                &["定位"],
            )
            .map(f64::abs)
            .unwrap_or(0.0);
            let size_mm = extract_f64_any(
                props,
                contrast,
                &["ltb_W1", "ltb_id", "size"],
                &["宽度", "直径"],
            )
            .unwrap_or(500.0);
            let thickness_mm = extract_f64_any(
                props,
                contrast,
                &["ltb_T1", "thk"],
                &["厚度"],
            )
            .unwrap_or(10.0);
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::ImpingementPlate,
                axial_offset_mm,
                angle_deg: 0.0,
                size_mm,
                thickness_mm,
            }
        }
        _ => AttachmentKind::Nozzle {
            dn_mm: 50.0,
            projection_mm: 200.0,
            wall_thickness_mm: 4.5,
            axial_offset_mm: 100.0,
            angle_deg: 0.0,
            has_repad: false,
            pn_mpa: 2.5,
            is_manhole: false,
            flange_spec: Default::default(),
        },
    }
}
