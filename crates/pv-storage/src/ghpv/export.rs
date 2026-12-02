//! 高惠 GHPV V2.1 原生工程归档包（`.ghpv`）导出器

use super::export_nodes::{build_ghpv_attachment_node, build_ghpv_main_subnode, ghpv_color};
use super::schema::GHPV_DEFAULT_ROOT_CONTRAST_KEYS;
use super::*;
use pv_model::{MainComponentKind, Orientation, TechSpecKey};
use std::fs;
use std::io::Write;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

/// 将 `PvDocument` 序列化为高惠 V2.1 兼容 `.ghpv` ZIP 归档字节流（仅含 `document.json`）
pub fn export_ghpv_bytes(doc: &PvDocument) -> Result<Vec<u8>, StorageError> {
    export_ghpv_bytes_with_preview(doc, None)
}

/// 将 `PvDocument` 与可选三维缩略图（PNG 字节流）打包为高惠原生 `.ghpv` ZIP 归档字节流
pub fn export_ghpv_bytes_with_preview(
    doc: &PvDocument,
    preview_png: Option<&[u8]>,
) -> Result<Vec<u8>, StorageError> {
    let ghpv_root = convert_pvdoc_to_ghpv(doc);
    let json = serde_json::to_string_pretty(&ghpv_root)
        .map_err(|e| StorageError::Serialize(format!("序列化 .ghpv document.json 失败: {e}")))?;

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("document.json", opts)
            .map_err(|e| StorageError::Ghpv(format!("创建 .ghpv document.json 条目失败: {e}")))?;
        zip.write_all(json.as_bytes())
            .map_err(|e| StorageError::Io(format!("写入 document.json 失败: {e}")))?;

        if let Some(png_bytes) = preview_png.filter(|b| !b.is_empty()) {
            zip.start_file("preview/viewport.png", opts)
                .map_err(|e| StorageError::Ghpv(format!("创建 .ghpv 缩略图条目失败: {e}")))?;
            zip.write_all(png_bytes)
                .map_err(|e| StorageError::Io(format!("写入 preview/viewport.png 失败: {e}")))?;
        }
        zip.finish()
            .map_err(|e| StorageError::Ghpv(format!("封装 .ghpv 归档失败: {e}")))?;
    }
    Ok(cursor.into_inner())
}

/// 将 `PvDocument` 原子导出保存为高惠 V2.1 `.ghpv` 文件
pub fn save_ghpv(path: impl AsRef<Path>, doc: &PvDocument) -> Result<usize, StorageError> {
    save_ghpv_with_preview(path, doc, None)
}

/// 将 `PvDocument` 与可选三维缩略图原子导出保存为高惠 V2.1 `.ghpv` 文件
pub fn save_ghpv_with_preview(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    preview_png: Option<&[u8]>,
) -> Result<usize, StorageError> {
    let target = path.as_ref();
    if let Some(parent) = target.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| StorageError::Io(format!("创建目录失败 {}: {e}", parent.display())))?;
    }

    let bytes = export_ghpv_bytes_with_preview(doc, preview_png)?;
    let tmp_name = format!(
        "{}.ghpv.tmp",
        target
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("document")
    );
    let tmp_path = target.with_file_name(tmp_name);
    fs::write(&tmp_path, &bytes).map_err(|e| {
        StorageError::Io(format!(
            "写入临时 .ghpv 文件失败 {}: {e}",
            tmp_path.display()
        ))
    })?;
    fs::rename(&tmp_path, target).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        StorageError::Io(format!("原子替换 .ghpv 文件失败 {}: {e}", target.display()))
    })?;
    Ok(bytes.len())
}

