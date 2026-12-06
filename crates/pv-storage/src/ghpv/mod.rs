//! GHPV V2.1 原生工程文件（`.ghpv` 复合归档包）解析与导入转换器
//!
//! `.ghpv` 文件结构：
//! - `document.json`: 压力容器装配树与全部工艺几何属性（JSON 文本）
//! - `geometry/document.brepbin`: Open CASCADE V4 二进制 B-Rep 复合实体流（`GHPVGB01`）
//! - `preview/viewport.png`: 3D 视口渲染缩略图（PNG 二进制）
//!
//! 严格遵循架构红线：全线零 `unsafe`、`unwrap`、`expect`、`panic`、`todo!`

mod attachment_extra;
mod audit;
mod export;
mod export_nodes;
mod import;
mod import_attachments;
mod import_attachments_ext;
mod import_components;
/// 3190 旧组合铭牌迁移回归（独立子模块，主测试文件已贴行数棘轮上限）
#[cfg(test)]
#[path = "nameplate_migration_tests.rs"]
mod nameplate_migration_tests;
mod schema;
#[cfg(test)]
mod tests;

pub use export::{
    export_ghpv_bytes, export_ghpv_bytes_with_preview, save_ghpv, save_ghpv_with_preview,
};

/// 原始 GHPV V4 B-Rep 与已转换 PVStudio 节点的 shapeSlot 对应关系。
#[derive(Debug, Clone)]
pub struct GhpvImportGeometry {
    pub brep_payload: Vec<u8>,
    pub shape_count: u32,
    pub slot_nodes: HashMap<u32, NodeId>,
}

type GhpvArchiveLoad = (
    PvDocument,
    Option<Vec<u8>>,
    GhpvImportReport,
    Option<GhpvImportGeometry>,
);

use crate::error::StorageError;
use audit::audit_ghpv_root;
use import::convert_ghpv_to_pvdoc_with_shape_slots;
use pv_model::{AssemblyFrame, NodeId, Orientation, PvDocument, TubeLayoutPattern};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, Cursor, Read, Seek};
use std::path::Path;
use zip::ZipArchive;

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
    #[serde(rename = "ownerId", skip_serializing_if = "Option::is_none")]
    owner_id: Option<String>,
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
    #[serde(rename = "displayAx3_Loc", skip_serializing_if = "Option::is_none")]
    display_ax3_loc: Option<GhpvPoint3>,
    #[serde(rename = "displayAx3_Dir", skip_serializing_if = "Option::is_none")]
    display_ax3_dir: Option<GhpvPoint3>,
    #[serde(rename = "displayAx3_XDir", skip_serializing_if = "Option::is_none")]
    display_ax3_x_dir: Option<GhpvPoint3>,
    #[serde(skip_serializing_if = "Option::is_none")]
    contrast: Option<HashMap<String, String>>,
    #[serde(rename = "additionalData", skip_serializing_if = "Option::is_none")]
    additional_data: Option<HashMap<String, GhpvProperty>>,
    #[serde(
        rename = "userDefData",
        alias = "customData",
        skip_serializing_if = "Option::is_none"
    )]
    user_def_data: Option<HashMap<String, serde_json::Value>>,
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
        if let Some(rest) = token
            .strip_prefix("X:")
            .or_else(|| token.strip_prefix("x:"))
        {
            if let Ok(v) = rest.parse::<f64>() {
                coords[0] = v;
                found_any = true;
            }
        } else if let Some(rest) = token
            .strip_prefix("Y:")
            .or_else(|| token.strip_prefix("y:"))
        {
            if let Ok(v) = rest.parse::<f64>() {
                coords[1] = v;
                found_any = true;
            }
        } else if let Some(rest) = token
            .strip_prefix("Z:")
            .or_else(|| token.strip_prefix("z:"))
            && let Ok(v) = rest.parse::<f64>()
        {
            coords[2] = v;
            found_any = true;
        }
    }
    found_any.then_some(coords)
}

