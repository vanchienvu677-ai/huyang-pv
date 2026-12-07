//! 土建基础载荷提资的文本产物：载荷参数表（UTF-8 BOM CSV）与条件图载荷备注栏。
//!
//! 反力、鞍座定位与总载均来自 [`super::foundation::FoundationLoadSummary`]，
//! 文本生成与 DXF 图元绘制解耦，便于双轨视图复用同一口径。

use super::foundation::{FoundationLoadSummary, extract_foundation_load_summary};
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_kernel::EvaluatedScene;
use pv_model::PvDocument;
use pv_model::policy::csv_escape;

/// 条件图文本便捷入口（层固定 `PV_TEXT`、旋转 0，收拢 9 参调用样板）
pub(super) fn put_text(
    sheet: &mut DrawingSheet,
    x: f64,
    y: f64,
    h: f64,
    align: TextAlign,
    s: impl Into<String>,
) {
    sheet.add_text("PV_TEXT", x, y, h, 0.0, align, s);
}

pub(super) fn draw_foundation_load_note(
    sheet: &mut DrawingSheet,
    s: &FoundationLoadSummary,
    x: f64,
    start_y: f64,
    text_h: f64,
) {
    let mut lines = vec![
        format!("土建基础载荷提资表 ({})", s.equipment_tag),
        format!("支承型式: {}", s.support_kind.label()),
        format!("地脚螺栓: {} × {}", s.anchor_bolt_count, s.anchor_bolt_size),
        format!(
            "设备净重: {:.1} kg ({:.2} kN)",
            s.dry_weight_kg, s.dry_load_kn
        ),
        format!(
            "操作总重: {:.1} kg ({:.2} kN, 单支座 {:.2} kN)",
            s.operating_weight_kg, s.operating_load_kn, s.per_support_operating_kn
        ),
        format!(
            "水压总重: {:.1} kg ({:.2} kN, 单支座 {:.2} kN)",
            s.hydro_test_weight_kg, s.hydro_test_load_kn, s.per_support_hydro_kn
        ),
    ];
    if !s.saddle_reactions.is_empty() {
        let sum = s
            .saddle_reactions
            .iter()
            .enumerate()
            .map(|(i, r)| format!("F{}={:.1}", i + 1, r.operating_kn))
            .collect::<Vec<_>>()
            .join(" / ");
        let method = s
            .saddle_reactions
            .first()
            .map_or("力矩平衡", |r| r.method.as_str());
        lines.push(format!("鞍座反力(kN): {sum}（{method}）"));
    }
    let step = text_h * 1.7;
    for (idx, line) in lines.iter().enumerate() {
        put_text(
            sheet,
            x,
            start_y - step * (idx as f64),
            text_h * 0.9,
            TextAlign::Left,
            line,
        );
    }
}

/// 生成土建基础载荷参数表（UTF-8 BOM CSV，全字段经 `csv_escape` 转义防列错位与公式注入）
#[must_use]
pub fn export_foundation_load_csv(doc: &PvDocument, scene: &EvaluatedScene) -> String {
    let s = extract_foundation_load_summary(doc, scene);
    let esc = |v: &str| csv_escape(v);
    let mut rows = vec![
        "项目,数值,单位,备注".to_string(),
        format!(
            "设备位号,{},-,{}",
            esc(&s.equipment_tag),
            esc(&s.equipment_name)
        ),
        format!(
            "支承型式,{},-,支座数 {}",
            esc(s.support_kind.label()),
            s.support_count
        ),
        format!(
            "地脚螺栓规格,{},个/组,总数 {} 根",
            esc(&s.anchor_bolt_size),
            s.anchor_bolt_count
        ),
    ];
    if s.bcd_mm > 1.0 {
        rows.push(format!(
            "螺栓中心圆直径 BCD,{:.1},mm,基础外包径 {:.1} mm",
            s.bcd_mm, s.base_outer_dia_mm
        ));
    }
    if s.saddles.len() >= 2 {
        let span = (s.saddles[s.saddles.len() - 1].axial_x_mm - s.saddles[0].axial_x_mm).abs();
        rows.push(format!(
            "鞍座中心距,{span:.1},mm,共 {} 副鞍座",
            s.saddles.len()
        ));
        for sad in &s.saddles {
            let note = if sad.standard_dimensions_verified {
                let end = if sad.is_sliding {
                    "滑动端(长圆孔)"
                } else {
                    "固定端(圆孔)"
                };
                format!(
                    "{end} | 底板 {:.0}×{:.0} | 孔距 {:.0} | {}-{}",
                    sad.base_length_mm,
                    sad.width_mm,
                    sad.bolt_spacing_l_mm,
                    sad.bolts_per_saddle,
                    sad.bolt_size
                )
            } else {
                "底板与地脚孔尺寸待原文签核".to_string()
            };
            rows.push(format!(
                "鞍座定位({}),{:.1},mm,{}",
                esc(&sad.name),
                sad.axial_x_mm,
                esc(&note)
            ));
        }
    }
    if let Some(method) = s.saddle_reactions.first().map(|r| r.method.as_str()) {
        let remark = if s.saddle_reactions.len() >= 3 {
            "≥3 座超静定按均摊近似，须土建复核"
        } else {
            "双鞍座按真实重心力矩平衡精确求解"
        };
        rows.push(format!("反力求解口径,{method},-,{remark}"));
        for (i, r) in s.saddle_reactions.iter().enumerate() {
            rows.push(format!(
                "鞍座反力{}({}),{:.2},kN,操作 {:.2} / 充水 {:.2}",
                i + 1,
                esc(&r.saddle_name),
                r.operating_kn,
                r.operating_kn,
                r.hydro_test_kn
            ));
        }
    }
    rows.push(format!(
        "设备净重,{:.1},kg,{:.2} kN",
        s.dry_weight_kg, s.dry_load_kn
    ));
    rows.push(format!(
        "正常操作总重,{:.1},kg,{:.2} kN (单支座 {:.2} kN)",
        s.operating_weight_kg, s.operating_load_kn, s.per_support_operating_kn
    ));
    rows.push(format!(
        "充水试验总重,{:.1},kg,{:.2} kN (单支座 {:.2} kN)",
        s.hydro_test_weight_kg, s.hydro_test_load_kn, s.per_support_hydro_kn
    ));
    let [cx, cy, cz] = s.center_of_gravity_mm;
    rows.push(format!(
        "整机质心坐标 CG,\"({cx:.1}, {cy:.1}, {cz:.1})\",mm,基准坐标系"
    ));
    let mut out = String::from("\u{FEFF}");
    out.push_str(&rows.join("\r\n"));
    out.push_str("\r\n");
    out
}
