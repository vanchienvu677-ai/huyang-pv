//! 双轨 2D 单一矢量 IR 版面契约层（冻结契约）：`layout_ir` 全部类型与常量的唯一来源。
//! 坐标约定：原点为图纸左下角，y 轴向上，单位毫米（与 `DrawingSheet` 模型空间一致）。

use serde::{Deserialize, Serialize};

/// 布局几何容差（mm）：小于该值的边界贴合视为合法，不计越界 / 重叠违规
pub const LAYOUT_EPS_MM: f64 = 1e-3;

/// GB/T 14689 装订边宽度（mm），统一置于图纸左侧
pub const BINDING_EDGE_MM: f64 = 25.0;

/// 绘制轨道：A 轨工程图（`Engineering`，表格与主视图同页）/ B 车间生产图（`ShopFabrication`，紧凑多续表）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrawingTrack {
    Engineering,
    ShopFabrication,
}

/// 图纸方向（`Landscape` 宽>高 / `Portrait` 高>宽）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaperOrientation {
    Landscape,
    Portrait,
}

/// GB/T 14689 基本幅面（5 种基本幅面，加长幅面由后续增量扩展）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StandardPaper {
    A4,
    A3,
    A2,
    A1,
    A0,
}

impl StandardPaper {
    #[must_use]
    pub const fn base_sizes_mm(self) -> (f64, f64) {
        match self {
            Self::A4 => (210.0, 297.0),
            Self::A3 => (297.0, 420.0),
            Self::A2 => (420.0, 594.0),
            Self::A1 => (594.0, 841.0),
            Self::A0 => (841.0, 1189.0),
        }
    }

    /// 按朝向返回图纸总尺寸 `(宽, 高)`（mm）
    #[must_use]
    pub const fn total_size_mm(self, orientation: PaperOrientation) -> (f64, f64) {
        let (short, long) = self.base_sizes_mm();
        match orientation {
            PaperOrientation::Landscape => (long, short),
            PaperOrientation::Portrait => (short, long),
        }
    }

    /// GB/T 14689 其余三边留白（mm）：A0~A2 为 10，A3~A4 为 5
    #[must_use]
    pub const fn margin_other_mm(self) -> f64 {
        match self {
            Self::A0 | Self::A1 | Self::A2 => 10.0,
            Self::A3 | Self::A4 => 5.0,
        }
    }

    /// 内图框可用矩形（左下角原点；装订边 25 在左侧，其余三边留白）
    #[must_use]
    pub fn usable_rect(self, orientation: PaperOrientation) -> Rect2D {
        let (w, h) = self.total_size_mm(orientation);
        let m = self.margin_other_mm();
        Rect2D::new(BINDING_EDGE_MM, m, w - BINDING_EDGE_MM - m, h - 2.0 * m)
    }

    /// 升一级图幅：A4→A3→A2→A1→A0，A0 已是顶格返回 `None`
    #[must_use]
    pub const fn upgrade_one_size(self) -> Option<Self> {
        match self {
            Self::A4 => Some(Self::A3),
            Self::A3 => Some(Self::A2),
            Self::A2 => Some(Self::A1),
            Self::A1 => Some(Self::A0),
            Self::A0 => None,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A3 => "A3",
            Self::A2 => "A2",
            Self::A1 => "A1",
            Self::A0 => "A0",
        }
    }
}