/// 从高惠装配点名称与 `(ax3_Dir, ax3_XDir)` 解析语义姿态与可选自定义局部坐标系。
///
/// - 立式 (`|dir.z| > 0.7`): `zero_angle_dir = ax3_XDir`；标准 `(0,0,1)/(1,0,0)` 返回 `None`
/// - 卧式 (`|dir.z| <= 0.7`): 高惠 0° 接管实测指向 `ax3_Dir × ax3_XDir`（标准卧式为 `+Z`），
///   因此 `zero_angle_dir = ax3_Dir × ax3_XDir`；标准 `(1,0,0)/(0,1,0)` 返回 `None`
fn resolve_ghpv_assembly_frame(
    ap_name: &str,
    ax3_dir: Option<[f64; 3]>,
    ax3_x_dir: Option<[f64; 3]>,
) -> (Orientation, Option<AssemblyFrame>) {
    let normalize = |v: [f64; 3]| -> Option<[f64; 3]> {
        let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if len > 1e-6 && len.is_finite() {
            Some([v[0] / len, v[1] / len, v[2] / len])
        } else {
            None
        }
    };
    let cross = |a: [f64; 3], b: [f64; 3]| -> [f64; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    };
    let approx_eq = |a: [f64; 3], b: [f64; 3]| -> bool {
        (a[0] - b[0]).abs() < 1e-3 && (a[1] - b[1]).abs() < 1e-3 && (a[2] - b[2]).abs() < 1e-3
    };

    let Some(axis_dir) = ax3_dir.and_then(normalize) else {
        let orientation = if ap_name.contains('立') {
            Orientation::Vertical
        } else {
            Orientation::Horizontal
        };
        return (orientation, None);
    };

    let is_vertical = axis_dir[2].abs() > 0.7;
    let orientation = if is_vertical {
        Orientation::Vertical
    } else {
        Orientation::Horizontal
    };

    let default_zero = if is_vertical {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 0.0, 1.0]
    };

    let zero_angle_dir = match ax3_x_dir.and_then(normalize) {
        Some(x_dir) => {
            if is_vertical {
                x_dir
            } else {
                normalize(cross(axis_dir, x_dir)).unwrap_or(default_zero)
            }
        }
        None => default_zero,
    };

    let is_standard = match orientation {
        Orientation::Vertical => {
            approx_eq(axis_dir, [0.0, 0.0, 1.0]) && approx_eq(zero_angle_dir, [1.0, 0.0, 0.0])
        }
        Orientation::Horizontal => {
            approx_eq(axis_dir, [1.0, 0.0, 0.0]) && approx_eq(zero_angle_dir, [0.0, 0.0, 1.0])
        }
        Orientation::Tilted { .. } => false,
    };

    if is_standard {
        (orientation, None)
    } else {
        (
            orientation,
            Some(AssemblyFrame {
                axis_dir,
                zero_angle_dir,
            }),
        )
    }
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
            && let Some(val) = p
                .value
                .as_deref()
                .and_then(|v| v.trim().parse::<f64>().ok())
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
            && let Some(val) = p
                .value
                .as_deref()
                .and_then(|v| v.trim().parse::<f64>().ok())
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

