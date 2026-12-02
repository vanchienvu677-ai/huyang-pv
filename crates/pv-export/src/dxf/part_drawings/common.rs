//! 独立部件图共享绘图基元：GB/T 14689 图框与零件标题栏、标题栏附加栏、
//! 技术要求文字、邻接法兰螺栓参数提取
//!
//! 拆分自原 `part_drawings.rs`；标题栏附加栏（总图号/总图件号/单重/总重/下料尺寸/非标标注）
//! 为 T3-A2 任务书第 1 条新增。

use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::dxf::{DrawingLanguage, PaperSize};
use pv_model::{MainComponentKind, PvDocument};

/// 标题栏附加栏文案（按图面语言切换）
struct TitleBlockLabels {
    drawing_no: &'static str,
    material: &'static str,
    qty_scale: fn(u32, f64) -> String,
    equipment: &'static str,
    standard: &'static str,
    tolerance: &'static str,
    paper: &'static str,
}

impl TitleBlockLabels {
    fn resolve(lang: DrawingLanguage) -> Self {
        match lang {
            DrawingLanguage::Chinese => Self {
                drawing_no: "图号",
                material: "材料",
                qty_scale: |q, s| format!("数量: {q} 件  比例 1:{s:.0}"),
                equipment: "所属设备",
                standard: "标准",
                tolerance: "未注公差按 GB/T 1804-m  未注粗糙度 Ra12.5",
                paper: "图幅",
            },
            DrawingLanguage::English => Self {
                drawing_no: "DWG NO",
                material: "MATERIAL",
                qty_scale: |q, s| format!("QTY: {q}  SCALE 1:{s:.0}"),
                equipment: "EQUIPMENT",
                standard: "STANDARD",
                tolerance: "UNNOTED TOL. GB/T 1804-m  UNNOTED Ra12.5",
                paper: "SHEET",
            },
            DrawingLanguage::Bilingual => Self {
                drawing_no: "图号/DWG NO",
                material: "材料/MATERIAL",
                qty_scale: |q, s| format!("数量/QTY: {q}  比例/SCALE 1:{s:.0}"),
                equipment: "所属设备/EQUIPMENT",
                standard: "标准/STANDARD",
                tolerance: "未注公差按 GB/T 1804-m  未注粗糙度 Ra12.5",
                paper: "图幅/SHEET",
            },
        }
    }
}

