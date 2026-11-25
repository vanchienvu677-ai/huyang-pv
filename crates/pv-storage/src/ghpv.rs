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
    AssemblyFrame, AssemblyPoint, Attachment, AttachmentKind, InternalBaffleKind, JacketKind,
    LegType, LiftingLugKind, LiningSpec, MainComponent, MainComponentKind, MfgStatus, NodeId,
    NozzleFlangeSpec, Orientation, PartVisual, ProjectMeta, PvDocument, SightGlassKind,
    SkirtChairSpec, SphericalHeadKind, TankRoofKind, TowerInternalKind, TubeBundleKind,
    TubeLayoutPattern, WorkMode,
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
            && let Some(val) = p.value.as_deref().and_then(|v| v.trim().parse::<f64>().ok())
        {
            return Some(val);
        }
    }
    None
}

/// 判断属性节点 `props["L2"]` 是否为旧导出格式下的「轴向定位」而非高惠原生的「内伸长度」
fn legacy_l2_axial_offset(props: &HashMap<String, GhpvProperty>) -> Option<f64> {
    let prop = props.get("L2")?;
    if prop
        .name
        .as_deref()
        .is_some_and(|n| n.contains("内伸"))
    {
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

/// 从磁盘路径加载 `.ghpv` 归档包并转换为 `PvDocument`（签名保持不变；导入告警走 `load_ghpv_with_report`）
pub fn load_ghpv(path: impl AsRef<Path>) -> Result<PvDocument, StorageError> {
    let (doc, _) = load_ghpv_with_preview(path)?;
    Ok(doc)
}

/// 从磁盘路径加载 `.ghpv` 归档包，同时返回只读审计产出的导入有损告警与统计
pub fn load_ghpv_with_report(
    path: impl AsRef<Path>,
) -> Result<(PvDocument, GhpvImportReport), StorageError> {
    let (doc, _, report) = load_ghpv_full(path)?;
    Ok((doc, report))
}

/// 从磁盘路径加载 `.ghpv` 归档包，同时返回内嵌视口缩略图（若存在）
pub fn load_ghpv_with_preview(
    path: impl AsRef<Path>,
) -> Result<(PvDocument, Option<Vec<u8>>), StorageError> {
    let (doc, preview, _) = load_ghpv_full(path)?;
    Ok((doc, preview))
}

/// 打开磁盘文件并以文件名 stem 作为默认标题，解析为（文档, 预览, 导入报告）
fn load_ghpv_full(
    path: impl AsRef<Path>,
) -> Result<(PvDocument, Option<Vec<u8>>, GhpvImportReport), StorageError> {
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

    parse_ghpv_archive_full(reader, &default_title)
}

/// 从内存字节切片中解析 `.ghpv` 归档包（签名保持不变）
pub fn parse_ghpv_bytes(
    data: &[u8],
    default_title: &str,
) -> Result<(PvDocument, Option<Vec<u8>>), StorageError> {
    let (doc, preview, _) = parse_ghpv_bytes_full(data, default_title)?;
    Ok((doc, preview))
}

/// 从内存字节切片中解析 `.ghpv` 归档包，同时返回导入有损告警与统计
pub fn parse_ghpv_bytes_with_report(
    data: &[u8],
    default_title: &str,
) -> Result<(PvDocument, GhpvImportReport), StorageError> {
    let (doc, _, report) = parse_ghpv_bytes_full(data, default_title)?;
    Ok((doc, report))
}

fn parse_ghpv_bytes_full(
    data: &[u8],
    default_title: &str,
) -> Result<(PvDocument, Option<Vec<u8>>, GhpvImportReport), StorageError> {
    let cursor = Cursor::new(data);
    parse_ghpv_archive_full(cursor, default_title)
}

/// 核心解析流程：解开 ZIP 归档包并转换为 `PvDocument`（签名保持不变；丢弃导入报告）
pub fn parse_ghpv_archive<R: Read + Seek>(
    reader: R,
    default_title: &str,
) -> Result<(PvDocument, Option<Vec<u8>>), StorageError> {
    let (doc, preview, _) = parse_ghpv_archive_full(reader, default_title)?;
    Ok((doc, preview))
}

/// 核心解析流程：解开 ZIP 归档包并转换为 `PvDocument`，并在转换前对原始 GHPV 树做一次只读审计
fn parse_ghpv_archive_full<R: Read + Seek>(
    mut reader: R,
    default_title: &str,
) -> Result<(PvDocument, Option<Vec<u8>>, GhpvImportReport), StorageError> {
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

    // 2b. 仅记录不读取的 B-Rep 条目体量（解压后字节数），供导入审计统计有损规模
    let brep_bytes_dropped = zip
        .by_name("geometry/document.brepbin")
        .map(|f| f.size())
        .unwrap_or(0);

    // 3. 反序列化 document.json
    let ghpv_root: GhpvDocumentRoot = serde_json::from_str(&json_str)
        .map_err(|e| StorageError::Deserialize(format!("反序列化 .ghpv document.json 失败: {e}")))?;

    // 4. 转换前对原始树做只读审计（R1：零静默替换），再转换
    let report = audit_ghpv_root(&ghpv_root, default_title, brep_bytes_dropped);
    let doc = convert_ghpv_to_pvdoc(ghpv_root, default_title)?;
    Ok((doc, preview_bytes, report))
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
    3000, 3010, 3020, 3030, 3040, 3050, 3060, 3070, 3090, 3110, 3120, 3121, 3140, 3150, 3160,
    3170, 3180, 3190, 3200, 3240, 3250, 3260, 3270, 3310, 3320, 3340, 3350, 3370, 3390, 3401,
    3430, 3460, 3490, 3510, 3520, 3550, 3600, 3640, 3670,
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
    let mut min_y = f64::INFINITY;
    let mut max_y = f64::NEG_INFINITY;
    let mut count = 0_usize;
    for seg in raw.split('*') {
        let mut parts = seg.trim().split('|');
        let _x = parts.next()?.trim().parse::<f64>().ok()?;
        let y = parts.next()?.trim().parse::<f64>().ok()?;
        if y.is_finite() {
            min_y = min_y.min(y);
            max_y = max_y.max(y);
            count += 1;
        }
    }
    if count >= 2 && (max_y - min_y) >= 100.0 {
        Some(max_y - min_y)
    } else {
        None
    }
}

/// 解析高惠 `att_gbfl_tpandface`（如 `WN+RF` / `LWN+RF` / `大直径B系列WN+RF` / `PL+FF`）→ (法兰型式, 密封面)
fn split_flange_type_and_face(raw: &str) -> Option<(String, String)> {
    let (flange_type, facing) = raw.trim().split_once('+')?;
    let flange_type = flange_type.trim();
    // 去掉「大直径B系列」类前缀，仅保留型式代号
    let flange_type = flange_type.rsplit("系列").next().unwrap_or(flange_type).trim();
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
    extract_str_any(props, contrast, &["att_gbfl_tpandface"], &["法兰型式与密封面"])
        .and_then(|raw| split_flange_type_and_face(&raw))
}

/// 接管 PN 原值 → (MPa, 所用近似说明)。≥100 视为 Class 磅级按 1 psi 近似（×0.006895）；6≤p<100 视为 bar（×0.1）。
/// 换算规则为产品既有近似（审核 T2 §6 待证项），转换与审计共用，审计以 `ConstantAssumed` 告警。
fn nozzle_pressure_to_mpa(raw: f64) -> (f64, Option<&'static str>) {
    if raw >= 100.0 {
        (raw * 0.006_895, Some("Class 磅级按 1 psi≈0.006895 MPa 近似换算"))
    } else if raw >= 6.0 {
        (raw * 0.1, Some("6≤PN<100 按 bar×0.1 近似换算为 MPa"))
    } else {
        (raw, None)
    }
}

/// 设备法兰 PN 原值 → (MPa, 所用近似说明)：≥100 视为 Class 磅级按 1 psi 近似（×0.006895）
fn equipment_flange_pressure_to_mpa(raw: f64) -> (f64, Option<&'static str>) {
    if raw >= 100.0 {
        (raw * 0.006_895, Some("Class 磅级按 1 psi≈0.006895 MPa 近似换算"))
    } else {
        (raw, None)
    }
}

/// `tierod_number` 形如 `6*5`（拉杆数*定距管数）：取首个数值
fn first_count_token(raw: &str) -> Option<f64> {
    raw.trim().split('*').next().and_then(|t| t.trim().parse::<f64>().ok())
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
    let mut pairs = node.contrast.as_ref().map_or(0, <HashMap<String, String>>::len);
    for child in node.children.as_deref().unwrap_or_default() {
        let (t, d, p) = count_ghpv_tree(child);
        total += t;
        detail += d;
        pairs += p;
    }
    (total, detail, pairs)
}

/// 审计字段：转换器按 `keys` 取值，未命中即落默认值 `default`（镜像 `convert_*` 的键表）
struct AuditField {
    field: &'static str,
    keys: &'static [&'static str],
    numeric: bool,
    default: &'static str,
}

impl AuditField {
    const fn num(field: &'static str, keys: &'static [&'static str], default: &'static str) -> Self {
        Self {
            field,
            keys,
            numeric: true,
            default,
        }
    }

    const fn text(field: &'static str, keys: &'static [&'static str], default: &'static str) -> Self {
        Self {
            field,
            keys,
            numeric: false,
            default,
        }
    }

    /// 在属性表 / contrast 中按与转换器相同的取值函数探测命中
    fn hit(
        &self,
        props: &HashMap<String, GhpvProperty>,
        contrast: Option<&HashMap<String, String>>,
    ) -> bool {
        if self.numeric {
            extract_f64_any(props, contrast, self.keys, &[]).is_some()
        } else {
            extract_str_any(props, contrast, self.keys, &[]).is_some()
        }
    }
}

/// 对一组字段逐一审计：未命中的记 `FieldDefaulted`
fn audit_fields(
    report: &mut GhpvImportReport,
    node_path: &str,
    props: &HashMap<String, GhpvProperty>,
    contrast: Option<&HashMap<String, String>>,
    fields: &[AuditField],
) {
    for f in fields {
        if !f.hit(props, contrast) {
            push_warning(
                report,
                GhpvImportWarningKind::FieldDefaulted,
                node_path,
                format!("{} 落默认值 {}（{} 未命中）", f.field, f.default, f.keys.join("/")),
            );
        }
    }
}

/// 只读审计：遍历原始 GHPV 树，产出导入有损告警与统计（不修改树、不依赖转换结果）
fn audit_ghpv_root(
    root_json: &GhpvDocumentRoot,
    default_title: &str,
    brep_bytes_dropped: u64,
) -> GhpvImportReport {
    let mut report = GhpvImportReport::default();
    let Some(root_node) = root_json.root.as_ref() else {
        return report;
    };

    // 体量：B-Rep / 零部件明细 / 节点级 contrast
    let (total_nodes, detail_dropped, contrast_pairs) = count_ghpv_tree(root_node);
    report.stats.source_node_count = total_nodes;
    report.stats.detail_node_count_dropped = detail_dropped;
    report.stats.node_contrast_pairs_dropped = contrast_pairs;
    if let Some(g) = root_json.geometry.as_ref() {
        report.stats.brep_shape_count_dropped = u64::try_from(g.shape_count.unwrap_or(0)).unwrap_or(0);
    }
    report.stats.brep_bytes_dropped = brep_bytes_dropped;
    let brep_shapes = report.stats.brep_shape_count_dropped;
    if brep_shapes > 0 || brep_bytes_dropped > 0 {
        push_warning(
            &mut report,
            GhpvImportWarningKind::GeometryDropped,
            "",
            format!(
                "B-Rep 几何 {brep_shapes} 个形状 / {brep_bytes_dropped} 字节与视口预览不读取，仅转换 document.json 参数"
            ),
        );
    }
    if detail_dropped > 0 {
        push_warning(
            &mut report,
            GhpvImportWarningKind::NodesDropped,
            "",
            format!(
                "丢弃零部件明细节点 {detail_dropped} 个（kind=4/5/6：螺栓/螺母/垫圈/折流板/拉杆等），节点级 contrast 键值对 {contrast_pairs} 个随之不保留"
            ),
        );
    }

    // 根参数：类型化键之外的根 contrast 仅以字符串进 extra_params
    let root_contrast = root_node.contrast.as_ref();
    report.stats.root_contrast_keys_untyped = root_contrast.map_or(0, |c| {
        c.iter()
            .filter(|(k, v)| !ROOT_CONTRAST_TYPED_KEYS.contains(&k.as_str()) && !v.trim().is_empty())
            .count()
    });

    // 元数据：仅当未提供 DesignPressureA 时才由设备法兰 PN 推断；位号取文件名而非 itemno
    let explicit_design_pressure_a = root_contrast
        .and_then(|c| c.get("DesignPressureA"))
        .and_then(|s| parse_first_f64_str(s));
    let has_explicit_design_p_a = explicit_design_pressure_a.is_some();
    let design_pressure_a =
        explicit_design_pressure_a.unwrap_or_else(|| ProjectMeta::default().design_pressure_a_mpa);
    if let Some(itemno) = root_contrast
        .and_then(|c| c.get("itemno"))
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        && itemno != default_title
    {
        push_warning(
            &mut report,
            GhpvImportWarningKind::MetadataOverwritten,
            "",
            format!(
                "设备位号取文件名「{default_title}」而非 itemno「{itemno}」；itemno 已保留于 extra_params GHPV.itemno，导出时优先写回"
            ),
        );
    }

    // 装配点 → 构件链 → 主构件 / 附件
    let empty_props = HashMap::new();
    let root_children = root_node.children.as_deref().unwrap_or_default();
    let skipped_roots = root_children
        .iter()
        .filter(|n| !(n.part_type == Some(1000) && n.kind == Some(0)))
        .count();
    if skipped_roots > 0 {
        push_warning(
            &mut report,
            GhpvImportWarningKind::NodesDropped,
            "",
            format!("根下 {skipped_roots} 个非 (1000,0) 装配点子节点整体丢弃"),
        );
    }
    for ap_node in root_children
        .iter()
        .filter(|n| n.part_type == Some(1000) && n.kind == Some(0))
    {
        let ap_name = ap_node.name.as_deref().unwrap_or("装配点");
        for chain in ap_node.children.as_deref().unwrap_or_default() {
            let chain_path = format!("{ap_name}/{}", chain.name.as_deref().unwrap_or(""));
            let chain_children = chain.children.as_deref().unwrap_or_default();
            let Some(main_sub) = chain_children.iter().find(|n| n.kind == Some(2)) else {
                push_warning(
                    &mut report,
                    GhpvImportWarningKind::NodesDropped,
                    &chain_path,
                    "构件链无 kind=2 主构件，整链（含附件）丢弃".to_string(),
                );
                continue;
            };
            let main_props = main_sub.additional_data.as_ref().unwrap_or(&empty_props);
            audit_main_node(
                &mut report,
                &chain_path,
                main_sub,
                main_props,
                chain_children,
                design_pressure_a,
                has_explicit_design_p_a,
            );
            for att in chain_children.iter().filter(|n| n.kind == Some(3)) {
                let is_parent_head = matches!(main_sub.part_type, Some(1020 | 1130 | 1190 | 1280))
                    || (main_sub.part_type == Some(1030)
                        && !main_sub.name.as_deref().unwrap_or("").contains("球壳"));
                audit_attachment_node(&mut report, &chain_path, att, is_parent_head);
            }
        }
    }
    report
}

/// 审计主构件节点（kind=2）：未识别类型 / 字段默认值 / 假定常数 / 设计压力覆盖
fn audit_main_node(
    report: &mut GhpvImportReport,
    node_path: &str,
    node: &GhpvNode,
    props: &HashMap<String, GhpvProperty>,
    chain_children: &[GhpvNode],
    design_pressure_a: f64,
    has_explicit_design_p_a: bool,
) {
    report.stats.main_component_count += 1;
    let part_type = node.part_type.unwrap_or(1000);
    let contrast = node.contrast.as_ref();
    let name = node.name.as_deref().unwrap_or("");
    let part_key = node.part_key.as_deref().unwrap_or("");
    if !KNOWN_MAIN_PART_TYPES.contains(&part_type) {
        report.stats.unknown_main_count += 1;
        push_warning(
            report,
            GhpvImportWarningKind::UnknownPartType,
            node_path,
            format!(
                "主构件「{name}」partType={part_type} partKey={part_key} 未映射，保留占位筒体 Ø1000×14×500 并在构件名加后缀"
            ),
        );
        return;
    }
    let constants = |report: &mut GhpvImportReport, detail: &str| {
        push_warning(report, GhpvImportWarningKind::ConstantAssumed, node_path, detail.to_string());
    };
    let sub_nodes = node.children.as_deref().unwrap_or_default();
    match part_type {
        1070 | 1060 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num("筒体内径", &["f_shelldiameter", "inner_dia", "shell_diameter", "Di", "ID"], "1000"),
                AuditField::num("筒体壁厚", &["g_shellthickness", "thk", "shell_thk", "thickness"], "16"),
                AuditField::num("筒体长度", &["h_shelllength", "shell_length", "length", "L"], "1000"),
            ],
        ),
        1170 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num("罐底内径", TANK_BOTTOM_DIAMETER_KEYS, "3000"),
                    AuditField::num("罐底中幅板厚", TANK_BOTTOM_PLATE_KEYS, "8"),
                    AuditField::num("罐底环板厚", TANK_BOTTOM_ANNULAR_KEYS, "中幅板厚+2.0"),
                ],
            );
            constants(report, "罐底坡度固定 0.015（数据无对应键）");
        }
        1180 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num("罐壁内径", TANK_SHELL_DIAMETER_KEYS, "3000"),
                AuditField::num("罐壁厚度", TANK_SHELL_THICKNESS_KEYS, "10"),
                AuditField::num("罐壁高度", TANK_SHELL_HEIGHT_KEYS, "4000"),
            ],
        ),
        1190 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num("罐顶内径", TANK_ROOF_DIAMETER_KEYS, "3000"),
                    AuditField::text("罐顶型式", TANK_ROOF_TYPE_KEYS, "Dome"),
                ],
            );
            constants(report, "罐顶厚度默认 6.0、拱高默认 0.15D（TankRoof_Dome_t1/t2/h 语义未定，未映射）");
        }
        1080 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num("裙座内径", &["g_ID", "ID", "skirt_id"], "1600"),
                    AuditField::num("裙座高度", &["i_SkirtH", "skirt_h", "height"], "3000"),
                    AuditField::num("裙座厚度", &["j_SkirtTHK", "skirt_thk", "thickness"], "12"),
                    AuditField::text("地脚螺栓规格", &["m_boltSize", "skirt_anchorboltsize", "bolt_size"], "M36"),
                    AuditField::text("搭接下封头", &["overlap_bottom_head"], "true"),
                    AuditField::num("基础环外径", &["q_basePlateOD", "skirt_baseod", "base_ring_od_mm", "base_ring_od"], "底径+260"),
                    AuditField::num("基础环厚度", &["r_basePlateTHK", "skirt_detb", "base_ring_thickness_mm"], "24"),
                    AuditField::num("地脚螺栓数量", &["n_boltNumber", "skirt_anchorboltquantity", "anchor_bolt_count", "bolt_count"], "16"),
                    AuditField::num("地脚螺栓分布圆", &["o_BCD", "skirt_basebcd", "anchor_bolt_circle_mm", "bolt_circle"], "底径+160"),
                    AuditField::text("螺栓座型式", SKIRT_CHAIR_TYPE_KEYS, "圈座"),
                ],
            );
            if extract_str_any(
                props,
                contrast,
                &[
                    "s_ribbedePlateH",
                    "skirt_l1",
                    "t_ribbedePlateTHK",
                    "skirt_detg",
                    "u_coverPlateTHK",
                    "skirt_detc",
                    "v_padPlateTHK",
                    "skirt_detz",
                ],
                &[],
            )
            .is_none()
            {
                constants(report, "裙座螺栓座其余尺寸（筋板/盖板/垫板厚度等）取 SkirtChairSpec 默认值");
            }
        }
        1130 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num("平盖厚度", FLAT_COVER_THICKNESS_KEYS, "40"),
                AuditField::num("平盖外径", FLAT_COVER_DIAMETER_KEYS, "1000"),
            ],
        ),
        1010 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num("锥壳小端内径", &["i_cone_d_", "cone_d_", "d1", "cone_d1"], "500"),
                AuditField::num("锥壳大端内径", &["j_cone_D", "cone_D", "d2", "cone_d2"], "1000"),
                AuditField::num("锥壳厚度", &["k_cone_t", "cone_t", "thk", "thickness"], "16"),
                AuditField::num("锥壳总长", &["l_cone_H", "cone_H", "cone_h", "length"], "800"),
            ],
        ),
        1040 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num("设备法兰内径", &["p_Bdflid", "bdflid", "inner_dia", "k_Bdflstddn", "bdflstddn"], "600"),
                    AuditField::num("设备法兰外径", &["q_Bdflod", "bdflod", "outer_dia", "od"], "900"),
                    AuditField::num("设备法兰总高", &["s_TotalHeight", "bdflwh", "o_Bdflthk", "bdflthk", "thk"], "120"),
                    AuditField::num("设备法兰 PN", EQUIPMENT_FLANGE_PN_KEYS, "2.5"),
                    AuditField::text("设备法兰密封面", &["n_Bdflfacetype", "bdflfacetype", "facing"], "RF"),
                    AuditField::num("设备法兰螺栓数", EQUIPMENT_FLANGE_BOLT_COUNT_KEYS, "24"),
                ],
            );
            if let Some(raw_pn) = extract_f64_any(props, contrast, EQUIPMENT_FLANGE_PN_KEYS, &["公称压力", "法兰压力等级"]) {
                let (pn_mpa, note) = equipment_flange_pressure_to_mpa(raw_pn);
                if let Some(note) = note {
                    constants(report, &format!("设备法兰 PN {raw_pn} → {pn_mpa:.3} MPa：{note}"));
                }
                if !has_explicit_design_p_a && pn_mpa > design_pressure_a {
                    push_warning(
                        report,
                        GhpvImportWarningKind::MetadataOverwritten,
                        node_path,
                        format!("未提供 DesignPressureA，设计压力 A {design_pressure_a:.3} MPa 将由「{name}」法兰 PN {pn_mpa:.3} MPa 推断"),
                    );
                }
            }
        }
        1050 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[AuditField::num(
                    "垫片公称直径",
                    &["gbfl_msg_gakd1", "h_GasketDN", "gasket_DN", "dn"],
                    "600",
                )],
            );
            if extract_f64_any(props, contrast, &["gbfl_msg_gakd2", "gasket_od"], &[]).is_none()
                || extract_f64_any(props, contrast, &["gbfl_msg_gakthk1", "gasket_thk"], &[]).is_none()
            {
                constants(report, "垫片外径或厚度未命中真实键（gbfl_msg_gakd2/gakthk1），局部按常数回退");
            }
        }
        1090 | 1100 | 1120 => {
            let sub_od = sub_nodes.iter().find_map(|sub| {
                sub.additional_data
                    .as_ref()
                    .and_then(|p| extract_f64(p, "k_"))
            });
            let sub_thk = sub_nodes.iter().find_map(|sub| {
                sub.additional_data
                    .as_ref()
                    .and_then(|p| extract_f64(p, "j_"))
            });
            for (field, own_keys, sub_val, default) in [
                ("管板外径", &["k_", "od"][..], sub_od, "1200"),
                ("管板厚度", &["j_", "uc_", "thk"][..], sub_thk, "80"),
            ] {
                if extract_f64_any(props, contrast, own_keys, &[]).is_none() && sub_val.is_none() {
                    push_warning(
                        report,
                        GhpvImportWarningKind::FieldDefaulted,
                        node_path,
                        format!("{field} 落默认值 {default}（{} 及首个子节点 k_/j_ 未命中）", own_keys.join("/")),
                    );
                }
            }
            let layout = chain_children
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
            let tube_od_hit = tube_child_props.is_some_and(|p| extract_f64_any(p, None, &["f_TubeOd", "od", "tube_od"], &[]).is_some())
                || extract_f64_any(layout_props, layout_contrast, TUBE_LAYOUT_OD_KEYS, &[]).is_some()
                || extract_f64_any(props, contrast, &["tube_od"], &[]).is_some();
            let tube_pitch_hit = tube_child_props.is_some_and(|p| extract_f64_any(p, None, &["pitch", "tube_pitch"], &[]).is_some())
                || extract_f64_any(layout_props, layout_contrast, TUBE_LAYOUT_PITCH_KEYS, &[]).is_some()
                || extract_f64_any(props, contrast, &["tube_pitch"], &[]).is_some();
            let own_holes = extract_f64_any(props, contrast, TUBESHEET_HOLE_COUNT_KEYS, &[]).filter(|v| *v > 0.0);
            let layout_tubes = extract_f64_any(layout_props, layout_contrast, TUBE_LAYOUT_TUBE_COUNT_KEYS, &[]).is_some();
            let holes_hit = own_holes.is_some() || layout_tubes || extract_f64_any(props, contrast, &["hole_count"], &[]).is_some();
            for (field, hit, default) in [
                ("管板换热管外径", tube_od_hit, "19.05"),
                ("管板管心距", tube_pitch_hit, "25"),
                ("管板孔数", holes_hit, "680"),
            ] {
                if !hit {
                    push_warning(
                        report,
                        GhpvImportWarningKind::FieldDefaulted,
                        node_path,
                        format!("{field} 落默认值 {default}（管板自身及同链管排 tube_od/tube_pitch/tube_holes_number/f_tubeNumber 未命中）"),
                    );
                }
            }
        }
        1020 | 1030 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num("封头内径", &["head_diameter", "f_HeadDia", "head_dia", "f_shelldiameter", "inner_dia", "Di"], "1000"),
                    AuditField::num("封头名义厚度", &["head_nominal_thk", "thk", "g_shellthickness", "head_min_thk", "headthkBFforming"], "16"),
                    AuditField::num("封头直边高度", &["ellipskirtlen", "straight_h", "skirt_len"], "25(Di≤2000)/40"),
                    AuditField::text("封头标准", &["ellipstandard", "stand", "standard"], "GB/T 25198-2023"),
                ],
            );
            if part_type == 1030
                && extract_str_any(props, contrast, &["pv_kind"], &["构件类型"]).is_none()
            {
                constants(report, "球形封头(partType 1030) 无 pv_kind 标记，按椭圆封头映射");
            }
            if extract_str_any(props, contrast, &["pv_kind"], &["构件类型"]).as_deref() != Some("SphericalDishedHead")
                && extract_f64_any(props, contrast, &["headthkBFforming"], &[]).is_none()
            {
                constants(report, "封头投料厚度 = 名义厚度 + 2.0（headthkBFforming 未命中）");
            }
            if extract_str_any(props, contrast, &["pv_kind"], &["构件类型"]).as_deref() != Some("SphericalDishedHead")
                && extract_f64_any(props, contrast, &["head_min_thk"], &[]).is_none()
            {
                constants(report, "封头最小成型厚度 = 名义厚度 × 0.85（head_min_thk 未命中）");
            }
        }
        1110 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num("膨胀节公称直径", &["expan_dns", "k_expan_do", "expan_do"], "1000"),
                    AuditField::num("膨胀节壁厚", &["expan_s", "l_expan_s", "thk"], "10"),
                    AuditField::num("膨胀节总长", &["expan_total_length", "o_expan_total_length", "length"], "320"),
                    AuditField::num("膨胀节波数", &["expan_nb", "h_expan_nb"], "2"),
                    AuditField::num("膨胀节波高", &["expan_h", "i_expan_h"], "80"),
                    AuditField::num("膨胀节波距", &["expan_p", "n_expan_p"], "120"),
                    AuditField::text("膨胀节标准", &["expan_standard", "p_expan_standard"], "GB/T 16749-2018"),
                ],
            );
            constants(report, "膨胀节层数固定 1");
        }
        1210 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num("夹套筒体内径", &["h_dj", "f_ds", "InnerShellDsi"], "1200"),
                AuditField::num("夹套筒体壁厚", &["i_tj", "g_ts", "InnerShellts"], "10"),
                AuditField::num("夹套筒体长度", &["ia_Hj", "length"], "2000"),
            ],
        ),
        1280 => {
            audit_fields(
                report,
                node_path,
                props,
                contrast,
                &[
                    AuditField::num("夹套封头直径", &["Jkehab_dj", "Jkehab_di"], "1200"),
                    AuditField::num("夹套封头名义厚度", &["Jkehab_detn", "Jkehab_deti", "headthkBFforming"], "10"),
                    AuditField::num("夹套封头直边高度", &["Jkehab_hj", "Jkehab_hi"], "25"),
                    AuditField::text("夹套封头标准", &["ellipstandard"], "GB/T 25198-2023"),
                ],
            );
            if extract_f64_any(props, contrast, &["Jkehab_minthk"], &[]).is_none() {
                constants(report, "夹套封头最小成型厚度 = 名义厚度 × 0.85（Jkehab_minthk 未命中）");
            }
        }
        1260 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num("三通内径", &["id1", "Tees_d0", "DN", "Tees_dn"], "100"),
                AuditField::num("三通壁厚", &["thk1", "Tees_t0"], "6"),
                AuditField::num("三通长度", &["length1", "Tees_c1"], "150"),
            ],
        ),
        1270 => audit_fields(
            report,
            node_path,
            props,
            contrast,
            &[
                AuditField::num("虚拟筒体内径", &["vshell_id"], "300"),
                AuditField::num("虚拟筒体壁厚", &["vshell_thk"], "10"),
                AuditField::num("虚拟筒体长度", &["vshell_length"], "200"),
            ],
        ),
        _ => {}
    }
}

