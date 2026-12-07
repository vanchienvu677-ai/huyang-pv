//! 土建基础提资模块：地脚螺栓孔定位条件图（AC1009 DXF）与设备基础载荷参数表（CSV/Excel）
//!
//! 对标参考底模土建提资流程，直接从 3D 模型支座（裙座 / 卧式鞍座 / 支腿 / 耳座 / 支承式支座）与
//! `EvaluatedScene` 净重/操作重/充水重与质心自动生成：
//! - 2D 平面基础地脚螺栓孔定位图（区分鞍座固定端圆孔与滑动端长圆孔，长轴沿设备轴向）
//! - UTF-8 BOM 土建基础载荷参数表（Excel 直接打开无乱码）
//! - 双鞍座反力按真实重心力矩平衡求解（F1=W(x2−xg)/(x2−x1)、F2=W−F1），
//!   ≥3 座超静定时按均摊近似并如实标注口径；鞍座定位折算 3D 世界坐标（真实装配原点）

use crate::dto::{ExportReport, ExportStats};
use crate::dxf::r12_writer::write_r12_dxf;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::dxf::{DxfTextEncoding, atomic_write_bytes};
use crate::error::ExportError;
use pv_kernel::EvaluatedScene;
use pv_model::{AttachmentKind, LegType, MainComponentKind, NodeId, PvDocument};
use pv_standards::SaddleStandardRecord;
use pv_standards::{StandardsCatalog, find_anchor_bolt, find_bracket_support};
use serde::{Deserialize, Serialize};
use std::path::Path;

use super::foundation_report::{draw_foundation_load_note, put_text};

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

fn default_bolts_per_saddle() -> u32 {
    2
}

/// 解析 NB/T 47065.1-2018 螺栓规格字符串（如 `"M24"` → (2, "M24")，`"4-M36"` → (4, "M36")）
fn parse_saddle_bolt_spec(spec: &str) -> (u32, String) {
    let trimmed = spec.trim();
    if let Some((cnt_str, size)) = trimmed.split_once('-')
        && let Ok(cnt) = cnt_str.trim().parse::<u32>()
        && cnt >= 2
        && !size.trim().is_empty()
    {
        return (cnt, size.trim().to_string());
    }
    (2, trimmed.to_string())
}

/// 按型式、包角、DN 精确匹配已签核的 NB/T 47065.1-2018 鞍座记录。
fn lookup_saddle_standard(
    saddle_type: &str,
    wrap_angle_deg: f64,
    shell_dn_mm: f64,
) -> Option<&'static SaddleStandardRecord> {
    let (dn_target, wrap, typ) = (
        shell_dn_mm.round() as u32,
        if wrap_angle_deg >= 135.0 { 150 } else { 120 },
        saddle_type.trim(),
    );
    if !shell_dn_mm.is_finite() || shell_dn_mm <= 0.0 || typ.is_empty() {
        return None;
    }
    StandardsCatalog::find_saddle(typ, wrap, dn_target)
}

/// 单个鞍座基础定位记录。`width_mm`=底板长 b1、`base_length_mm`=底板宽 b2、
/// `bolt_spacing_l_mm`=螺栓孔距 L；`standard_dimensions_verified=false` 时全部
/// 地脚孔字段为表外待核定值（0 / 待核），条件图不输出其孔位。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaddleFoundationPoint {
    pub name: String,
    pub axial_x_mm: f64,
    pub width_mm: f64,
    pub base_length_mm: f64,
    pub bolt_spacing_l_mm: f64,
    pub is_sliding: bool,
    #[serde(default)]
    pub standard_dimensions_verified: bool,
    #[serde(default = "default_bolts_per_saddle")]
    pub bolts_per_saddle: u32,
    #[serde(default)]
    pub bolt_hole_dia_mm: f64,
    #[serde(default)]
    pub slot_length_mm: f64,
    #[serde(default)]
    pub bolt_size: String,
}

