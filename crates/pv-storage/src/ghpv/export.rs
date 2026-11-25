//! 高惠 GHPV V2.1 工程归档包（`.ghpv`）导出器

use super::*;
use pv_model::{
    Attachment, AttachmentKind, LegType, LiftingLugKind, MainComponent, MainComponentKind,
    PartVisual, SphericalHeadKind, TankRoofKind, TubeBundleKind,
};
use std::fs;
use std::io::Write;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

// ============================================================================
// 高惠 GHPV V2.1 工程归档包（`.ghpv`）导出器
// ============================================================================

/// 将 `PvDocument` 序列化为高惠 V2.1 兼容 `.ghpv` ZIP 归档字节流（内含 `document.json`）
pub fn export_ghpv_bytes(doc: &PvDocument) -> Result<Vec<u8>, StorageError> {
    let ghpv_root = convert_pvdoc_to_ghpv(doc);
    let json = serde_json::to_string_pretty(&ghpv_root)
        .map_err(|e| StorageError::Serialize(format!("序列化 .ghpv document.json 失败: {e}")))?;

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("document.json", opts)
            .map_err(|e| StorageError::Ghpv(format!("创建 .ghpv 归档条目失败: {e}")))?;
        zip.write_all(json.as_bytes())
            .map_err(|e| StorageError::Io(format!("写入 document.json 失败: {e}")))?;
        zip.finish()
            .map_err(|e| StorageError::Ghpv(format!("封装 .ghpv 归档失败: {e}")))?;
    }
    Ok(cursor.into_inner())
}

/// 将 `PvDocument` 原子导出保存为高惠 V2.1 `.ghpv` 文件
pub fn save_ghpv(path: impl AsRef<Path>, doc: &PvDocument) -> Result<usize, StorageError> {
    let target = path.as_ref();
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| StorageError::Io(format!("创建目录失败 {}: {e}", parent.display())))?;
    }

    let bytes = export_ghpv_bytes(doc)?;
    let tmp_name = format!(
        "{}.ghpv.tmp",
        target
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("document")
    );
    let tmp_path = target.with_file_name(tmp_name);
    fs::write(&tmp_path, &bytes)
        .map_err(|e| StorageError::Io(format!("写入临时 .ghpv 文件失败 {}: {e}", tmp_path.display())))?;
    fs::rename(&tmp_path, target).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        StorageError::Io(format!("原子替换 .ghpv 文件失败 {}: {e}", target.display()))
    })?;
    Ok(bytes.len())
}

fn ghpv_prop(label: &str, value: impl Into<String>) -> GhpvProperty {
    GhpvProperty {
        name: Some(label.to_string()),
        value: Some(value.into()),
    }
}

fn ghpv_color(v: PartVisual) -> GhpvColor {
    GhpvColor {
        r: v.r,
        g: v.g,
        b: v.b,
        a: v.alpha,
    }
}

