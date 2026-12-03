//! 原生二进制 AutoCAD DWG 导出与外部 DWG 节点图检查模块（基于 `acadrust`，MPL-2.0）
//!
//! 特点：
//! - 零外部软件依赖（无需安装 AutoCAD 或 ODA File Converter），纯 Rust 原生写出 R2000–R2018 `.dwg`；
//! - 默认输出 `AutoCAD 2018 (AC1032)` Unicode 版本，中文、公差符号（Φ/±/≤）零乱码；
//! - 由 `DrawingSheet` IR 直接构建 `acadrust::CadDocument`（不经 R12 临时 DXF 中转），
//!   与布局层 `build_engineering_sheet_with_meta` 唯一矢量真源同步；
//! - 总图输出原生可编辑 `DIMENSION`（线性 / 直径 / 半径 / 角度）与 `MTEXT`，
//!   标注文字保持真实毫米值，图纸空间 1:1 模式经 DIMLFAC 语义还原测量值；
//! - 内置写完自动重读自检，防止空图或图元丢失；
//! - 提供 `inspect_external_dwg` 供用户加载自有版权的企业标准 `.dwg` 节点图或图框。

use crate::dto::{ExportBomTable, ExportReport, ExportStats, ExportTechSummary};
use crate::dxf::DxfExportOptions;
use crate::dxf::layers::{STANDARD_LAYERS, STANDARD_LINETYPES, compute_ltscale};
use crate::dxf::layout::{NativeDimensionSpec, build_engineering_sheet_with_meta};
use crate::dxf::sheet::{CadLayer, DrawingSheet, Entity2D, LayerId, TextAlign};
use crate::error::ExportError;
use crate::issue_gate::ExportComplianceContext;
use acadrust::entities::lwpolyline::LwVertex;
use acadrust::entities::{
    Arc, Circle, Dimension, Line, LwPolyline, MText,
    dimension::{DimensionAngular2Ln, DimensionDiameter, DimensionLinear, DimensionRadius},
};
use acadrust::tables::{DimStyle, Layer, LineType, LineTypeElement};
use acadrust::types::{Color, Vector2, Vector3};
use pv_kernel::EvaluatedScene;
use pv_model::PvDocument;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// 原生 `.dwg` 目标版本（默认 `R2018` = `AC1032`，原生 Unicode 支持中文）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum DwgVersion {
    /// AutoCAD 2000 (`AC1015`)
    R2000,
    /// AutoCAD 2004 (`AC1018`)
    R2004,
    /// AutoCAD 2007 (`AC1021`)
    R2007,
    /// AutoCAD 2010 (`AC1024`)
    R2010,
    /// AutoCAD 2013 (`AC1027`)
    R2013,
    /// AutoCAD 2018+ (`AC1032`，推荐默认)
    #[default]
    R2018,
}

impl DwgVersion {
    /// 映射为 `acadrust::DxfVersion`
    #[must_use]
    pub const fn to_acadrust(self) -> acadrust::DxfVersion {
        match self {
            Self::R2000 => acadrust::DxfVersion::AC1015,
            Self::R2004 => acadrust::DxfVersion::AC1018,
            Self::R2007 => acadrust::DxfVersion::AC1021,
            Self::R2010 => acadrust::DxfVersion::AC1024,
            Self::R2013 => acadrust::DxfVersion::AC1027,
            Self::R2018 => acadrust::DxfVersion::AC1032,
        }
    }

    /// 人类可读版本标签
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::R2000 => "DWG AC1015 (AutoCAD 2000)",
            Self::R2004 => "DWG AC1018 (AutoCAD 2004)",
            Self::R2007 => "DWG AC1021 (AutoCAD 2007)",
            Self::R2010 => "DWG AC1024 (AutoCAD 2010)",
            Self::R2013 => "DWG AC1027 (AutoCAD 2013)",
            Self::R2018 => "DWG AC1032 (AutoCAD 2018)",
        }
    }
}