/// 单座鞍座反力（力矩平衡口径；≥3 座超静定时按均摊近似并标注 method）。
/// `axial_x_mm` 为世界系轴向定位，`operating_kn`/`hydro_test_kn` 为两工况反力。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaddleReactionLoad {
    pub saddle_name: String,
    pub axial_x_mm: f64,
    pub operating_kn: f64,
    pub hydro_test_kn: f64,
    #[serde(default)]
    pub method: String,
}

/// 统一地脚螺栓孔位（条件图绘制与定位校验共同消费的单一口径）：
/// `kind` 为 `F` 固定端圆孔 / `S` 滑动端长圆孔；(x,y) 为鞍座中心系孔心
/// （x 沿设备轴向）；`slot_len_mm` 为长圆孔长度 l，F 孔恒为 0。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AnchorBoltHole {
    pub kind: char,
    pub x_mm: f64,
    pub y_mm: f64,
    pub dia_mm: f64,
    pub slot_len_mm: f64,
}

/// 鞍座地脚螺栓孔位表（统一口径，2 孔 / 4 孔共用同一实现）：
/// 2 孔横向 `±L2/2`；4 孔轴向 `±0.45·(b1/2)`（合成定位值）× 横向 `±L2/2`；
/// 固定端 F 为圆孔，滑动端 S 为长圆孔且长轴沿设备轴向。未签核/表外时返回空。
#[must_use]
pub fn saddle_anchor_bolt_holes(s: &SaddleFoundationPoint) -> Vec<AnchorBoltHole> {
    if !s.standard_dimensions_verified || s.bolt_hole_dia_mm <= 0.0 {
        return Vec::new();
    }
    let hb = s.bolt_spacing_l_mm * 0.5;
    let four_bolts = s.bolts_per_saddle >= 4;
    let xs: &[f64] = if four_bolts {
        &[-s.width_mm * 0.225, s.width_mm * 0.225]
    } else {
        &[0.0]
    };
    let (kind, slot) = if s.is_sliding {
        ('S', s.slot_length_mm)
    } else {
        ('F', 0.0)
    };
    let mut holes = Vec::with_capacity(if four_bolts { 4 } else { 2 });
    for &x in xs {
        for &y in &[-hb, hb] {
            holes.push(AnchorBoltHole {
                kind,
                x_mm: x,
                y_mm: y,
                dia_mm: s.bolt_hole_dia_mm,
                slot_len_mm: slot,
            });
        }
    }
    holes
}

/// 鞍座反力（真实重心力矩平衡口径，双轨视图与基础提资共用）：
/// - 2 座：`F1 = W(x2−xg)/(x2−x1)`、`F2 = W − F1`（质心在跨外时如实输出负/超界反力）；
/// - ≥3 座：超静定，按均摊近似（调用方须标注「超静定近似，须土建复核」）；
/// - 1 座全额承载；跨度退化（|x2−x1| < 1mm）对半分摊。
#[must_use]
pub fn saddle_moment_reactions_kn(total_kn: f64, saddle_x_mm: &[f64], cg_x_mm: f64) -> Vec<f64> {
    match saddle_x_mm.len() {
        0 => Vec::new(),
        1 => vec![total_kn],
        2 => {
            let (x1, x2) = (saddle_x_mm[0], saddle_x_mm[1]);
            let span = x2 - x1;
            if span.abs() < 1.0 {
                return vec![total_kn * 0.5, total_kn * 0.5];
            }
            let f1 = total_kn * (x2 - cg_x_mm) / span;
            vec![f1, total_kn - f1]
        }
        n => vec![total_kn / f64::from(n as u32); n],
    }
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
    /// 螺栓中心圆直径 BCD（圆形支座）/ 基础环外径或支座外包径（mm）
    pub bcd_mm: f64,
    pub base_outer_dia_mm: f64,
    /// 卧式鞍座列表（按轴向坐标升序）与各座反力（与 `saddles` 同序，仅鞍座支承非空）
    pub saddles: Vec<SaddleFoundationPoint>,
    #[serde(default)]
    pub saddle_reactions: Vec<SaddleReactionLoad>,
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

/// 公共字段底盘（各支承分支以结构更新语法补齐差异字段）
fn base_summary(doc: &PvDocument, scene: &EvaluatedScene) -> FoundationLoadSummary {
    let kg_to_kn = |kg: f64| kg * GRAVITY_M_S2 / 1000.0;
    let s = &scene.summary;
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
        saddle_reactions: Vec::new(),
        dry_weight_kg: s.dry_weight_kg,
        operating_weight_kg: s.operating_weight_kg,
        hydro_test_weight_kg: s.hydro_test_weight_kg,
        dry_load_kn: kg_to_kn(s.dry_weight_kg),
        operating_load_kn: kg_to_kn(s.operating_weight_kg),
        hydro_test_load_kn: kg_to_kn(s.hydro_test_weight_kg),
        per_support_operating_kn: kg_to_kn(s.operating_weight_kg),
        per_support_hydro_kn: kg_to_kn(s.hydro_test_weight_kg),
        center_of_gravity_mm: s.cg_world_mm,
    }
}