/// 从字符串中提取首个合法浮点数（兼容 `"0.85（筒体）/1.0（封头）"` 等复合描述）
fn parse_first_f64_str(raw: &str) -> Option<f64> {
    let chars: Vec<char> = raw.chars().collect();
    let mut start = None;
    for (idx, &ch) in chars.iter().enumerate() {
        if ch.is_ascii_digit() {
            if idx > 0 && chars[idx - 1] == '-' {
                start = Some(idx - 1);
            } else {
                start = Some(idx);
            }
            break;
        }
    }
    let s_idx = start?;
    let mut buf = String::new();
    let mut has_dot = false;
    for (offset, &ch) in chars[s_idx..].iter().enumerate() {
        if (offset == 0 && ch == '-') || ch.is_ascii_digit() {
            buf.push(ch);
        } else if ch == '.' && !has_dot {
            has_dot = true;
            buf.push(ch);
        } else {
            break;
        }
    }
    buf.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// 辅助函数：从属性表或 contrast 字典中按候选键先后顺序提取浮点数（props/contrast 同键并行优先，最后按中文标签兜底）
fn extract_f64_key_first(
    props: &HashMap<String, GhpvProperty>,
    contrast: Option<&HashMap<String, String>>,
    keys: &[&str],
    labels: &[&str],
) -> Option<f64> {
    for &k in keys {
        if let Some(val) = extract_f64(props, k) {
            return Some(val);
        }
        if let Some(val) = contrast
            .and_then(|c| c.get(k))
            .and_then(|s| s.trim().parse::<f64>().ok())
        {
            return Some(val);
        }
    }
    for p in props.values() {
        if let Some(name) = p.name.as_deref()
            && labels.contains(&name)
            && let Some(val) = p
                .value
                .as_deref()
                .and_then(|v| v.trim().parse::<f64>().ok())
        {
            return Some(val);
        }
    }
    None
}

/// 判断属性节点 `props["L2"]` 是否为旧导出格式下的「轴向定位」而非高惠原生的「内伸长度」
fn legacy_l2_axial_offset(props: &HashMap<String, GhpvProperty>) -> Option<f64> {
    let prop = props.get("L2")?;
    if prop.name.as_deref().is_some_and(|n| n.contains("内伸")) {
        return None;
    }
    prop.value
        .as_deref()
        .and_then(|v| v.trim().parse::<f64>().ok())
}

/// 提取接管真实轴向位置（规避高惠 `additionalData["L2"]` 为内伸长度=0 时劫持真实 `contrast["att_gbfl_startl"]`）
fn extract_nozzle_axial_offset(
    props: &HashMap<String, GhpvProperty>,
    contrast: Option<&HashMap<String, String>>,
    is_head_nozzle: bool,
) -> Option<f64> {
    if is_head_nozzle {
        extract_f64_key_first(
            props,
            contrast,
            &["elliptical_head_L4", "axial_loc", "axial_offset"],
            &["轴向定位", "轴向定位L2"],
        )
        .or_else(|| legacy_l2_axial_offset(props))
    } else {
        extract_f64_key_first(
            props,
            contrast,
            &["att_gbfl_startl", "startl", "axial_loc", "axial_offset"],
            &["安装位置", "轴向定位", "轴向定位L2", "起始距", "筒节基准距"],
        )
        .or_else(|| legacy_l2_axial_offset(props))
    }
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
            if let Some(val) = c
                .get(k)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
            {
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

/// 从磁盘路径加载 `.ghpv` 归档包并转换为 `PvDocument`（签名保持不变；导入告警走 `load_ghpv_with_report`）
pub fn load_ghpv(path: impl AsRef<Path>) -> Result<PvDocument, StorageError> {
    let (doc, _) = load_ghpv_with_preview(path)?;
    Ok(doc)
}

/// 从磁盘路径加载 `.ghpv` 归档包，同时返回只读审计产出的导入有损告警与统计
pub fn load_ghpv_with_report(
    path: impl AsRef<Path>,
) -> Result<(PvDocument, GhpvImportReport), StorageError> {
    let (doc, _, report, _) = load_ghpv_full(path, false)?;
    Ok((doc, report))
}

/// 加载 `.ghpv` 文档、Open CASCADE V4 槽位几何和导入审计报告。
pub fn load_ghpv_with_geometry_and_report(
    path: impl AsRef<Path>,
) -> Result<(PvDocument, Option<GhpvImportGeometry>, GhpvImportReport), StorageError> {
    let (doc, _, mut report, geometry) = load_ghpv_full(path, true)?;
    if geometry.is_some() {
        report.stats.brep_shape_count_dropped = 0;
        report.stats.brep_bytes_dropped = 0;
        report
            .warnings
            .retain(|warning| warning.kind != GhpvImportWarningKind::GeometryDropped);
    }
    Ok((doc, geometry, report))
}

/// 从磁盘路径加载 `.ghpv` 归档包，同时返回内嵌视口缩略图（若存在）
pub fn load_ghpv_with_preview(
    path: impl AsRef<Path>,
) -> Result<(PvDocument, Option<Vec<u8>>), StorageError> {
    let (doc, preview, _, _) = load_ghpv_full(path, false)?;
    Ok((doc, preview))
}

/// 打开磁盘文件并以文件名 stem 作为默认标题，解析为（文档, 预览, 导入报告）
fn load_ghpv_full(
    path: impl AsRef<Path>,
    read_geometry: bool,
) -> Result<GhpvArchiveLoad, StorageError> {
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

    parse_ghpv_archive_full(reader, &default_title, read_geometry)
}

/// 从内存字节切片中解析 `.ghpv` 归档包（签名保持不变）
pub fn parse_ghpv_bytes(
    data: &[u8],
    default_title: &str,
) -> Result<(PvDocument, Option<Vec<u8>>), StorageError> {
    let (doc, preview, _, _) = parse_ghpv_bytes_full(data, default_title, false)?;
    Ok((doc, preview))
}

/// 从内存字节切片中解析 `.ghpv` 归档包，同时返回导入有损告警与统计
pub fn parse_ghpv_bytes_with_report(
    data: &[u8],
    default_title: &str,
) -> Result<(PvDocument, GhpvImportReport), StorageError> {
    let (doc, _, report, _) = parse_ghpv_bytes_full(data, default_title, false)?;
    Ok((doc, report))
}

fn parse_ghpv_bytes_full(
    data: &[u8],
    default_title: &str,
    read_geometry: bool,
) -> Result<GhpvArchiveLoad, StorageError> {
    let cursor = Cursor::new(data);
    parse_ghpv_archive_full(cursor, default_title, read_geometry)
}

/// 核心解析流程：解开 ZIP 归档包并转换为 `PvDocument`（签名保持不变；丢弃导入报告）
pub fn parse_ghpv_archive<R: Read + Seek>(
    reader: R,
    default_title: &str,
) -> Result<(PvDocument, Option<Vec<u8>>), StorageError> {
    let (doc, preview, _, _) = parse_ghpv_archive_full(reader, default_title, false)?;
    Ok((doc, preview))
}

/// 核心解析流程：解开 ZIP 归档包并转换为 `PvDocument`，并在转换前对原始 GHPV 树做一次只读审计
fn parse_ghpv_archive_full<R: Read + Seek>(
    mut reader: R,
    default_title: &str,
    read_geometry: bool,
) -> Result<GhpvArchiveLoad, StorageError> {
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
    let mut budget = crate::safe_zip::SafeZipBudget::with_default_limits();
    budget
        .validate_archive(&mut zip)
        .map_err(|e| StorageError::Ghpv(e.to_string()))?;

    // 1. 若归档为 SolidCraft `.sc` 工程包，直接给出明确格式提示，不按 `.ghpv` 解析
    if zip.by_name("container.json").is_ok()
        && let Ok(container_raw) =
            budget.read_entry_string(&mut zip, "container.json", Some(1024 * 1024))
        && container_raw.contains("solidcraft-container")
    {
        return Err(StorageError::Ghpv(
            "该文件为 SolidCraft (.sc) 工程包，请直接使用「打开工程」或拖入窗口以 .sc 模式加载"
                .into(),
        ));
    }

    // 2. 读取 document.json（有界解压，防 ZIP 炸弹与伪造 Header）
    let json_str = budget
        .read_entry_string(&mut zip, "document.json", Some(32 * 1024 * 1024))
        .map_err(|e| StorageError::Ghpv(format!("读取 document.json 失败: {e}")))?;
    if json_str.contains("\"format\":\"solidcraft/")
        || json_str.contains("\"format\": \"solidcraft/")
    {
        return Err(StorageError::Ghpv(
            "该文件为 SolidCraft (.sc) 工程包，请直接使用「打开工程」或拖入窗口以 .sc 模式加载"
                .into(),
        ));
    }

    // 2. 尝试提取 preview/viewport.png（限制单张预览图不超过 16 MiB）
    let preview_bytes = if zip.by_name("preview/viewport.png").is_ok() {
        budget
            .read_entry_bytes(&mut zip, "preview/viewport.png", Some(16 * 1024 * 1024))
            .ok()
    } else {
        None
    };

    // 2b. 有界读取 Open CASCADE V4 B-Rep 条目，供 L2 内核按 shapeSlot 解码。
    let brep_entry_size = zip
        .by_name("geometry/document.brepbin")
        .map(|file| file.size())
        .unwrap_or(0);
    let brep_bytes = if read_geometry && brep_entry_size > 0 {
        budget
            .read_entry_bytes(
                &mut zip,
                "geometry/document.brepbin",
                Some(256 * 1024 * 1024),
            )
            .ok()
    } else {
        None
    };

    // 3. 反序列化 document.json
    let ghpv_root: GhpvDocumentRoot = serde_json::from_str(&json_str).map_err(|e| {
        StorageError::Deserialize(format!("反序列化 .ghpv document.json 失败: {e}"))
    })?;

    let expected_shape_count = ghpv_root
        .geometry
        .as_ref()
        .and_then(|geometry| geometry.shape_count)
        .and_then(|count| u32::try_from(count).ok());
    let supports_v4 = ghpv_root
        .geometry
        .as_ref()
        .and_then(|geometry| geometry.encoding.as_deref())
        == Some("occt-bin-v4-slotted-compound-v1");
    let mut slot_targets = HashMap::new();
    let mut doc = convert_ghpv_to_pvdoc_with_shape_slots(
        ghpv_root.clone(),
        default_title,
        &mut slot_targets,
    )?;
    let geometry = match (supports_v4, expected_shape_count, brep_bytes) {
        (true, Some(shape_count), Some(bytes)) => {
            match parse_ghpv_brep_v4_envelope(&bytes, shape_count).and_then(|payload| {
                collect_shape_slot_nodes(shape_count, &slot_targets)
                    .map(|slot_nodes| (payload, slot_nodes))
            }) {
                Ok((brep_payload, slot_nodes)) => Some(GhpvImportGeometry {
                    brep_payload,
                    shape_count,
                    slot_nodes,
                }),
                Err(_) => None,
            }
        }
        _ => None,
    };

    // 转换前对原始树做只读审计（R1：零静默替换）。具体 OCCT 解码由引擎完成。
    let mut report = audit_ghpv_root(&ghpv_root, default_title, brep_entry_size);
    if geometry.is_none()
        && brep_entry_size > 0
        && let Some(warning) = report
            .warnings
            .iter_mut()
            .find(|warning| warning.kind == GhpvImportWarningKind::GeometryDropped)
    {
        warning.detail = "B-Rep 几何编码、槽位映射或归档条目无效，未导入三维几何".to_string();
    }
    // 修复历史漏口：全部 ghpv 对外加载入口（load_ghpv / load_ghpv_with_report /
    // load_ghpv_with_geometry_and_report / load_ghpv_with_preview / parse_ghpv_bytes* /
    // parse_ghpv_archive）都在此统一收口，旧 `NameplateAndGround` 组合节点（含
    // partType 3190 导入构造的旧节点）无损拆分为独立铭牌支架 + 静电接地板
    // （幂等：已迁移文档零变化；原节点 ID 保留，shape slot 映射不受影响）
    pv_model::migrate_legacy_attachments(&mut doc);
    Ok((doc, preview_bytes, report, geometry))
}

fn parse_ghpv_brep_v4_envelope(bytes: &[u8], expected_shape_count: u32) -> Result<Vec<u8>, String> {
    const HEADER_LEN: usize = 32;
    if bytes.len() < HEADER_LEN || bytes.get(..8) != Some(b"GHPVGB01") {
        return Err("GHPV B-Rep 封套标识无效".to_string());
    }
    let version = u16::from_le_bytes([bytes[8], bytes[9]]);
    let header_len = u16::from_le_bytes([bytes[10], bytes[11]]) as usize;
    let shape_count = u32::from_le_bytes([bytes[12], bytes[13], bytes[14], bytes[15]]);
    let payload_len = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]) as usize;
    if version != 1 || header_len != HEADER_LEN || shape_count != expected_shape_count {
        return Err("GHPV B-Rep 封套版本或槽位数与 document.json 不匹配".to_string());
    }
    if payload_len != bytes.len() - HEADER_LEN {
        return Err("GHPV B-Rep 封套数据长度不匹配".to_string());
    }
    Ok(bytes[HEADER_LEN..].to_vec())
}

fn collect_shape_slot_nodes(
    shape_count: u32,
    slot_targets: &HashMap<i64, HashSet<NodeId>>,
) -> Result<HashMap<u32, NodeId>, String> {
    let mut slot_nodes = HashMap::with_capacity(shape_count as usize);
    for slot in 0..shape_count {
        let targets = slot_targets
            .get(&i64::from(slot))
            .ok_or_else(|| format!("GHPV shapeSlot {slot} 没有对应的 PVStudio 节点"))?;
        if targets.len() != 1 {
            return Err(format!("GHPV shapeSlot {slot} 对应多个 PVStudio 节点"));
        }
        let node_id = targets
            .iter()
            .next()
            .copied()
            .ok_or_else(|| format!("GHPV shapeSlot {slot} 没有可用节点"))?;
        slot_nodes.insert(slot, node_id);
    }
    if slot_targets.len() != shape_count as usize {
        return Err("GHPV shapeSlot 存在超出声明范围的槽位".to_string());
    }
    Ok(slot_nodes)
}

// ============================================================================
// GHPV 导入有损点只读审计（R1：零静默替换）
// ============================================================================

/// 导入告警类别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GhpvImportWarningKind {
    /// 未识别的 partType：保留占位几何（主构件 Ø1000×14×500 筒体 / 附件 DN50 接管），构件名带「[未识别 …]」后缀
    UnknownPartType,
    /// 字段未命中数据真实键与旧键，落入模型默认值
    FieldDefaulted,
    /// 字段按假定常数换算或填充（PN 磅级→MPa、投料厚 = 名义厚 + 2.0、固定几何参数等）
    ConstantAssumed,
    /// kind=4/5/6 零部件明细节点（螺栓/螺母/垫圈/折流板/拉杆等）整体丢弃
    NodesDropped,
    /// `geometry/document.brepbin` 与 `preview/viewport.png` 不读取、不随文档保留
    GeometryDropped,
    /// 元数据在导入时被改写（如设计压力被设备法兰 PN 覆盖、位号取文件名而非 itemno）
    MetadataOverwritten,
}