/// 原生 `.dwg` 工程施工图导出选项
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DwgExportOptions {
    /// 复用的 2D 图纸排版选项（图幅、比例、语言、管口明细表拆表、SEC-28 签审门禁等）
    #[serde(default)]
    pub dxf_options: DxfExportOptions,
    /// 目标 DWG 格式版本（默认 `R2018`）
    #[serde(default)]
    pub version: DwgVersion,
    /// 写出后是否用 `DwgReader` 自动重读校验图元完整性（默认开启）
    #[serde(default = "default_verify_roundtrip")]
    pub verify_roundtrip: bool,
}

const fn default_verify_roundtrip() -> bool {
    true
}

impl Default for DwgExportOptions {
    fn default() -> Self {
        Self {
            dxf_options: DxfExportOptions::default(),
            version: DwgVersion::R2018,
            verify_roundtrip: true,
        }
    }
}

/// 外部企业标准 `.dwg` 节点图 / 图块校验摘要
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ExternalDwgSummary {
    /// 源文件路径
    pub path: String,
    /// 文件大小（字节）
    pub byte_len: usize,
    /// 识别到的 DWG 版本标识
    pub version_label: String,
    /// 读取到的模型空间图元数量
    pub entity_count: usize,
}

/// 检查用户自有外部 `.dwg` 节点图或企业图框的可读性与图元数
pub fn inspect_external_dwg(path: impl AsRef<Path>) -> Result<ExternalDwgSummary, ExportError> {
    let path_ref = path.as_ref();
    let meta = std::fs::metadata(path_ref).map_err(|e| {
        ExportError::Io(format!("无法访问外部 DWG 文件 {}: {e}", path_ref.display()))
    })?;
    let mut reader = acadrust::DwgReader::from_file(path_ref)
        .map_err(|e| ExportError::Io(format!("打开外部 DWG 文件失败: {e}")))?;
    let cad_doc = reader
        .read()
        .map_err(|e| ExportError::InvalidParameter(format!("解析外部 DWG 文件失败: {e}")))?;
    let entity_count = cad_doc.entities().count();
    Ok(ExternalDwgSummary {
        path: path_ref.display().to_string(),
        byte_len: meta.len() as usize,
        version_label: format!("{:?}", cad_doc.version),
        entity_count,
    })
}

/// 生成进程与时间戳唯一的临时文件路径，确保并发导出互不覆盖
fn unique_temp_path(target: &Path, suffix: &str) -> PathBuf {
    let pid = std::process::id();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let stem = target
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("drawing");
    target.with_file_name(format!(".{stem}.{pid}.{nanos}.{suffix}"))
}

/// 导出原生二进制 AutoCAD `.dwg` 2D 工程施工图至指定路径
pub fn export_dwg_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    bom: Option<&ExportBomTable>,
    tech: Option<&ExportTechSummary>,
    options: &DwgExportOptions,
) -> Result<ExportReport, ExportError> {
    export_dwg_to_file_inner(path, doc, scene, bom, tech, options, None)
}

/// 导出原生二进制 AutoCAD `.dwg` 2D 工程施工图并强制执行 `ExportComplianceContext` 签发/水印双门禁
pub fn export_dwg_to_file_with_compliance(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    bom: Option<&ExportBomTable>,
    tech: Option<&ExportTechSummary>,
    options: &DwgExportOptions,
    compliance: &ExportComplianceContext,
) -> Result<ExportReport, ExportError> {
    export_dwg_to_file_inner(path, doc, scene, bom, tech, options, Some(compliance))
}

