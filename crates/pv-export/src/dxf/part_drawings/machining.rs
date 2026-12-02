//! 非标（改自标准 / 按图定制）标准件自动加工图绘制引擎
//!
//! 由 [`super`] 归集引擎消费 `pv_standards::conformance` 比对结论：
//! - `StandardExact` 不出加工图（沿用标准零件图）；
//! - `ModifiedFromStandard` / `CustomNonStandard` 自动生成独立加工图，
//!   标题栏标准列标注 `非标(改自 XXX)` / `非标(按图)`，参数表逐行给出
//!   实际值与官方标准值对照；
//! - 双模式：`Proportional` 按真实几何比例绘制主视图；`NotToScaleSchematic`
//!   以固定示意比例绘制轮廓（不按比例），防止小规格压字 / 大规格溢出图框。
//!
//! 注意：`DrawingSheet` 实体坐标 = 图纸 mm × 比例分母，本模块所有图面几何
//! 统一经局部闭包 `u()`（mm → 图面坐标）换算，与 `common::setup_part_sheet_frame`
//! 的图框定位规则一致。

use super::common::{draw_part_notes, setup_part_sheet_frame};
use super::{MachiningDrawingMode, PartDrawOverrides, PartPaperTarget};
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_model::PvDocument;

/// 单行加工参数（实际值 vs 官方标准值对照，mm）
pub(super) struct MachiningParam {
    pub name: &'static str,
    pub actual: f64,
    pub standard: f64,
    /// 标准值缺失（完全按图非标）时显示「按图」
    pub standard_known: bool,
}

/// 非标加工件目标几何（全部为模型实际尺寸）
#[derive(Debug, Clone)]
pub(super) enum MachiningTarget {
    /// 管法兰 / 设备法兰正视图（圆盘 + 螺栓孔均布 + 密封面）
    Flange {
        dn_mm: f64,
        od_mm: f64,
        thickness_mm: f64,
        bcd_mm: f64,
        hole_dia_mm: f64,
        bolt_count: u32,
        facing: String,
    },
    /// 鞍座侧视图（弧板包角 + 腹板 + 底板）
    Saddle {
        di_mm: f64,
        wrap_deg: f64,
        height_mm: f64,
        width_mm: f64,
        base_len_mm: f64,
    },
    /// 支腿正视图（型钢立柱 + 底板）
    LegSupport {
        count: u32,
        height_mm: f64,
        section_mm: f64,
        shell_dia_mm: f64,
    },
    /// 板式吊耳侧板轮廓（HG/T 21574 SP 型）
    LiftingLug {
        load_ton: f64,
        projection_mm: f64,
        thickness_mm: f64,
        pin_dia_mm: f64,
    },
    /// 垫片环（内外圆 + 厚度）
    Gasket {
        od_mm: f64,
        id_mm: f64,
        thickness_mm: f64,
    },
}

impl MachiningTarget {
    /// 生成参数对照表（实际 / 标准 / 是否按图）
    pub(super) fn param_table(&self) -> Vec<MachiningParam> {
        let p = |name: &'static str, actual: f64, standard: f64| MachiningParam {
            name,
            actual,
            standard,
            standard_known: standard > 0.0,
        };
        match self {
            Self::Flange {
                dn_mm,
                od_mm,
                thickness_mm,
                bcd_mm,
                hole_dia_mm,
                bolt_count,
                ..
            } => vec![
                p("DN", *dn_mm, *dn_mm),
                p("外径 D", *od_mm, 0.0),
                p("盘厚 C", *thickness_mm, 0.0),
                p("中心圆 K", *bcd_mm, 0.0),
                p("孔径 L", *hole_dia_mm, 0.0),
                p("螺栓数 n", f64::from(*bolt_count), f64::from(*bolt_count)),
            ],
            Self::Saddle {
                wrap_deg,
                height_mm,
                width_mm,
                base_len_mm,
                ..
            } => vec![
                p("包角", *wrap_deg, 0.0),
                p("中心净高 h", *height_mm, 0.0),
                p("底板宽 b1", *width_mm, 0.0),
                p("底板长 l1", *base_len_mm, 0.0),
            ],
            Self::LegSupport {
                count,
                height_mm,
                section_mm,
                ..
            } => vec![
                p("支腿数 n", f64::from(*count), f64::from(*count)),
                p("总高 H", *height_mm, 0.0),
                p("型材规格", *section_mm, 0.0),
            ],
            Self::LiftingLug {
                load_ton,
                projection_mm,
                thickness_mm,
                pin_dia_mm,
            } => vec![
                p("额定载荷 t", *load_ton, 0.0),
                p("外伸 L", *projection_mm, 0.0),
                p("板厚 δ", *thickness_mm, 0.0),
                p("销孔 d", *pin_dia_mm, 0.0),
            ],
            Self::Gasket {
                od_mm,
                id_mm,
                thickness_mm,
            } => vec![
                p("外径 D", *od_mm, 0.0),
                p("内径 d", *id_mm, 0.0),
                p("厚度 δ", *thickness_mm, 0.0),
            ],
        }
    }

    /// 主特征尺寸（法兰外径 / 鞍座壳径 / 支腿高 / 吊耳外伸 / 垫片外径）
    fn feature_mm(&self) -> f64 {
        match self {
            Self::Flange { od_mm, .. } => *od_mm,
            Self::Saddle { di_mm, .. } => (*di_mm).max(600.0),
            Self::LegSupport { height_mm, .. } => *height_mm,
            Self::LiftingLug { projection_mm, .. } => (*projection_mm).max(300.0),
            Self::Gasket { od_mm, .. } => *od_mm,
        }
    }
}

