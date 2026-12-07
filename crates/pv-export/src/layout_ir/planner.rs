//! 确定性二维版面求解器（防越界 / 防叠字 / 自动分页续表 / 自动升图幅）。
//!
//! 求解流程：首页锁定右下角标题栏与主视图保护区；动态区块按固定顺序
//! （设计数据表→管口表→BOM→技术要求→节点详图→修改标记）经 4 级优先级消解：
//! ① 折行降宽（[`text_metrics`] 在候选区宽与表格首选总宽内压窄）→
//! ② 页内空闲区放置 → ③ 自动分页续表 → ④ 自动升图幅
//! （A0 仍装不下记 warnings，严禁静默出框）。
//!
//! 坐标约定与 [`crate::layout_ir::paper`] 一致：原点左下、y 向上、单位 mm。
//! 表格 text_boxes 统一按自底向上公式堆叠生成（首行 y 最低，满足
//! [`crate::layout_ir::paper::TableFlow::BottomUp`] 排向）；[`TableFlow::TopDown`]
//! 排向在区块内容区内整体垂直镜像（表头位于顶部、行序自上而下与阅读方向一致），
//! 并在区块顶部预留块名带，防止投影层块名压住表头顶行。

use crate::layout_ir::paper::{
    LAYOUT_EPS_MM, LayoutRequest, MeasuredTable, PaperOrientation, PlacedBlock, PlannedDocument,
    PlannedPage, Rect2D, SizeMM, StandardPaper, TableColumn, TableFlow, TableInput, TableStyle,
    TextBoxBounds, ZoneKind,
};
use crate::layout_ir::text_metrics;

const BLOCK_GAP_MM: f64 = 4.0; // 区块间距（mm）
const CONT_HEADER_H_MM: f64 = 8.0; // 续表页页眉带高度（mm）
/// TopDown 排向表格在区块顶部预留的块名带高度（mm），防投影层块名压住表头顶行
const TABLE_NAME_BAND_H_MM: f64 = 8.0;
const LINE_SPACING: f64 = 1.35; // 文字行距系数
const TECH_NOTES_FONT_H_MM: f64 = 3.5; // 技术要求字高（mm）
const MAIN_VIEWS_WIDTH_RATIO: f64 = 0.55; // 主视图最小宽度占可用宽比例
const MAX_PLAN_ATTEMPTS: usize = 12; // 升幅重排总尝试封顶（防御性防死循环）

/// 单次图幅下的求解产物：完整文档与升幅原因（`Some` 表示需升幅重排）
struct AttemptOutcome {
    doc: PlannedDocument,
    upgrade_reason: Option<String>,
}

/// 单次求解的只读上下文（图幅、可用区与首页候选空闲区）
struct PlanContext<'a> {
    req: &'a LayoutRequest,
    paper: StandardPaper,
    orientation: PaperOrientation,
    usable: Rect2D,
    zones: Vec<Rect2D>,
}

/// 单次求解的可变状态：占用矩形、首页区块、续表页与升幅原因
struct PlanState {
    occupied: Vec<Rect2D>,
    first_blocks: Vec<PlacedBlock>,
    pages: Vec<PlannedPage>,
    fails: Vec<String>,
}

/// 表格区块构建参数（私有打包，避免超长参数表）
struct TableBlockSpec<'a> {
    measured: &'a MeasuredTable,
    columns: &'a [TableColumn],
    style: &'a TableStyle,
    /// 区块左下角锚点（mm）
    anchor: (f64, f64),
    from_row: usize,
    to_row: usize,
    include_header: bool,
    /// 续表页眉文本（`Some` 时区块顶部预留 8mm 页眉带）
    title_text: Option<&'a str>,
    /// 表格行排向：TopDown 表头在顶（内容区镜像），BottomUp 表头在底
    flow: TableFlow,
}