/// 绘制独立零件图标准 GB/T 14689 图框 + 零件图专用标题栏（返回内部可用绘图区 `(x0, y0, x1, y1)`）
#[allow(clippy::too_many_arguments)]
pub(super) fn setup_part_sheet_frame(
    paper: PaperSize,
    scale: f64,
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    standard_ref: &str,
    lang: DrawingLanguage,
) -> (DrawingSheet, (f64, f64, f64, f64)) {
    let (pw, ph) = paper.dimensions_mm();
    let mut sheet = DrawingSheet::new(pw, ph, scale);
    let w = pw * scale;
    let h = ph * scale;

    // 外裁切框 + 内图框（左装订边 25mm，其余三边 10mm）
    sheet.add_rect("PV_FRAME", 0.0, 0.0, w, h);
    let ix0 = 25.0 * scale;
    let iy0 = 10.0 * scale;
    let ix1 = w - 10.0 * scale;
    let iy1 = h - 10.0 * scale;
    sheet.add_rect("PV_FRAME", ix0, iy0, ix1 - ix0, iy1 - iy0);

    // 零件图右下角标准标题栏（140mm × 42mm）
    let tb_w = 140.0 * scale;
    let tb_h = 42.0 * scale;
    let tx0 = ix1 - tb_w;
    let ty0 = iy0;
    let th = 3.2 * scale;
    sheet.add_rect("PV_TABLE", tx0, ty0, tb_w, tb_h);
    for r in 1..4 {
        let ry = ty0 + (r as f64) * (tb_h / 4.0);
        sheet.add_line("PV_TABLE", tx0, ry, ix1, ry);
    }
    sheet.add_line(
        "PV_TABLE",
        tx0 + 75.0 * scale,
        ty0,
        tx0 + 75.0 * scale,
        ty0 + tb_h,
    );

    let lb = TitleBlockLabels::resolve(lang);
    let row_h = tb_h / 4.0;
    sheet.add_text(
        "PV_TEXT",
        tx0 + 3.0 * scale,
        ty0 + row_h * 3.3,
        th * 1.05,
        0.0,
        TextAlign::Left,
        part_name,
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 78.0 * scale,
        ty0 + row_h * 3.3,
        th,
        0.0,
        TextAlign::Left,
        format!("{}: {part_no}", lb.drawing_no),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 3.0 * scale,
        ty0 + row_h * 2.3,
        th * 0.9,
        0.0,
        TextAlign::Left,
        format!("{}: {material}", lb.material),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 78.0 * scale,
        ty0 + row_h * 2.3,
        th * 0.9,
        0.0,
        TextAlign::Left,
        (lb.qty_scale)(quantity, scale),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 3.0 * scale,
        ty0 + row_h * 1.3,
        th * 0.85,
        0.0,
        TextAlign::Left,
        format!(
            "{}: {} {}",
            lb.equipment, doc.meta.equipment_tag, doc.meta.equipment_name
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 78.0 * scale,
        ty0 + row_h * 1.3,
        th * 0.85,
        0.0,
        TextAlign::Left,
        format!("{}: {standard_ref}", lb.standard),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 3.0 * scale,
        ty0 + row_h * 0.3,
        th * 0.82,
        0.0,
        TextAlign::Left,
        lb.tolerance,
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 78.0 * scale,
        ty0 + row_h * 0.3,
        th * 0.82,
        0.0,
        TextAlign::Left,
        format!("{}: {paper:?}", lb.paper),
    );

    (sheet, (ix0, iy0, ix1, iy1))
}

/// 标题栏附加栏内容（归属总图绑定与重量/下料信息，T3-A2 任务书第 1 条）
///
/// 口径说明（评审 P2-4）：基线 `DrawingSheet` 标题栏为固定式零件标题栏，不存在
/// `TitleBlockStyle` 可注入样式类型；本附加栏为「固定标题栏 + 附加栏」的扩展点，
/// 后续票引入样式化标题栏时在此结构追加字段即可，调用方零改动。
pub(super) struct TitleExtension<'a> {
    /// 所属总图号（设备位号 + 名称）
    pub master_drawing_no: &'a str,
    /// 绑定的总图件号
    pub master_item_no: u32,
    /// 单件净重（kg）
    pub unit_weight_kg: f64,
    /// 总重（kg）
    pub total_weight_kg: f64,
    /// 工艺下料尺寸或规格描述
    pub cutting_size: &'a str,
    /// 聚合真实数量
    pub quantity: u32,
    /// 非标标注（如 `非标(改自 HG/T 20592-2009)`；非标件时非空）
    pub nonstandard_note: Option<&'a str>,
}

