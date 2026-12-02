//! 工程符号绘制库（GB/T 324 焊接符号、GB/T 4458.3 标高符号、GB/T 4458.1 剖切符号、
//! GB/T 131 表面粗糙度符号），全部纯 Rust 参数化生成，供总图 / 详图挂接

use crate::dxf::sheet::{DrawingSheet, TextAlign};

/// GB/T 324 焊接基本符号型式（图面参数化简形）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeldBasicSymbol {
    /// V 形坡口对接
    GrooveV,
    /// X（双 V）形坡口对接
    GrooveDoubleV,
    /// U 形坡口对接
    GrooveU,
    /// J（单 U）形坡口对接
    GrooveJ,
    /// 角焊缝（三角形）
    Fillet,
    /// 单边 V 形坡口
    GrooveBevel,
    /// K 形（双单边 V）坡口
    GrooveK,
    /// 封底焊缝
    BackingRun,
}

impl WeldBasicSymbol {
    /// 图面卡片标签（含 GB/T 324 基本符号名称）
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::GrooveV => "V形坡口",
            Self::GrooveDoubleV => "X形坡口",
            Self::GrooveU => "U形坡口",
            Self::GrooveJ => "J形坡口",
            Self::Fillet => "角焊缝",
            Self::GrooveBevel => "单边V坡口",
            Self::GrooveK => "K形坡口",
            Self::BackingRun => "封底焊",
        }
    }
}

