//! 双轨 2D 单一矢量 IR 完整组装器（A 轨工程图 + B 轨 6 大工序车间生产图）
//!
//! 职责：
//! 1. 基于单一已解析文档快照（[`PvDocument`] + [`EvaluatedScene`]）经
//!    [`crate::layout_ir::dual_track_snapshot`] 一次抽取整机真源；
//! 2. 驱动 A 轨工程图（总装工程图 + 独立基础提资图）与 B 轨 6 大工序分册完整目录；
//! 3. 每张图经 [`plan_document_layout`] 确定性排版与 [`audit_planned_document`] 零越界机检；
//! 4. 同一份 `PlannedDocument` 驱动软件内预览 `DrawingSheet`、DXF 与矢量 PDF，三端 100% 同源。

use crate::dxf::DxfTextEncoding;
use crate::dxf::r12_writer::write_r12_dxf;
use crate::dxf::sheet::DrawingSheet;
use crate::layout_ir::audit::audit_planned_document;
pub(crate) use crate::layout_ir::dual_track_snapshot::ResolvedModelSnapshot;
use crate::layout_ir::dual_track_snapshot::resolve_model_snapshot;
use crate::layout_ir::dual_track_tables::build_layout_request;
use crate::layout_ir::dual_track_views::render_planned_page_sheet;
use crate::layout_ir::paper::{
    DrawingTrack, LayoutAuditReport, PaperOrientation, PlannedDocument, Rect2D, StandardPaper,
};
use crate::layout_ir::planner::plan_document_layout;
use pv_kernel::EvaluatedScene;
use pv_model::PvDocument;
use serde::{Deserialize, Serialize};

/// 双轨 2D 出图品类枚举（A 轨工程图 + B 轨 6 大工序分册）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DualTrackSheetKind {
    AssemblyGeneral,
    FoundationPlan,
    Shop01PlateUnfold,
    Shop02NozzleSaddle,
    Shop03WeldNdt,
    Shop04FitupLayout,
    Shop05MachiningSupport,
    Shop06LiningUnfold,
}

impl DualTrackSheetKind {
    /// A 轨工程图全部品类
    pub const ENGINEERING_KINDS: [Self; 2] = [Self::AssemblyGeneral, Self::FoundationPlan];

    /// B 轨车间生产图 6 大工序全部分册
    pub const SHOP_KINDS: [Self; 6] = [
        Self::Shop01PlateUnfold,
        Self::Shop02NozzleSaddle,
        Self::Shop03WeldNdt,
        Self::Shop04FitupLayout,
        Self::Shop05MachiningSupport,
        Self::Shop06LiningUnfold,
    ];

    #[must_use]
    pub const fn track(self) -> DrawingTrack {
        match self {
            Self::AssemblyGeneral | Self::FoundationPlan => DrawingTrack::Engineering,
            Self::Shop01PlateUnfold
            | Self::Shop02NozzleSaddle
            | Self::Shop03WeldNdt
            | Self::Shop04FitupLayout
            | Self::Shop05MachiningSupport
            | Self::Shop06LiningUnfold => DrawingTrack::ShopFabrication,
        }
    }

    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::AssemblyGeneral => "A-01",
            Self::FoundationPlan => "A-02",
            Self::Shop01PlateUnfold => "B-01",
            Self::Shop02NozzleSaddle => "B-02",
            Self::Shop03WeldNdt => "B-03",
            Self::Shop04FitupLayout => "B-04",
            Self::Shop05MachiningSupport => "B-05",
            Self::Shop06LiningUnfold => "B-06",
        }
    }

    #[must_use]
    pub const fn title_zh(self) -> &'static str {
        match self {
            Self::AssemblyGeneral => "总装工程图",
            Self::FoundationPlan => "独立基础提资图",
            Self::Shop01PlateUnfold => "① 筒节/锥壳/封头展开排板图",
            Self::Shop02NozzleSaddle => "② 接管净长与马鞍相贯展开图",
            Self::Shop03WeldNdt => "③ 焊缝编号(A/B/C/D)与NDT探伤图",
            Self::Shop04FitupLayout => "④ 铆焊组装放线图",
            Self::Shop05MachiningSupport => "⑤ 机加与支座单件图",
            Self::Shop06LiningUnfold => "⑥ 湖阳内衬防腐施工展开图",
        }
    }
}

/// 跨页可点击高亮锚点类别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrossRefKind {
    PartBalloon,
    Nozzle,
    WeldSeam,
    Support,
}

/// 跨页高亮与跳转锚点
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrossRefTarget {
    pub item_id: String,
    pub label: String,
    pub kind: CrossRefKind,
    pub page_index: usize,
    pub highlight_rect: Rect2D,
}

/// 双轨构建选项（全部影响版面的参数均纳入缓存键，消除预览与导出分叉）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DualTrackBuildOptions {
    pub paper: StandardPaper,
    pub orientation: PaperOrientation,
    pub plate_width_mm: f64,
    pub min_long_seam_stagger_mm: f64,
    pub cutting_allowance_mm: f64,
}

impl Default for DualTrackBuildOptions {
    fn default() -> Self {
        Self {
            paper: StandardPaper::A2,
            orientation: PaperOrientation::Landscape,
            plate_width_mm: 2000.0,
            min_long_seam_stagger_mm: 300.0,
            cutting_allowance_mm: 20.0,
        }
    }
}

