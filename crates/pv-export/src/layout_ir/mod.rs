//! 双轨 2D 单一矢量 IR 版面引擎（防越界 / 防叠字确定性排版 + 机检审计 + DXF 投影桥）
//!
//! 分工：
//! - [`paper`]：冻结契约（图幅 / 矩形 / 区块 / 请求与审计报告类型）
//! - [`text_metrics`]：中英文混合字形测宽、智能断行、表格尺寸测算
//! - [`planner`]：确定性二维版面求解器（折行降宽 → 页内放置 → 自动分页 → 自动升幅）
//! - [`audit`]：确定性几何审计器（零越界 / 零重叠机检门禁）
//! - [`bridge`]：只读投影适配器（`PlannedPage` → `DrawingSheet`）
//!
//! 本模块为新增目录，不修改 `dxf/` 下任何存量文件；`bridge` 仅只读调用
//! `crate::dxf::sheet::DrawingSheet` 既有公开 API。

pub mod audit;
pub mod bridge;
pub mod paper;
pub mod planner;
pub mod text_metrics;

#[cfg(test)]
mod tests;

pub use audit::audit_planned_document;
pub use bridge::project_page_to_drawing_sheet;
pub use paper::{
    AuditViolation, BINDING_EDGE_MM, DrawingTrack, LAYOUT_EPS_MM, LayoutAuditReport, LayoutRequest,
    MeasuredTable, PaperOrientation, PlacedBlock, PlannedDocument, PlannedPage, Rect2D, SizeMM,
    StandardPaper, TableColumn, TableFlow, TableInput, TableStyle, TextBoxBounds, ZoneKind,
};
pub use planner::plan_document_layout;
pub use text_metrics::{measure_line_width_mm, measure_table_layout, wrap_text_to_width};