/// 排向对应的顶部块名带高度：TopDown 预留防压顶行，BottomUp 维持原状
fn flow_name_band_h(flow: TableFlow) -> f64 {
    if flow == TableFlow::TopDown {
        TABLE_NAME_BAND_H_MM
    } else {
        0.0
    }
}

/// 确定性版面求解：首页锁定右下角标题栏与主视图保护区；动态区块按固定顺序
/// （设计数据表→管口表→BOM→技术要求→节点详图→修改标记）经 4 级优先级消解：
/// ① 折行降宽 → ② 页内空闲区放置 → ③ 自动分页续表 → ④ 自动升图幅
/// （A0 仍装不下记 warnings，严禁静默出框）。区块命名固化，集成测试按名断言。
#[must_use]
pub fn plan_document_layout(req: &LayoutRequest) -> PlannedDocument {
    let mut paper = req.paper;
    let mut notes: Vec<String> = Vec::new();
    let mut attempts = 0usize;
    loop {
        attempts += 1;
        let outcome = attempt_plan(req, paper);
        let reason = match outcome.upgrade_reason {
            Some(r) => r,
            None => {
                let mut doc = outcome.doc;
                doc.upgrade_notes = notes;
                return doc;
            }
        };
        match paper.upgrade_one_size() {
            Some(next) => {
                if attempts >= MAX_PLAN_ATTEMPTS {
                    // 防御封顶（幅面链有限，实际不可达）：按当前排布输出并显式告警
                    let mut doc = outcome.doc;
                    doc.upgrade_notes = notes;
                    doc.warnings
                        .push(format!("达到升幅重排尝试上限：{}，按当前排布输出", reason));
                    return doc;
                }
                notes.push(format!(
                    "图幅 {}→{}：{}",
                    paper.label(),
                    next.label(),
                    reason
                ));
                paper = next;
            }
            None => {
                // A0 顶格仍放不下：显式告警，按 A0 输出当前最优排布（含兜底强制放置）
                let mut doc = outcome.doc;
                doc.upgrade_notes = notes;
                doc.warnings.push(format!(
                    "A0 图幅仍无法容纳：{}，已按 A0 输出供人工处理",
                    reason
                ));
                return doc;
            }
        }
    }
}

