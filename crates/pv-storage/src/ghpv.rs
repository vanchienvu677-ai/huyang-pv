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
    AssemblyPoint, Attachment, AttachmentKind, JacketKind, LegType, LiftingLugKind, LiningSpec,
    MainComponent, MainComponentKind, MfgStatus, NodeId, NozzleFlangeSpec, Orientation, PartVisual,
    ProjectMeta, PvDocument, SphericalHeadKind, TankRoofKind, TubeBundleKind, TubeLayoutPattern,
    WorkMode,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, Cursor, Read, Seek, Write};
use std::path::Path;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

/// 中间结构：序列化 / 反序列化 GHPV 的 `document.json`
#[derive(Debug, Clone, Serialize, Deserialize)]
struct GhpvDocumentRoot {
    #[serde(skip_serializing_if = "Option::is_none")]
    geometry: Option<GhpvGeometryMeta>,
    #[serde(skip_serializing_if = "Option::is_none")]
    header: Option<GhpvHeader>,
    root: Option<GhpvNode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GhpvGeometryMeta {
    #[serde(skip_serializing_if = "Option::is_none")]
    format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    encoding: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    entry: Option<String>,
    #[serde(rename = "meshPolicy", skip_serializing_if = "Option::is_none")]
    mesh_policy: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    sha256: Option<String>,
    #[serde(rename = "shapeCount", skip_serializing_if = "Option::is_none")]
    shape_count: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GhpvHeader {
    #[serde(rename = "appVersion", skip_serializing_if = "Option::is_none")]
    app_version: Option<String>,
    #[serde(rename = "createdBy", skip_serializing_if = "Option::is_none")]
    created_by: Option<String>,
    #[serde(rename = "formatVersion", skip_serializing_if = "Option::is_none")]
    format_version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    created: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    modified: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(untagged)]
enum GhpvPoint3 {
    Map { x: f64, y: f64, z: f64 },
    Array([f64; 3]),
}

impl GhpvPoint3 {
    pub fn to_array(self) -> [f64; 3] {
        match self {
            Self::Map { x, y, z } => [x, y, z],
            Self::Array(arr) => arr,
        }
    }

    const fn xyz(x: f64, y: f64, z: f64) -> Self {
        Self::Map { x, y, z }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct GhpvNode {
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(rename = "partType", skip_serializing_if = "Option::is_none")]
    part_type: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<u32>,
    #[serde(rename = "partKey", skip_serializing_if = "Option::is_none")]
    part_key: Option<String>,
    #[serde(rename = "partGUID", skip_serializing_if = "Option::is_none")]
    part_guid: Option<String>,
    #[serde(rename = "moduleId", skip_serializing_if = "Option::is_none")]
    module_id: Option<String>,
    #[serde(rename = "shapeSlot", skip_serializing_if = "Option::is_none")]
    shape_slot: Option<i64>,
    #[serde(rename = "hasShape", skip_serializing_if = "Option::is_none")]
    has_shape: Option<bool>,
    #[serde(rename = "isVisible", skip_serializing_if = "Option::is_none")]
    is_visible: Option<bool>,
    #[serde(rename = "buildState", skip_serializing_if = "Option::is_none")]
    build_state: Option<i32>,
    #[serde(rename = "providerState", skip_serializing_if = "Option::is_none")]
    provider_state: Option<i32>,
    #[serde(rename = "ax3_Loc", skip_serializing_if = "Option::is_none")]
    ax3_loc: Option<GhpvPoint3>,
    #[serde(rename = "ax3_Dir", skip_serializing_if = "Option::is_none")]
    ax3_dir: Option<GhpvPoint3>,
    #[serde(rename = "ax3_XDir", skip_serializing_if = "Option::is_none")]
    ax3_x_dir: Option<GhpvPoint3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    contrast: Option<HashMap<String, String>>,
    #[serde(rename = "additionalData", skip_serializing_if = "Option::is_none")]
    additional_data: Option<HashMap<String, GhpvProperty>>,
    #[serde(rename = "customData", alias = "userDefData", skip_serializing_if = "Option::is_none")]
    custom_data: Option<HashMap<String, serde_json::Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    color: Option<GhpvColor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    children: Option<Vec<GhpvNode>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GhpvProperty {
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    value: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct GhpvColor {
    r: u8,
    g: u8,
    b: u8,
    a: u8,
}

/// 辅助函数：从装配点名称（如 `装配点2(X:-650 Y:0 Z:5150 卧)`）解析原点坐标
fn parse_ap_origin_from_name(name: &str) -> Option<[f64; 3]> {
    let start = name.find('(').or_else(|| name.find('（'))?;
    let inner = &name[start + 1..];
    let mut coords = [0.0_f64; 3];
    let mut found_any = false;
    for token in inner.split(|c: char| c.is_whitespace() || c == ')' || c == '）' || c == ',') {
        if let Some(rest) = token.strip_prefix("X:").or_else(|| token.strip_prefix("x:")) {
            if let Ok(v) = rest.parse::<f64>() {
                coords[0] = v;
                found_any = true;
            }
        } else if let Some(rest) = token.strip_prefix("Y:").or_else(|| token.strip_prefix("y:")) {
            if let Ok(v) = rest.parse::<f64>() {
                coords[1] = v;
                found_any = true;
            }
        } else if let Some(rest) = token.strip_prefix("Z:").or_else(|| token.strip_prefix("z:"))
            && let Ok(v) = rest.parse::<f64>()
        {
            coords[2] = v;
            found_any = true;
        }
    }
    found_any.then_some(coords)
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

/// 辅助函数：从属性表或 contrast 字典中提取浮点数值（支持多候选键与多中文标签）
fn extract_f64_any(
    props: &HashMap<String, GhpvProperty>,
    contrast: Option<&HashMap<String, String>>,
    keys: &[&str],
    labels: &[&str],
) -> Option<f64> {
    for &k in keys {
        if let Some(val) = extract_f64(props, k) {
            return Some(val);
        }
    }
    for p in props.values() {
        if let Some(name) = p.name.as_deref()
            && labels.contains(&name)
            && let Some(val) = p.value.as_deref().and_then(|v| v.trim().parse::<f64>().ok())
        {
            return Some(val);
        }
    }
    if let Some(c) = contrast {
        for &k in keys {
            if let Some(val) = c.get(k).and_then(|s| s.trim().parse::<f64>().ok()) {
                return Some(val);
            }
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

/// 辅助函数：从属性表或 contrast 字典中提取字符串值（支持多候选键与多中文标签）
fn extract_str_any(
    props: &HashMap<String, GhpvProperty>,
    contrast: Option<&HashMap<String, String>>,
    keys: &[&str],
    labels: &[&str],
) -> Option<String> {
    for &k in keys {
        if let Some(s) = extract_str(props, k) {
            return Some(s);
        }
    }
    for p in props.values() {
        if let Some(name) = p.name.as_deref()
            && labels.contains(&name)
            && let Some(val) = p.value.clone()
            && !val.trim().is_empty()
        {
            return Some(val);
        }
    }
    if let Some(c) = contrast {
        for &k in keys {
            if let Some(val) = c.get(k).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
                return Some(val);
            }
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
        .unwrap_or("Imported_Document")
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
    mut reader: R,
    default_title: &str,
) -> Result<(PvDocument, Option<Vec<u8>>), StorageError> {
    // 提前识别旧版二进制 BINFILE 格式，给出明确提示
    let mut magic = [0u8; 7];
    if reader.read_exact(&mut magic).is_ok() {
        let _ = reader.seek(std::io::SeekFrom::Start(0));
        if &magic == b"BINFILE" {
            return Err(StorageError::Ghpv(
                "该 .ghpv 文件为旧版二进制封装格式（BINFILE），非 V2.0/V2.1 ZIP 工程包，请先转换为新版 ZIP 格式后再打开".into(),
            ));
        }
    } else {
        let _ = reader.seek(std::io::SeekFrom::Start(0));
    }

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
        .map_err(|e| StorageError::Deserialize(format!("反序列化 .ghpv document.json 失败: {e}")))?;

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
        .ok_or_else(|| StorageError::Ghpv(".ghpv 工程包缺少根节点 root".into()))?;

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

    let app_ver = root_json
        .header
        .as_ref()
        .and_then(|h| h.app_version.as_deref())
        .unwrap_or("V2.1");
    let mut meta = ProjectMeta {
        equipment_tag: equipment_tag.clone(),
        equipment_name: equipment_tag.clone(),
        equipment_type: format!("导入工程模型 ({app_ver})"),
        ..Default::default()
    };

    // 解析高惠根节点 contrast 中的完整整机技术特性参数
    if let Some(contrast) = &root_node.contrast {
        let get_nonempty = |k: &str| -> Option<String> {
            contrast
                .get(k)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        let get_f64 = |k: &str| -> Option<f64> {
            get_nonempty(k).and_then(|s| s.parse::<f64>().ok())
        };
        if let Some(v) = get_nonempty("Title") {
            meta.equipment_name = v;
        }
        if let Some(v) = get_nonempty("EquipmentType") {
            meta.equipment_type = v;
        }
        if let Some(v) = get_nonempty("Client") {
            meta.client = v;
        }
        if let Some(v) = get_nonempty("CompanyName") {
            meta.company_name = v;
        }
        if let Some(v) = get_nonempty("DESIGN_CODE") {
            meta.design_code = v;
        }
        if let Some(v) = get_nonempty("DESIGNLIFE") {
            let digits: String = v.chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(years) = digits.parse::<u32>() && years > 0 {
                meta.design_life_years = years;
            }
        }
        if let Some(v) = get_f64("DesignPressureA") {
            meta.design_pressure_a_mpa = v;
        }
        if let Some(v) = get_f64("DesignPressureB") {
            meta.design_pressure_b_mpa = v;
        }
        if let Some(v) = get_f64("DesignTemperatureA") {
            meta.design_temp_a_c = v;
        }
        if let Some(v) = get_f64("DesignTemperatureB") {
            meta.design_temp_b_c = v;
        }
        if let Some(v) = get_f64("CORRALLOWA") {
            meta.corr_allow_a_mm = v;
        }
        if let Some(v) = get_f64("CORRALLOWB") {
            meta.corr_allow_b_mm = v;
        }
        if let Some(v) = get_f64("FLUIDDENSITYA") && v > 0.0 {
            meta.fluid_density_kg_m3 = v;
        }
        if let Some(v) = get_nonempty("FLUIDnameA") {
            meta.medium = v;
        }
        if let Some(v) = get_f64("JOINTEFFA") && (0.5..=1.0).contains(&v) {
            meta.weld_joint_efficiency = v;
        }
        for (k, v) in contrast {
            if k == "PV_LINING_JSON" {
                continue;
            }
            let trimmed = v.trim();
            if !trimmed.is_empty() {
                meta.extra_params.insert(k.clone(), trimmed.to_string());
            }
        }
    }

    let lining = root_node
        .contrast
        .as_ref()
        .and_then(|c| c.get("PV_LINING_JSON"))
        .and_then(|s| serde_json::from_str::<LiningSpec>(s).ok())
        .unwrap_or_default();

    let mut assemblies = Vec::new();

    // 根节点下的直接子节点通常为装配点（如 `装配点1(X:0 Y:0 Z:0 卧)`）
    let children = root_node.children.unwrap_or_default();
    for ap_node in children {
        if ap_node.part_type == Some(1000) && ap_node.kind == Some(0) {
            let ap_name = ap_node.name.unwrap_or_else(|| "装配点1".to_string());
            let orientation = if ap_name.contains('立') {
                Orientation::Vertical
            } else if ap_name.contains('卧') {
                Orientation::Horizontal
            } else if let Some(dir) = ap_node.ax3_dir {
                let arr = dir.to_array();
                if arr[2].abs() > 0.7 {
                    Orientation::Vertical
                } else {
                    Orientation::Horizontal
                }
            } else {
                Orientation::Horizontal
            };
            let origin_mm = ap_node
                .ax3_loc
                .map(GhpvPoint3::to_array)
                .or_else(|| parse_ap_origin_from_name(&ap_name))
                .unwrap_or([0.0, 0.0, 0.0]);

            let mut main_chain = Vec::new();
            let sub_nodes = ap_node.children.unwrap_or_default();
            let total_subs = sub_nodes.len();

            for (idx, comp_chain_node) in sub_nodes.iter().enumerate() {
                // comp_chain_node (partType=1000, kind=1) 下挂主构件 (kind=2) 与附属件 (kind=3)
                if let Some(main_comp) =
                    convert_component_node(comp_chain_node, idx, total_subs, &mut alloc_id)
                {
                    main_chain.push(main_comp);
                }
            }

            assemblies.push(AssemblyPoint {
                id: alloc_id(),
                name: ap_name,
                origin_mm,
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

    let mut doc = PvDocument {
        schema_version: 1,
        title: format!("{equipment_tag}.pvdoc"),
        dirty: false,
        work_mode: WorkMode::Design,
        meta,
        lining,
        assemblies,
        notes: Vec::new(),
        checkpoints: Vec::new(),
        next_node_id: next_id,
    };

    // 保留高惠 additionalData 的只读工程统计快照，便于快速汇总和前后重量核对
    for ap in &doc.assemblies.clone() {
        for mc in &ap.main_chain {
            let mut snap = pv_model::ComponentComputedSnapshot::default();
            let mut has_any = false;
            for seg in mc.mfg.remark.split('|') {
                let s = seg.trim();
                if let Some(v) = s.strip_prefix("重量=").and_then(|x| x.trim_end_matches("kg").trim().parse::<f64>().ok()) {
                    snap.weight_kg = v;
                    has_any = true;
                }
            }
            if has_any {
                doc.set_computed_snapshot(mc.id, &snap);
            }
        }
    }

    Ok(doc)
}

/// 将构件链节点（kind=1）下的主要部件（kind=2）与附属部件（kind=3）整合为 `MainComponent`
fn convert_component_node<F: FnMut() -> NodeId>(
    chain_node: &GhpvNode,
    idx: usize,
    total: usize,
    alloc_id: &mut F,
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
    let material = extract_str_any(&props, contrast, &["Material", "material"], &["材料", "材质"])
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
        extract_f64_any(&props, contrast, &["MaterialDensity", "density"], &["材料密度", "密度"])
            .map_or(7850.0, |d| {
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

            let pv_kind = extract_str_any(&props, contrast, &["pv_kind"], &["构件类型"]);
            if pv_kind.as_deref() == Some("ExpansionJoint") {
                let wave_count = extract_f64_any(&props, contrast, &["wave_count"], &["波数"])
                    .map_or(3u32, |v| (v.round() as u32).clamp(1, 20));
                let wave_height_mm = extract_f64_any(&props, contrast, &["wave_height_mm"], &["波高"])
                    .unwrap_or(40.0);
                let wave_pitch_mm = extract_f64_any(&props, contrast, &["wave_pitch_mm"], &["波距"])
                    .unwrap_or(60.0);
                let ply_count = extract_f64_any(&props, contrast, &["ply_count"], &["层数"])
                    .map_or(1u32, |v| (v.round() as u32).clamp(1, 8));
                let standard = extract_str_any(&props, contrast, &["stand", "standard"], &["执行标准"])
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
        // 1170: 储罐罐底 (TankBottom)
        1170 => {
            let diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["ID", "diameter", "dia"],
                &["储罐内径", "内径"],
            )
            .unwrap_or(3000.0);
            let plate_thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["thk", "thickness"],
                &["厚度", "壁厚"],
            )
            .unwrap_or(8.0);
            MainComponentKind::TankBottom {
                diameter_mm,
                plate_thickness_mm,
                annular_ring_thickness_mm: plate_thickness_mm + 2.0,
                slope_ratio: 0.015,
            }
        }
        // 1180: 储罐罐壁 (Cylinder)
        1180 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["ID", "inner_dia"],
                &["储罐内径", "内径"],
            )
            .unwrap_or(3000.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["thkList", "thk", "thickness"],
                &["厚度", "壁厚"],
            )
            .unwrap_or(10.0);
            let length_mm = extract_f64_any(
                &props,
                contrast,
                &["Height", "length", "H"],
                &["总高(mm)", "高度", "总高"],
            )
            .unwrap_or(4000.0);
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            }
        }
        // 1190: 储罐罐顶 (TankRoof)
        1190 => {
            let diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["ID", "inner_dia"],
                &["储罐内径", "内径"],
            )
            .unwrap_or(3000.0);
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["thk", "thickness"],
                &["厚度", "壁厚"],
            )
            .unwrap_or(6.0);
            let rise_height_mm = extract_f64_any(
                &props,
                contrast,
                &["Height", "rise"],
                &["拱高", "高度"],
            )
            .unwrap_or(diameter_mm * 0.15);
            MainComponentKind::TankRoof {
                diameter_mm,
                thickness_mm,
                roof_kind: TankRoofKind::Dome,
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
                &["h_topID", "top_id"],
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
            let overlap_bottom_head = extract_str_any(
                &props,
                contrast,
                &["overlap_bottom_head"],
                &["搭接下封头"],
            )
            .is_none_or(|v| v != "0" && !v.eq_ignore_ascii_case("false"));
            let base_ring_od_mm = extract_f64_any(
                &props,
                contrast,
                &["base_ring_od_mm", "base_ring_od", "q_basePlateOD", "skirt_baseod"],
                &["基础环外径"],
            )
            .unwrap_or(bottom_diameter_mm + 260.0);
            let base_ring_thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["base_ring_thickness_mm", "base_ring_thk", "r_basePlateTHK", "skirt_detb"],
                &["基础环厚度"],
            )
            .unwrap_or(24.0);
            let anchor_bolt_count = extract_f64_any(
                &props,
                contrast,
                &["anchor_bolt_count", "bolt_count", "n_boltNumber", "skirt_anchorboltquantity"],
                &["地脚螺栓数量"],
            )
            .map_or(16u32, |n| (n.round() as u32).clamp(4, 64));
            let anchor_bolt_circle_mm = extract_f64_any(
                &props,
                contrast,
                &["anchor_bolt_circle_mm", "bolt_circle", "o_BCD", "skirt_basebcd"],
                &["地脚螺栓分布圆"],
            )
            .unwrap_or(bottom_diameter_mm + 160.0);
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
                chair_spec: Default::default(),
            }
        }
        // 1130: 平盖 (FlatCover)
        1130 => {
            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["ia_flatHeadthk", "thk", "thickness"],
                &["平盖厚度", "厚度"],
            )
            .unwrap_or(40.0);
            let outer_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["k_", "od", "outer_dia"],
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
            let cone_overturn = extract_str_any(&props, contrast, &["cone_overturn"], &["锥壳反向"])
                .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
            let (d1_mm, d2_mm) = if cone_overturn {
                (raw_d2_mm, raw_d1_mm)
            } else {
                (raw_d1_mm, raw_d2_mm)
            };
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
                &["p_Bdflid", "bdflid", "inner_dia", "k_Bdflstddn", "bdflstddn"],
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
            let flipped = extract_str_any(&props, contrast, &["flange_overturn"], &["法兰反向"])
                .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));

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
                &["h_GasketDN", "dn"],
                &["垫片公称直径", "公称直径"],
            )
            .unwrap_or(600.0);
            let outer_diameter_mm = inner_diameter_mm + 60.0;
            MainComponentKind::Gasket {
                inner_diameter_mm,
                outer_diameter_mm,
                thickness_mm: 3.0,
            }
        }
        // 1090 / 1100 / 1120: 固定管板 / U形管板 / 焊接管板 (Tubesheet)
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
            MainComponentKind::Tubesheet {
                outer_diameter_mm: direct_od.unwrap_or(sub_od),
                thickness_mm: direct_thk.unwrap_or(sub_thk),
                tube_od_mm: 19.05,
                tube_pitch_mm: 25.0,
                hole_count: 680,
            }
        }
        // 1020 / 1030: 封头 (EllipticalHead / SphericalDishedHead) 或球壳 (SphereShell)
        1020 | 1030 => {
            let inner_diameter_mm = extract_f64_any(
                &props,
                contrast,
                &["head_diameter", "f_HeadDia", "head_dia", "f_shelldiameter", "inner_dia", "Di"],
                &["椭圆封头直径", "封头直径", "封头内径", "筒体直径(mm)", "内径"],
            )
            .unwrap_or(1000.0);

            let thickness_mm = extract_f64_any(
                &props,
                contrast,
                &["head_nominal_thk", "thk", "g_shellthickness", "head_min_thk", "headthkBFforming"],
                &["椭圆名义厚度", "名义厚度", "封头厚度", "厚度", "筒体厚度(mm)", "最小成型厚度", "投料厚度"],
            )
            .unwrap_or(16.0);

            let pv_kind = extract_str_any(&props, contrast, &["pv_kind"], &["构件类型"]);
            if pv_kind.as_deref() == Some("SphereShell") {
                let petal_bands = extract_f64_any(&props, contrast, &["petal_bands"], &["瓜瓣带数"])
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
                .unwrap_or(if inner_diameter_mm <= 2000.0 { 25.0 } else { 40.0 });

                let standard = extract_str_any(
                    &props,
                    contrast,
                    &["ellipstandard", "stand", "standard"],
                    &["封头标准", "执行标准"],
                )
                .unwrap_or_else(|| "GB/T 25198-2023".to_string());

                // 核心：封头朝向（flipped）判别：优先显式 isOverturn / head_flipped，次选质心，最后按装配链位置
                let explicit_flipped = extract_str_any(&props, contrast, &["isOverturn", "head_flipped"], &["封头反向"])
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
                    let head_kind = match extract_str_any(&props, contrast, &["head_kind"], &["封头型式"]).as_deref() {
                        Some("Hemispherical") => SphericalHeadKind::Hemispherical,
                        Some("SphericalCap") => SphericalHeadKind::SphericalCap,
                        _ => SphericalHeadKind::Torispherical,
                    };
                    let crown_radius_mm = extract_f64_any(&props, contrast, &["crown_radius_mm"], &["球面半径"])
                        .unwrap_or(inner_diameter_mm * 0.9);
                    let knuckle_radius_mm = extract_f64_any(&props, contrast, &["knuckle_radius_mm"], &["过渡半径"])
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
                    let blank_thickness_mm = extract_f64_any(
                        &props,
                        contrast,
                        &["headthkBFforming"],
                        &["投料厚度"],
                    )
                    .unwrap_or(thickness_mm + 2.0);

                    let min_formed_thickness_mm = extract_f64_any(
                        &props,
                        contrast,
                        &["head_min_thk"],
                        &["最小成型厚度"],
                    )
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
            let wave_count = extract_f64_any(&props, contrast, &["expan_nb", "h_expan_nb"], &["波数"])
                .map_or(2u32, |v| (v.round() as u32).clamp(1, 20));
            let wave_height_mm = extract_f64_any(&props, contrast, &["expan_h", "i_expan_h"], &["波高"])
                .unwrap_or(80.0);
            let wave_pitch_mm = extract_f64_any(&props, contrast, &["expan_p", "n_expan_p"], &["波距"])
                .unwrap_or(120.0);
            let standard = extract_str_any(&props, contrast, &["expan_standard", "p_expan_standard"], &["执行标准"])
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
            let thickness_mm = extract_f64_any(&props, contrast, &["i_tj", "g_ts", "InnerShellts"], &["夹套壁厚", "壁厚"])
                .unwrap_or(10.0);
            let length_mm = extract_f64_any(&props, contrast, &["ia_Hj", "length"], &["夹套长度", "长度"])
                .unwrap_or(2000.0);
            MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            }
        }
        // 1280: 夹套椭圆封头
        1280 => {
            let inner_diameter_mm = extract_f64_any(&props, contrast, &["Jkehab_dj", "Jkehab_di"], &["夹套封头直径", "封头直径"])
                .unwrap_or(1200.0);
            let thickness_mm = extract_f64_any(&props, contrast, &["Jkehab_detn", "Jkehab_deti", "headthkBFforming"], &["名义厚度", "厚度"])
                .unwrap_or(10.0);
            let straight_flange_mm = extract_f64_any(&props, contrast, &["Jkehab_hj", "Jkehab_hi"], &["直边高度"])
                .unwrap_or(25.0);
            let min_formed_thickness_mm = extract_f64_any(&props, contrast, &["Jkehab_minthk"], &["最小成型厚度"])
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
            let inner_diameter_mm = extract_f64_any(&props, contrast, &["id1", "Tees_d0", "DN", "Tees_dn"], &["公称直径", "内径"])
                .unwrap_or(100.0);
            let thickness_mm = extract_f64_any(&props, contrast, &["thk1", "Tees_t0"], &["壁厚", "厚度"])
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
            let inner_diameter_mm = extract_f64_any(&props, contrast, &["vshell_id"], &["内径"]).unwrap_or(300.0);
            let thickness_mm = extract_f64_any(&props, contrast, &["vshell_thk"], &["厚度"]).unwrap_or(10.0);
            let length_mm = extract_f64_any(&props, contrast, &["vshell_length"], &["长度"]).unwrap_or(200.0);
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
        MainComponentKind::EllipticalHead { .. } | MainComponentKind::SphericalDishedHead { .. }
    );

    // 收集挂载在当前主构件链上的全部附属构件 (kind == 3)
    let mut attachments = Vec::new();
    let mut att_idx = 0;
    for sub in children {
        if sub.kind == Some(3)
            && let Some(att) = convert_attachment_node(
                sub,
                cylinder_len,
                cylinder_radius,
                is_parent_head,
                att_idx,
                alloc_id,
            )
        {
            attachments.push(att);
            att_idx += 1;
        }
    }

    let mfg = MfgStatus {
        remark: format_ghpv_metadata_summary(main_sub_node, &props, part_type),
        ..Default::default()
    };
    Some(MainComponent {
        id: alloc_id(),
        name: chain_name,
        material,
        density_kg_m3,
        kind,
        visual,
        mfg,
        attachments,
    })
}

/// 将附属件节点（kind=3）转换为 `Attachment`
fn convert_attachment_node<F: FnMut() -> NodeId>(
    node: &GhpvNode,
    parent_cylinder_len: Option<f64>,
    parent_radius: Option<f64>,
    is_parent_head: bool,
    att_index: usize,
    alloc_id: &mut F,
) -> Option<Attachment> {
    let name = node.name.clone().unwrap_or_default();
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

            let pn_mpa = extract_f64_any(
                &props,
                contrast,
                &["sso_pn", "pn", "att_gbfl_pn"],
                &["公称压力", "压力等级", "PN"],
            )
            .map_or(1.6, |p| {
                if p >= 100.0 {
                    p * 0.006_895
                } else if p >= 6.0 {
                    p * 0.1
                } else {
                    p
                }
            });

            let angle_deg = extract_f64_any(
                &props,
                contrast,
                &["att_gbfl_alf", "alf", "angle"],
                &["管口方位", "方位角", "角度"],
            )
            .unwrap_or(0.0);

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
                // 高惠原生 .ghpv 的 L1/att_gbfl_outl 为从筒壁起算的接管净外伸，需结合母壳外半径换算为中心轴外伸 H
                if let Some(r) = parent_radius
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

            let is_head_nozzle = is_parent_head
                || extract_str_any(&props, contrast, &["rgNozzleFlangePosition"], &[])
                    .is_some_and(|v| v == "1");

            let direct_axial = if is_head_nozzle {
                extract_f64_any(
                    &props,
                    contrast,
                    &["L2", "elliptical_head_L4", "axial_loc", "axial_offset"],
                    &["轴向定位", "轴向定位L2"],
                )
            } else {
                extract_f64_any(
                    &props,
                    contrast,
                    &["att_gbfl_startl", "L2", "startl", "axial_loc", "axial_offset"],
                    &["安装位置", "轴向定位", "轴向定位L2", "起始距", "筒节基准距"],
                )
                .map(|ax| {
                    if ax < 0.0
                        && let Some(cyl_len) = parent_cylinder_len
                    {
                        (cyl_len + ax).max(0.0)
                    } else {
                        ax
                    }
                })
            };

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

            // 管法兰标准 / 型式 / 密封面 / Class 等级：缺失时回落模型默认值，
            // 保证旧版高惠工程（无法兰字段）导入后仍是合规默认而非空串。
            let mut flange_spec = NozzleFlangeSpec::default();
            if let Some(std) =
                extract_str_any(&props, contrast, &["att_gbfl_std", "sso_gbfl_std"], &["法兰标准"])
                && !std.trim().is_empty()
            {
                flange_spec.standard = std;
            }
            if let Some(ft) = extract_str_any(
                &props,
                contrast,
                &["att_gbfl_type", "sso_gbfl_type"],
                &["法兰型式"],
            ) && !ft.trim().is_empty()
            {
                flange_spec.flange_type = ft;
            }
            if let Some(fc) = extract_str_any(
                &props,
                contrast,
                &["att_gbfl_face", "sso_gbfl_face"],
                &["密封面", "密封面型式"],
            ) && !fc.trim().is_empty()
            {
                flange_spec.facing = fc;
            }
            if let Some(cl) = extract_str_any(
                &props,
                contrast,
                &["att_gbfl_cl", "sso_gbfl_cl"],
                &["Class压力等级"],
            ) {
                flange_spec.class_rating = cl.trim().parse().ok();
            }
            if let Some(fm) = extract_str_any(&props, contrast, &["att_gbfl_fmat"], &["法兰材料"]) {
                flange_spec.flange_material = fm;
            }
            if let Some(rm) = extract_str_any(&props, contrast, &["att_gbfl_rmat"], &["补强圈材料"]) {
                flange_spec.repad_material = rm;
            }
            if let Some(l2) = extract_f64_any(&props, contrast, &["att_gbfl_l2"], &["内伸长度L2"]) {
                flange_spec.internal_projection_mm = l2.max(0.0);
            }
            if let Some(ecc) = extract_f64_any(&props, contrast, &["att_gbfl_ecc"], &["偏心距E"]) {
                flange_spec.eccentricity_mm = ecc;
            }
            flange_spec.has_blind_flange = extract_str_any(&props, contrast, &["att_gbfl_bl"], &["配对法兰盖"])
                .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
            flange_spec.has_elbow = extract_str_any(&props, contrast, &["att_gbfl_elbow"], &["90度弯头"])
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
            .or_else(|| parent_radius.map(|r| r + 200.0))
            .unwrap_or(1100.0);

            let mut spec = pv_model::SaddleDetailSpec::default();
            if let Some(st) = extract_str_any(&props, contrast, &["saddle_type"], &["鞍座型式"]) {
                let parts: Vec<&str> = st.split('-').collect();
                if let Some(first) = parts.first() && !first.trim().is_empty() {
                    spec.saddle_type = first.trim().to_string();
                }
                if let Some(second) = parts.get(1) {
                    spec.is_sliding = second.trim().eq_ignore_ascii_case("S");
                }
            }

            AttachmentKind::Saddle {
                axial_offset_mm,
                center_height_mm,
                wrap_angle_deg,
                width_mm,
                spec,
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
            let tube_contrast = tube_sub.and_then(|s| s.contrast.as_ref());

            let tube_od_mm = tube_props
                .and_then(|p| extract_f64_any(p, tube_contrast, &["f_TubeOd", "od", "tube_od"], &["换热管直径", "管外径"]))
                .unwrap_or(19.05);
            let length_mm = tube_props
                .and_then(|p| extract_f64_any(p, tube_contrast, &["h_TubeLength", "length", "tube_len"], &["直管长度", "管长"]))
                .unwrap_or(4877.0);
            let pitch_mm = tube_props
                .and_then(|p| extract_f64_any(p, tube_contrast, &["pitch", "tube_pitch"], &["管心距"]))
                .unwrap_or(25.0);
            let baffle_count = tube_props
                .and_then(|p| extract_f64_any(p, tube_contrast, &["baffle_count"], &["折流板数"]))
                .map_or(10u32, |v| (v.round() as u32).clamp(0, 200));
            let outer_limit_dia_mm = tube_props
                .and_then(|p| extract_f64_any(p, tube_contrast, &["outer_limit_dia_mm"], &["布管限定圆"]))
                .unwrap_or(1000.0);

            AttachmentKind::TubeBundle {
                bundle_kind: TubeBundleKind::FixedTubesheet,
                layout_pattern: TubeLayoutPattern::Triangular30,
                tube_od_mm,
                pitch_mm,
                length_mm,
                outer_limit_dia_mm,
                baffle_count,
                baffle_cut_ratio: 0.25,
                tie_rod_count: 12,
                tie_rod_dia_mm: 12.0,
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
                &["l_leg_H0", "leg_h", "height"],
                &["支腿高度", "高度"],
            )
            .unwrap_or(1000.0);
            let leg_type = if name.contains('C') || name.contains("槽钢") {
                LegType::TypeC
            } else {
                LegType::TypeA
            };
            let count = extract_f64_any(&props, contrast, &["leg_count", "count"], &["支腿数量"])
                .map_or(4u32, |v| (v.round() as u32).clamp(2, 24));
            let section_size_mm = extract_f64_any(&props, contrast, &["section_size"], &["型材规格"])
                .unwrap_or(114.0);
            let axial_offset_mm = extract_f64_any(&props, contrast, &["axial_offset"], &["轴向位置"])
                .unwrap_or(200.0);
            let start_angle_deg = extract_f64_any(
                &props,
                contrast,
                &["ga_StartAngle", "start_angle"],
                &["起始角度", "角度"],
            )
            .unwrap_or(45.0);
            let has_repad = extract_str_any(&props, contrast, &["has_repad"], &["带垫板"])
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
                &["gb_EarPosition", "axial_loc"],
                &["耳座定位", "安装位置"],
            )
            .unwrap_or(800.0);
            let start_angle_deg = extract_f64_any(
                &props,
                contrast,
                &["ga_StartAngle", "start_angle"],
                &["起始角度", "角度"],
            )
            .unwrap_or(45.0);
            AttachmentKind::SupportLug {
                axial_offset_mm,
                count: 4,
                start_angle_deg,
                slotted_hole: false,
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
                &["i_LiftingWeight", "load_ton"],
                &["单个吊重(吨)", "额定吊重"],
            )
            .unwrap_or(10.0);
            AttachmentKind::LiftingLug {
                lug_kind,
                count: if part_type == 3350 { 1 } else { 2 },
                rated_load_ton,
                axial_offset_mm: 600.0,
                start_angle_deg: 0.0,
                projection_mm: 220.0,
            }
        }
        // 3070: 外压加强圈 (StiffeningRing)
        3070 => {
            let (h, t) = extract_str_any(&props, contrast, &["g_size", "size"], &["规格"])
                .and_then(|s| {
                    let clean = s.trim().trim_start_matches('-').to_lowercase();
                    let mut sp = clean.split(['x', '×', '*']);
                    let a = sp.next()?.trim().parse::<f64>().ok()?;
                    let b = sp.next()?.trim().parse::<f64>().ok()?;
                    Some((a, b))
                })
                .unwrap_or((120.0, 12.0));
            AttachmentKind::StiffeningRing {
                axial_offset_mm: 500.0,
                height_mm: h,
                thickness_mm: t,
                section: Default::default(),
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
        3190 => AttachmentKind::NameplateAndGround {
            axial_offset_mm: 1200.0,
            angle_deg: 0.0,
            insulation_thickness_mm: 60.0,
            has_ground_lug: true,
        },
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
            AttachmentKind::Ladder {
                start_elevation_mm,
                end_elevation_mm,
                angle_deg,
                width_mm,
                is_spiral: name.contains("盘梯"),
                has_safety_cage: end_elevation_mm - start_elevation_mm > 2200.0,
            }
        }
        // 3250 / 3260 / 3520: 立式操作平台 & 卧式容器平台 (Platform)
        3250 | 3260 | 3520 => {
            let is_horizontal_vessel = part_type == 3520;
            let elevation_mm = extract_f64_any(
                &props,
                contrast,
                &["g_startHeight", "f_Distance", "HCP_H", "platform_h"],
                &["平台标高", "标高"],
            )
            .unwrap_or(if is_horizontal_vessel { 700.0 } else { 3000.0 });
            let start_angle_deg = extract_f64_any(
                &props,
                contrast,
                &["ed_angle", "start_angle"],
                &["起始角度", "角度"],
            )
            .unwrap_or(0.0);
            let end_angle = extract_f64_any(
                &props,
                contrast,
                &["eda_endAngle", "end_angle"],
                &["结束角度"],
            )
            .unwrap_or(start_angle_deg + 135.0);
            let sweep_angle_deg = (end_angle - start_angle_deg).rem_euclid(360.0).max(45.0);
            let width_mm = extract_f64_any(
                &props,
                contrast,
                &["i_W", "g_W1", "HCP_dpLength", "width"],
                &["实际宽度", "平台宽", "宽度"],
            )
            .map(|w| if is_horizontal_vessel { w.clamp(600.0, 2200.0) } else { w })
            .unwrap_or(1000.0);
            AttachmentKind::Platform {
                elevation_mm,
                start_angle_deg,
                sweep_angle_deg,
                width_mm,
                guardrail_height_mm: 1050.0,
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
        3320 => AttachmentKind::InsulationSupportRing {
            axial_start_mm: 1000.0,
            ring_count: 3,
            ring_spacing_mm: 2500.0,
            ring_width_mm: 60.0,
            ring_thickness_mm: 6.0,
        },
        // 3390: 外半管盘管/夹套 (ExternalJacketOrCoil)
        3390 => AttachmentKind::ExternalJacketOrCoil {
            jacket_kind: JacketKind::HalfPipeCoil,
            axial_start_mm: 300.0,
            jacket_length_mm: 1800.0,
            gap_or_pipe_dn_mm: 80.0,
            wall_thickness_mm: 5.0,
            coil_pitch_mm: 140.0,
        },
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

/// 将高惠 `.ghpv` 节点 `additionalData`、`customData` 及空间定位信息汇总为结构化字符串，写入 `mfg.remark` 供右侧属性面板逐条展开显示
fn format_ghpv_metadata_summary(
    node: &GhpvNode,
    props: &HashMap<String, GhpvProperty>,
    part_type: u32,
) -> String {
    let mut pairs: Vec<(String, String)> = props
        .iter()
        .filter_map(|(k, p)| {
            let val = p.value.as_deref()?.trim();
            if val.is_empty() {
                return None;
            }
            let label = p
                .name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(k.as_str());
            Some((label.to_string(), val.replace('|', "/")))
        })
        .collect();

    if let Some(custom) = &node.custom_data {
        for (k, v) in custom {
            let str_val = match v {
                serde_json::Value::String(s) => s.trim().to_string(),
                serde_json::Value::Null => String::new(),
                serde_json::Value::Bool(b) => b.to_string(),
                serde_json::Value::Number(n) => n.to_string(),
                other => other.to_string(),
            };
            if !str_val.is_empty() {
                pairs.push((format!("自定义.{k}"), str_val.replace('|', "/")));
            }
        }
    }
    if let Some(loc) = node.ax3_loc {
        let arr = loc.to_array();
        pairs.push((
            "空间坐标(XYZ)".to_string(),
            format!("({:.1}, {:.1}, {:.1})", arr[0], arr[1], arr[2]),
        ));
    }
    if let Some(key) = node.part_key.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        pairs.push(("原始构件键".to_string(), key.to_string()));
    }
    if let Some(slot) = node.shape_slot.filter(|&s| s >= 0) {
        pairs.push(("B-Rep槽位".to_string(), slot.to_string()));
    }

    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    if pairs.is_empty() {
        return format!("[GHPV:{part_type}]");
    }
    let joined = pairs
        .into_iter()
        .map(|(k, v)| format!("{k}:{v}"))
        .collect::<Vec<_>>()
        .join(" | ");
    format!("[GHPV:{part_type}] {joined}")
}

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
    contrast.insert("itemno".to_string(), doc.meta.equipment_tag.clone());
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
    if let Ok(lining_json) = serde_json::to_string(&doc.lining) {
        contrast.insert("PV_LINING_JSON".to_string(), lining_json);
    }

    let mut ap_nodes = Vec::with_capacity(doc.assemblies.len());
    for (ap_idx, ap) in doc.assemblies.iter().enumerate() {
        let is_vertical = matches!(ap.orientation, Orientation::Vertical);
        let dir = if is_vertical {
            GhpvPoint3::xyz(0.0, 0.0, 1.0)
        } else {
            GhpvPoint3::xyz(1.0, 0.0, 0.0)
        };
        let x_dir = if is_vertical {
            GhpvPoint3::xyz(1.0, 0.0, 0.0)
        } else {
            GhpvPoint3::xyz(0.0, 1.0, 0.0)
        };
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
            let loc = if is_vertical {
                GhpvPoint3::xyz(
                    ap.origin_mm[0],
                    ap.origin_mm[1],
                    ap.origin_mm[2] + seg_cursor,
                )
            } else {
                GhpvPoint3::xyz(
                    ap.origin_mm[0] + seg_cursor,
                    ap.origin_mm[1],
                    ap.origin_mm[2],
                )
            };
            if !nested_in_skirt {
                axial_cursor += adv;
            }

            let mut sub_nodes = Vec::with_capacity(1 + mc.attachments.len());
            let parent_radius_mm = Some(mc.kind.end_diameter_mm() * 0.5);
            sub_nodes.push(build_ghpv_main_subnode(mc, loc, dir, x_dir));
            for att in &mc.attachments {
                sub_nodes.push(build_ghpv_attachment_node(
                    att,
                    loc,
                    dir,
                    x_dir,
                    parent_radius_mm,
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
            app_version: Some("2.1.0".to_string()),
            created_by: Some("PVStudio".to_string()),
            format_version: Some("2.0".to_string()),
            created: None,
            modified: None,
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
) -> GhpvNode {
    let mut props = HashMap::new();
    props.insert("Material".to_string(), ghpv_prop("材料", mc.material.clone()));
    props.insert(
        "MaterialDensity".to_string(),
        ghpv_prop("材料密度", format!("{:.3}", mc.density_kg_m3 / 1000.0)),
    );
    props.insert("PartName".to_string(), ghpv_prop("元件名称", mc.name.clone()));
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
            chair_spec: _,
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
            1080
        }
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            ..
        } => {
            props.insert("ID".to_string(), ghpv_prop("储罐内径", format!("{diameter_mm}")));
            props.insert("thk".to_string(), ghpv_prop("厚度", format!("{plate_thickness_mm}")));
            1170
        }
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            rise_height_mm,
            ..
        } => {
            props.insert("ID".to_string(), ghpv_prop("储罐内径", format!("{diameter_mm}")));
            props.insert("thk".to_string(), ghpv_prop("厚度", format!("{thickness_mm}")));
            props.insert("Height".to_string(), ghpv_prop("拱高", format!("{rise_height_mm}")));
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
) -> GhpvNode {
    let mut props = HashMap::new();
    props.insert("Material".to_string(), ghpv_prop("材料", att.material.clone()));
    props.insert(
        "MaterialDensity".to_string(),
        ghpv_prop("材料密度", format!("{:.3}", att.density_kg_m3 / 1000.0)),
    );
    props.insert("PartName".to_string(), ghpv_prop("元件名称", att.name.clone()));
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
            let net_l1 = parent_radius_mm
                .map_or(*projection_mm, |r| (*projection_mm - r).max(100.0));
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
            props.insert("L2".to_string(), ghpv_prop("轴向定位L2", format!("{axial_offset_mm}")));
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
            props.insert("saddle_type".to_string(), ghpv_prop("鞍座型式", format!("{}-{}", spec.saddle_type, if spec.is_sliding { "S" } else { "F" })));
            3050
        }
        AttachmentKind::TubeBundle {
            tube_od_mm,
            pitch_mm,
            length_mm,
            outer_limit_dia_mm,
            baffle_count,
            ..
        } => {
            let mut tube_props = HashMap::new();
            tube_props.insert("f_TubeOd".to_string(), ghpv_prop("换热管直径", format!("{tube_od_mm}")));
            tube_props.insert("h_TubeLength".to_string(), ghpv_prop("直管长度", format!("{length_mm}")));
            tube_props.insert("pitch".to_string(), ghpv_prop("管心距", format!("{pitch_mm}")));
            tube_props.insert("baffle_count".to_string(), ghpv_prop("折流板数", format!("{baffle_count}")));
            tube_props.insert("outer_limit_dia_mm".to_string(), ghpv_prop("布管限定圆", format!("{outer_limit_dia_mm}")));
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
            leg_height_mm,
            count,
            section_size_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
            ..
        } => {
            props.insert("l_leg_H0".to_string(), ghpv_prop("支腿高度", format!("{leg_height_mm}")));
            props.insert("leg_count".to_string(), ghpv_prop("支腿数量", format!("{count}")));
            props.insert("section_size".to_string(), ghpv_prop("型材规格", format!("{section_size_mm}")));
            props.insert("axial_offset".to_string(), ghpv_prop("轴向位置", format!("{axial_offset_mm}")));
            props.insert("ga_StartAngle".to_string(), ghpv_prop("起始角度", format!("{start_angle_deg}")));
            props.insert("has_repad".to_string(), ghpv_prop("带垫板", if *has_repad { "1" } else { "0" }));
            3010
        }
        AttachmentKind::SupportLug {
            axial_offset_mm,
            start_angle_deg,
            count,
            ..
        } => {
            props.insert("gb_EarPosition".to_string(), ghpv_prop("耳座定位", format!("{axial_offset_mm}")));
            props.insert("ga_StartAngle".to_string(), ghpv_prop("起始角度", format!("{start_angle_deg}")));
            props.insert("lug_count".to_string(), ghpv_prop("耳座数量", format!("{count}")));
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
            ..
        } => {
            props.insert("g_startHeight".to_string(), ghpv_prop("起始标高", format!("{start_elevation_mm}")));
            props.insert("h_endHeight".to_string(), ghpv_prop("结束标高", format!("{end_elevation_mm}")));
            props.insert("ed_angle".to_string(), ghpv_prop("起始角度", format!("{angle_deg}")));
            props.insert("width".to_string(), ghpv_prop("梯宽", format!("{width_mm}")));
            3240
        }
        AttachmentKind::Platform {
            elevation_mm,
            start_angle_deg,
            sweep_angle_deg,
            width_mm,
            guardrail_height_mm,
            ..
        } => {
            props.insert("g_startHeight".to_string(), ghpv_prop("平台标高", format!("{elevation_mm}")));
            props.insert("ed_angle".to_string(), ghpv_prop("起始角度", format!("{start_angle_deg}")));
            props.insert("eda_endAngle".to_string(), ghpv_prop("结束角度", format!("{}", start_angle_deg + sweep_angle_deg)));
            props.insert("i_W".to_string(), ghpv_prop("实际宽度", format!("{width_mm}")));
            props.insert("guardrail_h".to_string(), ghpv_prop("护栏高度", format!("{guardrail_height_mm}")));
            3250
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
