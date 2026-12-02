//! 严格 AutoCAD R12 (`$ACADVER = AC1009`) 组码写入器与合法性校验器
//!
//! 仅写出最通用稳定的四节（`HEADER`、`TABLES`、`BLOCKS`、`ENTITIES`）+ `EOF`，
//! 零 AcDb 复杂句柄风险，确保 AutoCAD / 中望 CAD / 浩辰 CAD / LibreCAD / FreeCAD 零报错秒开。

use crate::dxf::DxfTextEncoding;
use crate::dxf::layers::{STANDARD_LAYERS, STANDARD_LINETYPES, compute_ltscale};
use crate::dxf::sheet::{CadLayer, DrawingSheet, Entity2D, LayerId, TextAlign};
use std::fmt::Write as _;

/// 将 `DrawingSheet` 序列化为严格 AC1009 (AutoCAD R12) DXF 文本流
#[must_use]
pub fn write_r12_dxf(sheet: &DrawingSheet, encoding: DxfTextEncoding) -> (String, Vec<String>) {
    let mut out = String::with_capacity(sheet.entities.len() * 140 + 4096);
    let mut warnings = Vec::new();
    let mut ascii_fallback_count = 0_usize;
    let mut utf8_nonascii_count = 0_usize;

    let nonfinite_count = count_nonfinite_entities(sheet);
    if nonfinite_count > 0 {
        warnings.push(format!(
            "发现 {nonfinite_count} 处非有限坐标（NaN/Inf），已按 0.0 写出，相关图元可能错位"
        ));
    }
    let extra_geom_issues: Vec<String> = sheet
        .validate_geometry()
        .into_iter()
        .filter(|msg| nonfinite_count == 0 || !msg.contains("非有限坐标"))
        .collect();
    if let Some(first) = extra_geom_issues.first() {
        warnings.push(format!(
            "2D 图元几何自检发现 {} 处异常（首条：{first}）",
            extra_geom_issues.len()
        ));
    }

    // 1. HEADER SECTION
    pair(&mut out, 0, "SECTION");
    pair(&mut out, 2, "HEADER");
    pair(&mut out, 9, "$ACADVER");
    pair(&mut out, 1, "AC1009");
    pair(&mut out, 9, "$DWGCODEPAGE");
    // R12/AC1009 代码页枚举不存在 "UTF-8" 这个合法值：UTF-8 模式声明 ANSI_936（GBK）
    // 以保证 CAD 端正常解析中文大字体，实际文本仍为 UTF-8 字节，见 warnings 提示。
    pair(
        &mut out,
        3,
        match encoding {
            DxfTextEncoding::Utf8 => "ANSI_936",
            DxfTextEncoding::AutoCadUnicode => "ANSI_936",
            DxfTextEncoding::AsciiSafe => "ANSI_1252",
        },
    );
    pair(&mut out, 9, "$INSUNITS");
    pair_int(&mut out, 70, 4); // 4 = 毫米
    pair(&mut out, 9, "$LTSCALE");
    pair_f64(&mut out, 40, compute_ltscale(sheet.scale));
    if sheet.extents.is_valid() {
        pair(&mut out, 9, "$EXTMIN");
        pair_f64(&mut out, 10, sheet.extents.min_x);
        pair_f64(&mut out, 20, sheet.extents.min_y);
        pair_f64(&mut out, 30, 0.0);
        pair(&mut out, 9, "$EXTMAX");
        pair_f64(&mut out, 10, sheet.extents.max_x);
        pair_f64(&mut out, 20, sheet.extents.max_y);
        pair_f64(&mut out, 30, 0.0);
    }
    pair(&mut out, 0, "ENDSEC");

    // 2. TABLES SECTION (LTYPE + LAYER + STYLE)
    pair(&mut out, 0, "SECTION");
    pair(&mut out, 2, "TABLES");

    // 2.1 LTYPE 表
    pair(&mut out, 0, "TABLE");
    pair(&mut out, 2, "LTYPE");
    pair_int(&mut out, 70, STANDARD_LINETYPES.len() as i32);
    for lt in STANDARD_LINETYPES {
        pair(&mut out, 0, "LTYPE");
        pair(&mut out, 2, lt.name);
        pair_int(&mut out, 70, 0);
        pair(&mut out, 3, lt.description);
        pair_int(&mut out, 72, 65);
        pair_int(&mut out, 73, lt.dashes.len() as i32);
        pair_f64(&mut out, 40, lt.pattern_length);
        for &d in lt.dashes {
            pair_f64(&mut out, 49, d);
        }
    }
    pair(&mut out, 0, "ENDTAB");

    // 2.2 LAYER 表：内建 14 层 + 图纸驻留表全部自定义层（如经 issue_gate
    //     `intern_layer` 挂入的 PV_DRAFT 草稿层），保证 CAD 图层管理器零未定义图层告警
    let custom_layers: Vec<&str> = (0..sheet.layer_table.len())
        .filter_map(|i| {
            sheet
                .layer_table
                .get(LayerId(u16::try_from(i).unwrap_or(u16::MAX)))
        })
        .filter(|n| CadLayer::from_builtin_name(n).is_none())
        .collect();
    pair(&mut out, 0, "TABLE");
    pair(&mut out, 2, "LAYER");
    pair_int(
        &mut out,
        70,
        (STANDARD_LAYERS.len() + custom_layers.len()) as i32,
    );
    for layer in STANDARD_LAYERS {
        pair(&mut out, 0, "LAYER");
        pair(&mut out, 2, layer.name);
        pair_int(&mut out, 70, 0);
        pair_int(&mut out, 62, i32::from(layer.aci_color));
        pair(&mut out, 6, layer.linetype);
    }
    for name in &custom_layers {
        pair(&mut out, 0, "LAYER");
        pair(&mut out, 2, name);
        pair_int(&mut out, 70, 0);
        pair_int(&mut out, 62, 7); // ACI 白色
        pair(&mut out, 6, "CONTINUOUS");
    }
    pair(&mut out, 0, "ENDTAB");

    // 2.3 STYLE 表（PV_CN 国标大字体 + PV_HZTXT 机械工程字体样式，满足 SEC-02）
    pair(&mut out, 0, "TABLE");
    pair(&mut out, 2, "STYLE");
    pair_int(&mut out, 70, 2);
    pair(&mut out, 0, "STYLE");
    pair(&mut out, 2, "PV_CN");
    pair_int(&mut out, 70, 0);
    pair_f64(&mut out, 40, 0.0);
    pair_f64(&mut out, 41, 0.75);
    pair_f64(&mut out, 50, 0.0);
    pair_int(&mut out, 71, 0);
    pair_f64(&mut out, 42, 3.5);
    pair(&mut out, 3, "txt.shx");
    pair(&mut out, 4, "HZTXT.SHX");
    pair(&mut out, 0, "STYLE");
    pair(&mut out, 2, "PV_GB");
    pair_int(&mut out, 70, 0);
    pair_f64(&mut out, 40, 0.0);
    pair_f64(&mut out, 41, 0.75);
    pair_f64(&mut out, 50, 0.0);
    pair_int(&mut out, 71, 0);
    pair_f64(&mut out, 42, 3.5);
    pair(&mut out, 3, "gbenor.shx");
    pair(&mut out, 4, "gbcbig.shx");
    pair(&mut out, 0, "ENDTAB");

    pair(&mut out, 0, "ENDSEC");

    // 3. BLOCKS SECTION
    pair(&mut out, 0, "SECTION");
    pair(&mut out, 2, "BLOCKS");
    pair(&mut out, 0, "ENDSEC");

    // 4. ENTITIES SECTION
    pair(&mut out, 0, "SECTION");
    pair(&mut out, 2, "ENTITIES");

    for entity in &sheet.entities {
        match entity {
            Entity2D::Line {
                layer,
                x1,
                y1,
                x2,
                y2,
                ..
            } => {
                pair(&mut out, 0, "LINE");
                pair(&mut out, 8, layer);
                pair_f64(&mut out, 10, *x1);
                pair_f64(&mut out, 20, *y1);
                pair_f64(&mut out, 30, 0.0);
                pair_f64(&mut out, 11, *x2);
                pair_f64(&mut out, 21, *y2);
                pair_f64(&mut out, 31, 0.0);
            }
            Entity2D::Circle {
                layer,
                cx,
                cy,
                radius,
                ..
            } => {
                pair(&mut out, 0, "CIRCLE");
                pair(&mut out, 8, layer);
                pair_f64(&mut out, 10, *cx);
                pair_f64(&mut out, 20, *cy);
                pair_f64(&mut out, 30, 0.0);
                pair_f64(&mut out, 40, *radius);
            }
            Entity2D::Arc {
                layer,
                cx,
                cy,
                radius,
                start_angle_deg,
                end_angle_deg,
                ..
            } => {
                pair(&mut out, 0, "ARC");
                pair(&mut out, 8, layer);
                pair_f64(&mut out, 10, *cx);
                pair_f64(&mut out, 20, *cy);
                pair_f64(&mut out, 30, 0.0);
                pair_f64(&mut out, 40, *radius);
                pair_f64(&mut out, 50, *start_angle_deg);
                pair_f64(&mut out, 51, *end_angle_deg);
            }
            Entity2D::Polyline {
                layer,
                points,
                closed,
                ..
            } => {
                pair(&mut out, 0, "POLYLINE");
                pair(&mut out, 8, layer);
                pair_int(&mut out, 66, 1);
                pair_int(&mut out, 70, if *closed { 1 } else { 0 });
                for &(px, py) in points {
                    pair(&mut out, 0, "VERTEX");
                    pair(&mut out, 8, layer);
                    pair_f64(&mut out, 10, px);
                    pair_f64(&mut out, 20, py);
                    pair_f64(&mut out, 30, 0.0);
                }
                pair(&mut out, 0, "SEQEND");
                pair(&mut out, 8, layer);
            }
            Entity2D::Text {
                layer,
                x,
                y,
                height,
                rotation_deg,
                align,
                content,
                ..
            } => {
                let text = sanitize_dxf_text(
                    content,
                    encoding,
                    &mut ascii_fallback_count,
                    &mut utf8_nonascii_count,
                );
                pair(&mut out, 0, "TEXT");
                pair(&mut out, 8, layer);
                pair(&mut out, 7, "PV_CN");
                pair_f64(&mut out, 10, *x);
                pair_f64(&mut out, 20, *y);
                pair_f64(&mut out, 30, 0.0);
                pair_f64(&mut out, 40, *height);
                pair(&mut out, 1, &text);
                if rotation_deg.abs() > 1e-6 {
                    pair_f64(&mut out, 50, *rotation_deg);
                }
                match align {
                    TextAlign::Left => {}
                    TextAlign::Center => {
                        pair_int(&mut out, 72, 1);
                        pair_f64(&mut out, 11, *x);
                        pair_f64(&mut out, 21, *y);
                        pair_f64(&mut out, 31, 0.0);
                    }
                    TextAlign::Right => {
                        pair_int(&mut out, 72, 2);
                        pair_f64(&mut out, 11, *x);
                        pair_f64(&mut out, 21, *y);
                        pair_f64(&mut out, 31, 0.0);
                    }
                }
            }
        }
    }

    pair(&mut out, 0, "ENDSEC");
    pair(&mut out, 0, "EOF");

    if ascii_fallback_count > 0 {
        warnings.push(format!(
            "AsciiSafe 编码模式下已将 {ascii_fallback_count} 处非 ASCII 字符安全降级"
        ));
    }
    if utf8_nonascii_count > 0 {
        warnings.push(format!(
            "R12/AC1009 无合法 UTF-8 代码页声明：$DWGCODEPAGE 已按惯例写 ANSI_936（GBK），\
             但有 {utf8_nonascii_count} 处非 ASCII 文本以 UTF-8 字节原样写出，\
             旧版 CAD 按代码页解码可能乱码；建议改用 AutoCadUnicode 以获最佳兼容"
        ));
    }

    (out, warnings)
}