const ALL_GHPV_IMPORT_WARNING_KINDS: &[GhpvImportWarningKind] = &[
    GhpvImportWarningKind::UnknownPartType,
    GhpvImportWarningKind::FieldDefaulted,
    GhpvImportWarningKind::ConstantAssumed,
    GhpvImportWarningKind::NodesDropped,
    GhpvImportWarningKind::GeometryDropped,
    GhpvImportWarningKind::MetadataOverwritten,
];

impl GhpvImportWarningKind {
    /// 中文标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::UnknownPartType => "未识别类型",
            Self::FieldDefaulted => "字段落默认值",
            Self::ConstantAssumed => "假定常数",
            Self::NodesDropped => "节点丢弃",
            Self::GeometryDropped => "几何丢弃",
            Self::MetadataOverwritten => "元数据被覆盖",
        }
    }
}

/// 单条导入告警
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhpvImportWarning {
    pub kind: GhpvImportWarningKind,
    /// 原始 GHPV 树中的节点路径（装配点/构件链/节点）；文档级告警为空串
    pub node_path: String,
    pub detail: String,
}

/// 导入有损统计
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhpvImportStats {
    /// 原始 document.json 节点总数
    pub source_node_count: usize,
    /// 转换为 MainComponent 的节点数（kind=2）
    pub main_component_count: usize,
    /// 转换为 Attachment 的节点数（kind=3）
    pub attachment_count: usize,
    /// 丢弃的零部件明细节点数（kind=4/5/6）
    pub detail_node_count_dropped: usize,
    /// 不保留的节点级 contrast 键值对数（除被显式查询的键外不入 remark）
    pub node_contrast_pairs_dropped: usize,
    /// 仅以字符串进入 extra_params、未映射到类型化字段的根 contrast 键数
    pub root_contrast_keys_untyped: usize,
    /// 不读取的 B-Rep 形状数（geometry.shapeCount）
    pub brep_shape_count_dropped: u64,
    /// 不读取的 B-Rep 未压缩字节数（geometry/document.brepbin）
    pub brep_bytes_dropped: u64,
    /// 未识别的主构件节点数
    pub unknown_main_count: usize,
    /// 未识别的附件节点数
    pub unknown_attachment_count: usize,
}

