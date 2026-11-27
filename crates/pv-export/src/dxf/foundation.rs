//! 土建基础提资模块：地脚螺栓孔定位条件图（AC1009 DXF）与设备基础载荷参数表（CSV/Excel）
//!
//! 对标 VCAD 土建提资流程，直接从 3D 模型支座（裙座 / 卧式鞍座 / 支腿 / 耳座 / 支承式支座）与
//! `EvaluatedScene` 净重/操作重/充水重与质心自动生成：
//! - 2D 平面基础地脚螺栓孔定位图（区分鞍座固定端圆孔与滑动端长圆孔）
//! - UTF-8 BOM 土建基础载荷参数表（Excel 直接打开无乱码）

use crate::dto::{ExportReport, ExportStats};
use crate::dxf::r12_writer::write_r12_dxf;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::dxf::{DxfTextEncoding, atomic_write_bytes};
use crate::error::ExportError;
use pv_kernel::EvaluatedScene;
use pv_model::{AttachmentKind, MainComponentKind, PvDocument};
use serde::{Deserialize, Serialize};
use std::path::Path;

const GRAVITY_M_S2: f64 = 9.80665;

/// 设备支承型式分类
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FoundationSupportKind {
    /// 塔器裙座（圆形基础环 + 均布地脚螺栓）
    Skirt,
    /// 卧式鞍式支座（固定端圆孔 + 滑动端长圆孔）
    Saddle,
    /// 立式支腿 / 耳座 / 支承式支座（圆周均布）
    LegsOrLugs,
    /// 未检测到标准支座（输出包络与整机载荷参考）
    Unspecified,
}

impl FoundationSupportKind {
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Skirt => "塔器裙座基础 (NB/T 47041)",
            Self::Saddle => "卧式鞍座基础 (NB/T 47065.1)",
            Self::LegsOrLugs => "立式支腿/耳座基础 (NB/T 47065.2~4)",
            Self::Unspecified => "未定义标准支座",
        }
    }
}

/// 单个鞍座基础定位记录
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaddleFoundationPoint {
    pub name: String,
    pub axial_x_mm: f64,
    pub width_mm: f64,
    pub base_length_mm: f64,
    pub bolt_spacing_l_mm: f64,
    pub is_sliding: bool,
}

/// 土建基础载荷与地脚螺栓定位汇总
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoundationLoadSummary {
    pub equipment_tag: String,
    pub equipment_name: String,
    pub support_kind: FoundationSupportKind,
    pub support_count: u32,
    pub anchor_bolt_count: u32,
    pub anchor_bolt_size: String,
    /// 圆形支座的螺栓中心圆直径 BCD（mm）
    pub bcd_mm: f64,
    /// 基础环外径或支座外包径（mm）
    pub base_outer_dia_mm: f64,
    /// 卧式鞍座列表（按轴向坐标升序）
    pub saddles: Vec<SaddleFoundationPoint>,
    pub dry_weight_kg: f64,
    pub operating_weight_kg: f64,
    pub hydro_test_weight_kg: f64,
    pub dry_load_kn: f64,
    pub operating_load_kn: f64,
    pub hydro_test_load_kn: f64,
    pub per_support_operating_kn: f64,
    pub per_support_hydro_kn: f64,
    pub center_of_gravity_mm: [f64; 3],
}