/// 在指定图幅上完整求解一次；任一硬约束不满足时返回首个升幅原因
/// （文档仍为该图幅下的最优排布，供 A0 终态兜底输出）
fn attempt_plan(req: &LayoutRequest, paper: StandardPaper) -> AttemptOutcome {
    let usable = paper.usable_rect(req.orientation);
    let mut state = PlanState {
        occupied: Vec::new(),
        first_blocks: Vec::new(),
        pages: Vec::new(),
        fails: Vec::new(),
    };
    // 首页骨架：标题栏锁定右下角
    let tb_rect = Rect2D::new(
        usable.x + usable.w - req.title_block_size.width,
        usable.y,
        req.title_block_size.width,
        req.title_block_size.height,
    );
    if req.title_block_size.width > usable.w + LAYOUT_EPS_MM
        || req.title_block_size.height > usable.h + LAYOUT_EPS_MM
    {
        state
            .fails
            .push("标题栏尺寸超出当前图幅可用范围".to_string());
    }
    // 主视图保护区：左侧通高保护带；软比例夹紧到可用宽（不触发升幅），
    // 仅硬性最小宽度超限时才升幅
    let avail_w = (usable.w - req.title_block_size.width).max(0.0);
    let soft_w = (usable.w * MAIN_VIEWS_WIDTH_RATIO).min(avail_w);
    let main_w = req.main_views_min.width.max(soft_w);
    let main_h = (usable.h - req.title_block_size.height).max(0.0);
    if main_w > avail_w + LAYOUT_EPS_MM {
        state
            .fails
            .push("主视图区最小宽度无法在当前图幅满足".to_string());
    }
    if req.main_views_min.height > main_h + LAYOUT_EPS_MM {
        state
            .fails
            .push("主视图区最小高度无法在当前图幅满足".to_string());
    }
    let main_rect = Rect2D::new(
        usable.x,
        usable.y + req.title_block_size.height,
        main_w,
        main_h,
    );
    state.occupied.push(tb_rect);
    state.occupied.push(main_rect);
    state
        .first_blocks
        .push(placeholder_block(ZoneKind::TitleBlock, "标题栏", tb_rect));
    state.first_blocks.push(placeholder_block(
        ZoneKind::MainViews,
        "主视图区",
        main_rect,
    ));

    let ctx = PlanContext {
        req,
        paper,
        orientation: req.orientation,
        usable,
        zones: candidate_zones(&main_rect, &tb_rect, &usable),
    };
    // 动态区块固定顺序：设计数据表→管口表→BOM→技术要求→节点详图→修改标记
    if let Some(table) = &req.design_data_table {
        process_table(
            &ctx,
            &mut state,
            table,
            "设计数据表",
            ZoneKind::DesignDataTable,
        );
    }
    if let Some(table) = &req.nozzle_table {
        process_table(&ctx, &mut state, table, "管口表", ZoneKind::NozzleTable);
    }
    if let Some(table) = &req.bom_table {
        process_table(&ctx, &mut state, table, "BOM明细表", ZoneKind::BomTable);
    }
    process_tech_notes(&ctx, &mut state, &req.tech_notes);
    if let Some(size) = req.detail_views_size {
        process_detail_views(&ctx, &mut state, size);
    }
    if let Some(table) = &req.revision_table {
        process_table(
            &ctx,
            &mut state,
            table,
            "修改标记表",
            ZoneKind::RevisionTable,
        );
    }

    let mut pages = Vec::with_capacity(state.pages.len() + 1);
    pages.push(PlannedPage {
        index: 0,
        paper,
        orientation: req.orientation,
        usable_rect: usable,
        blocks: state.first_blocks,
        is_continuation: false,
    });
    pages.append(&mut state.pages);
    AttemptOutcome {
        doc: PlannedDocument {
            track: req.track,
            pages,
            upgrade_notes: Vec::new(),
            warnings: Vec::new(),
        },
        upgrade_reason: state.fails.first().cloned(),
    }
}

/// 首页候选空闲区（按尝试顺序）：右侧栏 / 上方栏 / 标题栏旁下角。
/// 候选区仅为固定矩形（不做空闲切割），已放置区块整体封锁其所在候选区。
fn candidate_zones(main: &Rect2D, tb: &Rect2D, usable: &Rect2D) -> Vec<Rect2D> {
    let top = usable.y + usable.h;
    let right = usable.x + usable.w;
    // A 右侧栏：主视图右侧、标题栏顶以上，直达可用区右上角
    let a_x = main.x + main.w + BLOCK_GAP_MM;
    let a_y = usable.y + tb.h + BLOCK_GAP_MM;
    let a = Rect2D::new(a_x, a_y, (right - a_x).max(0.0), (top - a_y).max(0.0));
    // B 上方栏：主视图顶以上（主视图通高布局时退化为零高，由自由性校验自然淘汰）
    let b_y = main.y + main.h + BLOCK_GAP_MM;
    let b = Rect2D::new(usable.x, b_y, usable.w, (top - b_y).max(0.0));
    // C 标题栏旁下角：主视图右侧、标题栏左侧，底边至标题栏顶
    let c_x = main.x + main.w + BLOCK_GAP_MM;
    let c = Rect2D::new(
        c_x,
        usable.y,
        (right - tb.w - c_x).max(0.0),
        (usable.y + tb.h - usable.y).max(0.0),
    );
    vec![a, b, c]
}