/// 绘制 GB/T 324 完整焊接符号：箭头引出线 + 双基准线 + 基本符号 + 尾部注记
///
/// `(x, y)` 为箭头尖端（指向焊缝），`h` 为基准线间距与符号字高基准；
/// `arrow_left` 为假：箭头引出线向右上方展开（基准线在右）。
#[allow(clippy::too_many_arguments)]
pub fn draw_weld_symbol(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    h: f64,
    basic: WeldBasicSymbol,
    tail_note: Option<&str>,
) {
    // 引出线（箭头段 + 转折段）
    let elbow_x = x + h * 2.4;
    let elbow_y = y + h * 1.8;
    let base_end_x = elbow_x + h * 7.0;
    sheet.add_line("PV_WELD", x, y, elbow_x, elbow_y);
    sheet.add_line("PV_WELD", elbow_x, elbow_y, base_end_x, elbow_y);
    // 箭头
    sheet.add_polyline(
        "PV_WELD",
        vec![
            (x, y),
            (x + h * 0.9, y + h * 0.25),
            (x + h * 0.3, y + h * 0.5),
        ],
        true,
    );
    // 双基准线：上实线下虚线（GB/T 324 基准线间距 ≈ h）
    sheet.add_line("PV_WELD", elbow_x, elbow_y, base_end_x, elbow_y);
    sheet.add_line("PV_WELD", elbow_x, elbow_y - h, base_end_x, elbow_y - h);
    // 基本符号画在上基准线上方（箭头侧）；形心位于基准线段中部
    let cx0 = elbow_x + h * 2.0;
    match basic {
        WeldBasicSymbol::GrooveV => {
            sheet.add_polyline(
                "PV_WELD",
                vec![
                    (cx0, elbow_y),
                    (cx0 + h * 0.9, elbow_y + h * 1.5),
                    (cx0 + h * 1.8, elbow_y),
                ],
                true,
            );
        }
        WeldBasicSymbol::GrooveDoubleV => {
            sheet.add_polyline(
                "PV_WELD",
                vec![
                    (cx0, elbow_y),
                    (cx0 + h * 0.9, elbow_y + h * 1.5),
                    (cx0 + h * 1.8, elbow_y),
                ],
                true,
            );
            sheet.add_polyline(
                "PV_WELD",
                vec![
                    (cx0, elbow_y - h),
                    (cx0 + h * 0.9, elbow_y - h * 2.5),
                    (cx0 + h * 1.8, elbow_y - h),
                ],
                true,
            );
        }
        WeldBasicSymbol::GrooveU => {
            sheet.add_arc(
                "PV_WELD",
                cx0 + h * 0.9,
                elbow_y - h * 0.2,
                h * 0.9,
                0.0,
                PI,
            );
            sheet.add_line("PV_WELD", cx0, elbow_y, cx0 + h * 0.9, elbow_y + h * 1.1);
            sheet.add_line(
                "PV_WELD",
                cx0 + h * 1.8,
                elbow_y,
                cx0 + h * 0.9,
                elbow_y + h * 1.1,
            );
        }
        WeldBasicSymbol::GrooveJ => {
            sheet.add_arc(
                "PV_WELD",
                cx0 + h * 1.4,
                elbow_y - h * 0.2,
                h * 0.9,
                PI,
                2.0 * PI,
            );
            sheet.add_line("PV_WELD", cx0, elbow_y, cx0 + h * 1.4, elbow_y + h * 1.1);
        }
        WeldBasicSymbol::Fillet => {
            sheet.add_polyline(
                "PV_WELD",
                vec![
                    (cx0, elbow_y),
                    (cx0, elbow_y + h * 1.4),
                    (cx0 + h * 1.4, elbow_y),
                ],
                false,
            );
        }
        WeldBasicSymbol::GrooveBevel => {
            sheet.add_polyline(
                "PV_WELD",
                vec![(cx0, elbow_y), (cx0 + h * 1.4, elbow_y + h * 1.4)],
                false,
            );
        }
        WeldBasicSymbol::GrooveK => {
            sheet.add_polyline(
                "PV_WELD",
                vec![(cx0, elbow_y), (cx0 + h * 1.4, elbow_y + h * 1.4)],
                false,
            );
            sheet.add_polyline(
                "PV_WELD",
                vec![(cx0, elbow_y - h), (cx0 + h * 1.4, elbow_y - h * 2.4)],
                false,
            );
        }
        WeldBasicSymbol::BackingRun => {
            sheet.add_arc(
                "PV_WELD",
                cx0 + h * 0.9,
                elbow_y + h * 0.7,
                h * 0.7,
                0.0,
                2.0 * PI,
            );
        }
    }
    // 尾部注记（坡口角度 / 间隙 / 焊接方法代号）
    if let Some(note) = tail_note
        && !note.trim().is_empty()
    {
        sheet.add_text(
            "PV_WELD",
            base_end_x + h * 0.6,
            elbow_y - h * 0.9,
            h * 0.85,
            0.0,
            TextAlign::Left,
            note,
        );
    }
}

/// 绘制 GB/T 4458.1 剖切符号：两端粗短线 + 字母标注 + 视向箭头（如 `A-A`）
#[allow(clippy::too_many_arguments)]
pub fn draw_section_symbol(
    sheet: &mut DrawingSheet,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
    label: &str,
    text_h: f64,
) {
    // 剖切位置线（粗短画）
    sheet.add_line("PV_OUTLINE", x0, y0, x1, y1);
    // 两端部粗短线（垂直于剖切线）
    let dx = x1 - x0;
    let dy = y1 - y0;
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let ux = dx / len;
    let uy = dy / len;
    let px = -uy;
    let py = ux;
    let tick = text_h * 1.4;
    for (ex, ey) in [(x0, y0), (x1, y1)] {
        sheet.add_line(
            "PV_OUTLINE",
            ex - px * tick * 0.5,
            ey - py * tick * 0.5,
            ex + px * tick * 0.5,
            ey + py * tick * 0.5,
        );
    }
    // 剖视方向箭头（垂直剖切线指向观察侧）
    let mx = 0.5 * (x0 + x1);
    let my = 0.5 * (y0 + y1);
    let arr = text_h * 1.6;
    sheet.add_line("PV_OUTLINE", mx, my, mx + px * arr, my + py * arr);
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (mx + px * arr, my + py * arr),
            (
                mx + px * arr * 0.62 - ux * arr * 0.3,
                my + py * arr * 0.62 - uy * arr * 0.3,
            ),
            (
                mx + px * arr * 0.62 + ux * arr * 0.3,
                my + py * arr * 0.62 + uy * arr * 0.3,
            ),
        ],
        true,
    );
    // 两端字母标注（如 A-A）
    let lbl_off = text_h * 1.8;
    sheet.add_text(
        "PV_DIM",
        x0 - ux * lbl_off - px * lbl_off,
        y0 - uy * lbl_off - py * lbl_off,
        text_h,
        0.0,
        TextAlign::Center,
        label,
    );
    sheet.add_text(
        "PV_DIM",
        x1 + ux * lbl_off + px * lbl_off,
        y1 + uy * lbl_off + py * lbl_off,
        text_h,
        0.0,
        TextAlign::Center,
        label,
    );
}