/// 导入报告：告警明细 + 有损统计
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GhpvImportReport {
    pub warnings: Vec<GhpvImportWarning>,
    pub stats: GhpvImportStats,
}

impl GhpvImportReport {
    /// 某类告警的条数
    #[must_use]
    pub fn count_by_kind(&self, kind: GhpvImportWarningKind) -> usize {
        self.warnings.iter().filter(|w| w.kind == kind).count()
    }

    /// 按 kind 聚合计数 + 有损统计 + 最多 `sample_limit` 条明细，供 CLI 输出
    #[must_use]
    pub fn audit_json(&self, sample_limit: usize) -> serde_json::Value {
        let mut by_kind = serde_json::Map::new();
        for kind in ALL_GHPV_IMPORT_WARNING_KINDS {
            let n = self.count_by_kind(*kind);
            if n > 0 {
                by_kind.insert(kind.label().to_string(), serde_json::json!(n));
            }
        }
        let stats = serde_json::to_value(&self.stats).unwrap_or(serde_json::Value::Null);
        let sample: Vec<serde_json::Value> = self
            .warnings
            .iter()
            .take(sample_limit)
            .map(|w| {
                serde_json::json!({
                    "kind": w.kind.label(),
                    "node": w.node_path,
                    "detail": w.detail,
                })
            })
            .collect();
        serde_json::json!({
            "total_warnings": self.warnings.len(),
            "by_kind": by_kind,
            "lossy": stats,
            "sample_warnings": sample,
        })
    }
}

/// 已映射到 `MainComponentKind` 的主构件 partType（须与 `convert_component_node` 的 match 分支同步）
const KNOWN_MAIN_PART_TYPES: &[u32] = &[
    1010, 1020, 1030, 1040, 1050, 1060, 1070, 1080, 1090, 1100, 1110, 1120, 1130, 1170, 1180, 1190,
    1210, 1260, 1270, 1280,
];