fn export_dwg_to_file_inner(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    bom: Option<&ExportBomTable>,
    tech: Option<&ExportTechSummary>,
    options: &DwgExportOptions,
    compliance: Option<&ExportComplianceContext>,
) -> Result<ExportReport, ExportError> {
    let fallback_bom;
    let effective_bom = match bom {
        Some(b) => b,
        None => {
            fallback_bom = ExportBomTable::from_document_and_scene(doc, scene);
            &fallback_bom
        }
    };

    let mut build =
        build_engineering_sheet_with_meta(doc, scene, effective_bom, tech, &options.dxf_options)?;
    let mut gate_warnings = Vec::new();
    if let Some(ctx) = compliance {
        let outcome = ctx.enforce_sheet(&mut build.sheet)?;
        if outcome.draft_watermark_stamped {
            gate_warnings.push(
                "检测到图纸含未闭环 TBD/待定项，已在原生 DWG 内自动加盖草稿水印 (PV_DRAFT)"
                    .to_string(),
            );
        }
        if outcome.sketch_watermark_stamped {
            gate_warnings.push(
                "未满足四级审签，已在原生 DWG 内自动加盖非施工图提示水印 (PV_WATERMARK)"
                    .to_string(),
            );
        }
    }
    let mut report = write_sheet_with_dims_to_dwg_file(
        path,
        &build.sheet,
        &build.native_dims,
        build.paper_dimlfac,
        options.version,
        options.verify_roundtrip,
    )?;
    report.warnings.extend(gate_warnings);
    Ok(report)
}