/// 从设备模型与 3D 评估场景提取土建基础载荷与地脚螺栓定位参数
#[must_use]
pub fn extract_foundation_load_summary(
    doc: &PvDocument,
    scene: &EvaluatedScene,
) -> FoundationLoadSummary {
    let dry_kg = scene.summary.dry_weight_kg;
    let oper_kg = scene.summary.operating_weight_kg;
    let hydro_kg = scene.summary.hydro_test_weight_kg;
    let dry_kn = dry_kg * GRAVITY_M_S2 / 1000.0;
    let oper_kn = oper_kg * GRAVITY_M_S2 / 1000.0;
    let hydro_kn = hydro_kg * GRAVITY_M_S2 / 1000.0;
    let cg = scene.summary.cg_world_mm;

    // 1. 优先识别塔器裙座
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            if let MainComponentKind::Skirt {
                bottom_diameter_mm,
                base_ring_od_mm,
                anchor_bolt_count,
                anchor_bolt_size,
                anchor_bolt_circle_mm,
                ..
            } = &mc.kind
            {
                let bcd = if *anchor_bolt_circle_mm > 1.0 {
                    *anchor_bolt_circle_mm
                } else {
                    bottom_diameter_mm + 140.0
                };
                let br_od = if *base_ring_od_mm > 1.0 {
                    *base_ring_od_mm
                } else {
                    bcd + 120.0
                };
                let n_bolts = (*anchor_bolt_count).max(8);
                return FoundationLoadSummary {
                    equipment_tag: doc.meta.equipment_tag.clone(),
                    equipment_name: doc.meta.equipment_name.clone(),
                    support_kind: FoundationSupportKind::Skirt,
                    support_count: 1,
                    anchor_bolt_count: n_bolts,
                    anchor_bolt_size: if anchor_bolt_size.trim().is_empty() {
                        "M30".to_string()
                    } else {
                        anchor_bolt_size.trim().to_string()
                    },
                    bcd_mm: bcd,
                    base_outer_dia_mm: br_od,
                    saddles: Vec::new(),
                    dry_weight_kg: dry_kg,
                    operating_weight_kg: oper_kg,
                    hydro_test_weight_kg: hydro_kg,
                    dry_load_kn: dry_kn,
                    operating_load_kn: oper_kn,
                    hydro_test_load_kn: hydro_kn,
                    per_support_operating_kn: oper_kn,
                    per_support_hydro_kn: hydro_kn,
                    center_of_gravity_mm: cg,
                };
            }
        }
    }

    // 2. 识别卧式鞍式支座（排除临时运输鞍座）
    let mut saddles = Vec::new();
    let mut max_saddle_shell_d = 0.0_f64;
    for ap in &doc.assemblies {
        let mut cursor_mm = 0.0_f64;
        for mc in &ap.main_chain {
            let parent_d = mc.kind.end_diameter_mm().max(600.0);
            for att in &mc.attachments {
                if let AttachmentKind::Saddle {
                    axial_offset_mm,
                    width_mm,
                    spec,
                    ..
                } = &att.kind
                    && !spec.is_transport_saddle
                {
                    max_saddle_shell_d = max_saddle_shell_d.max(parent_d);
                    let base_len = (parent_d * 0.85).max(400.0);
                    let bolt_span = (base_len - 120.0).max(240.0);
                    saddles.push(SaddleFoundationPoint {
                        name: att.name.clone(),
                        axial_x_mm: cursor_mm + *axial_offset_mm,
                        width_mm: (*width_mm).max(160.0),
                        base_length_mm: base_len,
                        bolt_spacing_l_mm: bolt_span,
                        is_sliding: spec.is_sliding,
                    });
                }
            }
            cursor_mm += mc.kind.axial_advance_mm();
        }
    }
    let saddle_bolt_size = if max_saddle_shell_d >= 2600.0 {
        "M36".to_string()
    } else if max_saddle_shell_d >= 1600.0 {
        "M30".to_string()
    } else if max_saddle_shell_d >= 900.0 {
        "M24".to_string()
    } else {
        "M20".to_string()
    };
    if !saddles.is_empty() {
        saddles.sort_by(|a, b| a.axial_x_mm.total_cmp(&b.axial_x_mm));
        // 若全部未显式指定滑动端，默认最后一个鞍座为滑动端（NB/T 47065.1 常规配置）
        if saddles.len() >= 2 && saddles.iter().all(|s| !s.is_sliding)
            && let Some(last) = saddles.last_mut()
        {
            last.is_sliding = true;
        }
        let n_sup = saddles.len() as u32;
        return FoundationLoadSummary {
            equipment_tag: doc.meta.equipment_tag.clone(),
            equipment_name: doc.meta.equipment_name.clone(),
            support_kind: FoundationSupportKind::Saddle,
            support_count: n_sup,
            anchor_bolt_count: n_sup * 4,
            anchor_bolt_size: saddle_bolt_size,
            bcd_mm: 0.0,
            base_outer_dia_mm: 0.0,
            saddles,
            dry_weight_kg: dry_kg,
            operating_weight_kg: oper_kg,
            hydro_test_weight_kg: hydro_kg,
            dry_load_kn: dry_kn,
            operating_load_kn: oper_kn,
            hydro_test_load_kn: hydro_kn,
            per_support_operating_kn: oper_kn / f64::from(n_sup),
            per_support_hydro_kn: hydro_kn / f64::from(n_sup),
            center_of_gravity_mm: cg,
        };
    }

    // 3. 识别立式支腿 / 耳座 / 支承式支座
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            let shell_d = mc.kind.end_diameter_mm().max(600.0);
            for att in &mc.attachments {
                match &att.kind {
                    AttachmentKind::SupportLeg { count, .. }
                    | AttachmentKind::SupportLug { count, .. }
                    | AttachmentKind::BracketSupport { count, .. } => {
                        let n_sup = (*count).max(3);
                        let bcd = shell_d + 160.0;
                        return FoundationLoadSummary {
                            equipment_tag: doc.meta.equipment_tag.clone(),
                            equipment_name: doc.meta.equipment_name.clone(),
                            support_kind: FoundationSupportKind::LegsOrLugs,
                            support_count: n_sup,
                            anchor_bolt_count: n_sup * 2,
                            anchor_bolt_size: "M20".to_string(),
                            bcd_mm: bcd,
                            base_outer_dia_mm: bcd + 120.0,
                            saddles: Vec::new(),
                            dry_weight_kg: dry_kg,
                            operating_weight_kg: oper_kg,
                            hydro_test_weight_kg: hydro_kg,
                            dry_load_kn: dry_kn,
                            operating_load_kn: oper_kn,
                            hydro_test_load_kn: hydro_kn,
                            per_support_operating_kn: oper_kn / f64::from(n_sup),
                            per_support_hydro_kn: hydro_kn / f64::from(n_sup),
                            center_of_gravity_mm: cg,
                        };
                    }
                    _ => {}
                }
            }
        }
    }

    FoundationLoadSummary {
        equipment_tag: doc.meta.equipment_tag.clone(),
        equipment_name: doc.meta.equipment_name.clone(),
        support_kind: FoundationSupportKind::Unspecified,
        support_count: 1,
        anchor_bolt_count: 0,
        anchor_bolt_size: "-".to_string(),
        bcd_mm: 0.0,
        base_outer_dia_mm: 0.0,
        saddles: Vec::new(),
        dry_weight_kg: dry_kg,
        operating_weight_kg: oper_kg,
        hydro_test_weight_kg: hydro_kg,
        dry_load_kn: dry_kn,
        operating_load_kn: oper_kn,
        hydro_test_load_kn: hydro_kn,
        per_support_operating_kn: oper_kn,
        per_support_hydro_kn: hydro_kn,
        center_of_gravity_mm: cg,
    }
}