/// 候选区可用性：非退化、完整落在可用区内、且与全部已放置矩形互不严格相交
fn zone_is_free(zone: &Rect2D, usable: &Rect2D, occupied: &[Rect2D]) -> bool {
    if zone.w <= LAYOUT_EPS_MM || zone.h <= LAYOUT_EPS_MM {
        return false;
    }
    if !usable.contains_rect(zone) {
        return false;
    }
    occupied.iter().all(|o| !zone.intersects_strict(o))
}

/// 表格区块处理：①页内候选区放置 → ②分页续表 → ③不可分页时升幅 + 兜底强制放置
fn process_table(
    ctx: &PlanContext,
    state: &mut PlanState,
    table: &TableInput,
    name: &str,
    zone_kind: ZoneKind,
) {
    for zone in &ctx.zones {
        if !zone_is_free(zone, &ctx.usable, &state.occupied) {
            continue;
        }
        // 折行降宽：度量宽度取候选区宽与表格首选总宽上限的较小者
        let max_w = zone.w.min(preferred_total_width(&table.columns));
        if max_w <= 1.0 {
            continue;
        }
        let measured = text_metrics::measure_table_layout(table, max_w, &ctx.req.table_style);
        if measured.total_width <= zone.w + LAYOUT_EPS_MM
            && measured.total_height + flow_name_band_h(ctx.req.table_flow)
                <= zone.h + LAYOUT_EPS_MM
        {
            let spec = TableBlockSpec {
                measured: &measured,
                columns: &table.columns,
                style: &ctx.req.table_style,
                anchor: (zone.x, zone.y),
                from_row: 0,
                to_row: measured.row_count(),
                include_header: true,
                title_text: None,
                flow: ctx.req.table_flow,
            };
            let block = build_table_block(&spec, name.to_string(), zone_kind);
            state.occupied.push(block.rect);
            state.first_blocks.push(block);
            return;
        }
    }
    // 首页任一候选区都放不下：按规范宽度（可用区宽与首选总宽取小）重新度量
    let canonical_w = ctx
        .usable
        .w
        .min(preferred_total_width(&table.columns))
        .max(1.0);
    let measured = text_metrics::measure_table_layout(table, canonical_w, &ctx.req.table_style);
    if table.allow_pagination {
        paginate_table(ctx, state, table, &measured, name, zone_kind);
        return;
    }
    state
        .fails
        .push(format!("{}（不允许分页）在任何候选区均放不下", name));
    // 兜底：按首个非退化候选区锚点强制放置（可能越界 / 重叠，交由审计显式报告而非静默丢弃）
    let (fx, fy) = fallback_anchor(&ctx.zones, &ctx.usable);
    let spec = TableBlockSpec {
        measured: &measured,
        columns: &table.columns,
        style: &ctx.req.table_style,
        anchor: (fx, fy),
        from_row: 0,
        to_row: measured.row_count(),
        include_header: true,
        title_text: None,
        flow: ctx.req.table_flow,
    };
    let block = build_table_block(&spec, name.to_string(), zone_kind);
    state.occupied.push(block.rect);
    state.first_blocks.push(block);
}