/// 统计实体中的非有限坐标（NaN/Inf）；`pair_f64` 会把它们静默写成 0.0，必须显式告警。
fn count_nonfinite_entities(sheet: &DrawingSheet) -> usize {
    let mut count = 0_usize;
    let mut check = |values: &[f64]| {
        if values.iter().any(|v| !v.is_finite()) {
            count += 1;
        }
    };
    for entity in &sheet.entities {
        match entity {
            Entity2D::Line { x1, y1, x2, y2, .. } => check(&[*x1, *y1, *x2, *y2]),
            Entity2D::Circle { cx, cy, radius, .. } => check(&[*cx, *cy, *radius]),
            Entity2D::Arc {
                cx,
                cy,
                radius,
                start_angle_deg,
                end_angle_deg,
                ..
            } => check(&[*cx, *cy, *radius, *start_angle_deg, *end_angle_deg]),
            Entity2D::Polyline { points, .. } => {
                for &(x, y) in points {
                    check(&[x, y]);
                }
            }
            Entity2D::Text {
                x,
                y,
                height,
                rotation_deg,
                ..
            } => check(&[*x, *y, *height, *rotation_deg]),
        }
    }
    count
}

fn sanitize_dxf_text(
    raw: &str,
    encoding: DxfTextEncoding,
    fallback_count: &mut usize,
    utf8_nonascii_count: &mut usize,
) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch == '\n' || ch == '\r' || ch == '\t' {
            out.push(' ');
            continue;
        }
        if ch.is_control() {
            continue;
        }
        match encoding {
            DxfTextEncoding::Utf8 => {
                if !ch.is_ascii() {
                    *utf8_nonascii_count += 1;
                }
                out.push(ch);
            }
            DxfTextEncoding::AutoCadUnicode => {
                if ch.is_ascii() {
                    out.push(ch);
                } else {
                    let cp = ch as u32;
                    if cp <= 0xFFFF {
                        let _ = write!(out, "\\U+{cp:04X}");
                    } else {
                        *fallback_count += 1;
                        out.push('?');
                    }
                }
            }
            DxfTextEncoding::AsciiSafe => {
                if ch.is_ascii() {
                    out.push(ch);
                } else {
                    *fallback_count += 1;
                    out.push('?');
                }
            }
        }
    }
    out
}

#[inline]
fn pair(out: &mut String, code: i32, value: &str) {
    let _ = writeln!(out, "{code:>3}\n{value}");
}

#[inline]
fn pair_int(out: &mut String, code: i32, value: i32) {
    let _ = writeln!(out, "{code:>3}\n{value}");
}

#[inline]
fn pair_f64(out: &mut String, code: i32, value: f64) {
    let clean = if value.is_finite() {
        if value.abs() < 1e-12 { 0.0 } else { value }
    } else {
        0.0
    };
    let _ = writeln!(out, "{code:>3}\n{clean:.4}");
}
