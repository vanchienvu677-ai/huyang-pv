//! GHPV V2.1 原生工程文件（`.ghpv` 复合归档包）解析与导入转换器
//!
//! `.ghpv` 文件结构：
//! - `document.json`: 压力容器装配树与全部工艺几何属性（JSON 文本）
//! - `geometry/document.brepbin`: Open CASCADE V4 二进制 B-Rep 复合实体流（`GHPVGB01`）
//! - `preview/viewport.png`: 3D 视口渲染缩略图（PNG 二进制）
//!
//! 严格遵循架构红线：全线零 `unsafe`、`unwrap`、`expect`、`panic`、`todo!`

use crate::error::StorageError;
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, LiningSpec, MainComponent, MainComponentKind,
    MfgStatus, NodeId, Orientation, PartVisual, ProjectMeta, PvDocument, TubeBundleKind,
    TubeLayoutPattern, WorkMode,
};
use serde::Deserialize;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::Path;
use zip::ZipArchive;

/// 中间结构：反序列化 GHPV 的 `document.json`
#[derive(Debug, Clone, Deserialize)]
struct GhpvDocumentRoot {
    #[allow(dead_code)]
    header: Option<GhpvHeader>,
    root: Option<GhpvNode>,
}

#[derive(Debug, Clone, Deserialize)]
struct GhpvHeader {
    #[allow(dead_code)]
    #[serde(rename = "appVersion")]
    app_version: Option<String>,
    #[allow(dead_code)]
    #[serde(rename = "createdBy")]
    created_by: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct GhpvNode {
    name: Option<String>,
    #[serde(rename = "partType")]
    part_type: Option<u32>,
    kind: Option<u32>,
    #[serde(rename = "additionalData")]
    additional_data: Option<HashMap<String, GhpvProperty>>,
    #[allow(dead_code)]
    #[serde(rename = "customData")]
    custom_data: Option<HashMap<String, String>>,
    color: Option<GhpvColor>,
    children: Option<Vec<GhpvNode>>,
}

#[derive(Debug, Clone, Deserialize)]
struct GhpvProperty {
    name: Option<String>,
    value: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
struct GhpvColor {
    r: u8,
    g: u8,
    b: u8,
    a: u8,
}

/// 辅助函数：从属性表中提取浮点数值
fn extract_f64(props: &HashMap<String, GhpvProperty>, key: &str) -> Option<f64> {
    props
        .get(key)
        .and_then(|p| p.value.as_deref())
        .and_then(|v| v.trim().parse::<f64>().ok())
}

/// 辅助函数：按中文标签或英文属性名提取浮点数值
fn extract_f64_by_label_or_key(
    props: &HashMap<String, GhpvProperty>,
    key: &str,
    label: &str,
) -> Option<f64> {
    if let Some(val) = extract_f64(props, key) {
        return Some(val);
    }
    for p in props.values() {
        if p.name.as_deref() == Some(label)
            && let Some(val) = p.value.as_deref().and_then(|v| v.trim().parse::<f64>().ok())
        {
            return Some(val);
        }
    }
    None
}

/// 辅助函数：从属性表中提取字符串值
fn extract_str(props: &HashMap<String, GhpvProperty>, key: &str) -> Option<String> {
    props
        .get(key)
        .and_then(|p| p.value.clone())
        .filter(|s| !s.trim().is_empty())
}

/// 辅助函数：按中文标签或英文属性名提取字符串
fn extract_str_by_label_or_key(
    props: &HashMap<String, GhpvProperty>,
    key: &str,
    label: &str,
) -> Option<String> {
    if let Some(s) = extract_str(props, key) {
        return Some(s);
    }
    for p in props.values() {
        if p.name.as_deref() == Some(label)
            && let Some(val) = p.value.clone()
            && !val.trim().is_empty()
        {
            return Some(val);
        }
    }
    None
}

/// 判断给定文件路径是否具备 `.ghpv` 后缀
#[must_use]
pub fn is_ghpv_file(path: impl AsRef<Path>) -> bool {
    path.as_ref()
        .extension()
        .and_then(|ext| ext.to_str())
        .map(|s| s.eq_ignore_ascii_case("ghpv"))
        .unwrap_or(false)
}

/// 从磁盘路径直接加载 `.ghpv` 归档包并转换为 `PvDocument`
pub fn load_ghpv(path: impl AsRef<Path>) -> Result<PvDocument, StorageError> {
    let (doc, _) = load_ghpv_with_preview(path)?;
    Ok(doc)
}

/// 从磁盘路径加载 `.ghpv` 归档包，同时返回内嵌视口缩略图（若存在）
pub fn load_ghpv_with_preview(
    path: impl AsRef<Path>,
) -> Result<(PvDocument, Option<Vec<u8>>), StorageError> {
    let target = path.as_ref();
    if !target.exists() {
        return Err(StorageError::NotFound(target.display().to_string()));
    }
    let file = File::open(target)
        .map_err(|e| StorageError::Io(format!("打开 .ghpv 文件失败 {}: {e}", target.display())))?;
    let reader = BufReader::new(file);

    let default_title = target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("GHPV_Document")
        .to_string();

    parse_ghpv_archive(reader, &default_title)
}

/// 从内存字节切片中解析 `.ghpv` 归档包
pub fn parse_ghpv_bytes(
    data: &[u8],
    default_title: &str,
) -> Result<(PvDocument, Option<Vec<u8>>), StorageError> {
    let cursor = Cursor::new(data);
    parse_ghpv_archive(cursor, default_title)
}

/// 核心解析流程：解开 ZIP 归档包并转换为 `PvDocument`
pub fn parse_ghpv_archive<R: Read + Seek>(
    reader: R,
    default_title: &str,
) -> Result<(PvDocument, Option<Vec<u8>>), StorageError> {
    let mut zip = ZipArchive::new(reader)
        .map_err(|e| StorageError::Ghpv(format!("无法以 ZIP 格式解压 .ghpv 文件: {e}")))?;

    // 1. 读取 document.json
    let json_str = {
        let mut doc_file = zip
            .by_name("document.json")
            .map_err(|e| StorageError::Ghpv(format!("归档包中未找到 document.json: {e}")))?;

        let mut buf = String::new();
        doc_file
            .read_to_string(&mut buf)
            .map_err(|e| StorageError::Io(format!("读取 document.json 失败: {e}")))?;
        buf
    };

    // 2. 尝试提取 preview/viewport.png
    let preview_bytes = if let Ok(mut prev_file) = zip.by_name("preview/viewport.png") {
        let mut buf = Vec::new();
        if prev_file.read_to_end(&mut buf).is_ok() {
            Some(buf)
        } else {
            None
        }
    } else {
        None
    };

    // 3. 反序列化 document.json
    let ghpv_root: GhpvDocumentRoot = serde_json::from_str(&json_str)
        .map_err(|e| StorageError::Deserialize(format!("反序列化 GHPV document.json 失败: {e}")))?;

    let doc = convert_ghpv_to_pvdoc(ghpv_root, default_title)?;
    Ok((doc, preview_bytes))
}

/// 将反序列化后的 GHPV 节点树转译为标准 `PvDocument`
fn convert_ghpv_to_pvdoc(
    root_json: GhpvDocumentRoot,
    default_title: &str,
) -> Result<PvDocument, StorageError> {
    let root_node = root_json
        .root
        .ok_or_else(|| StorageError::Ghpv("GHPV 文档缺少根节点 root".into()))?;

    let mut next_id: NodeId = 1;
    let mut alloc_id = || {
        let cur = next_id;
        next_id += 1;
        cur
    };

    // 提取设备位号
    let equipment_tag = if default_title.to_lowercase().ends_with(".ghpv") {
        default_title[..default_title.len() - 5].to_string()
    } else {
        default_title.to_string()
    };

    let mut meta = ProjectMeta::default();
    meta.equipment_tag = equipment_tag.clone();
    meta.equipment_name = format!("{equipment_tag} 管壳式换热器");
    meta.equipment_type = "GB固定管板换热器".to_string();

    let mut assemblies = Vec::new();

    // 根节点下的直接子节点通常为装配点（如 `装配点1(X:0 Y:0 Z:0 卧)`）
    let children = root_node.children.unwrap_or_default();
    for ap_node in children {
        if ap_node.part_type == Some(1000) && ap_node.kind == Some(0) {
            let ap_name = ap_node.name.unwrap_or_else(|| "装配点1".to_string());
            let orientation = if ap_name.contains('立') {
                Orientation::Vertical
            } else {
                Orientation::Horizontal
            };

            let mut main_chain = Vec::new();
            let sub_nodes = ap_node.children.unwrap_or_default();

            for comp_chain_node in sub_nodes {
                // comp_chain_node (partType=1000, kind=1) 下挂主构件 (kind=2) 与附属件 (kind=3)
                if let Some(main_comp) = convert_component_node(&comp_chain_node, &mut alloc_id) {
                    main_chain.push(main_comp);
                }
            }

            assemblies.push(AssemblyPoint {
                id: alloc_id(),
                name: ap_name,
                origin_mm: [0.0, 0.0, 0.0],
                orientation,
                main_chain,
            });
        }
    }

    // 若无明确装配点，回退为单装配点承载
    if assemblies.is_empty() {
        assemblies.push(AssemblyPoint {
            id: alloc_id(),
            name: "装配点1(X:0 Y:0 Z:0 卧)".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Horizontal,
            main_chain: Vec::new(),
        });
    }

    // 根据主构件更新设计压力与总容积
    for ap in &assemblies {
        for mc in &ap.main_chain {
            if let MainComponentKind::EquipmentFlange { pn_mpa, .. } = mc.kind
                && pn_mpa > meta.design_pressure_a_mpa
            {
                meta.design_pressure_a_mpa = pn_mpa;
            }
        }
    }

    Ok(PvDocument {
        schema_version: 1,
        title: format!("{equipment_tag}.pvdoc"),
        dirty: false,
        work_mode: WorkMode::Design,
        meta,
        lining: LiningSpec::default(),
        assemblies,
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: next_id,
    })
}

/// 将构件链节点（kind=1）下的主要部件（kind=2）与附属部件（kind=3）整合为 `MainComponent`
fn convert_component_node<F: FnMut() -> NodeId>(
    chain_node: &GhpvNode,
    alloc_id: &mut F,
) -> Option<MainComponent> {
    let chain_name = chain_node.name.clone().unwrap_or_default();
    let children = chain_node.children.as_deref().unwrap_or_default();

    // 寻找主构件节点（kind == 2）
    let main_sub = children.iter().find(|n| n.kind == Some(2));
    let main_sub_node = main_sub?;

    let part_type = main_sub_node.part_type.unwrap_or(1000);
    let props = main_sub_node.additional_data.clone().unwrap_or_default();

    // 提取材质（优先从主构件提取，次选子构件或默认 Q345R）
    let material = extract_str_by_label_or_key(&props, "Material", "材料")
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

    let density_kg_m3 =
        extract_f64_by_label_or_key(&props, "MaterialDensity", "材料密度").map_or(7850.0, |d| {
            if d < 50.0 { d * 1000.0 } else { d }
        });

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
        // 1070: 筒体 (Cylinder)
        1070 => {
            let inner_diameter_mm =
                extract_f64_by_label_or_key(&props, "f_shelldiameter", "筒体直径(mm)")
                    .unwrap_or(1000.0);
            let thickness_mm =
                extract_f64_by_label_or_key(&props, "g_shellthickness", "筒体厚度(mm)")
                    .unwrap_or(16.0);
            let length_mm = extract_f64_by_label_or_key(&props, "h_shelllength", "筒体长度(mm)")
                .unwrap_or(1000.0);
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            }
        }
        // 1010: 锥壳 (Cone)
        1010 => {
            let d1_mm =
                extract_f64_by_label_or_key(&props, "i_cone_d_", "小端内径").unwrap_or(500.0);
            let d2_mm =
                extract_f64_by_label_or_key(&props, "j_cone_D", "大端内径").unwrap_or(1000.0);
            let thickness_mm =
                extract_f64_by_label_or_key(&props, "k_cone_t", "厚度").unwrap_or(16.0);
            let length_mm =
                extract_f64_by_label_or_key(&props, "l_cone_H", "锥体总长").unwrap_or(800.0);
            MainComponentKind::Cone {
                d1_mm,
                d2_mm,
                thickness_mm,
                length_mm,
            }
        }
        // 1040: 设备法兰 (EquipmentFlange)
        1040 => {
            let inner_diameter_mm =
                extract_f64_by_label_or_key(&props, "p_Bdflid", "法兰内径").unwrap_or(600.0);
            let outer_diameter_mm =
                extract_f64_by_label_or_key(&props, "q_Bdflod", "法兰外径").unwrap_or(900.0);
            let height_mm = extract_f64_by_label_or_key(&props, "s_TotalHeight", "法兰总高")
                .or_else(|| extract_f64_by_label_or_key(&props, "o_Bdflthk", "法兰盘厚度"))
                .unwrap_or(120.0);
            let pn_mpa = extract_f64_by_label_or_key(&props, "j_Bdflstdpn", "公称压力").map_or(
                2.5,
                |p| {
                    if p >= 100.0 {
                        p * 0.006_895 // 300 磅级折算约为 2.0~4.0 MPa
                    } else {
                        p
                    }
                },
            );
            let facing = extract_str_by_label_or_key(&props, "n_Bdflfacetype", "法兰密封面")
                .unwrap_or_else(|| "RF".to_string());
            MainComponentKind::EquipmentFlange {
                inner_diameter_mm,
                outer_diameter_mm,
                height_mm,
                bolt_count: 24,
                facing,
                pn_mpa,
            }
        }
        // 1050: 垫片 (Gasket)
        1050 => {
            let inner_diameter_mm =
                extract_f64_by_label_or_key(&props, "h_GasketDN", "垫片公称直径").unwrap_or(600.0);
            let outer_diameter_mm = inner_diameter_mm + 60.0;
            MainComponentKind::Gasket {
                inner_diameter_mm,
                outer_diameter_mm,
                thickness_mm: 3.0,
            }
        }
        // 1090: 固定管板 (Tubesheet)
        1090 => {
            let (od, thk) = main_sub_node
                .children
                .as_deref()
                .unwrap_or_default()
                .iter()
                .find_map(|sub| {
                    sub.additional_data.as_ref().map(|p| {
                        let od = extract_f64(p, "k_").unwrap_or(1330.0);
                        let thk = extract_f64(p, "j_").unwrap_or(96.0);
                        (od, thk)
                    })
                })
                .unwrap_or((1200.0, 90.0));

            MainComponentKind::Tubesheet {
                outer_diameter_mm: od,
                thickness_mm: thk,
                tube_od_mm: 19.05,
                tube_pitch_mm: 25.0,
                hole_count: 1458,
            }
        }
        // 1020 / 1030: 封头 (EllipticalHead)
        1020 | 1030 => {
            let inner_diameter_mm =
                extract_f64_by_label_or_key(&props, "inner_dia", "封头直径").unwrap_or(1000.0);
            let thickness_mm =
                extract_f64_by_label_or_key(&props, "thk", "封头厚度").unwrap_or(16.0);
            MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                thickness_mm,
                blank_thickness_mm: thickness_mm + 2.0,
                min_formed_thickness_mm: thickness_mm - 2.0,
                straight_flange_mm: 40.0,
                flipped: false,
                standard: "GB/T 25198-2023".to_string(),
            }
        }
        _ => MainComponentKind::Cylinder {
            inner_diameter_mm: 1000.0,
            thickness_mm: 14.0,
            length_mm: 500.0,
        },
    };

    // 收集挂载在当前主构件链上的全部附属构件 (kind == 3)
    let mut attachments = Vec::new();
    for sub in children {
        if sub.kind == Some(3)
            && let Some(att) = convert_attachment_node(sub, alloc_id)
        {
            attachments.push(att);
        }
    }

    Some(MainComponent {
        id: alloc_id(),
        name: chain_name,
        material,
        density_kg_m3,
        kind,
        visual,
        mfg: MfgStatus::default(),
        attachments,
    })
}