/// 收集全部非运输鞍座的定位记录（链游标初值 + NB/T 47065.1-2018 标准表覆盖）与
/// 对应 3D 节点号（供世界坐标折算）。
fn collect_saddle_points(doc: &PvDocument) -> (Vec<SaddleFoundationPoint>, Vec<(NodeId, usize)>) {
    let mut saddles = Vec::new();
    let mut node_ids: Vec<(NodeId, usize)> = Vec::new();
    for ap in &doc.assemblies {
        let mut cursor_mm = 0.0_f64;
        for mc in &ap.main_chain {
            let parent_d = mc.kind.end_diameter_mm();
            for att in &mc.attachments {
                if let AttachmentKind::Saddle {
                    axial_offset_mm,
                    wrap_angle_deg,
                    width_mm,
                    spec,
                    ..
                } = &att.kind
                    && !spec.is_transport_saddle
                {
                    let mut pt = SaddleFoundationPoint {
                        name: att.name.clone(),
                        axial_x_mm: cursor_mm + *axial_offset_mm,
                        width_mm: (*width_mm).max(0.0),
                        base_length_mm: 0.0,
                        bolt_spacing_l_mm: 0.0,
                        is_sliding: spec.is_sliding,
                        standard_dimensions_verified: false,
                        bolts_per_saddle: 0,
                        bolt_hole_dia_mm: 0.0,
                        slot_length_mm: 0.0,
                        bolt_size: "待核".to_string(),
                    };
                    if let Some(rec) =
                        lookup_saddle_standard(&spec.saddle_type, *wrap_angle_deg, parent_d)
                    {
                        let (cnt, sz) = parse_saddle_bolt_spec(rec.bolt_spec);
                        pt.width_mm = rec.base_plate_len_b1;
                        pt.base_length_mm = rec.base_plate_width_b2;
                        pt.bolt_spacing_l_mm = rec.bolt_spacing_b;
                        pt.standard_dimensions_verified = true;
                        pt.bolts_per_saddle = cnt;
                        pt.bolt_hole_dia_mm = rec.bolt_hole_dia;
                        pt.slot_length_mm = rec.slot_length_l;
                        pt.bolt_size = sz;
                    }
                    node_ids.push((att.id, saddles.len()));
                    saddles.push(pt);
                }
            }
            cursor_mm += mc.kind.axial_advance_mm();
        }
    }
    (saddles, node_ids)
}

