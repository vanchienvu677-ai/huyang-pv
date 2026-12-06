//! 高惠 GHPV V2.1 原生主构件与附属件节点构造器（全 63 类对称覆盖）

use super::schema::lookup_ghpv_part_schema;
use super::{GhpvColor, GhpvNode, GhpvPoint3, GhpvProperty, tube_layout_pattern_label};
use pv_model::{
    Attachment, AttachmentKind, InternalBaffleKind, JacketKind, LegType, LiftingLugKind,
    MainComponent, MainComponentKind, PartVisual, PvDocument, SightGlassKind, SphericalHeadKind,
    TankRoofKind, TowerInternalKind, TubeBundleKind,
};
use std::collections::HashMap;

pub(super) fn ghpv_prop(label: &str, value: impl Into<String>) -> GhpvProperty {
    GhpvProperty {
        name: Some(label.to_string()),
        value: Some(value.into()),
    }
}

pub(super) fn ghpv_color(v: PartVisual) -> GhpvColor {
    GhpvColor {
        r: v.r,
        g: v.g,
        b: v.b,
        a: v.alpha,
    }
}

fn clean_user_remark(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.starts_with("[GHPV:") {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn apply_native_schema_identity(
    node: &mut GhpvNode,
    part_type: u32,
    owner_id: Option<&str>,
    loc: GhpvPoint3,
    dir: GhpvPoint3,
    x_dir: GhpvPoint3,
) {
    let schema = lookup_ghpv_part_schema(part_type);
    node.part_type = Some(part_type);
    node.kind = Some(schema.map_or(3, |s| s.kind));
    node.part_key = Some(schema.map_or("", |s| s.part_key).to_string());
    node.part_guid = Some(schema.map_or("", |s| s.part_guid).to_string());
    node.module_id = Some(
        schema
            .map_or("com.gh.vesselparts", |s| s.module_id)
            .to_string(),
    );
    if let Some(oid) = owner_id {
        node.owner_id = Some(oid.to_string());
    }
    node.has_shape = Some(false);
    node.build_state = Some(0);
    node.provider_state = Some(1);
    node.shape_slot = Some(-1);
    node.ax3_loc = Some(loc);
    node.ax3_dir = Some(dir);
    node.ax3_x_dir = Some(x_dir);
    node.display_ax3_loc = Some(GhpvPoint3::xyz(0.0, 0.0, 0.0));
    node.display_ax3_dir = Some(GhpvPoint3::xyz(0.0, 0.0, 1.0));
    node.display_ax3_x_dir = Some(GhpvPoint3::xyz(1.0, 0.0, 0.0));
}

/// 解析导入保留的原 `partType`（不依赖静态名称猜测，支持 `1060/1100/1120/1210/1260/1270/1280/3000/3340/3510` 等精准往返）
fn stored_orig_part_type(doc: &PvDocument, id: u64) -> Option<u32> {
    doc.meta
        .extra_params
        .get(&format!("__ghpv_orig_pt.{id}"))
        .and_then(|s| s.trim().parse::<u32>().ok())
}

/// 构造主构件实体节点（`kind = 2`，含 `contrast` 原生驱动键与 `additionalData` 展示键）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_ghpv_main_subnode(
    doc: &PvDocument,
    mc: &MainComponent,
    node_id: String,
    loc: GhpvPoint3,
    dir: GhpvPoint3,
    x_dir: GhpvPoint3,
    effective_std: &str,
) -> GhpvNode {
    let mut props = HashMap::new();
    let mut contrast = HashMap::new();
    let mut user_def: HashMap<String, serde_json::Value> = HashMap::new();
    contrast.insert("hasValue".to_string(), "1".to_string());
    contrast.insert("MTSTRENGTH_CODE".to_string(), doc.meta.design_code.clone());
    contrast.insert("vessel_mt".to_string(), mc.material.clone());

    let density_t_m3 = mc.density_kg_m3 / 1000.0;
    props.insert(
        "Material".to_string(),
        ghpv_prop("材料", mc.material.clone()),
    );
    props.insert(
        "MaterialDensity".to_string(),
        ghpv_prop("材料密度", format!("{density_t_m3:.3}")),
    );
    props.insert(
        "PartName".to_string(),
        ghpv_prop("零件名称", mc.name.clone()),
    );
    if !effective_std.trim().is_empty() {
        props.insert(
            "stand".to_string(),
            ghpv_prop("执行标准", effective_std.to_string()),
        );
        contrast.insert("vessel_std".to_string(), effective_std.to_string());
    }
    if let Some(rmk) = clean_user_remark(&mc.mfg.remark) {
        props.insert("Remark".to_string(), ghpv_prop("备注", rmk));
    } else {
        props.insert("Remark".to_string(), ghpv_prop("备注", ""));
    }

    if let Some(snap) = doc.get_computed_snapshot(mc.id)
        && snap.weight_kg > 0.0
    {
        props.insert(
            "Weight".to_string(),
            ghpv_prop("总重(kg)", format!("{:.2}", snap.weight_kg)),
        );
        if mc.density_kg_m3 > 0.0 {
            let vol_m3 = snap.weight_kg / mc.density_kg_m3;
            props.insert(
                "Volume".to_string(),
                ghpv_prop("体积(m3)", format!("{vol_m3:.4}")),
            );
        }
    }

    let dcond = doc.get_design_cond(mc.id);
    if dcond.override_enabled
        && let Ok(json) = serde_json::to_string(&dcond)
    {
        user_def.insert("PV_DCOND_JSON".to_string(), serde_json::Value::String(json));
    }

    let mp = doc.get_main_placement(mc.id);
    if mp.end_radial_offset_mm[0].abs() > 0.05 || mp.end_radial_offset_mm[1].abs() > 0.05 {
        user_def.insert(
            "PV_CONE_END_OFFSET".to_string(),
            serde_json::json!(mp.end_radial_offset_mm),
        );
    }

    let orig_pt = stored_orig_part_type(doc, mc.id);
    let mut children: Option<Vec<GhpvNode>> = None;

    let part_type: u32 = match &mc.kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
        } => match orig_pt {
            Some(1060) => {
                contrast.insert("diameter".to_string(), format!("{inner_diameter_mm}"));
                contrast.insert("thickness".to_string(), format!("{thickness_mm}"));
                contrast.insert("length".to_string(), format!("{length_mm}"));
                props.insert(
                    "f_shelldiameter".to_string(),
                    ghpv_prop("筒体直径(mm)", format!("{inner_diameter_mm}")),
                );
                props.insert(
                    "g_shellthickness".to_string(),
                    ghpv_prop("筒体厚度(mm)", format!("{thickness_mm}")),
                );
                props.insert(
                    "h_shelllength".to_string(),
                    ghpv_prop("筒体长度(mm)", format!("{length_mm}")),
                );
                1060
            }
            Some(1210) => {
                contrast.insert("InnerShellDsi".to_string(), format!("{inner_diameter_mm}"));
                contrast.insert("InnerShellts".to_string(), format!("{thickness_mm}"));
                props.insert(
                    "h_dj".to_string(),
                    ghpv_prop("夹套内径", format!("{inner_diameter_mm}")),
                );
                props.insert(
                    "i_tj".to_string(),
                    ghpv_prop("夹套壁厚", format!("{thickness_mm}")),
                );
                props.insert(
                    "ia_Hj".to_string(),
                    ghpv_prop("夹套长度", format!("{length_mm}")),
                );
                1210
            }
            Some(1260) => {
                contrast.insert("Tees_d0".to_string(), format!("{inner_diameter_mm}"));
                contrast.insert("Tees_d1".to_string(), format!("{inner_diameter_mm}"));
                contrast.insert("Tees_t0".to_string(), format!("{thickness_mm}"));
                contrast.insert("Tees_t1".to_string(), format!("{thickness_mm}"));
                contrast.insert("Tees_c1".to_string(), format!("{length_mm}"));
                props.insert(
                    "id1".to_string(),
                    ghpv_prop("内径", format!("{inner_diameter_mm}")),
                );
                props.insert(
                    "thk1".to_string(),
                    ghpv_prop("壁厚", format!("{thickness_mm}")),
                );
                props.insert(
                    "length1".to_string(),
                    ghpv_prop("长度", format!("{length_mm}")),
                );
                1260
            }
            Some(1270) => {
                contrast.insert("vshell_id".to_string(), format!("{inner_diameter_mm}"));
                contrast.insert("vshell_thk".to_string(), format!("{thickness_mm}"));
                contrast.insert("vshell_length".to_string(), format!("{length_mm}"));
                1270
            }
            _ => {
                contrast.insert(
                    "f_shelldiameter".to_string(),
                    format!("{inner_diameter_mm}"),
                );
                contrast.insert("g_shellthickness".to_string(), format!("{thickness_mm}"));
                contrast.insert("h_shelllength".to_string(), format!("{length_mm}"));
                contrast.insert("shellID".to_string(), format!("{inner_diameter_mm}"));
                contrast.insert("shellTHK".to_string(), format!("{thickness_mm}"));
                contrast.insert("shellLength".to_string(), format!("{length_mm}"));
                props.insert(
                    "f_shelldiameter".to_string(),
                    ghpv_prop("筒体直径(mm)", format!("{inner_diameter_mm}")),
                );
                props.insert(
                    "g_shellthickness".to_string(),
                    ghpv_prop("筒体厚度(mm)", format!("{thickness_mm}")),
                );
                props.insert(
                    "h_shelllength".to_string(),
                    ghpv_prop("筒体长度(mm)", format!("{length_mm}")),
                );
                props.insert(
                    "m_Specification".to_string(),
                    ghpv_prop(
                        "规格描述",
                        format!("DN{inner_diameter_mm:.0}X{thickness_mm:.0} L={length_mm:.0}"),
                    ),
                );
                1070
            }
        },
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            blank_thickness_mm,
            min_formed_thickness_mm,
            straight_flange_mm,
            flipped,
            standard,
        } => {
            if orig_pt == Some(1280) {
                contrast.insert("Jkehab_dj".to_string(), format!("{inner_diameter_mm}"));
                contrast.insert("Jkehab_detn".to_string(), format!("{thickness_mm}"));
                contrast.insert(
                    "Jkehab_minthk".to_string(),
                    format!("{min_formed_thickness_mm}"),
                );
                contrast.insert("Jkehab_hj".to_string(), format!("{straight_flange_mm}"));
                contrast.insert(
                    "isOverturn".to_string(),
                    if *flipped { "1" } else { "0" }.to_string(),
                );
                contrast.insert("ellipstandard".to_string(), standard.clone());
                1280
            } else {
                let curve_h = inner_diameter_mm * 0.25;
                contrast.insert("EHType".to_string(), "EHA".to_string());
                contrast.insert("head_diameter".to_string(), format!("{inner_diameter_mm}"));
                contrast.insert("head_nominal_thk".to_string(), format!("{thickness_mm}"));
                contrast.insert(
                    "headthkBFforming".to_string(),
                    format!("{blank_thickness_mm}"),
                );
                contrast.insert(
                    "head_min_thk".to_string(),
                    format!("{min_formed_thickness_mm}"),
                );
                contrast.insert("ellipskirtlen".to_string(), format!("{straight_flange_mm}"));
                contrast.insert("EHCurvedHeight".to_string(), format!("{curve_h}"));
                contrast.insert(
                    "EHInnherSumHeight".to_string(),
                    format!("{}", curve_h + straight_flange_mm),
                );
                contrast.insert("ellipstandard".to_string(), standard.clone());
                contrast.insert(
                    "isOverturn".to_string(),
                    if *flipped { "1" } else { "0" }.to_string(),
                );
                props.insert("EHType".to_string(), ghpv_prop("封头类型", "EHA"));
                props.insert(
                    "head_diameter".to_string(),
                    ghpv_prop("封头内径", format!("{inner_diameter_mm}")),
                );
                props.insert(
                    "head_nominal_thk".to_string(),
                    ghpv_prop("名义厚度", format!("{thickness_mm}")),
                );
                props.insert(
                    "headthkBFforming".to_string(),
                    ghpv_prop("投料厚度", format!("{blank_thickness_mm}")),
                );
                props.insert(
                    "head_min_thk".to_string(),
                    ghpv_prop("最小成型厚度", format!("{min_formed_thickness_mm}")),
                );
                props.insert(
                    "ellipskirtlen".to_string(),
                    ghpv_prop("直边高度", format!("{straight_flange_mm}")),
                );
                props.insert(
                    "ellipheight".to_string(),
                    ghpv_prop("曲面深度", format!("{curve_h}")),
                );
                props.insert(
                    "ellipstandard".to_string(),
                    ghpv_prop("封头标准", standard.clone()),
                );
                1020
            }
        }
        MainComponentKind::SphericalDishedHead {
            head_kind,
            inner_diameter_mm,
            thickness_mm,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            flipped,
            standard,
        } => {
            let hk = match head_kind {
                SphericalHeadKind::Hemispherical => "Hemispherical",
                SphericalHeadKind::Torispherical => "Torispherical",
                SphericalHeadKind::SphericalCap => "SphericalCap",
            };
            contrast.insert("head_diameter".to_string(), format!("{inner_diameter_mm}"));
            contrast.insert("head_nominal_thk".to_string(), format!("{thickness_mm}"));
            contrast.insert("head_min_thk".to_string(), format!("{thickness_mm}"));
            contrast.insert("head_sr".to_string(), format!("{crown_radius_mm}"));
            contrast.insert(
                "knuckle_radius_mm".to_string(),
                format!("{knuckle_radius_mm}"),
            );
            contrast.insert("ellipskirtlen".to_string(), format!("{straight_flange_mm}"));
            contrast.insert(
                "isOverturn".to_string(),
                if *flipped { "1" } else { "0" }.to_string(),
            );
            contrast.insert("head_kind".to_string(), hk.to_string());
            contrast.insert("pv_kind".to_string(), "SphericalDishedHead".to_string());
            props.insert("stand".to_string(), ghpv_prop("执行标准", standard.clone()));
            user_def.insert(
                "pv_kind".to_string(),
                serde_json::json!("SphericalDishedHead"),
            );
            1030
        }
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            let (small_d, large_d, overturn) = if d1_mm > d2_mm {
                (*d2_mm, *d1_mm, "1")
            } else {
                (*d1_mm, *d2_mm, "0")
            };
            contrast.insert("cone_d_".to_string(), format!("{small_d}"));
            contrast.insert("cone_D".to_string(), format!("{large_d}"));
            contrast.insert("cone_t".to_string(), format!("{thickness_mm}"));
            contrast.insert("cone_H".to_string(), format!("{length_mm}"));
            contrast.insert("cone_overturn".to_string(), overturn.to_string());
            props.insert(
                "i_cone_d_".to_string(),
                ghpv_prop("小端内径", format!("{small_d}")),
            );
            props.insert(
                "j_cone_D".to_string(),
                ghpv_prop("大端内径", format!("{large_d}")),
            );
            props.insert(
                "k_cone_t".to_string(),
                ghpv_prop("厚度", format!("{thickness_mm}")),
            );
            props.insert(
                "l_cone_H".to_string(),
                ghpv_prop("锥体总长", format!("{length_mm}")),
            );
            1010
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
            let overturn_str = if *flipped { "0" } else { "1" };
            contrast.insert("bdflid".to_string(), format!("{inner_diameter_mm}"));
            contrast.insert("bdflod".to_string(), format!("{outer_diameter_mm}"));
            contrast.insert("DisFLfacetoFLback".to_string(), format!("{height_mm}"));
            contrast.insert("bdflboltnumb".to_string(), format!("{bolt_count}"));
            contrast.insert("bdflfacetype".to_string(), facing.clone());
            contrast.insert("bdflstddn".to_string(), format!("{inner_diameter_mm:.0}"));
            contrast.insert("flange_overturn".to_string(), overturn_str.to_string());
            props.insert(
                "p_Bdflid".to_string(),
                ghpv_prop("法兰内径", format!("{inner_diameter_mm}")),
            );
            props.insert(
                "q_Bdflod".to_string(),
                ghpv_prop("法兰外径", format!("{outer_diameter_mm}")),
            );
            props.insert(
                "s_TotalHeight".to_string(),
                ghpv_prop("法兰总高", format!("{height_mm}")),
            );
            props.insert(
                "j_Bdflstdpn".to_string(),
                ghpv_prop("公称压力", format!("{pn_mpa}")),
            );
            props.insert(
                "n_Bdflfacetype".to_string(),
                ghpv_prop("法兰密封面", facing.clone()),
            );
            props.insert(
                "bolt_count".to_string(),
                ghpv_prop("螺栓数量", format!("{bolt_count}")),
            );
            props.insert(
                "flange_overturn".to_string(),
                ghpv_prop("法兰反向", overturn_str),
            );
            1040
        }
        MainComponentKind::Gasket {
            inner_diameter_mm,
            outer_diameter_mm,
            thickness_mm,
            radial_expand_mm,
        } => {
            contrast.insert("gasket_DN".to_string(), format!("{inner_diameter_mm:.0}"));
            contrast.insert("gbfl_msg_gakd1".to_string(), format!("{inner_diameter_mm}"));
            contrast.insert("gbfl_msg_gakd2".to_string(), format!("{outer_diameter_mm}"));
            contrast.insert("gbfl_msg_gakthk1".to_string(), format!("{thickness_mm}"));
            props.insert(
                "h_GasketDN".to_string(),
                ghpv_prop("垫片公称直径", format!("{inner_diameter_mm}")),
            );
            props.insert(
                "gasket_od".to_string(),
                ghpv_prop("垫片外径", format!("{outer_diameter_mm}")),
            );
            props.insert(
                "gasket_thk".to_string(),
                ghpv_prop("垫片厚度", format!("{thickness_mm}")),
            );
            props.insert(
                "gasket_radial_expand".to_string(),
                ghpv_prop("垫片径向扩大", format!("{radial_expand_mm}")),
            );
            1050
        }
        MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            tube_od_mm,
            tube_pitch_mm,
            hole_count,
        } => {
            let pt = match orig_pt {
                Some(1100) => 1100,
                Some(1120) => 1120,
                _ => 1090,
            };
            contrast.insert("tube_od".to_string(), format!("{tube_od_mm}"));
            contrast.insert("tube_pitch".to_string(), format!("{tube_pitch_mm}"));
            contrast.insert("tube_holes_number".to_string(), format!("{hole_count}"));
            contrast.insert("bem_od".to_string(), format!("{outer_diameter_mm}"));
            contrast.insert("bem_tbsh_thk".to_string(), format!("{thickness_mm}"));
            contrast.insert("k_".to_string(), format!("{outer_diameter_mm}"));
            contrast.insert("j_".to_string(), format!("{thickness_mm}"));
            if pt == 1120 {
                contrast.insert("tbsh_disstarttoend".to_string(), format!("{thickness_mm}"));
                props.insert(
                    "uc_".to_string(),
                    ghpv_prop("起始点到结束点距", format!("{thickness_mm}")),
                );
            }
            props.insert(
                "k_".to_string(),
                ghpv_prop("管板外径", format!("{outer_diameter_mm}")),
            );
            props.insert(
                "j_".to_string(),
                ghpv_prop("管板厚度", format!("{thickness_mm}")),
            );
            props.insert(
                "hole_count".to_string(),
                ghpv_prop("钻孔数量", format!("{hole_count}")),
            );
            let mut sub_props = HashMap::new();
            sub_props.insert(
                "k_".to_string(),
                ghpv_prop("管板外径", format!("{outer_diameter_mm}")),
            );
            sub_props.insert(
                "j_".to_string(),
                ghpv_prop("管板厚度", format!("{thickness_mm}")),
            );
            children = Some(vec![GhpvNode {
                id: Some(format!("node-ts-body-{}", mc.id)),
                name: Some(mc.name.clone()),
                part_type: Some(1000),
                kind: Some(4),
                has_shape: Some(false),
                is_visible: Some(true),
                build_state: Some(0),
                provider_state: Some(1),
                shape_slot: Some(-1),
                additional_data: Some(sub_props),
                ..GhpvNode::default()
            }]);
            pt
        }
        MainComponentKind::FlatCover {
            outer_diameter_mm,
            thickness_mm,
        } => {
            contrast.insert("fh_Dc".to_string(), format!("{outer_diameter_mm}"));
            contrast.insert("fh_deth".to_string(), format!("{thickness_mm}"));
            contrast.insert("fh_dets".to_string(), format!("{thickness_mm}"));
            contrast.insert(
                "fh_detailed".to_string(),
                format!("Φ{outer_diameter_mm:.0}X{thickness_mm:.0}"),
            );
            props.insert(
                "k_".to_string(),
                ghpv_prop("外径", format!("{outer_diameter_mm}")),
            );
            props.insert(
                "ia_flatHeadthk".to_string(),
                ghpv_prop("平盖厚度", format!("{thickness_mm}")),
            );
            1130
        }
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
        } => {
            contrast.insert("skirt_id".to_string(), format!("{bottom_diameter_mm}"));
            contrast.insert("skirt_topid".to_string(), format!("{top_diameter_mm}"));
            contrast.insert("skirt_baseod".to_string(), format!("{base_ring_od_mm}"));
            contrast.insert(
                "skirt_basebcd".to_string(),
                format!("{anchor_bolt_circle_mm}"),
            );
            contrast.insert(
                "skirt_anchorboltquantity".to_string(),
                format!("{anchor_bolt_count}"),
            );
            contrast.insert("skirt_anchorboltsize".to_string(), anchor_bolt_size.clone());
            props.insert(
                "f_Type".to_string(),
                ghpv_prop(
                    "裙座类型",
                    if (top_diameter_mm - bottom_diameter_mm).abs() > 1.0 {
                        "锥壳"
                    } else {
                        "筒体"
                    },
                ),
            );
            props.insert(
                "g_ID".to_string(),
                ghpv_prop("裙座内径ID", format!("{bottom_diameter_mm}")),
            );
            props.insert(
                "h_topID".to_string(),
                ghpv_prop("上部内径TD", format!("{top_diameter_mm}")),
            );
            props.insert(
                "i_SkirtH".to_string(),
                ghpv_prop("裙座高度", format!("{height_mm}")),
            );
            props.insert(
                "j_SkirtTHK".to_string(),
                ghpv_prop("裙座厚度", format!("{thickness_mm}")),
            );
            props.insert(
                "overlap_bottom_head".to_string(),
                ghpv_prop("搭接下封头", if *overlap_bottom_head { "1" } else { "0" }),
            );
            props.insert(
                "q_basePlateOD".to_string(),
                ghpv_prop("基础环外径", format!("{base_ring_od_mm}")),
            );
            props.insert(
                "r_basePlateTHK".to_string(),
                ghpv_prop("基础环厚度", format!("{base_ring_thickness_mm}")),
            );
            props.insert(
                "n_boltNumber".to_string(),
                ghpv_prop("地脚螺栓数量", format!("{anchor_bolt_count}")),
            );
            props.insert(
                "m_boltSize".to_string(),
                ghpv_prop("地脚螺栓规格", anchor_bolt_size.clone()),
            );
            props.insert(
                "o_BCD".to_string(),
                ghpv_prop("地脚螺栓分布圆", format!("{anchor_bolt_circle_mm}")),
            );
            if !chair_spec.chair_type.trim().is_empty() {
                props.insert(
                    "l_boltSeatType".to_string(),
                    ghpv_prop("螺栓座型式", chair_spec.chair_type.clone()),
                );
            }
            1080
        }
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            annular_ring_thickness_mm,
            slope_ratio,
        } => {
            contrast.insert("Tank_ID".to_string(), format!("{diameter_mm}"));
            contrast.insert("tkbt_D".to_string(), format!("{diameter_mm}"));
            contrast.insert(
                "tkbt_BottomTHK".to_string(),
                format!("{plate_thickness_mm}"),
            );
            contrast.insert(
                "tkbt_AnnularTHK".to_string(),
                format!("{annular_ring_thickness_mm}"),
            );
            contrast.insert("tkbt_ratio".to_string(), format!("{slope_ratio}"));
            props.insert(
                "f_bottomD".to_string(),
                ghpv_prop("罐底直径", format!("{diameter_mm}")),
            );
            props.insert(
                "thk".to_string(),
                ghpv_prop("厚度", format!("{plate_thickness_mm}")),
            );
            props.insert(
                "k_ratio".to_string(),
                ghpv_prop("坡度", format!("{slope_ratio}")),
            );
            1170
        }
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            rise_height_mm,
            roof_kind,
        } => {
            contrast.insert("TankRoof_Dome_D1".to_string(), format!("{diameter_mm}"));
            contrast.insert("TankRoof_Dome_H".to_string(), format!("{rise_height_mm}"));
            contrast.insert("TankRoof_thk".to_string(), format!("{thickness_mm}"));
            props.insert(
                "ID".to_string(),
                ghpv_prop("储罐内径", format!("{diameter_mm}")),
            );
            props.insert(
                "thk".to_string(),
                ghpv_prop("厚度", format!("{thickness_mm}")),
            );
            props.insert(
                "Height".to_string(),
                ghpv_prop("拱高", format!("{rise_height_mm}")),
            );
            props.insert(
                "TankRoof_Type".to_string(),
                ghpv_prop(
                    "罐顶型式",
                    match roof_kind {
                        TankRoofKind::Dome => "自支撑拱顶",
                        TankRoofKind::Cone => "锥顶-不带肋",
                    },
                ),
            );
            1190
        }
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            petal_bands,
        } => {
            contrast.insert(
                "f_shelldiameter".to_string(),
                format!("{inner_diameter_mm}"),
            );
            contrast.insert("g_shellthickness".to_string(), format!("{thickness_mm}"));
            contrast.insert("pv_kind".to_string(), "SphereShell".to_string());
            props.insert(
                "f_shelldiameter".to_string(),
                ghpv_prop("筒体直径(mm)", format!("{inner_diameter_mm}")),
            );
            props.insert(
                "g_shellthickness".to_string(),
                ghpv_prop("筒体厚度(mm)", format!("{thickness_mm}")),
            );
            props.insert(
                "petal_bands".to_string(),
                ghpv_prop("瓜瓣带数", format!("{petal_bands}")),
            );
            user_def.insert("pv_kind".to_string(), serde_json::json!("SphereShell"));
            1030
        }
        MainComponentKind::ExpansionJoint {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
            wave_count,
            wave_height_mm,
            wave_pitch_mm,
            ply_count,
            standard,
        } => {
            contrast.insert("expan_dns".to_string(), format!("{inner_diameter_mm}"));
            contrast.insert(
                "expan_do".to_string(),
                format!("{}", inner_diameter_mm + 2.0 * wave_height_mm),
            );
            contrast.insert("expan_s".to_string(), format!("{thickness_mm}"));
            contrast.insert("expan_total_length".to_string(), format!("{length_mm}"));
            contrast.insert("expan_nb".to_string(), format!("{wave_count}"));
            contrast.insert("expan_h".to_string(), format!("{wave_height_mm}"));
            contrast.insert("expan_p".to_string(), format!("{wave_pitch_mm}"));
            contrast.insert("expan_standard".to_string(), standard.clone());
            props.insert(
                "o_expan_total_length".to_string(),
                ghpv_prop("总长", format!("{length_mm}")),
            );
            props.insert(
                "h_expan_nb".to_string(),
                ghpv_prop("波数", format!("{wave_count}")),
            );
            props.insert(
                "ply_count".to_string(),
                ghpv_prop("层数", format!("{ply_count}")),
            );
            props.insert(
                "p_expan_standard".to_string(),
                ghpv_prop("执行标准", standard.clone()),
            );
            1110
        }
    };

    let mut node = GhpvNode {
        id: Some(node_id),
        name: Some(mc.name.clone()),
        is_visible: Some(mc.visual.visible),
        contrast: Some(contrast),
        additional_data: Some(props),
        user_def_data: Some(user_def),
        color: Some(ghpv_color(mc.visual)),
        children,
        ..GhpvNode::default()
    };
    apply_native_schema_identity(&mut node, part_type, None, loc, dir, x_dir);
    node
}

