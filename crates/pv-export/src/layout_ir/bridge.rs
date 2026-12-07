//! `PlannedPage` → `DrawingSheet` 只读投影桥。
//!
//! 复用 `pv_geom::drafting` 既有 `DrawingSheet` 公开 API（经
//! `crate::dxf::sheet` 转发），对 `dxf/` 下存量文件零改动：本模块只读取
//! 版面几何并追加图元，返回的 `DrawingSheet` 仅驻留内存，不写任何文件。
//!
//! 投影规则：
//! - 外图框 + 内图框（`PV_FRAME`）；
//! - 标题栏 / 主视图保护区外框按整页框线处理（`PV_FRAME`），其余区块外框
//!   按 `PV_TABLE`；
//! - 标题栏 / 主视图保护区是占位骨架（真实分格与视图由双轨填充器补绘），
//!   跳过其占位块名与占位文本防止叠字；其余区块名称与全部文本行落
//!   `PV_TEXT`（字高取文本框自身高度并钳制，左对齐，旋转 0）；
//! - 续表页页码右下角附「（续）」标记。
//!
//! 坐标约定与 [`crate::layout_ir::paper`] 一致——原点为图纸左下角、y 轴
//! 向上、单位毫米，几何值直接透传不换算；文本基线近似取文本框底边
//! + 0.5 mm，简单确定、无需字形度量。

use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::layout_ir::paper::{PlannedPage, ZoneKind};

/// 投影文字统一字高上限（mm）
const PROJECTION_TEXT_HEIGHT_MM: f64 = 3.5;
/// 投影文字字高下限（mm），防止极小文本框渲染出不可读文字
const MIN_PROJECTION_TEXT_HEIGHT_MM: f64 = 1.5;
/// 页码文字距图纸右缘的水平偏移（mm）
const PAGE_LABEL_RIGHT_OFFSET_MM: f64 = 30.0;
/// 页码文字基线距图纸底缘的高度（mm）
const PAGE_LABEL_BASELINE_Y_MM: f64 = 6.0;
/// 区块名称文字相对外框左缘的内缩量（mm）
const BLOCK_NAME_INSET_MM: f64 = 1.5;
/// 文本行基线相对文本框底边的抬升量（mm）
const TEXT_BASELINE_LIFT_MM: f64 = 0.5;

/// 将一页版面投影为 2D 工程图 IR
///
/// 图元顺序确定：外图框 → 内图框 → 逐区块（外框 → 区块名 → 逐文本行）
/// → 页码；全部落内存 [`DrawingSheet`]，不触发任何写盘副作用。
#[must_use]
pub fn project_page_to_drawing_sheet(page: &PlannedPage) -> DrawingSheet {
    let (paper_width, paper_height) = page.paper.total_size_mm(page.orientation);
    let mut sheet = DrawingSheet::new(paper_width, paper_height, 1.0);
    // 图纸外框与内图框（GB/T 14689 装订边留白已折算进 usable_rect）
    sheet.add_rect("PV_FRAME", 0.0, 0.0, paper_width, paper_height);
    sheet.add_rect(
        "PV_FRAME",
        page.usable_rect.x,
        page.usable_rect.y,
        page.usable_rect.w,
        page.usable_rect.h,
    );
    for block in &page.blocks {
        sheet.add_rect(
            block_frame_layer(block.zone),
            block.rect.x,
            block.rect.y,
            block.rect.w,
            block.rect.h,
        );
        // 标题栏 / 主视图保护区是占位骨架：真实分格文字与视图图元由
        // `render_planned_page_sheet` 按轨道补绘，此处跳过占位块名与文本防叠字
        if matches!(block.zone, ZoneKind::TitleBlock | ZoneKind::MainViews) {
            continue;
        }
        // 区块名称：外框内左上角，基线距顶边一个字高
        sheet.add_text(
            "PV_TEXT",
            block.rect.x + BLOCK_NAME_INSET_MM,
            block.rect.y + block.rect.h - PROJECTION_TEXT_HEIGHT_MM,
            PROJECTION_TEXT_HEIGHT_MM,
            0.0,
            TextAlign::Left,
            block.name.clone(),
        );
        for text_box in &block.text_boxes {
            // 字高取规划期文本框自身高度（与折行度量同口径，防右溢），并钳制可读范围
            let text_h = text_box
                .rect
                .h
                .clamp(MIN_PROJECTION_TEXT_HEIGHT_MM, PROJECTION_TEXT_HEIGHT_MM);
            sheet.add_text(
                "PV_TEXT",
                text_box.rect.x,
                text_box.rect.y + TEXT_BASELINE_LIFT_MM,
                text_h,
                0.0,
                TextAlign::Left,
                text_box.text.clone(),
            );
        }
    }
    // 页码：右下角，续表页附「（续）」标记
    let suffix = if page.is_continuation {
        "（续）"
    } else {
        ""
    };
    sheet.add_text(
        "PV_TEXT",
        paper_width - PAGE_LABEL_RIGHT_OFFSET_MM,
        PAGE_LABEL_BASELINE_Y_MM,
        PROJECTION_TEXT_HEIGHT_MM,
        0.0,
        TextAlign::Left,
        format!("第{}页{}", page.index + 1, suffix),
    );
    sheet
}