/// 已映射到 `AttachmentKind` 的附件 partType（须与 `convert_attachment_node` 的 match 分支同步）
const KNOWN_ATTACHMENT_PART_TYPES: &[u32] = &[
    3000, 3010, 3020, 3030, 3040, 3050, 3060, 3070, 3090, 3110, 3120, 3121, 3140, 3150, 3160, 3170,
    3180, 3190, 3200, 3240, 3250, 3260, 3270, 3310, 3320, 3340, 3350, 3370, 3390, 3401, 3430, 3460,
    3490, 3510, 3520, 3550, 3600, 3640, 3670,
];

/// 非实体/标注类高惠附件 partType（焊缝线/介质液位/保温层/液位标尺）：转为项目工程参数写入 meta.extra_params，不生成占位接管
const META_ATTACHMENT_PART_TYPES: &[u32] = &[3130, 3570, 3580, 3660];

/// 未识别构件名后缀的起始标记
const UNKNOWN_PART_NAME_MARK: &str = "[未识别 partType=";

// ---- R2 共用取值键：数据真实键在前、旧导出键回退；转换与审计共用，改键须两处同步 ----

/// 接管法兰标准：真实键 `att_gbfl_stand`(contrast) / `stand`(additionalData)，旧键 `att_gbfl_std`/`sso_gbfl_std` 回退
const NOZZLE_FLANGE_STANDARD_KEYS: &[&str] =
    &["att_gbfl_stand", "stand", "att_gbfl_std", "sso_gbfl_std"];