/// 生成土建基础载荷参数表（UTF-8 BOM CSV，可直接用 Excel 打开）
#[must_use]
pub fn export_foundation_load_csv(doc: &PvDocument, scene: &EvaluatedScene) -> String {
    let s = extract_foundation_load_summary(doc, scene);
    let mut out = String::from("\u{FEFF}项目,数值,单位,备注\r\n");
    out.push_str(&format!("设备位号,{},-,{}\r\n", s.equipment_tag, s.equipment_name));
    out.push_str(&format!("支承型式,{},-,支座数 {}\r\n", s.support_kind.label(), s.support_count));
    out.push_str(&format!(
        "地脚螺栓规格,{},个/组,总数 {} 根\r\n",
        s.anchor_bolt_size, s.anchor_bolt_count
    ));
    if s.bcd_mm > 1.0 {
        out.push_str(&format!(
            "螺栓中心圆直径 BCD,{:.1},mm,基础外包径 {:.1} mm\r\n",
            s.bcd_mm, s.base_outer_dia_mm
        ));
    }
    if s.saddles.len() >= 2 {
        let span = (s.saddles[s.saddles.len() - 1].axial_x_mm - s.saddles[0].axial_x_mm).abs();
        out.push_str(&format!("鞍座中心距,{span:.1},mm,共 {} 副鞍座\r\n", s.saddles.len()));
        for sad in &s.saddles {
            out.push_str(&format!(
                "鞍座定位({}),{:.1},mm,{} | 底板 {:.0}×{:.0} | 孔距 {:.0}\r\n",
                sad.name,
                sad.axial_x_mm,
                if sad.is_sliding { "滑动端(长圆孔)" } else { "固定端(圆孔)" },
                sad.base_length_mm,
                sad.width_mm,
                sad.bolt_spacing_l_mm
            ));
        }
    }
    out.push_str(&format!("设备净重,{:.1},kg,{:.2} kN\r\n", s.dry_weight_kg, s.dry_load_kn));
    out.push_str(&format!(
        "正常操作总重,{:.1},kg,{:.2} kN (单支座 {:.2} kN)\r\n",
        s.operating_weight_kg, s.operating_load_kn, s.per_support_operating_kn
    ));
    out.push_str(&format!(
        "充水试验总重,{:.1},kg,{:.2} kN (单支座 {:.2} kN)\r\n",
        s.hydro_test_weight_kg, s.hydro_test_load_kn, s.per_support_hydro_kn
    ));
    out.push_str(&format!(
        "整机质心坐标 CG,\"({:.1}, {:.1}, {:.1})\",mm,基准坐标系\r\n",
        s.center_of_gravity_mm[0], s.center_of_gravity_mm[1], s.center_of_gravity_mm[2]
    ));
    out
}