/// 将 `PvDocument` 转换为高惠 V2.1 兼容 `GhpvDocumentRoot`
fn convert_pvdoc_to_ghpv(doc: &PvDocument) -> GhpvDocumentRoot {
    let mut contrast = HashMap::new();
    for (k, v) in &doc.meta.extra_params {
        contrast.insert(k.clone(), v.clone());
    }
    let ghv_meta = |key: &str| -> Option<String> {
        doc.meta
            .extra_params
            .get(key)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    // R4：itemno 优先读回导入时保留的 GHPV.itemno，不被文件名 / 位号覆盖
    let itemno = ghv_meta("GHPV.itemno").unwrap_or_else(|| doc.meta.equipment_tag.clone());
    contrast.insert("itemno".to_string(), itemno);
    contrast.insert("Title".to_string(), doc.meta.equipment_name.clone());
    contrast.insert("EquipmentType".to_string(), doc.meta.equipment_type.clone());
    contrast.insert("Client".to_string(), doc.meta.client.clone());
    contrast.insert("CompanyName".to_string(), doc.meta.company_name.clone());
    contrast.insert("DESIGN_CODE".to_string(), doc.meta.design_code.clone());
    contrast.insert("DESIGNLIFE".to_string(), format!("{}年", doc.meta.design_life_years));
    contrast.insert("DesignPressureA".to_string(), format!("{}", doc.meta.design_pressure_a_mpa));
    contrast.insert("DesignPressureB".to_string(), format!("{}", doc.meta.design_pressure_b_mpa));
    contrast.insert("DesignTemperatureA".to_string(), format!("{}", doc.meta.design_temp_a_c));
    contrast.insert("DesignTemperatureB".to_string(), format!("{}", doc.meta.design_temp_b_c));
    contrast.insert("CORRALLOWA".to_string(), format!("{}", doc.meta.corr_allow_a_mm));
    contrast.insert("CORRALLOWB".to_string(), format!("{}", doc.meta.corr_allow_b_mm));
    contrast.insert("FLUIDDENSITYA".to_string(), format!("{}", doc.meta.fluid_density_kg_m3));
    contrast.insert("FLUIDnameA".to_string(), doc.meta.medium.clone());
    contrast.insert("JOINTEFFA".to_string(), format!("{}", doc.meta.weld_joint_efficiency));
    contrast.insert("calculateUnits".to_string(), "SI-MPa".to_string());
    // 对称回写中文工程标准扩展参数 → 高惠根英文键（若原英文键尚不存在）
    for (cn_key, en_key) in [
        ("基本风压Po(Pa)", "BASEWINDPRESSURE"),
        ("地面粗糙度类别", "GROUNDROUGHNESSCLASS"),
        ("抗震设防烈度", "SEISMICINTENSITY"),
        ("保温层厚度(mm)", "insuthicknessA"),
        ("场地类别", "siteclass"),
        ("基本雪压(Pa)", "SNOWLOAD"),
        ("工作压力(MPa)", "WorkingPressureA"),
        ("工作温度(℃)", "WorkingTemperatureA"),
        ("充装系数", "fillfactorA"),
        ("焊后热处理", "pwhtA"),
        ("介质特性", "FLUIDPROPERTYANDTYPEA"),
        ("安全技术规范", "REGULATIONCN"),
        ("焊材标准", "WELDMATERIALSPEC1"),
        ("焊接规程", "WELDMATERIALSPEC2"),
        ("油漆包装运输", "PAINTINGTRANSPORTATION"),
    ] {
        if !contrast.contains_key(en_key)
            && let Some(val) = doc.meta.extra_params.get(cn_key)
            && !val.trim().is_empty()
        {
            contrast.insert(en_key.to_string(), val.trim().to_string());
        }
    }
    if !contrast.contains_key("InsulationLayerA")
        && let Some(insul_val) = doc.meta.extra_params.get("保温层厚度(mm)")
    {
        let has_insul = parse_first_f64_str(insul_val).is_some_and(|v| v > 0.0);
        contrast.insert(
            "InsulationLayerA".to_string(),
            if has_insul { "1" } else { "0" }.to_string(),
        );
    }
    for (gh_key, val) in [
        ("mtplatenameA", doc.meta.material_preset.shell_plate.as_str()),
        ("mtpipenameA", doc.meta.material_preset.nozzle_pipe.as_str()),
        ("mtforgingnameA", doc.meta.material_preset.flange_forging.as_str()),
        ("mtstudnameA", doc.meta.material_preset.fastener_bolt.as_str()),
        ("mtgasketnameA", doc.meta.material_preset.gasket.as_str()),
        ("mtstructureplatenameA", doc.meta.material_preset.support_steel.as_str()),
        ("mtTube_Name", doc.meta.material_preset.internal_part.as_str()),
    ] {
        if !contrast.contains_key(gh_key) && !val.trim().is_empty() {
            contrast.insert(gh_key.to_string(), val.trim().to_string());
        }
    }
    if let Ok(lining_json) = serde_json::to_string(&doc.lining) {
        contrast.insert("PV_LINING_JSON".to_string(), lining_json);
    }

    let mut ap_nodes = Vec::with_capacity(doc.assemblies.len());
    for (ap_idx, ap) in doc.assemblies.iter().enumerate() {
        let is_vertical = matches!(ap.orientation, Orientation::Vertical);
        let (dir_arr, x_dir_arr) = ap.ghpv_ax3_vectors();
        let dir = GhpvPoint3::xyz(dir_arr[0], dir_arr[1], dir_arr[2]);
        let x_dir = GhpvPoint3::xyz(x_dir_arr[0], x_dir_arr[1], x_dir_arr[2]);
        let ap_name = if ap.name.contains('立') || ap.name.contains('卧') {
            ap.name.clone()
        } else {
            let orient_ch = if is_vertical { '立' } else { '卧' };
            format!(
                "{} (X:{:.0} Y:{:.0} Z:{:.0} {orient_ch})",
                ap.name, ap.origin_mm[0], ap.origin_mm[1], ap.origin_mm[2]
            )
        };

        let mut axial_cursor = 0.0_f64;
        let mut chain_nodes = Vec::with_capacity(ap.main_chain.len());
        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
            let prev = mc_idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev, mc);
            let adv = mc.kind.axial_advance_mm();
            let seg_cursor = if nested_in_skirt {
                axial_cursor - adv
            } else {
                axial_cursor
            };
            let loc = GhpvPoint3::xyz(
                ap.origin_mm[0] + dir_arr[0] * seg_cursor,
                ap.origin_mm[1] + dir_arr[1] * seg_cursor,
                ap.origin_mm[2] + dir_arr[2] * seg_cursor,
            );
            if !nested_in_skirt {
                axial_cursor += adv;
            }

            let mut sub_nodes = Vec::with_capacity(1 + mc.attachments.len());
            let parent_radius_mm = Some(mc.kind.end_diameter_mm() * 0.5);
            let is_parent_head = matches!(
                mc.kind,
                MainComponentKind::EllipticalHead { .. }
                    | MainComponentKind::SphericalDishedHead { .. }
                    | MainComponentKind::FlatCover { .. }
                    | MainComponentKind::TankRoof { .. }
            );
            let mc_std = doc.effective_standard(mc.id);
            sub_nodes.push(build_ghpv_main_subnode(mc, loc, dir, x_dir, &mc_std));
            for att in &mc.attachments {
                let att_std = doc.effective_standard(att.id);
                sub_nodes.push(build_ghpv_attachment_node(
                    att,
                    loc,
                    dir,
                    x_dir,
                    parent_radius_mm,
                    is_parent_head,
                    &att_std,
                ));
            }

            chain_nodes.push(GhpvNode {
                id: Some(format!("node-chain-{ap_idx}-{mc_idx}-{}", mc.id)),
                name: Some(mc.name.clone()),
                part_type: Some(1000),
                kind: Some(1),
                has_shape: Some(false),
                is_visible: Some(mc.visual.visible),
                build_state: Some(1),
                provider_state: Some(0),
                shape_slot: Some(-1),
                color: Some(ghpv_color(mc.visual)),
                children: Some(sub_nodes),
                ..GhpvNode::default()
            });
        }

        ap_nodes.push(GhpvNode {
            id: Some(format!("node-ap-{ap_idx}-{}", ap.id)),
            name: Some(ap_name),
            part_type: Some(1000),
            kind: Some(0),
            has_shape: Some(false),
            is_visible: Some(true),
            build_state: Some(0),
            provider_state: Some(1),
            shape_slot: Some(-1),
            ax3_loc: Some(GhpvPoint3::xyz(
                ap.origin_mm[0],
                ap.origin_mm[1],
                ap.origin_mm[2],
            )),
            ax3_dir: Some(dir),
            ax3_x_dir: Some(x_dir),
            children: Some(chain_nodes),
            ..GhpvNode::default()
        });
    }

    GhpvDocumentRoot {
        geometry: Some(GhpvGeometryMeta {
            format: Some("none".to_string()),
            encoding: None,
            entry: None,
            mesh_policy: None,
            sha256: None,
            shape_count: Some(0),
        }),
        header: Some(GhpvHeader {
            // R4：版本 / 作者 / 时间优先读回 GHPV.* 元数据，否则沿用导出默认
            app_version: ghv_meta("GHPV.appVersion").or_else(|| Some("2.1.0".to_string())),
            created_by: ghv_meta("GHPV.createdBy").or_else(|| Some("PVStudio".to_string())),
            format_version: Some("2.0".to_string()),
            created: ghv_meta("GHPV.created"),
            modified: ghv_meta("GHPV.modified"),
        }),
        root: Some(GhpvNode {
            id: Some("root".to_string()),
            name: Some("GHPV Document".to_string()),
            part_type: Some(1000),
            kind: Some(0),
            has_shape: Some(false),
            is_visible: Some(true),
            build_state: Some(1),
            provider_state: Some(0),
            shape_slot: Some(-1),
            contrast: Some(contrast),
            children: Some(ap_nodes),
            ..GhpvNode::default()
        }),
    }
}

