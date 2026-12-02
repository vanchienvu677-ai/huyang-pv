//! GHPV V2.1 构件链（主构件 kind=2 与附属件 kind=3）节点转换器

use super::import::{collect_meta_attachment, format_ghpv_metadata_summary};
use super::import_attachments::convert_attachment_node_with_extras;
use super::*;
use pv_model::{
    MainComponent, MainComponentKind, MfgStatus, NodeId, PartVisual, SkirtChairSpec,
    SphericalHeadKind, TankRoofKind,
};

fn collect_shape_slot_targets(
    node: &GhpvNode,
    target_id: NodeId,
    targets: &mut HashMap<i64, HashSet<NodeId>>,
) {
    if let Some(slot) = node.shape_slot.filter(|slot| *slot >= 0) {
        targets.entry(slot).or_default().insert(target_id);
    }
    if let Some(children) = &node.children {
        for child in children {
            collect_shape_slot_targets(child, target_id, targets);
        }
    }
}

fn collect_unmapped_shape_slots(
    node: &GhpvNode,
    target_id: NodeId,
    targets: &mut HashMap<i64, HashSet<NodeId>>,
) {
    if let Some(slot) = node.shape_slot.filter(|slot| *slot >= 0) {
        targets
            .entry(slot)
            .or_insert_with(|| HashSet::from([target_id]));
    }
    if let Some(children) = &node.children {
        for child in children {
            collect_unmapped_shape_slots(child, target_id, targets);
        }
    }
}

/// 将构件链节点（kind=1）下的主要部件（kind=2）与附属部件（kind=3）整合为 `MainComponent`
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn convert_component_node<F: FnMut() -> NodeId>(
    chain_node: &GhpvNode,
    idx: usize,
    total: usize,
    alloc_id: &mut F,
) -> Option<MainComponent> {
    let mut ignored = Vec::new();
    convert_component_node_with_standards(chain_node, idx, total, alloc_id, &mut ignored)
}

/// 将构件链节点整合为 `MainComponent`，并在构造每个节点时同步提取对应的执行标准号
#[cfg_attr(not(test), allow(dead_code))]
fn convert_component_node_with_standards<F: FnMut() -> NodeId>(
    chain_node: &GhpvNode,
    idx: usize,
    total: usize,
    alloc_id: &mut F,
    extracted_stds: &mut Vec<(NodeId, String)>,
) -> Option<MainComponent> {
    let mut ignored_extras = Vec::new();
    convert_component_node_full(
        chain_node,
        idx,
        total,
        alloc_id,
        extracted_stds,
        &mut ignored_extras,
    )
}

/// 将构件链节点整合为 `MainComponent`，同时提取节点级执行标准与元数据型附件信息
pub(super) fn convert_component_node_full<F: FnMut() -> NodeId>(
    chain_node: &GhpvNode,
    idx: usize,
    total: usize,
    alloc_id: &mut F,
    extracted_stds: &mut Vec<(NodeId, String)>,
    extracted_meta_extras: &mut Vec<(String, String)>,
) -> Option<MainComponent> {
    let mut ignored_shape_slots = HashMap::new();
    convert_component_node_full_with_shape_slots(
        chain_node,
        idx,
        total,
        alloc_id,
        extracted_stds,
        extracted_meta_extras,
        &mut ignored_shape_slots,
    )
}