/// 审计附件节点（kind=3）：未识别类型 / 字段默认值 / 假定常数
fn audit_attachment_node(
    report: &mut GhpvImportReport,
    chain_path: &str,
    node: &GhpvNode,
    is_parent_head: bool,
) {
    report.stats.attachment_count += 1;
    let part_type = node.part_type.unwrap_or(3030);
    let empty = HashMap::new();
    let props = node.additional_data.as_ref().unwrap_or(&empty);
    let contrast = node.contrast.as_ref();
    let name = node.name.as_deref().unwrap_or("");
    let node_path = format!("{chain_path}/{name}");
    let part_key = node.part_key.as_deref().unwrap_or("");
    if META_ATTACHMENT_PART_TYPES.contains(&part_type) {
        return;
    }
    if !KNOWN_ATTACHMENT_PART_TYPES.contains(&part_type) {
        report.stats.unknown_attachment_count += 1;
        push_warning(
            report,
            GhpvImportWarningKind::UnknownPartType,
            &node_path,
            format!(
                "附件 partType={part_type} partKey={part_key} 未映射，保留占位 DN50 PN2.5 接管并在构件名加后缀"
            ),
        );
        return;
    }
    let constants = |report: &mut GhpvImportReport, detail: &str| {
        push_warning(report, GhpvImportWarningKind::ConstantAssumed, &node_path, detail.to_string());
    };
    let sub_nodes = node.children.as_deref().unwrap_or_default();
    match part_type {
        3030 => {
            let raw_pn = extract_f64_any(props, contrast, &["sso_pn", "pn", "att_gbfl_pn"], &["公称压力", "压力等级", "PN"]);
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[
                    AuditField::num("接管 DN", &["sso_dns", "dn", "att_gbfl_dn"], "50"),
                    AuditField::num("接管方位角", &["att_gbfl_alf", "alf", "angle"], "0"),
                    AuditField::num("接管外伸 L1", &["center_projection_mm", "att_gbfl_outl", "L1", "outl", "projection"], "250"),
                    AuditField::text("法兰标准", NOZZLE_FLANGE_STANDARD_KEYS, "HG/T 20592-2009(NozzleFlangeSpec 默认)"),
                    AuditField::text("法兰材料", NOZZLE_FLANGE_MATERIAL_KEYS, "空(沿用接管材质)"),
                    AuditField::num("偏心距 E", NOZZLE_ECCENTRICITY_KEYS, "0"),
                    AuditField::text("配对法兰盖", NOZZLE_BLIND_FLANGE_KEYS, "false"),
                    AuditField::text("弯头", NOZZLE_ELBOW_KEYS, "false"),
                ],
            );
            let is_head_nozzle = is_parent_head
                || extract_str_any(props, contrast, &["rgNozzleFlangePosition"], &[])
                    .is_some_and(|v| v == "1");
            if extract_nozzle_axial_offset(props, contrast, is_head_nozzle).is_none() {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "接管轴向定位 落默认值 按序号推断（att_gbfl_startl/startl/axial_loc 未命中）".to_string(),
                );
            }
            if extract_f64_any(props, contrast, NOZZLE_INTERNAL_PROJECTION_KEYS, &["内伸长度L2", "内伸长度"]).is_none() {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "内伸长度 L2 落默认值 0（att_gbfl_inl/att_gbfl_l2 未命中）".to_string(),
                );
            }
            if raw_pn.is_none() {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "接管 PN 落默认值 1.6（sso_pn/pn/att_gbfl_pn 未命中）".to_string(),
                );
            } else if let Some(raw) = raw_pn {
                let (mpa, note) = nozzle_pressure_to_mpa(raw);
                if let Some(note) = note {
                    constants(report, &format!("接管 PN {raw} → {mpa:.3} MPa：{note}"));
                }
            }
            let type_face = extract_flange_type_and_face(props, contrast).is_some();
            // 补强圈材料：仅当节点带补强圈（att_gbfl_reintp≠0 或 att_gbfl_padod 非空）而材料键缺失时才告警
            let has_repad = extract_str_any(props, contrast, &["att_gbfl_reintp"], &[])
                .is_some_and(|v| v != "0")
                || extract_str_any(props, contrast, &["att_gbfl_padod"], &[]).is_some();
            if has_repad && !AuditField::text("补强圈材料", NOZZLE_REPAD_MATERIAL_KEYS, "空").hit(props, contrast) {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "补强圈材料 落默认值 空（ReinforcingPad_mt/att_gbfl_rmat 未命中）".to_string(),
                );
            }
            let type_hit = AuditField::text("法兰型式", NOZZLE_FLANGE_TYPE_KEYS, "WN").hit(props, contrast);
            let face_hit = AuditField::text("密封面", NOZZLE_FLANGE_FACING_KEYS, "RF").hit(props, contrast);
            if !(type_face || type_hit) {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "法兰型式 落默认值 WN（att_gbfl_tpandface / att_gbfl_type 未命中）".to_string(),
                );
            }
            if !(type_face || face_hit) {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "密封面 落默认值 RF（att_gbfl_tpandface / att_gbfl_face 未命中）".to_string(),
                );
            }
            let pipe_thk_hit = sub_nodes.iter().any(|sub| {
                sub.additional_data
                    .as_ref()
                    .is_some_and(|p| extract_f64_by_label_or_key(p, "g_PipeThickness", "接管壁厚").or_else(|| extract_f64(p, "thk")).is_some())
            }) || AuditField::num("接管壁厚", &["abt", "thk", "wall_thk", "pipe_thk"], "6").hit(props, contrast);
            if !pipe_thk_hit {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "接管壁厚 落默认值 6（子节点 g_PipeThickness 及 abt/thk 未命中）".to_string(),
                );
            }
            // Class 等级：旧键命中或 PN 原值≥100（Class 磅级规则）即为有值；PN 系列为 None 属预期，不告警
            let class_hit = AuditField::text("Class 等级", NOZZLE_CLASS_KEYS, "None").hit(props, contrast);
            if let Some(raw) = raw_pn.filter(|p| *p >= 100.0)
                && !class_hit
            {
                constants(
                    report,
                    &format!("Class 等级 {} 取自 sso_pn 原值（≥100 视为 Class 磅级的规则）", raw.round()),
                );
            }
        }
        3050 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[
                    AuditField::num("鞍座底板宽度", &["j_BaseplateWidth", "az_b1", "width"], "220"),
                    AuditField::num("鞍座包角", &["az_coverang", "wrap_angle"], "120"),
                    AuditField::num("鞍座定位", &["p_SaddleLoc", "az_loc", "saddle_loc"], "按母壳长度 20%/80% 推断"),
                    AuditField::text("鞍座型式", &["g_Specification", "saddle_type"], "SaddleDetailSpec 默认"),
                ],
            );
            if extract_f64_any(
                props,
                contrast,
                &["center_h", "center_height_mm", "az_h"],
                &["鞍座中心高", "中心高"],
            )
            .is_none()
            {
                constants(report, "鞍座中心高按母壳外半径+200（无母壳半径时 1100）推断");
            }
        }
        3140 => {
            let tube_props = sub_nodes
                .iter()
                .find(|s| s.name.as_deref() == Some("换热管"))
                .and_then(|s| s.additional_data.as_ref());
            let tube_od_hit = tube_props.is_some_and(|p| extract_f64_any(p, None, &["f_TubeOd", "od", "tube_od"], &[]).is_some())
                || AuditField::num("换热管外径", TUBE_LAYOUT_OD_KEYS, "19.05").hit(props, contrast);
            let length_hit = tube_props.is_some_and(|p| extract_f64_any(p, None, &["h_TubeLength", "length", "tube_len"], &[]).is_some());
            let pitch_hit = tube_props.is_some_and(|p| extract_f64_any(p, None, &["pitch", "tube_pitch"], &[]).is_some())
                || AuditField::num("管心距", TUBE_LAYOUT_PITCH_KEYS, "25").hit(props, contrast);
            let baffle_hit = tube_props.is_some_and(|p| extract_f64_any(p, None, &["baffle_count"], &[]).is_some())
                || AuditField::num("折流板数", &["BaffleA_number", "BaffleB_number", "BaffleC_number"], "10").hit(props, contrast);
            let limit_hit = tube_props.is_some_and(|p| extract_f64_any(p, None, &["outer_limit_dia_mm"], &[]).is_some())
                || AuditField::num("布管限定圆", TUBE_LAYOUT_LIMIT_KEYS, "1000").hit(props, contrast);
            for (field, hit, default) in [
                ("换热管外径", tube_od_hit, "19.05"),
                ("换热管长度", length_hit, "4877"),
                ("管心距", pitch_hit, "25"),
                ("折流板数", baffle_hit, "10"),
                ("布管限定圆", limit_hit, "1000"),
                ("拉杆数量", AuditField::text("拉杆数量", TUBE_LAYOUT_TIE_ROD_COUNT_KEYS, "12").hit(props, contrast), "12"),
                ("拉杆直径", AuditField::num("拉杆直径", TUBE_LAYOUT_TIE_ROD_DIA_KEYS, "12").hit(props, contrast), "12"),
                ("管束排列", AuditField::text("管束排列", TUBE_LAYOUT_PATTERN_KEYS, "正三角形30°").hit(props, contrast), "正三角形30°"),
                ("管束型式", AuditField::text("管束型式", TUBE_LAYOUT_TYPE_KEYS, "固定管板").hit(props, contrast), "固定管板"),
            ] {
                if !hit {
                    push_warning(
                        report,
                        GhpvImportWarningKind::FieldDefaulted,
                        &node_path,
                        format!("{field} 落默认值 {default}（管排 contrast 真实键未命中）"),
                    );
                }
            }
            constants(report, "折流板切口 0.25、分程数 0 为常数");
        }
        3010 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[
                    AuditField::num("支腿高度", &["leg_H0", "l_leg_H0", "leg_h", "height"], "1000"),
                    AuditField::num("支腿数量", &["leg_num", "leg_count", "count"], "4"),
                    AuditField::num("支腿型材规格", &["leg_aq", "leg_ax", "leg_bb", "section_size"], "114"),
                    AuditField::num("支腿轴向位置", &["leg_toweldline", "axial_offset"], "200"),
                    AuditField::num("支腿起始角度", &["leg_startangle", "ga_StartAngle", "start_angle"], "45"),
                ],
            );
            let has_type = extract_str_any(props, contrast, &["LegType", "leg_type"], &[]).is_some();
            let has_pad = extract_str_any(props, contrast, &["leg_withPad", "has_repad"], &["带垫板"]).is_some();
            if !(has_type && has_pad) {
                constants(report, "支腿型式或垫板未命中真实键，按名称/默认值回退");
            }
        }
        3020 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[
                    AuditField::num("耳座定位", &["ear_lug_position", "gb_EarPosition", "axial_loc"], "800"),
                    AuditField::num("耳座数量", &["ear_lug_count", "lug_count", "count"], "4"),
                    AuditField::num("耳座起始角度", &["ear_lug_start_angle", "ga_StartAngle", "start_angle"], "45"),
                ],
            );
            constants(report, "耳座默认无长圆孔");
        }
        3060 | 3110 | 3340 | 3350 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[AuditField::num(
                    "吊耳额定吊重",
                    &["i_LiftingWeight", "sp_LiftingLoad", "lp_ratedWeight", "tl_ratedWeight", "load_ton"],
                    "10",
                )],
            );
            let has_direct_loc = extract_f64_any(
                props,
                contrast,
                &["ax_loc", "lp_startl", "tl_startl", "sp_startl", "axial_offset"],
                &["轴向位置", "安装位置"],
            )
            .is_some();
            let has_shh_loc = extract_f64_any(props, contrast, &["sp_h"], &[]).is_some()
                && extract_f64_any(props, contrast, &["sp_shh"], &[]).is_some();
            let has_loc = has_direct_loc || has_shh_loc;
            let has_ang = extract_f64_any(
                props,
                contrast,
                &["ax_alf", "lp_angle2", "tl_angle", "sp_start_angle", "start_angle"],
                &["起始角度", "角度"],
            )
            .is_some();
            let has_proj = extract_f64_any(
                props,
                contrast,
                &["ax_l", "sp_l2", "lp_L", "tl_L", "projection_mm"],
                &["外伸长度"],
            )
            .is_some();
            if !(has_loc && has_ang && has_proj) {
                constants(report, "吊耳定位/角度/外伸或数量局部按默认值回退");
            }
        }
        3070 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[AuditField::text("加强圈规格", &["g_size", "sr_size", "sr_DB", "size"], "120×12")],
            );
            if extract_str_any(props, contrast, &["sr_E", "axial_offset"], &["轴向位置"])
                .and_then(|s| parse_first_f64_str(&s))
                .is_none()
            {
                constants(report, "加强圈轴向位置固定 500");
            }
        }
        3160 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[
                    AuditField::num("支座高度", &["l_bs_h", "la_bs_h", "support_h"], "350"),
                    AuditField::num("支座起始角度", &["m_bs_startangle", "start_angle"], "30"),
                ],
            );
            constants(report, "支座数量 4、底板宽 200、轴向 250、垫板 true 为常数");
        }
        3190 => {
            let has_any = extract_f64_any(props, contrast, &["np_loc", "axial_offset"], &["轴向位置"]).is_some()
                || extract_f64_any(props, contrast, &["np_angle", "angle"], &["方位角", "角度"]).is_some()
                || extract_f64_any(props, contrast, &["np_H", "ea_tt", "insulation_thk"], &["保温厚度"]).is_some();
            if !has_any {
                constants(report, "铭牌轴向 1200、角度 0、保温 60、接地 true 为常数");
            }
        }
        3240 | 3270 => {
            audit_fields(
                report,
                &node_path,
                props,
                contrast,
                &[
                    AuditField::num("梯子起始标高", &["g_startHeight", "start_h"], "0"),
                    AuditField::num("梯子结束标高", &["h_endHeight", "end_h"], "4000"),
                    AuditField::num("梯宽", &["ld_W", "width"], "500"),
                ],
            );
            let has_ang = if part_type == 3270 {
                extract_f64_any(props, contrast, &["ec_Yp", "ld_Yp"], &[]).is_some()
            } else {
                extract_f64_any(props, contrast, &["ed_angle", "ld_angle", "angle"], &["起始角度", "角度"])
                    .is_some()
            };
            let has_cage = extract_str_any(props, contrast, &["ld_isHavePCH", "has_safety_cage"], &[]).is_some();
            if !(has_ang && has_cage) {
                constants(report, "梯子角度或安全笼未命中真实键，按高差/默认值推断");
            }
        }
        3250 | 3260 | 3520 => {
            let is_horizontal_vessel = part_type == 3520;
            let mut fields = vec![AuditField::num(
                "平台标高",
                &["g_startHeight", "f_Distance", "HCP_H", "hc_height", "hd_EL", "platform_h"],
                if is_horizontal_vessel { "700" } else { "3000" },
            )];
            if !is_horizontal_vessel {
                fields.push(AuditField::num("平台起始角度", &["ed_angle", "j_angle", "start_angle"], "0"));
                fields.push(AuditField::num("平台结束角度", &["eda_endAngle", "end_angle"], "起始+135"));
            }
            let width_hit = (is_horizontal_vessel
                && extract_str_any(props, contrast, &["HCP_platformInformation"], &[])
                    .and_then(|s| parse_hcp_platform_width(&s))
                    .is_some())
                || AuditField::num("平台宽度", &["i_W", "g_W1", "HCP_dpLength", "width"], "1000")
                    .hit(props, contrast);
            audit_fields(report, &node_path, props, contrast, &fields);
            if !width_hit {
                push_warning(
                    report,
                    GhpvImportWarningKind::FieldDefaulted,
                    &node_path,
                    "平台宽度 落默认值 1000（HCP_platformInformation/i_W/g_W1 未命中）".to_string(),
                );
            }
            if extract_f64_any(
                props,
                contrast,
                &["ld_hrHeight", "guardrail_h"],
                &["护栏高度"],
            )
            .is_none()
            {
                constants(report, "平台护栏高度固定 1050");
            }
        }
        3310 | 3510 => audit_fields(
            report,
            &node_path,
            props,
            contrast,
            &[
                AuditField::num("托架轴向定位", &["HCPS_X1", "h_lc"], "1000"),
                AuditField::num("托架宽度", &["HCPS_W", "j_W"], "300"),
                AuditField::num("托架高度", &["i_H", "HCPS_Length2"], "400"),
            ],
        ),
        3320 => {
            let has_real = extract_str_any(props, contrast, &["n_h", "insu_h1", "axial_start"], &[])
                .and_then(|s| parse_first_f64_str(&s))
                .is_some()
                || extract_f64_any(
                    props,
                    contrast,
                    &["insu_count", "ring_count", "i_w", "insu_detsi", "ia_t1"],
                    &[],
                )
                .is_some();
            if !has_real {
                constants(report, "保温支承圈起始 1000/3 圈/间距 2500/60×6 为常数");
            }
        }
        3390 => {
            let has_real = extract_f64_any(
                props,
                contrast,
                &["ine", "oute", "pipeD", "coil_D", "pipet", "abt", "pipeDistance"],
                &["入口定位", "出口定位"],
            )
            .is_some();
            if !has_real {
                constants(report, "盘管半管/起始 300/长 1800/DN80/厚 5/螺距 140 为常数");
            }
        }
        _ => {}
    }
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
    let has_explicit_design_p_a = root_node
        .contrast
        .as_ref()
        .and_then(|c| c.get("DesignPressureA"))
        .and_then(|s| parse_first_f64_str(s))
        .is_some();
    if let Some(contrast) = &root_node.contrast {
        let get_nonempty = |k: &str| -> Option<String> {
            contrast
                .get(k)
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        };
        let get_f64 = |k: &str| -> Option<f64> {
            get_nonempty(k).and_then(|s| parse_first_f64_str(&s))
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
        bridge_ghpv_root_engineering_params(&mut meta, contrast);
    }

    // R4：往返保留 GHPV 原生元数据（itemno / appVersion / createdBy / created / modified）→ extra_params（键前缀 GHPV.），
    // 导出时优先读回，避免被文件名 / 固定版本号覆盖
    if let Some(itemno) = root_node
        .contrast
        .as_ref()
        .and_then(|c| c.get("itemno"))
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        meta.extra_params
            .insert("GHPV.itemno".to_string(), itemno.to_string());
    }
    if let Some(header) = root_json.header.as_ref() {
        let mut keep = |key: &str, value: Option<&String>| {
            if let Some(v) = value.map(|s| s.trim()).filter(|s| !s.is_empty()) {
                meta.extra_params.insert(key.to_string(), v.to_string());
            }
        };
        keep("GHPV.appVersion", header.app_version.as_ref());
        keep("GHPV.createdBy", header.created_by.as_ref());
        keep("GHPV.created", header.created.as_ref());
        keep("GHPV.modified", header.modified.as_ref());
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
            let (orientation, custom_frame) = resolve_ghpv_assembly_frame(
                &ap_name,
                ap_node.ax3_dir.map(GhpvPoint3::to_array),
                ap_node.ax3_x_dir.map(GhpvPoint3::to_array),
            );
            let mut origin_mm = ap_node
                .ax3_loc
                .map(GhpvPoint3::to_array)
                .or_else(|| parse_ap_origin_from_name(&ap_name))
                .unwrap_or([0.0, 0.0, 0.0]);

            let mut main_chain = Vec::new();
            let mut raw_main_locs: Vec<Option<[f64; 3]>> = Vec::new();
            let sub_nodes = ap_node.children.unwrap_or_default();
            let total_subs = sub_nodes.len();

            for (idx, comp_chain_node) in sub_nodes.iter().enumerate() {
                // comp_chain_node (partType=1000, kind=1) 下挂主构件 (kind=2) 与附属件 (kind=3)
                let mut extracted_stds: Vec<(NodeId, String)> = Vec::new();
                let mut extracted_meta_extras: Vec<(String, String)> = Vec::new();
                if let Some(main_comp) = convert_component_node_full(
                    comp_chain_node,
                    idx,
                    total_subs,
                    &mut alloc_id,
                    &mut extracted_stds,
                    &mut extracted_meta_extras,
                ) {
                    // 保留高惠模型主构件与附属件自带的执行标准字段 → __std.{node_id}（构造期一一对应，避免 zip 错位）
                    for (nid, std_val) in extracted_stds {
                        meta.extra_params.insert(format!("__std.{nid}"), std_val);
                    }
                    // 将高惠非实体元数据附件（液位/保温层/液位标尺/焊缝线）归集为项目工程参数
                    for (ek, ev) in extracted_meta_extras {
                        if ek == "保温层厚度(mm)" {
                            let has_pos_insul = meta
                                .extra_params
                                .get("保温层厚度(mm)")
                                .and_then(|s| parse_first_f64_str(s))
                                .is_some_and(|v| v > 0.0);
                            if !has_pos_insul {
                                meta.extra_params.insert(ek, ev);
                            }
                        } else {
                            meta.extra_params.insert(ek, ev);
                        }
                    }
                    let raw_loc = comp_chain_node
                        .children
                        .as_deref()
                        .and_then(|kids| kids.iter().find(|n| n.kind == Some(2)))
                        .and_then(|m| m.ax3_loc)
                        .map(GhpvPoint3::to_array);
                    raw_main_locs.push(raw_loc);
                    main_chain.push(main_comp);
                }
            }

            // 高惠切线基准对齐：若首件为左/下封头（flipped=true）且与紧邻第二件共享同一 ax3_Loc，
            // 说明高惠原点定在封头切线（封头向 -axis_dir 凸出），将装配点起点沿 -axis_dir 回退一个封头总高
            let mut ap = AssemblyPoint {
                id: alloc_id(),
                name: ap_name,
                origin_mm,
                orientation,
                custom_frame,
                main_chain,
            };
            if ap.main_chain.len() >= 2
                && matches!(
                    ap.main_chain[0].kind,
                    MainComponentKind::EllipticalHead { flipped: true, .. }
                        | MainComponentKind::SphericalDishedHead { flipped: true, .. }
                )
                && let (Some(loc0), Some(loc1)) = (raw_main_locs[0], raw_main_locs[1])
            {
                let dist_sq = (loc0[0] - loc1[0]).powi(2)
                    + (loc0[1] - loc1[1]).powi(2)
                    + (loc0[2] - loc1[2]).powi(2);
                if dist_sq < 1.0 {
                    let (_, _, axis) = ap.world_axes();
                    let adv = ap.main_chain[0].kind.axial_advance_mm();
                    origin_mm[0] -= axis[0] * adv;
                    origin_mm[1] -= axis[1] * adv;
                    origin_mm[2] -= axis[2] * adv;
                    ap.origin_mm = origin_mm;
                }
            }

            assemblies.push(ap);
        }
    }

    // 若无明确装配点，回退为单装配点承载
    if assemblies.is_empty() {
        assemblies.push(AssemblyPoint {
            id: alloc_id(),
            name: "装配点1(X:0 Y:0 Z:0 卧)".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Horizontal,
            custom_frame: None,
            main_chain: Vec::new(),
        });
    }

    // 仅当根节点未显式提供 DesignPressureA 时，才由设备法兰公称压力推断默认设计压力
    if !has_explicit_design_p_a {
        for ap in &assemblies {
            for mc in &ap.main_chain {
                if let MainComponentKind::EquipmentFlange { pn_mpa, .. } = mc.kind
                    && pn_mpa > meta.design_pressure_a_mpa
                {
                    meta.design_pressure_a_mpa = pn_mpa;
                }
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

/// 将高惠根 `contrast` 中的风压/地面粗糙度/抗震设防/保温/焊接/无损检测/油漆规范桥接为 HuyangPV 标准中文键
fn bridge_ghpv_root_engineering_params(
    meta: &mut ProjectMeta,
    contrast: &HashMap<String, String>,
) {
    let get = |k: &str| -> Option<&str> {
        contrast
            .get(k)
            .map(String::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
    };
    if let Some(raw_wind) = get("BASEWINDPRESSURE")
        && let Some(val) = parse_first_f64_str(raw_wind)
    {
        let pa = if val > 0.0 && val < 10.0 {
            val * 1000.0
        } else {
            val
        };
        let formatted = if (pa.fract()).abs() < 1e-6 {
            format!("{pa:.0}")
        } else {
            format!("{pa:.1}")
        };
        meta.extra_params
            .insert("基本风压Po(Pa)".to_string(), formatted);
    }
    if let Some(rough) = get("GROUNDROUGHNESSCLASS") {
        let normalized = if rough.ends_with('类') {
            rough.to_string()
        } else {
            format!("{rough}类")
        };
        meta.extra_params
            .insert("地面粗糙度类别".to_string(), normalized);
    }
    if let Some(seis) = get("SEISMICINTENSITY") {
        meta.extra_params
            .insert("抗震设防烈度".to_string(), seis.to_string());
    }
    if let Some(thk) = get("insuthicknessA")
        .and_then(parse_first_f64_str)
        .filter(|&v| v > 0.0)
        .or_else(|| {
            get("InsulationLayerA")
                .and_then(parse_first_f64_str)
                // 仅当数值 >= 10mm 时视作毫米厚度，规避高惠 "0"/"1" 保温开关
                .filter(|&v| v >= 10.0)
        })
    {
        meta.extra_params
            .insert("保温层厚度(mm)".to_string(), format!("{thk}"));
    }
    if let Some(sc) = get("siteclass")
        && sc != "/"
    {
        let normalized = if sc.ends_with('类') || sc.contains('0') {
            sc.to_string()
        } else {
            format!("{sc}类")
        };
        meta.extra_params.insert("场地类别".to_string(), normalized);
    }
    for (gh_key, cn_key) in [
        ("WorkingPressureA", "工作压力(MPa)"),
        ("WorkingTemperatureA", "工作温度(℃)"),
        ("fillfactorA", "充装系数"),
        ("pwhtA", "焊后热处理"),
        ("FLUIDPROPERTYANDTYPEA", "介质特性"),
        ("REGULATIONCN", "安全技术规范"),
        ("SNOWLOAD", "基本雪压(Pa)"),
        ("ProjectName", "项目名称"),
        ("Unit", "装置名称"),
        ("workarea", "工段"),
        ("jobno", "工程号"),
        ("drawingNO", "图号"),
        ("dwgdesign", "设计人"),
        ("dwgckd", "校核人"),
        ("dwgdiscapp", "审核人"),
        ("dwgdescription", "出图阶段"),
    ] {
        if let Some(v) = get(gh_key)
            && v != "/"
        {
            meta.extra_params.insert(cn_key.to_string(), v.to_string());
        }
    }
    // 从高惠根 contrast 自动同步设备主材预设（壳体/接管/锻件/紧固件/垫片/支座/换热管）
    if let Some(v) = get("mtplatenameA")
        && v != "/"
    {
        meta.material_preset.shell_plate = v.to_string();
    }
    if let Some(v) = get("mtpipenameA")
        && v != "/"
    {
        meta.material_preset.nozzle_pipe = v.to_string();
    }
    if let Some(name) = get("mtforgingnameA").or_else(|| get("mtvessleflangenameA"))
        && name != "/"
    {
        let mut forging = name.to_string();
        if let Some(cls) = get("mtforgingclassA") {
            let has_roman = forging.contains('I')
                || forging.contains('Ⅰ')
                || forging.contains('Ⅱ')
                || forging.contains('Ⅲ');
            let is_ss_or_asme = forging.starts_with("S304")
                || forging.starts_with("S316")
                || forging.starts_with("SA-");
            if !has_roman && !is_ss_or_asme && matches!(cls, "Ⅰ" | "Ⅱ" | "Ⅲ") {
                forging.push_str(cls);
            }
        }
        meta.material_preset.flange_forging = forging;
    }
    if let Some(v) = get("mtstudnameA")
        && v != "/"
    {
        meta.material_preset.fastener_bolt = v.to_string();
    }
    if let Some(v) = get("mtgasketnameA")
        && v != "/"
    {
        meta.material_preset.gasket = v.to_string();
    }
    if let Some(v) = get("mtstructureplatenameA")
        && v != "/"
    {
        meta.material_preset.support_steel = v.to_string();
    }
    if let Some(v) = get("mtTube_Name")
        && v != "/"
    {
        meta.material_preset.internal_part = v.to_string();
    }
    if let Some(weld_mat) = get("WELDMATERIALSPEC1") {
        meta.extra_params
            .insert("焊材标准".to_string(), weld_mat.to_string());
    }
    if let Some(weld_proc) = get("WELDMATERIALSPEC2") {
        meta.extra_params
            .insert("焊接规程".to_string(), weld_proc.to_string());
    }
    if let Some(paint) = get("PAINTINGTRANSPORTATION") {
        meta.extra_params
            .insert("油漆包装运输".to_string(), paint.to_string());
    }
    let method = get("NDEmethod1A").unwrap_or("");
    let pct = get("NDEpercent1A").unwrap_or("");
    let std = get("NDEstd1A").unwrap_or("");
    let tech = get("NDEtechgrd1A").unwrap_or("");
    let crit = get("NDEaccecrit1A").unwrap_or("");
    if !(method.is_empty() && pct.is_empty() && std.is_empty() && tech.is_empty() && crit.is_empty()) {
        let left = [method, pct]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let tech_str = if tech.is_empty() {
            String::new()
        } else if tech.contains('级') {
            tech.to_string()
        } else {
            format!("{tech}级")
        };
        let crit_str = if crit.is_empty() {
            String::new()
        } else if crit.contains('级') {
            crit.to_string()
        } else {
            format!("{crit}级合格")
        };
        let right = [std, tech_str.as_str(), crit_str.as_str()]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" ");
        let combined = match (left.is_empty(), right.is_empty()) {
            (false, false) => format!("{left} | {right}"),
            (false, true) => left,
            (true, false) => right,
            (true, true) => String::new(),
        };
        if !combined.is_empty() {
            meta.extra_params.insert("无损检测要求".to_string(), combined);
        }
    }
}

/// 将高惠非实体/标注型附件（3580 保温 / 3570 介质液位 / 3660 五级液位标尺 / 3130 焊缝线）归集为文档工程参数
fn collect_meta_attachment(node: &GhpvNode, out: &mut Vec<(String, String)>) {
    let pt = node.part_type.unwrap_or(0);
    let props = node.additional_data.as_ref();
    let empty = HashMap::new();
    let props_ref = props.unwrap_or(&empty);
    let contrast = node.contrast.as_ref();
    let raw_name = node
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("未命名");
    match pt {
        3580 => {
            let thk = extract_f64_any(props_ref, contrast, &["insul_thk", "thk"], &["保温厚度"]);
            let den = extract_f64_any(props_ref, contrast, &["insul_density", "density"], &["密度"]);
            let h = extract_f64_any(props_ref, contrast, &["insul_height", "height"], &["高度"]);
            let mut desc = Vec::new();
            if let Some(t) = thk {
                desc.push(format!("厚={t:.1}mm"));
                if t > 0.0 {
                    out.push(("保温层厚度(mm)".to_string(), format!("{t}")));
                }
            }
            if let Some(d) = den {
                desc.push(format!("密度={d:.3}"));
            }
            if let Some(hv) = h {
                desc.push(format!("覆盖高={hv:.0}mm"));
            }
            let val = if desc.is_empty() {
                format_ghpv_metadata_summary(node, props_ref, pt)
            } else {
                desc.join(", ")
            };
            out.push((format!("高惠.保温层.{raw_name}"), val));
        }
        3570 => {
            let liq = extract_str_any(props_ref, contrast, &["liq_name"], &["介质名称"])
                .unwrap_or_else(|| raw_name.to_string());
            let h = extract_f64_any(props_ref, contrast, &["liq_height", "H"], &["液位高度"]);
            let den = extract_f64_any(
                props_ref,
                contrast,
                &["liq_density", "MaterialDensity"],
                &["密度(t/m3)"],
            );
            let mut parts = vec![liq];
            if let Some(hv) = h {
                parts.push(format!("H={hv:.1}mm"));
            }
            if let Some(d) = den {
                parts.push(format!("ρ={d:.3}t/m³"));
            }
            out.push((format!("高惠.工作液位.{raw_name}"), parts.join(" ")));
        }
        3660 => {
            let mut levels = Vec::new();
            for (tag, keys, labels) in [
                ("HHLL", &["Lqdl_hhll"][..], &["高高液位"][..]),
                ("HLL", &["Lqdl_hll"][..], &["高液位"][..]),
                ("NLL", &["Lqdl_nll"][..], &["正常液位"][..]),
                ("LLL", &["Lqdl_lll"][..], &["低液位"][..]),
                ("LLLL", &["Lqdl_llll"][..], &["低低液位"][..]),
            ] {
                if let Some(v) = extract_f64_any(props_ref, contrast, keys, labels) {
                    levels.push(format!("{tag}={v:.0}"));
                }
            }
            let val = if levels.is_empty() {
                "已标注液位标尺".to_string()
            } else {
                levels.join(" / ")
            };
            out.push(("高惠.五级液位(mm)".to_string(), val));
        }
        3130 => {
            let len = extract_str_any(props_ref, contrast, &["g_sunLength"], &["焊缝总长(m)"]);
            let desc = extract_str_any(props_ref, contrast, &["f_describe"], &["坡口描述"]);
            let groove = extract_str_any(props_ref, contrast, &["g_groove"], &["内外坡口"]);
            let mut parts = Vec::new();
            if let Some(l) = len {
                parts.push(format!("总长={l}m"));
            }
            if let Some(d) = desc {
                parts.push(d);
            }
            if let Some(g) = groove {
                parts.push(g);
            }
            let val = if parts.is_empty() {
                "焊缝分布统计".to_string()
            } else {
                parts.join(" | ")
            };
            out.push((format!("高惠.焊缝汇总.{raw_name}"), val));
        }
        _ => {}
    }
}

/// 将构件链节点（kind=1）下的主要部件（kind=2）与附属部件（kind=3）整合为 `MainComponent`
#[cfg_attr(not(test), allow(dead_code))]
fn convert_component_node<F: FnMut() -> NodeId>(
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
fn convert_component_node_full<F: FnMut() -> NodeId>(
    chain_node: &GhpvNode,
    idx: usize,
    total: usize,
    alloc_id: &mut F,
    extracted_stds: &mut Vec<(NodeId, String)>,
    extracted_meta_extras: &mut Vec<(String, String)>,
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
        // 1170: 储罐罐底 (TankBottom)——真实键 tkbt_D / tkbt_BottomTHK / tkbt_AnnularTHK 优先
        1170 => {
            let diameter_mm = extract_f64_any(
                &props,
                contrast,
                TANK_BOTTOM_DIAMETER_KEYS,
                &["储罐内径", "内径"],
            )
            .unwrap_or(3000.0);
            let plate_thickness_mm = extract_f64_any(
                &props,
                contrast,
                TANK_BOTTOM_PLATE_KEYS,
                &["厚度", "壁厚"],
            )
            .unwrap_or(8.0);
            let annular_ring_thickness_mm = extract_f64_any(
                &props,
                contrast,
                TANK_BOTTOM_ANNULAR_KEYS,
                &["环板厚度"],
            )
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
            let roof_kind = match extract_str_any(
                &props,
                contrast,
                TANK_ROOF_TYPE_KEYS,
                &["罐顶型式"],
            )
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
            // R2：螺栓座型式与筋板/盖板/垫板细节优先取高惠真实键，未命中时沿用模型默认
            let chair_default = SkirtChairSpec::default();
            let same_cap_width = extract_str_any(
                &props,
                contrast,
                &["skirt_samewidth"],
                &["盖板同宽"],
            )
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
            MainComponentKind::Gasket {
                inner_diameter_mm,
                outer_diameter_mm,
                thickness_mm,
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
            let layout_tube_od = tube_child_props.and_then(|p| {
                extract_f64_any(p, None, &["f_TubeOd", "od", "tube_od"], &["换热管直径", "管外径"])
            })
            .or_else(|| {
                extract_f64_any(layout_props, layout_contrast, TUBE_LAYOUT_OD_KEYS, &["换热管直径"])
            });
            let layout_tube_pitch = tube_child_props
                .and_then(|p| extract_f64_any(p, None, &["pitch", "tube_pitch"], &["管心距"]))
                .or_else(|| {
                    extract_f64_any(layout_props, layout_contrast, TUBE_LAYOUT_PITCH_KEYS, &["管心距"])
                });
            let tube_od_mm = layout_tube_od
                .or_else(|| extract_f64_any(&props, contrast, &["tube_od"], &["换热管外径"]))
                .unwrap_or(19.05);
            let tube_pitch_mm = layout_tube_pitch
                .or_else(|| extract_f64_any(&props, contrast, &["tube_pitch"], &["管心距"]))
                .unwrap_or(25.0);
            let hole_count = extract_f64_any(&props, contrast, TUBESHEET_HOLE_COUNT_KEYS, &["孔数"])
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
            if let Some(att) = convert_attachment_node(
                sub,
                cylinder_len,
                cylinder_radius,
                is_parent_head,
                att_idx,
                alloc_id,
            ) {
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
    if let Some(m_std) = extract_str_any(
        &props,
        contrast,
        &["stand", "standard", "ellipstandard", "expan_standard", "p_expan_standard"],
        &["执行标准", "标准"],
    ) && !m_std.trim().is_empty()
    {
        extracted_stds.push((main_id, m_std.trim().to_string()));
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

/// 将附属件节点（kind=3）转换为 `Attachment`
fn convert_attachment_node<F: FnMut() -> NodeId>(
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
#[cfg(test)]
mod ghpv_import_tests {
    use super::*;
    use std::io::Write;

    /// 以内嵌 JSON 构造仅含 `document.json` 的 `.ghpv`（ZIP）夹具
    fn fixture_zip(root_json: serde_json::Value) -> Result<Vec<u8>, StorageError> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        zip.start_file("document.json", SimpleFileOptions::default())
            .map_err(|e| StorageError::Ghpv(format!("创建夹具条目失败: {e}")))?;
        zip.write_all(root_json.to_string().as_bytes())
            .map_err(|e| StorageError::Io(format!("写入夹具失败: {e}")))?;
        let cursor = zip
            .finish()
            .map_err(|e| StorageError::Ghpv(format!("封装夹具失败: {e}")))?;
        Ok(cursor.into_inner())
    }

    /// 构造 GHPV 节点 JSON（additionalData 值形如 `{name, value}`，与原生格式一致）
    fn node(
        part_type: u32,
        kind: u32,
        name: &str,
        part_key: &str,
        additional: &[(&str, &str)],
        contrast: &[(&str, &str)],
        children: Vec<serde_json::Value>,
    ) -> serde_json::Value {
        let ad: serde_json::Map<String, serde_json::Value> = additional
            .iter()
            .map(|(k, v)| {
                (
                    (*k).to_string(),
                    serde_json::json!({ "name": k, "value": v }),
                )
            })
            .collect();
        let ct: serde_json::Map<String, serde_json::Value> = contrast
            .iter()
            .map(|(k, v)| ((*k).to_string(), serde_json::json!(v)))
            .collect();
        serde_json::json!({
            "name": name,
            "partType": part_type,
            "kind": kind,
            "partKey": part_key,
            "additionalData": ad,
            "contrast": ct,
            "children": children,
        })
    }

    fn chain(name: &str, main: serde_json::Value, attachments: Vec<serde_json::Value>) -> serde_json::Value {
        let mut children = vec![main];
        children.extend(attachments);
        serde_json::json!({ "name": name, "partType": 1000, "kind": 1, "children": children })
    }

    fn document(chains: Vec<serde_json::Value>) -> serde_json::Value {
        serde_json::json!({
            "header": {
                "appVersion": "2.0.0",
                "createdBy": "GHPV v2.0",
                "formatVersion": "2.0",
                "created": "2026-10-02T08:45:21",
                "modified": "2026-10-02T09:11:51",
            },
            "geometry": {
                "encoding": "occt-bin-v4-slotted-compound-v1",
                "entry": "geometry/document.brepbin",
                "meshPolicy": "display",
                "sha256": "fixture",
                "shapeCount": 7,
            },
            "root": {
                "name": "GHPV Document",
                "partType": 1000,
                "kind": 0,
                "contrast": {
                    "itemno": "3100-D-8040",
                    "Title": "测试容器",
                    "EquipmentType": "GB卧式容器",
                    "DesignPressureA": "0.2",
                },
                "children": [{
                    "name": "装配点1(X:0 Y:0 Z:0 立)",
                    "partType": 1000,
                    "kind": 0,
                    "children": chains,
                }],
            },
        })
    }

    /// T104-1 真实键样例夹具：裙座 / 接管法兰 / 设备法兰 / 平盖 / 罐底 / 罐壁 / 罐顶 / 管板 / 管排
    fn real_keys_document() -> serde_json::Value {
        let skirt = chain(
            "裙座1",
            node(
                1080,
                2,
                "裙座1",
                "Skirt",
                &[
                    ("g_ID", "4000"),
                    ("h_topID", "3000"),
                    ("i_SkirtH", "5040"),
                    ("j_SkirtTHK", "30"),
                    ("l_boltSeatType", "圈座"),
                    ("m_boltSize", "M56×5.5"),
                    ("n_boltNumber", "32"),
                    ("o_BCD", "4230"),
                    ("p_basePlateID", "3820"),
                    ("q_basePlateOD", "4380"),
                    ("r_basePlateTHK", "40"),
                ],
                &[("skirt_topid", "3000"), ("skirt_baseod", "4380"), ("skirt_basebcd", "4230")],
                vec![],
            ),
            vec![],
        );
        let detail_child = node(1000, 5, "螺母1", "", &[], &[], vec![]);
        let n1 = node(
            3030,
            3,
            "N1",
            "NozzleFlange",
            &[("dn", "50"), ("pn", "600"), ("stand", "HG/T 20615-2009"), ("L1", "1815"), ("L2", "0"), ("alf", "115")],
            &[
                ("sso_dns", "50"),
                ("sso_pn", "600"),
                ("att_gbfl_stand", "HG/T 20615-2009"),
                ("att_gbfl_tpandface", "WN+RF"),
                ("att_gbfl_inl", "0"),
                ("att_gbfl_e", "0"),
                ("att_gbfl_withbl", "0"),
                ("att_gbfl_eblowna", "0"),
                ("flange_mt", "16Mn"),
                ("att_gbfl_outl", "1815"),
                ("att_gbfl_startl", "1375"),
                ("att_gbfl_alf", "115"),
                ("abt", "8"),
            ],
            vec![detail_child],
        );
        let n2 = node(
            3030,
            3,
            "N2",
            "NozzleFlange",
            &[("dn", "600"), ("pn", "300")],
            &[
                ("sso_dns", "600"),
                ("sso_pn", "300"),
                ("att_gbfl_stand", "HG/T 20623-2009 (B)"),
                ("att_gbfl_tpandface", "大直径B系列WN+FF"),
                ("att_gbfl_inl", "300"),
                ("att_gbfl_e", "600"),
                ("att_gbfl_withbl", "1"),
                ("att_gbfl_eblowna", "1"),
                ("ReinforcingPad_mt", "Q345R"),
                ("att_gbfl_reintp", "1"),
                ("att_gbfl_padod", "200"),
                ("flange_mt", "16Mn"),
                ("att_gbfl_alf", "90"),
                ("att_gbfl_outl", "1350"),
                ("att_gbfl_startl", "1375"),
                ("abt", "10"),
            ],
            vec![],
        );
        let shell = chain(
            "筒体1",
            node(
                1070,
                2,
                "筒体1",
                "Shell",
                &[("f_shelldiameter", "3000"), ("g_shellthickness", "44"), ("h_shelllength", "8000")],
                &[],
                vec![],
            ),
            vec![n1, n2],
        );
        let eq_flange = chain(
            "设备法兰1",
            node(
                1040,
                2,
                "设备法兰1",
                "EquipmentFlange",
                &[("p_Bdflid", "500"), ("q_Bdflod", "640"), ("s_TotalHeight", "100"), ("j_Bdflstdpn", "1.0"), ("n_Bdflfacetype", "RF")],
                &[("bdflboltnumb", "36"), ("bdflid", "500"), ("bdflod", "640"), ("bdflthk", "100")],
                vec![],
            ),
            vec![],
        );
        let flat_cover = chain(
            "平盖1",
            node(
                1130,
                2,
                "平盖1",
                "FlatHead",
                &[],
                &[("fh_deth", "12"), ("fh_Dc", "1200"), ("fh_Tp", "0"), ("fh_Dp", "0"), ("fh_detailed", "Φ1200X12")],
                vec![],
            ),
            vec![],
        );
        let tank_bottom = chain(
            "罐底1",
            node(
                1170,
                2,
                "罐底1",
                "TankBottom",
                &[("f_bottomD", "3620")],
                &[("tkbt_D", "3620"), ("tkbt_BottomTHK", "10"), ("tkbt_AnnularTHK", "9")],
                vec![],
            ),
            vec![],
        );
        let tank_shell = chain(
            "罐壁1",
            node(
                1180,
                2,
                "罐壁1",
                "TankShell",
                &[("ID", "3500"), ("Height", "4485"), ("thkList", "8*8")],
                &[("tankShell_thki", "10"), ("tankShell_TankID", "3500"), ("tankShell_PalteH", "4485")],
                vec![],
            ),
            vec![],
        );
        let tank_roof = chain(
            "罐顶1",
            node(
                1190,
                2,
                "罐顶1",
                "TankRoof",
                &[],
                &[("TankRoof_Dome_D1", "3500"), ("TankRoof_Type", "锥顶-不带肋"), ("TankRoof_Dome_t1", "8"), ("TankRoof_Dome_t2", "6")],
                vec![],
            ),
            vec![],
        );
        let tube_layout = node(
            3140,
            3,
            "管排2",
            "TubeLayout",
            &[("f_tubeNumber", "559")],
            &[
                ("tube_od", "19.05"),
                ("tube_pitch", "25.4"),
                ("tubelimitcircle", "695"),
                ("tierod_number", "6*5"),
                ("tie_od", "12"),
                ("tblayouts", "正三角形"),
                ("TubeType", "直管"),
            ],
            vec![
                node(1000, 6, "换热管", "", &[("f_TubeOd", "19.05"), ("h_TubeLength", "3048")], &[], vec![]),
                node(1000, 6, "折流板", "", &[("g_BaffleTHK", "8")], &[], vec![]),
            ],
        );
        let tubesheet = chain(
            "固定管板2",
            node(1090, 2, "固定管板2", "TubeSheet", &[("uc_", "69")], &[("k_", "880"), ("tube_holes_number", "0")], vec![]),
            vec![tube_layout],
        );
        let welded = chain(
            "焊接管板1",
            node(1120, 2, "焊接管板1", "WeldedTubeSheet", &[("uc_", "115")], &[("wts_d1", "2200"), ("tube_holes_number", "1557")], vec![]),
            vec![],
        );
        document(vec![
            skirt, shell, eq_flange, flat_cover, tank_bottom, tank_shell, tank_roof, tubesheet, welded,
        ])
    }

    fn parse_node(value: serde_json::Value) -> Result<GhpvNode, StorageError> {
        serde_json::from_value(value).map_err(|e| StorageError::Deserialize(format!("夹具节点解析失败: {e}")))
    }

    fn field_defaulted(report: &GhpvImportReport, chain: &str) -> usize {
        report
            .warnings
            .iter()
            .filter(|w| {
                w.kind == GhpvImportWarningKind::FieldDefaulted && w.node_path.contains(chain)
            })
            .count()
    }

    /// R6-1：真实键命中——裙座 / 接管法兰 / 设备法兰 / 平盖 / 罐底 / 罐壁 / 罐顶 / 管板 / 管排取到数据真值，且对应字段无默认值告警
    #[test]
    fn ghpv_real_keys_take_precedence_over_defaults() -> Result<(), StorageError> {
        let bytes = fixture_zip(real_keys_document())?;
        let (doc, report) = parse_ghpv_bytes_with_report(&bytes, "真实键样例")?;
        let ap = &doc.assemblies[0];

        // 裙座：T104-1 真值 4380 / 4230 / 40 / 32，螺栓座型式取 l_boltSeatType
        let skirt = ap.main_chain.iter().find(|mc| mc.name == "裙座1")
            .ok_or_else(|| StorageError::Ghpv("缺少裙座1".into()))?;
        let MainComponentKind::Skirt {
            bottom_diameter_mm, top_diameter_mm, thickness_mm, height_mm, base_ring_od_mm,
            base_ring_thickness_mm, anchor_bolt_count, anchor_bolt_size, anchor_bolt_circle_mm, chair_spec, ..
        } = &skirt.kind else {
            return Err(StorageError::Ghpv("裙座1 应为 Skirt".into()));
        };
        assert_eq!(*base_ring_od_mm, 4380.0, "基础环外径应为 q_basePlateOD 真值 4380");
        assert_eq!(*anchor_bolt_circle_mm, 4230.0, "地脚螺栓分布圆应为 o_BCD 真值 4230");
        assert_eq!(*base_ring_thickness_mm, 40.0, "基础环厚度应为 r_basePlateTHK 真值 40");
        assert_eq!(*anchor_bolt_count, 32, "地脚螺栓数量应为 n_boltNumber 真值 32");
        assert_eq!((*bottom_diameter_mm, *top_diameter_mm, *thickness_mm, *height_mm), (4000.0, 3000.0, 30.0, 5040.0));
        assert_eq!(anchor_bolt_size, "M56×5.5");
        assert_eq!(chair_spec.chair_type, "圈座", "螺栓座型式应取 l_boltSeatType");

        // 接管：法兰标准/型式/密封面/Class/内伸/偏心/盲板/弯头/法兰材料
        let shell = ap.main_chain.iter().find(|mc| mc.name == "筒体1")
            .ok_or_else(|| StorageError::Ghpv("缺少筒体1".into()))?;
        let n1 = shell.attachments.iter().find(|att| att.name == "N1")
            .ok_or_else(|| StorageError::Ghpv("缺少 N1".into()))?;
        let AttachmentKind::Nozzle { dn_mm, pn_mpa, flange_spec, angle_deg, .. } = &n1.kind else {
            return Err(StorageError::Ghpv("N1 应为 Nozzle".into()));
        };
        assert_eq!(*dn_mm, 50.0);
        assert!((*pn_mpa - 600.0 * 0.006_895).abs() < 1e-9, "Class 600 按既有近似换算");
        assert_eq!(*angle_deg, 115.0);
        assert_eq!(flange_spec.standard, "HG/T 20615-2009", "法兰标准应取 att_gbfl_stand");
        assert_eq!(flange_spec.flange_type, "WN", "法兰型式应取 att_gbfl_tpandface 前半");
        assert_eq!(flange_spec.facing, "RF", "密封面应取 att_gbfl_tpandface 后半");
        assert_eq!(flange_spec.class_rating, Some(600), "Class 等级应取 sso_pn=600");
        assert_eq!(flange_spec.internal_projection_mm, 0.0);
        assert_eq!(flange_spec.eccentricity_mm, 0.0);
        assert!(!flange_spec.has_blind_flange);
        assert!(!flange_spec.has_elbow);
        assert_eq!(flange_spec.flange_material, "16Mn", "法兰材料应取 flange_mt");

        let n2 = shell.attachments.iter().find(|att| att.name == "N2")
            .ok_or_else(|| StorageError::Ghpv("缺少 N2".into()))?;
        let AttachmentKind::Nozzle { flange_spec, .. } = &n2.kind else {
            return Err(StorageError::Ghpv("N2 应为 Nozzle".into()));
        };
        assert_eq!(flange_spec.standard, "HG/T 20623-2009 (B)");
        assert_eq!(flange_spec.flange_type, "WN", "大直径B系列 前缀应被剥离");
        assert_eq!(flange_spec.facing, "FF");
        assert_eq!(flange_spec.class_rating, Some(300));
        assert_eq!(flange_spec.internal_projection_mm, 300.0, "内伸应取 att_gbfl_inl");
        assert_eq!(flange_spec.eccentricity_mm, 600.0, "偏心应取 att_gbfl_e");
        assert!(flange_spec.has_blind_flange, "盲板应取 att_gbfl_withbl=1");
        assert!(flange_spec.has_elbow, "弯头应取 att_gbfl_eblowna=1");
        assert_eq!(flange_spec.repad_material, "Q345R", "补强圈材料应取 ReinforcingPad_mt");

        // 设备法兰：螺栓数取 bdflboltnumb
        let eq = ap.main_chain.iter().find(|mc| mc.name == "设备法兰1")
            .ok_or_else(|| StorageError::Ghpv("缺少设备法兰1".into()))?;
        let MainComponentKind::EquipmentFlange { inner_diameter_mm, outer_diameter_mm, height_mm: h, bolt_count, pn_mpa, .. } = &eq.kind else {
            return Err(StorageError::Ghpv("设备法兰1 应为 EquipmentFlange".into()));
        };
        assert_eq!(*bolt_count, 36, "螺栓数应取 bdflboltnumb");
        assert_eq!((*inner_diameter_mm, *outer_diameter_mm, *h), (500.0, 640.0, 100.0));
        assert_eq!(*pn_mpa, 1.0);

        // 平盖：fh_deth/fh_Dc（fh_Tp/fh_Dp 为 0，不可用）
        let cover = ap.main_chain.iter().find(|mc| mc.name == "平盖1")
            .ok_or_else(|| StorageError::Ghpv("缺少平盖1".into()))?;
        let MainComponentKind::FlatCover { outer_diameter_mm, thickness_mm } = &cover.kind else {
            return Err(StorageError::Ghpv("平盖1 应为 FlatCover".into()));
        };
        assert_eq!((*outer_diameter_mm, *thickness_mm), (1200.0, 12.0), "平盖应取 fh_Dc/fh_deth");

        // 罐底 / 罐壁 / 罐顶
        let bottom = ap.main_chain.iter().find(|mc| mc.name == "罐底1")
            .ok_or_else(|| StorageError::Ghpv("缺少罐底1".into()))?;
        let MainComponentKind::TankBottom { diameter_mm, plate_thickness_mm, annular_ring_thickness_mm, .. } = &bottom.kind else {
            return Err(StorageError::Ghpv("罐底1 应为 TankBottom".into()));
        };
        assert_eq!((*diameter_mm, *plate_thickness_mm, *annular_ring_thickness_mm), (3620.0, 10.0, 9.0), "罐底应取 tkbt_D/BottomTHK/AnnularTHK");
        let tshell = ap.main_chain.iter().find(|mc| mc.name == "罐壁1")
            .ok_or_else(|| StorageError::Ghpv("缺少罐壁1".into()))?;
        let MainComponentKind::Cylinder { inner_diameter_mm: id, thickness_mm: t, length_mm: l } = &tshell.kind else {
            return Err(StorageError::Ghpv("罐壁1 应为 Cylinder".into()));
        };
        assert_eq!((*id, *t, *l), (3500.0, 10.0, 4485.0), "罐壁厚度应回退 tankShell_thki（thkList=8*8 解析失败）");
        let roof = ap.main_chain.iter().find(|mc| mc.name == "罐顶1")
            .ok_or_else(|| StorageError::Ghpv("缺少罐顶1".into()))?;
        let MainComponentKind::TankRoof { diameter_mm: rd, roof_kind, .. } = &roof.kind else {
            return Err(StorageError::Ghpv("罐顶1 应为 TankRoof".into()));
        };
        assert_eq!(*rd, 3500.0, "罐顶内径应取 TankRoof_Dome_D1");
        assert!(matches!(roof_kind, TankRoofKind::Cone), "TankRoof_Type=锥顶-不带肋 应映射 Cone");

        // 管板 / 管排
        let ts = ap.main_chain.iter().find(|mc| mc.name == "固定管板2")
            .ok_or_else(|| StorageError::Ghpv("缺少固定管板2".into()))?;
        let MainComponentKind::Tubesheet { outer_diameter_mm, thickness_mm: tth, tube_od_mm, tube_pitch_mm, hole_count } = &ts.kind else {
            return Err(StorageError::Ghpv("固定管板2 应为 Tubesheet".into()));
        };
        assert_eq!((*outer_diameter_mm, *tth), (880.0, 69.0));
        assert_eq!(*tube_od_mm, 19.05, "换热管外径应取同链管排 tube_od");
        assert_eq!(*tube_pitch_mm, 25.4, "管心距应取同链管排 tube_pitch");
        assert_eq!(*hole_count, 559, "孔数应回退同链管排 f_tubeNumber（tube_holes_number=0）");
        let tube_att = ts.attachments.iter().find(|att| att.name == "管排2")
            .ok_or_else(|| StorageError::Ghpv("缺少管排2".into()))?;
        let AttachmentKind::TubeBundle { tube_od_mm: bod, pitch_mm, length_mm, outer_limit_dia_mm, tie_rod_count, tie_rod_dia_mm, layout_pattern, bundle_kind, .. } = &tube_att.kind else {
            return Err(StorageError::Ghpv("管排2 应为 TubeBundle".into()));
        };
        assert_eq!((*bod, *pitch_mm, *length_mm), (19.05, 25.4, 3048.0));
        assert_eq!(*outer_limit_dia_mm, 695.0, "布管限定圆应取 tubelimitcircle");
        assert_eq!(*tie_rod_count, 6, "拉杆数量应取 tierod_number=6*5 的首值");
        assert_eq!(*tie_rod_dia_mm, 12.0);
        assert!(matches!(layout_pattern, TubeLayoutPattern::Triangular30));
        assert!(matches!(bundle_kind, TubeBundleKind::FixedTubesheet));

        // 审计：真实键命中的链不应再报字段落默认值；裙座仅剩数据中本就缺失的 overlap_bottom_head（搭接下封头默认 true）
        let skirt_defaults: Vec<&str> = report
            .warnings
            .iter()
            .filter(|w| w.kind == GhpvImportWarningKind::FieldDefaulted && w.node_path.contains("/裙座1"))
            .map(|w| w.detail.as_str())
            .collect();
        assert_eq!(
            skirt_defaults.len(),
            1,
            "裙座应仅剩搭接下封头一项默认值告警，实际: {skirt_defaults:?}"
        );
        assert!(skirt_defaults[0].contains("搭接下封头"), "实际: {}", skirt_defaults[0]);
        for chain_name in ["/筒体1", "/设备法兰1", "/平盖1", "/罐底1", "/罐壁1"] {
            let defaults: Vec<&str> = report
                .warnings
                .iter()
                .filter(|w| w.kind == GhpvImportWarningKind::FieldDefaulted && w.node_path.contains(chain_name))
                .map(|w| w.detail.as_str())
                .collect();
            assert!(defaults.is_empty(), "{chain_name} 字段应全部命中真实键，实际: {defaults:?}");
        }
        // 固定管板2 / 管排2：管板与管排参数全部命中；仅折流板数为数据中本就缺失（Baffle*_number 全空）的默认值
        let ts_defaults: Vec<&str> = report
            .warnings
            .iter()
            .filter(|w| w.kind == GhpvImportWarningKind::FieldDefaulted && w.node_path.contains("/固定管板2"))
            .map(|w| w.detail.as_str())
            .collect();
        assert_eq!(ts_defaults.len(), 1, "固定管板2 链应仅剩折流板数默认值告警，实际: {ts_defaults:?}");
        assert!(ts_defaults[0].contains("折流板数"), "实际: {}", ts_defaults[0]);
        assert!(field_defaulted(&report, "/焊接管板1") >= 2, "无管排兄弟的管板应报出换热管参数默认值");
        assert_eq!(report.count_by_kind(GhpvImportWarningKind::UnknownPartType), 0);
        assert_eq!(report.stats.detail_node_count_dropped, 3, "螺母1/换热管/折流板 三个明细节点应计入丢弃");
        assert!(report.stats.brep_shape_count_dropped == 7, "夹具 geometry.shapeCount 应计入统计");
        Ok(())
    }

    /// R6-2：未知 partType 不伪装——占位几何 + 构件名后缀 + 告警
    #[test]
    fn ghpv_unknown_part_types_keep_placeholder_and_warn() -> Result<(), StorageError> {
        let doc_json = document(vec![
            chain(
                "神秘件",
                node(1999, 2, "神秘件", "Mystery", &[], &[("f_shelldiameter", "400")], vec![]),
                vec![node(3999, 3, "水1", "Liquid", &[("H", "325")], &[("liq_height", "325")], vec![])],
            ),
        ]);
        let bytes = fixture_zip(doc_json)?;
        let (doc, report) = parse_ghpv_bytes_with_report(&bytes, "未知类型样例")?;
        let mc = &doc.assemblies[0].main_chain[0];
        assert_eq!(
            mc.name, "神秘件[未识别 partType=1999 partKey=Mystery]",
            "主构件名应带未识别后缀"
        );
        assert!(matches!(mc.kind, MainComponentKind::Cylinder { inner_diameter_mm: 1000.0, thickness_mm: 14.0, length_mm: 500.0 }), "未知主构件保留占位筒体 Ø1000×14×500");
        let att = mc
            .attachments
            .iter()
            .find(|a| a.name.starts_with("水1"))
            .ok_or_else(|| StorageError::Ghpv("缺少占位附件".into()))?;
        assert_eq!(att.name, "水1[未识别 partType=3999 partKey=Liquid]", "附件名应带未识别后缀");
        let AttachmentKind::Nozzle { dn_mm, pn_mpa, .. } = &att.kind else {
            return Err(StorageError::Ghpv("未知附件应为占位 Nozzle".into()));
        };
        assert_eq!((*dn_mm, *pn_mpa), (50.0, 2.5), "未知附件保留占位 DN50 PN2.5");
        assert_eq!(report.count_by_kind(GhpvImportWarningKind::UnknownPartType), 2);
        assert_eq!(report.stats.unknown_main_count, 1);
        assert_eq!(report.stats.unknown_attachment_count, 1);
        Ok(())
    }

    /// R6-3：元数据往返——itemno / appVersion / createdBy / created / modified 写入 GHPV.* 并在导出时读回，不被文件名覆盖
    #[test]
    fn ghpv_metadata_roundtrip_preserves_itemno_and_header() -> Result<(), StorageError> {
        let bytes = fixture_zip(document(vec![chain(
            "筒体1",
            node(1070, 2, "筒体1", "Shell", &[("f_shelldiameter", "1000"), ("g_shellthickness", "6"), ("h_shelllength", "2200")], &[], vec![]),
            vec![],
        )]))?;
        let (doc, report) = parse_ghpv_bytes_with_report(&bytes, "文件名stem")?;
        assert_eq!(doc.meta.equipment_tag, "文件名stem", "equipment_tag 仍取文件名（既有行为不变）");
        assert_eq!(
            doc.meta.extra_params.get("GHPV.itemno"),
            Some(&"3100-D-8040".to_string()),
            "itemno 应保留于 GHPV.itemno"
        );
        assert_eq!(doc.meta.extra_params.get("GHPV.appVersion"), Some(&"2.0.0".to_string()));
        assert_eq!(doc.meta.extra_params.get("GHPV.createdBy"), Some(&"GHPV v2.0".to_string()));
        assert_eq!(doc.meta.extra_params.get("GHPV.created"), Some(&"2026-10-02T08:45:21".to_string()));
        assert_eq!(doc.meta.extra_params.get("GHPV.modified"), Some(&"2026-10-02T09:11:51".to_string()));
        assert!(report
            .warnings
            .iter()
            .any(|w| w.kind == GhpvImportWarningKind::MetadataOverwritten && w.detail.contains("3100-D-8040")));

        // 导出 → 读回 document.json 校验，不被导出文件名覆盖
        let exported = export_ghpv_bytes(&doc)?;
        let mut zip = ZipArchive::new(Cursor::new(&exported))
            .map_err(|e| StorageError::Ghpv(format!("打开导出夹具失败: {e}")))?;
        let mut json_text = String::new();
        zip.by_name("document.json")
            .map_err(|e| StorageError::Ghpv(format!("导出包缺 document.json: {e}")))?
            .read_to_string(&mut json_text)
            .map_err(|e| StorageError::Io(format!("读取导出包失败: {e}")))?;
        let parsed: serde_json::Value = serde_json::from_str(&json_text)
            .map_err(|e| StorageError::Deserialize(format!("导出包解析失败: {e}")))?;
        assert_eq!(parsed["root"]["contrast"]["itemno"], "3100-D-8040", "导出 itemno 应读回 GHPV.itemno");
        assert_eq!(parsed["header"]["appVersion"], "2.0.0");
        assert_eq!(parsed["header"]["createdBy"], "GHPV v2.0");
        assert_eq!(parsed["header"]["created"], "2026-10-02T08:45:21");
        assert_eq!(parsed["header"]["modified"], "2026-10-02T09:11:51");

        // 再导入（换默认标题）→ GHPV.* 仍在，导出幂等
        let (back, _) = parse_ghpv_bytes_with_report(&exported, "另一个文件名")?;
        assert_eq!(back.meta.equipment_tag, "另一个文件名");
        assert_eq!(back.meta.extra_params.get("GHPV.itemno"), Some(&"3100-D-8040".to_string()));
        let re_exported = export_ghpv_bytes(&back)?;
        let mut zip2 = ZipArchive::new(Cursor::new(&re_exported))
            .map_err(|e| StorageError::Ghpv(format!("打开二次导出失败: {e}")))?;
        let mut json2 = String::new();
        zip2.by_name("document.json")
            .map_err(|e| StorageError::Ghpv(format!("二次导出缺 document.json: {e}")))?
            .read_to_string(&mut json2)
            .map_err(|e| StorageError::Io(format!("读取二次导出失败: {e}")))?;
        assert!(json2.contains("\"itemno\": \"3100-D-8040\""), "二次导出仍应保留 itemno");
        Ok(())
    }

    /// 已知 partType 常量表与转换器 match 分支同步：全部可转换且不带未识别后缀
    #[test]
    fn ghpv_known_part_type_constants_cover_converter_arms() -> Result<(), StorageError> {
        for &pt in KNOWN_MAIN_PART_TYPES {
            let chain_json = chain(
                "主构件",
                node(pt, 2, "主构件", "Known", &[], &[], vec![]),
                vec![],
            );
            let chain_node = parse_node(chain_json)?;
            let mut next_id: NodeId = 1;
            let mut alloc = || {
                let cur = next_id;
                next_id += 1;
                cur
            };
            let main = convert_component_node(&chain_node, 0, 1, &mut alloc)
                .ok_or_else(|| StorageError::Ghpv(format!("partType={pt} 应可转换")))?;
            assert!(
                !main.name.contains(UNKNOWN_PART_NAME_MARK),
                "partType={pt} 为已知类型，不应带未识别后缀"
            );
        }
        for &pt in KNOWN_ATTACHMENT_PART_TYPES {
            let att_node = parse_node(node(pt, 3, "附件", "Known", &[], &[], vec![]))?;
            let mut next_id: NodeId = 1;
            let mut alloc = || {
                let cur = next_id;
                next_id += 1;
                cur
            };
            let att = convert_attachment_node(&att_node, None, None, false, 0, &mut alloc)
                .ok_or_else(|| StorageError::Ghpv(format!("partType={pt} 应可转换")))?;
            assert!(
                !att.name.contains(UNKNOWN_PART_NAME_MARK),
                "partType={pt} 为已知附件，不应带未识别后缀"
            );
        }
        Ok(())
    }

    /// `att_gbfl_tpandface` 拆分（含「大直径B系列」前缀）
    #[test]
    fn ghpv_split_flange_type_and_face_variants() {
        assert_eq!(split_flange_type_and_face("WN+RF"), Some(("WN".to_string(), "RF".to_string())));
        assert_eq!(split_flange_type_and_face("大直径B系列WN+RF"), Some(("WN".to_string(), "RF".to_string())));
        assert_eq!(split_flange_type_and_face("LWN+FF"), Some(("LWN".to_string(), "FF".to_string())));
        assert_eq!(split_flange_type_and_face("PL+MFM"), Some(("PL".to_string(), "MFM".to_string())));
        assert_eq!(split_flange_type_and_face("WN"), None);
        assert_eq!(split_flange_type_and_face("+RF"), None);
    }

    /// P0 回归：倒立立式 `(0,0,-1)` 与水平面旋转卧式 `(0.4983,-0.867,0)` 装配点须完整保留并无损往返
    #[test]
    fn ghpv_custom_assembly_frames_roundtrip_losslessly() -> Result<(), StorageError> {
        let root_json = serde_json::json!({
            "root": {
                "name": "GHPV Document",
                "partType": 1000,
                "kind": 0,
                "children": [
                    {
                        "name": "装配点1(X:0 Y:0 Z:0 卧)",
                        "partType": 1000,
                        "kind": 0,
                        "ax3_Loc": { "x": 0.0, "y": 0.0, "z": 0.0 },
                        "ax3_Dir": { "x": 1.0, "y": 0.0, "z": 0.0 },
                        "ax3_XDir": { "x": 0.0, "y": 1.0, "z": 0.0 },
                        "children": [chain("筒体1", node(1070, 2, "筒体1", "Shell", &[("f_shelldiameter", "1000"), ("g_shellthickness", "10"), ("h_shelllength", "2000")], &[], vec![]), vec![])]
                    },
                    {
                        "name": "装配点2(X:1000 Y:0 Z:0 立)",
                        "partType": 1000,
                        "kind": 0,
                        "ax3_Loc": { "x": 1000.0, "y": 0.0, "z": 0.0 },
                        "ax3_Dir": { "x": 0.0, "y": 0.0, "z": -1.0 },
                        "ax3_XDir": { "x": 1.0, "y": 0.0, "z": 0.0 },
                        "children": [chain("液包筒体", node(1070, 2, "液包筒体", "Shell", &[("f_shelldiameter", "400"), ("g_shellthickness", "8"), ("h_shelllength", "800")], &[], vec![]), vec![])]
                    },
                    {
                        "name": "装配点3(X:-325 Y:563 Z:13160 卧)",
                        "partType": 1000,
                        "kind": 0,
                        "ax3_Loc": { "x": -325.0, "y": 563.0, "z": 13160.0 },
                        "ax3_Dir": { "x": 0.4983, "y": -0.867, "z": 0.0 },
                        "ax3_XDir": { "x": 0.867, "y": 0.4983, "z": 0.0 },
                        "children": [chain("斜向接管筒", node(1070, 2, "斜向接管筒", "Shell", &[("f_shelldiameter", "500"), ("g_shellthickness", "12"), ("h_shelllength", "1200")], &[], vec![]), vec![])]
                    }
                ]
            }
        });

        let bytes = fixture_zip(root_json)?;
        let (doc, _) = parse_ghpv_bytes(&bytes, "FRAME-TEST")?;
        assert_eq!(doc.assemblies.len(), 3);

        // AP0: 标准卧式 → custom_frame = None
        assert_eq!(doc.assemblies[0].orientation, Orientation::Horizontal);
        assert!(doc.assemblies[0].custom_frame.is_none());

        // AP1: 倒立立式 → axis_dir = (0,0,-1), zero_angle_dir = (1,0,0)
        assert_eq!(doc.assemblies[1].orientation, Orientation::Vertical);
        let f1 = doc.assemblies[1]
            .custom_frame
            .ok_or_else(|| StorageError::Ghpv("倒立立式应保留 custom_frame".into()))?;
        assert!((f1.axis_dir[2] + 1.0).abs() < 1e-4);
        assert!((f1.zero_angle_dir[0] - 1.0).abs() < 1e-4);

        // AP2: 旋转卧式 → axis_dir ≈ (0.4983,-0.867,0), zero_angle_dir ≈ (0,0,1)
        assert_eq!(doc.assemblies[2].orientation, Orientation::Horizontal);
        let f2 = doc.assemblies[2]
            .custom_frame
            .ok_or_else(|| StorageError::Ghpv("水平旋转卧式应保留 custom_frame".into()))?;
        assert!((f2.axis_dir[0] - 0.4983).abs() < 1e-3);
        assert!((f2.axis_dir[1] + 0.867).abs() < 1e-3);
        assert!((f2.zero_angle_dir[2] - 1.0).abs() < 1e-3, "卧式 0° 必须指向 +Z");

        // 导出后再导入：ax3_Dir / ax3_XDir 与 custom_frame 均无损保留
        let exported = export_ghpv_bytes(&doc)?;
        let (back, _) = parse_ghpv_bytes(&exported, "FRAME-TEST")?;
        assert!(back.assemblies[0].custom_frame.is_none());
        let b1 = back.assemblies[1]
            .custom_frame
            .ok_or_else(|| StorageError::Ghpv("倒立立式往返后丢失 custom_frame".into()))?;
        assert!((b1.axis_dir[2] + 1.0).abs() < 1e-4);
        let b2 = back.assemblies[2]
            .custom_frame
            .ok_or_else(|| StorageError::Ghpv("旋转卧式往返后丢失 custom_frame".into()))?;
        assert!((b2.axis_dir[0] - 0.4983).abs() < 1e-3);
        assert!((b2.axis_dir[1] + 0.867).abs() < 1e-3);
        assert!((b2.zero_angle_dir[2] - 1.0).abs() < 1e-3);
        let (dir2, xdir2) = back.assemblies[2].ghpv_ax3_vectors();
        assert!((dir2[0] - 0.4983).abs() < 1e-3);
        assert!((xdir2[0] - 0.867).abs() < 1e-3);
        assert!((xdir2[1] - 0.4983).abs() < 1e-3);
        Ok(())
    }

    /// P0 回归：高惠首件外翻封头与相邻筒体共享切线 ax3_Loc=(0,0,0) 时，导入自动回退 origin_mm 且往返幂等不双偏移
    #[test]
    fn ghpv_leading_flipped_head_tangent_alignment_is_idempotent() -> Result<(), StorageError> {
        let mut head = node(
            1020,
            2,
            "椭圆封头1",
            "EllipHead",
            &[("head_diameter", "1000"), ("head_nominal_thk", "10"), ("ellipskirtlen", "25")],
            &[("isOverturn", "1")],
            vec![],
        );
        head["ax3_Loc"] = serde_json::json!({ "x": 0.0, "y": 0.0, "z": 0.0 });
        let mut shell = node(
            1070,
            2,
            "筒体1",
            "Shell",
            &[("f_shelldiameter", "1000"), ("g_shellthickness", "10"), ("h_shelllength", "3000")],
            &[],
            vec![],
        );
        shell["ax3_Loc"] = serde_json::json!({ "x": 0.0, "y": 0.0, "z": 0.0 });

        let root_json = serde_json::json!({
            "root": {
                "name": "GHPV Document",
                "partType": 1000,
                "kind": 0,
                "children": [{
                    "name": "装配点1(X:0 Y:0 Z:0 卧)",
                    "partType": 1000,
                    "kind": 0,
                    "ax3_Loc": { "x": 0.0, "y": 0.0, "z": 0.0 },
                    "ax3_Dir": { "x": 1.0, "y": 0.0, "z": 0.0 },
                    "ax3_XDir": { "x": 0.0, "y": 1.0, "z": 0.0 },
                    "children": [
                        chain("椭圆封头1", head, vec![]),
                        chain("筒体1", shell, vec![])
                    ]
                }]
            }
        });

        let bytes = fixture_zip(root_json)?;
        let (doc, _) = parse_ghpv_bytes(&bytes, "TANGENT-TEST")?;
        let ap = &doc.assemblies[0];
        let head_adv = ap.main_chain[0].kind.axial_advance_mm();
        assert!((head_adv - 275.0).abs() < 1e-6);
        assert!(
            (ap.origin_mm[0] + head_adv).abs() < 1e-6,
            "首件外翻封头切线在 X=0，origin_mm.x 应回退至 -{head_adv}，实际 {}",
            ap.origin_mm[0]
        );

        // 导出后再导入：不得二次回退 origin_mm
        let exported = export_ghpv_bytes(&doc)?;
        let (back, _) = parse_ghpv_bytes(&exported, "TANGENT-TEST")?;
        assert!(
            (back.assemblies[0].origin_mm[0] - ap.origin_mm[0]).abs() < 1e-6,
            "再导入不应二次偏移 origin_mm：初次={}，二次={}",
            ap.origin_mm[0],
            back.assemblies[0].origin_mm[0]
        );
        Ok(())
    }

    #[test]
    fn ghpv_nozzle_l2_inner_projection_does_not_hijack_axial_startl() -> Result<(), StorageError> {
        let mut l11b = node(
            3030,
            3,
            "L11B",
            "NozzleFlange",
            &[("dn", "80"), ("pn", "600")],
            &[("att_gbfl_startl", "41060"), ("att_gbfl_alf", "160"), ("att_gbfl_outl", "1815"), ("sso_dns", "80"), ("sso_pn", "600")],
            vec![],
        );
        // 高惠原生 JSON 中 additionalData.L2 中文名是「内伸长度」且值为 0
        if let Some(ad) = l11b["additionalData"].as_object_mut() {
            ad.insert("L2".to_string(), serde_json::json!({ "name": "内伸长度", "value": "0" }));
        }
        let doc_json = document(vec![chain(
            "筒体1",
            node(
                1070,
                2,
                "筒体1",
                "Shell",
                &[("f_shelldiameter", "3000"), ("g_shellthickness", "44"), ("h_shelllength", "57620")],
                &[],
                vec![],
            ),
            vec![l11b],
        )]);
        let bytes = fixture_zip(doc_json)?;
        let (doc, report) = parse_ghpv_bytes_with_report(&bytes, "L2-FIX")?;
        let att = &doc.assemblies[0].main_chain[0].attachments[0];
        let AttachmentKind::Nozzle { axial_offset_mm, flange_spec, .. } = &att.kind else {
            return Err(StorageError::Ghpv("L11B 应为 Nozzle".into()));
        };
        assert_eq!(*axial_offset_mm, 41060.0, "接管轴向定位不得被 L2=0(内伸长度) 劫持");
        assert_eq!(flange_spec.internal_projection_mm, 0.0);
        assert!(
            !report.warnings.iter().any(|w| {
                w.kind == GhpvImportWarningKind::FieldDefaulted && w.detail.contains("接管轴向定位")
            }),
            "att_gbfl_startl 已命中，不应再报接管轴向定位落默认值"
        );
        Ok(())
    }

    #[test]
    fn ghpv_explicit_design_pressure_not_overwritten_and_meta_attachments_handled() -> Result<(), StorageError> {
        let eq = chain(
            "设备法兰1",
            node(
                1040,
                2,
                "设备法兰1",
                "EquipmentFlange",
                &[("p_Bdflid", "1000"), ("q_Bdflod", "1150"), ("s_TotalHeight", "120"), ("j_Bdflstdpn", "1.6")],
                &[],
                vec![],
            ),
            vec![],
        );
        let liq = node(3570, 3, "水1", "Liquid", &[("H", "1200")], &[("liq_name", "水"), ("liq_height", "1200"), ("liq_density", "1.0")], vec![]);
        let insul = node(3580, 3, "INSUL1", "Insulation", &[], &[("insul_thk", "50"), ("insul_density", "0.16")], vec![]);
        let lvl = node(3660, 3, "液位1", "Liquidlevel", &[], &[("Lqdl_hhll", "1800"), ("Lqdl_nll", "1300")], vec![]);
        let weld = node(3130, 3, "焊缝1", "WeldedJoint", &[("g_sunLength", "23.4")], &[], vec![]);
        let sg = node(3600, 3, "视镜1", "CircularSightGlass", &[], &[("CSG_DN", "150"), ("CSG_PN", "0.6"), ("CSG_angle", "90")], vec![]);
        let shell = chain(
            "筒体1",
            node(1070, 2, "筒体1", "Shell", &[("f_shelldiameter", "1000"), ("g_shellthickness", "10"), ("h_shelllength", "2000")], &[], vec![]),
            vec![liq, insul, lvl, weld, sg],
        );
        let mut root_json = document(vec![eq, shell]);
        root_json["root"]["contrast"] = serde_json::json!({
            "itemno": "E-101",
            "Title": "测试塔",
            "DesignPressureA": "0.6",
            "JOINTEFFA": "0.85（筒体）/1.0（封头）",
            "BASEWINDPRESSURE": "0.85",
            "GROUNDROUGHNESSCLASS": "A",
            "SEISMICINTENSITY": "8",
            "WELDMATERIALSPEC1": "NB/T 47018",
            "WELDMATERIALSPEC2": "NB/T 47015-2023",
            "NDEmethod1A": "RT",
            "NDEpercent1A": "100%",
            "NDEstd1A": "NB/T 47013.2-2015",
            "NDEtechgrd1A": "AB",
            "NDEaccecrit1A": "II",
            "PAINTINGTRANSPORTATION": "NB/T 10558-2021"
        });
        let bytes = fixture_zip(root_json)?;
        let (doc, report) = parse_ghpv_bytes_with_report(&bytes, "E-101")?;
        assert!((doc.meta.design_pressure_a_mpa - 0.6).abs() < 1e-6, "显式 DesignPressureA=0.6 不得被 PN=1.6 覆盖");
        assert!((doc.meta.weld_joint_efficiency - 0.85).abs() < 1e-6, "JOINTEFFA 复合字符串应解析出 0.85");
        assert_eq!(doc.meta.extra_params.get("基本风压Po(Pa)").map(String::as_str), Some("850"));
        assert_eq!(doc.meta.extra_params.get("地面粗糙度类别").map(String::as_str), Some("A类"));
        assert_eq!(doc.meta.extra_params.get("保温层厚度(mm)").map(String::as_str), Some("50"));
        assert_eq!(doc.meta.extra_params.get("焊接规程").map(String::as_str), Some("NB/T 47015-2023"));
        assert!(doc.meta.extra_params.contains_key("高惠.工作液位.水1"));
        assert!(doc.meta.extra_params.contains_key("高惠.五级液位(mm)"));
        assert!(doc.meta.extra_params.contains_key("高惠.焊缝汇总.焊缝1"));
        // 元数据型附件不应变成虚假接管，筒体上仅保留视镜1
        let shell_atts = &doc.assemblies[0].main_chain[1].attachments;
        assert_eq!(shell_atts.len(), 1);
        assert!(matches!(shell_atts[0].kind, AttachmentKind::SightGlass { dn_mm, .. } if (dn_mm - 150.0).abs() < 1e-6));
        assert_eq!(report.count_by_kind(GhpvImportWarningKind::UnknownPartType), 0);
        assert!(
            !report
                .warnings
                .iter()
                .any(|w| w.kind == GhpvImportWarningKind::MetadataOverwritten && w.detail.contains("设计压力")),
            "显式 DesignPressureA 存在时不得报设计压力覆盖告警"
        );
        Ok(())
    }

    #[test]
    fn ghpv_right_entry_platform_computes_correct_sweep_and_inside_ladder_stays_internal() -> Result<(), StorageError> {
        let pf_right = node(
            3250,
            3,
            "PF2",
            "TowerPlatform",
            &[
                ("ec_inType", "部分平台-右侧进"),
                ("ed_angle", "225"),
                ("eda_endAngle", "135"),
                ("g_startHeight", "4500"),
                ("i_W", "1000"),
            ],
            &[],
            vec![],
        );
        let inside_ladder = node(
            3460,
            3,
            "内部斜梯1",
            "InsideLadder",
            &[],
            &[
                ("InsideLadder_startL", "2500"),
                ("InsideLadder_alf", "30"),
                ("DInsideLadder_W1", "450"),
                ("InsideLadder_MT", "10"),
            ],
            vec![],
        );
        let doc_json = document(vec![chain(
            "筒体1",
            node(
                1070,
                2,
                "筒体1",
                "Shell",
                &[("f_shelldiameter", "2200"), ("g_shellthickness", "16"), ("h_shelllength", "8000")],
                &[],
                vec![],
            ),
            vec![pf_right, inside_ladder],
        )]);
        let bytes = fixture_zip(doc_json)?;
        let (doc, _) = parse_ghpv_bytes_with_report(&bytes, "PLAT-LADDER")?;
        let atts = &doc.assemblies[0].main_chain[0].attachments;
        let AttachmentKind::Platform {
            start_angle_deg,
            sweep_angle_deg,
            ..
        } = &atts[0].kind
        else {
            return Err(StorageError::Ghpv("PF2 应为 Platform".into()));
        };
        assert_eq!((*start_angle_deg, *sweep_angle_deg), (135.0, 90.0), "右侧进平台包角不得反向计算成 270°");
        assert!(
            matches!(atts[1].kind, AttachmentKind::InternalBaffleOrPipe { axial_offset_mm: 2500.0, angle_deg: 30.0, .. }),
            "3460 内部斜梯应映射为容器内件，不得生成壳体外壁梯子"
        );
        Ok(())
    }

    /// 第二阶段回归：根 contrast 主材预设与工况参数桥接、鞍座方位角/吊耳顶高/封头偏心外伸/平台护栏与梯子安全笼真值对齐
    #[test]
    fn ghpv_phase2_root_preset_saddles_lugs_heads_and_platform_real_keys() -> Result<(), StorageError> {
        let head = chain(
            "椭圆封头2",
            node(
                1020,
                2,
                "椭圆封头2",
                "EllipHead",
                &[("head_diameter", "2000"), ("head_nominal_thk", "16"), ("ellipskirtlen", "25")],
                &[],
                vec![],
            ),
            vec![node(
                3030,
                3,
                "N6",
                "NozzleFlange",
                &[("dn", "100"), ("pn", "25"), ("L1", "666"), ("alf", "270")],
                &[("att_gbfl_outl", "666"), ("att_gbfl_e", "600"), ("att_gbfl_alf", "270")],
                vec![],
            )],
        );
        let cyl = chain(
            "筒体1",
            node(
                1070,
                2,
                "筒体1",
                "Shell",
                &[("f_shelldiameter", "2000"), ("g_shellthickness", "16"), ("h_shelllength", "3800")],
                &[],
                vec![],
            ),
            vec![
                node(
                    3060,
                    3,
                    "侧壁式吊耳1",
                    "SideLug",
                    &[],
                    &[("sp_LiftingLoad", "10"), ("sp_shh", "3800"), ("sp_h", "200"), ("sp_start_angle", "0"), ("sp_l2", "197")],
                    vec![],
                ),
                node(
                    3050,
                    3,
                    "顶鞍座1",
                    "Saddle",
                    &[("p_SaddleLoc", "600"), ("j_BaseplateWidth", "170")],
                    &[("az_angle", "0"), ("az_coverang", "120"), ("g_Specification", "BI 273-F")],
                    vec![],
                ),
                node(
                    3520,
                    3,
                    "卧式容器平台1",
                    "HorizPlatform",
                    &[("f_Distance", "700")],
                    &[
                        ("HCP_H", "700"),
                        ("HCP_platformInformation", "0|750|1*4000|750|1*4000|-750|1*0|-750|1"),
                        ("ld_hrHeight", "1190"),
                    ],
                    vec![],
                ),
                node(
                    3240,
                    3,
                    "L1",
                    "Ladder",
                    &[("g_startHeight", "0"), ("h_endHeight", "3000"), ("ed_angle", "90")],
                    &[("ld_W", "500"), ("ld_isHavePCH", "0")],
                    vec![],
                ),
                node(
                    3010,
                    3,
                    "A型支腿1",
                    "Leg",
                    &[],
                    &[("LegType", "C"), ("leg_H0", "950"), ("leg_num", "6"), ("leg_aq", "200"), ("leg_toweldline", "50"), ("leg_startangle", "30"), ("leg_withPad", "1")],
                    vec![],
                ),
                node(
                    3020,
                    3,
                    "耳座1",
                    "EarLug",
                    &[],
                    &[("ear_lug_position", "2350"), ("ear_lug_count", "2"), ("ear_lug_start_angle", "90")],
                    vec![],
                ),
            ],
        );

        let mut root_json = document(vec![head, cyl]);
        root_json["root"]["contrast"] = serde_json::json!({
            "itemno": "V-202",
            "Title": "精馏塔",
            "DesignPressureA": "1.2",
            "SEISMICINTENSITY": "不设防",
            "InsulationLayerA": "1",
            "insuthicknessA": "60",
            "siteclass": "Ⅱ",
            "SNOWLOAD": "450",
            "WorkingPressureA": "0.9",
            "WorkingTemperatureA": "85",
            "fillfactorA": "0.88",
            "pwhtA": "需要",
            "FLUIDPROPERTYANDTYPEA": "轻度危害，易爆",
            "REGULATIONCN": "TSG 21-2016",
            "mtplatenameA": "S30408",
            "mtpipenameA": "S30408",
            "mtforgingnameA": "16Mn",
            "mtforgingclassA": "Ⅲ",
            "mtstudnameA": "35CrMoA",
            "mtgasketnameA": "缠绕垫S30408+柔性石墨",
            "mtstructureplatenameA": "Q235B",
            "mtTube_Name": "S31603"
        });
        let bytes = fixture_zip(root_json)?;
        let (doc, report) = parse_ghpv_bytes_with_report(&bytes, "V-202")?;

        // 1. 根 contrast 主材预设与扩展工程键
        assert_eq!(doc.meta.material_preset.shell_plate, "S30408");
        assert_eq!(doc.meta.material_preset.flange_forging, "16MnⅢ");
        assert_eq!(doc.meta.material_preset.internal_part, "S31603");
        assert_eq!(doc.meta.extra_params.get("保温层厚度(mm)").map(String::as_str), Some("60"));
        assert_eq!(doc.meta.extra_params.get("场地类别").map(String::as_str), Some("Ⅱ类"));
        assert_eq!(doc.meta.extra_params.get("充装系数").map(String::as_str), Some("0.88"));
        assert_eq!(doc.meta.extra_params.get("介质特性").map(String::as_str), Some("轻度危害，易爆"));

        // 2. 封头接管 N6 不误加母壳半径 (1016)
        let n6 = &doc.assemblies[0].main_chain[0].attachments[0];
        assert!(
            matches!(n6.kind, AttachmentKind::Nozzle { projection_mm, .. } if (projection_mm - 666.0).abs() < 1e-6),
            "封头接管 N6 外伸应保持 666mm：{:?}",
            n6.kind
        );

        // 3. 筒体附件真值：吊耳 / 顶鞍座 / 卧式平台 / 梯子 / 支腿 / 耳座
        let atts = &doc.assemblies[0].main_chain[1].attachments;
        assert!(matches!(
            atts[0].kind,
            AttachmentKind::LiftingLug { axial_offset_mm, .. } if (axial_offset_mm - 3600.0).abs() < 1e-6
        ));
        assert!(matches!(
            &atts[1].kind,
            AttachmentKind::Saddle { spec, .. } if (spec.angle_deg - 0.0).abs() < 1e-6
        ));
        assert!(matches!(
            atts[2].kind,
            AttachmentKind::Platform { width_mm, guardrail_height_mm, is_horizontal_vessel: true, .. }
                if (width_mm - 1500.0).abs() < 1e-6 && (guardrail_height_mm - 1190.0).abs() < 1e-6
        ));
        assert!(matches!(
            atts[3].kind,
            AttachmentKind::Ladder { has_safety_cage: false, .. }
        ));
        assert!(matches!(
            atts[4].kind,
            AttachmentKind::SupportLeg { leg_type: LegType::TypeC, count: 6, leg_height_mm, .. }
                if (leg_height_mm - 950.0).abs() < 1e-6
        ));
        assert!(matches!(
            atts[5].kind,
            AttachmentKind::SupportLug { axial_offset_mm, count: 2, start_angle_deg, .. }
                if (axial_offset_mm - 2350.0).abs() < 1e-6 && (start_angle_deg - 90.0).abs() < 1e-6
        ));

        // 审计：上述附件均已命中真实高惠键，不应再报对应字段默认/护栏高度/安全笼假定常数
        assert!(!report.warnings.iter().any(|w| w.detail.contains("平台护栏高度固定 1050")));
        assert!(!report.warnings.iter().any(|w| w.detail.contains("吊耳定位/角度/外伸")));
        assert!(!report.warnings.iter().any(|w| w.detail.contains("梯子角度或安全笼")));

        // 导出往返保留顶鞍座 0° / 护栏 1190 / 梯子无安全笼 / 主材预设
        let exported = export_ghpv_bytes(&doc)?;
        let (back, _) = parse_ghpv_bytes_with_report(&exported, "V-202")?;
        let back_atts = &back.assemblies[0].main_chain[1].attachments;
        assert!(matches!(
            &back_atts[1].kind,
            AttachmentKind::Saddle { spec, .. } if spec.angle_deg.abs() < 1e-6
        ));
        assert!(matches!(
            back_atts[2].kind,
            AttachmentKind::Platform { guardrail_height_mm, is_horizontal_vessel: true, .. }
                if (guardrail_height_mm - 1190.0).abs() < 1e-6
        ));
        assert!(matches!(back_atts[3].kind, AttachmentKind::Ladder { has_safety_cage: false, .. }));

        // 端盖/平盖 (1130) 与罐顶 (1190) 轴向接管导入导出对称保持外伸不误加/扣母壳半径
        let cover_head = chain(
            "平盖1",
            node(
                1130,
                2,
                "平盖1",
                "FlatCover",
                &[("fh_Dc", "1200"), ("fh_deth", "20")],
                &[],
                vec![],
            ),
            vec![node(
                3030,
                3,
                "N_COVER",
                "Nozzle",
                &[("dn", "100"), ("att_gbfl_outl", "450")],
                &[("att_gbfl_outl", "450"), ("att_gbfl_startl", "0")],
                vec![],
            )],
        );
        let roof_head = chain(
            "罐顶1",
            node(
                1190,
                2,
                "罐顶1",
                "TankRoof",
                &[("TankRoof_Dome_D1", "2400"), ("TankRoof_Type", "自支撑拱顶")],
                &[],
                vec![],
            ),
            vec![node(
                3030,
                3,
                "N_ROOF",
                "Nozzle",
                &[("dn", "150"), ("att_gbfl_outl", "520")],
                &[("att_gbfl_outl", "520"), ("att_gbfl_startl", "0")],
                vec![],
            )],
        );
        let cap_bytes = fixture_zip(document(vec![cover_head, roof_head]))?;
        let (cap_doc, _) = parse_ghpv_bytes_with_report(&cap_bytes, "CAP-SYM")?;
        let cover_noz = &cap_doc.assemblies[0].main_chain[0].attachments[0];
        let roof_noz = &cap_doc.assemblies[0].main_chain[1].attachments[0];
        assert!(
            matches!(cover_noz.kind, AttachmentKind::Nozzle { projection_mm, .. } if (projection_mm - 450.0).abs() < 1e-6),
            "平盖接管导入应保持 450mm：{:?}",
            cover_noz.kind
        );
        assert!(
            matches!(roof_noz.kind, AttachmentKind::Nozzle { projection_mm, .. } if (projection_mm - 520.0).abs() < 1e-6),
            "罐顶接管导入应保持 520mm：{:?}",
            roof_noz.kind
        );
        let cap_exported = export_ghpv_bytes(&cap_doc)?;
        let (cap_back, _) = parse_ghpv_bytes_with_report(&cap_exported, "CAP-SYM")?;
        assert!(matches!(
            cap_back.assemblies[0].main_chain[0].attachments[0].kind,
            AttachmentKind::Nozzle { projection_mm, .. } if (projection_mm - 450.0).abs() < 1e-6
        ));
        assert!(matches!(
            cap_back.assemblies[0].main_chain[1].attachments[0].kind,
            AttachmentKind::Nozzle { projection_mm, .. } if (projection_mm - 520.0).abs() < 1e-6
        ));
        Ok(())
    }
}