/// 构造附属件/内件节点（`kind = 3`，包含 `ownerId` 与高惠全部 39 类扩展参数回写）
#[allow(clippy::too_many_arguments)]
pub(super) fn build_ghpv_attachment_node(
    doc: &PvDocument,
    att: &Attachment,
    owner_main_id: &str,
    parent_world_w: f64,
    loc: GhpvPoint3,
    dir: GhpvPoint3,
    x_dir: GhpvPoint3,
    parent_radius_mm: Option<f64>,
    is_parent_head: bool,
    effective_std: &str,
) -> GhpvNode {
    let mut props = HashMap::new();
    let mut contrast = HashMap::new();
    let mut user_def = super::attachment_extra::export_snapshot(doc, att.id);
    contrast.insert("hasValue".to_string(), "1".to_string());

    let density_t_m3 = att.density_kg_m3 / 1000.0;
    props.insert(
        "Material".to_string(),
        ghpv_prop("材料", att.material.clone()),
    );
    props.insert(
        "MaterialDensity".to_string(),
        ghpv_prop("材料密度", format!("{density_t_m3:.3}")),
    );
    props.insert(
        "PartName".to_string(),
        ghpv_prop("零件名称", att.name.clone()),
    );
    if !effective_std.trim().is_empty() {
        props.insert(
            "stand".to_string(),
            ghpv_prop("执行标准", effective_std.to_string()),
        );
        contrast.insert("standard".to_string(), effective_std.to_string());
    }
    if let Some(rmk) = clean_user_remark(&att.mfg.remark) {
        props.insert("Remark".to_string(), ghpv_prop("备注", rmk));
    } else {
        props.insert("Remark".to_string(), ghpv_prop("备注", ""));
    }

    let orig_pt = stored_orig_part_type(doc, att.id);
    let mut children: Option<Vec<GhpvNode>> = None;

    let part_type: u32 = match &att.kind {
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
        } => {
            let net_l1 = if is_parent_head {
                *projection_mm
            } else {
                parent_radius_mm.map_or(*projection_mm, |r| (*projection_mm - r).max(100.0))
            };
            let tp_face = format!("{}+{}", flange_spec.flange_type, flange_spec.facing);
            let pn_str = format_ghpv_nozzle_pn(*pn_mpa, flange_spec.class_rating);
            contrast.insert("sso_dns".to_string(), format!("{dn_mm:.0}"));
            contrast.insert("sso_pn".to_string(), pn_str.clone());
            contrast.insert("att_gbfl_alf".to_string(), format!("{angle_deg}"));
            contrast.insert("att_gbfl_outl".to_string(), format!("{net_l1}"));
            contrast.insert("att_gbfl_startl".to_string(), format!("{axial_offset_mm}"));
            contrast.insert(
                "att_gbfl_reintp".to_string(),
                if *has_repad { "1" } else { "0" }.to_string(),
            );
            contrast.insert(
                "center_projection_mm".to_string(),
                format!("{projection_mm}"),
            );
            if is_parent_head {
                contrast.insert(
                    "elliptical_head_L4".to_string(),
                    format!("{axial_offset_mm}"),
                );
            }
            contrast.insert(
                "att_gbfl_inl".to_string(),
                format!("{}", flange_spec.internal_projection_mm),
            );
            contrast.insert(
                "att_gbfl_e".to_string(),
                format!("{}", flange_spec.eccentricity_mm),
            );
            if (flange_spec.tilt_angle_deg - 90.0).abs() > 0.1 {
                contrast.insert(
                    "att_gbfl_tilt".to_string(),
                    format!("{}", flange_spec.tilt_angle_deg),
                );
            }
            contrast.insert("att_gbfl_stand".to_string(), flange_spec.standard.clone());
            contrast.insert("att_gbfl_tpandface".to_string(), tp_face);
            contrast.insert(
                "is_manholes".to_string(),
                if *is_manhole { "1" } else { "0" }.to_string(),
            );
            contrast.insert(
                "att_gbfl_withbl".to_string(),
                if flange_spec.has_effective_blind_flange(*is_manhole) {
                    "1"
                } else {
                    "0"
                }
                .to_string(),
            );
            contrast.insert(
                "pv_mating_fasteners".to_string(),
                if flange_spec.has_mating_fasteners {
                    "1"
                } else {
                    "0"
                }
                .to_string(),
            );
            contrast.insert(
                "att_gbfl_eblowna".to_string(),
                if flange_spec.has_elbow { "1" } else { "0" }.to_string(),
            );
            if let Some(cl) = flange_spec.class_rating {
                contrast.insert("att_gbfl_cl".to_string(), format!("{cl}"));
            }
            if !flange_spec.flange_material.trim().is_empty() {
                contrast.insert("flange_mt".to_string(), flange_spec.flange_material.clone());
            }
            if !flange_spec.repad_material.trim().is_empty() {
                contrast.insert(
                    "ReinforcingPad_mt".to_string(),
                    flange_spec.repad_material.clone(),
                );
            }
            props.insert("dn".to_string(), ghpv_prop("DN", format!("{dn_mm}")));
            props.insert("pn".to_string(), ghpv_prop("PN", pn_str));
            props.insert(
                "alf".to_string(),
                ghpv_prop("管口方位", format!("{angle_deg}")),
            );
            props.insert(
                "L1".to_string(),
                ghpv_prop("外伸长度L1", format!("{net_l1}")),
            );
            props.insert(
                "L2".to_string(),
                ghpv_prop(
                    "内伸长度",
                    format!("{}", flange_spec.internal_projection_mm),
                ),
            );
            props.insert(
                "thk".to_string(),
                ghpv_prop("接管壁厚", format!("{wall_thickness_mm}")),
            );
            props.insert(
                "att_gbfl_reintp".to_string(),
                ghpv_prop("带补强圈", if *has_repad { "1" } else { "0" }),
            );
            3030
        }
        AttachmentKind::Saddle {
            axial_offset_mm,
            center_height_mm,
            wrap_angle_deg,
            width_mm,
            spec,
        } => {
            contrast.insert("az_angle".to_string(), format!("{}", spec.angle_deg));
            contrast.insert("az_coverang".to_string(), format!("{wrap_angle_deg}"));
            contrast.insert("az_h".to_string(), format!("{center_height_mm}"));
            contrast.insert("az_b4".to_string(), format!("{width_mm}"));
            contrast.insert(
                "az_fixorslide".to_string(),
                if spec.is_sliding { "1" } else { "0" }.to_string(),
            );
            props.insert(
                "p_SaddleLoc".to_string(),
                ghpv_prop("鞍座定位尺寸", format!("{axial_offset_mm}")),
            );
            props.insert(
                "j_BaseplateWidth".to_string(),
                ghpv_prop("底板宽度", format!("{width_mm}")),
            );
            props.insert(
                "center_h".to_string(),
                ghpv_prop("鞍座中心高", format!("{center_height_mm}")),
            );
            props.insert(
                "wrap_angle".to_string(),
                ghpv_prop("包角", format!("{wrap_angle_deg}")),
            );
            props.insert(
                "saddle_type".to_string(),
                ghpv_prop(
                    "鞍座型式",
                    format!(
                        "{}-{}",
                        spec.saddle_type,
                        if spec.is_sliding { "S" } else { "F" }
                    ),
                ),
            );
            3050
        }
        AttachmentKind::TubeBundle {
            tube_od_mm,
            tube_wall_thickness_mm,
            pitch_mm,
            length_mm,
            outer_limit_dia_mm,
            baffle_count,
            baffle_cut_ratio,
            bundle_kind,
            layout_pattern,
            tie_rod_count,
            tie_rod_dia_mm,
            pass_partition_lanes,
            u_bend_min_radius_mm,
            axial_start_mm,
            center_exclude_dia_mm,
            disabled_tube_indices,
            tie_rod_tube_indices,
        } => {
            let eff_wt =
                pv_model::effective_tube_wall_thickness_mm(*tube_od_mm, *tube_wall_thickness_mm);
            contrast.insert("tube_od".to_string(), format!("{tube_od_mm}"));
            contrast.insert("tube_thk".to_string(), format!("{tube_wall_thickness_mm}"));
            contrast.insert("tube_pitch".to_string(), format!("{pitch_mm}"));
            contrast.insert("bem_tube_len".to_string(), format!("{length_mm}"));
            contrast.insert(
                "tubelimitcircle".to_string(),
                format!("{outer_limit_dia_mm}"),
            );
            contrast.insert("baffle_count".to_string(), format!("{baffle_count}"));
            contrast.insert("BaffleA_number".to_string(), format!("{baffle_count}"));
            contrast.insert("tierod_number".to_string(), format!("{tie_rod_count}"));
            contrast.insert("tie_od".to_string(), format!("{tie_rod_dia_mm}"));
            contrast.insert(
                "tblayouts".to_string(),
                tube_layout_pattern_label(*layout_pattern).to_string(),
            );
            contrast.insert(
                "TubeType".to_string(),
                match bundle_kind {
                    TubeBundleKind::FixedTubesheet => "直管",
                    TubeBundleKind::UTube => "U形管",
                }
                .to_string(),
            );
            contrast.insert(
                "baffle_cut_ratio".to_string(),
                format!("{baffle_cut_ratio}"),
            );
            contrast.insert(
                "pass_partition_lanes".to_string(),
                format!("{pass_partition_lanes}"),
            );
            contrast.insert(
                "u_bend_min_radius_mm".to_string(),
                format!("{u_bend_min_radius_mm}"),
            );
            contrast.insert("axial_start".to_string(), format!("{axial_start_mm}"));
            contrast.insert(
                "center_exclude_dia_mm".to_string(),
                format!("{center_exclude_dia_mm}"),
            );
            if !disabled_tube_indices.is_empty() || !tie_rod_tube_indices.is_empty() {
                user_def.insert(
                    "pv_tube_overrides".to_string(),
                    serde_json::json!({
                        "disabled": disabled_tube_indices,
                        "tie_rods": tie_rod_tube_indices,
                    }),
                );
            }

            let mut tube_props = HashMap::new();
            tube_props.insert("PartName".to_string(), ghpv_prop("零件名称", "换热管"));
            tube_props.insert(
                "f_TubeOd".to_string(),
                ghpv_prop("换热管直径", format!("{tube_od_mm}")),
            );
            tube_props.insert(
                "f_TubeThk".to_string(),
                ghpv_prop("换热管壁厚", format!("{eff_wt}")),
            );
            tube_props.insert(
                "g_TubeThk".to_string(),
                ghpv_prop("换热管厚度", format!("{eff_wt}")),
            );
            tube_props.insert(
                "h_TubeLength".to_string(),
                ghpv_prop("直管长度", format!("{length_mm}")),
            );
            tube_props.insert(
                "pitch".to_string(),
                ghpv_prop("管心距", format!("{pitch_mm}")),
            );
            tube_props.insert(
                "baffle_count".to_string(),
                ghpv_prop("折流板数", format!("{baffle_count}")),
            );
            tube_props.insert(
                "outer_limit_dia_mm".to_string(),
                ghpv_prop("布管限定圆", format!("{outer_limit_dia_mm}")),
            );
            children = Some(vec![GhpvNode {
                id: Some(format!("node-tube-{}", att.id)),
                name: Some("换热管".to_string()),
                part_type: Some(1000),
                kind: Some(6),
                part_key: Some(String::new()),
                part_guid: Some(String::new()),
                module_id: Some(String::new()),
                has_shape: Some(false),
                is_visible: Some(true),
                build_state: Some(0),
                provider_state: Some(1),
                shape_slot: Some(-1),
                additional_data: Some(tube_props),
                ..GhpvNode::default()
            }]);
            3140
        }
        AttachmentKind::SupportLeg {
            leg_type,
            leg_height_mm,
            count,
            section_size_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
        } => {
            contrast.insert("leg_H0".to_string(), format!("{leg_height_mm}"));
            contrast.insert("leg_num".to_string(), format!("{count}"));
            contrast.insert("leg_toweldline".to_string(), format!("{axial_offset_mm}"));
            contrast.insert("leg_startangle".to_string(), format!("{start_angle_deg}"));
            contrast.insert(
                "leg_withPad".to_string(),
                if *has_repad { "1" } else { "0" }.to_string(),
            );
            contrast.insert(
                "LegType".to_string(),
                match leg_type {
                    LegType::TypeC => "C",
                    LegType::TypeB => "B",
                    LegType::TypeA => "A",
                }
                .to_string(),
            );
            props.insert(
                "section_size".to_string(),
                ghpv_prop("型材规格", format!("{section_size_mm}")),
            );
            3010
        }
        AttachmentKind::SupportLug {
            axial_offset_mm,
            start_angle_deg,
            count,
            slotted_hole,
        } => {
            contrast.insert("ear_lug_position".to_string(), format!("{axial_offset_mm}"));
            contrast.insert(
                "ear_lug_start_angle".to_string(),
                format!("{start_angle_deg}"),
            );
            contrast.insert("ear_lug_count".to_string(), format!("{count}"));
            contrast.insert(
                "slotted_hole".to_string(),
                if *slotted_hole { "1" } else { "0" }.to_string(),
            );
            3020
        }
        AttachmentKind::LiftingLug {
            lug_kind,
            count,
            rated_load_ton,
            axial_offset_mm,
            start_angle_deg,
            projection_mm,
            ..
        } => {
            let pt = match orig_pt {
                Some(p @ (3000 | 3060 | 3090 | 3110 | 3340 | 3350)) => p,
                _ => match lug_kind {
                    LiftingLugKind::TrunnionShaft => 3110,
                    LiftingLugKind::TailLug => 3350,
                    LiftingLugKind::TopPlate => {
                        if att.name.contains("吊柱") {
                            3090
                        } else {
                            3000
                        }
                    }
                    LiftingLugKind::PlateSide => 3060,
                },
            };
            match pt {
                3000 => {
                    contrast.insert("lifting_lug_type".to_string(), "TopHeadLug".to_string());
                    contrast.insert("fd_weight".to_string(), format!("{rated_load_ton}"));
                    contrast.insert("hp_loc".to_string(), format!("{axial_offset_mm}"));
                    contrast.insert("hp_angle".to_string(), format!("{start_angle_deg}"));
                    contrast.insert("h_StartAngle".to_string(), format!("{start_angle_deg}"));
                    contrast.insert("Tplug_maxlength".to_string(), format!("{projection_mm}"));
                    props.insert(
                        "h_StartAngle".to_string(),
                        ghpv_prop("起始角度", format!("{start_angle_deg}")),
                    );
                    props.insert(
                        "Tplug_maxlength".to_string(),
                        ghpv_prop("外伸长度", format!("{projection_mm}")),
                    );
                }
                3090 => {
                    contrast.insert(
                        "davit_liftingweight".to_string(),
                        format!("{}", rated_load_ton * 1000.0),
                    );
                    contrast.insert("davit_l".to_string(), format!("{axial_offset_mm}"));
                    contrast.insert("davit_rotaang".to_string(), format!("{start_angle_deg}"));
                    contrast.insert("davit_r".to_string(), format!("{projection_mm}"));
                }
                3110 => {
                    contrast.insert("ax_alf".to_string(), format!("{start_angle_deg}"));
                    contrast.insert("ax_loc".to_string(), format!("{axial_offset_mm}"));
                    contrast.insert("ax_l".to_string(), format!("{projection_mm}"));
                }
                3340 => {
                    contrast.insert("lp_ratedWeight".to_string(), format!("{rated_load_ton}"));
                    contrast.insert("lp_num".to_string(), format!("{count}"));
                    contrast.insert("lp_startl".to_string(), format!("{axial_offset_mm}"));
                    contrast.insert("lp_angle2".to_string(), format!("{start_angle_deg}"));
                    contrast.insert("lp_L".to_string(), format!("{projection_mm}"));
                }
                3350 => {
                    contrast.insert("tl_ratedWeight".to_string(), format!("{rated_load_ton}"));
                    contrast.insert("tl_num".to_string(), format!("{count}"));
                    contrast.insert("tl_startl".to_string(), format!("{axial_offset_mm}"));
                    contrast.insert("tl_angle".to_string(), format!("{start_angle_deg}"));
                    contrast.insert("tl_L".to_string(), format!("{projection_mm}"));
                }
                _ => {
                    contrast.insert("sp_LiftingLoad".to_string(), format!("{rated_load_ton}"));
                    contrast.insert("sp_start_angle".to_string(), format!("{start_angle_deg}"));
                    contrast.insert("sp_l2".to_string(), format!("{projection_mm}"));
                }
            }
            props.insert(
                "i_LiftingWeight".to_string(),
                ghpv_prop("单个吊重(吨)", format!("{rated_load_ton}")),
            );
            props.insert(
                "axial_offset".to_string(),
                ghpv_prop("轴向位置", format!("{axial_offset_mm}")),
            );
            props.insert(
                "start_angle".to_string(),
                ghpv_prop("起始角度", format!("{start_angle_deg}")),
            );
            pt
        }
        AttachmentKind::StiffeningRing {
            height_mm,
            thickness_mm,
            axial_offset_mm,
            section,
        } => {
            let sz = if section.section_model.trim().is_empty() {
                format!("-{height_mm:.0}x{thickness_mm:.0}")
            } else {
                section.section_model.clone()
            };
            contrast.insert("sr_size".to_string(), sz.clone());
            contrast.insert("sr_E".to_string(), format!("{axial_offset_mm}"));
            contrast.insert(
                "sr_location".to_string(),
                if section.on_inside {
                    "筒体内侧"
                } else {
                    "筒体外侧"
                }
                .to_string(),
            );
            props.insert("g_size".to_string(), ghpv_prop("规格", sz));
            3070
        }
        AttachmentKind::BracketSupport {
            support_height_mm,
            base_width_mm,
            count,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
        } => {
            let extra = doc.get_attachment_extra(att.id);
            let pt = match orig_pt {
                Some(p @ (3160 | 3310 | 3370 | 3430 | 3510)) => p,
                _ if extra.sub_mode == "HORIZ_BRACKET" => {
                    if att.name.contains("支耳") {
                        3510
                    } else {
                        3310
                    }
                }
                _ if att.name.contains("基础模板") => 3370,
                _ if att.name.contains("螺栓座") => 3430,
                _ => 3160,
            };
            match pt {
                3310 | 3510 => {
                    contrast.insert("HCPS_X1".to_string(), format!("{axial_offset_mm}"));
                    contrast.insert("HCPS_W".to_string(), format!("{base_width_mm}"));
                    contrast.insert("HCPS_H".to_string(), format!("{support_height_mm}"));
                    if extra.pitch_mm > 10.0 {
                        contrast.insert("HCPS_Length2".to_string(), format!("{}", extra.pitch_mm));
                    }
                    let span_y = extra.channel_width_mm.max(*base_width_mm);
                    let y1 = extra.bracket_y_mm - span_y * 0.5;
                    let y2 = extra.bracket_y_mm + span_y * 0.5;
                    contrast.insert("HCPS_Y1".to_string(), format!("{y1}"));
                    contrast.insert("HCPS_Y2".to_string(), format!("{y2}"));
                    props.insert(
                        "h_lc".to_string(),
                        ghpv_prop("定位", format!("{axial_offset_mm}")),
                    );
                    props.insert(
                        "i_H".to_string(),
                        ghpv_prop("高度", format!("{support_height_mm}")),
                    );
                    props.insert(
                        "j_W".to_string(),
                        ghpv_prop("宽度", format!("{base_width_mm}")),
                    );
                }
                3370 => {
                    contrast.insert("basict_boltNum".to_string(), format!("{count}"));
                    contrast.insert(
                        "basict_bottomHeight".to_string(),
                        format!("{support_height_mm}"),
                    );
                    contrast.insert("basict_lsAngle".to_string(), format!("{start_angle_deg}"));
                    props.insert(
                        "i_boltnum".to_string(),
                        ghpv_prop("螺栓数量", format!("{count}")),
                    );
                    props.insert(
                        "l_bottomHeight".to_string(),
                        ghpv_prop("底座高度", format!("{support_height_mm}")),
                    );
                }
                3430 => {
                    contrast.insert("Tkskirt_boltnumb".to_string(), format!("{count}"));
                    contrast.insert("Tkskirt_l1".to_string(), format!("{support_height_mm}"));
                    contrast.insert("Tkskirt_a".to_string(), format!("{base_width_mm}"));
                    contrast.insert("Tkskirt_OOA".to_string(), format!("{start_angle_deg}"));
                    contrast.insert(
                        "Tkskirt_isPad".to_string(),
                        if *has_repad { "1" } else { "0" }.to_string(),
                    );
                }
                _ => {
                    contrast.insert("h".to_string(), format!("{support_height_mm}"));
                    contrast.insert("l_bs_h".to_string(), format!("{support_height_mm}"));
                    contrast.insert("b1".to_string(), format!("{base_width_mm}"));
                    contrast.insert("num".to_string(), format!("{count}"));
                    contrast.insert("startangle".to_string(), format!("{start_angle_deg}"));
                    contrast.insert("m_bs_startangle".to_string(), format!("{start_angle_deg}"));
                    contrast.insert("bcd".to_string(), format!("{axial_offset_mm}"));
                    props.insert(
                        "l_bs_h".to_string(),
                        ghpv_prop("支座高度", format!("{support_height_mm}")),
                    );
                    props.insert(
                        "m_bs_startangle".to_string(),
                        ghpv_prop("起始角度", format!("{start_angle_deg}")),
                    );
                }
            }
            pt
        }
        AttachmentKind::NameplateAndGround {
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            ..
        } => {
            contrast.insert("axial_offset".to_string(), format!("{axial_offset_mm}"));
            contrast.insert("angle".to_string(), format!("{angle_deg}"));
            contrast.insert("ea_tt".to_string(), format!("{insulation_thickness_mm}"));
            3190
        }
        AttachmentKind::Ladder {
            start_elevation_mm,
            end_elevation_mm,
            angle_deg,
            width_mm,
            is_spiral,
            has_safety_cage,
            has_fall_arrester,
            intermediate_platform_elevations_mm,
            standard_code,
        } => {
            let ls = doc.get_ladder_spec(att.id);
            let is_horiz = !is_spiral && (ls.is_horizontal_vessel || orig_pt == Some(3270));
            contrast.insert("pv_ladder_standard".to_string(), standard_code.clone());
            contrast.insert(
                "pv_ladder_fall_arrester".to_string(),
                if *has_fall_arrester { "1" } else { "0" }.to_string(),
            );
            contrast.insert(
                "pv_ladder_platforms".to_string(),
                intermediate_platform_elevations_mm
                    .iter()
                    .map(|elevation| (parent_world_w + elevation).to_string())
                    .collect::<Vec<_>>()
                    .join(","),
            );
            props.insert(
                "pv_ladder_standard".to_string(),
                ghpv_prop("梯子安全标准", standard_code.clone()),
            );
            props.insert(
                "pv_ladder_fall_arrester".to_string(),
                ghpv_prop("防坠器", if *has_fall_arrester { "1" } else { "0" }),
            );
            props.insert(
                "pv_ladder_platforms".to_string(),
                ghpv_prop(
                    "梯间平台标高",
                    intermediate_platform_elevations_mm
                        .iter()
                        .map(|elevation| (parent_world_w + elevation).to_string())
                        .collect::<Vec<_>>()
                        .join(","),
                ),
            );
            if *is_spiral {
                contrast.insert("stairEntranceAngle".to_string(), format!("{angle_deg}"));
                let span_deg = (end_elevation_mm - start_elevation_mm).abs() / 12.0;
                let end_ang = if ls.has_custom_end_angle {
                    ls.end_angle_deg
                } else {
                    angle_deg + span_deg
                };
                contrast.insert("stairEndAngle".to_string(), format!("{end_ang}"));
                contrast.insert(
                    "stairDirection".to_string(),
                    if ls.ccw_spiral {
                        "逆时针"
                    } else {
                        "顺时针"
                    }
                    .to_string(),
                );
                if ls.slope_or_span_hint > 1.0 {
                    contrast.insert(
                        "stairRiseAngle".to_string(),
                        format!("{}", ls.slope_or_span_hint),
                    );
                }
                contrast.insert("stairWidth".to_string(), format!("{width_mm}"));
                contrast.insert(
                    "topPlatformHeight".to_string(),
                    format!("{end_elevation_mm}"),
                );
                props.insert(
                    "stairEntranceAngle".to_string(),
                    ghpv_prop("入口角度", format!("{angle_deg}")),
                );
                props.insert(
                    "stairEndAngle".to_string(),
                    ghpv_prop("结束角度", format!("{end_ang}")),
                );
                props.insert(
                    "stairWidth".to_string(),
                    ghpv_prop("梯宽", format!("{width_mm}")),
                );
                props.insert(
                    "topPlatformHeight".to_string(),
                    ghpv_prop("顶平台标高", format!("{end_elevation_mm}")),
                );
                3401
            } else if is_horiz {
                // 卧式直梯：已在导入阶段将标高转为相对轴线坐标，故导出时基准标高写 0 并保留 Xp/Yp/Direction
                contrast.insert("f_startEl".to_string(), "0".to_string());
                contrast.insert("g_startHeight".to_string(), format!("{start_elevation_mm}"));
                contrast.insert("h_endHeight".to_string(), format!("{end_elevation_mm}"));
                contrast.insert("eb_Xp".to_string(), format!("{}", ls.horiz_z_mm));
                contrast.insert("ec_Yp".to_string(), format!("{}", ls.horiz_y_mm));
                let dir_code = if ls.horiz_dir < 0 { "3" } else { "1" };
                contrast.insert("ed_Direction".to_string(), dir_code.to_string());
                contrast.insert(
                    "ld_isHavePCH".to_string(),
                    if *has_safety_cage { "1" } else { "0" }.to_string(),
                );
                props.insert("f_startEl".to_string(), ghpv_prop("基准标高", "0"));
                props.insert(
                    "g_startHeight".to_string(),
                    ghpv_prop("起始标高", format!("{start_elevation_mm}")),
                );
                props.insert(
                    "h_endHeight".to_string(),
                    ghpv_prop("结束标高", format!("{end_elevation_mm}")),
                );
                3270
            } else {
                // 立式塔器直梯：还原全塔绝对标高 parent_world_w + local
                let abs_start = parent_world_w + start_elevation_mm;
                let abs_end = parent_world_w + end_elevation_mm;
                contrast.insert("ld_start".to_string(), format!("{abs_start}"));
                contrast.insert("ld_end".to_string(), format!("{abs_end}"));
                contrast.insert("g_startHeight".to_string(), format!("{abs_start}"));
                contrast.insert("h_endHeight".to_string(), format!("{abs_end}"));
                contrast.insert("ld_Angle".to_string(), format!("{angle_deg}"));
                contrast.insert("ed_angle".to_string(), format!("{angle_deg}"));
                contrast.insert("ld_W".to_string(), format!("{width_mm}"));
                contrast.insert(
                    "ld_isHavePCH".to_string(),
                    if *has_safety_cage { "1" } else { "0" }.to_string(),
                );
                if ls.start_shell_radius_mm > 50.0 {
                    contrast.insert(
                        "ld_startod".to_string(),
                        format!("{}", ls.start_shell_radius_mm * 2.0),
                    );
                }
                if ls.end_shell_radius_mm > 50.0 {
                    contrast.insert(
                        "ld_endod".to_string(),
                        format!("{}", ls.end_shell_radius_mm * 2.0),
                    );
                }
                props.insert(
                    "g_startHeight".to_string(),
                    ghpv_prop("起始标高", format!("{abs_start}")),
                );
                props.insert(
                    "h_endHeight".to_string(),
                    ghpv_prop("结束标高", format!("{abs_end}")),
                );
                props.insert(
                    "ed_angle".to_string(),
                    ghpv_prop("起始角度", format!("{angle_deg}")),
                );
                3240
            }
        }
        AttachmentKind::Platform {
            elevation_mm,
            start_angle_deg,
            sweep_angle_deg,
            width_mm,
            guardrail_height_mm,
            is_horizontal_vessel,
        } => {
            let ps = doc.get_platform_spec(att.id);
            if *is_horizontal_vessel {
                contrast.insert("HCP_H".to_string(), format!("{elevation_mm}"));
                contrast.insert("HCP_dpLength".to_string(), format!("{width_mm}"));
                contrast.insert("ld_hrHeight".to_string(), format!("{guardrail_height_mm}"));
                if ps.horiz_has_bounds {
                    let info = format!(
                        "{:.1}|{:.1}|1*{:.1}|{:.1}|1*{:.1}|{:.1}|1*{:.1}|{:.1}|1",
                        ps.horiz_axial_start_mm,
                        ps.horiz_y_max_mm,
                        ps.horiz_axial_end_mm,
                        ps.horiz_y_max_mm,
                        ps.horiz_axial_end_mm,
                        ps.horiz_y_min_mm,
                        ps.horiz_axial_start_mm,
                        ps.horiz_y_min_mm,
                    );
                    contrast.insert("HCP_platformInformation".to_string(), info);
                }
                props.insert(
                    "f_Distance".to_string(),
                    ghpv_prop("平台标高", format!("{elevation_mm}")),
                );
                props.insert(
                    "i_W".to_string(),
                    ghpv_prop("实际宽度", format!("{width_mm}")),
                );
                3520
            } else {
                let abs_elev = parent_world_w + elevation_mm;
                let in_type = ps.platform_kind.trim();
                contrast.insert("ec_inType".to_string(), in_type.to_string());
                contrast.insert("ld_inType".to_string(), in_type.to_string());
                if in_type.contains("右侧进") {
                    let raw_start = (start_angle_deg + sweep_angle_deg).rem_euclid(360.0);
                    contrast.insert("ed_angle".to_string(), format!("{raw_start}"));
                    contrast.insert("eda_endAngle".to_string(), format!("{start_angle_deg}"));
                    contrast.insert("ld_plate_StartAngle".to_string(), format!("{raw_start}"));
                    contrast.insert(
                        "ld_plate_endAngle".to_string(),
                        format!("{start_angle_deg}"),
                    );
                } else if in_type.contains("两侧") && *sweep_angle_deg < 359.0 {
                    let mid = (start_angle_deg + sweep_angle_deg * 0.5).rem_euclid(360.0);
                    let end1 = (start_angle_deg + sweep_angle_deg).rem_euclid(360.0);
                    contrast.insert("ed_angle".to_string(), format!("{mid}"));
                    contrast.insert("eda_endAngle".to_string(), format!("{end1}"));
                    contrast.insert("edb_endAangle2".to_string(), format!("{start_angle_deg}"));
                    contrast.insert("ld_plate_StartAngle".to_string(), format!("{mid}"));
                    contrast.insert("ld_plate_endAngle".to_string(), format!("{end1}"));
                    contrast.insert(
                        "ld_plate_endAngle2".to_string(),
                        format!("{start_angle_deg}"),
                    );
                } else {
                    let end1 = start_angle_deg + sweep_angle_deg;
                    contrast.insert("ed_angle".to_string(), format!("{start_angle_deg}"));
                    contrast.insert("eda_endAngle".to_string(), format!("{end1}"));
                    contrast.insert(
                        "ld_plate_StartAngle".to_string(),
                        format!("{start_angle_deg}"),
                    );
                    contrast.insert(
                        "ld_plate_endAngle".to_string(),
                        format!("{}", end_ang_clamp(end1)),
                    );
                }
                contrast.insert("i_W".to_string(), format!("{width_mm}"));
                contrast.insert("ld_hrHeight".to_string(), format!("{guardrail_height_mm}"));
                if !ps.bracket_angles.is_empty() {
                    contrast.insert("ld_psAngle".to_string(), ps.bracket_angles.clone());
                }
                if !ps.channel_open_dirs.is_empty() {
                    contrast.insert("ld_psDirection".to_string(), ps.channel_open_dirs.clone());
                }
                if ps.is_top_platform {
                    contrast.insert("ld_topHeight".to_string(), format!("{abs_elev}"));
                    contrast.insert("hc_height".to_string(), format!("{abs_elev}"));
                    contrast.insert("ld_topW1".to_string(), format!("{width_mm}"));
                    if ps.top_inner_radius_mm > 50.0 {
                        contrast.insert(
                            "ld_topR1".to_string(),
                            format!("{}", ps.top_inner_radius_mm),
                        );
                        contrast.insert("f_R1".to_string(), format!("{}", ps.top_inner_radius_mm));
                    }
                    props.insert(
                        "hc_height".to_string(),
                        ghpv_prop("顶平台标高", format!("{abs_elev}")),
                    );
                    props.insert("g_W1".to_string(), ghpv_prop("宽度", format!("{width_mm}")));
                    3260
                } else {
                    contrast.insert("g_startHeight".to_string(), format!("{abs_elev}"));
                    contrast.insert("ld_plateStartHeight".to_string(), format!("{abs_elev}"));
                    props.insert(
                        "g_startHeight".to_string(),
                        ghpv_prop("平台标高", format!("{abs_elev}")),
                    );
                    props.insert(
                        "i_W".to_string(),
                        ghpv_prop("实际宽度", format!("{width_mm}")),
                    );
                    3250
                }
            }
        }
        AttachmentKind::InsulationSupportRing {
            axial_start_mm,
            ring_count,
            ring_spacing_mm,
            ring_width_mm,
            ring_thickness_mm,
        } => {
            contrast.insert("insu_count".to_string(), format!("{ring_count}"));
            contrast.insert("insu_detsi".to_string(), format!("{ring_width_mm}"));
            props.insert(
                "axial_start".to_string(),
                ghpv_prop("起始标高", format!("{axial_start_mm}")),
            );
            props.insert(
                "ring_count".to_string(),
                ghpv_prop("圈数", format!("{ring_count}")),
            );
            props.insert(
                "ring_spacing".to_string(),
                ghpv_prop("圈间距", format!("{ring_spacing_mm}")),
            );
            props.insert(
                "g_size".to_string(),
                ghpv_prop(
                    "规格",
                    format!("-{ring_width_mm:.0}x{ring_thickness_mm:.0}"),
                ),
            );
            3320
        }
        AttachmentKind::ExternalJacketOrCoil {
            jacket_kind,
            axial_start_mm,
            jacket_length_mm,
            gap_or_pipe_dn_mm,
            wall_thickness_mm,
            coil_pitch_mm,
        } => {
            let extra = doc.get_attachment_extra(att.id);
            let e2 = axial_start_mm + jacket_length_mm;
            let facetype = if extra.coil_half_pipe
                || (*jacket_kind == JacketKind::HalfPipeCoil && !extra.coil_inside)
            {
                "半圆形"
            } else {
                "圆形"
            };
            contrast.insert("coil_e1".to_string(), format!("{axial_start_mm}"));
            contrast.insert("coil_e2".to_string(), format!("{e2}"));
            contrast.insert("coil_D".to_string(), format!("{gap_or_pipe_dn_mm}"));
            contrast.insert("abt".to_string(), format!("{wall_thickness_mm}"));
            contrast.insert("coil_Hmax".to_string(), format!("{coil_pitch_mm}"));
            contrast.insert("coil_facetype".to_string(), facetype.to_string());
            if extra.coil_radius_mm > 50.0 {
                contrast.insert("coil_R".to_string(), format!("{}", extra.coil_radius_mm));
            }
            if extra.coil_inside {
                contrast.insert("coil_inside".to_string(), "1".to_string());
            }
            if extra.coil_inlet_angle_deg.abs() > 1e-4 {
                contrast.insert(
                    "coil_a1".to_string(),
                    format!("{}", extra.coil_inlet_angle_deg),
                );
            }
            if extra.coil_outlet_angle_deg.abs() > 1e-4 {
                contrast.insert(
                    "coil_a2".to_string(),
                    format!("{}", extra.coil_outlet_angle_deg),
                );
            }
            props.insert(
                "ine".to_string(),
                ghpv_prop("入口定位", format!("{axial_start_mm}")),
            );
            props.insert("oute".to_string(), ghpv_prop("出口定位", format!("{e2}")));
            props.insert(
                "pipeD".to_string(),
                ghpv_prop("管径", format!("{gap_or_pipe_dn_mm}")),
            );
            props.insert(
                "pipet".to_string(),
                ghpv_prop("壁厚", format!("{wall_thickness_mm}")),
            );
            props.insert(
                "pipeDistance".to_string(),
                ghpv_prop("螺距", format!("{coil_pitch_mm}")),
            );
            3390
        }
        AttachmentKind::InternalBaffleOrPipe {
            baffle_kind,
            axial_offset_mm,
            angle_deg,
            size_mm,
            thickness_mm,
        } => {
            let extra = doc.get_attachment_extra(att.id);
            match baffle_kind {
                InternalBaffleKind::VortexBreaker | InternalBaffleKind::DistributorPipe => {
                    contrast.insert("vtxbr_locl".to_string(), format!("{axial_offset_mm}"));
                    contrast.insert("vtxbr_angle".to_string(), format!("{angle_deg}"));
                    contrast.insert("vtxbr_dn".to_string(), format!("{size_mm:.0}"));
                    contrast.insert("vtxbr_t1".to_string(), format!("{thickness_mm}"));
                    3120
                }
                InternalBaffleKind::ImpingementPlate => {
                    contrast.insert("imptb_locl".to_string(), format!("{axial_offset_mm}"));
                    contrast.insert("imptb_angle".to_string(), format!("{angle_deg}"));
                    contrast.insert("imptb_d1".to_string(), format!("{size_mm}"));
                    contrast.insert("imptb_t".to_string(), format!("{thickness_mm}"));
                    3170
                }
                InternalBaffleKind::ChannelPassPartition => {
                    contrast.insert("Partition_gH".to_string(), format!("{axial_offset_mm}"));
                    contrast.insert("Partition_rotaang".to_string(), format!("{angle_deg}"));
                    contrast.insert("Partition_DN".to_string(), format!("{size_mm:.0}"));
                    contrast.insert("Partition_T1".to_string(), format!("{thickness_mm}"));
                    if extra.channel_width_mm > 10.0 {
                        contrast.insert(
                            "Partition_L".to_string(),
                            format!("{}", extra.channel_width_mm),
                        );
                    }
                    3200
                }
                InternalBaffleKind::FloatingHeadHookRing => {
                    contrast.insert("flhead_loc".to_string(), format!("{axial_offset_mm}"));
                    contrast.insert("flhead_id".to_string(), format!("{size_mm}"));
                    contrast.insert("flhead_thk".to_string(), format!("{thickness_mm}"));
                    3150
                }
                InternalBaffleKind::InternalSlopeLadder => {
                    contrast.insert(
                        "InsideLadder_startL".to_string(),
                        format!("{axial_offset_mm}"),
                    );
                    contrast.insert(
                        "InsideLadder_alf".to_string(),
                        format!("{}", extra.slope_deg),
                    );
                    contrast.insert("DInsideLadder_W1".to_string(), format!("{size_mm}"));
                    contrast.insert("InsideLadder_MT".to_string(), format!("{thickness_mm}"));
                    3460
                }
                InternalBaffleKind::JacketHelicalBaffle | InternalBaffleKind::HelicalGuideVane => {
                    let len = if extra.channel_width_mm > 50.0 {
                        extra.channel_width_mm
                    } else {
                        2000.0
                    };
                    let pitch = if extra.pitch_mm > 10.0 {
                        extra.pitch_mm
                    } else {
                        150.0
                    };
                    contrast.insert("SpiralBaffle_startang".to_string(), format!("{angle_deg}"));
                    contrast.insert("SpiralBaffle_B".to_string(), format!("{size_mm}"));
                    contrast.insert("SpiralBaffle_T".to_string(), format!("{thickness_mm}"));
                    contrast.insert("SpiralBaffle_L".to_string(), format!("{len}"));
                    contrast.insert("SpiralBaffle_p".to_string(), format!("{pitch}"));
                    contrast.insert(
                        "SpiralBaffle_isclockwise".to_string(),
                        if extra.coil_inside { "1" } else { "0" }.to_string(),
                    );
                    3550
                }
                InternalBaffleKind::ShellOverflowBaffle | InternalBaffleKind::CenterStandpipe => {
                    contrast.insert("Liquidbaffle_loc".to_string(), format!("{axial_offset_mm}"));
                    contrast.insert("Liquidbaffle_angle".to_string(), format!("{angle_deg}"));
                    contrast.insert("Liquidbaffle_H".to_string(), format!("{size_mm}"));
                    contrast.insert("Liquidbaffle_THK".to_string(), format!("{thickness_mm}"));
                    3640
                }
                InternalBaffleKind::LongitudinalBaffle => {
                    let len = if extra.channel_width_mm > 50.0 {
                        extra.channel_width_mm
                    } else {
                        3000.0
                    };
                    contrast.insert("ltb_loc".to_string(), format!("{axial_offset_mm}"));
                    contrast.insert("ltb_W1".to_string(), format!("{size_mm}"));
                    contrast.insert("ltb_T1".to_string(), format!("{thickness_mm}"));
                    contrast.insert("ltb_L1".to_string(), format!("{len}"));
                    3670
                }
            }
        }
        AttachmentKind::TowerInternal {
            internal_kind,
            axial_start_mm,
            layer_count,
            tray_spacing_mm,
            layer_thickness_mm,
            diameter_mm,
            ..
        } => {
            if let Ok(raw_json) = serde_json::to_value(&att.kind) {
                user_def.insert("pv_att_kind_ext".to_string(), raw_json);
            }
            match internal_kind {
                TowerInternalKind::MeshDemister => {
                    contrast.insert("dmst_locl".to_string(), format!("{axial_start_mm}"));
                    contrast.insert("dmst_h".to_string(), format!("{layer_thickness_mm}"));
                    contrast.insert("dmst_dn".to_string(), format!("{diameter_mm:.0}"));
                    3180
                }
                TowerInternalKind::StructuredPacking | TowerInternalKind::SieveTray => {
                    contrast.insert(
                        "m_Packing_tostartP".to_string(),
                        format!("{axial_start_mm}"),
                    );
                    contrast.insert("Packing_H".to_string(), format!("{layer_thickness_mm}"));
                    contrast.insert("layer_count".to_string(), format!("{layer_count}"));
                    contrast.insert("tray_spacing".to_string(), format!("{tray_spacing_mm}"));
                    3040
                }
            }
        }
        AttachmentKind::PreWeldClip {
            count,
            clip_width_mm,
            clip_height_mm,
            ..
        } => {
            if orig_pt == Some(3121) {
                let row = format!("{clip_width_mm}*{clip_height_mm}");
                let rows = std::iter::repeat_n(row.as_str(), (*count as usize).max(1))
                    .collect::<Vec<_>>()
                    .join("#");
                contrast.insert("Pad_DataAndKG".to_string(), rows);
                3121
            } else {
                contrast.insert("insideh_W1".to_string(), format!("{clip_width_mm}"));
                contrast.insert("insideh_H1".to_string(), format!("{clip_height_mm}"));
                contrast.insert("insideh_n1".to_string(), format!("{}", count / 2));
                contrast.insert("insideh_n2".to_string(), format!("{}", count - count / 2));
                3490
            }
        }
        AttachmentKind::SightGlass {
            glass_kind,
            dn_mm,
            slot_length_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            glass_material,
            flange_material,
        } => {
            if !glass_material.trim().is_empty() {
                props.insert(
                    "pv_glass_material".to_string(),
                    ghpv_prop("视镜玻璃材质", glass_material.trim().to_string()),
                );
            }
            if !flange_material.trim().is_empty() {
                props.insert(
                    "pv_flange_material".to_string(),
                    ghpv_prop("视镜法兰材质", flange_material.trim().to_string()),
                );
            }
            contrast.insert("CSG_DN".to_string(), format!("{dn_mm:.0}"));
            contrast.insert("CSG_PN".to_string(), format!("{pn_mpa}"));
            contrast.insert("CSG_angle".to_string(), format!("{angle_deg}"));
            contrast.insert("CSG_start".to_string(), format!("{axial_offset_mm}"));
            contrast.insert("CSG_assemblyX".to_string(), format!("{projection_mm}"));
            if *glass_kind == SightGlassKind::Oblong {
                user_def.insert(
                    "pv_sight_slot_mm".to_string(),
                    serde_json::json!(slot_length_mm),
                );
            }
            if let Ok(raw_json) = serde_json::to_value(&att.kind) {
                user_def.insert("pv_att_kind_ext".to_string(), raw_json);
            }
            3600
        }
        AttachmentKind::Handhole {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            pn_mpa,
            ..
        } => {
            let net_l1 =
                parent_radius_mm.map_or(*projection_mm, |r| (*projection_mm - r).max(100.0));
            let pn_str = format_ghpv_nozzle_pn(*pn_mpa, None);
            contrast.insert("sso_dns".to_string(), format!("{dn_mm:.0}"));
            contrast.insert("sso_pn".to_string(), pn_str);
            contrast.insert("att_gbfl_ang".to_string(), format!("{angle_deg}"));
            contrast.insert("att_gbfl_outl".to_string(), format!("{net_l1}"));
            contrast.insert("att_gbfl_startl".to_string(), format!("{axial_offset_mm}"));
            contrast.insert("is_manholes".to_string(), "1".to_string());
            if let Ok(raw_json) = serde_json::to_value(&att.kind) {
                user_def.insert("pv_att_kind_ext".to_string(), raw_json);
            }
            3030
        }
        AttachmentKind::SphereColumns { .. }
        | AttachmentKind::LevelGauge { .. }
        | AttachmentKind::HelicalStrake { .. }
        | AttachmentKind::SafetyReliefDevice { .. }
        | AttachmentKind::AgitatorAssembly { .. }
        | AttachmentKind::BreatherAndArrestor { .. }
        | AttachmentKind::CathodicAnode { .. }
        | AttachmentKind::DrainAndVentSet { .. }
        | AttachmentKind::CustomPart { .. } => {
            props.insert(
                "spec".to_string(),
                ghpv_prop("规格描述", att.kind.spec_description()),
            );
            if let Ok(raw_json) = serde_json::to_value(&att.kind) {
                user_def.insert("pv_att_kind_ext".to_string(), raw_json);
            }
            3030
        }
    };

    let mut node = GhpvNode {
        id: Some(format!("node-att-{}", att.id)),
        name: Some(att.name.clone()),
        is_visible: Some(att.visual.visible),
        contrast: Some(contrast),
        additional_data: Some(props),
        user_def_data: Some(user_def),
        color: Some(ghpv_color(att.visual)),
        children,
        ..GhpvNode::default()
    };
    apply_native_schema_identity(&mut node, part_type, Some(owner_main_id), loc, dir, x_dir);
    node
}

fn format_ghpv_nozzle_pn(pn_mpa: f64, class_rating: Option<u32>) -> String {
    if let Some(cl) = class_rating {
        return format!("{cl}");
    }
    if pn_mpa >= 0.59 {
        let bar = pn_mpa * 10.0;
        if (bar - bar.round()).abs() < 1e-4 {
            return format!("{:.0}", bar.round());
        }
        return format!("{bar:.2}");
    }
    format!("{pn_mpa}")
}

fn end_ang_clamp(ang: f64) -> f64 {
    if ang.is_finite() { ang } else { 360.0 }
}