/// 自动分页续表：从新页起按行贪心切片（能装多少装多少，至少推进一行防死循环），
/// 每续页一个区块（页眉带 + 重复表头行 + 行切片），页码与页 index+1 一致。
fn paginate_table(
    ctx: &PlanContext,
    state: &mut PlanState,
    table: &TableInput,
    measured: &MeasuredTable,
    base_name: &str,
    zone_kind: ZoneKind,
) {
    let total = measured.row_count();
    let avail_h = ctx.usable.h - CONT_HEADER_H_MM - flow_name_band_h(ctx.req.table_flow);
    let mut cursor = 0usize;
    while cursor < total {
        let index = state.pages.len() + 1;
        let page_no = index + 1;
        let mut to = cursor;
        while to < total && measured.slice_height(cursor, to + 1, true) <= avail_h + LAYOUT_EPS_MM {
            to += 1;
        }
        if to == cursor {
            to = cursor + 1; // 保底单行推进，保证切片严格前进
        }
        let (cont_name, cont_zone) = if zone_kind == ZoneKind::BomTable {
            (format!("BOM续表页{}", page_no), ZoneKind::BomContinuation)
        } else {
            (format!("{}(续)", base_name), zone_kind)
        };
        let title = format!("{}（续 第{}页）", table.name, page_no);
        let spec = TableBlockSpec {
            measured,
            columns: &table.columns,
            style: &ctx.req.table_style,
            anchor: (ctx.usable.x, ctx.usable.y),
            from_row: cursor,
            to_row: to,
            include_header: true,
            title_text: Some(title.as_str()),
            flow: ctx.req.table_flow,
        };
        let block = build_table_block(&spec, cont_name, cont_zone);
        state.pages.push(PlannedPage {
            index,
            paper: ctx.paper,
            orientation: ctx.orientation,
            usable_rect: ctx.usable,
            blocks: vec![block],
            is_continuation: true,
        });
        cursor = to;
    }
}

/// 表格区块构建：text_boxes 逐格逐行按自底向上公式生成（首行 y 最低）。
/// 行基址 = 区块底 + 前序行累计高；格内折行行按「字高×行距」步进；可选顶部页眉带。
/// `flow == TopDown` 时内容区整体垂直镜像（表头位于顶部、行序与折行序
/// 与阅读方向一致），并在区块顶部预留块名带。
fn build_table_block(spec: &TableBlockSpec, name: String, zone: ZoneKind) -> PlacedBlock {
    let (bx, by) = spec.anchor;
    let content_h = spec
        .measured
        .slice_height(spec.from_row, spec.to_row, spec.include_header);
    let band_h = if spec.title_text.is_some() {
        CONT_HEADER_H_MM
    } else {
        0.0
    };
    let name_band_h = flow_name_band_h(spec.flow);
    let width = spec.measured.total_width;
    let mut boxes: Vec<TextBoxBounds> = Vec::new();
    let mut base = by;
    // 表头行：text 同列头
    if spec.include_header {
        let mut x_off = 0.0f64;
        for (ci, col) in spec.columns.iter().enumerate() {
            let cw = match spec.measured.column_widths.get(ci) {
                Some(v) => *v,
                None => break,
            };
            let (tx, tw) = cell_rect_x(bx, x_off, cw, spec.style.cell_padding_x_mm);
            let hy = by + spec.style.cell_padding_y_mm;
            boxes.push(TextBoxBounds {
                text: col.header.clone(),
                rect: Rect2D::new(tx, hy, tw, spec.style.header_font_height_mm),
            });
            x_off += cw;
        }
        base += spec.measured.header_height;
    }
    // 数据行切片（自 from_row 起、至 to_row 止，不含端点 to_row）
    let step = spec.style.cell_font_height_mm * LINE_SPACING;
    for (ri, row) in spec.measured.wrapped_rows.iter().enumerate() {
        if ri < spec.from_row {
            continue;
        }
        if ri >= spec.to_row {
            break;
        }
        let row_h = match spec.measured.row_heights.get(ri) {
            Some(v) => *v,
            None => break,
        };
        let mut x_off = 0.0f64;
        for (ci, cell_lines) in row.iter().enumerate() {
            let cw = match spec.measured.column_widths.get(ci) {
                Some(v) => *v,
                None => break,
            };
            let (tx, tw) = cell_rect_x(bx, x_off, cw, spec.style.cell_padding_x_mm);
            for (li, line) in cell_lines.iter().enumerate() {
                let ty = base + spec.style.cell_padding_y_mm + li as f64 * step;
                boxes.push(TextBoxBounds {
                    text: line.clone(),
                    rect: Rect2D::new(tx, ty, tw, spec.style.cell_font_height_mm),
                });
            }
            x_off += cw;
        }
        base += row_h;
    }
    // TopDown 排向：内容区在 [by, by+content_h] 内整体垂直镜像，
    // 使表头位于顶部、行序与格内折行序自上而下与阅读方向一致
    if spec.flow == TableFlow::TopDown {
        let top = by + content_h;
        for b in &mut boxes {
            b.rect.y = top - (b.rect.y - by) - b.rect.h;
        }
    }
    // 续表页眉带（置顶）：文本同时携带页码与表名；字高与表头一致，
    // 带高仍按页眉带预留，防与投影层块名叠字
    if let Some(t) = spec.title_text {
        boxes.push(TextBoxBounds {
            text: t.to_string(),
            rect: Rect2D::new(
                bx,
                by + content_h + name_band_h,
                width,
                spec.style.header_font_height_mm,
            ),
        });
    }
    PlacedBlock {
        zone,
        name,
        rect: Rect2D::new(bx, by, width, content_h + band_h + name_band_h),
        text_boxes: boxes,
    }
}