/// 从设备模型与 3D 评估场景提取土建基础载荷与地脚螺栓定位参数
#[must_use]
pub fn extract_foundation_load_summary(
    doc: &PvDocument,
    scene: &EvaluatedScene,
) -> FoundationLoadSummary {
    let oper_kn = scene.summary.operating_weight_kg * GRAVITY_M_S2 / 1000.0;
    let hydro_kn = scene.summary.hydro_test_weight_kg * GRAVITY_M_S2 / 1000.0;
    let cg = scene.summary.cg_world_mm;

    // 1. 优先识别塔器裙座
    let skirt = doc
        .assemblies
        .iter()
        .flat_map(|ap| ap.main_chain.iter())
        .find_map(|mc| match &mc.kind {
            MainComponentKind::Skirt {
                bottom_diameter_mm,
                base_ring_od_mm,
                anchor_bolt_count,
                anchor_bolt_size,
                anchor_bolt_circle_mm,
                ..
            } => {
                let size = anchor_bolt_size.trim().to_string();
                Some((
                    *bottom_diameter_mm,
                    *base_ring_od_mm,
                    *anchor_bolt_count,
                    size,
                    *anchor_bolt_circle_mm,
                ))
            }
            _ => None,
        });
    if let Some((bottom_dia, ring_od, bolt_cnt, bolt_size, bolt_circle)) = skirt {
        let bcd = if bolt_circle > 1.0 {
            bolt_circle
        } else {
            bottom_dia + 140.0
        };
        let br_od = if ring_od > 1.0 { ring_od } else { bcd + 120.0 };
        let size = if bolt_size.is_empty() {
            "M30"
        } else {
            bolt_size.as_str()
        };
        return FoundationLoadSummary {
            support_kind: FoundationSupportKind::Skirt,
            anchor_bolt_count: bolt_cnt.max(8),
            anchor_bolt_size: size.to_string(),
            bcd_mm: bcd,
            base_outer_dia_mm: br_od,
            per_support_operating_kn: oper_kn,
            per_support_hydro_kn: hydro_kn,
            ..base_summary(doc, scene)
        };
    }

    // 2. 识别卧式鞍式支座（排除临时运输鞍座；尺寸与地脚螺栓均查 NB/T 47065.1-2018 原表）
    let (mut saddles, saddle_node_ids) = collect_saddle_points(doc);
    if !saddles.is_empty() {
        // 鞍座定位折算真实装配原点：优先取 3D 场景部件包围盒中心（世界系），失败退回链游标
        for (node_id, idx) in &saddle_node_ids {
            if let Some(part) = scene.parts.iter().find(|p| p.node_id == *node_id) {
                let center_x = f64::from((part.aabb.min[0] + part.aabb.max[0]) * 0.5);
                if center_x.is_finite() && center_x.abs() > 1.0 {
                    saddles[*idx].axial_x_mm = center_x;
                }
            }
        }
        saddles.sort_by(|a, b| a.axial_x_mm.total_cmp(&b.axial_x_mm));
        // 若全部未显式指定滑动端，默认最后一个鞍座为滑动端（NB/T 47065.1 常规配置）
        if saddles.len() >= 2
            && saddles.iter().all(|s| !s.is_sliding)
            && let Some(last) = saddles.last_mut()
        {
            last.is_sliding = true;
        }
        let n_sup = saddles.len() as u32;
        let verified = saddles.iter().all(|s| s.standard_dimensions_verified);
        let bolt_size = saddles
            .first()
            .filter(|_| verified)
            .map_or_else(|| "待核".to_string(), |s| s.bolt_size.clone());
        // 反力：双鞍座按真实重心力矩平衡精确求解；≥3 座超静定按均摊近似并如实标注
        let xs: Vec<f64> = saddles.iter().map(|s| s.axial_x_mm).collect();
        let react = |total: f64| saddle_moment_reactions_kn(total, &xs, cg[0]);
        let (oper_react, hydro_react) = (react(oper_kn), react(hydro_kn));
        let method = if xs.len() == 2 {
            "力矩平衡"
        } else {
            "均摊(超静定近似)"
        };
        let saddle_reactions: Vec<SaddleReactionLoad> = saddles
            .iter()
            .enumerate()
            .map(|(i, s)| SaddleReactionLoad {
                saddle_name: s.name.clone(),
                axial_x_mm: s.axial_x_mm,
                operating_kn: oper_react[i],
                hydro_test_kn: hydro_react[i],
                method: method.to_string(),
            })
            .collect();
        return FoundationLoadSummary {
            support_kind: FoundationSupportKind::Saddle,
            support_count: n_sup,
            anchor_bolt_count: if verified {
                saddles.iter().map(|s| s.bolts_per_saddle).sum()
            } else {
                0
            },
            anchor_bolt_size: bolt_size,
            saddles,
            saddle_reactions,
            per_support_operating_kn: oper_kn / f64::from(n_sup),
            per_support_hydro_kn: hydro_kn / f64::from(n_sup),
            ..base_summary(doc, scene)
        };
    }

    // 3. 识别立式支腿 / 耳座 / 支承式支座（按 NB/T 47065.2~4-2018 标准表选型，超表标 TBD）
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            let shell_d = mc.kind.end_diameter_mm().max(600.0);
            for att in &mc.attachments {
                let bolt_txt =
                    |b: Option<&str>| b.map_or_else(|| "待核".to_string(), str::to_string);
                let matched = match &att.kind {
                    AttachmentKind::SupportLeg {
                        leg_type,
                        count,
                        section_size_mm,
                        ..
                    } => {
                        let n_sup = (*count).max(3);
                        let extra = doc.get_attachment_extra(att.id);
                        let is_pipe_leg = *leg_type == LegType::TypeB
                            || extra.std_model_code.starts_with('B')
                            || att.name.contains("B型")
                            || att.name.contains('Φ');
                        let grp = match (is_pipe_leg, leg_type) {
                            (true, _) | (_, LegType::TypeB) => "B",
                            (_, LegType::TypeA) => "A",
                            (_, LegType::TypeC) => "C",
                        };
                        let per = hydro_kn / f64::from(n_sup);
                        let bolt = StandardsCatalog::find_leg_support(grp, *section_size_mm)
                            .filter(|r| r.max_load_kn >= per)
                            .map(|r| r.anchor_bolt);
                        // NB/T 47065.2-2018 常规单根支腿底板设 1 颗地脚螺栓
                        Some((n_sup, n_sup, bolt_txt(bolt)))
                    }
                    AttachmentKind::SupportLug { count, .. } => {
                        let n_sup = (*count).max(2);
                        let bolt =
                            StandardsCatalog::find_ear_lug_support(hydro_kn / f64::from(n_sup))
                                .map(|r| r.anchor_bolt);
                        // NB/T 47065.3-2018 标准 A/B 型单副耳座设 1 颗地脚螺栓
                        Some((n_sup, n_sup, bolt_txt(bolt)))
                    }
                    AttachmentKind::BracketSupport { count, .. } => {
                        let n_sup = (*count).max(2);
                        let bolt = find_bracket_support("A", hydro_kn / f64::from(n_sup))
                            .map(|r| r.anchor_bolt);
                        // NB/T 47065.4-2018 支承式支座常规每副 2 颗地脚螺栓
                        Some((n_sup, n_sup * 2, bolt_txt(bolt)))
                    }
                    _ => None,
                };
                if let Some((n_sup, total_bolts, bolt_size)) = matched {
                    let bcd = shell_d + 160.0;
                    return FoundationLoadSummary {
                        support_kind: FoundationSupportKind::LegsOrLugs,
                        support_count: n_sup,
                        anchor_bolt_count: total_bolts,
                        anchor_bolt_size: bolt_size,
                        bcd_mm: bcd,
                        base_outer_dia_mm: bcd + 120.0,
                        per_support_operating_kn: oper_kn / f64::from(n_sup),
                        per_support_hydro_kn: hydro_kn / f64::from(n_sup),
                        ..base_summary(doc, scene)
                    };
                }
            }
        }
    }

    base_summary(doc, scene)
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
            let (x_lo, x_hi) = (cx - r_outer * 1.18, cx + r_outer * 1.18);
            let (y_lo, y_hi) = (cy - r_outer * 1.18, cy + r_outer * 1.18);
            sheet.add_line("PV_CENTER", x_lo, cy, x_hi, cy);
            sheet.add_line("PV_CENTER", cx, y_lo, cx, y_hi);

            let n = summary.anchor_bolt_count.max(4);
            // 优先查 GB/T 799-2020 地脚螺栓表取标准基础孔径
            let hole_r = find_anchor_bolt(&summary.anchor_bolt_size)
                .map_or(18.0_f64, |b| b.base_hole_dia_mm * 0.5);
            let start_ang = std::f64::consts::PI / f64::from(n);
            for idx in 0..n {
                let ang = start_ang + f64::from(idx) * (std::f64::consts::TAU / f64::from(n));
                let hx = cx + r_bcd * ang.cos();
                let hy = cy + r_bcd * ang.sin();
                sheet.add_circle("PV_OUTLINE", hx, hy, hole_r);
                sheet.add_line("PV_CENTER", hx - hole_r * 1.5, hy, hx + hole_r * 1.5, hy);
                sheet.add_line("PV_CENTER", hx, hy - hole_r * 1.5, hx, hy + hole_r * 1.5);
            }
            let dim_label = format!(
                "BCD Φ{:.0} ({n}-{})",
                summary.bcd_mm, summary.anchor_bolt_size
            );
            sheet.add_horizontal_dim(
                cx - r_bcd,
                cx + r_bcd,
                cy - r_outer,
                cy - r_outer - 180.0,
                text_h,
                dim_label,
            );
            let title = format!(
                "{} 土建基础地脚螺栓定位条件图 ({})",
                summary.equipment_tag,
                summary.support_kind.label()
            );
            put_text(
                &mut sheet,
                cx,
                cy + r_outer + 140.0,
                text_h * 1.2,
                TextAlign::Center,
                title,
            );
            draw_foundation_load_note(
                &mut sheet,
                &summary,
                cx + r_outer + 260.0,
                cy + r_outer * 0.6,
                text_h,
            );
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
                if sad.standard_dimensions_verified {
                    sheet.add_rect("PV_OUTLINE", cx - hw, -hl, sad.width_mm, sad.base_length_mm);
                }
                sheet.add_line("PV_CENTER", cx, -hl - 80.0, cx, hl + 80.0);
                // 地脚螺栓孔：统一消费孔位表（F 圆孔 / S 长圆孔长轴沿设备轴向）
                for h in saddle_anchor_bolt_holes(sad) {
                    let bx = cx + h.x_mm;
                    let ext = h.slot_len_mm.max(h.dia_mm) * 0.7;
                    if h.slot_len_mm > 0.0 {
                        let (w, hh) = (h.slot_len_mm, h.dia_mm);
                        sheet.add_rect("PV_OUTLINE", bx - w * 0.5, h.y_mm - hh * 0.5, w, hh);
                    } else {
                        sheet.add_circle("PV_OUTLINE", bx, h.y_mm, h.dia_mm * 0.5);
                    }
                    sheet.add_line("PV_CENTER", bx - ext, h.y_mm, bx + ext, h.y_mm);
                }
                let tag = if sad.is_sliding {
                    "滑动端"
                } else {
                    "固定端"
                };
                let pending = if sad.standard_dimensions_verified {
                    ""
                } else {
                    "，底板与地脚孔尺寸待原文签核"
                };
                let label = format!("{} ({tag}{pending})", sad.name);
                put_text(
                    &mut sheet,
                    cx,
                    hl + 95.0,
                    text_h * 0.9,
                    TextAlign::Center,
                    label,
                );
            }
            sheet.add_line("PV_CENTER", -250.0, 0.0, max_x + 250.0, 0.0);
            if summary.saddles.len() >= 2 {
                let span = (summary.saddles[summary.saddles.len() - 1].axial_x_mm - x0).abs();
                let dim = format!("鞍座中心距 {span:.0} mm");
                sheet.add_horizontal_dim(0.0, span, -max_half_y, -max_half_y - 200.0, text_h, dim);
            }
            let title = format!("{} 卧式鞍座地脚螺栓定位条件图", summary.equipment_tag);
            put_text(
                &mut sheet,
                max_x * 0.5,
                max_half_y + 220.0,
                text_h * 1.2,
                TextAlign::Center,
                title,
            );
            draw_foundation_load_note(
                &mut sheet,
                &summary,
                max_x + 300.0,
                max_half_y * 0.6,
                text_h,
            );
        }
        FoundationSupportKind::Unspecified => {
            let title = format!(
                "{} 土建基础载荷参考（尚未配置标准支座）",
                summary.equipment_tag
            );
            put_text(&mut sheet, 0.0, 200.0, text_h * 1.2, TextAlign::Left, title);
            draw_foundation_load_note(&mut sheet, &summary, 0.0, 80.0, text_h);
        }
    }

    Ok(sheet)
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