/// 轴对齐矩形（x、y 为左下角坐标，w/h 为宽高，单位 mm）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect2D {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect2D {
    #[must_use]
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }

    #[must_use]
    pub const fn edges(&self) -> (f64, f64, f64, f64) {
        (self.x, self.x + self.w, self.y, self.y + self.h)
    }

    #[must_use]
    pub const fn area(&self) -> f64 {
        self.w * self.h
    }

    #[must_use]
    pub fn contains_point(&self, px: f64, py: f64) -> bool {
        let (l, r, b, t) = self.edges();
        let (lo_x, hi_x) = (l - LAYOUT_EPS_MM, r + LAYOUT_EPS_MM);
        let (lo_y, hi_y) = (b - LAYOUT_EPS_MM, t + LAYOUT_EPS_MM);
        px >= lo_x && px <= hi_x && py >= lo_y && py <= hi_y
    }

    #[must_use]
    pub fn contains_rect(&self, other: &Rect2D) -> bool {
        self.contains_point(other.x, other.y)
            && self.contains_point(other.x + other.w, other.y + other.h)
    }

    /// 严格相交判定：仅共享边或角点相触不算相交（带容差）
    #[must_use]
    pub fn intersects_strict(&self, other: &Rect2D) -> bool {
        let (l1, r1, b1, t1) = self.edges();
        let (l2, r2, b2, t2) = other.edges();
        let ox = r1.min(r2) - l1.max(l2);
        let oy = t1.min(t2) - b1.max(b2);
        ox > LAYOUT_EPS_MM && oy > LAYOUT_EPS_MM
    }

    /// 相交矩形（不含容差贴合；无实质相交返回 `None`）
    #[must_use]
    pub fn intersection(&self, other: &Rect2D) -> Option<Rect2D> {
        let (l1, r1, b1, t1) = self.edges();
        let (l2, r2, b2, t2) = other.edges();
        let (l, r) = (l1.max(l2), r1.min(r2));
        let (b, t) = (b1.max(b2), t1.min(t2));
        if r - l > LAYOUT_EPS_MM && t - b > LAYOUT_EPS_MM {
            Some(Rect2D::new(l, b, r - l, t - b))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn padded(&self, pad: f64) -> Rect2D {
        Rect2D::new(
            self.x - pad,
            self.y - pad,
            self.w + 2.0 * pad,
            self.h + 2.0 * pad,
        )
    }
}

/// 版面分区类型（决定放置优先级与允许重叠策略）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ZoneKind {
    TitleBlock,
    MainViews,
    DesignDataTable,
    NozzleTable,
    BomTable,
    BomContinuation,
    TechNotes,
    DetailViews,
    RevisionTable,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableColumn {
    pub header: String,
    pub min_width_mm: f64,
    pub preferred_width_mm: f64,
}

impl TableColumn {
    #[must_use]
    pub fn new(header: impl Into<String>, min_width_mm: f64, preferred_width_mm: f64) -> Self {
        Self {
            header: header.into(),
            min_width_mm,
            preferred_width_mm,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableInput {
    pub name: String,
    pub columns: Vec<TableColumn>,
    pub rows: Vec<Vec<String>>,
    /// 是否允许分页续表（`false` 时整表须一页放下，否则升幅）
    pub allow_pagination: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TableFlow {
    TopDown,
    BottomUp,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableStyle {
    pub header_font_height_mm: f64,
    pub cell_font_height_mm: f64,
    pub cell_padding_x_mm: f64,
    pub cell_padding_y_mm: f64,
}

impl Default for TableStyle {
    fn default() -> Self {
        Self {
            header_font_height_mm: 3.5,
            cell_font_height_mm: 3.5,
            cell_padding_x_mm: 1.5,
            cell_padding_y_mm: 1.2,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SizeMM {
    pub width: f64,
    pub height: f64,
}

impl SizeMM {
    #[must_use]
    pub const fn new(width: f64, height: f64) -> Self {
        Self { width, height }
    }
}

/// 版面规划请求（双轨输入）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LayoutRequest {
    pub track: DrawingTrack,
    pub paper: StandardPaper,
    pub orientation: PaperOrientation,
    pub title_block_size: SizeMM,
    pub main_views_min: SizeMM,
    pub design_data_table: Option<TableInput>,
    pub nozzle_table: Option<TableInput>,
    pub bom_table: Option<TableInput>,
    pub tech_notes: Vec<String>,
    pub detail_views_size: Option<SizeMM>,
    pub revision_table: Option<TableInput>,
    pub table_flow: TableFlow,
    pub table_style: TableStyle,
}

impl Default for LayoutRequest {
    fn default() -> Self {
        Self {
            track: DrawingTrack::Engineering,
            paper: StandardPaper::A2,
            orientation: PaperOrientation::Landscape,
            title_block_size: SizeMM::new(180.0, 56.0),
            main_views_min: SizeMM::new(150.0, 120.0),
            design_data_table: None,
            nozzle_table: None,
            bom_table: None,
            tech_notes: Vec::new(),
            detail_views_size: None,
            revision_table: None,
            table_flow: TableFlow::TopDown,
            table_style: TableStyle::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TextBoxBounds {
    pub text: String,
    pub rect: Rect2D,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlacedBlock {
    pub zone: ZoneKind,
    pub name: String,
    pub rect: Rect2D,
    pub text_boxes: Vec<TextBoxBounds>,
}

/// 已规划页（首页或续表页；`index` 0 起为首页）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedPage {
    pub index: usize,
    pub paper: StandardPaper,
    pub orientation: PaperOrientation,
    pub usable_rect: Rect2D,
    pub blocks: Vec<PlacedBlock>,
    pub is_continuation: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedDocument {
    pub track: DrawingTrack,
    pub pages: Vec<PlannedPage>,
    /// 升幅记录（空 = 未升幅）
    pub upgrade_notes: Vec<String>,
    /// 结构化告警（A0 仍装不下等，禁止静默出框）
    pub warnings: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditViolation {
    pub page_index: usize,
    pub block_name: String,
    pub counterpart: Option<String>,
    pub area_mm2: f64,
    pub overflow_mm: f64,
    pub detail: String,
}

/// 版面审计报告（机检门禁入口）
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LayoutAuditReport {
    pub out_of_bounds: Vec<AuditViolation>,
    pub overlaps: Vec<AuditViolation>,
}

impl LayoutAuditReport {
    /// 全部违规为空即干净，供 CI 回归门禁一键断言
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.out_of_bounds.is_empty() && self.overlaps.is_empty()
    }

    #[must_use]
    pub fn violation_count(&self) -> usize {
        self.out_of_bounds.len() + self.overlaps.len()
    }
}

/// 度量后的表格（`text_metrics::measure_table_layout` 产物，供求解器分页切分）
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MeasuredTable {
    pub name: String,
    pub column_widths: Vec<f64>,
    pub total_width: f64,
    pub header_height: f64,
    pub row_heights: Vec<f64>,
    pub wrapped_rows: Vec<Vec<Vec<String>>>,
    pub total_height: f64,
}

impl MeasuredTable {
    #[must_use]
    pub fn row_count(&self) -> usize {
        self.row_heights.len()
    }

    /// 行切片 `[from_row, to_row)` 的高度；`include_header` 时计入单行表头
    #[must_use]
    pub fn slice_height(&self, from_row: usize, to_row: usize, include_header: bool) -> f64 {
        let end = to_row.min(self.row_count());
        let start = from_row.min(end);
        let rows: f64 = self.row_heights[start..end].iter().sum();
        if include_header {
            rows + self.header_height
        } else {
            rows
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use PaperOrientation::{Landscape as LS, Portrait as PT};
    use StandardPaper::{A0, A2, A3, A4};

    /// GB/T 14689 幅面总尺寸、留白与升幅链锁死
    #[test]
    fn paper_dimensions_and_upgrade_chain() {
        assert_eq!(A0.total_size_mm(LS), (1189.0, 841.0));
        assert_eq!(A2.total_size_mm(LS), (594.0, 420.0));
        assert_eq!(A3.total_size_mm(PT), (297.0, 420.0));
        let mut cur = Some(A4);
        let mut labels = Vec::new();
        while let Some(p) = cur {
            labels.push(p.label());
            cur = p.upgrade_one_size();
        }
        assert_eq!(labels, ["A4", "A3", "A2", "A1", "A0"]);
        let u = A2.usable_rect(LS);
        assert_eq!((u.x, u.y), (25.0, 10.0));
        assert!((u.w - 559.0).abs() < 1e-9 && (u.h - 400.0).abs() < 1e-9);
        assert_eq!(A4.usable_rect(LS).y, 5.0);
    }

    /// `Rect2D` 包含 / 严格相交 / 贴边豁免
    #[test]
    fn rect_contains_and_intersects_strict() {
        let a = Rect2D::new(0.0, 0.0, 100.0, 50.0);
        let inside = Rect2D::new(10.0, 10.0, 20.0, 20.0);
        let touching = Rect2D::new(100.0, 0.0, 10.0, 10.0);
        let crossing = Rect2D::new(90.0, 40.0, 20.0, 20.0);
        assert!(a.contains_rect(&inside));
        assert!(!a.contains_rect(&crossing));
        assert!(a.intersects_strict(&crossing));
        assert!(!a.intersects_strict(&touching), "贴边不得算严格相交");
        assert_eq!(
            a.intersection(&crossing),
            Some(Rect2D::new(90.0, 40.0, 10.0, 10.0))
        );
        assert_eq!(a.intersection(&touching), None);
    }

    #[test]
    fn audit_report_clean_gate() {
        let mut r = LayoutAuditReport::default();
        assert!(r.is_clean());
        r.overlaps.push(AuditViolation {
            page_index: 0,
            block_name: "A".into(),
            counterpart: Some("B".into()),
            area_mm2: 12.0,
            overflow_mm: 0.0,
            detail: "交叠".into(),
        });
        assert!(!r.is_clean());
        assert_eq!(r.violation_count(), 1);
    }
}