/// 按目标与绘图区宽度自适应视图比例分母（Proportional 用；NotToScaleSchematic 固定示意 4）
fn choose_view_scale_den(target: &MachiningTarget, plot_w_mm: f64) -> f64 {
    let feature = target.feature_mm();
    // 候选比例 2:1 ~ 1:20，保证主视图占绘图区宽度 40%~85%
    for den in [
        0.5_f64, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 8.0, 10.0, 15.0, 20.0,
    ] {
        if feature / den <= plot_w_mm * 0.85 {
            return den;
        }
    }
    20.0
}

/// 绘制法兰类主视图（外圆 + BCD 螺栓孔均布 + 内径中心圆 + 颈部示意）
#[allow(clippy::too_many_arguments)]
fn draw_flange_view(
    sheet: &mut DrawingSheet,
    cx: f64,
    cy: f64,
    s: f64,
    od_mm: f64,
    bcd_mm: f64,
    hole_dia_mm: f64,
    bolt_count: u32,
    dn_mm: f64,
) {
    let r_od = od_mm * 0.5 * s;
    let r_bcd = (bcd_mm * 0.5 * s).max(r_od * 0.55);
    let r_hole = (hole_dia_mm * 0.5 * s).max(2.5);
    let r_dn = (dn_mm * 0.5 * s).max(8.0);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_od);
    sheet.add_circle("PV_CENTER", cx, cy, r_dn);
    // 颈部示意（DN 圆向下引出双竖线）
    let neck = (r_dn * 0.9).max(r_od * 0.18);
    sheet.add_line("PV_OUTLINE", cx - neck, cy - r_dn * 1.4, cx - neck, cy);
    sheet.add_line("PV_OUTLINE", cx + neck, cy - r_dn * 1.4, cx + neck, cy);
    // 螺栓孔均布 + 十字中心线
    if bolt_count >= 4 {
        for i in 0..bolt_count {
            let a = std::f64::consts::TAU * (i as f64) / f64::from(bolt_count);
            let hx = cx + r_bcd * a.cos();
            let hy = cy + r_bcd * a.sin();
            sheet.add_circle("PV_HOLE", hx, hy, r_hole);
            let cr = r_hole * 1.6;
            sheet.add_line("PV_CENTER", hx - cr, hy, hx + cr, hy);
            sheet.add_line("PV_CENTER", hx, hy - cr, hx, hy + cr);
        }
    }
    // 水平 / 垂直中心线
    sheet.add_line("PV_CENTER", cx - r_od * 1.25, cy, cx + r_od * 1.25, cy);
    sheet.add_line("PV_CENTER", cx, cy - r_od * 1.25, cx, cy + r_od * 1.25);
}