/// 区块外框图层归属：标题栏 / 主视图保护区按整页框线处理，其余按表格框处理
const fn block_frame_layer(zone: ZoneKind) -> &'static str {
    match zone {
        ZoneKind::TitleBlock | ZoneKind::MainViews => "PV_FRAME",
        _ => "PV_TABLE",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dxf::sheet::Entity2D;
    use crate::layout_ir::paper::{
        PaperOrientation, PlacedBlock, Rect2D, StandardPaper, TextBoxBounds,
    };

    fn textbox(text: &str, x: f64, y: f64, w: f64, h: f64) -> TextBoxBounds {
        TextBoxBounds {
            text: text.to_string(),
            rect: Rect2D::new(x, y, w, h),
        }
    }

    /// A2 横向样例页：1 个 BOM 区块 + 2 行文本
    fn sample_page(index: usize, is_continuation: bool) -> PlannedPage {
        PlannedPage {
            index,
            paper: StandardPaper::A2,
            orientation: PaperOrientation::Landscape,
            usable_rect: StandardPaper::A2.usable_rect(PaperOrientation::Landscape),
            blocks: vec![PlacedBlock {
                zone: ZoneKind::BomTable,
                name: "管口方位表".to_string(),
                rect: Rect2D::new(40.0, 260.0, 200.0, 60.0),
                text_boxes: vec![
                    textbox("N1 法兰 DN100", 42.0, 300.0, 80.0, 5.0),
                    textbox("N2 法兰 DN150", 42.0, 280.0, 80.0, 5.0),
                ],
            }],
            is_continuation,
        }
    }

    /// A2 横向投影：尺寸透传正确，实体数 = 外框 4 + 内框 4 + 区块框 4
    /// + 区块名 1 + 文本行 2 + 页码 1 = 16
    #[test]
    fn a2_landscape_projection_dimensions() {
        let sheet = project_page_to_drawing_sheet(&sample_page(0, false));
        assert!(sheet.entity_count() > 0);
        assert!((sheet.paper_width_mm - 594.0).abs() < 1e-9);
        assert!((sheet.paper_height_mm - 420.0).abs() < 1e-9);
        assert_eq!(sheet.entity_count(), 16);
    }

    /// 续表页投影含「（续）」逻辑路径：实体结构不变，页码文字携带后缀
    #[test]
    fn continuation_page_page_label_carries_suffix() {
        let first_sheet = project_page_to_drawing_sheet(&sample_page(0, false));
        let cont_sheet = project_page_to_drawing_sheet(&sample_page(1, true));
        assert!(cont_sheet.entity_count() >= first_sheet.entity_count());
        assert_eq!(cont_sheet.entity_count(), 16);
        let first_page_text = format!("第{}页", 1);
        let cont_page_text = format!("第{}页（续）", 2);
        let has_first = first_sheet.entities.iter().any(|entity| {
            matches!(entity, Entity2D::Text { content, .. } if *content == first_page_text)
        });
        let has_cont = cont_sheet.entities.iter().any(
            |entity| matches!(entity, Entity2D::Text { content, .. } if *content == cont_page_text),
        );
        assert!(has_first, "首页页码应为「第1页」");
        assert!(has_cont, "续页页码应为「第2页（续）」");
        assert!(
            !first_sheet.entities.iter().any(|entity| {
                matches!(entity, Entity2D::Text { content, .. } if content.contains("（续）"))
            }),
            "首页不得携带续表标记"
        );
    }
}
