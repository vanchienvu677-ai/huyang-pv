//! GHPV V2.1 附属件节点（kind=3）到 `Attachment` 的转换器

use super::import::format_ghpv_metadata_summary;
use super::import_attachments_ext::convert_extended_attachment_kind_full;
use super::*;
use pv_model::{
    Attachment, AttachmentExtraSpec, AttachmentKind, InternalBaffleKind, LegType, LiftingLugKind,
    MfgStatus, NodeId, NozzleFlangeSpec, PartVisual, TowerInternalKind, TubeBundleKind,
};

use super::attachment_extra::persisted_attachment_extra;

/// 将附属件节点（kind=3）转换为 `Attachment`
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn convert_attachment_node<F: FnMut() -> NodeId>(
    node: &GhpvNode,
    parent_cylinder_len: Option<f64>,
    parent_radius: Option<f64>,
    is_parent_head: bool,
    att_index: usize,
    alloc_id: &mut F,
) -> Option<Attachment> {
    let mut ignored = Vec::new();
    convert_attachment_node_with_extras(
        node,
        parent_cylinder_len,
        parent_radius,
        is_parent_head,
        att_index,
        alloc_id,
        &mut ignored,
    )
}

/// 将附属件节点（kind=3）转换为 `Attachment`，同时提取侧表三维扩展规格与标高作用域标记
pub(super) fn convert_attachment_node_with_extras<F: FnMut() -> NodeId>(
    node: &GhpvNode,
    parent_cylinder_len: Option<f64>,
    parent_radius: Option<f64>,
    is_parent_head: bool,
    att_index: usize,
    alloc_id: &mut F,
    extra_specs: &mut Vec<(String, String)>,
) -> Option<Attachment> {
    let mut inline_extra: Option<AttachmentExtraSpec> = None;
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

    if let Some(raw_ext) = node
        .user_def_data
        .as_ref()
        .and_then(|u| u.get("pv_att_kind_ext"))
        && let Ok(ext_kind) = serde_json::from_value::<AttachmentKind>(raw_ext.clone())
    {
        let att_id = alloc_id();
        if let Some(extra) = persisted_attachment_extra(node)
            && let Ok(json) = serde_json::to_string(&extra)
        {
            extra_specs.push((format!("__att_extra.{att_id}"), json));
        }
        let mfg = MfgStatus {
            remark: format_ghpv_metadata_summary(node, &props, part_type),
            ..Default::default()
        };
        return Some(Attachment {
            id: att_id,
            name,
            material,
            density_kg_m3,
            kind: ext_kind,
            visual,
            mfg,
        });
    }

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

            let direct_axial =
                extract_nozzle_axial_offset(&props, contrast, is_head_nozzle).map(|ax| {
                    if !is_head_nozzle
                        && ax < 0.0
                        && let Some(cyl_len) = parent_cylinder_len
                    {
                        (cyl_len + ax).max(0.0)
                    } else {
                        ax
                    }
                });

            let loc_axial = node
                .ax3_loc
                .map(|pt| {
                    let arr = pt.to_array();
                    if arr[0].abs() > 0.001 {
                        arr[0].abs()
                    } else if arr[2].abs() > 0.001 {
                        arr[2].abs()
                    } else {
                        0.0
                    }
                })
                .filter(|&d| d > 1.0);

            let default_nozzle_loc = if is_head_nozzle {
                0.0
            } else if let Some(cyl_len) = parent_cylinder_len
                && cyl_len > 100.0
            {
                let step = (cyl_len * 0.6) / 5.0;
                ((cyl_len * 0.2) + (att_index as f64) * step)
                    .min(cyl_len - 100.0)
                    .max(100.0)
            } else {
                150.0 + (att_index as f64) * 200.0
            };
            let axial_offset_mm = direct_axial.or(loc_axial).unwrap_or(default_nozzle_loc);

            let is_manhole = name.starts_with('M')
                || name.contains("人孔")
                || dn_mm >= 450.0
                || contrast
                    .and_then(|c| c.get("is_manholes"))
                    .is_some_and(|v| v == "1")
                || (props.get("is_manholes").and_then(|p| p.value.as_deref()) == Some("1"));

            let has_repad = node
                .children
                .as_deref()
                .unwrap_or_default()
                .iter()
                .any(|c| {
                    c.name
                        .as_deref()
                        .is_some_and(|n| n.contains("补强圈") || n.contains("repad"))
                })
                || props.contains_key("repad")
                || extract_str_any(&props, contrast, &["att_gbfl_reintp"], &["带补强圈"])
                    .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                || contrast
                    .and_then(|c| c.get("att_gbfl_padod"))
                    .is_some_and(|v| !v.trim().is_empty());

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
            if let Some(ft) =
                extract_str_any(&props, contrast, NOZZLE_FLANGE_TYPE_KEYS, &["法兰型式"])
                && !ft.trim().is_empty()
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
            flange_spec.class_rating =
                extract_str_any(&props, contrast, NOZZLE_CLASS_KEYS, &["Class压力等级"])
                    .and_then(|cl| cl.trim().parse::<u32>().ok())
                    .or_else(|| raw_pn.filter(|p| *p >= 100.0).map(|p| p.round() as u32));
            if let Some(fm) =
                extract_str_any(&props, contrast, NOZZLE_FLANGE_MATERIAL_KEYS, &["法兰材料"])
                && !fm.trim().is_empty()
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
            if let Some(tilt) =
                extract_f64_any(&props, contrast, NOZZLE_TILT_ANGLE_KEYS, &["斜接夹角"])
                && (30.0..=150.0).contains(&tilt)
            {
                flange_spec.tilt_angle_deg = tilt;
            }
            flange_spec.has_blind_flange = extract_str_any(
                &props,
                contrast,
                NOZZLE_BLIND_FLANGE_KEYS,
                &["配对法兰盖", "配对法兰"],
            )
            .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
            flange_spec.has_elbow =
                extract_str_any(&props, contrast, NOZZLE_ELBOW_KEYS, &["90度弯头", "带弯头"])
                    .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
            flange_spec.has_mating_fasteners = extract_str_any(
                &props,
                contrast,
                &["pv_mating_fasteners", "has_mating_fasteners"],
                &["配对垫片螺栓", "配对紧固件"],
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

            let loc_axial = node
                .ax3_loc
                .map(|pt| {
                    let arr = pt.to_array();
                    if arr[0].abs() > 0.001 {
                        arr[0].abs()
                    } else if arr[2].abs() > 0.001 {
                        arr[2].abs()
                    } else {
                        0.0
                    }
                })
                .filter(|&d| d > 1.0);

            let default_saddle_loc = if let Some(cyl_len) = parent_cylinder_len
                && cyl_len > 200.0
            {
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
            if let Some(pad_mt) = extract_str_any(&props, contrast, &["az_padmt"], &["垫板材料"])
            {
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
                .and_then(|p| {
                    extract_f64_any(
                        p,
                        tube_contrast,
                        &["f_TubeOd", "od", "tube_od"],
                        &["换热管直径", "管外径"],
                    )
                })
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
                .and_then(|p| {
                    extract_f64_any(
                        p,
                        tube_contrast,
                        &["h_TubeLength", "length", "tube_len"],
                        &["直管长度", "管长"],
                    )
                })
                .unwrap_or(4877.0);
            let pitch_mm = tube_props
                .and_then(|p| {
                    extract_f64_any(p, tube_contrast, &["pitch", "tube_pitch"], &["管心距"])
                })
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
                .and_then(|p| {
                    extract_f64_any(p, tube_contrast, &["outer_limit_dia_mm"], &["布管限定圆"])
                })
                .or_else(|| {
                    extract_f64_any(&props, contrast, TUBE_LAYOUT_LIMIT_KEYS, &["布管限定圆"])
                })
                .unwrap_or(1000.0);
            // 拉杆数真实键 tierod_number 形如 `6*5`（拉杆数*定距管数），取首个数值
            let tie_rod_count =
                extract_str_any(&props, contrast, TUBE_LAYOUT_TIE_ROD_COUNT_KEYS, &[])
                    .and_then(|raw| first_count_token(&raw))
                    .map_or(12u32, |v| (v.round() as u32).clamp(0, 64));
            let tie_rod_dia_mm = extract_f64_any(
                &props,
                contrast,
                TUBE_LAYOUT_TIE_ROD_DIA_KEYS,
                &["拉杆直径"],
            )
            .unwrap_or(12.0);
            let layout_pattern =
                extract_str_any(&props, contrast, TUBE_LAYOUT_PATTERN_KEYS, &["排列方式"])
                    .as_deref()
                    .and_then(tube_layout_pattern_from_label)
                    .unwrap_or(TubeLayoutPattern::Triangular30);
            let bundle_kind =
                if extract_str_any(&props, contrast, TUBE_LAYOUT_TYPE_KEYS, &["管束型式"])
                    .is_some_and(|t| t.contains("U形"))
                {
                    TubeBundleKind::UTube
                } else {
                    TubeBundleKind::FixedTubesheet
                };

            let baffle_cut_ratio =
                extract_f64_any(&props, contrast, &["baffle_cut_ratio"], &[]).unwrap_or(0.25);
            let pass_partition_lanes =
                extract_f64_any(&props, contrast, &["pass_partition_lanes"], &[])
                    .map_or(0u32, |v| v.round() as u32);
            let u_bend_min_radius_mm =
                extract_f64_any(&props, contrast, &["u_bend_min_radius_mm"], &[]).unwrap_or(0.0);
            let axial_start_mm =
                extract_f64_any(&props, contrast, &["axial_start"], &[]).unwrap_or(0.0);
            let center_exclude_dia_mm =
                extract_f64_any(&props, contrast, &["center_exclude_dia_mm"], &[]).unwrap_or(0.0);
            let (disabled_tube_indices, tie_rod_tube_indices) = node
                .user_def_data
                .as_ref()
                .and_then(|u| u.get("pv_tube_overrides"))
                .map(|ov| {
                    let dis = ov
                        .get("disabled")
                        .and_then(|a| serde_json::from_value::<Vec<usize>>(a.clone()).ok())
                        .unwrap_or_default();
                    let tie = ov
                        .get("tie_rods")
                        .and_then(|a| serde_json::from_value::<Vec<usize>>(a.clone()).ok())
                        .unwrap_or_default();
                    (dis, tie)
                })
                .unwrap_or_default();

            AttachmentKind::TubeBundle {
                bundle_kind,
                layout_pattern,
                tube_od_mm,
                tube_wall_thickness_mm,
                pitch_mm,
                length_mm,
                outer_limit_dia_mm,
                baffle_count,
                baffle_cut_ratio,
                tie_rod_count,
                tie_rod_dia_mm,
                pass_partition_lanes,
                u_bend_min_radius_mm,
                axial_start_mm,
                center_exclude_dia_mm,
                disabled_tube_indices,
                tie_rod_tube_indices,
                hx_assembly_group_id: None,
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
            } else if leg_type_raw.contains('B')
                || leg_type_raw.contains("钢管")
                || name.contains("B型")
                || name.contains('Φ')
            {
                LegType::TypeB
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
            let has_repad =
                extract_str_any(&props, contrast, &["leg_withPad", "has_repad"], &["带垫板"])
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
                sling_angle_deg: 0.0,
                device_dn_mm: 0.0,
                head_thk_mm: 16.0,
                pin_shaft_dia_mm: 0.0,
                head_kind_idx: 0,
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
                support_ring_width_mm: 0.0,
                support_ring_thickness_mm: 0.0,
                downcomer_thickness_mm: 0.0,
                packing_material: String::new(),
                packing_bulk_density_kg_m3: 0.0,
            }
        }
        // 3090: 塔顶吊柱 (TopDavitForTowers)
        3090 => {
            let rated_load_kg =
                extract_f64_any(&props, contrast, &["davit_liftingweight"], &["额定起重量"]);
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
                sling_angle_deg: 0.0,
                device_dn_mm: 0.0,
                head_thk_mm: 16.0,
                pin_shaft_dia_mm: 0.0,
                head_kind_idx: 0,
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
            let thickness_mm =
                extract_f64_any(&props, contrast, &["vtxbr_t1", "thk"], &["厚度"]).unwrap_or(8.0);
            let height_mm =
                extract_f64_any(&props, contrast, &["vtxbr_h3", "vtxbr_h1"], &[]).unwrap_or(0.0);
            let pipe_od = extract_f64_any(&props, contrast, &["vtxbr_d2", "vtxbr_pipeod"], &[])
                .unwrap_or(0.0);
            if height_mm > 0.0 || pipe_od > 0.0 {
                inline_extra = Some(AttachmentExtraSpec {
                    channel_width_mm: height_mm,
                    secondary_od_mm: pipe_od,
                    ..Default::default()
                });
            }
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
        // 3150: 浮头勾圈 (FloatingHeadHookRing)
        3150 => {
            let axial_offset_mm = extract_f64_any(
                &props,
                contrast,
                &["f_", "ftbsh_loc", "axial_offset"],
                &["浮动管板定位距离"],
            )
            .unwrap_or(1000.0);
            let size_mm = extract_f64_any(
                &props,
                contrast,
                &["ftbsh_dns", "g_b", "ftbsh_dn", "ftbsh_db"],
                &["公称直径"],
            )
            .unwrap_or(600.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["ftbsh_det1", "ftbsh_det2", "h_a", "thk"],
                &["管板厚度δ1"],
            )
            .unwrap_or(50.0);
            let sr = extract_f64_any(&props, contrast, &["ftbsh_sr"], &[]).unwrap_or(0.0);
            let dfo = extract_f64_any(&props, contrast, &["ftbsh_dfo"], &[]).unwrap_or(0.0);
            let cap_thk =
                extract_f64_any(&props, contrast, &["ftbsh_l", "ftbsh_det2"], &[]).unwrap_or(0.0);
            inline_extra = Some(AttachmentExtraSpec {
                secondary_radius_mm: sr,
                secondary_od_mm: dfo,
                channel_width_mm: cap_thk,
                ..Default::default()
            });
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::FloatingHeadHookRing,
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
            let size_mm =
                extract_f64_any(&props, contrast, &["imping_b1", "size"], &["边长", "宽度"])
                    .unwrap_or(200.0);
            let thickness_mm =
                extract_f64_any(&props, contrast, &["imping_thk", "thk"], &["厚度"]).unwrap_or(8.0);
            let b2 = extract_f64_any(&props, contrast, &["imping_b2"], &[]).unwrap_or(0.0);
            let h = extract_f64_any(&props, contrast, &["imping_h"], &[]).unwrap_or(0.0);
            if b2 > 0.0 || h > 0.0 {
                inline_extra = Some(AttachmentExtraSpec {
                    channel_width_mm: b2,
                    pitch_mm: h,
                    ..Default::default()
                });
            }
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
            let layer_thickness_mm =
                extract_f64_any(&props, contrast, &["dmst_h", "thk"], &["厚度", "高度"])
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
                support_ring_width_mm: 0.0,
                support_ring_thickness_mm: 0.0,
                downcomer_thickness_mm: 0.0,
                packing_material: String::new(),
                packing_bulk_density_kg_m3: 0.0,
            }
        }
        // 3200: 管箱分程隔板 (ChannelPassPartition)
        3200 => {
            let angle_deg = extract_f64_any(
                &props,
                contrast,
                &["Partition_rotaang", "angle"],
                &["角度", "方位角"],
            )
            .unwrap_or(0.0);
            let size_mm =
                extract_f64_any(&props, contrast, &["Partition_DN", "size"], &["公称直径"])
                    .or_else(|| parent_radius.map(|r| (r * 2.0).max(200.0)))
                    .unwrap_or(500.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["Partition_T1", "f_Thk", "thk"],
                &["厚度(mm)", "厚度"],
            )
            .unwrap_or(10.0);
            let axial_len =
                extract_f64_any(&props, contrast, &["Partition_L"], &["长度"]).unwrap_or(350.0);
            let part_mode =
                extract_str_any(&props, contrast, &["Partitiontype"], &[]).unwrap_or_default();
            let offset_gh =
                extract_f64_any(&props, contrast, &["Partition_gH"], &[]).unwrap_or(0.0);
            inline_extra = Some(AttachmentExtraSpec {
                channel_width_mm: axial_len,
                sub_mode: part_mode,
                ..Default::default()
            });
            AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::ChannelPassPartition,
                axial_offset_mm: offset_gh,
                angle_deg,
                size_mm,
                thickness_mm,
            }
        }
        _ => {
            let mut outcome = convert_extended_attachment_kind_full(
                part_type,
                &name,
                &props,
                contrast,
                parent_cylinder_len,
                parent_radius,
            );
            if let Some(slot_mm) = node
                .user_def_data
                .as_ref()
                .and_then(|u| u.get("pv_sight_slot_mm"))
                .and_then(|v| v.as_f64())
                && let AttachmentKind::SightGlass {
                    glass_kind,
                    slot_length_mm,
                    ..
                } = &mut outcome.kind
            {
                *glass_kind = pv_model::SightGlassKind::Oblong;
                *slot_length_mm = slot_mm;
            }
            let att_id = alloc_id();
            if matches!(
                part_type,
                3000 | 3060 | 3090 | 3110 | 3340 | 3350 | 3160 | 3310 | 3370 | 3430 | 3510 | 3270
            ) {
                extra_specs.push((format!("__ghpv_orig_pt.{att_id}"), part_type.to_string()));
            }
            if let Some(ps) = outcome.platform_spec
                && let Ok(json) = serde_json::to_string(&ps)
            {
                extra_specs.push((format!("__plat.{att_id}"), json));
            }
            if let Some(ls) = outcome.ladder_spec
                && !ls.is_empty()
                && let Ok(json) = serde_json::to_string(&ls)
            {
                extra_specs.push((format!("__ladder.{att_id}"), json));
            }
            if let Some(es) = persisted_attachment_extra(node).or(outcome.att_extra)
                && !es.is_empty()
                && let Ok(json) = serde_json::to_string(&es)
            {
                extra_specs.push((format!("__att_extra.{att_id}"), json));
            }
            if outcome.abs_elevation_scope {
                extra_specs.push((format!("__ghpv_abs_elev.{att_id}"), "1".to_string()));
            }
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
            return Some(Attachment {
                id: att_id,
                name,
                material,
                density_kg_m3,
                kind: outcome.kind,
                visual,
                mfg,
            });
        }
    };

    // R3：未识别 partType 保留占位几何（DN50 接管），但附件名加可识别后缀（审计侧同步计入 UnknownPartType 告警）
    if !KNOWN_ATTACHMENT_PART_TYPES.contains(&part_type) {
        name.push_str(&format!(
            "{UNKNOWN_PART_NAME_MARK}{part_type} partKey={}]",
            node.part_key.as_deref().unwrap_or("")
        ));
    }

    let att_id = alloc_id();
    if matches!(part_type, 3000 | 3090) {
        extra_specs.push((format!("__ghpv_orig_pt.{att_id}"), part_type.to_string()));
    }
    if let Some(es) = persisted_attachment_extra(node).or(inline_extra)
        && !es.is_empty()
        && let Ok(json) = serde_json::to_string(&es)
    {
        extra_specs.push((format!("__att_extra.{att_id}"), json));
    }
    let mfg = MfgStatus {
        remark: format_ghpv_metadata_summary(node, &props, part_type),
        ..Default::default()
    };
    Some(Attachment {
        id: att_id,
        name,
        material,
        density_kg_m3,
        kind,
        visual,
        mfg,
    })
}