/// 绘制鞍座侧视图（弧板包角 + 腹板 + 底板）
#[allow(clippy::too_many_arguments)]
fn draw_saddle_view(
    sheet: &mut DrawingSheet,
    cx: f64,
    base_y: f64,
    s: f64,
    di_mm: f64,
    wrap_deg: f64,
    height_mm: f64,
    width_mm: f64,
    base_len_mm: f64,
) {
    let r = di_mm * 0.5 * s;
    let h = height_mm * s;
    let w = (width_mm * s).max(r * 0.3);
    let bl = (base_len_mm * s).max(w * 1.2);
    let cy = base_y + h;
    // 弧板：包角以铅垂线对称
    let half_deg = wrap_deg * 0.5;
    sheet.add_arc("PV_OUTLINE", cx, cy, r, 90.0 - half_deg, 90.0 + half_deg);
    // 腹板（梯形）
    let half_cos = half_deg.to_radians().cos().clamp(0.3, 0.92);
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (cx - r * half_cos, cy - r * 0.92),
            (cx + r * half_cos, cy - r * 0.92),
            (cx + w * 0.5, base_y),
            (cx - w * 0.5, base_y),
        ],
        true,
    );
    // 底板
    sheet.add_rect("PV_OUTLINE", cx - bl * 0.5, base_y, bl, (4.0 * s).max(3.0));
}

/// 绘制支腿正视图（立柱 + 底板 + 壳体弧示意）
fn draw_leg_view(
    sheet: &mut DrawingSheet,
    cx: f64,
    base_y: f64,
    s: f64,
    height_mm: f64,
    section_mm: f64,
    shell_dia_mm: f64,
) {
    let h = height_mm * s;
    let sec = (section_mm * s).max(6.0);
    let r = ((shell_dia_mm * 0.5) * s).max(sec * 2.0);
    // 立柱
    sheet.add_rect("PV_OUTLINE", cx - sec * 0.5, base_y, sec, h);
    // 底板
    sheet.add_rect(
        "PV_OUTLINE",
        cx - sec * 1.8,
        base_y,
        sec * 3.6,
        (5.0 * s).max(3.0),
    );
    // 壳体弧示意
    let cy = base_y + h + r * 0.15;
    sheet.add_arc("PV_CENTER", cx, cy, r, 200.0, 340.0);
}

/// 绘制板式吊耳侧板轮廓（HG/T 21574 SP 型：矩形 + 顶部销孔 + 过渡斜肩）
fn draw_lug_view(
    sheet: &mut DrawingSheet,
    cx: f64,
    base_y: f64,
    s: f64,
    projection_mm: f64,
    thickness_mm: f64,
    pin_dia_mm: f64,
) {
    let l = projection_mm * s;
    let t = (thickness_mm * s).max(5.0);
    let r_pin = (pin_dia_mm * 0.5 * s).max(4.0);
    let top = base_y + l;
    let half_top = (r_pin * 2.6).max(t * 1.6);
    let half_bottom = half_top * 2.2;
    let shoulder_y = top - half_top * 2.2;
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (cx - half_bottom, base_y),
            (cx + half_bottom, base_y),
            (cx + half_bottom * 0.85, shoulder_y),
            (cx + half_top, top),
            (cx - half_top, top),
            (cx - half_bottom * 0.85, shoulder_y),
        ],
        true,
    );
    // 销孔 + 中心线
    let pin_y = top - r_pin * 1.8;
    sheet.add_circle("PV_HOLE", cx, pin_y, r_pin);
    sheet.add_line(
        "PV_CENTER",
        cx - half_top * 1.6,
        pin_y,
        cx + half_top * 1.6,
        pin_y,
    );
    // 板厚参考线
    sheet.add_line(
        "PV_CENTER",
        cx + half_bottom * 1.4,
        base_y,
        cx + half_bottom * 1.4,
        top,
    );
}

/// 绘制垫片环主视图（内外圆 + 四象限十字）
fn draw_gasket_view(sheet: &mut DrawingSheet, cx: f64, cy: f64, s: f64, od_mm: f64, id_mm: f64) {
    let r_o = od_mm * 0.5 * s;
    let r_i = (id_mm * 0.5 * s).max(r_o * 0.3);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_o);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_i);
    sheet.add_line("PV_CENTER", cx - r_o * 1.25, cy, cx + r_o * 1.25, cy);
    sheet.add_line("PV_CENTER", cx, cy - r_o * 1.25, cx, cy + r_o * 1.25);
}