/// 单张双轨图册产物（同时携带 IR 版面、机检报告、各页 `DrawingSheet` 与跨页索引）
#[derive(Debug, Clone)]
pub struct DualTrackSheet {
    pub id: String,
    pub track: DrawingTrack,
    pub kind: DualTrackSheetKind,
    pub title: String,
    pub subtitle: String,
    pub planned: PlannedDocument,
    pub audit: LayoutAuditReport,
    pub page_drawings: Vec<DrawingSheet>,
    pub cross_refs: Vec<CrossRefTarget>,
}

/// 整套双轨 2D 单一矢量 IR 图册快照
#[derive(Debug, Clone)]
pub struct DualTrackBundle {
    pub snapshot_key: String,
    pub equipment_tag: String,
    pub equipment_name: String,
    pub engineering_sheets: Vec<DualTrackSheet>,
    pub shop_sheets: Vec<DualTrackSheet>,
    pub all_audit_clean: bool,
}

impl DualTrackBundle {
    #[must_use]
    pub fn sheets_for_track(&self, track: DrawingTrack) -> &[DualTrackSheet] {
        match track {
            DrawingTrack::Engineering => &self.engineering_sheets,
            DrawingTrack::ShopFabrication => &self.shop_sheets,
        }
    }

    /// 跨 A/B 轨检索指定件号/管口/焊缝的首个出现位置 `(track, sheet_idx, page_index, rect)`
    #[must_use]
    pub fn find_cross_ref(
        &self,
        item_id: &str,
        prefer_track: DrawingTrack,
    ) -> Option<(DrawingTrack, usize, usize, Rect2D)> {
        let order = match prefer_track {
            DrawingTrack::Engineering => [DrawingTrack::Engineering, DrawingTrack::ShopFabrication],
            DrawingTrack::ShopFabrication => {
                [DrawingTrack::ShopFabrication, DrawingTrack::Engineering]
            }
        };
        for track in order {
            for (s_idx, sheet) in self.sheets_for_track(track).iter().enumerate() {
                if let Some(hit) = sheet.cross_refs.iter().find(|r| r.item_id == item_id) {
                    return Some((track, s_idx, hit.page_index, hit.highlight_rect));
                }
            }
        }
        None
    }
}

/// 组装整套双轨 2D 单一矢量 IR 图册快照（A 轨工程图 + B 轨 6 大工序分册）
#[must_use]
pub fn build_dual_track_bundle(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    options: &DualTrackBuildOptions,
) -> DualTrackBundle {
    let snap = resolve_model_snapshot(doc, scene, options);
    let engineering_sheets = DualTrackSheetKind::ENGINEERING_KINDS
        .into_iter()
        .map(|k| assemble_single_sheet(&snap, k, options))
        .collect::<Vec<_>>();
    let shop_sheets = DualTrackSheetKind::SHOP_KINDS
        .into_iter()
        .map(|k| assemble_single_sheet(&snap, k, options))
        .collect::<Vec<_>>();
    let all_audit_clean = engineering_sheets
        .iter()
        .chain(shop_sheets.iter())
        .all(|s| s.audit.is_clean());
    let snapshot_key = format!(
        "{}-rev{}-{}-{:?}-{:.0}-{:.0}",
        snap.equipment_tag,
        scene.revision,
        options.paper.label(),
        options.orientation,
        options.plate_width_mm,
        options.min_long_seam_stagger_mm
    );
    DualTrackBundle {
        snapshot_key,
        equipment_tag: snap.equipment_tag,
        equipment_name: snap.equipment_name,
        engineering_sheets,
        shop_sheets,
        all_audit_clean,
    }
}

/// 按轨道单独组装 A 轨或 B 轨全部图册
#[must_use]
pub fn build_track_sheets(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    track: DrawingTrack,
    options: &DualTrackBuildOptions,
) -> Vec<DualTrackSheet> {
    let snap = resolve_model_snapshot(doc, scene, options);
    let kinds: &[DualTrackSheetKind] = match track {
        DrawingTrack::Engineering => &DualTrackSheetKind::ENGINEERING_KINDS,
        DrawingTrack::ShopFabrication => &DualTrackSheetKind::SHOP_KINDS,
    };
    kinds
        .iter()
        .map(|&k| assemble_single_sheet(&snap, k, options))
        .collect()
}

/// 由同一份 `DualTrackSheet` 页直接输出 R12 DXF 文本（与预览和 PDF 100% 同源）
#[must_use]
pub fn project_dual_track_page_dxf(
    sheet: &DualTrackSheet,
    page_idx: usize,
    encoding: DxfTextEncoding,
) -> Option<(String, Vec<String>)> {
    sheet
        .page_drawings
        .get(page_idx)
        .map(|drawing| write_r12_dxf(drawing, encoding))
}

fn assemble_single_sheet(
    snap: &ResolvedModelSnapshot,
    kind: DualTrackSheetKind,
    options: &DualTrackBuildOptions,
) -> DualTrackSheet {
    let req = build_layout_request(snap, kind, options);
    let planned = plan_document_layout(&req);
    let audit = audit_planned_document(&planned);
    let sheet_id = format!("{}-{}", snap.equipment_tag, kind.code());
    let title = kind.title_zh().to_string();
    let subtitle = format!(
        "{} | {} 页 | {}",
        kind.code(),
        planned.pages.len(),
        if audit.is_clean() {
            "机检零越界零叠字"
        } else {
            "存在版面告警"
        }
    );
    let mut cross_refs = Vec::new();
    let page_drawings = planned
        .pages
        .iter()
        .map(|page| render_planned_page_sheet(page, kind, snap, &sheet_id, &title, &mut cross_refs))
        .collect();
    DualTrackSheet {
        id: sheet_id,
        track: kind.track(),
        kind,
        title,
        subtitle,
        planned,
        audit,
        page_drawings,
        cross_refs,
    }
}
