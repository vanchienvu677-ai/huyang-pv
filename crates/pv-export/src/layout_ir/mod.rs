//! 双轨 2D 单一矢量 IR 版面引擎（防越界 / 防叠字确定性排版 + 机检审计 + DXF/PDF/PNG 三端同源）
//!
//! 分工：
//! - [`paper`]：冻结契约（图幅 / 矩形 / 区块 / 请求与审计报告类型）
//! - [`text_metrics`]：中英文混合字形测宽、智能断行、表格尺寸测算
//! - [`planner`]：确定性二维版面求解器（折行降宽 → 页内放置 → 自动分页 → 自动升幅）
//! - [`audit`]：确定性几何审计器（零越界 / 零重叠机检门禁）
//! - [`bridge`]：只读投影适配器（`PlannedPage` → `DrawingSheet`）
//! - [`dual_track`]：A 轨工程图 + B 轨 6 大工序车间生产图完整组装器（单一解析快照真源）
//! - [`paper_gaps`]：2D 纸面避让打断引擎（中心线/剖切线穿字压线自动断开留白）
//! - [`pdf_vector`]：纯 Rust 零依赖规范矢量 PDF 1.4 导出器（A0–A4 + ISO 线宽 + 中文）
//! - [`png_preview`]：纯 Rust 零依赖高清矢量光栅化与标准 PNG 审图输出
//!
//! 本模块不修改 `dxf/` 下任何存量文件，也不修改 `crate::lib`，所有新导出统一挂在 `layout_ir` 下。

pub mod audit;
pub mod bridge;
pub mod dual_track;
mod dual_track_shop_views;
mod dual_track_snapshot;
mod dual_track_tables;
mod dual_track_views;
pub mod paper;
mod paper_gap_grid;
mod paper_gap_spans;
pub mod paper_gaps;
pub mod pdf_vector;
pub mod planner;
pub mod png_preview;
pub mod text_metrics;

#[cfg(test)]
mod paper_gaps_tests;
#[cfg(test)]
mod tests;

pub use audit::audit_planned_document;
pub use bridge::project_page_to_drawing_sheet;
pub use dual_track::{
    CrossRefKind, CrossRefTarget, DualTrackBuildOptions, DualTrackBundle, DualTrackSheet,
    DualTrackSheetKind, build_dual_track_bundle, build_track_sheets, project_dual_track_page_dxf,
};
pub use paper::{
    AuditViolation, BINDING_EDGE_MM, DrawingTrack, LAYOUT_EPS_MM, LayoutAuditReport, LayoutRequest,
    MeasuredTable, PaperOrientation, PlacedBlock, PlannedDocument, PlannedPage, Rect2D, SizeMM,
    StandardPaper, TableColumn, TableFlow, TableInput, TableStyle, TextBoxBounds, ZoneKind,
};
pub use paper_gaps::{
    BLIND_HOLE_DASH_MM, BLIND_HOLE_GAP_MM, CENTERLINE_OVERSHOOT_MM, CutArcFragment, CutFragment,
    GAP_SUBJECT_LAYERS, GapCutter, GapObstacles, MAX_GAP_WORK, PAPER_GAP_MARGIN_MM, PaperGapStats,
    apply_paper_gap_relief, blind_hole_side_hidden_segments, extend_centerline_overshoot,
    is_gap_subject_layer, split_dash_line, text_obstacle_rect,
};
pub use pdf_vector::{
    MM_TO_PT, PdfExportOptions, export_dual_track_bundle_to_pdf_bytes,
    export_dual_track_bundle_to_pdf_file, export_dual_track_sheet_to_pdf_bytes,
    export_dual_track_sheet_to_pdf_file, export_planned_pages_to_pdf_bytes,
    iso_layer_line_width_mm,
};
pub use planner::plan_document_layout;
pub use png_preview::{
    PngRenderOptions, RenderedPng, render_sheet_to_png, render_sheet_to_png_file,
};
pub use text_metrics::{measure_line_width_mm, measure_table_layout, wrap_text_to_width};