/// 构建 1:1 比例地脚螺栓孔定位条件图 `DrawingSheet`
pub fn build_foundation_layout_sheet(
    doc: &PvDocument,
    scene: &EvaluatedScene,
) -> Result<DrawingSheet, ExportError> {
    if doc.assemblies.is_empty() {
        return Err(ExportError::EmptyScene(
            "当前文档无任何装配点，无法生成基础条件图".to_string(),
        ));
    }
    let summary = extract_foundation_load_summary(doc, scene);
    let mut sheet = DrawingSheet::new(420.0, 297.0, 20.0);
    // GB 工程图打印字高 ≥3.5mm；1:20 出图时模型空间字高须 ≥70mm（原 45mm → 2.25mm 不合格）
    let text_h = 3.5_f64 * sheet.scale;

    match summary.support_kind {
        FoundationSupportKind::Skirt | FoundationSupportKind::LegsOrLugs => {
            let r_outer = (summary.base_outer_dia_mm * 0.5).max(400.0);
            let r_bcd = (summary.bcd_mm * 0.5).max(320.0);
            let r_inner = (r_bcd - 120.0).max(160.0);
            let cx = 0.0_f64;
            let cy = 0.0_f64;

            sheet.add_circle("PV_OUTLINE", cx, cy, r_outer);
            sheet.add_circle("PV_OUTLINE", cx, cy, r_inner);
            sheet.add_circle("PV_CENTER", cx, cy, r_bcd);
            sheet.add_line("PV_CENTER", cx - r_outer * 1.18, cy, cx + r_outer * 1.18, cy);
            sheet.add_line("PV_CENTER", cx, cy - r_outer * 1.18, cx, cy + r_outer * 1.18);

            let n = summary.anchor_bolt_count.max(4);
            let hole_r = 22.0_f64;
            let start_ang = std::f64::consts::PI / f64::from(n);
            for idx in 0..n {
                let ang = start_ang + f64::from(idx) * (std::f64::consts::TAU / f64::from(n));
                let hx = cx + r_bcd * ang.cos();
                let hy = cy + r_bcd * ang.sin();
                sheet.add_circle("PV_OUTLINE", hx, hy, hole_r);
                sheet.add_line("PV_CENTER", hx - hole_r * 1.5, hy, hx + hole_r * 1.5, hy);
                sheet.add_line("PV_CENTER", hx, hy - hole_r * 1.5, hx, hy + hole_r * 1.5);
            }
            sheet.add_horizontal_dim(
                cx - r_bcd,
                cx + r_bcd,
                cy - r_outer,
                cy - r_outer - 180.0,
                text_h,
                format!("BCD Φ{:.0} ({n}-{})", summary.bcd_mm, summary.anchor_bolt_size),
            );
            sheet.add_text(
                "PV_TEXT",
                cx,
                cy + r_outer + 140.0,
                text_h * 1.2,
                0.0,
                TextAlign::Center,
                format!(
                    "{} 土建基础地脚螺栓定位条件图 ({})",
                    summary.equipment_tag,
                    summary.support_kind.label()
                ),
            );
            draw_foundation_load_note(&mut sheet, &summary, cx + r_outer + 260.0, cy + r_outer * 0.6, text_h);
        }
        FoundationSupportKind::Saddle => {
            let x0 = summary.saddles.first().map_or(0.0, |s| s.axial_x_mm);
            let mut max_x = 0.0_f64;
            let mut max_half_y = 400.0_f64;
            for sad in &summary.saddles {
                let cx = sad.axial_x_mm - x0;
                let hw = sad.width_mm * 0.5;
                let hl = sad.base_length_mm * 0.5;
                max_x = max_x.max(cx + hw);
                max_half_y = max_half_y.max(hl);
                sheet.add_rect("PV_OUTLINE", cx - hw, -hl, sad.width_mm, sad.base_length_mm);
                sheet.add_line("PV_CENTER", cx, -hl - 80.0, cx, hl + 80.0);
                let hb = sad.bolt_spacing_l_mm * 0.5;
                for sy in [-hb, hb] {
                    if sad.is_sliding {
                        // 滑动端长圆孔示意
                        sheet.add_rect("PV_OUTLINE", cx - 35.0, sy - 16.0, 70.0, 32.0);
                    } else {
                        sheet.add_circle("PV_OUTLINE", cx, sy, 18.0);
                    }
                    sheet.add_line("PV_CENTER", cx - 50.0, sy, cx + 50.0, sy);
                }
                sheet.add_text(
                    "PV_TEXT",
                    cx,
                    hl + 95.0,
                    text_h * 0.9,
                    0.0,
                    TextAlign::Center,
                    format!(
                        "{} ({})",
                        sad.name,
                        if sad.is_sliding { "滑动端" } else { "固定端" }
                    ),
                );
            }
            sheet.add_line("PV_CENTER", -250.0, 0.0, max_x + 250.0, 0.0);
            if summary.saddles.len() >= 2 {
                let span = (summary.saddles[summary.saddles.len() - 1].axial_x_mm - x0).abs();
                sheet.add_horizontal_dim(
                    0.0,
                    span,
                    -max_half_y,
                    -max_half_y - 200.0,
                    text_h,
                    format!("鞍座中心距 {span:.0} mm"),
                );
            }
            sheet.add_text(
                "PV_TEXT",
                max_x * 0.5,
                max_half_y + 220.0,
                text_h * 1.2,
                0.0,
                TextAlign::Center,
                format!("{} 卧式鞍座地脚螺栓定位条件图", summary.equipment_tag),
            );
            draw_foundation_load_note(&mut sheet, &summary, max_x + 300.0, max_half_y * 0.6, text_h);
        }
        FoundationSupportKind::Unspecified => {
            sheet.add_text(
                "PV_TEXT",
                0.0,
                200.0,
                text_h * 1.2,
                0.0,
                TextAlign::Left,
                format!("{} 土建基础载荷参考（尚未配置标准支座）", summary.equipment_tag),
            );
            draw_foundation_load_note(&mut sheet, &summary, 0.0, 80.0, text_h);
        }
    }

    Ok(sheet)
}