pub(super) fn convert_component_node_full_with_shape_slots<F: FnMut() -> NodeId>(
    chain_node: &GhpvNode,
    idx: usize,
    total: usize,
    alloc_id: &mut F,
    extracted_stds: &mut Vec<(NodeId, String)>,
    extracted_meta_extras: &mut Vec<(String, String)>,
    shape_slot_targets: &mut HashMap<i64, HashSet<NodeId>>,
) -> Option<MainComponent> {
    let chain_name = chain_node.name.clone().unwrap_or_default();
    let children = chain_node.children.as_deref().unwrap_or_default();

    // 寻找主构件节点（kind == 2）
    let main_sub = children.iter().find(|n| n.kind == Some(2));
    let main_sub_node = main_sub?;

    let part_type = main_sub_node.part_type.unwrap_or(1000);
    let props = main_sub_node.additional_data.clone().unwrap_or_default();
    let contrast = main_sub_node.contrast.as_ref();

    // 提取材质（优先从主构件提取，次选子构件或默认 Q345R）
    let material = extract_str_any(
        &props,
        contrast,
        &["Material", "material"],
        &["材料", "材质"],
    )
    .or_else(|| {
        main_sub_node
            .children
            .as_deref()
            .unwrap_or_default()
            .iter()
            .find_map(|sub| {
                sub.additional_data.as_ref().and_then(|p| {
                    extract_str_by_label_or_key(p, "Material", "材料")
                        .filter(|m| !m.trim().is_empty())
                })
            })
    })
    .unwrap_or_else(|| "Q345R".to_string());

    let density_kg_m3 = extract_f64_any(
        &props,
        contrast,
        &["MaterialDensity", "density"],
        &["材料密度", "密度"],
    )
    .map_or(7850.0, |d| if d < 50.0 { d * 1000.0 } else { d });

    let visual = main_sub_node
        .color
        .as_ref()
        .map_or(PartVisual::rgb(140, 180, 220), |c| PartVisual {
            r: c.r,
            g: c.g,
            b: c.b,
            alpha: c.a,
            visible: true,
        });

    // 核心参数映射根据 partType 区分
    let kind = match part_type {
        // 1070 / 1060: 筒体 / 液包筒体 (Cylinder) 或膨胀节 (ExpansionJoint)
        1070 | 1060 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["f_shelldiameter", "inner_dia", "shell_diameter", "Di", "ID"],
                &["筒体直径(mm)", "筒体直径", "内径", "筒体内径"],
            )
            .unwrap_or(1000.0);

            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["g_shellthickness", "thk", "shell_thk", "thickness"],
                &["筒体厚度(mm)", "筒体厚度", "壁厚", "厚度"],
            )
            .unwrap_or(16.0);

            let length_mm = extract_f64_any(
                &props,
                contrast,
                &["h_shelllength", "shell_length", "length", "L"],
                &["筒体长度(mm)", "筒体长度", "长度(mm)", "高度"],
            )
            .unwrap_or(1000.0);

            let pv_kind = main_sub_node
                .user_def_data
                .as_ref()
                .and_then(|u| u.get("pv_kind"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| extract_str_any(&props, contrast, &["pv_kind"], &["构件类型"]));
            if pv_kind.as_deref() == Some("ExpansionJoint") {
                let wave_count = extract_f64_any(&props, contrast, &["wave_count"], &["波数"])
                    .map_or(3u32, |v| (v.round() as u32).clamp(1, 20));
                let wave_height_mm =
                    extract_f64_any(&props, contrast, &["wave_height_mm"], &["波高"])
                        .unwrap_or(40.0);
                let wave_pitch_mm =
                    extract_f64_any(&props, contrast, &["wave_pitch_mm"], &["波距"])
                        .unwrap_or(60.0);
                let ply_count = extract_f64_any(&props, contrast, &["ply_count"], &["层数"])
                    .map_or(1u32, |v| (v.round() as u32).clamp(1, 8));
                let standard =
                    extract_str_any(&props, contrast, &["stand", "standard"], &["执行标准"])
                        .unwrap_or_else(|| "GB/T 16749-2018".to_string());
                MainComponentKind::ExpansionJoint {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                    wave_count,
                    wave_height_mm,
                    wave_pitch_mm,
                    ply_count,
                    standard,
                }
            } else {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                }
            }
        }
        // 1170: 储罐罐底 (TankBottom)——真实键 tkbt_D / tkbt_BottomTHK / tkbt_AnnularTHK 优先
        1170 => {
            let diameter_mm = extract_f64_any(
                &props,
                contrast,
                TANK_BOTTOM_DIAMETER_KEYS,
                &["储罐内径", "内径"],
            )
            .unwrap_or(3000.0);
            let plate_thickness_mm =
                extract_f64_any(&props, contrast, TANK_BOTTOM_PLATE_KEYS, &["厚度", "壁厚"])
                    .unwrap_or(8.0);
            let annular_ring_thickness_mm =
                extract_f64_any(&props, contrast, TANK_BOTTOM_ANNULAR_KEYS, &["环板厚度"])
                    .unwrap_or(plate_thickness_mm + 2.0);
            MainComponentKind::TankBottom {
                diameter_mm,
                plate_thickness_mm,
                annular_ring_thickness_mm,
                slope_ratio: 0.015,
            }
        }
        // 1180: 储罐罐壁 (Cylinder)——真实键 ID / tankShell_thki / Height 优先（thkList 多层写法如 8*8 时回退 tankShell_thki）
        1180 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                TANK_SHELL_DIAMETER_KEYS,
                &["储罐内径", "内径"],
            )
            .unwrap_or(3000.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                TANK_SHELL_THICKNESS_KEYS,
                &["厚度", "壁厚"],
            )
            .unwrap_or(10.0);
            let length_mm = extract_f64_any(
                &props,
                contrast,
                TANK_SHELL_HEIGHT_KEYS,
                &["总高(mm)", "高度", "总高"],
            )
            .unwrap_or(4000.0);
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            }
        }
        // 1190: 储罐罐顶 (TankRoof)——真实键 TankRoof_Dome_D1(内径) / TankRoof_Type(型式) 优先
        1190 => {
            let diameter_mm = extract_f64_any(
                &props,
                contrast,
                TANK_ROOF_DIAMETER_KEYS,
                &["储罐内径", "内径"],
            )
            .unwrap_or(3000.0);
            let thickness_mm =
                extract_f64_any(&props, contrast, &["thk", "thickness"], &["厚度", "壁厚"])
                    .unwrap_or(6.0);
            let rise_height_mm =
                extract_f64_any(&props, contrast, &["Height", "rise"], &["拱高", "高度"])
                    .unwrap_or(diameter_mm * 0.15);
            let roof_kind =
                match extract_str_any(&props, contrast, TANK_ROOF_TYPE_KEYS, &["罐顶型式"])
                    .as_deref()
                {
                    Some(t) if t.contains("锥顶") => TankRoofKind::Cone,
                    _ => TankRoofKind::Dome,
                };
            MainComponentKind::TankRoof {
                diameter_mm,
                thickness_mm,
                roof_kind,
                rise_height_mm,
            }
        }
        // 1080: 塔器裙座 (Skirt)
        1080 => {
            let bottom_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["g_ID", "ID", "skirt_id"],
                &["裙座内径ID", "内径"],
            )
            .unwrap_or(1600.0);
            let top_diameter_mm = extract_f64_any(
                &props,
                contrast,
                SKIRT_TOP_DIAMETER_KEYS,
                &["上部内径TD", "上部内径"],
            )
            .unwrap_or(bottom_diameter_mm);
            let height_mm = extract_f64_any(
                &props,
                contrast,
                &["i_SkirtH", "skirt_h", "height"],
                &["裙座高度", "高度"],
            )
            .unwrap_or(3000.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["j_SkirtTHK", "skirt_thk", "thickness"],
                &["裙座厚度", "厚度"],
            )
            .unwrap_or(12.0);
            let anchor_bolt_size = extract_str_any(
                &props,
                contrast,
                &["m_boltSize", "skirt_anchorboltsize", "bolt_size"],
                &["地脚螺栓规格", "螺栓规格"],
            )
            .unwrap_or_else(|| "M36".to_string());
            let overlap_bottom_head =
                extract_str_any(&props, contrast, &["overlap_bottom_head"], &["搭接下封头"])
                    .is_none_or(|v| v != "0" && !v.eq_ignore_ascii_case("false"));
            let base_ring_od_mm = extract_f64_any(
                &props,
                contrast,
                &[
                    "base_ring_od_mm",
                    "base_ring_od",
                    "q_basePlateOD",
                    "skirt_baseod",
                ],
                &["基础环外径"],
            )
            .unwrap_or(bottom_diameter_mm + 260.0);
            let base_ring_thickness_mm = extract_f64_any(
                &props,
                contrast,
                &[
                    "base_ring_thickness_mm",
                    "base_ring_thk",
                    "r_basePlateTHK",
                    "skirt_detb",
                ],
                &["基础环厚度"],
            )
            .unwrap_or(24.0);
            let anchor_bolt_count = extract_f64_any(
                &props,
                contrast,
                &[
                    "anchor_bolt_count",
                    "bolt_count",
                    "n_boltNumber",
                    "skirt_anchorboltquantity",
                ],
                &["地脚螺栓数量"],
            )
            .map_or(16u32, |n| (n.round() as u32).clamp(4, 64));
            let anchor_bolt_circle_mm = extract_f64_any(
                &props,
                contrast,
                &[
                    "anchor_bolt_circle_mm",
                    "bolt_circle",
                    "o_BCD",
                    "skirt_basebcd",
                ],
                &["地脚螺栓分布圆"],
            )
            .unwrap_or(bottom_diameter_mm + 160.0);
            // R2：螺栓座型式与筋板/盖板/垫板细节优先取高惠真实键，未命中时沿用模型默认
            let chair_default = SkirtChairSpec::default();
            let same_cap_width =
                extract_str_any(&props, contrast, &["skirt_samewidth"], &["盖板同宽"])
                    .map_or(chair_default.same_cap_width, |v| {
                        v != "0" && !v.eq_ignore_ascii_case("false")
                    });
            let chair_spec = SkirtChairSpec {
                chair_type: extract_str_any(
                    &props,
                    contrast,
                    SKIRT_CHAIR_TYPE_KEYS,
                    &["螺栓座型式"],
                )
                .unwrap_or(chair_default.chair_type),
                rib_thickness_mm: extract_f64_any(
                    &props,
                    contrast,
                    &["t_ribbedePlateTHK", "skirt_detg"],
                    &["筋板厚度"],
                )
                .unwrap_or(chair_default.rib_thickness_mm),
                rib_height_mm: extract_f64_any(
                    &props,
                    contrast,
                    &["s_ribbedePlateH", "skirt_l1"],
                    &["筋板高度", "螺栓座高度"],
                )
                .unwrap_or(chair_default.rib_height_mm),
                cap_thickness_mm: extract_f64_any(
                    &props,
                    contrast,
                    &["u_coverPlateTHK", "skirt_detc"],
                    &["盖板厚度"],
                )
                .unwrap_or(chair_default.cap_thickness_mm),
                pad_thickness_mm: extract_f64_any(
                    &props,
                    contrast,
                    &["v_padPlateTHK", "skirt_detz"],
                    &["垫板厚度"],
                )
                .unwrap_or(chair_default.pad_thickness_mm),
                same_cap_width,
                ..chair_default
            };
            MainComponentKind::Skirt {
                top_diameter_mm,
                bottom_diameter_mm,
                thickness_mm,
                height_mm,
                overlap_bottom_head,
                base_ring_od_mm,
                base_ring_thickness_mm,
                anchor_bolt_count,
                anchor_bolt_size,
                anchor_bolt_circle_mm,
                chair_spec,
            }
        }
        // 1130: 平盖 (FlatCover)——真实键 fh_deth(厚度)/fh_Dc(外径) 优先，旧键回退
        1130 => {
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                FLAT_COVER_THICKNESS_KEYS,
                &["平盖厚度", "厚度"],
            )
            .unwrap_or(40.0);
            let outer_diameter_mm = extract_f64_any(
                &props,
                contrast,
                FLAT_COVER_DIAMETER_KEYS,
                &["外径", "法兰外径"],
            )
            .unwrap_or(1000.0);
            MainComponentKind::FlatCover {
                outer_diameter_mm,
                thickness_mm,
            }
        }
        // 1010: 锥壳 (Cone)
        1010 => {
            let raw_d1_mm = extract_f64_any(
                &props,
                contrast,
                &["i_cone_d_", "cone_d_", "d1", "cone_d1"],
                &["小端内径", "小端直径"],
            )
            .unwrap_or(500.0);
            let raw_d2_mm = extract_f64_any(
                &props,
                contrast,
                &["j_cone_D", "cone_D", "d2", "cone_d2"],
                &["大端内径", "大端直径"],
            )
            .unwrap_or(1000.0);
            let small_d = raw_d1_mm.min(raw_d2_mm);
            let large_d = raw_d1_mm.max(raw_d2_mm);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["k_cone_t", "cone_t", "thk", "thickness"],
                &["厚度", "壁厚"],
            )
            .unwrap_or(16.0);
            let length_mm = extract_f64_any(
                &props,
                contrast,
                &["l_cone_H", "cone_H", "cone_h", "length"],
                &["锥体总长", "总长", "高度"],
            )
            .unwrap_or(800.0);
            // 物理重心不变量第一优先：圆台质心永远偏向大端（距起始截面 > H/2 则小端在前，否则大端在前）
            let com = extract_f64_any(
                &props,
                contrast,
                &["ha_CentreOfMass", "CentreOfMass", "ka_GravityCenter"],
                &["质心(距焊缝线)", "质心(距起始点)", "质心"],
            );
            let cone_overturn =
                extract_str_any(&props, contrast, &["cone_overturn"], &["锥壳反向"])
                    .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
            let (d1_mm, d2_mm) = if let Some(c) = com
                && length_mm > 1.0
                && (large_d - small_d).abs() > 1.0
                && (c - length_mm * 0.5).abs() > length_mm * 0.002
            {
                if c > length_mm * 0.5 {
                    (small_d, large_d)
                } else {
                    (large_d, small_d)
                }
            } else if cone_overturn {
                (raw_d2_mm, raw_d1_mm)
            } else {
                (raw_d1_mm, raw_d2_mm)
            };
            MainComponentKind::Cone {
                d1_mm,
                d2_mm,
                thickness_mm,
                length_mm,
            }
        }
        // 1040: 设备法兰 (EquipmentFlange)
        1040 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &[
                    "p_Bdflid",
                    "bdflid",
                    "inner_dia",
                    "k_Bdflstddn",
                    "bdflstddn",
                ],
                &["法兰内径", "公称直径", "公称通径"],
            )
            .unwrap_or(600.0);
            let outer_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["q_Bdflod", "bdflod", "outer_dia", "od"],
                &["法兰外径", "外径"],
            )
            .unwrap_or(900.0);
            let height_mm = extract_f64_any(
                &props,
                contrast,
                &["s_TotalHeight", "bdflwh", "o_Bdflthk", "bdflthk", "thk"],
                &["法兰总高", "法兰盘厚度", "法兰厚度"],
            )
            .unwrap_or(120.0);
            let pn_mpa = extract_f64_any(
                &props,
                contrast,
                &["j_Bdflstdpn", "bdflstdpn", "pn"],
                &["公称压力", "法兰压力等级"],
            )
            .map_or(2.5, |p| {
                if p >= 100.0 {
                    p * 0.006_895 // 300 磅级折算约为 2.0~4.0 MPa
                } else {
                    p
                }
            });
            let facing = extract_str_any(
                &props,
                contrast,
                &["n_Bdflfacetype", "bdflfacetype", "facing"],
                &["法兰密封面", "密封面"],
            )
            .unwrap_or_else(|| "RF".to_string());
            let bolt_count = extract_f64_any(
                &props,
                contrast,
                &["so_nn", "bdflboltnumb", "bolt_count"],
                &["螺栓孔数", "螺栓数量"],
            )
            .map_or(24u32, |n| {
                if (4.0..=300.0).contains(&n) {
                    n as u32
                } else {
                    24u32
                }
            });
            // 高惠规范实证：flange_overturn="0" 表示锥脖在前(-axis)、密封盘面在后(+axis)，对应本核 flipped=true；
            // flange_overturn="1" 表示密封盘面在前(-axis)、锥脖在后(+axis)，对应本核 flipped=false；
            // 缺失显式标志时按质心偏移（> h/2 则盘面偏后）推断，均无时交由装配链垫片邻居校准。
            let explicit_overturn =
                extract_str_any(&props, contrast, &["flange_overturn"], &["法兰反向"]).and_then(
                    |v| {
                        let s = v.trim();
                        if s == "0" || s.eq_ignore_ascii_case("false") {
                            Some(true)
                        } else if s == "1" || s.eq_ignore_ascii_case("true") {
                            Some(false)
                        } else {
                            None
                        }
                    },
                );
            let com = extract_f64_any(
                &props,
                contrast,
                &["ha_CentreOfMass", "CentreOfMass", "ka_GravityCenter"],
                &["质心(距焊缝线)", "质心(距起始点)", "质心"],
            );
            let flipped = if let Some(f) = explicit_overturn {
                f
            } else if let Some(c) = com
                && height_mm > 1.0
                && (c - height_mm * 0.5).abs() > height_mm * 0.002
            {
                c > height_mm * 0.5
            } else {
                false
            };

            MainComponentKind::EquipmentFlange {
                inner_diameter_mm,
                outer_diameter_mm,
                height_mm,
                bolt_count,
                facing,
                pn_mpa,
                flipped,
            }
        }
        // 1050: 垫片 (Gasket)
        1050 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["gbfl_msg_gakd1", "h_GasketDN", "gasket_DN", "dn"],
                &["垫片公称直径", "公称直径"],
            )
            .unwrap_or(600.0);
            let outer_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["gbfl_msg_gakd2", "gasket_od"],
                &["垫片外径"],
            )
            .unwrap_or(inner_diameter_mm + 60.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["gbfl_msg_gakthk1", "gasket_thk", "thk"],
                &["垫片厚度", "厚度"],
            )
            .unwrap_or(3.0);
            let radial_expand_mm = extract_f64_any(
                &props,
                contrast,
                &["gasket_radial_expand"],
                &["垫片径向扩大"],
            )
            .unwrap_or(0.0);
            MainComponentKind::Gasket {
                inner_diameter_mm,
                outer_diameter_mm,
                thickness_mm,
                radial_expand_mm,
            }
        }
        // 1090 / 1100 / 1120: 固定管板 / U形管板 / 焊接管板 (Tubesheet)
        // R2：换热管外径 / 心距 / 孔数取数据真实键——同链管排(3140) contrast 的 tube_od / tube_pitch、换热管子节点 f_TubeOd、
        // 管板自身 tube_holes_number 或管排 f_tubeNumber；旧导出键 tube_od / tube_pitch / hole_count 回退
        1090 | 1100 | 1120 => {
            let direct_od = extract_f64_any(&props, contrast, &["k_", "od"], &["管板外径", "外径"]);
            let direct_thk = extract_f64_any(
                &props,
                contrast,
                &["j_", "uc_", "thk"],
                &["管板厚度", "起始点到结束点距", "厚度"],
            );
            let (sub_od, sub_thk) = main_sub_node
                .children
                .as_deref()
                .unwrap_or_default()
                .iter()
                .find_map(|sub| {
                    sub.additional_data.as_ref().map(|p| {
                        let od = extract_f64(p, "k_").unwrap_or(1200.0);
                        let thk = extract_f64(p, "j_").unwrap_or(80.0);
                        (od, thk)
                    })
                })
                .unwrap_or((1200.0, 80.0));
            let layout = children
                .iter()
                .find(|n| n.kind == Some(3) && n.part_type == Some(3140));
            let empty_props = HashMap::new();
            let layout_props = layout
                .and_then(|l| l.additional_data.as_ref())
                .unwrap_or(&empty_props);
            let layout_contrast = layout.and_then(|l| l.contrast.as_ref());
            let tube_child_props = layout
                .and_then(|l| l.children.as_deref())
                .and_then(|c| c.iter().find(|s| s.name.as_deref() == Some("换热管")))
                .and_then(|s| s.additional_data.as_ref());
            let layout_tube_od = tube_child_props
                .and_then(|p| {
                    extract_f64_any(
                        p,
                        None,
                        &["f_TubeOd", "od", "tube_od"],
                        &["换热管直径", "管外径"],
                    )
                })
                .or_else(|| {
                    extract_f64_any(
                        layout_props,
                        layout_contrast,
                        TUBE_LAYOUT_OD_KEYS,
                        &["换热管直径"],
                    )
                });
            let layout_tube_pitch = tube_child_props
                .and_then(|p| extract_f64_any(p, None, &["pitch", "tube_pitch"], &["管心距"]))
                .or_else(|| {
                    extract_f64_any(
                        layout_props,
                        layout_contrast,
                        TUBE_LAYOUT_PITCH_KEYS,
                        &["管心距"],
                    )
                });
            let tube_od_mm = layout_tube_od
                .or_else(|| extract_f64_any(&props, contrast, &["tube_od"], &["换热管外径"]))
                .unwrap_or(19.05);
            let tube_pitch_mm = layout_tube_pitch
                .or_else(|| extract_f64_any(&props, contrast, &["tube_pitch"], &["管心距"]))
                .unwrap_or(25.0);
            let hole_count =
                extract_f64_any(&props, contrast, TUBESHEET_HOLE_COUNT_KEYS, &["孔数"])
                    .filter(|v| *v > 0.0)
                    .or_else(|| {
                        extract_f64_any(
                            layout_props,
                            layout_contrast,
                            TUBE_LAYOUT_TUBE_COUNT_KEYS,
                            &["换热管数"],
                        )
                    })
                    .or_else(|| extract_f64_any(&props, contrast, &["hole_count"], &["钻孔数量"]))
                    .map_or(680u32, |v| (v.round() as u32).clamp(0, 100_000));
            MainComponentKind::Tubesheet {
                outer_diameter_mm: direct_od.unwrap_or(sub_od),
                thickness_mm: direct_thk.unwrap_or(sub_thk),
                tube_od_mm,
                tube_pitch_mm,
                hole_count,
            }
        }
        // 1020 / 1030: 封头 (EllipticalHead / SphericalDishedHead) 或球壳 (SphereShell)
        1020 | 1030 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &[
                    "head_diameter",
                    "f_HeadDia",
                    "head_dia",
                    "f_shelldiameter",
                    "inner_dia",
                    "Di",
                ],
                &[
                    "椭圆封头直径",
                    "封头直径",
                    "封头内径",
                    "筒体直径(mm)",
                    "内径",
                ],
            )
            .unwrap_or(1000.0);

            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &[
                    "head_nominal_thk",
                    "thk",
                    "g_shellthickness",
                    "head_min_thk",
                    "headthkBFforming",
                ],
                &[
                    "椭圆名义厚度",
                    "名义厚度",
                    "封头厚度",
                    "厚度",
                    "筒体厚度(mm)",
                    "最小成型厚度",
                    "投料厚度",
                ],
            )
            .unwrap_or(16.0);

            let pv_kind = main_sub_node
                .user_def_data
                .as_ref()
                .and_then(|u| u.get("pv_kind"))
                .and_then(|v| v.as_str())
                .map(str::to_string)
                .or_else(|| extract_str_any(&props, contrast, &["pv_kind"], &["构件类型"]));
            if pv_kind.as_deref() == Some("SphereShell") {
                let petal_bands =
                    extract_f64_any(&props, contrast, &["petal_bands"], &["瓜瓣带数"])
                        .map_or(3u32, |v| (v.round() as u32).clamp(2, 12));
                MainComponentKind::SphereShell {
                    inner_diameter_mm,
                    thickness_mm,
                    petal_bands,
                }
            } else {
                let straight_flange_mm = extract_f64_any(
                    &props,
                    contrast,
                    &["ellipskirtlen", "straight_h", "skirt_len"],
                    &["直边高度", "直边长", "直边高"],
                )
                .unwrap_or(if inner_diameter_mm <= 2000.0 {
                    25.0
                } else {
                    40.0
                });

                let standard = extract_str_any(
                    &props,
                    contrast,
                    &["ellipstandard", "stand", "standard"],
                    &["封头标准", "执行标准"],
                )
                .unwrap_or_else(|| "GB/T 25198-2023".to_string());

                // 核心：封头朝向（flipped）判别：优先显式 isOverturn / head_flipped，次选质心，最后按装配链位置
                let explicit_flipped = extract_str_any(
                    &props,
                    contrast,
                    &["isOverturn", "head_flipped"],
                    &["封头反向"],
                )
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"));
                let cg = extract_f64_any(
                    &props,
                    contrast,
                    &["CentreOfMass", "ha_CentreOfMass", "ka_GravityCenter"],
                    &["质心(距焊缝线)", "质心(距起始点)", "质心"],
                );
                let flipped = if let Some(f) = explicit_flipped {
                    f
                } else if let Some(c) = cg {
                    c < -0.001
                } else {
                    idx == 0 || idx < total / 2
                };

                if pv_kind.as_deref() == Some("SphericalDishedHead") {
                    let head_kind =
                        match extract_str_any(&props, contrast, &["head_kind"], &["封头型式"])
                            .as_deref()
                        {
                            Some("Hemispherical") => SphericalHeadKind::Hemispherical,
                            Some("SphericalCap") => SphericalHeadKind::SphericalCap,
                            _ => SphericalHeadKind::Torispherical,
                        };
                    let crown_radius_mm =
                        extract_f64_any(&props, contrast, &["crown_radius_mm"], &["球面半径"])
                            .unwrap_or(inner_diameter_mm * 0.9);
                    let knuckle_radius_mm =
                        extract_f64_any(&props, contrast, &["knuckle_radius_mm"], &["过渡半径"])
                            .unwrap_or(inner_diameter_mm * 0.1);
                    MainComponentKind::SphericalDishedHead {
                        head_kind,
                        inner_diameter_mm,
                        thickness_mm,
                        crown_radius_mm,
                        knuckle_radius_mm,
                        straight_flange_mm,
                        flipped,
                        standard,
                    }
                } else {
                    let blank_thickness_mm =
                        extract_f64_any(&props, contrast, &["headthkBFforming"], &["投料厚度"])
                            .unwrap_or(thickness_mm + 2.0);

                    let min_formed_thickness_mm =
                        extract_f64_any(&props, contrast, &["head_min_thk"], &["最小成型厚度"])
                            .unwrap_or(thickness_mm * 0.85);

                    MainComponentKind::EllipticalHead {
                        inner_diameter_mm,
                        thickness_mm,
                        blank_thickness_mm,
                        min_formed_thickness_mm,
                        straight_flange_mm,
                        flipped,
                        standard,
                    }
                }
            }
        }
        // 1110: 波纹膨胀节 (ExpansionJoint)
        1110 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["expan_dns", "k_expan_do", "expan_do"],
                &["公称直径", "外径"],
            )
            .unwrap_or(1000.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["expan_s", "l_expan_s", "thk"],
                &["壁厚", "厚度"],
            )
            .unwrap_or(10.0);
            let length_mm = extract_f64_any(
                &props,
                contrast,
                &["expan_total_length", "o_expan_total_length", "length"],
                &["总长", "膨胀节总长"],
            )
            .unwrap_or(320.0);
            let wave_count =
                extract_f64_any(&props, contrast, &["expan_nb", "h_expan_nb"], &["波数"])
                    .map_or(2u32, |v| (v.round() as u32).clamp(1, 20));
            let wave_height_mm =
                extract_f64_any(&props, contrast, &["expan_h", "i_expan_h"], &["波高"])
                    .unwrap_or(80.0);
            let wave_pitch_mm =
                extract_f64_any(&props, contrast, &["expan_p", "n_expan_p"], &["波距"])
                    .unwrap_or(120.0);
            let standard = extract_str_any(
                &props,
                contrast,
                &["expan_standard", "p_expan_standard"],
                &["执行标准"],
            )
            .unwrap_or_else(|| "GB/T 16749-2018".to_string());
            MainComponentKind::ExpansionJoint {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
                wave_count,
                wave_height_mm,
                wave_pitch_mm,
                ply_count: 1,
                standard,
            }
        }
        // 1210: 夹套筒体
        1210 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["h_dj", "f_ds", "InnerShellDsi"],
                &["夹套内径", "内筒直径"],
            )
            .unwrap_or(1200.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["i_tj", "g_ts", "InnerShellts"],
                &["夹套壁厚", "壁厚"],
            )
            .unwrap_or(10.0);
            let length_mm = extract_f64_any(
                &props,
                contrast,
                &["ia_Hj", "length"],
                &["夹套长度", "长度"],
            )
            .unwrap_or(2000.0);
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            }
        }
        // 1280: 夹套椭圆封头
        1280 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["Jkehab_dj", "Jkehab_di"],
                &["夹套封头直径", "封头直径"],
            )
            .unwrap_or(1200.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["Jkehab_detn", "Jkehab_deti", "headthkBFforming"],
                &["名义厚度", "厚度"],
            )
            .unwrap_or(10.0);
            let straight_flange_mm =
                extract_f64_any(&props, contrast, &["Jkehab_hj", "Jkehab_hi"], &["直边高度"])
                    .unwrap_or(25.0);
            let min_formed_thickness_mm =
                extract_f64_any(&props, contrast, &["Jkehab_minthk"], &["最小成型厚度"])
                    .unwrap_or(thickness_mm * 0.85);
            let flipped = extract_str_any(&props, contrast, &["isOverturn"], &["封头反向"])
                .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
            let standard = extract_str_any(&props, contrast, &["ellipstandard"], &["执行标准"])
                .unwrap_or_else(|| "GB/T 25198-2023".to_string());
            MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                thickness_mm,
                blank_thickness_mm: thickness_mm,
                min_formed_thickness_mm,
                straight_flange_mm,
                flipped,
                standard,
            }
        }
        // 1260: 三通/四通管件
        1260 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["id1", "Tees_d0", "DN", "Tees_dn"],
                &["公称直径", "内径"],
            )
            .unwrap_or(100.0);
            let thickness_mm =
                extract_f64_any(&props, contrast, &["thk1", "Tees_t0"], &["壁厚", "厚度"])
                    .unwrap_or(6.0);
            let length_mm = extract_f64_any(&props, contrast, &["length1", "Tees_c1"], &["长度"])
                .unwrap_or(150.0);
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            }
        }
        // 1270: 虚拟筒体
        1270 => {
            let inner_diameter_mm =
                extract_f64_any(&props, contrast, &["vshell_id"], &["内径"]).unwrap_or(300.0);
            let thickness_mm =
                extract_f64_any(&props, contrast, &["vshell_thk"], &["厚度"]).unwrap_or(10.0);
            let length_mm =
                extract_f64_any(&props, contrast, &["vshell_length"], &["长度"]).unwrap_or(200.0);
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            }
        }
        _ => MainComponentKind::Cylinder {
            inner_diameter_mm: 1000.0,
            thickness_mm: 14.0,
            length_mm: 500.0,
        },
    };

    // R3：未识别 partType 保留占位几何，但构件名加可识别后缀（审计侧同步计入 UnknownPartType 告警）
    let name = if KNOWN_MAIN_PART_TYPES.contains(&part_type) {
        chain_name
    } else {
        format!(
            "{chain_name}{UNKNOWN_PART_NAME_MARK}{part_type} partKey={}]",
            main_sub_node.part_key.as_deref().unwrap_or("")
        )
    };

    let (cylinder_len, cylinder_radius) = match &kind {
        MainComponentKind::Cylinder {
            length_mm,
            inner_diameter_mm,
            thickness_mm,
        } => (
            Some(*length_mm),
            Some((*inner_diameter_mm + *thickness_mm * 2.0) * 0.5),
        ),
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            straight_flange_mm,
            ..
        }
        | MainComponentKind::SphericalDishedHead {
            inner_diameter_mm,
            thickness_mm,
            straight_flange_mm,
            ..
        } => (
            Some(*straight_flange_mm),
            Some((*inner_diameter_mm + *thickness_mm * 2.0) * 0.5),
        ),
        MainComponentKind::Skirt {
            top_diameter_mm,
            thickness_mm,
            height_mm,
            ..
        } => (
            Some(*height_mm),
            Some((*top_diameter_mm + *thickness_mm * 2.0) * 0.5),
        ),
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => (
            Some(*length_mm),
            Some((*d1_mm + *d2_mm) * 0.25 + *thickness_mm),
        ),
        _ => (None, None),
    };
    let is_parent_head = matches!(
        kind,
        MainComponentKind::EllipticalHead { .. }
            | MainComponentKind::SphericalDishedHead { .. }
            | MainComponentKind::FlatCover { .. }
            | MainComponentKind::TankRoof { .. }
    );

    // 收集挂载在当前主构件链上的全部附属构件 (kind == 3)
    let mut attachments = Vec::new();
    let mut att_idx = 0;
    let empty_att_props = HashMap::new();
    for sub in children {
        if sub.kind == Some(3) {
            if let Some(pt) = sub.part_type
                && META_ATTACHMENT_PART_TYPES.contains(&pt)
            {
                collect_meta_attachment(sub, extracted_meta_extras);
                continue;
            }
            if let Some(att) = convert_attachment_node_with_extras(
                sub,
                cylinder_len,
                cylinder_radius,
                is_parent_head,
                att_idx,
                alloc_id,
                extracted_meta_extras,
            ) {
                collect_shape_slot_targets(sub, att.id, shape_slot_targets);
                let a_props = sub.additional_data.as_ref().unwrap_or(&empty_att_props);
                if let Some(a_std) = extract_str_any(
                    a_props,
                    sub.contrast.as_ref(),
                    &["stand", "standard", "att_gbfl_stand", "flange_stand"],
                    &["执行标准", "法兰标准", "标准"],
                ) && !a_std.trim().is_empty()
                {
                    extracted_stds.push((att.id, a_std.trim().to_string()));
                }
                attachments.push(att);
                att_idx += 1;
            }
        }
    }

    let main_id = alloc_id();
    collect_shape_slot_targets(main_sub_node, main_id, shape_slot_targets);
    for child in children {
        collect_unmapped_shape_slots(child, main_id, shape_slot_targets);
    }
    // 传递暂存协调标记（如无质心锥壳/无显式方向法兰/1060液包母径），在 import.rs 全链校准后自动清除
    if part_type == 1060
        && let Some(md) = extract_f64_any(
            &props,
            contrast,
            &["matherdiameter", "mother_diameter"],
            &["母壳直径"],
        )
        && md > 50.0
    {
        extracted_meta_extras.push((format!("__ghpv_mother_d.{main_id}"), format!("{md}")));
    }
    if part_type == 1010
        && extract_f64_any(
            &props,
            contrast,
            &["ha_CentreOfMass", "CentreOfMass", "ka_GravityCenter"],
            &["质心(距焊缝线)", "质心(距起始点)", "质心"],
        )
        .is_none()
    {
        extracted_meta_extras.push((format!("__ghpv_cone_nocom.{main_id}"), "1".to_string()));
    }
    if part_type == 1040
        && extract_str_any(&props, contrast, &["flange_overturn"], &["法兰反向"]).is_none()
        && extract_f64_any(
            &props,
            contrast,
            &["ha_CentreOfMass", "CentreOfMass", "ka_GravityCenter"],
            &["质心(距焊缝线)", "质心(距起始点)", "质心"],
        )
        .is_none()
    {
        extracted_meta_extras.push((format!("__ghpv_flange_auto.{main_id}"), "1".to_string()));
    }
    if let Some(m_std) = extract_str_any(
        &props,
        contrast,
        &[
            "stand",
            "standard",
            "ellipstandard",
            "expan_standard",
            "p_expan_standard",
        ],
        &["执行标准", "标准"],
    ) && !m_std.trim().is_empty()
    {
        extracted_stds.push((main_id, m_std.trim().to_string()));
    }
    if matches!(part_type, 1060 | 1100 | 1120 | 1210 | 1260 | 1270 | 1280) {
        extracted_meta_extras.push((format!("__ghpv_orig_pt.{main_id}"), part_type.to_string()));
    }
    if let Some(cone_off) = main_sub_node
        .user_def_data
        .as_ref()
        .and_then(|u| u.get("PV_CONE_END_OFFSET"))
    {
        extracted_meta_extras.push((
            format!("__ghpv_cone_end_off.{main_id}"),
            cone_off.to_string(),
        ));
    }
    let dcond_opt = main_sub_node
        .user_def_data
        .as_ref()
        .and_then(|u| u.get("PV_DCOND_JSON"))
        .and_then(|v| v.as_str())
        .map(str::to_string)
        .or_else(|| extract_str_any(&props, contrast, &["PV_DCOND_JSON"], &["单构件设计条件"]));
    if let Some(dcond_json) = dcond_opt
        && let Ok(dc) = serde_json::from_str::<pv_model::ComponentDesignCondition>(&dcond_json)
        && dc.override_enabled
        && let Ok(clean_json) = serde_json::to_string(&dc)
    {
        extracted_meta_extras.push((format!("__dcond.{main_id}"), clean_json));
    }
    let mfg = MfgStatus {
        remark: format_ghpv_metadata_summary(main_sub_node, &props, part_type),
        ..Default::default()
    };
    Some(MainComponent {
        id: main_id,
        name,
        material,
        density_kg_m3,
        kind,
        visual,
        mfg,
        attachments,
    })
}