/// 单元格文本框水平定位：列内按 padding 内缩，列过窄时钳制防出列
fn cell_rect_x(block_x: f64, col_offset: f64, col_w: f64, pad_x: f64) -> (f64, f64) {
    let pad = pad_x.max(0.0).min(col_w / 3.0);
    (block_x + col_offset + pad, (col_w - 2.0 * pad).max(0.1))
}

/// 表格首选总宽上限（列首选宽求和，负值按 0 计）
fn preferred_total_width(columns: &[TableColumn]) -> f64 {
    columns.iter().map(|c| c.preferred_width_mm.max(0.0)).sum()
}

/// 技术要求处理：逐段折行展平后贪心切片，首页放得下多少行放多少，余行切续页；
/// 首页无可用候选区时整段上续页（技术要求永不限宽升幅）。
fn process_tech_notes(ctx: &PlanContext, state: &mut PlanState, paragraphs: &[String]) {
    if paragraphs.is_empty() {
        return;
    }
    let step = TECH_NOTES_FONT_H_MM * LINE_SPACING;
    for zone in &ctx.zones {
        if !zone_is_free(zone, &ctx.usable, &state.occupied) {
            continue;
        }
        let lines = wrap_notes(paragraphs, zone.w);
        if lines.is_empty() {
            return;
        }
        let cap = (zone.h / step).floor() as usize;
        if cap == 0 {
            continue;
        }
        let take = cap.min(lines.len());
        let block = build_notes_block(
            (zone.x, zone.y),
            zone.w,
            &lines[..take],
            None,
            "技术要求",
            step,
        );
        state.occupied.push(block.rect);
        state.first_blocks.push(block);
        push_notes_continuations(ctx, state, &lines[take..], zone.w);
        return;
    }
    // 首页无空闲区：全部行切到续页，折行宽取可用区宽
    let lines = wrap_notes(paragraphs, ctx.usable.w);
    push_notes_continuations(ctx, state, &lines, ctx.usable.w);
}

/// 技术要求续页切片：每页可用高 = 可用区高 − 页眉带，行数贪心分配（至少一行）。
fn push_notes_continuations(
    ctx: &PlanContext,
    state: &mut PlanState,
    lines: &[String],
    wrap_w: f64,
) {
    if lines.is_empty() {
        return;
    }
    let step = TECH_NOTES_FONT_H_MM * LINE_SPACING;
    let avail_h = ctx.usable.h - CONT_HEADER_H_MM;
    let per_page = if avail_h >= step {
        (avail_h / step).floor() as usize
    } else {
        0
    };
    let per_page = per_page.max(1);
    let width = wrap_w.min(ctx.usable.w);
    let mut cursor = 0usize;
    while cursor < lines.len() {
        let index = state.pages.len() + 1;
        let page_no = index + 1;
        let to = (cursor + per_page).min(lines.len());
        let title = format!("技术要求（续 第{}页）", page_no);
        let block = build_notes_block(
            (ctx.usable.x, ctx.usable.y),
            width,
            &lines[cursor..to],
            Some(title.as_str()),
            "技术要求(续)",
            step,
        );
        state.pages.push(PlannedPage {
            index,
            paper: ctx.paper,
            orientation: ctx.orientation,
            usable_rect: ctx.usable,
            blocks: vec![block],
            is_continuation: true,
        });
        cursor = to;
    }
}