/// 绘制 GB/T 131 表面粗糙度符号（√ 基本符号 + 可选 `Ra` 数值）
pub fn draw_roughness_symbol(sheet: &mut DrawingSheet, x: f64, y: f64, h: f64, ra: Option<&str>) {
    // 基本符号：两条成 60° 的线段（长边约为短边 2 倍）
    let x1 = x + h * 0.9;
    let x2 = x + h * 2.2;
    sheet.add_line("PV_DIM", x, y, x1, y - h * 1.2);
    sheet.add_line("PV_DIM", x1, y - h * 1.2, x2, y + h * 0.8);
    if let Some(v) = ra
        && !v.trim().is_empty()
    {
        sheet.add_text(
            "PV_DIM",
            x2 + h * 0.3,
            y + h * 0.2,
            h * 0.8,
            0.0,
            TextAlign::Left,
            v,
        );
    }
}

/// 绘制 GB/T 4458.3 标高符号：引出横线 + 45° 开口直角三角形（数值文本由调用方另行写出）
pub fn draw_elevation_symbol(sheet: &mut DrawingSheet, x: f64, y: f64, h: f64) {
    let x1 = x + h * 2.2;
    sheet.add_line("PV_DIM", x, y, x1, y);
    // 开口 45° 直角三角：斜边与竖边
    sheet.add_line("PV_DIM", x1, y, x1 - h, y - h);
    sheet.add_line("PV_DIM", x1, y, x1, y - h);
}

use std::f64::consts::PI;

#[cfg(test)]
mod tests {
    use super::*;

    /// 工程符号库全符号冒烟：全部绘制入口产出图元且几何自检零异常
    #[test]
    fn engineering_symbols_draw_clean_primitives() {
        let mut sheet = DrawingSheet::new(420.0, 297.0, 1.0);
        for basic in [
            WeldBasicSymbol::GrooveV,
            WeldBasicSymbol::GrooveDoubleV,
            WeldBasicSymbol::GrooveU,
            WeldBasicSymbol::GrooveJ,
            WeldBasicSymbol::Fillet,
            WeldBasicSymbol::GrooveBevel,
            WeldBasicSymbol::GrooveK,
            WeldBasicSymbol::BackingRun,
        ] {
            draw_weld_symbol(&mut sheet, 10.0, 10.0, 3.5, basic, Some("60° 2 GB/T 324"));
        }
        draw_section_symbol(&mut sheet, 40.0, 200.0, 220.0, 200.0, "A-A", 3.5);
        draw_roughness_symbol(&mut sheet, 60.0, 120.0, 3.5, Some("Ra3.2"));
        draw_roughness_symbol(&mut sheet, 90.0, 120.0, 3.5, None);
        draw_elevation_symbol(&mut sheet, 120.0, 160.0, 3.0);
        assert!(sheet.entity_count() > 40);
        let issues = sheet.validate_geometry();
        assert!(issues.is_empty(), "符号图元几何自检异常: {issues:?}");
    }
}