fn draw_foundation_load_note(
    sheet: &mut DrawingSheet,
    s: &FoundationLoadSummary,
    x: f64,
    start_y: f64,
    text_h: f64,
) {
    let lines = [
        format!("土建基础载荷提资表 ({})", s.equipment_tag),
        format!("支承型式: {}", s.support_kind.label()),
        format!("地脚螺栓: {} × {}", s.anchor_bolt_count, s.anchor_bolt_size),
        format!("设备净重: {:.1} kg ({:.2} kN)", s.dry_weight_kg, s.dry_load_kn),
        format!(
            "操作总重: {:.1} kg ({:.2} kN, 单支座 {:.2} kN)",
            s.operating_weight_kg, s.operating_load_kn, s.per_support_operating_kn
        ),
        format!(
            "水压总重: {:.1} kg ({:.2} kN, 单支座 {:.2} kN)",
            s.hydro_test_weight_kg, s.hydro_test_load_kn, s.per_support_hydro_kn
        ),
    ];
    let step = text_h * 1.7;
    for (idx, line) in lines.iter().enumerate() {
        sheet.add_text(
            "PV_TEXT",
            x,
            start_y - step * (idx as f64),
            text_h * 0.9,
            0.0,
            TextAlign::Left,
            line,
        );
    }
}