/// 构建非标件自动加工图（A4 语义目标图幅 + 参数对照表 + 非标标注）
///
/// 总图归属附加栏由 [`super`] 构建循环在图构建完成后统一追加（与常规零件图一致）。
#[allow(clippy::too_many_arguments)]
pub(super) fn build_machining_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    standard_col: &str,
    dev_summary: Option<&str>,
    target: &MachiningTarget,
    mode: MachiningDrawingMode,
    over: &PartDrawOverrides,
) -> DrawingSheet {
    // 非标加工图按 A4 语义出图（基线暂映射相邻图幅 A3，见 PartPaperTarget 注释）
    let paper = over.paper.unwrap_or(PartPaperTarget::A4.to_paper_size());
    let (pw, ph) = paper.dimensions_mm();
    // 建图比例占位 1:5（图框与图面几何统一按 mm×比例换算）
    let init_scale = 5.0;
    let u = |v: f64| v * init_scale;
    let (sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        paper,
        init_scale,
        doc,
        part_no,
        part_name,
        material,
        quantity,
        standard_col,
        over.lang,
    );
    let mut sheet = sheet;

    // 绘图区（图框内、参数表与标题栏之外的上方区域），单位 = 图纸 mm
    let draw_x0 = ix0 + u(8.0);
    let draw_x1 = ix1 - u(8.0);
    let draw_w = draw_x1 - draw_x0;
    let view_den = match mode {
        // 按真实几何比例自适应
        MachiningDrawingMode::Proportional => choose_view_scale_den(target, draw_w / init_scale),
        // 不按比例示意：统一 1:4 示意比例（防压字），并加「不按比例」标注
        MachiningDrawingMode::NotToScaleSchematic => 4.0,
    };
    let view_scale = 1.0 / view_den;
    let th = u(3.2);
    let cx = (draw_x0 + draw_x1) * 0.5;
    let cy = iy1 - u(64.0);
    let base_y = cy - u(46.0);

    // 主视图 + 关键尺寸标注
    match target {
        MachiningTarget::Flange {
            dn_mm,
            od_mm,
            bcd_mm,
            hole_dia_mm,
            bolt_count,
            thickness_mm,
            facing,
        } => {
            draw_flange_view(
                &mut sheet,
                cx,
                cy,
                view_scale,
                *od_mm,
                *bcd_mm,
                *hole_dia_mm,
                *bolt_count,
                *dn_mm,
            );
            let r_od = od_mm * 0.5 / view_den;
            sheet.add_horizontal_dim(
                cx - r_od,
                cx + r_od,
                cy + r_od,
                cy + r_od + u(12.0),
                th,
                format!("Φ{od_mm:.0}"),
            );
            sheet.add_text(
                "PV_TEXT",
                draw_x0 + u(4.0),
                cy + u(20.0),
                th,
                0.0,
                TextAlign::Left,
                format!("密封面型式：{facing}    法兰厚 C={thickness_mm:.1}"),
            );
        }
        MachiningTarget::Saddle {
            wrap_deg,
            height_mm,
            width_mm,
            base_len_mm,
            ..
        } => {
            draw_saddle_view(
                &mut sheet,
                cx,
                base_y,
                view_scale,
                target.feature_mm(),
                *wrap_deg,
                *height_mm,
                *width_mm,
                *base_len_mm,
            );
            sheet.add_vertical_dim(
                base_y,
                base_y + height_mm / view_den,
                cx + u(46.0),
                cx + u(60.0),
                th,
                format!("h={height_mm:.0}"),
            );
        }
        MachiningTarget::LegSupport {
            count,
            height_mm,
            section_mm,
            shell_dia_mm,
        } => {
            draw_leg_view(
                &mut sheet,
                cx,
                base_y,
                view_scale,
                *height_mm,
                *section_mm,
                *shell_dia_mm,
            );
            sheet.add_vertical_dim(
                base_y,
                base_y + height_mm / view_den,
                cx + u(30.0),
                cx + u(44.0),
                th,
                format!("H={height_mm:.0}"),
            );
            sheet.add_text(
                "PV_TEXT",
                draw_x0 + u(4.0),
                cy + u(20.0),
                th,
                0.0,
                TextAlign::Left,
                format!("共 {count} 件，沿壳体周向均布"),
            );
        }
        MachiningTarget::LiftingLug {
            load_ton,
            projection_mm,
            thickness_mm,
            pin_dia_mm,
        } => {
            draw_lug_view(
                &mut sheet,
                cx,
                base_y,
                view_scale,
                *projection_mm,
                *thickness_mm,
                *pin_dia_mm,
            );
            sheet.add_vertical_dim(
                base_y,
                base_y + projection_mm / view_den,
                cx + u(42.0),
                cx + u(56.0),
                th,
                format!("L={projection_mm:.0}"),
            );
            sheet.add_text(
                "PV_TEXT",
                draw_x0 + u(4.0),
                cy + u(20.0),
                th,
                0.0,
                TextAlign::Left,
                format!("额定载荷 {load_ton:.0} t"),
            );
        }
        MachiningTarget::Gasket { od_mm, id_mm, .. } => {
            draw_gasket_view(&mut sheet, cx, cy, view_scale, *od_mm, *id_mm);
            let r_od = od_mm * 0.5 / view_den;
            sheet.add_horizontal_dim(
                cx - r_od,
                cx + r_od,
                cy + r_od,
                cy + r_od + u(12.0),
                th,
                format!("Φ{od_mm:.0}"),
            );
        }
    }

    // 非标警示标注（视图下方）
    let mode_note = match mode {
        MachiningDrawingMode::Proportional => format!("按比例 1:{view_den:.0}"),
        MachiningDrawingMode::NotToScaleSchematic => "不按比例（示意）".to_string(),
    };
    sheet.add_text(
        "PV_TEXT",
        draw_x0 + u(4.0),
        iy0 + u(158.0),
        th * 1.05,
        0.0,
        TextAlign::Left,
        format!("非标加工图（{standard_col}，{mode_note}）"),
    );

    // 参数对照表（实际 / 标准）
    let params = target.param_table();
    let row_h = u(7.0);
    let table_h = (params.len() as f64 + 1.0) * row_h;
    let table_w = u(124.0);
    let tx = draw_x0 + u(4.0);
    let table_y0 = iy0 + u(52.0);
    sheet.add_rect("PV_TABLE", tx, table_y0, table_w, table_h);
    for r in 0..=params.len() {
        let ry = table_y0 + r as f64 * row_h;
        sheet.add_line("PV_TABLE", tx, ry, tx + table_w, ry);
    }
    let col1 = tx + u(36.0);
    let col2 = tx + u(82.0);
    sheet.add_line("PV_TABLE", col1, table_y0, col1, table_y0 + table_h);
    sheet.add_line("PV_TABLE", col2, table_y0, col2, table_y0 + table_h);
    sheet.add_text(
        "PV_TABLE",
        tx + u(2.0),
        table_y0 + table_h - row_h * 0.68,
        th * 0.9,
        0.0,
        TextAlign::Left,
        "参数",
    );
    sheet.add_text(
        "PV_TABLE",
        col1 + u(2.0),
        table_y0 + table_h - row_h * 0.68,
        th * 0.9,
        0.0,
        TextAlign::Left,
        "实际",
    );
    sheet.add_text(
        "PV_TABLE",
        col2 + u(2.0),
        table_y0 + table_h - row_h * 0.68,
        th * 0.9,
        0.0,
        TextAlign::Left,
        "标准",
    );
    for (i, p) in params.iter().enumerate() {
        let ry = table_y0 + (params.len() - 1 - i) as f64 * row_h;
        sheet.add_text(
            "PV_TEXT",
            tx + u(2.0),
            ry + row_h * 0.32,
            th * 0.85,
            0.0,
            TextAlign::Left,
            p.name,
        );
        sheet.add_text(
            "PV_TEXT",
            col1 + u(2.0),
            ry + row_h * 0.32,
            th * 0.85,
            0.0,
            TextAlign::Left,
            format!("{:.1}", p.actual),
        );
        let std_txt = if p.standard_known {
            format!("{:.1}", p.standard)
        } else {
            "按图".to_string()
        };
        sheet.add_text(
            "PV_TEXT",
            col2 + u(2.0),
            ry + row_h * 0.32,
            th * 0.85,
            0.0,
            TextAlign::Left,
            std_txt,
        );
    }

    // 技术要求（偏差明细 + 非标通用要求）
    let mut notes: Vec<String> = Vec::new();
    if let Some(dev) = dev_summary.map(str::trim).filter(|s| !s.is_empty()) {
        notes.push(format!("尺寸偏离说明：{dev}"));
    }
    notes.push("本件为非标加工件：关键尺寸以本图参数表「实际」列为准加工检验".to_string());
    notes.push("未注形位公差与焊缝要求按设备总图技术要求执行".to_string());
    draw_part_notes(&mut sheet, ix1 - u(110.0), iy1 - u(6.0), init_scale, &notes);

    // 画幅比例回写（供标题栏「比例」与导出层统一读取）
    sheet.scale = init_scale;
    let _ = (pw, ph);
    sheet
}