/// 在标准标题栏正上方追加附加栏（140mm × 14mm）：所属总图号 / 总图件号 / 单重 / 总重 / 下料尺寸 / 非标标注
///
/// 附加栏坐标与 [`setup_part_sheet_frame`] 的标题栏定位规则一致（内图框右下角向上偏移），
/// 因此可在部件图构建完成后独立追加。
pub(super) fn append_title_extension(
    sheet: &mut DrawingSheet,
    paper: PaperSize,
    scale: f64,
    lang: DrawingLanguage,
    ext: &TitleExtension<'_>,
) {
    let (pw, _) = paper.dimensions_mm();
    let w = pw * scale;
    // 与 setup_part_sheet_frame 相同的内图框右下角
    let ix1 = w - 10.0 * scale;
    let iy0 = 10.0 * scale;
    let tb_h = 42.0 * scale;
    let tb_w = 140.0 * scale;
    let tx0 = ix1 - tb_w;
    let ex_y0 = iy0 + tb_h;
    let ex_h = 14.0 * scale;
    let th = 3.0 * scale;

    sheet.add_rect("PV_TABLE", tx0, ex_y0, tb_w, ex_h);
    // 三列分栏：总图归属 | 重量 | 下料尺寸
    let col1 = tx0 + 52.0 * scale;
    let col2 = tx0 + 88.0 * scale;
    sheet.add_line("PV_TABLE", col1, ex_y0, col1, ex_y0 + ex_h);
    sheet.add_line("PV_TABLE", col2, ex_y0, col2, ex_y0 + ex_h);

    let (lbl_master, lbl_item, lbl_unit, lbl_total, lbl_cut, lbl_nonstd) = match lang {
        DrawingLanguage::English => (
            "MASTER DWG",
            "ITEM NO",
            "UNIT kg",
            "TOTAL kg",
            "BLANK SIZE",
            "NON-STD",
        ),
        DrawingLanguage::Bilingual => (
            "所属总图/MASTER",
            "总图件号/ITEM",
            "单重 kg",
            "总重 kg",
            "下料尺寸/BLANK",
            "非标/NON-STD",
        ),
        DrawingLanguage::Chinese => (
            "所属总图",
            "总图件号",
            "单重 kg",
            "总重 kg",
            "下料尺寸",
            "非标",
        ),
    };

    sheet.add_text(
        "PV_TEXT",
        tx0 + 2.5 * scale,
        ex_y0 + ex_h * 0.62,
        th * 0.88,
        0.0,
        TextAlign::Left,
        format!(
            "{lbl_master}: {}  {lbl_item}: {:02}",
            ext.master_drawing_no, ext.master_item_no
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        col1 + 2.5 * scale,
        ex_y0 + ex_h * 0.62,
        th * 0.88,
        0.0,
        TextAlign::Left,
        format!(
            "{lbl_unit}: {:.1}  {lbl_total}: {:.1}",
            ext.unit_weight_kg, ext.total_weight_kg
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        col2 + 2.5 * scale,
        ex_y0 + ex_h * 0.62,
        th * 0.88,
        0.0,
        TextAlign::Left,
        format!("{}: {}", lbl_cut, ext.cutting_size),
    );
    // 第二行：数量备注与非标标注（非标件强制红字图层警示由 DWG 线宽区分，DXF 层统一 PV_TEXT）
    sheet.add_text(
        "PV_TEXT",
        tx0 + 2.5 * scale,
        ex_y0 + ex_h * 0.16,
        th * 0.8,
        0.0,
        TextAlign::Left,
        format!("数量/共 {} 件（同规格合并）", ext.quantity),
    );
    if let Some(note) = ext.nonstandard_note {
        sheet.add_text(
            "PV_TEXT",
            col1 + 2.5 * scale,
            ex_y0 + ex_h * 0.16,
            th * 0.85,
            0.0,
            TextAlign::Left,
            format!("{lbl_nonstd}: {note}"),
        );
    }
}

pub(super) fn draw_part_notes(
    sheet: &mut DrawingSheet,
    x: f64,
    y_top: f64,
    scale: f64,
    notes: &[String],
) {
    let th = 3.0 * scale;
    let line_gap = 5.4 * scale;
    sheet.add_text(
        "PV_TEXT",
        x,
        y_top,
        th * 1.15,
        0.0,
        TextAlign::Left,
        "技术要求:",
    );
    for (idx, line) in notes.iter().enumerate() {
        sheet.add_text(
            "PV_TEXT",
            x,
            y_top - ((idx + 1) as f64) * line_gap,
            th * 0.9,
            0.0,
            TextAlign::Left,
            format!("{}. {line}", idx + 1),
        );
    }
}

/// 查找与管板相邻（直接或隔 1 片垫片）的配对设备法兰螺栓孔参数 `(bolt_count, bcd_mm, hole_dia_mm)`
pub(super) fn find_adjacent_tubesheet_flange_bolts(
    doc: &PvDocument,
    ap: &pv_model::AssemblyPoint,
    mc_idx: usize,
    ts_od_mm: f64,
) -> Option<(u32, f64, f64)> {
    let lo = mc_idx.saturating_sub(2);
    let hi = (mc_idx + 2).min(ap.main_chain.len().saturating_sub(1));
    for idx in lo..=hi {
        if idx == mc_idx {
            continue;
        }
        let Some(nbr) = ap.main_chain.get(idx) else {
            continue;
        };
        if let MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            bolt_count,
            ..
        } = &nbr.kind
        {
            let meta = doc.get_main_extra_meta(nbr.id);
            let bcd_mm = if meta.flange_bcd_mm > 0.0 {
                meta.flange_bcd_mm
            } else {
                inner_diameter_mm + (outer_diameter_mm - inner_diameter_mm) * 0.54
            };
            let hole_dia_mm = meta
                .flange_bolt_dia_mm
                .filter(|v| *v > 0.0)
                .map(|d| d + 3.0)
                .unwrap_or(((outer_diameter_mm - bcd_mm) * 0.42).clamp(18.0, 42.0));
            if *bolt_count >= 4 && ts_od_mm >= bcd_mm + hole_dia_mm + 3.0 {
                return Some((*bolt_count, bcd_mm, hole_dia_mm));
            }
        }
    }
    None
}