/// 技术要求区块构建：每行一个文本框（框高=字高，行距=字高×行距系数），可选顶部页眉带
fn build_notes_block(
    anchor: (f64, f64),
    width: f64,
    lines: &[String],
    title_text: Option<&str>,
    name: &str,
    step: f64,
) -> PlacedBlock {
    let (bx, by) = anchor;
    let content_h = lines.len() as f64 * step;
    let band_h = if title_text.is_some() {
        CONT_HEADER_H_MM
    } else {
        0.0
    };
    let mut boxes: Vec<TextBoxBounds> = lines
        .iter()
        .enumerate()
        .map(|(i, line)| TextBoxBounds {
            text: line.clone(),
            rect: Rect2D::new(bx, by + i as f64 * step, width, TECH_NOTES_FONT_H_MM),
        })
        .collect();
    if let Some(t) = title_text {
        boxes.push(TextBoxBounds {
            text: t.to_string(),
            rect: Rect2D::new(bx, by + content_h, width, CONT_HEADER_H_MM),
        });
    }
    PlacedBlock {
        zone: ZoneKind::TechNotes,
        name: name.to_string(),
        rect: Rect2D::new(bx, by, width, content_h + band_h),
        text_boxes: boxes,
    }
}

/// 技术要求折行展平：逐段按给定宽度与 3.5mm 字高断行
fn wrap_notes(paragraphs: &[String], width: f64) -> Vec<String> {
    let mut lines = Vec::new();
    for p in paragraphs {
        lines.extend(text_metrics::wrap_text_to_width(
            p,
            width,
            TECH_NOTES_FONT_H_MM,
        ));
    }
    lines
}

/// 节点详图区处理：固定尺寸块，任一候选区放得下即放置；放不下记升幅并兜底强制放置
fn process_detail_views(ctx: &PlanContext, state: &mut PlanState, size: SizeMM) {
    for zone in &ctx.zones {
        if zone_is_free(zone, &ctx.usable, &state.occupied)
            && size.width <= zone.w + LAYOUT_EPS_MM
            && size.height <= zone.h + LAYOUT_EPS_MM
        {
            let rect = Rect2D::new(zone.x, zone.y, size.width, size.height);
            let block = placeholder_block(ZoneKind::DetailViews, "节点详图区", rect);
            state.occupied.push(block.rect);
            state.first_blocks.push(block);
            return;
        }
    }
    state
        .fails
        .push("节点详图区最小尺寸在任何候选区均放不下".to_string());
    let (fx, fy) = fallback_anchor(&ctx.zones, &ctx.usable);
    let rect = Rect2D::new(fx, fy, size.width, size.height);
    let block = placeholder_block(ZoneKind::DetailViews, "节点详图区", rect);
    state.occupied.push(block.rect);
    state.first_blocks.push(block);
}

/// 占位区块（标题栏 / 主视图区 / 节点详图区）：单一整块文本框（rect=自身，text=区块名）
fn placeholder_block(zone: ZoneKind, name: &str, rect: Rect2D) -> PlacedBlock {
    PlacedBlock {
        zone,
        name: name.to_string(),
        rect,
        text_boxes: vec![TextBoxBounds {
            text: name.to_string(),
            rect,
        }],
    }
}