/// 将附属件节点（kind=3）转换为 `Attachment`
fn convert_attachment_node<F: FnMut() -> NodeId>(
    node: &GhpvNode,
    alloc_id: &mut F,
) -> Option<Attachment> {
    let name = node.name.clone().unwrap_or_default();
    let part_type = node.part_type.unwrap_or(3030);
    let props = node.additional_data.clone().unwrap_or_default();

    let material = extract_str_by_label_or_key(&props, "Material", "材料")
        .unwrap_or_else(|| "16MnⅡ".to_string());

    let visual = PartVisual::rgb(230, 207, 46);

    let kind = match part_type {
        // 3030: 工艺接管/人孔 (Nozzle)
        3030 => {
            let dn_mm = extract_f64_by_label_or_key(&props, "dn", "DN").unwrap_or(50.0);
            let pn_mpa = extract_f64_by_label_or_key(&props, "pn", "PN").map_or(2.5, |p| {
                if p >= 100.0 { p * 0.006_895 } else { p }
            });
            let angle_deg =
                extract_f64_by_label_or_key(&props, "alf", "管口方位").unwrap_or(0.0);
            let projection_mm =
                extract_f64_by_label_or_key(&props, "L1", "外伸长度L1").unwrap_or(300.0);
            let is_manhole = name.starts_with('M')
                || name.contains("人孔")
                || props
                    .get("is_manholes")
                    .and_then(|p| p.value.as_deref())
                    .map(|v| v == "1")
                    .unwrap_or(false);

            AttachmentKind::Nozzle {
                dn_mm,
                projection_mm,
                wall_thickness_mm: 6.0,
                axial_offset_mm: 150.0,
                angle_deg,
                has_repad: false,
                pn_mpa,
                is_manhole,
            }
        }
        // 3050: 鞍式支座 (Saddle)
        3050 => {
            let width_mm =
                extract_f64_by_label_or_key(&props, "j_BaseplateWidth", "底板宽度")
                    .unwrap_or(220.0);
            let axial_offset_mm =
                extract_f64_by_label_or_key(&props, "p_SaddleLoc", "鞍座定位尺寸")
                    .unwrap_or(600.0);
            AttachmentKind::Saddle {
                axial_offset_mm,
                center_height_mm: 1100.0,
                wrap_angle_deg: 120.0,
                width_mm,
            }
        }
        // 3140: 换热管束/管排 (TubeBundle)
        3140 => {
            let tube_sub = node
                .children
                .as_deref()
                .unwrap_or_default()
                .iter()
                .find(|sub| sub.name.as_deref() == Some("换热管"));
            let tube_props = tube_sub.and_then(|s| s.additional_data.as_ref());

            let tube_od_mm = tube_props
                .and_then(|p| extract_f64_by_label_or_key(p, "f_TubeOd", "换热管直径"))
                .unwrap_or(19.05);
            let length_mm = tube_props
                .and_then(|p| extract_f64_by_label_or_key(p, "h_TubeLength", "直管长度"))
                .unwrap_or(4877.0);

            AttachmentKind::TubeBundle {
                bundle_kind: TubeBundleKind::FixedTubesheet,
                layout_pattern: TubeLayoutPattern::Triangular30,
                tube_od_mm,
                pitch_mm: 25.0,
                length_mm,
                outer_limit_dia_mm: 1000.0,
                baffle_count: 10,
                baffle_cut_ratio: 0.25,
                tie_rod_count: 12,
                tie_rod_dia_mm: 12.0,
                pass_partition_lanes: 0,
                u_bend_min_radius_mm: 0.0,
                axial_start_mm: 0.0,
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
        },
    };

    Some(Attachment {
        id: alloc_id(),
        name,
        material,
        density_kg_m3: 7850.0,
        kind,
        visual,
        mfg: MfgStatus::default(),
    })
}