fn build_ghpv_main_subnode(
    mc: &MainComponent,
    loc: GhpvPoint3,
    dir: GhpvPoint3,
    x_dir: GhpvPoint3,
    effective_std: &str,
) -> GhpvNode {
    let mut props = HashMap::new();
    props.insert("Material".to_string(), ghpv_prop("材料", mc.material.clone()));
    props.insert(
        "MaterialDensity".to_string(),
        ghpv_prop("材料密度", format!("{:.3}", mc.density_kg_m3 / 1000.0)),
    );
    props.insert("PartName".to_string(), ghpv_prop("元件名称", mc.name.clone()));
    if !effective_std.trim().is_empty() {
        props.insert("stand".to_string(), ghpv_prop("执行标准", effective_std.to_string()));
    }
    if !mc.mfg.remark.trim().is_empty() {
        props.insert("Remark".to_string(), ghpv_prop("备注", mc.mfg.remark.clone()));
    }

    let part_type: u32 = match &mc.kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
        } => {
            props.insert("f_shelldiameter".to_string(), ghpv_prop("筒体直径(mm)", format!("{inner_diameter_mm}")));
            props.insert("g_shellthickness".to_string(), ghpv_prop("筒体厚度(mm)", format!("{thickness_mm}")));
            props.insert("h_shelllength".to_string(), ghpv_prop("筒体长度(mm)", format!("{length_mm}")));
            1070
        }
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            blank_thickness_mm,
            min_formed_thickness_mm,
            straight_flange_mm,
            flipped,
            standard,
        } => {
            props.insert("inner_dia".to_string(), ghpv_prop("封头直径", format!("{inner_diameter_mm}")));
            props.insert("thk".to_string(), ghpv_prop("封头厚度", format!("{thickness_mm}")));
            props.insert("headthkBFforming".to_string(), ghpv_prop("投料厚度", format!("{blank_thickness_mm}")));
            props.insert("head_min_thk".to_string(), ghpv_prop("最小成型厚度", format!("{min_formed_thickness_mm}")));
            props.insert("straight_h".to_string(), ghpv_prop("直边高度", format!("{straight_flange_mm}")));
            props.insert("head_flipped".to_string(), ghpv_prop("封头反向", if *flipped { "1" } else { "0" }));
            props.insert("stand".to_string(), ghpv_prop("执行标准", standard.clone()));
            1020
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
            props.insert("pv_kind".to_string(), ghpv_prop("构件类型", "SphericalDishedHead"));
            props.insert("head_kind".to_string(), ghpv_prop("封头型式", hk));
            props.insert("inner_dia".to_string(), ghpv_prop("封头直径", format!("{inner_diameter_mm}")));
            props.insert("thk".to_string(), ghpv_prop("封头厚度", format!("{thickness_mm}")));
            props.insert("crown_radius_mm".to_string(), ghpv_prop("球面半径", format!("{crown_radius_mm}")));
            props.insert("knuckle_radius_mm".to_string(), ghpv_prop("过渡半径", format!("{knuckle_radius_mm}")));
            props.insert("straight_h".to_string(), ghpv_prop("直边高度", format!("{straight_flange_mm}")));
            props.insert("head_flipped".to_string(), ghpv_prop("封头反向", if *flipped { "1" } else { "0" }));
            props.insert("stand".to_string(), ghpv_prop("执行标准", standard.clone()));
            1030
        }
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            let (small_d, large_d, overturn) = if d1_mm > d2_mm {
                (d2_mm, d1_mm, "1")
            } else {
                (d1_mm, d2_mm, "0")
            };
            props.insert("i_cone_d_".to_string(), ghpv_prop("小端内径", format!("{small_d}")));
            props.insert("j_cone_D".to_string(), ghpv_prop("大端内径", format!("{large_d}")));
            props.insert("cone_overturn".to_string(), ghpv_prop("锥壳反向", overturn));
            props.insert("k_cone_t".to_string(), ghpv_prop("厚度", format!("{thickness_mm}")));
            props.insert("l_cone_H".to_string(), ghpv_prop("锥体总长", format!("{length_mm}")));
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
            props.insert("p_Bdflid".to_string(), ghpv_prop("法兰内径", format!("{inner_diameter_mm}")));
            props.insert("q_Bdflod".to_string(), ghpv_prop("法兰外径", format!("{outer_diameter_mm}")));
            props.insert("s_TotalHeight".to_string(), ghpv_prop("法兰总高", format!("{height_mm}")));
            props.insert("j_Bdflstdpn".to_string(), ghpv_prop("公称压力", format!("{pn_mpa}")));
            props.insert("n_Bdflfacetype".to_string(), ghpv_prop("法兰密封面", facing.clone()));
            props.insert("bolt_count".to_string(), ghpv_prop("螺栓数量", format!("{bolt_count}")));
            props.insert("flange_overturn".to_string(), ghpv_prop("法兰反向", if *flipped { "1" } else { "0" }));
            1040
        }
        MainComponentKind::Gasket {
            inner_diameter_mm,
            outer_diameter_mm,
            thickness_mm,
        } => {
            props.insert("h_GasketDN".to_string(), ghpv_prop("垫片公称直径", format!("{inner_diameter_mm}")));
            props.insert("gasket_od".to_string(), ghpv_prop("垫片外径", format!("{outer_diameter_mm}")));
            props.insert("gasket_thk".to_string(), ghpv_prop("垫片厚度", format!("{thickness_mm}")));
            1050
        }
        MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            tube_od_mm,
            tube_pitch_mm,
            hole_count,
        } => {
            props.insert("k_".to_string(), ghpv_prop("管板外径", format!("{outer_diameter_mm}")));
            props.insert("j_".to_string(), ghpv_prop("管板厚度", format!("{thickness_mm}")));
            props.insert("tube_od".to_string(), ghpv_prop("换热管外径", format!("{tube_od_mm}")));
            props.insert("tube_pitch".to_string(), ghpv_prop("管心距", format!("{tube_pitch_mm}")));
            props.insert("hole_count".to_string(), ghpv_prop("钻孔数量", format!("{hole_count}")));
            1090
        }
        MainComponentKind::FlatCover {
            outer_diameter_mm,
            thickness_mm,
        } => {
            props.insert("k_".to_string(), ghpv_prop("外径", format!("{outer_diameter_mm}")));
            props.insert("ia_flatHeadthk".to_string(), ghpv_prop("平盖厚度", format!("{thickness_mm}")));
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
            props.insert("g_ID".to_string(), ghpv_prop("裙座内径ID", format!("{bottom_diameter_mm}")));
            props.insert("h_topID".to_string(), ghpv_prop("上部内径TD", format!("{top_diameter_mm}")));
            props.insert("i_SkirtH".to_string(), ghpv_prop("裙座高度", format!("{height_mm}")));
            props.insert("j_SkirtTHK".to_string(), ghpv_prop("裙座厚度", format!("{thickness_mm}")));
            props.insert("overlap_bottom_head".to_string(), ghpv_prop("搭接下封头", if *overlap_bottom_head { "1" } else { "0" }));
            props.insert("base_ring_od_mm".to_string(), ghpv_prop("基础环外径", format!("{base_ring_od_mm}")));
            props.insert("base_ring_thickness_mm".to_string(), ghpv_prop("基础环厚度", format!("{base_ring_thickness_mm}")));
            props.insert("anchor_bolt_count".to_string(), ghpv_prop("地脚螺栓数量", format!("{anchor_bolt_count}")));
            props.insert("m_boltSize".to_string(), ghpv_prop("地脚螺栓规格", anchor_bolt_size.clone()));
            props.insert("anchor_bolt_circle_mm".to_string(), ghpv_prop("地脚螺栓分布圆", format!("{anchor_bolt_circle_mm}")));
            if !chair_spec.chair_type.trim().is_empty() {
                props.insert("l_boltSeatType".to_string(), ghpv_prop("螺栓座型式", chair_spec.chair_type.clone()));
            }
            1080
        }
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            annular_ring_thickness_mm,
            ..
        } => {
            props.insert("ID".to_string(), ghpv_prop("储罐内径", format!("{diameter_mm}")));
            props.insert("thk".to_string(), ghpv_prop("厚度", format!("{plate_thickness_mm}")));
            props.insert("tkbt_AnnularTHK".to_string(), ghpv_prop("环板厚度", format!("{annular_ring_thickness_mm}")));
            1170
        }
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            rise_height_mm,
            roof_kind,
        } => {
            props.insert("ID".to_string(), ghpv_prop("储罐内径", format!("{diameter_mm}")));
            props.insert("thk".to_string(), ghpv_prop("厚度", format!("{thickness_mm}")));
            props.insert("Height".to_string(), ghpv_prop("拱高", format!("{rise_height_mm}")));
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
            props.insert("pv_kind".to_string(), ghpv_prop("构件类型", "SphereShell"));
            props.insert("f_shelldiameter".to_string(), ghpv_prop("筒体直径(mm)", format!("{inner_diameter_mm}")));
            props.insert("g_shellthickness".to_string(), ghpv_prop("筒体厚度(mm)", format!("{thickness_mm}")));
            props.insert("petal_bands".to_string(), ghpv_prop("瓜瓣带数", format!("{petal_bands}")));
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
            props.insert("pv_kind".to_string(), ghpv_prop("构件类型", "ExpansionJoint"));
            props.insert("f_shelldiameter".to_string(), ghpv_prop("筒体直径(mm)", format!("{inner_diameter_mm}")));
            props.insert("g_shellthickness".to_string(), ghpv_prop("筒体厚度(mm)", format!("{thickness_mm}")));
            props.insert("h_shelllength".to_string(), ghpv_prop("筒体长度(mm)", format!("{length_mm}")));
            props.insert("wave_count".to_string(), ghpv_prop("波数", format!("{wave_count}")));
            props.insert("wave_height_mm".to_string(), ghpv_prop("波高", format!("{wave_height_mm}")));
            props.insert("wave_pitch_mm".to_string(), ghpv_prop("波距", format!("{wave_pitch_mm}")));
            props.insert("ply_count".to_string(), ghpv_prop("层数", format!("{ply_count}")));
            props.insert("stand".to_string(), ghpv_prop("执行标准", standard.clone()));
            1070
        }
    };

    GhpvNode {
        id: Some(format!("node-main-{}", mc.id)),
        name: Some(mc.name.clone()),
        part_type: Some(part_type),
        kind: Some(2),
        has_shape: Some(false),
        is_visible: Some(mc.visual.visible),
        build_state: Some(0),
        provider_state: Some(1),
        shape_slot: Some(-1),
        ax3_loc: Some(loc),
        ax3_dir: Some(dir),
        ax3_x_dir: Some(x_dir),
        additional_data: Some(props),
        color: Some(ghpv_color(mc.visual)),
        ..GhpvNode::default()
    }
}