/// 接管法兰型式旧键（真实键 `att_gbfl_tpandface` 形如 `WN+RF`，由 `split_flange_type_and_face` 拆分）
const NOZZLE_FLANGE_TYPE_KEYS: &[&str] = &["att_gbfl_type", "sso_gbfl_type"];
/// 接管法兰密封面旧键（真实键同上 `att_gbfl_tpandface`）
const NOZZLE_FLANGE_FACING_KEYS: &[&str] = &["att_gbfl_face", "sso_gbfl_face"];
/// 接管 Class 等级旧键（真实键为 `sso_pn` ≥ 100 的 Class 磅级数值）
const NOZZLE_CLASS_KEYS: &[&str] = &["att_gbfl_cl", "sso_gbfl_cl"];
/// 接管法兰材料：真实键 `flange_mt`，旧键 `att_gbfl_fmat`
const NOZZLE_FLANGE_MATERIAL_KEYS: &[&str] = &["flange_mt", "att_gbfl_fmat"];
/// 接管补强圈材料：真实键 `ReinforcingPad_mt`，旧键 `att_gbfl_rmat`
const NOZZLE_REPAD_MATERIAL_KEYS: &[&str] = &["ReinforcingPad_mt", "att_gbfl_rmat"];
/// 接管内伸长度 L2：真实键 `att_gbfl_inl`，旧键 `att_gbfl_l2`
const NOZZLE_INTERNAL_PROJECTION_KEYS: &[&str] = &["att_gbfl_inl", "att_gbfl_l2"];
/// 接管偏心距 E：真实键 `att_gbfl_e`，旧键 `att_gbfl_ecc`
const NOZZLE_ECCENTRICITY_KEYS: &[&str] = &["att_gbfl_e", "att_gbfl_ecc"];
/// 接管斜接夹角 α（相对母壳正交 90°）：扩展键 `att_gbfl_tilt` / `tilt_angle_deg`
const NOZZLE_TILT_ANGLE_KEYS: &[&str] = &["att_gbfl_tilt", "tilt_angle_deg"];
/// 接管配对法兰盖：真实键 `att_gbfl_withbl`，旧键 `att_gbfl_bl`
const NOZZLE_BLIND_FLANGE_KEYS: &[&str] = &["att_gbfl_withbl", "att_gbfl_bl"];
/// 接管弯头：真实键 `att_gbfl_eblowna`，旧键 `att_gbfl_elbow`
const NOZZLE_ELBOW_KEYS: &[&str] = &["att_gbfl_eblowna", "att_gbfl_elbow"];
/// 裙座上部内径：真实键 `h_topID`(additionalData) / `skirt_topid`(contrast)，旧键 `top_id`
const SKIRT_TOP_DIAMETER_KEYS: &[&str] = &["h_topID", "skirt_topid", "top_id"];
/// 裙座螺栓座型式：真实键 `l_boltSeatType`
const SKIRT_CHAIR_TYPE_KEYS: &[&str] = &["l_boltSeatType"];
/// 平盖厚度：真实键 `fh_deth`(contrast)，旧键 `ia_flatHeadthk`
const FLAT_COVER_THICKNESS_KEYS: &[&str] = &["fh_deth", "ia_flatHeadthk", "thk", "thickness"];
/// 平盖外径：真实键 `fh_Dc`(contrast)，旧键 `k_`
const FLAT_COVER_DIAMETER_KEYS: &[&str] = &["fh_Dc", "k_", "od", "outer_dia"];
/// 罐底内径：真实键 `tkbt_D`(contrast) / `f_bottomD`(additionalData)，旧键 `ID`
const TANK_BOTTOM_DIAMETER_KEYS: &[&str] = &["tkbt_D", "f_bottomD", "ID", "diameter", "dia"];
/// 罐底中幅板厚：真实键 `tkbt_BottomTHK`
const TANK_BOTTOM_PLATE_KEYS: &[&str] = &["tkbt_BottomTHK", "thk", "thickness"];
/// 罐底环板厚：真实键 `tkbt_AnnularTHK`
const TANK_BOTTOM_ANNULAR_KEYS: &[&str] = &["tkbt_AnnularTHK"];
/// 罐壁内径：真实键 `ID` / `tankShell_TankID`
const TANK_SHELL_DIAMETER_KEYS: &[&str] = &["ID", "tankShell_TankID", "inner_dia"];
/// 罐壁厚度：真实键 `tankShell_thki`（`thkList` 为 `8*8` 多层写法时解析失败）
const TANK_SHELL_THICKNESS_KEYS: &[&str] = &["tankShell_thki", "thkList", "thk", "thickness"];
/// 罐壁高度：真实键 `Height` / `tankShell_PalteH`
const TANK_SHELL_HEIGHT_KEYS: &[&str] = &["Height", "tankShell_PalteH", "length", "H"];
/// 罐顶内径：真实键 `TankRoof_Dome_D1`
const TANK_ROOF_DIAMETER_KEYS: &[&str] = &["TankRoof_Dome_D1", "ID", "inner_dia"];
/// 罐顶型式：真实键 `TankRoof_Type`（如 `锥顶-不带肋`）
const TANK_ROOF_TYPE_KEYS: &[&str] = &["TankRoof_Type"];
/// 管板孔数：真实键 `tube_holes_number`（管板自身 contrast），旧键 `hole_count`
const TUBESHEET_HOLE_COUNT_KEYS: &[&str] = &["tube_holes_number"];
/// 管排（3140）节点自身 contrast 的真实键
const TUBE_LAYOUT_OD_KEYS: &[&str] = &["tube_od"];
const TUBE_LAYOUT_PITCH_KEYS: &[&str] = &["tube_pitch"];
const TUBE_LAYOUT_LIMIT_KEYS: &[&str] = &["tubelimitcircle", "outer_limit_dia_mm"];
const TUBE_LAYOUT_TIE_ROD_COUNT_KEYS: &[&str] = &["tierod_number"];
const TUBE_LAYOUT_TIE_ROD_DIA_KEYS: &[&str] = &["tie_od"];
const TUBE_LAYOUT_PATTERN_KEYS: &[&str] = &["tblayouts"];
const TUBE_LAYOUT_TYPE_KEYS: &[&str] = &["TubeType"];
/// 管排换热管数：真实键 `f_tubeNumber`（3140 additionalData）
const TUBE_LAYOUT_TUBE_COUNT_KEYS: &[&str] = &["f_tubeNumber"];
/// 设备法兰螺栓数：真实键 `bdflboltnumb`(contrast)，旧键 `bolt_count`
const EQUIPMENT_FLANGE_BOLT_COUNT_KEYS: &[&str] = &["so_nn", "bdflboltnumb", "bolt_count"];
/// 设备法兰 PN 真实键
const EQUIPMENT_FLANGE_PN_KEYS: &[&str] = &["j_Bdflstdpn", "bdflstdpn", "pn"];
/// 根 contrast 中已映射到 `ProjectMeta` 类型化字段的键（其余仅以字符串进 extra_params）
const ROOT_CONTRAST_TYPED_KEYS: &[&str] = &[
    "Title",
    "EquipmentType",
    "Client",
    "CompanyName",
    "DESIGN_CODE",
    "DESIGNLIFE",
    "DesignPressureA",
    "DesignPressureB",
    "DesignTemperatureA",
    "DesignTemperatureB",
    "CORRALLOWA",
    "CORRALLOWB",
    "FLUIDDENSITYA",
    "FLUIDnameA",
    "JOINTEFFA",
    "PV_LINING_JSON",
    "BASEWINDPRESSURE",
    "GROUNDROUGHNESSCLASS",
    "SEISMICINTENSITY",
    "insuthicknessA",
    "InsulationLayerA",
    "siteclass",
    "SNOWLOAD",
    "WorkingPressureA",
    "WorkingTemperatureA",
    "fillfactorA",
    "pwhtA",
    "FLUIDPROPERTYANDTYPEA",
    "REGULATIONCN",
    "WELDMATERIALSPEC1",
    "WELDMATERIALSPEC2",
    "PAINTINGTRANSPORTATION",
    "ProjectName",
    "Unit",
    "workarea",
    "jobno",
    "drawingNO",
    "dwgdesign",
    "dwgckd",
    "dwgdiscapp",
    "dwgdescription",
    "mtplatenameA",
    "mtpipenameA",
    "mtforgingnameA",
    "mtvessleflangenameA",
    "mtforgingclassA",
    "mtstudnameA",
    "mtgasketnameA",
    "mtstructureplatenameA",
    "mtTube_Name",
];

/// 解析高惠卧式平台多边形轮廓字符串 `x|y|flag*...` 的横向净宽（`y_max - y_min`）
fn parse_hcp_platform_width(raw: &str) -> Option<f64> {
    parse_hcp_platform_bounds(raw).map(|(_, _, min_y, max_y)| max_y - min_y)
}

