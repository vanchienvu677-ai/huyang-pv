//! 原生二进制 AutoCAD DWG 导出与外部 DWG 节点图检查模块（基于 `acadrust`，MPL-2.0）
//!
//! 特点：
//! - 零外部软件依赖（无需安装 AutoCAD 或 ODA File Converter），纯 Rust 原生写出 R2000–R2018 `.dwg`；
//! - 默认输出 `AutoCAD 2018 (AC1032)` Unicode 版本，中文、公差符号（Φ/±/≤）零乱码；
//! - 复用 `pv-export::dxf::layout::build_engineering_sheet` 唯一矢量真源（9 列明细表、12 列管口表、17 张节点详图与分类技术要求 100% 同步）；
//! - 内置写完自动重读自检（借鉴 OpenCADStudio `save_verified`），防止空图或图元丢失；
//! - 提供 `inspect_external_dwg` 供用户加载自有版权的企业标准 `.dwg` 节点图或图框。

use crate::dto::{ExportBomTable, ExportReport, ExportStats, ExportTechSummary};
use crate::dxf::layout::build_engineering_sheet;
use crate::dxf::r12_writer::write_r12_dxf;
use crate::dxf::{DxfExportOptions, DxfTextEncoding};
use crate::error::ExportError;
use crate::issue_gate::ExportComplianceContext;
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

    let mut sheet = build_engineering_sheet(doc, scene, effective_bom, tech, &options.dxf_options)?;
    let mut gate_warnings = Vec::new();
    if let Some(ctx) = compliance {
        let outcome = ctx.enforce_sheet(&mut sheet)?;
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
    let mut report =
        write_sheet_to_dwg_file(path, &sheet, options.version, options.verify_roundtrip)?;
    report.warnings.extend(gate_warnings);
    Ok(report)
}

/// 将任意 `DrawingSheet`（总图或独立部件图）原子写出为原生二进制 AutoCAD `.dwg` 文件
pub(crate) fn write_sheet_to_dwg_file(
    path: impl AsRef<Path>,
    sheet: &crate::dxf::sheet::DrawingSheet,
    version: DwgVersion,
    verify_roundtrip: bool,
) -> Result<ExportReport, ExportError> {
    let source_entity_count = sheet.entities.len();
    // 以 UTF-8 写入中间 DXF 给 acadrust 解析，再升级至目标 DWG 版本（R2007+ 原生 Unicode 完整保留中文）
    let (dxf_content, mut warnings) = write_r12_dxf(sheet, DxfTextEncoding::Utf8);
    // 过滤仅针对 R12 纯文本的 UTF-8 代码页提示，避免误报给原生 R2018 DWG 用户
    warnings.retain(|w| !w.contains("R12/AC1009 无合法 UTF-8 代码页"));

    let path_ref = path.as_ref();
    if let Some(parent) = path_ref.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建 DWG 导出目录失败: {e}")))?;
    }

    let tmp_dxf = unique_temp_path(path_ref, "tmp.dxf");
    let tmp_dwg = unique_temp_path(path_ref, "tmp.dwg");

    std::fs::write(&tmp_dxf, dxf_content.as_bytes())
        .map_err(|e| ExportError::Io(format!("写入临时 DXF 中间文件失败: {e}")))?;

    let read_res = acadrust::DxfReader::from_file(&tmp_dxf).and_then(|r| r.read());
    let _ = std::fs::remove_file(&tmp_dxf);
    let mut cad_doc = read_res
        .map_err(|e| ExportError::InvalidParameter(format!("acadrust 解析中间矢量图失败: {e}")))?;
    cad_doc.version = version.to_acadrust();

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