fn build_ghpv_attachment_node(
    att: &Attachment,
    loc: GhpvPoint3,
    dir: GhpvPoint3,
    x_dir: GhpvPoint3,
    parent_radius_mm: Option<f64>,
    is_parent_head: bool,
    effective_std: &str,
) -> GhpvNode {
    let mut props = HashMap::new();
    props.insert("Material".to_string(), ghpv_prop("材料", att.material.clone()));
    props.insert(
        "MaterialDensity".to_string(),
        ghpv_prop("材料密度", format!("{:.3}", att.density_kg_m3 / 1000.0)),
    );
    props.insert("PartName".to_string(), ghpv_prop("元件名称", att.name.clone()));
    if !effective_std.trim().is_empty() {
        props.insert("stand".to_string(), ghpv_prop("执行标准", effective_std.to_string()));
    }
    if !att.mfg.remark.trim().is_empty() {
        props.insert("Remark".to_string(), ghpv_prop("备注", att.mfg.remark.clone()));
    }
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
            props.insert("dn".to_string(), ghpv_prop("DN", format!("{dn_mm}")));
            props.insert("pn".to_string(), ghpv_prop("PN", format!("{pn_mpa}")));
            props.insert("alf".to_string(), ghpv_prop("管口方位", format!("{angle_deg}")));
            props.insert("L1".to_string(), ghpv_prop("外伸长度L1", format!("{net_l1}")));
            props.insert(
                "att_gbfl_outl".to_string(),
                ghpv_prop("外伸长度", format!("{net_l1}")),
            );
            props.insert(
                "center_projection_mm".to_string(),
                ghpv_prop("中心外伸高度", format!("{projection_mm}")),
            );
            props.insert("att_gbfl_startl".to_string(), ghpv_prop("轴向定位", format!("{axial_offset_mm}")));
            props.insert(
                "L2".to_string(),
                ghpv_prop("内伸长度", format!("{}", flange_spec.internal_projection_mm)),
            );
            props.insert("thk".to_string(), ghpv_prop("接管壁厚", format!("{wall_thickness_mm}")));
            props.insert("att_gbfl_reintp".to_string(), ghpv_prop("带补强圈", if *has_repad { "1" } else { "0" }));
            props.insert("is_manholes".to_string(), ghpv_prop("是否人孔", if *is_manhole { "1" } else { "0" }));
            props.insert(
                "att_gbfl_std".to_string(),
                ghpv_prop("法兰标准", flange_spec.standard.clone()),
            );
            props.insert(
                "att_gbfl_type".to_string(),
                ghpv_prop("法兰型式", flange_spec.flange_type.clone()),
            );
            props.insert(
                "att_gbfl_face".to_string(),
                ghpv_prop("密封面型式", flange_spec.facing.clone()),
            );
            if let Some(cl) = flange_spec.class_rating {
                props.insert(
                    "att_gbfl_cl".to_string(),
                    ghpv_prop("Class压力等级", format!("{cl}")),
                );
            }
            if !flange_spec.flange_material.trim().is_empty() {
                props.insert("att_gbfl_fmat".to_string(), ghpv_prop("法兰材料", flange_spec.flange_material.clone()));
            }
            if !flange_spec.repad_material.trim().is_empty() {
                props.insert("att_gbfl_rmat".to_string(), ghpv_prop("补强圈材料", flange_spec.repad_material.clone()));
            }
            if flange_spec.internal_projection_mm > 0.0 {
                props.insert("att_gbfl_l2".to_string(), ghpv_prop("内伸长度L2", format!("{}", flange_spec.internal_projection_mm)));
            }
            if flange_spec.eccentricity_mm.abs() > 0.0 {
                props.insert("att_gbfl_ecc".to_string(), ghpv_prop("偏心距E", format!("{}", flange_spec.eccentricity_mm)));
            }
            if flange_spec.has_blind_flange {
                props.insert("att_gbfl_bl".to_string(), ghpv_prop("配对法兰盖", "1"));
            }
            if flange_spec.has_elbow {
                props.insert("att_gbfl_elbow".to_string(), ghpv_prop("90度弯头", "1"));
            }
            3030
        }
        AttachmentKind::Saddle {
            axial_offset_mm,
            center_height_mm,
            wrap_angle_deg,
            width_mm,
            spec,
        } => {
            props.insert("j_BaseplateWidth".to_string(), ghpv_prop("底板宽度", format!("{width_mm}")));
            props.insert("p_SaddleLoc".to_string(), ghpv_prop("鞍座定位尺寸", format!("{axial_offset_mm}")));
            props.insert("center_h".to_string(), ghpv_prop("鞍座中心高", format!("{center_height_mm}")));
            props.insert("wrap_angle".to_string(), ghpv_prop("包角", format!("{wrap_angle_deg}")));
            props.insert("az_angle".to_string(), ghpv_prop("方位角", format!("{}", spec.angle_deg)));
            props.insert("saddle_type".to_string(), ghpv_prop("鞍座型式", format!("{}-{}", spec.saddle_type, if spec.is_sliding { "S" } else { "F" })));
            3050
        }
        AttachmentKind::TubeBundle {
            tube_od_mm,
            tube_wall_thickness_mm,
            pitch_mm,
            length_mm,
            outer_limit_dia_mm,
            baffle_count,
            bundle_kind,
            layout_pattern,
            tie_rod_count,
            tie_rod_dia_mm,
            ..
        } => {
            let mut tube_props = HashMap::new();
            let eff_wt =
                pv_model::effective_tube_wall_thickness_mm(*tube_od_mm, *tube_wall_thickness_mm);
            tube_props.insert("f_TubeOd".to_string(), ghpv_prop("换热管直径", format!("{tube_od_mm}")));
            tube_props.insert("f_TubeThk".to_string(), ghpv_prop("换热管壁厚", format!("{eff_wt}")));
            tube_props.insert("h_TubeLength".to_string(), ghpv_prop("直管长度", format!("{length_mm}")));
            tube_props.insert("pitch".to_string(), ghpv_prop("管心距", format!("{pitch_mm}")));
            tube_props.insert("baffle_count".to_string(), ghpv_prop("折流板数", format!("{baffle_count}")));
            tube_props.insert("outer_limit_dia_mm".to_string(), ghpv_prop("布管限定圆", format!("{outer_limit_dia_mm}")));
            // 与导入真实键对称，保证拉杆 / 排列 / 管束型式往返不丢失
            props.insert("tierod_number".to_string(), ghpv_prop("拉杆数量", format!("{tie_rod_count}")));
            props.insert("tie_od".to_string(), ghpv_prop("拉杆直径", format!("{tie_rod_dia_mm}")));
            props.insert(
                "tblayouts".to_string(),
                ghpv_prop("排列方式", tube_layout_pattern_label(*layout_pattern)),
            );
            props.insert(
                "TubeType".to_string(),
                ghpv_prop(
                    "管束型式",
                    match bundle_kind {
                        TubeBundleKind::FixedTubesheet => "直管",
                        TubeBundleKind::UTube => "U形管",
                    },
                ),
            );
            children = Some(vec![GhpvNode {
                id: Some(format!("node-tube-{}", att.id)),
                name: Some("换热管".to_string()),
                part_type: Some(3140),
                kind: Some(4),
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
            props.insert(
                "LegType".to_string(),
                ghpv_prop("支腿型式", match leg_type { LegType::TypeC => "C", LegType::TypeA => "A" }),
            );
            props.insert("leg_H0".to_string(), ghpv_prop("支腿高度", format!("{leg_height_mm}")));
            props.insert("leg_num".to_string(), ghpv_prop("支腿数量", format!("{count}")));
            props.insert("section_size".to_string(), ghpv_prop("型材规格", format!("{section_size_mm}")));
            props.insert("leg_toweldline".to_string(), ghpv_prop("轴向位置", format!("{axial_offset_mm}")));
            props.insert("leg_startangle".to_string(), ghpv_prop("起始角度", format!("{start_angle_deg}")));
            props.insert("leg_withPad".to_string(), ghpv_prop("带垫板", if *has_repad { "1" } else { "0" }));
            3010
        }
        AttachmentKind::SupportLug {
            axial_offset_mm,
            start_angle_deg,
            count,
            ..
        } => {
            props.insert("ear_lug_position".to_string(), ghpv_prop("耳座定位", format!("{axial_offset_mm}")));
            props.insert("ear_lug_start_angle".to_string(), ghpv_prop("起始角度", format!("{start_angle_deg}")));
            props.insert("ear_lug_count".to_string(), ghpv_prop("耳座数量", format!("{count}")));
            3020
        }
        AttachmentKind::LiftingLug {
            lug_kind,
            rated_load_ton,
            axial_offset_mm,
            start_angle_deg,
            ..
        } => {
            props.insert("i_LiftingWeight".to_string(), ghpv_prop("单个吊重(吨)", format!("{rated_load_ton}")));
            props.insert("axial_offset".to_string(), ghpv_prop("轴向位置", format!("{axial_offset_mm}")));
            props.insert("start_angle".to_string(), ghpv_prop("起始角度", format!("{start_angle_deg}")));
            match lug_kind {
                LiftingLugKind::TrunnionShaft => 3110,
                LiftingLugKind::TailLug => 3350,
                LiftingLugKind::PlateSide | LiftingLugKind::TopPlate => 3060,
            }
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
            props.insert("g_size".to_string(), ghpv_prop("规格", sz));
            props.insert("axial_offset".to_string(), ghpv_prop("轴向位置", format!("{axial_offset_mm}")));
            props.insert("on_inside".to_string(), ghpv_prop("安装位置", if section.on_inside { "筒体内侧" } else { "筒体外侧" }));
            3070
        }
        AttachmentKind::BracketSupport {
            support_height_mm,
            base_width_mm,
            count,
            ..
        } => {
            props.insert("l_bs_h".to_string(), ghpv_prop("支座高度", format!("{support_height_mm}")));
            props.insert("base_width".to_string(), ghpv_prop("底板宽度", format!("{base_width_mm}")));
            props.insert("count".to_string(), ghpv_prop("数量", format!("{count}")));
            3160
        }
        AttachmentKind::NameplateAndGround {
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            ..
        } => {
            props.insert("axial_offset".to_string(), ghpv_prop("轴向位置", format!("{axial_offset_mm}")));
            props.insert("angle".to_string(), ghpv_prop("方位角", format!("{angle_deg}")));
            props.insert("ea_tt".to_string(), ghpv_prop("保温厚度", format!("{insulation_thickness_mm}")));
            3190
        }
        AttachmentKind::Ladder {
            start_elevation_mm,
            end_elevation_mm,
            angle_deg,
            width_mm,
            has_safety_cage,
            ..
        } => {
            props.insert("g_startHeight".to_string(), ghpv_prop("起始标高", format!("{start_elevation_mm}")));
            props.insert("h_endHeight".to_string(), ghpv_prop("结束标高", format!("{end_elevation_mm}")));
            props.insert("ed_angle".to_string(), ghpv_prop("起始角度", format!("{angle_deg}")));
            props.insert("width".to_string(), ghpv_prop("梯宽", format!("{width_mm}")));
            props.insert("ld_isHavePCH".to_string(), ghpv_prop("带安全笼", if *has_safety_cage { "1" } else { "0" }));
            3240
        }
        AttachmentKind::Platform {
            elevation_mm,
            start_angle_deg,
            sweep_angle_deg,
            width_mm,
            guardrail_height_mm,
            is_horizontal_vessel,
        } => {
            props.insert("g_startHeight".to_string(), ghpv_prop("平台标高", format!("{elevation_mm}")));
            props.insert("ed_angle".to_string(), ghpv_prop("起始角度", format!("{start_angle_deg}")));
            props.insert("eda_endAngle".to_string(), ghpv_prop("结束角度", format!("{}", start_angle_deg + sweep_angle_deg)));
            props.insert("i_W".to_string(), ghpv_prop("实际宽度", format!("{width_mm}")));
            props.insert("guardrail_h".to_string(), ghpv_prop("护栏高度", format!("{guardrail_height_mm}")));
            props.insert("ld_hrHeight".to_string(), ghpv_prop("护栏高度", format!("{guardrail_height_mm}")));
            if *is_horizontal_vessel {
                3520
            } else {
                3250
            }
        }
        AttachmentKind::InsulationSupportRing {
            axial_start_mm,
            ring_count,
            ring_spacing_mm,
            ring_width_mm,
            ring_thickness_mm,
        } => {
            props.insert("axial_start".to_string(), ghpv_prop("起始标高", format!("{axial_start_mm}")));
            props.insert("ring_count".to_string(), ghpv_prop("圈数", format!("{ring_count}")));
            props.insert("ring_spacing".to_string(), ghpv_prop("圈间距", format!("{ring_spacing_mm}")));
            props.insert("g_size".to_string(), ghpv_prop("规格", format!("-{ring_width_mm:.0}x{ring_thickness_mm:.0}")));
            3320
        }
        AttachmentKind::ExternalJacketOrCoil {
            axial_start_mm,
            jacket_length_mm,
            gap_or_pipe_dn_mm,
            wall_thickness_mm,
            coil_pitch_mm,
            ..
        } => {
            props.insert("axial_start".to_string(), ghpv_prop("起始位置", format!("{axial_start_mm}")));
            props.insert("length".to_string(), ghpv_prop("覆盖长度", format!("{jacket_length_mm}")));
            props.insert("dn".to_string(), ghpv_prop("公称直径", format!("{gap_or_pipe_dn_mm}")));
            props.insert("thk".to_string(), ghpv_prop("壁厚", format!("{wall_thickness_mm}")));
            props.insert("pitch".to_string(), ghpv_prop("螺距", format!("{coil_pitch_mm}")));
            3390
        }
        _ => {
            props.insert("spec".to_string(), ghpv_prop("规格描述", att.kind.spec_description()));
            3030
        }
    };

    GhpvNode {
        id: Some(format!("node-att-{}", att.id)),
        name: Some(att.name.clone()),
        part_type: Some(part_type),
        kind: Some(3),
        has_shape: Some(false),
        is_visible: Some(att.visual.visible),
        build_state: Some(0),
        provider_state: Some(1),
        shape_slot: Some(-1),
        ax3_loc: Some(loc),
        ax3_dir: Some(dir),
        ax3_x_dir: Some(x_dir),
        additional_data: Some(props),
        color: Some(ghpv_color(att.visual)),
        children,
        ..GhpvNode::default()
    }
}

// ============================================================================
// R6 单元测试：内嵌 JSON 构造 document.json ZIP 夹具，覆盖真实键命中 / 未知类型告警 / 元数据往返
// ============================================================================