/// 解析高惠卧式平台多边形轮廓字符串 `x|y|flag*...` 的精确三维包络 `(x_min, x_max, y_min, y_max)`
fn parse_hcp_platform_bounds(raw: &str) -> Option<(f64, f64, f64, f64)> {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut count = 0_usize;
    for seg in raw.split('*') {
        let mut parts = seg.trim().split('|');
        let x = parts.next()?.trim().parse::<f64>().ok()?;
        let y = parts.next()?.trim().parse::<f64>().ok()?;
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            count += 1;
        }
    }
    if count >= 2 && (max_y - min_y) >= 100.0 {
        Some((min_x, max_x, min_y, max_y))
    } else {
        None
    }
}

/// 解析高惠 `att_gbfl_tpandface`（如 `WN+RF` / `LWN+RF` / `大直径B系列WN+RF` / `PL+FF`）→ (法兰型式, 密封面)
fn split_flange_type_and_face(raw: &str) -> Option<(String, String)> {
    let (flange_type, facing) = raw.trim().split_once('+')?;
    let flange_type = flange_type.trim();
    // 去掉「大直径B系列」类前缀，仅保留型式代号
    let flange_type = flange_type
        .rsplit("系列")
        .next()
        .unwrap_or(flange_type)
        .trim();
    let facing = facing.trim();
    if flange_type.is_empty() || facing.is_empty() {
        return None;
    }
    Some((flange_type.to_string(), facing.to_string()))
}

/// 从属性表或 contrast 取 `att_gbfl_tpandface` 并拆为 (法兰型式, 密封面)
fn extract_flange_type_and_face(
    props: &HashMap<String, GhpvProperty>,
    contrast: Option<&HashMap<String, String>>,
) -> Option<(String, String)> {
    extract_str_any(
        props,
        contrast,
        &["att_gbfl_tpandface"],
        &["法兰型式与密封面"],
    )
    .and_then(|raw| split_flange_type_and_face(&raw))
}

/// 接管 PN 原值 → (MPa, 所用近似说明)。≥100 视为 Class 磅级按 1 psi 近似（×0.006895）；6≤p<100 视为 bar（×0.1）。
/// 换算规则为产品既有近似（审核 T2 §6 待证项），转换与审计共用，审计以 `ConstantAssumed` 告警。
fn nozzle_pressure_to_mpa(raw: f64) -> (f64, Option<&'static str>) {
    if raw >= 100.0 {
        (
            raw * 0.006_895,
            Some("Class 磅级按 1 psi≈0.006895 MPa 近似换算"),
        )
    } else if raw >= 6.0 {
        (raw * 0.1, Some("6≤PN<100 按 bar×0.1 近似换算为 MPa"))
    } else {
        (raw, None)
    }
}

/// 设备法兰 PN 原值 → (MPa, 所用近似说明)：≥100 视为 Class 磅级按 1 psi 近似（×0.006895）
fn equipment_flange_pressure_to_mpa(raw: f64) -> (f64, Option<&'static str>) {
    if raw >= 100.0 {
        (
            raw * 0.006_895,
            Some("Class 磅级按 1 psi≈0.006895 MPa 近似换算"),
        )
    } else {
        (raw, None)
    }
}

/// `tierod_number` 形如 `6*5`（拉杆数*定距管数）：取首个数值
fn first_count_token(raw: &str) -> Option<f64> {
    raw.trim()
        .split('*')
        .next()
        .and_then(|t| t.trim().parse::<f64>().ok())
}

/// 管排排列方式真实键文本 → 模型枚举
fn tube_layout_pattern_from_label(raw: &str) -> Option<TubeLayoutPattern> {
    if raw.contains("转三角形") {
        Some(TubeLayoutPattern::RotatedTriangular60)
    } else if raw.contains("正三角形") {
        Some(TubeLayoutPattern::Triangular30)
    } else if raw.contains("转角正方形") {
        Some(TubeLayoutPattern::RotatedSquare45)
    } else if raw.contains("正方形") {
        Some(TubeLayoutPattern::Square90)
    } else {
        None
    }
}

/// 导出侧对称：模型枚举 → 管排排列方式真实键文本（与导入解析配套）
fn tube_layout_pattern_label(pattern: TubeLayoutPattern) -> &'static str {
    match pattern {
        TubeLayoutPattern::Triangular30 => "正三角形",
        TubeLayoutPattern::RotatedTriangular60 => "转三角形",
        TubeLayoutPattern::Square90 => "正方形",
        TubeLayoutPattern::RotatedSquare45 => "转角正方形",
    }
}

fn push_warning(
    report: &mut GhpvImportReport,
    kind: GhpvImportWarningKind,
    node_path: &str,
    detail: String,
) {
    report.warnings.push(GhpvImportWarning {
        kind,
        node_path: node_path.to_string(),
        detail,
    });
}

/// 递归统计：节点总数、kind=4/5/6 明细节点数、节点级 contrast 键值对数
fn count_ghpv_tree(node: &GhpvNode) -> (usize, usize, usize) {
    let mut total = 1_usize;
    let mut detail = usize::from(matches!(node.kind, Some(4..=6)));
    let mut pairs = node
        .contrast
        .as_ref()
        .map_or(0, <HashMap<String, String>>::len);
    for child in node.children.as_deref().unwrap_or_default() {
        let (t, d, p) = count_ghpv_tree(child);
        total += t;
        detail += d;
        pairs += p;
    }
    (total, detail, pairs)
}