/// 内存导出土建基础地脚螺栓定位条件图 AC1009 DXF
pub fn export_foundation_dxf_to_string(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    encoding: DxfTextEncoding,
) -> Result<(String, ExportReport), ExportError> {
    let sheet = build_foundation_layout_sheet(doc, scene)?;
    let entity_count = sheet.entities.len();
    let (content, warnings) = write_r12_dxf(&sheet, encoding);
    let report = ExportReport {
        format: "DXF AC1009 (R12) 土建基础条件图".to_string(),
        output_path: None,
        stats: ExportStats {
            byte_len: content.len(),
            entity_count,
            instanced_tube_count: 0,
            tube_prototype_count: 0,
        },
        warnings,
    };
    Ok((content, report))
}

/// 导出土建基础地脚螺栓定位条件图 AC1009 DXF 至文件
pub fn export_foundation_dxf_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    encoding: DxfTextEncoding,
) -> Result<ExportReport, ExportError> {
    let (content, mut report) = export_foundation_dxf_to_string(doc, scene, encoding)?;
    let path_ref = path.as_ref();
    if let Some(parent) = path_ref.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建导出目录失败: {e}")))?;
    }
    atomic_write_bytes(path_ref, content.as_bytes(), "写入基础条件图 DXF 文件失败")?;
    report.output_path = Some(path_ref.display().to_string());
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_kernel::evaluate_document;
    use pv_model::presets;

    #[test]
    fn foundation_export_handles_tower_skirt_and_exchanger_saddle() -> Result<(), ExportError> {
        // 1. 塔器裙座（Y101）
        let tower = presets::preset_y101_spray_tower();
        let tower_scene = evaluate_document(&tower);
        let t_sum = extract_foundation_load_summary(&tower, &tower_scene);
        assert_eq!(t_sum.support_kind, FoundationSupportKind::Skirt);
        assert!(t_sum.bcd_mm > 500.0);
        assert!(t_sum.hydro_test_load_kn >= t_sum.dry_load_kn);
        let (t_dxf, t_rep) =
            export_foundation_dxf_to_string(&tower, &tower_scene, DxfTextEncoding::Utf8)?;
        assert!(t_rep.stats.entity_count > 10);
        assert!(t_dxf.contains("AC1009"));
        assert!(t_dxf.contains("土建基础地脚螺栓定位条件图"));

        // 2. 卧式换热器鞍座（3E-128）
        let hx = presets::preset_3e_128_kettle_exchanger();
        let hx_scene = evaluate_document(&hx);
        let h_sum = extract_foundation_load_summary(&hx, &hx_scene);
        assert_eq!(h_sum.support_kind, FoundationSupportKind::Saddle);
        assert!(h_sum.saddles.len() >= 2);
        let (h_dxf, _) = export_foundation_dxf_to_string(&hx, &hx_scene, DxfTextEncoding::Utf8)?;
        assert!(h_dxf.contains("卧式鞍座地脚螺栓定位条件图"));
        let csv = export_foundation_load_csv(&hx, &hx_scene);
        assert!(csv.starts_with('\u{FEFF}'));
        assert!(csv.contains("鞍座中心距"));
        assert!(csv.contains("充水试验总重"));
        Ok(())
    }
}