fn build_root_contrast_and_user_def(
    doc: &PvDocument,
) -> (HashMap<String, String>, HashMap<String, serde_json::Value>) {
    let mut contrast = HashMap::new();
    let mut user_def: HashMap<String, serde_json::Value> = HashMap::new();

    for &(k, v) in GHPV_DEFAULT_ROOT_CONTRAST_KEYS {
        contrast.insert(k.to_string(), v.to_string());
    }
    for (k, v) in &doc.meta.extra_params {
        if let Some(_rest) = k.strip_prefix("__user.") {
            user_def.insert(k.clone(), serde_json::Value::String(v.clone()));
            continue;
        }
        if k.starts_with("__") || k == "PV_LINING_JSON" {
            continue;
        }
        if !v.trim().is_empty() {
            contrast.insert(k.clone(), v.clone());
        }
    }

    let ghv_meta = |key: &str| -> Option<String> {
        doc.meta
            .extra_params
            .get(key)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    let itemno = ghv_meta("GHPV.itemno").unwrap_or_else(|| doc.meta.equipment_tag.clone());
    contrast.insert("itemno".to_string(), itemno);
    contrast.insert("Title".to_string(), doc.meta.equipment_name.clone());
    contrast.insert("EquipmentType".to_string(), doc.meta.equipment_type.clone());
    contrast.insert("Client".to_string(), doc.meta.client.clone());
    contrast.insert("CompanyName".to_string(), doc.meta.company_name.clone());
    contrast.insert("DESIGN_CODE".to_string(), doc.meta.design_code.clone());
    contrast.insert(
        "DESIGNLIFE".to_string(),
        format!("{}年", doc.meta.design_life_years),
    );
    contrast.insert(
        "DesignPressureA".to_string(),
        format!("{}", doc.meta.design_pressure_a_mpa),
    );
    contrast.insert(
        "DesignPressureB".to_string(),
        format!("{}", doc.meta.design_pressure_b_mpa),
    );
    contrast.insert(
        "DesignTemperatureA".to_string(),
        format!("{}", doc.meta.design_temp_a_c),
    );
    contrast.insert(
        "DesignTemperatureB".to_string(),
        format!("{}", doc.meta.design_temp_b_c),
    );
    contrast.insert(
        "CORRALLOWA".to_string(),
        format!("{}", doc.meta.corr_allow_a_mm),
    );
    contrast.insert(
        "CORRALLOWB".to_string(),
        format!("{}", doc.meta.corr_allow_b_mm),
    );
    contrast.insert(
        "FLUIDDENSITYA".to_string(),
        format!("{}", doc.meta.fluid_density_kg_m3),
    );
    contrast.insert("FLUIDnameA".to_string(), doc.meta.medium.clone());
    contrast.insert(
        "JOINTEFFA".to_string(),
        format!("{}", doc.meta.weld_joint_efficiency),
    );
    contrast.insert("calculateUnits".to_string(), "SI-MPa".to_string());
    contrast.insert("hasValue".to_string(), "1".to_string());

    for (cn_key, en_key) in [
        ("基本风压Po(Pa)", "BASEWINDPRESSURE"),
        ("地面粗糙度类别", "GROUNDROUGHNESSCLASS"),
        ("抗震设防烈度", "SEISMICINTENSITY"),
        ("场地类别", "siteclass"),
        ("基本雪压(Pa)", "SNOWLOAD"),
        ("充装系数", "fillfactorA"),
        ("介质特性", "FLUIDPROPERTYANDTYPEA"),
        ("安全技术规范", "REGULATIONCN"),
        ("焊材标准", "WELDMATERIALSPEC1"),
        ("焊接规程", "WELDMATERIALSPEC2"),
        ("油漆包装运输", "PAINTINGTRANSPORTATION"),
    ] {
        if let Some(val) = doc.meta.extra_params.get(cn_key)
            && !val.trim().is_empty()
        {
            contrast.insert(en_key.to_string(), val.trim().to_string());
        }
    }
    // 技术特性表：统一经 typed accessor 导出 GHPV 原生英文键，
    // 兼容「只有旧中文键」「只有 GHPV 英文键」「已录入类型化字段」三种来源
    for &key in TechSpecKey::ALL {
        if let Some(en_key) = key.ghpv_key()
            && let Some(value) = doc.meta.tech_spec_value_text(key)
            && !value.is_empty()
        {
            contrast.insert(en_key.to_string(), value);
        }
    }
    if doc.meta.insulation_thickness_mm().is_some_and(|v| v > 0.0) {
        contrast.insert("InsulationLayerA".to_string(), "1".to_string());
    }
    for (gh_key, val) in [
        (
            "mtplatenameA",
            doc.meta.material_preset.shell_plate.as_str(),
        ),
        ("mtpipenameA", doc.meta.material_preset.nozzle_pipe.as_str()),
        (
            "mtforgingnameA",
            doc.meta.material_preset.flange_forging.as_str(),
        ),
        (
            "mtstudnameA",
            doc.meta.material_preset.fastener_bolt.as_str(),
        ),
        ("mtgasketnameA", doc.meta.material_preset.gasket.as_str()),
        (
            "mtstructureplatenameA",
            doc.meta.material_preset.support_steel.as_str(),
        ),
        (
            "mtTube_Name",
            doc.meta.material_preset.internal_part.as_str(),
        ),
    ] {
        if !val.trim().is_empty() {
            contrast.insert(gh_key.to_string(), val.trim().to_string());
        }
    }

    if doc.lining != pv_model::LiningSpec::default()
        && let Ok(lining_json) = serde_json::to_string(&doc.lining)
    {
        user_def.insert(
            "PV_LINING_JSON".to_string(),
            serde_json::Value::String(lining_json),
        );
    }
    (contrast, user_def)
}

/// 将 `PvDocument` 转换为高惠 V2.1 原生兼容 `GhpvDocumentRoot`
fn convert_pvdoc_to_ghpv(doc: &PvDocument) -> GhpvDocumentRoot {
    let (contrast, root_user_def) = build_root_contrast_and_user_def(doc);
    let ghv_meta = |key: &str| -> Option<String> {
        doc.meta
            .extra_params
            .get(key)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };

    let mut ap_nodes = Vec::with_capacity(doc.assemblies.len());
    for (ap_idx, ap) in doc.assemblies.iter().enumerate() {
        let is_vertical = matches!(ap.orientation, Orientation::Vertical);
        let (dir_arr, x_dir_arr) = ap.ghpv_ax3_vectors();
        let (ap_x, ap_y, ap_z) = ap.world_axes();
        let dir = GhpvPoint3::xyz(dir_arr[0], dir_arr[1], dir_arr[2]);
        let x_dir = GhpvPoint3::xyz(x_dir_arr[0], x_dir_arr[1], x_dir_arr[2]);

        // 高惠标准切线对齐：当首件为反向外凸封头且接续第2件无裙座嵌套/跳变时，装配点原点置于切线处
        let tangent_shift = if ap.main_chain.len() >= 2
            && matches!(
                ap.main_chain[0].kind,
                MainComponentKind::EllipticalHead { flipped: true, .. }
                    | MainComponentKind::SphericalDishedHead { flipped: true, .. }
            )
            && !pv_model::is_skirt_nested_bottom_head(Some(&ap.main_chain[0]), &ap.main_chain[1])
            && doc
                .get_main_placement(ap.main_chain[1].id)
                .axial_gap_mm
                .abs()
                < 1.0
        {
            ap.main_chain[0].kind.axial_advance_mm()
        } else {
            0.0
        };
        let ap_export_origin = [
            ap.origin_mm[0] + ap_z[0] * tangent_shift,
            ap.origin_mm[1] + ap_z[1] * tangent_shift,
            ap.origin_mm[2] + ap_z[2] * tangent_shift,
        ];

        let ap_name = if ap.name.contains('立') || ap.name.contains('卧') {
            ap.name.clone()
        } else {
            let orient_ch = if is_vertical { '立' } else { '卧' };
            format!(
                "{} (X:{:.0} Y:{:.0} Z:{:.0} {orient_ch})",
                ap.name, ap_export_origin[0], ap_export_origin[1], ap_export_origin[2]
            )
        };

        let mut axial_cursor = 0.0_f64;
        let mut chain_nodes = Vec::with_capacity(ap.main_chain.len());
        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
            let prev = mc_idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested_in_skirt = pv_model::is_skirt_nested_bottom_head(prev, mc);
            let adv = mc.kind.axial_advance_mm();
            let mp = doc.get_main_placement(mc.id);

            let phys_seg_w = if nested_in_skirt {
                axial_cursor - adv
            } else {
                axial_cursor + mp.axial_gap_mm
            };
            if !nested_in_skirt {
                axial_cursor = phys_seg_w + adv;
            }
            let exported_seg_w = if mc_idx == 0 && tangent_shift > 0.0 {
                tangent_shift
            } else {
                phys_seg_w
            };
            let loc = GhpvPoint3::xyz(
                ap.origin_mm[0]
                    + ap_x[0] * mp.radial_offset_mm[0]
                    + ap_y[0] * mp.radial_offset_mm[1]
                    + ap_z[0] * exported_seg_w,
                ap.origin_mm[1]
                    + ap_x[1] * mp.radial_offset_mm[0]
                    + ap_y[1] * mp.radial_offset_mm[1]
                    + ap_z[1] * exported_seg_w,
                ap.origin_mm[2]
                    + ap_x[2] * mp.radial_offset_mm[0]
                    + ap_y[2] * mp.radial_offset_mm[1]
                    + ap_z[2] * exported_seg_w,
            );

            let parent_radius_mm = Some(mc.kind.end_diameter_mm() * 0.5);
            let is_parent_head = matches!(
                mc.kind,
                MainComponentKind::EllipticalHead { .. }
                    | MainComponentKind::SphericalDishedHead { .. }
                    | MainComponentKind::FlatCover { .. }
                    | MainComponentKind::TankRoof { .. }
            );
            let mc_std = doc.effective_standard(mc.id);
            let main_node_id = format!("node-main-{}", mc.id);
            // 立式容器在导出首件朝下凸封头时将装配点 ax3_Loc 移至切线零点（ap_export_origin = ap.origin_mm + adv0），
            // 故各自父主件在高惠切线坐标系中的 Z 标高即为 phys_seg_w - tangent_shift
            let parent_world_w = if is_vertical {
                phys_seg_w - tangent_shift
            } else {
                0.0
            };

            let mut sub_nodes = Vec::with_capacity(1 + mc.attachments.len());
            sub_nodes.push(build_ghpv_main_subnode(
                doc,
                mc,
                main_node_id.clone(),
                loc,
                dir,
                x_dir,
                &mc_std,
            ));
            for att in &mc.attachments {
                let att_std = doc.effective_standard(att.id);
                sub_nodes.push(build_ghpv_attachment_node(
                    doc,
                    att,
                    &main_node_id,
                    parent_world_w,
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
                part_key: Some(String::new()),
                part_guid: Some(String::new()),
                module_id: Some(String::new()),
                has_shape: Some(false),
                is_visible: Some(mc.visual.visible),
                build_state: Some(1),
                provider_state: Some(0),
                shape_slot: Some(-1),
                additional_data: Some(HashMap::new()),
                contrast: Some(HashMap::new()),
                user_def_data: Some(HashMap::new()),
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
            part_key: Some(String::new()),
            part_guid: Some(String::new()),
            module_id: Some(String::new()),
            has_shape: Some(false),
            is_visible: Some(true),
            build_state: Some(0),
            provider_state: Some(1),
            shape_slot: Some(-1),
            ax3_loc: Some(GhpvPoint3::xyz(
                ap_export_origin[0],
                ap_export_origin[1],
                ap_export_origin[2],
            )),
            ax3_dir: Some(dir),
            ax3_x_dir: Some(x_dir),
            additional_data: Some(HashMap::new()),
            contrast: Some(HashMap::new()),
            user_def_data: Some(HashMap::new()),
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
            app_version: ghv_meta("GHPV.appVersion").or_else(|| Some("2.1.0".to_string())),
            created_by: ghv_meta("GHPV.createdBy").or_else(|| Some("GHPV v2.1".to_string())),
            format_version: Some("2.0".to_string()),
            created: ghv_meta("GHPV.created"),
            modified: ghv_meta("GHPV.modified"),
        }),
        root: Some(GhpvNode {
            id: Some("root".to_string()),
            name: Some("GHPV Document".to_string()),
            part_type: Some(1000),
            kind: Some(0),
            part_key: Some(String::new()),
            part_guid: Some(String::new()),
            module_id: Some(String::new()),
            has_shape: Some(false),
            is_visible: Some(true),
            build_state: Some(1),
            provider_state: Some(0),
            shape_slot: Some(-1),
            contrast: Some(contrast),
            user_def_data: Some(root_user_def),
            children: Some(ap_nodes),
            ..GhpvNode::default()
        }),
    }
}