/// 兜底锚点：首个非退化候选区左下角（钳入可用区）；全部退化时退回可用区左下角
fn fallback_anchor(zones: &[Rect2D], usable: &Rect2D) -> (f64, f64) {
    for z in zones {
        if z.w > LAYOUT_EPS_MM && z.h > LAYOUT_EPS_MM {
            return (z.x.max(usable.x), z.y.max(usable.y));
        }
    }
    (usable.x, usable.y)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 构造 n 行小文本 BOM（preferred 总宽 120，行高约 6~7mm）
    fn bom_with_rows(n: usize) -> TableInput {
        let rows: Vec<Vec<String>> = (1..=n)
            .map(|i| vec![i.to_string(), format!("零件{}", i), "1".to_string()])
            .collect();
        TableInput {
            name: "BOM".to_string(),
            columns: vec![
                TableColumn::new("序号", 10.0, 20.0),
                TableColumn::new("名称", 30.0, 80.0),
                TableColumn::new("数量", 10.0, 20.0),
            ],
            rows,
            allow_pagination: true,
        }
    }

    /// 断言单页内区块矩形两两互不严格相交
    fn assert_no_overlap(page: &PlannedPage) {
        let blocks = &page.blocks;
        for i in 0..blocks.len() {
            for j in (i + 1)..blocks.len() {
                assert!(
                    !blocks[i].rect.intersects_strict(&blocks[j].rect),
                    "页 {} 区块「{}」与「{}」重叠",
                    page.index,
                    blocks[i].name,
                    blocks[j].name
                );
            }
        }
    }

    /// 最小请求：仅骨架，1 页、无升幅、无告警
    #[test]
    fn minimal_request_yields_first_page_skeleton() {
        let req = LayoutRequest::default();
        let doc = plan_document_layout(&req);
        assert_eq!(doc.pages.len(), 1);
        assert!(!doc.pages[0].is_continuation);
        let names: Vec<&str> = doc.pages[0]
            .blocks
            .iter()
            .map(|b| b.name.as_str())
            .collect();
        assert!(names.contains(&"标题栏"));
        assert!(names.contains(&"主视图区"));
        assert!(doc.upgrade_notes.is_empty());
        assert!(doc.warnings.is_empty());
    }

    /// 4 行小 BOM：仍 1 页，含 BOM明细表，同页区块两两不相交
    #[test]
    fn small_bom_fits_first_page_without_overlap() {
        let req = LayoutRequest {
            bom_table: Some(bom_with_rows(4)),
            ..LayoutRequest::default()
        };
        let doc = plan_document_layout(&req);
        assert_eq!(doc.pages.len(), 1);
        let names: Vec<&str> = doc.pages[0]
            .blocks
            .iter()
            .map(|b| b.name.as_str())
            .collect();
        assert!(names.contains(&"BOM明细表"));
        assert_no_overlap(&doc.pages[0]);
    }

    /// 80 行大 BOM（A2）：自动分页续表，续页命名固化且每页区块互不相交
    #[test]
    fn large_bom_paginates_to_continuation_pages() {
        let req = LayoutRequest {
            bom_table: Some(bom_with_rows(80)),
            ..LayoutRequest::default()
        };
        let doc = plan_document_layout(&req);
        assert!(doc.pages.len() > 1);
        assert!(doc.pages.iter().skip(1).all(|p| p.is_continuation));
        assert!(doc.pages[1].blocks.iter().any(|b| b.name == "BOM续表页2"));
        for page in &doc.pages {
            assert_no_overlap(page);
        }
    }

    /// 主视图最小宽超 A4 可用范围：自动升幅，notes 非空且图幅升至 A1 及以上
    #[test]
    fn oversized_main_views_upgrade_paper() {
        let req = LayoutRequest {
            paper: StandardPaper::A4,
            main_views_min: SizeMM::new(400.0, 120.0),
            ..LayoutRequest::default()
        };
        let doc = plan_document_layout(&req);
        assert!(!doc.upgrade_notes.is_empty());
        let label = doc.pages[0].paper.label();
        assert!(
            label == "A1" || label == "A0",
            "升幅后应为 A1 及以上，实际 {}",
            label
        );
    }
}
