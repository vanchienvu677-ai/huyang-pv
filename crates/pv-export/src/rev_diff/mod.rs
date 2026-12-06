//! Rev 设计变更对比单引擎（第 4D-1 批）
//!
//! 以两份结构化「方案快照」[`DesignRevisionSnapshot`]（版次号 `Rev 0 / Rev A / …`）
//! 为输入，[`diff_revisions`] 精准计算三端差异并产出 [`RevisionChangeReport`]：
//! - **图纸/几何与主参数差异**：主参数变化、受影响构件与受影响焊缝/下料单清单；
//! - **BOM 差异**：按稳定 `BomLineId` / `NodeId` 对齐识别 `Added / Removed /
//!   Modified / Unchanged`，输出字段级变更与单行/总净重/总投料重量差；
//! - **报价差异**：14 列分项费用变化与含税/不含税总价差及变动率。
//!
//! 报告可导出为结构化 Markdown / CSV 文本与独立 `.xlsx`
//! 「设计变更对比单（Rev 变更单）」工作簿。

mod engine;
mod fields;
mod text;
mod types;
mod xlsx;

pub use engine::diff_revisions;
pub use text::{rev_diff_report_csv, rev_diff_report_markdown};
pub use types::{
    AffectedComponent, BomChangeSummary, BomLineChange, ChangeKind, CuttingImpact,
    DesignRevisionSnapshot, FieldChange, ParamChange, QuoteChangeReport, QuoteItemChange, RevParam,
    RevisionChangeReport, WeldChange,
};
pub use xlsx::{export_rev_diff_xlsx_to_bytes, export_rev_diff_xlsx_to_file};