/// 将 `DrawingSheet` IR 与原生标注清单直接构建为 `acadrust::CadDocument`
///
/// - 图层：内建 14 层 + 图纸驻留表全部自定义层（含 `PV_DRAFT`），颜色/线型对齐 DXF 图层表；
/// - 图元：Line / Circle / Arc / LwPolyline / MText（绑定 `PV_CN` 中文样式）；
/// - 标注：`native_dims` 产出原生可编辑 `DIMENSION`（线性 / 直径 / 半径 / 角度），
///   文字覆盖为真实毫米值；`paper_dimlfac` 写入 `PV_GB` 标注样式的 `DIMLFAC` 字段
///   （图纸空间 1:1 模式下显示值 = 几何测量 × DIMLFAC = 覆写文本，口径一致，评审 P2-4）；
fn sheet_to_cad_document(
    sheet: &DrawingSheet,
    native_dims: &[NativeDimensionSpec],
    paper_dimlfac: f64,
    version: DwgVersion,
) -> (acadrust::CadDocument, Vec<String>) {
    let mut cad = acadrust::CadDocument::new();
    cad.version = version.to_acadrust();
    let mut warnings = Vec::new();

    // 0. DIMSTYLE 表：PV_GB 标注样式承载 DIMLFAC 测量比例（1:1 缩实体模式的显示还原口径）
    if (paper_dimlfac - 1.0).abs() > 1e-9 {
        let mut ds = DimStyle::new("PV_GB");
        ds.dimlfac = paper_dimlfac.max(1e-6);
        if let Err(e) = cad.dim_styles.add(ds) {
            warnings.push(format!("DWG 标注样式表添加 PV_GB 失败: {e}"));
        }
    }

    // 1. 线型表（CadDocument::new 已预建 CONTINUOUS/ByLayer/ByBlock，避免重名重复添加）
    for lt in STANDARD_LINETYPES {
        if cad.line_types.get(lt.name).is_some() {
            continue;
        }
        let mut entry = LineType::new(lt.name);
        entry.description = lt.description.to_string();
        entry.pattern_length = lt.pattern_length;
        entry.elements = lt
            .dashes
            .iter()
            .map(|&d| LineTypeElement::dash(d))
            .collect();
        if let Err(e) = cad.line_types.add(entry) {
            warnings.push(format!("DWG 线型表添加「{}」失败: {e}", lt.name));
        }
    }

    // 2. 图层表：内建 14 层 + 驻留表自定义层（含 PV_DRAFT 草稿水印层）
    for l in STANDARD_LAYERS {
        if cad.layers.get(l.name).is_some() {
            continue;
        }
        let mut lay = Layer::new(l.name);
        lay.color = Color::from_index(i16::from(l.aci_color));
        lay.line_type = l.linetype.to_string();
        if let Err(e) = cad.layers.add(lay) {
            warnings.push(format!("DWG 图层表添加「{}」失败: {e}", l.name));
        }
    }
    for i in 0..sheet.layer_table.len() {
        let Some(name) = sheet
            .layer_table
            .get(LayerId(u16::try_from(i).unwrap_or(u16::MAX)))
        else {
            continue;
        };
        if CadLayer::from_builtin_name(name).is_some() || cad.layers.get(name).is_some() {
            continue;
        }
        let mut lay = Layer::new(name);
        lay.color = Color::from_index(7);
        lay.line_type = "CONTINUOUS".to_string();
        if let Err(e) = cad.layers.add(lay) {
            warnings.push(format!("DWG 图层表添加自定义层「{name}」失败: {e}"));
        }
    }

    // 3. 头部全局线型比例（与 DXF 端 $LTSCALE 一致）
    cad.header.linetype_scale = compute_ltscale(sheet.scale);

    // 4. 2D 图元映射
    for entity in &sheet.entities {
        let built = match entity {
            Entity2D::Line {
                layer,
                x1,
                y1,
                x2,
                y2,
                ..
            } => {
                let mut e = Line::new();
                e.common.layer = (*layer).to_string();
                e.start = Vector3::new(*x1, *y1, 0.0);
                e.end = Vector3::new(*x2, *y2, 0.0);
                Some(acadrust::EntityType::Line(e))
            }
            Entity2D::Circle {
                layer,
                cx,
                cy,
                radius,
                ..
            } => {
                let mut e = Circle::new();
                e.common.layer = (*layer).to_string();
                e.center = Vector3::new(*cx, *cy, 0.0);
                e.radius = *radius;
                Some(acadrust::EntityType::Circle(e))
            }
            Entity2D::Arc {
                layer,
                cx,
                cy,
                radius,
                start_angle_deg,
                end_angle_deg,
                ..
            } => {
                let mut e = Arc::new();
                e.common.layer = (*layer).to_string();
                e.center = Vector3::new(*cx, *cy, 0.0);
                e.radius = *radius;
                e.start_angle = start_angle_deg.to_radians();
                e.end_angle = end_angle_deg.to_radians();
                Some(acadrust::EntityType::Arc(e))
            }
            Entity2D::Polyline {
                layer,
                points,
                closed,
                ..
            } => {
                let mut e = LwPolyline::new();
                e.common.layer = (*layer).to_string();
                e.vertices = points
                    .iter()
                    .map(|&(px, py)| LwVertex::new(Vector2::new(px, py)))
                    .collect();
                e.is_closed = *closed;
                Some(acadrust::EntityType::LwPolyline(e))
            }
            Entity2D::Text {
                layer,
                x,
                y,
                height,
                rotation_deg,
                align,
                content,
                ..
            } => {
                let mut e = MText::new();
                e.common.layer = (*layer).to_string();
                e.value = content.clone();
                e.insertion_point = Vector3::new(*x, *y, 0.0);
                e.height = *height;
                e.rotation = rotation_deg.to_radians();
                e.style = "PV_CN".to_string();
                e.attachment_point = match align {
                    TextAlign::Left => acadrust::entities::mtext::AttachmentPoint::BottomLeft,
                    TextAlign::Center => acadrust::entities::mtext::AttachmentPoint::BottomCenter,
                    TextAlign::Right => acadrust::entities::mtext::AttachmentPoint::BottomRight,
                };
                Some(acadrust::EntityType::MText(Box::new(e)))
            }
        };
        if let Some(ent) = built
            && let Err(e) = cad.add_entity(ent)
        {
            warnings.push(format!("DWG 图元添加失败（已跳过）: {e}"));
        }
    }

    // 5. 原生 DIMENSION 映射（线性 / 直径 / 半径 / 角度，文字覆盖真实毫米值）
    let dim_style_name = if (paper_dimlfac - 1.0).abs() > 1e-9 {
        "PV_GB"
    } else {
        "Standard"
    };
    for spec in native_dims {
        let v3 = |p: [f64; 2]| Vector3::new(p[0], p[1], 0.0);
        let bind_style = |base: &mut acadrust::entities::dimension::DimensionBase| {
            // DIMLFAC 承载样式挂接（评审 P2-4：显示值 = 测量 × DIMLFAC = 覆写文本）
            base.style_name = dim_style_name.to_string();
        };
        let ent = match spec {
            NativeDimensionSpec::Linear {
                p1,
                p2,
                line_point,
                rotation_deg,
                text,
            } => {
                let mut d = DimensionLinear::new(v3(*p1), v3(*p2));
                d.rotation = rotation_deg.to_radians();
                d.definition_point = v3(*line_point);
                d.base = d.base.clone().with_text(text.as_str());
                bind_style(&mut d.base);
                acadrust::EntityType::Dimension(Box::new(Dimension::Linear(d)))
            }
            NativeDimensionSpec::Diameter {
                center,
                chord_point,
                text,
            } => {
                let mut d = DimensionDiameter::new(v3(*chord_point), v3(*center));
                d.base = d.base.clone().with_text(text.as_str());
                bind_style(&mut d.base);
                acadrust::EntityType::Dimension(Box::new(Dimension::Diameter(d)))
            }
            NativeDimensionSpec::Radius {
                center,
                point,
                text,
            } => {
                let mut d = DimensionRadius::new(v3(*center), v3(*point));
                d.base = d.base.clone().with_text(text.as_str());
                bind_style(&mut d.base);
                acadrust::EntityType::Dimension(Box::new(Dimension::Radius(d)))
            }
            NativeDimensionSpec::Angular {
                line1,
                line2,
                arc_point,
                text,
            } => {
                // 角度标注四点语义：first/second = 线 1 两端，angle_vertex/definition = 线 2 两端，
                // 尺寸弧定位点由 arc_point 给出
                let mut d = DimensionAngular2Ln::new(v3(line1[0]), v3(line1[1]), v3(line2[0]));
                d.second_point = v3(line1[1]);
                d.angle_vertex = v3(line2[0]);
                d.definition_point = v3(line2[1]);
                d.dimension_arc = v3(*arc_point);
                d.base = d.base.clone().with_text(text.as_str());
                bind_style(&mut d.base);
                acadrust::EntityType::Dimension(Box::new(Dimension::Angular2Ln(d)))
            }
        };
        if let Err(e) = cad.add_entity(ent) {
            warnings.push(format!("DWG 原生标注添加失败（已跳过）: {e}"));
        }
    }

    (cad, warnings)
}

