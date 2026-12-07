//! L3 工业数字化交付导出引擎（STEP AP214 & AutoCAD R12 AC1009 DXF）
//! 严格遵循 HuyangPV L0→L5 分层门禁：
//! - 仅依赖 L0~L2（`pv-geom` / `pv-standards` / `pv-model` / `pv-lining` / `pv-kernel` / `pv-calc`）
//! - 严禁依赖同层 L3 crate（`pv-fab-quote` / `pv-viewport` / `pv-storage`）与任何 GUI/GPU 库
//! - 全线零 `unsafe`、`unwrap`、`expect`、`panic`、`todo!`

pub mod bom_workbook;
pub mod csv;
pub mod dto;
pub mod dwg;
pub mod dxf;
pub mod error;
pub mod excel;
pub mod fea;
pub mod html_viewer;
pub mod issue_gate;
pub mod layout_ir;
pub mod mesh_export;
pub mod pdms;
pub mod rev_diff;
pub mod sei_gate;
pub mod sha256;
pub mod step;
pub mod word;
pub mod xlsx_writer;

pub use bom_workbook::{
    BomWorkbookInput, ExcelBomLine, ExcelBomSnapshot, ExcelProcurementRow, ExcelProcurementSource,
    ExcelProcurementUnit, ExcelQuoteColumns, ExcelQuoteSummary, ExcelStandardMark,
    derive_procurement_from_snapshot, export_bom_workbook_xlsx_to_bytes,
    export_bom_workbook_xlsx_to_file,
};
pub use csv::{
    TechSpecRow, TechSpecTable, export_tech_spec_csv_to_file, export_tech_spec_csv_to_string,
};
pub use dto::{ExportBomRow, ExportBomTable, ExportReport, ExportStats, ExportTechSummary};
pub use dwg::{
    DwgExportOptions, DwgVersion, ExternalDwgSummary, export_dwg_to_file,
    export_dwg_to_file_with_compliance, inspect_external_dwg,
};
pub use dxf::{
    DrawingLanguage, DxfExportOptions, DxfTextEncoding, EllipticalHeadBlankSheetParams,
    FabricationDxfOptions, FoundationLoadSummary, FoundationSupportKind, HlrDxfOptions,
    HlrViewPreset, NozzleManholeSheetParams, PaperSize, PartDrawingBundleReport, PartDrawingEntry,
    PartDrawingFileItem, PartDrawingKind, PipeFlangeSheetParams, SaddleFoundationPoint,
    SaddleSheetParams, SheetPickKind, ShellWeldSeamEntry, ShellWeldSeamReport,
    TubesheetLayoutSheetParams, VesselFlangeSheetParams, WeldingDetailKind, WeldingDetailParams,
    analyze_shell_weld_seams, build_elliptical_head_blank_sheet, build_foundation_layout_sheet,
    build_hlr_projection_sheet, build_nozzle_manhole_sheet, build_pipe_flange_sheet,
    build_saddle_sheet, build_tubesheet_layout_sheet, build_vessel_flange_sheet,
    collect_part_drawings, decode_pick_tag, export_all_part_drawings,
    export_all_part_drawings_with_compliance, export_dxf_to_file, export_dxf_to_string,
    export_fabrication_dxf_to_file, export_fabrication_dxf_to_string,
    export_foundation_dxf_to_file, export_foundation_dxf_to_string, export_foundation_load_csv,
    export_hlr_projection_dxf_to_file, export_hlr_projection_dxf_to_string,
    export_selected_part_drawings, export_selected_part_drawings_with_compliance,
    export_visible_projection_dxf_to_file, export_visible_projection_dxf_to_string,
    extract_foundation_load_summary, extract_welding_detail_params, roman_detail_index,
    saddle_anchor_bolt_holes, saddle_moment_reactions_kn,
};
pub use error::ExportError;
pub use excel::{export_tech_spec_xlsx_to_bytes, export_tech_spec_xlsx_to_file};
pub use fea::{FeaExportOptions, export_fea_inp_to_file, export_fea_inp_to_string};
pub use html_viewer::{
    HtmlDeliveryOptions, export_html_delivery_to_file, export_html_delivery_to_string,
};
pub use mesh_export::{
    MeshExportFormat, MeshExportOptions, MeshExportQuality, MeshExportReport, export_mesh_to_bytes,
    export_mesh_to_file,
};
pub use pdms::{PdmsExportOptions, export_pdms_macro_to_file, export_pdms_macro_to_string};
pub use rev_diff::{
    AffectedComponent, BomChangeSummary, BomLineChange, ChangeKind, CuttingImpact,
    DesignRevisionSnapshot, FieldChange, ParamChange, QuoteChangeReport, QuoteItemChange, RevParam,
    RevisionChangeReport, WeldChange, diff_revisions, export_rev_diff_xlsx_to_bytes,
    export_rev_diff_xlsx_to_file, rev_diff_report_csv, rev_diff_report_markdown,
};
pub use step::{
    StepExportMode, StepExportOptions, StepUpAxis, export_step_to_file, export_step_to_string,
};
pub use word::{export_tech_spec_docx_to_bytes, export_tech_spec_docx_to_file};

use pv_kernel::EvaluatedScene;
use pv_model::PvDocument;
use std::path::Path;

/// 快捷导出 STEP AP214 文件（中文属性树 + 万管原型复用 / 配管精简模式）
pub fn export_step_ap214(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
    options: &StepExportOptions,
) -> Result<ExportReport, ExportError> {
    export_step_to_file(path, doc, scene, tech, options)
}

/// 快捷导出 AutoCAD R12 (AC1009) 2D DXF 工程图（主视图 + 管口方位图 + 展开图 + 四大表格）
pub fn export_dxf_r12(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    bom: Option<&ExportBomTable>,
    tech: Option<&ExportTechSummary>,
    options: &DxfExportOptions,
) -> Result<ExportReport, ExportError> {
    export_dxf_to_file(path, doc, scene, bom, tech, options)
}

/// 快捷导出原生二进制 AutoCAD `.dwg` 2D 工程施工图（默认 AutoCAD 2018 AC1032）
pub fn export_dwg_native(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    bom: Option<&ExportBomTable>,
    tech: Option<&ExportTechSummary>,
    options: &DwgExportOptions,
) -> Result<ExportReport, ExportError> {
    export_dwg_to_file(path, doc, scene, bom, tech, options)
}

/// 快捷导出原生二进制 AutoCAD `.dwg` 2D 工程施工图并执行签发/水印合规门禁
pub fn export_dwg_native_with_compliance(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    bom: Option<&ExportBomTable>,
    tech: Option<&ExportTechSummary>,
    options: &DwgExportOptions,
    compliance: &issue_gate::ExportComplianceContext,
) -> Result<ExportReport, ExportError> {
    export_dwg_to_file_with_compliance(path, doc, scene, bom, tech, options, compliance)
}

/// 快捷导出 AutoCAD R12 (AC1009) 独立车间制造图 DXF（筒节/裙座展开排板 + 马鞍开孔下料 + 环板/封头下料）
pub fn export_fabrication_dxf_r12(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    options: &FabricationDxfOptions,
) -> Result<ExportReport, ExportError> {
    export_fabrication_dxf_to_file(path, doc, scene, options)
}

/// 快捷导出「当前可见构件」正交投影轮廓 AC1009 DXF（对齐高惠手册 §3.9）
pub fn export_visible_projection_dxf_r12(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    encoding: DxfTextEncoding,
) -> Result<ExportReport, ExportError> {
    export_visible_projection_dxf_to_file(path, doc, scene, encoding)
}
