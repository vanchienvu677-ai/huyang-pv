//! GHPV V2.1 附属件节点（kind=3）到 `Attachment` 的转换器

use super::import::format_ghpv_metadata_summary;
use super::*;
use pv_model::{
    Attachment, AttachmentKind, InternalBaffleKind, JacketKind, LegType, LiftingLugKind,
    MfgStatus, NodeId, NozzleFlangeSpec, PartVisual, SightGlassKind, TowerInternalKind,
    TubeBundleKind,
};

/// 将附属件节点（kind=3）转换为 `Attachment`
pub(super) fn convert_attachment_node<F: FnMut() -> NodeId>(
    node: &GhpvNode,
    parent_cylinder_len: Option<f64>,
    parent_radius: Option<f64>,
    is_parent_head: bool,
    att_index: usize,
    alloc_id: &mut F,
) -> Option<Attachment> {
    let mut name = node.name.clone().unwrap_or_default();
    let part_type = node.part_type.unwrap_or(3030);
    let props = node.additional_data.clone().unwrap_or_default();
    let contrast = node.contrast.as_ref();

    let material = extract_str_any(
        &props,
        contrast,
        &["Material", "material", "att_gbfl_mat", "Pipe_material"],
        &["材料", "材质", "接管材质"],
    )
    .unwrap_or_else(|| "16MnⅡ".to_string());

    let density_kg_m3 = extract_f64_any(
        &props,
        contrast,
        &["MaterialDensity", "density", "Pipe_density"],
        &["材料密度", "密度"],
    )
    .map_or(7850.0, |d| if d < 50.0 { d * 1000.0 } else { d });

    let visual = PartVisual::rgb(230, 207, 46);

    let kind = match part_type {
        // 3030: 工艺接管/人孔 (Nozzle)
        3030 => {
            let dn_mm = extract_f64_any(
                &props,
                contrast,
                &["sso_dns", "dn", "att_gbfl_dn"],
                &["公称直径", "公称通径", "DN", "管口规格"],
            )
            .unwrap_or(50.0);

            // PN：原值经既有近似规则换算（Class 磅级×0.006895 / bar×0.1），审计侧以 ConstantAssumed 告警；原值同时用于 Class 等级
            let raw_pn = extract_f64_any(
                &props,
                contrast,
                &["sso_pn", "pn", "att_gbfl_pn"],
                &["公称压力", "压力等级", "PN"],
            );
            let pn_mpa = raw_pn.map_or(1.6, |p| nozzle_pressure_to_mpa(p).0);

            let angle_deg = extract_f64_any(
                &props,
                contrast,
                &["att_gbfl_alf", "alf", "angle"],
                &["管口方位", "方位角", "角度"],
            )
            .unwrap_or(0.0);

            let is_head_nozzle = is_parent_head
                || extract_str_any(&props, contrast, &["rgNozzleFlangePosition"], &[])
                    .is_some_and(|v| v == "1");

            let projection_mm = if let Some(center_proj) = extract_f64_any(
                &props,
                contrast,
                &["center_projection_mm"],
                &["中心外伸高度"],
            ) {
                center_proj
            } else {
                let raw_outl = extract_f64_any(
                    &props,
                    contrast,
                    &["att_gbfl_outl", "L1", "outl", "projection"],
                    &["外伸长度L1", "外伸长度", "外伸长"],
                )
                .unwrap_or(250.0);
                // 封头轴向接管的 att_gbfl_outl / L1 原生即自封头切线起算；仅筒体等径向接管需叠加母壳外半径
                if is_head_nozzle {
                    raw_outl
                } else if let Some(r) = parent_radius
                    && r > 50.0
                    && raw_outl <= r + 50.0
                {
                    r + raw_outl.max(100.0)
                } else {
                    raw_outl
                }
            };

            let sub_pipe_thk = node
                .children
                .as_deref()
                .unwrap_or_default()
                .iter()
                .find_map(|sub| {
                    sub.additional_data.as_ref().and_then(|p| {
                        extract_f64_by_label_or_key(p, "g_PipeThickness", "接管壁厚")
                            .or_else(|| extract_f64(p, "thk"))
                    })
                });
            let wall_thickness_mm = sub_pipe_thk
                .or_else(|| {
                    extract_f64_any(
                        &props,
                        contrast,
                        &["abt", "thk", "wall_thk", "pipe_thk"],
                        &["接管厚度", "壁厚", "厚度"],
                    )
                })
                .unwrap_or(6.0);

            let direct_axial = extract_nozzle_axial_offset(&props, contrast, is_head_nozzle)
                .map(|ax| {
                    if !is_head_nozzle
                        && ax < 0.0
                        && let Some(cyl_len) = parent_cylinder_len
                    {
                        (cyl_len + ax).max(0.0)
                    } else {
                        ax
                    }
                });

            let loc_axial = node.ax3_loc.map(|pt| {
                let arr = pt.to_array();
                if arr[0].abs() > 0.001 {
                    arr[0].abs()
                } else if arr[2].abs() > 0.001 {
                    arr[2].abs()
                } else {
                    0.0
                }
            }).filter(|&d| d > 1.0);

            let default_nozzle_loc = if is_head_nozzle {
                0.0
            } else if let Some(cyl_len) = parent_cylinder_len && cyl_len > 100.0 {
                let step = (cyl_len * 0.6) / 5.0;
                ((cyl_len * 0.2) + (att_index as f64) * step).min(cyl_len - 100.0).max(100.0)
            } else {
                150.0 + (att_index as f64) * 200.0
            };
            let axial_offset_mm = direct_axial.or(loc_axial).unwrap_or(default_nozzle_loc);

            let is_manhole = name.starts_with('M')
                || name.contains("人孔")
                || dn_mm >= 450.0
                || contrast.and_then(|c| c.get("is_manholes")).is_some_and(|v| v == "1")
                || (props
                    .get("is_manholes")
                    .and_then(|p| p.value.as_deref()) == Some("1"));

            let has_repad = node.children.as_deref().unwrap_or_default().iter().any(|c| {
                c.name.as_deref().is_some_and(|n| n.contains("补强圈") || n.contains("repad"))
            }) || props.contains_key("repad")
                || extract_str_any(&props, contrast, &["att_gbfl_reintp"], &["带补强圈"])
                    .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                || contrast.and_then(|c| c.get("att_gbfl_padod")).is_some_and(|v| !v.trim().is_empty());

            // R2：管法兰标准 / 型式 / 密封面 / Class / 法兰材料 / 补强圈材料 / 内伸 / 偏心 / 盲板 / 弯头——
            // 数据真实键优先（att_gbfl_stand / att_gbfl_tpandface / flange_mt / ReinforcingPad_mt / att_gbfl_inl /
            // att_gbfl_e / att_gbfl_withbl / att_gbfl_eblowna），旧导出键回退；全部未命中时保持模型默认
            let mut flange_spec = NozzleFlangeSpec::default();
            if let Some(std) =
                extract_str_any(&props, contrast, NOZZLE_FLANGE_STANDARD_KEYS, &["法兰标准"])
                && !std.trim().is_empty()
            {
                flange_spec.standard = std;
            }
            if let Some((flange_type, facing)) = extract_flange_type_and_face(&props, contrast) {
                flange_spec.flange_type = flange_type;
                flange_spec.facing = facing;
            }
            if let Some(ft) = extract_str_any(
                &props,
                contrast,
                NOZZLE_FLANGE_TYPE_KEYS,
                &["法兰型式"],
            ) && !ft.trim().is_empty()
            {
                flange_spec.flange_type = ft;
            }
            if let Some(fc) = extract_str_any(
                &props,
                contrast,
                NOZZLE_FLANGE_FACING_KEYS,
                &["密封面", "密封面型式"],
            ) && !fc.trim().is_empty()
            {
                flange_spec.facing = fc;
            }
            // Class 美标压力等级：旧键 att_gbfl_cl 优先；否则 PN 原值 ≥100 即 Class 磅级数值（PN 系列 ≤40 → None）
            flange_spec.class_rating = extract_str_any(
                &props,
                contrast,
                NOZZLE_CLASS_KEYS,
                &["Class压力等级"],
            )
            .and_then(|cl| cl.trim().parse::<u32>().ok())
            .or_else(|| raw_pn.filter(|p| *p >= 100.0).map(|p| p.round() as u32));
            if let Some(fm) = extract_str_any(
                &props,
                contrast,
                NOZZLE_FLANGE_MATERIAL_KEYS,
                &["法兰材料"],
            ) && !fm.trim().is_empty()
            {
                flange_spec.flange_material = fm;
            }
            if let Some(rm) = extract_str_any(
                &props,
                contrast,
                NOZZLE_REPAD_MATERIAL_KEYS,
                &["补强圈材料"],
            ) && !rm.trim().is_empty()
            {
                flange_spec.repad_material = rm;
            }
            if let Some(l2) = extract_f64_any(
                &props,
                contrast,
                NOZZLE_INTERNAL_PROJECTION_KEYS,
                &["内伸长度L2", "内伸长度"],
            ) {
                flange_spec.internal_projection_mm = l2.max(0.0);
            }
            if let Some(ecc) =
                extract_f64_any(&props, contrast, NOZZLE_ECCENTRICITY_KEYS, &["偏心距E"])
            {
                flange_spec.eccentricity_mm = ecc;
            }
            flange_spec.has_blind_flange = extract_str_any(
                &props,
                contrast,
                NOZZLE_BLIND_FLANGE_KEYS,
                &["配对法兰盖", "配对法兰"],
            )
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
            flange_spec.has_elbow = extract_str_any(
                &props,
                contrast,
                NOZZLE_ELBOW_KEYS,
                &["90度弯头", "带弯头"],
            )
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));

            AttachmentKind::Nozzle {
                dn_mm,
                projection_mm,
                wall_thickness_mm,
                axial_offset_mm,
                angle_deg,
                has_repad,
                pn_mpa,
                is_manhole,
                flange_spec,
            }
        }
        // 3050: 鞍式支座 (Saddle)
        3050 => {
            let width_mm = extract_f64_any(
                &props,
                contrast,
                &["j_BaseplateWidth", "az_b1", "width"],
                &["底板宽度", "底板宽", "宽度"],
            )
            .unwrap_or(220.0);

            let direct_axial = extract_f64_any(
                &props,
                contrast,
                &["p_SaddleLoc", "az_loc", "saddle_loc"],
                &["鞍座定位尺寸", "鞍座定位", "安装位置"],
            );

            let loc_axial = node.ax3_loc.map(|pt| {
                let arr = pt.to_array();
                if arr[0].abs() > 0.001 {
                    arr[0].abs()
                } else if arr[2].abs() > 0.001 {
                    arr[2].abs()
                } else {
                    0.0
                }
            }).filter(|&d| d > 1.0);

            let default_saddle_loc = if let Some(cyl_len) = parent_cylinder_len && cyl_len > 200.0 {
                if att_index == 0 {
                    cyl_len * 0.2
                } else {
                    cyl_len * 0.8
                }
            } else {
                600.0 + (att_index as f64) * 1200.0
            };
            let axial_offset_mm = direct_axial.or(loc_axial).unwrap_or(default_saddle_loc);

            let wrap_angle_deg = extract_f64_any(
                &props,
                contrast,
                &["az_coverang", "wrap_angle"],
                &["包角", "包角角度"],
            )
            .unwrap_or(120.0);

            let center_height_mm = extract_f64_any(
                &props,
                contrast,
                &["center_h", "center_height_mm"],
                &["鞍座中心高", "中心高"],
            )
            .or_else(|| {
                extract_f64_any(&props, contrast, &["az_h"], &["鞍座高度"])
                    .and_then(|az_h| parent_radius.map(|r| r + az_h))
            })
            .or_else(|| parent_radius.map(|r| r + 200.0))
            .unwrap_or(1100.0);

            let mut spec = pv_model::SaddleDetailSpec::default();
            if let Some(st) = extract_str_any(
                &props,
                contrast,
                &["g_Specification", "saddle_type"],
                &["规格描述", "鞍座型式"],
            ) {
                let trimmed = st.trim();
                let before_dash = trimmed.split('-').next().unwrap_or(trimmed).trim();
                if let Some(series) = before_dash.split_whitespace().next()
                    && !series.is_empty()
                {
                    spec.saddle_type = series.to_string();
                }
                if let Some(second) = trimmed.split('-').nth(1) {
                    spec.is_sliding = second.trim().eq_ignore_ascii_case("S");
                }
            }
            if let Some(fix_slide) = extract_str_any(
                &props,
                contrast,
                &["h_SaddleIsFixSlide", "az_fixorslide"],
                &["固定或者滑动"],
            ) {
                if fix_slide == "1" || fix_slide.contains('S') || fix_slide.contains("滑") {
                    spec.is_sliding = true;
                } else if fix_slide == "0" || fix_slide.contains('F') || fix_slide.contains("固") {
                    spec.is_sliding = false;
                }
            }
            if let Some(pad_mt) = extract_str_any(&props, contrast, &["az_padmt"], &["垫板材料"]) {
                spec.repad_material = pad_mt;
            }
            if let Some(az_ang) = extract_f64_any(
                &props,
                contrast,
                &["az_angle", "saddle_angle"],
                &["方位角", "角度"],
            ) {
                spec.angle_deg = az_ang;
            }

            AttachmentKind::Saddle {
                axial_offset_mm,
                center_height_mm,
                wrap_angle_deg,
                width_mm,
                spec,
            }
        }
        // 3140: 换热管束/管排 (TubeBundle)——R2：心距/布管限定圆/拉杆/排列/管束型式取管排节点 contrast 真实键
        3140 => {
            let tube_sub = node
                .children
                .as_deref()
                .unwrap_or_default()
                .iter()
                .find(|sub| sub.name.as_deref() == Some("换热管"));
            let tube_props = tube_sub.and_then(|s| s.additional_data.as_ref());
            let tube_contrast = tube_sub.and_then(|s| s.contrast.as_ref());

            let tube_od_mm = tube_props
                .and_then(|p| extract_f64_any(p, tube_contrast, &["f_TubeOd", "od", "tube_od"], &["换热管直径", "管外径"]))
                .or_else(|| extract_f64_any(&props, contrast, TUBE_LAYOUT_OD_KEYS, &["换热管直径"]))
                .unwrap_or(19.05);
            let tube_wall_thickness_mm = tube_props
                .and_then(|p| {
                    extract_f64_any(
                        p,
                        tube_contrast,
                        &["f_TubeThk", "tube_thk", "tube_wall_thickness_mm"],
                        &["换热管壁厚", "管壁厚"],
                    )
                })
                .or_else(|| {
                    extract_f64_any(
                        &props,
                        contrast,
                        &["f_TubeThk", "tube_thk", "tube_wall_thickness_mm"],
                        &["换热管壁厚", "管壁厚"],
                    )
                })
                .unwrap_or(0.0);
            let length_mm = tube_props
                .and_then(|p| extract_f64_any(p, tube_contrast, &["h_TubeLength", "length", "tube_len"], &["直管长度", "管长"]))
                .unwrap_or(4877.0);
            let pitch_mm = tube_props
                .and_then(|p| extract_f64_any(p, tube_contrast, &["pitch", "tube_pitch"], &["管心距"]))
                .or_else(|| extract_f64_any(&props, contrast, TUBE_LAYOUT_PITCH_KEYS, &["管心距"]))
                .unwrap_or(25.0);
            let baffle_count = tube_props
                .and_then(|p| extract_f64_any(p, tube_contrast, &["baffle_count"], &["折流板数"]))
                .or_else(|| {
                    extract_f64_any(
                        &props,
                        contrast,
                        &["BaffleA_number", "BaffleB_number", "BaffleC_number"],
                        &["折流板数"],
                    )
                })
                .map_or(10u32, |v| (v.round() as u32).clamp(0, 200));
            let outer_limit_dia_mm = tube_props
                .and_then(|p| extract_f64_any(p, tube_contrast, &["outer_limit_dia_mm"], &["布管限定圆"]))
                .or_else(|| extract_f64_any(&props, contrast, TUBE_LAYOUT_LIMIT_KEYS, &["布管限定圆"]))
                .unwrap_or(1000.0);
            // 拉杆数真实键 tierod_number 形如 `6*5`（拉杆数*定距管数），取首个数值
            let tie_rod_count = extract_str_any(&props, contrast, TUBE_LAYOUT_TIE_ROD_COUNT_KEYS, &[])
                .and_then(|raw| first_count_token(&raw))
                .map_or(12u32, |v| (v.round() as u32).clamp(0, 64));
            let tie_rod_dia_mm = extract_f64_any(
                &props,
                contrast,
                TUBE_LAYOUT_TIE_ROD_DIA_KEYS,
                &["拉杆直径"],
            )
            .unwrap_or(12.0);
            let layout_pattern = extract_str_any(&props, contrast, TUBE_LAYOUT_PATTERN_KEYS, &["排列方式"])
                .as_deref()
                .and_then(tube_layout_pattern_from_label)
                .unwrap_or(TubeLayoutPattern::Triangular30);
            let bundle_kind = if extract_str_any(&props, contrast, TUBE_LAYOUT_TYPE_KEYS, &["管束型式"])
                .is_some_and(|t| t.contains("U形"))
            {
                TubeBundleKind::UTube
            } else {
                TubeBundleKind::FixedTubesheet
            };

            AttachmentKind::TubeBundle {
                bundle_kind,
                layout_pattern,
                tube_od_mm,
                tube_wall_thickness_mm,
                pitch_mm,
                length_mm,
                outer_limit_dia_mm,
                baffle_count,
                baffle_cut_ratio: 0.25,
                tie_rod_count,
                tie_rod_dia_mm,
                pass_partition_lanes: 0,
                u_bend_min_radius_mm: 0.0,
                axial_start_mm: 0.0,
                center_exclude_dia_mm: 0.0,
                disabled_tube_indices: Vec::new(),
                tie_rod_tube_indices: Vec::new(),
            }
        }
        // 3010: A/C型支腿 (SupportLeg)
        3010 => {
            let leg_height_mm = extract_f64_any(
                &props,
                contrast,
                &["leg_H0", "l_leg_H0", "leg_h", "height"],
                &["支腿高度", "高度"],
            )
            .unwrap_or(1000.0);
            let leg_type_raw =
                extract_str_any(&props, contrast, &["LegType", "leg_type"], &["支腿型式"])
                    .unwrap_or_default();
            let leg_type = if leg_type_raw.contains('C')
                || leg_type_raw.contains("槽")
                || name.contains('C')
                || name.contains("槽钢")
            {
                LegType::TypeC
            } else {
                LegType::TypeA
            };
            let count = extract_f64_any(
                &props,
                contrast,
                &["leg_num", "leg_count", "count"],
                &["支腿数量"],
            )
            .map_or(4u32, |v| (v.round() as u32).clamp(2, 24));
            let section_size_mm = extract_f64_any(
                &props,
                contrast,
                &["leg_aq", "leg_ax", "leg_bb", "section_size"],
                &["型材规格"],
            )
            .unwrap_or(114.0);
            let axial_offset_mm = extract_f64_any(
                &props,
                contrast,
                &["leg_toweldline", "axial_offset"],
                &["轴向位置"],
            )
            .unwrap_or(200.0);
            let start_angle_deg = extract_f64_any(
                &props,
                contrast,
                &["leg_startangle", "ga_StartAngle", "start_angle"],
                &["起始角度", "角度"],
            )
            .unwrap_or(45.0);
            let has_repad = extract_str_any(
                &props,
                contrast,
                &["leg_withPad", "has_repad"],
                &["带垫板"],
            )
            .is_none_or(|v| v != "0" && !v.eq_ignore_ascii_case("false"));
            AttachmentKind::SupportLeg {
                leg_type,
                count,
                leg_height_mm,
                section_size_mm,
                axial_offset_mm,
                start_angle_deg,
                has_repad,
            }
        }
        // 3020: 耳座 (SupportLug)
        3020 => {
            let axial_offset_mm = extract_f64_any(
                &props,
                contrast,
                &["ear_lug_position", "gb_EarPosition", "axial_loc"],
                &["耳座定位", "安装位置"],
            )
            .unwrap_or(800.0);
            let count = extract_f64_any(
                &props,
                contrast,
                &["ear_lug_count", "lug_count", "count"],
                &["耳座数量"],
            )
            .map_or(4u32, |v| (v.round() as u32).clamp(1, 16));
            let start_angle_deg = extract_f64_any(
                &props,
                contrast,
                &["ear_lug_start_angle", "ga_StartAngle", "start_angle"],
                &["起始角度", "角度"],
            )
            .unwrap_or(45.0);
            AttachmentKind::SupportLug {
                axial_offset_mm,
                count,
                start_angle_deg,
                slotted_hole: false,
            }
        }
        // 3000: 顶部板式吊耳 (LiftingLug TopPlate)
        3000 => {
            let rated_load_ton = extract_f64_any(
                &props,
                contrast,
                &["fd_weight", "tp_weight", "i_LiftingWeight", "load_ton"],
                &["公称吊重", "单个吊重(吨)", "额定吊重"],
            )
            .unwrap_or(10.0);
            let axial_offset_mm = extract_f64_any(
                &props,
                contrast,
                &["hp_loc", "axial_offset"],
                &["轴向位置", "安装位置"],
            )
            .unwrap_or(0.0);
            let start_angle_deg = extract_f64_any(
                &props,
                contrast,
                &["h_StartAngle", "hp_angle", "start_angle"],
                &["起始角度", "角度"],
            )
            .unwrap_or(0.0);
            let projection_mm = extract_f64_any(
                &props,
                contrast,
                &["Tplug_maxlength", "projection_mm"],
                &["外伸长度"],
            )
            .unwrap_or(220.0);
            AttachmentKind::LiftingLug {
                lug_kind: LiftingLugKind::TopPlate,
                count: 2,
                rated_load_ton,
                axial_offset_mm,
                start_angle_deg,
                projection_mm,
            }
        }
        // 3040: 填料层 (TowerInternal StructuredPacking)
        3040 => {
            let axial_start_mm = extract_f64_any(
                &props,
                contrast,
                &["m_Packing_tostartP", "axial_start"],
                &["填料定位高度", "起始标高"],
            )
            .unwrap_or(500.0);
            let bed_h = extract_f64_any(
                &props,
                contrast,
                &["Packing_H", "n_Packing_H"],
                &["填料高度"],
            )
            .unwrap_or(1000.0);
            let diameter_mm = parent_radius.map_or(1000.0, |r| (r * 2.0).max(200.0));
            AttachmentKind::TowerInternal {
                internal_kind: TowerInternalKind::StructuredPacking,
                axial_start_mm,
                layer_count: 1,
                tray_spacing_mm: bed_h,
                layer_thickness_mm: bed_h,
                diameter_mm,
                tray_start_no: 1,
                tray_no_step: 1,
            }
        }
        // 3090: 塔顶吊柱 (TopDavitForTowers)
        3090 => {
            let rated_load_kg = extract_f64_any(
                &props,
                contrast,
                &["davit_liftingweight"],
                &["额定起重量"],
            );
            let rated_load_ton = rated_load_kg
                .map(|kg| (kg / 1000.0).max(0.1))
                .unwrap_or(0.5);
            let axial_offset_mm = extract_f64_any(
                &props,
                contrast,
                &["davit_l", "j_L", "axial_offset"],
                &["L", "轴向位置"],
            )
            .unwrap_or(1000.0);
            let start_angle_deg = extract_f64_any(
                &props,
                contrast,
                &["davit_rotaang", "start_angle"],
                &["角度", "方位角"],
            )
            .unwrap_or(0.0);
            let projection_mm = extract_f64_any(
                &props,
                contrast,
                &["davit_r", "m_R", "projection_mm"],
                &["R", "外伸长度"],
            )
            .unwrap_or(600.0);
            AttachmentKind::LiftingLug {
                lug_kind: LiftingLugKind::TopPlate,
                count: 1,
                rated_load_ton,
                axial_offset_mm,
                start_angle_deg,
                projection_mm,
            }
        }
        // 3120: 防涡流挡板 (InternalBaffleOrPipe VortexBreaker)
        3120 => {
            let axial_offset_mm = extract_f64_any(
                &props,
                contrast,
                &["vtxbr_locl", "axial_offset"],
                &["轴向位置", "定位"],
            )
            .unwrap_or(0.0);
            let angle_deg = extract_f64_any(
                &props,
                contrast,
                &["vtxbr_angle", "angle"],
                &["角度", "方位角"],
            )
            .unwrap_or(0.0);
            let size_mm = extract_f64_any(
                &props,
                contrast,
                &["vtxbr_d1", "vtxbr_dn", "size"],
                &["特征尺寸"],
            )
            .unwrap_or(200.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["vtxbr_t1", "thk"],
                &["厚度"],
            )
            .unwrap_or(8.0);
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::VortexBreaker,
                axial_offset_mm,
                angle_deg,
                size_mm,
                thickness_mm,
            }
        }
        // 3121: 爬梯/附件预焊垫板 (PreWeldClip)
        3121 => {
            let count = extract_str_any(&props, contrast, &["Pad_DataAndKG"], &[])
                .map(|s| {
                    let n = s.split('#').filter(|p| !p.trim().is_empty()).count() as u32;
                    n.clamp(1, 64)
                })
                .unwrap_or(4);
            AttachmentKind::PreWeldClip {
                count,
                latitude_deg: 0.0,
                clip_width_mm: 70.0,
                clip_height_mm: 140.0,
                azimuths_deg: Vec::new(),
            }
        }
        // 3150: 浮头勾圈 (FloatingTubeSheet)
        3150 => {
            let axial_offset_mm = extract_f64_any(
                &props,
                contrast,
                &["f_", "axial_offset"],
                &["浮动管板定位距离"],
            )
            .unwrap_or(1000.0);
            let size_mm = extract_f64_any(
                &props,
                contrast,
                &["g_b", "ftbsh_dn"],
                &["公称直径"],
            )
            .unwrap_or(600.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["h_a", "thk"],
                &["管板厚度δ1"],
            )
            .unwrap_or(50.0);
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::ImpingementPlate,
                axial_offset_mm,
                angle_deg: 0.0,
                size_mm,
                thickness_mm,
            }
        }
        // 3170: 入口防冲挡板 (InternalBaffleOrPipe ImpingementPlate)
        3170 => {
            let axial_offset_mm = extract_f64_any(
                &props,
                contrast,
                &["imping_loc", "axial_offset"],
                &["轴向位置", "定位"],
            )
            .unwrap_or(300.0);
            let angle_deg = extract_f64_any(
                &props,
                contrast,
                &["imping_angle", "angle"],
                &["角度", "方位角"],
            )
            .unwrap_or(0.0);
            let size_mm = extract_f64_any(
                &props,
                contrast,
                &["imping_b1", "size"],
                &["边长", "宽度"],
            )
            .unwrap_or(200.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["imping_thk", "thk"],
                &["厚度"],
            )
            .unwrap_or(8.0);
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::ImpingementPlate,
                axial_offset_mm,
                angle_deg,
                size_mm,
                thickness_mm,
            }
        }
        // 3180: 丝网除沫器 (TowerInternal MeshDemister)
        3180 => {
            let axial_start_mm = extract_f64_any(
                &props,
                contrast,
                &["dmst_locl", "axial_start"],
                &["起始标高", "定位"],
            )
            .unwrap_or(500.0);
            let layer_thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["dmst_h", "thk"],
                &["厚度", "高度"],
            )
            .unwrap_or(150.0);
            let diameter_mm = extract_f64_any(&props, contrast, &["dmst_dn", "dn"], &["公称直径"])
                .or_else(|| parent_radius.map(|r| (r * 2.0).max(200.0)))
                .unwrap_or(1000.0);
            AttachmentKind::TowerInternal {
                internal_kind: TowerInternalKind::MeshDemister,
                axial_start_mm,
                layer_count: 1,
                tray_spacing_mm: layer_thickness_mm,
                layer_thickness_mm,
                diameter_mm,
                tray_start_no: 1,
                tray_no_step: 1,
            }
        }
        // 3200: 分程隔板 (Partition)
        3200 => {
            let angle_deg = extract_f64_any(
                &props,
                contrast,
                &["Partition_rotaang", "angle"],
                &["角度", "方位角"],
            )
            .unwrap_or(0.0);
            let size_mm = extract_f64_any(
                &props,
                contrast,
                &["Partition_DN", "Partition_L", "size"],
                &["公称直径", "长度"],
            )
            .unwrap_or(500.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["Partition_T1", "f_Thk", "thk"],
                &["厚度(mm)", "厚度"],
            )
            .unwrap_or(10.0);
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::ImpingementPlate,
                axial_offset_mm: 0.0,
                angle_deg,
                size_mm,
                thickness_mm,
            }
        }
        // 3060 / 3110 / 3340 / 3350: 侧壁吊耳 / 轴耳 / 零部件吊耳 / 尾部吊耳 (LiftingLug)
        3060 | 3110 | 3340 | 3350 => {
            let lug_kind = match part_type {
                3110 => LiftingLugKind::TrunnionShaft,
                3350 => LiftingLugKind::TailLug,
                _ => LiftingLugKind::PlateSide,
            };
            let rated_load_ton = extract_f64_any(
                &props,
                contrast,
                &["i_LiftingWeight", "sp_LiftingLoad", "lp_ratedWeight", "tl_ratedWeight", "load_ton"],
                &["单个吊重(吨)", "额定吊重"],
            )
            .unwrap_or(10.0);
            let default_count = if part_type == 3350 { 1 } else { 2 };
            let count = extract_f64_any(
                &props,
                contrast,
                &["lp_num", "tl_num", "count"],
                &["数量"],
            )
            .map_or(default_count, |v| (v.round() as u32).clamp(1, 16));
            let direct_axial = extract_f64_any(
                &props,
                contrast,
                &["ax_loc", "lp_startl", "tl_startl", "sp_startl", "axial_offset"],
                &["轴向位置", "安装位置"],
            );
            let shh_derived = extract_f64_any(&props, contrast, &["sp_h"], &[]).and_then(|sp_h| {
                extract_f64_any(&props, contrast, &["sp_shh"], &[])
                    .or(parent_cylinder_len)
                    .map(|shh| (shh - sp_h).max(0.0))
            });
            let axial_offset_mm = direct_axial.or(shh_derived).unwrap_or(600.0);
            let start_angle_deg = extract_f64_any(
                &props,
                contrast,
                &["ax_alf", "lp_angle2", "tl_angle", "sp_start_angle", "start_angle"],
                &["起始角度", "角度"],
            )
            .unwrap_or(0.0);
            let projection_mm = extract_f64_any(
                &props,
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
                &props,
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
                &props,
                contrast,
                &["sr_E", "axial_offset"],
                &["轴向位置"],
            )
            .and_then(|s| parse_first_f64_str(&s))
            .unwrap_or(500.0);
            let profile_kind = extract_str_any(&props, contrast, &["sr_type"], &["型钢类型"])
                .unwrap_or_else(|| "扁钢".to_string());
            let section_model = extract_str_any(&props, contrast, &["sr_size", "g_size", "size"], &["规格"])
                .unwrap_or_default();
            let on_inside = extract_str_any(
                &props,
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
                &props,
                contrast,
                &["l_bs_h", "la_bs_h", "support_h"],
                &["支座高度", "高度"],
            )
            .unwrap_or(350.0);
            let start_angle_deg = extract_f64_any(
                &props,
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
                &props,
                contrast,
                &["np_loc", "axial_offset"],
                &["轴向位置"],
            )
            .unwrap_or(1200.0);
            let angle_deg = extract_f64_any(
                &props,
                contrast,
                &["np_angle", "angle"],
                &["方位角", "角度"],
            )
            .unwrap_or(0.0);
            let insulation_thickness_mm = extract_f64_any(
                &props,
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
                &props,
                contrast,
                &["g_startHeight", "start_h"],
                &["起始标高", "标高"],
            )
            .unwrap_or(0.0);
            let end_elevation_mm = extract_f64_any(
                &props,
                contrast,
                &["h_endHeight", "end_h"],
                &["结束标高"],
            )
            .unwrap_or(4000.0);
            let width_mm = extract_f64_any(&props, contrast, &["ld_W", "width"], &["梯宽", "宽度"])
                .unwrap_or(500.0);
            let angle_deg = if part_type == 3270 {
                // 卧式梯子按 ed_Direction (1/3) 与 ec_Yp 符号映射至前/后侧方位
                let yp = extract_f64_any(&props, contrast, &["ec_Yp", "ld_Yp"], &[]).unwrap_or(0.0);
                if yp < 0.0 { 270.0 } else { 90.0 }
            } else {
                extract_f64_any(&props, contrast, &["ed_angle", "ld_angle", "angle"], &["起始角度", "角度"])
                    .unwrap_or(0.0)
            };
            let has_safety_cage = extract_str_any(
                &props,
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
                &props,
                contrast,
                &["g_startHeight", "f_Distance", "HCP_H", "hc_height", "hd_EL", "platform_h"],
                &["平台标高", "标高"],
            )
            .unwrap_or(if is_horizontal_vessel { 700.0 } else { 3000.0 });
            let raw_start = extract_f64_any(
                &props,
                contrast,
                &["ed_angle", "j_angle", "start_angle"],
                &["起始角度", "角度"],
            )
            .unwrap_or(0.0);
            let end_angle = extract_f64_any(
                &props,
                contrast,
                &["eda_endAngle", "end_angle"],
                &["结束角度"],
            )
            .unwrap_or(raw_start + 135.0);
            let in_type = extract_str_any(
                &props,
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
                extract_str_any(&props, contrast, &["HCP_platformInformation"], &[])
                    .and_then(|s| parse_hcp_platform_width(&s))
                    .or_else(|| {
                        extract_f64_any(
                            &props,
                            contrast,
                            &["i_W", "g_W1", "HCP_dpLength", "width"],
                            &["实际宽度", "平台宽", "宽度"],
                        )
                    })
                    .map(|w| w.clamp(600.0, 2600.0))
                    .unwrap_or(1000.0)
            } else {
                extract_f64_any(
                    &props,
                    contrast,
                    &["i_W", "g_W1", "HCP_dpLength", "width"],
                    &["实际宽度", "平台宽", "宽度"],
                )
                .unwrap_or(1000.0)
            };
            let guardrail_height_mm = extract_f64_any(
                &props,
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
            let axial_offset_mm = extract_f64_any(&props, contrast, &["HCPS_X1", "h_lc"], &["定位"]).unwrap_or(1000.0);
            let base_width_mm = extract_f64_any(&props, contrast, &["HCPS_W", "j_W"], &["宽度"]).unwrap_or(300.0);
            let support_height_mm = extract_f64_any(&props, contrast, &["i_H", "HCPS_Length2"], &["高度"]).unwrap_or(400.0);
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
            let nh_raw = extract_str_any(&props, contrast, &["n_h", "insu_h1", "axial_start"], &["起始标高"]);
            let axial_start_mm = nh_raw
                .as_deref()
                .and_then(parse_first_f64_str)
                .unwrap_or(1000.0);
            let ring_count = extract_f64_any(
                &props,
                contrast,
                &["insu_count", "ring_count"],
                &["圈数"],
            )
            .map_or(3, |v| (v.round() as u32).clamp(1, 100));
            let ring_spacing_mm = extract_f64_any(
                &props,
                contrast,
                &["ring_spacing", "insu_h1"],
                &["圈间距"],
            )
            .unwrap_or(2500.0);
            let ring_width_mm = extract_f64_any(
                &props,
                contrast,
                &["i_w", "insu_detsi"],
                &["支承圈宽度", "宽度"],
            )
            .unwrap_or(60.0);
            let ring_thickness_mm = extract_f64_any(
                &props,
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
                &props,
                contrast,
                &["i_boltnum", "basict_boltNum"],
                &["螺栓数量"],
            )
            .map_or(16, |v| (v.round() as u32).clamp(1, 128));
            let support_height_mm = extract_f64_any(
                &props,
                contrast,
                &["l_bottomHeight", "basict_bottomHeight"],
                &["底座高度"],
            )
            .unwrap_or(400.0);
            let start_angle_deg = extract_f64_any(
                &props,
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
                &props,
                contrast,
                &["ine", "axial_start"],
                &["入口定位", "起始位置"],
            )
            .unwrap_or(300.0);
            let axial_end = extract_f64_any(
                &props,
                contrast,
                &["oute"],
                &["出口定位"],
            );
            let jacket_length_mm = axial_end
                .map(|e| (e - axial_start_mm).abs().max(300.0))
                .or_else(|| extract_f64_any(&props, contrast, &["length"], &["覆盖长度"]))
                .unwrap_or(1800.0);
            let gap_or_pipe_dn_mm = extract_f64_any(
                &props,
                contrast,
                &["pipeD", "coil_D", "dn"],
                &["管外径", "公称直径"],
            )
            .unwrap_or(80.0);
            let wall_thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["pipet", "abt", "thk"],
                &["壁厚"],
            )
            .unwrap_or(5.0);
            let coil_pitch_mm = extract_f64_any(
                &props,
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
                &props,
                contrast,
                &["topPlatformHeight", "intermediatePlatformHeight", "h_endHeight"],
                &["顶平台高度", "中间平台高度", "结束标高"],
            )
            .unwrap_or(4000.0);
            let angle_deg = extract_f64_any(
                &props,
                contrast,
                &["stairEntranceAngle", "ed_angle", "angle"],
                &["盘梯入口角度", "起始角度"],
            )
            .unwrap_or(0.0);
            let width_mm = extract_f64_any(
                &props,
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
                &props,
                contrast,
                &["Tkskirt_boltnumb", "count"],
                &["螺栓数量"],
            )
            .map_or(8, |v| (v.round() as u32).clamp(1, 64));
            let support_height_mm = extract_f64_any(
                &props,
                contrast,
                &["Tkskirt_l1", "support_h"],
                &["高度"],
            )
            .unwrap_or(130.0);
            let base_width_mm = extract_f64_any(
                &props,
                contrast,
                &["Tkskirt_l2", "base_width"],
                &["宽度"],
            )
            .unwrap_or(150.0);
            let start_angle_deg = extract_f64_any(
                &props,
                contrast,
                &["ga_StartAngle", "Tkskirt_OOA", "start_angle"],
                &["起始角度"],
            )
            .unwrap_or(22.5);
            let has_repad = extract_str_any(&props, contrast, &["Tkskirt_isPad"], &[])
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
                &props,
                contrast,
                &["InsideLadder_startL", "axial_offset"],
                &["起始位置", "定位"],
            )
            .unwrap_or(500.0);
            let angle_deg = extract_f64_any(
                &props,
                contrast,
                &["InsideLadder_alf", "angle"],
                &["角度", "方位角"],
            )
            .unwrap_or(0.0);
            let size_mm = extract_f64_any(
                &props,
                contrast,
                &["DInsideLadder_W1", "width"],
                &["梯宽", "宽度"],
            )
            .unwrap_or(450.0);
            let thickness_mm = extract_f64_any(
                &props,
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
            let n1 = extract_f64_any(&props, contrast, &["insideh_n1"], &["上部梯棍数量"]).unwrap_or(2.0);
            let n2 = extract_f64_any(&props, contrast, &["insideh_n2"], &["下部梯棍数量"]).unwrap_or(2.0);
            let count = ((n1 + n2).round() as u32).clamp(1, 32);
            let clip_width_mm = extract_f64_any(&props, contrast, &["insideh_W1"], &[]).unwrap_or(200.0);
            let clip_height_mm = extract_f64_any(&props, contrast, &["insideh_H1"], &[]).unwrap_or(100.0);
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
                &props,
                contrast,
                &["SpiralBaffle_startang", "angle"],
                &["起始角度"],
            )
            .unwrap_or(0.0);
            let size_mm = extract_f64_any(
                &props,
                contrast,
                &["SpiralBaffle_B", "SpiralBaffle_p", "size"],
                &["宽度", "螺距"],
            )
            .unwrap_or(60.0);
            let thickness_mm = extract_f64_any(
                &props,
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
            let dn_mm = extract_f64_any(&props, contrast, &["CSG_DN", "dn"], &["DN", "公称直径"])
                .unwrap_or(150.0);
            let pn_mpa = extract_f64_any(&props, contrast, &["CSG_PN", "pn"], &["PN", "公称压力"])
                .unwrap_or(0.6);
            let angle_deg = extract_f64_any(&props, contrast, &["CSG_angle", "angle"], &["角度"])
                .unwrap_or(0.0);
            let axial_offset_mm = extract_f64_any(
                &props,
                contrast,
                &["CSG_start", "CSG_assemblyY", "axial_offset"],
                &["距离起始", "轴向位置"],
            )
            .unwrap_or(350.0);
            let projection_mm = extract_f64_any(&props, contrast, &["CSG_assemblyX"], &[])
                .or_else(|| {
                    let l1 = extract_f64_any(&props, contrast, &["CSG_L1"], &[]).unwrap_or(75.0);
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
                &props,
                contrast,
                &["Liquidbaffle_loc", "axial_offset"],
                &["定位", "轴向位置"],
            )
            .unwrap_or(500.0);
            let angle_deg = extract_f64_any(
                &props,
                contrast,
                &["Liquidbaffle_angle", "angle"],
                &["角度"],
            )
            .unwrap_or(0.0);
            let size_mm = extract_f64_any(
                &props,
                contrast,
                &["Liquidbaffle_H", "Liquidbaffle_id", "size"],
                &["高度", "直径"],
            )
            .unwrap_or(500.0);
            let thickness_mm = extract_f64_any(
                &props,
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
                &props,
                contrast,
                &["ltb_loc", "axial_offset"],
                &["定位"],
            )
            .map(f64::abs)
            .unwrap_or(0.0);
            let size_mm = extract_f64_any(
                &props,
                contrast,
                &["ltb_W1", "ltb_id", "size"],
                &["宽度", "直径"],
            )
            .unwrap_or(500.0);
            let thickness_mm = extract_f64_any(
                &props,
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
    };

    // R3：未识别 partType 保留占位几何（DN50 接管），但附件名加可识别后缀（审计侧同步计入 UnknownPartType 告警）
    if !KNOWN_ATTACHMENT_PART_TYPES.contains(&part_type) {
        name.push_str(&format!(
            "{UNKNOWN_PART_NAME_MARK}{part_type} partKey={}]",
            node.part_key.as_deref().unwrap_or("")
        ));
    }

    let mfg = MfgStatus {
        remark: format_ghpv_metadata_summary(node, &props, part_type),
        ..Default::default()
    };
    Some(Attachment {
        id: alloc_id(),
        name,
        material,
        density_kg_m3,
        kind,
        visual,
        mfg,
    })
}