/// 将任意 `DrawingSheet`（总图或独立部件图）原子写出为原生二进制 AutoCAD `.dwg` 文件
pub(crate) fn write_sheet_to_dwg_file(
    path: impl AsRef<Path>,
    sheet: &DrawingSheet,
    version: DwgVersion,
    verify_roundtrip: bool,
) -> Result<ExportReport, ExportError> {
    write_sheet_with_dims_to_dwg_file(path, sheet, &[], 1.0, version, verify_roundtrip)
}

/// 带原生标注清单的 DWG 原子写出（总图用；部件图后续接入同一路径）
///
/// `paper_dimlfac` 为 DIMLFAC 测量比例因子：图纸空间 1:1 缩实体模式下等于出图比例分母
/// （显示值 = 几何测量 × DIMLFAC = 覆写文本真实值），默认 1.0。
pub(crate) fn write_sheet_with_dims_to_dwg_file(
    path: impl AsRef<Path>,
    sheet: &DrawingSheet,
    native_dims: &[NativeDimensionSpec],
    paper_dimlfac: f64,
    version: DwgVersion,
    verify_roundtrip: bool,
) -> Result<ExportReport, ExportError> {
    let source_entity_count = sheet.entities.len();
    let (cad_doc, mut warnings) = sheet_to_cad_document(sheet, native_dims, paper_dimlfac, version);

    let path_ref = path.as_ref();
    if let Some(parent) = path_ref.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建 DWG 导出目录失败: {e}")))?;
    }

    let tmp_dwg = unique_temp_path(path_ref, "tmp.dwg");

    if let Err(e) = acadrust::DwgWriter::write_to_file(&tmp_dwg, &cad_doc) {
        let _ = std::fs::remove_file(&tmp_dwg);
        return Err(ExportError::Io(format!("写出原生 DWG 失败: {e}")));
    }

    std::fs::rename(&tmp_dwg, path_ref).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_dwg);
        ExportError::Io(format!("原子落盘 DWG 文件失败: {e}"))
    })?;

    let byte_len = std::fs::metadata(path_ref)
        .map(|m| m.len() as usize)
        .unwrap_or(0);

    let mut verified_entities = source_entity_count;
    if verify_roundtrip {
        match acadrust::DwgReader::from_file(path_ref).and_then(|mut r| r.read()) {
            Ok(reopened) => {
                verified_entities = reopened.entities().count();
                if verified_entities == 0 && source_entity_count > 0 {
                    warnings.push(
                        "DWG 写出后重读校验返回 0 个图元，建议同时保留 .dxf 并在 AutoCAD 中核对"
                            .to_string(),
                    );
                }
            }
            Err(e) => {
                warnings.push(format!("DWG 写出后重读自检告警: {e}"));
            }
        }
    }

    Ok(ExportReport {
        format: version.label().to_string(),
        output_path: Some(path_ref.display().to_string()),
        stats: ExportStats {
            byte_len,
            entity_count: verified_entities,
            instanced_tube_count: 0,
            tube_prototype_count: 0,
        },
        warnings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_kernel::evaluate_document;
    use pv_model::presets;

    /// 必过 TDD：原生 DWG 必须经由 DrawingSheet 直出，包含可编辑原生 DIMENSION
    /// （线性/直径/半径/角度至少一种）与 MTEXT 文本，且图层表含内建工程图层
    #[test]
    fn test_dwg_contains_native_dimension_entities() -> Result<(), ExportError> {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let out_path =
            std::env::temp_dir().join(format!("pv_t3a1_dims_{}.dwg", std::process::id()));
        let _ = std::fs::remove_file(&out_path);
        let rep = export_dwg_to_file(
            &out_path,
            &doc,
            &scene,
            None,
            None,
            &DwgExportOptions::default(),
        )?;
        assert!(rep.stats.byte_len > 1024, "原生 DWG 文件大小应大于 1KB");

        // 重读校验：存在原生 DIMENSION（可编辑标注）与 MTEXT 文本实体
        let mut reader = acadrust::DwgReader::from_file(&out_path)
            .map_err(|e| ExportError::InvalidParameter(format!("重读 DWG 失败: {e}")))?;
        let cad = reader
            .read()
            .map_err(|e| ExportError::InvalidParameter(format!("解析 DWG 失败: {e}")))?;
        let mut dim_cnt = 0_usize;
        let mut mtext_cnt = 0_usize;
        for ent in cad.entities() {
            match ent {
                acadrust::EntityType::Dimension(_) => dim_cnt += 1,
                acadrust::EntityType::MText(_) => mtext_cnt += 1,
                _ => {}
            }
        }
        assert!(
            dim_cnt >= 1,
            "原生 DWG 必须包含原生 DIMENSION 标注实体，实际 {dim_cnt}"
        );
        assert!(
            mtext_cnt >= 1,
            "原生 DWG 文本必须为 MTEXT 实体，实际 {mtext_cnt}"
        );
        // 图层表含内建工程图层（自定义层机制生效）
        assert!(
            cad.layers.get("PV_OUTLINE").is_some(),
            "DWG 图层表必须包含 PV_OUTLINE 工程图层"
        );
        let _ = std::fs::remove_file(&out_path);
        Ok(())
    }

    /// 评审 P2-6：线性/直径/半径/角度四类原生 DIMENSION 全部可直出；
    /// 评审 P2-4：非 1:1 模式 DIMLFAC 因子经 PV_GB 标注样式落表
    #[test]
    fn sheet_to_cad_document_maps_all_four_dimension_kinds_and_dimlfac_style() {
        let sheet = DrawingSheet::new(420.0, 297.0, 1.0);
        let dims = vec![
            NativeDimensionSpec::Linear {
                p1: [10.0, 10.0],
                p2: [110.0, 10.0],
                line_point: [60.0, 24.0],
                rotation_deg: 0.0,
                text: "100".to_string(),
            },
            NativeDimensionSpec::Diameter {
                center: [200.0, 60.0],
                chord_point: [230.0, 60.0],
                text: "Φ60".to_string(),
            },
            NativeDimensionSpec::Radius {
                center: [200.0, 180.0],
                point: [230.0, 180.0],
                text: "R30".to_string(),
            },
            NativeDimensionSpec::Angular {
                line1: [[300.0, 20.0], [360.0, 20.0]],
                line2: [[300.0, 20.0], [300.0, 80.0]],
                arc_point: [340.0, 46.0],
                text: "90.0°".to_string(),
            },
        ];
        let (cad, warnings) = sheet_to_cad_document(&sheet, &dims, 20.0, DwgVersion::default());
        assert!(
            warnings.is_empty(),
            "四类标注映射不应产生告警: {warnings:?}"
        );
        let dim_cnt = cad
            .entities()
            .filter(|e| matches!(e, acadrust::EntityType::Dimension(_)))
            .count();
        assert_eq!(
            dim_cnt, 4,
            "线性/直径/半径/角度四类应全部映射为原生 DIMENSION"
        );
        // DIMLFAC 承载样式落表且因子正确
        let ds = cad.dim_styles.get("PV_GB");
        assert!(ds.is_some(), "非 1:1 模式应落 PV_GB 标注样式(DIMLFAC)");
        assert!(
            (ds.map(|d| d.dimlfac).unwrap_or(0.0) - 20.0).abs() < 1e-9,
            "PV_GB.DIMLFAC 应等于出图比例分母 20"
        );
    }

    #[test]
    fn native_dwg_export_roundtrips_and_inspects_cleanly() -> Result<(), ExportError> {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let out_path =
            std::env::temp_dir().join(format!("huyang_pv_test_{}.dwg", std::process::id()));

        let rep = export_dwg_to_file(
            &out_path,
            &doc,
            &scene,
            None,
            None,
            &DwgExportOptions::default(),
        )?;
        assert!(rep.stats.byte_len > 1024, "原生 DWG 文件大小应大于 1KB");
        assert!(rep.stats.entity_count > 100, "重读校验图元数应大于 100");
        assert!(rep.format.contains("AC1032"));

        let summary = inspect_external_dwg(&out_path)?;
        assert_eq!(summary.entity_count, rep.stats.entity_count);
        let _ = std::fs::remove_file(&out_path);
        Ok(())
    }

    #[test]
    fn dwg_compliance_blocks_formal_tbd_and_stamps_draft() -> Result<(), ExportError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        doc.meta.design_code = "GB/T 150-2024 待定".to_string();
        let scene = evaluate_document(&doc);

        let blocked_path =
            std::env::temp_dir().join(format!("huyang_pv_test_blocked_{}.dwg", std::process::id()));
        let _ = std::fs::remove_file(&blocked_path);
        let formal = ExportComplianceContext::formal(
            crate::sei_gate::SeiComplianceGate::sample_fully_signed(),
            None,
        );
        let res = export_dwg_to_file_with_compliance(
            &blocked_path,
            &doc,
            &scene,
            None,
            None,
            &DwgExportOptions::default(),
            &formal,
        );
        assert!(res.is_err(), "含中文待定的 DWG 正式签发必须拦截");
        assert!(!blocked_path.exists(), "被拦截的 DWG 不得落盘");

        let draft_path =
            std::env::temp_dir().join(format!("huyang_pv_test_draft_{}.dwg", std::process::id()));
        let _ = std::fs::remove_file(&draft_path);
        let draft = ExportComplianceContext::draft(None);
        let rep = export_dwg_to_file_with_compliance(
            &draft_path,
            &doc,
            &scene,
            None,
            None,
            &DwgExportOptions::default(),
            &draft,
        )?;
        assert!(
            rep.warnings.iter().any(|w| w.contains("PV_DRAFT")),
            "草稿模式含待定项必须在原生 DWG 内加盖草稿水印"
        );
        assert!(draft_path.exists());
        let _ = std::fs::remove_file(&draft_path);
        Ok(())
    }
}
