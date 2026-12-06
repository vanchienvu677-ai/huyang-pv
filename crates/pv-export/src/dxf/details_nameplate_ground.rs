//! 独立铭牌支架与独立静电接地板 DXF 节点详图（第 2C 批彻底拆分）
//!
//! 尺寸真值三端同源（3D / BOM / DXF）：优先读取文档中首个独立节点的实际字段，
//! 无独立节点时回退 `pv_model` 统一常量；彻底替换旧硬编码「110×50 δ=10 孔Φ12」口径
//! 与 3D φ11 双孔、BOM `钻2-φ11` 的打架。
//! 依据：SH/T 3097-2017 4.4.4 条（接地板截面与有效长度）、TSG 21-2016（铭牌及支架）。

use crate::dxf::sheet::{DrawingSheet, TextAlign};
use pv_model::{
    AttachmentKind, GROUND_LUG_BOLT_HOLE_DIA_MM, GROUND_LUG_BOLT_SPEC,
    GROUND_LUG_EFFECTIVE_LEN_INSULATED_MM, GROUND_LUG_PLATE_THICKNESS_MM,
    GROUND_LUG_PLATE_WIDTH_MM, NAMEPLATE_BRACKET_PLATE_HEIGHT_MM, NAMEPLATE_BRACKET_PLATE_WIDTH_MM,
    NAMEPLATE_BRACKET_WELD_CLEARANCE_MM, NAMEPLATE_PLATE_HEIGHT_MM, NAMEPLATE_PLATE_THICKNESS_MM,
    NAMEPLATE_PLATE_WIDTH_MM, PvDocument,
};

/// 静电接地板节点详图真值（独立节点字段优先，统一常量兜底）
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct GroundLugTruth {
    /// 板有效长度（保温型 110 / 无保温 60）
    pub effective_length_mm: f64,
    /// 板宽（默认 50）
    pub plate_width_mm: f64,
    /// 板厚（默认 10）
    pub plate_thickness_mm: f64,
    /// 接地螺栓规格（≥M10）
    pub bolt_spec: String,
}

/// 从文档收集首个独立静电接地板真值（迁移后正常链路必有独立节点）
#[must_use]
pub(crate) fn ground_lug_truth_from_doc(doc: &PvDocument) -> GroundLugTruth {
    let fallback = GroundLugTruth {
        effective_length_mm: GROUND_LUG_EFFECTIVE_LEN_INSULATED_MM,
        plate_width_mm: GROUND_LUG_PLATE_WIDTH_MM,
        plate_thickness_mm: GROUND_LUG_PLATE_THICKNESS_MM,
        bolt_spec: GROUND_LUG_BOLT_SPEC.to_string(),
    };
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if let AttachmentKind::GroundLug {
                    effective_length_mm,
                    plate_width_mm,
                    plate_thickness_mm,
                    bolt_spec,
                    ..
                } = &att.kind
                {
                    let mut truth = fallback;
                    truth.effective_length_mm = *effective_length_mm;
                    truth.plate_width_mm = *plate_width_mm;
                    truth.plate_thickness_mm = *plate_thickness_mm;
                    if !bolt_spec.trim().is_empty() {
                        truth.bolt_spec = bolt_spec.trim().to_string();
                    }
                    return truth;
                }
            }
        }
    }
    fallback
}

/// 铭牌支架节点详图真值（独立节点字段优先，统一常量兜底）
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NameplateBracketTruth {
    /// 支架立板宽（默认 200）
    pub plate_width_mm: f64,
    /// 支架立板高（默认 140）
    pub plate_height_mm: f64,
    /// 支架外伸总长（保温厚度 + 40 焊脚余量；显式值优先）
    pub standoff_mm: f64,
}

/// 从文档收集首个独立铭牌支架真值
#[must_use]
pub(crate) fn nameplate_bracket_truth_from_doc(doc: &PvDocument) -> NameplateBracketTruth {
    let fallback = NameplateBracketTruth {
        plate_width_mm: NAMEPLATE_BRACKET_PLATE_WIDTH_MM,
        plate_height_mm: NAMEPLATE_BRACKET_PLATE_HEIGHT_MM,
        standoff_mm: NAMEPLATE_BRACKET_WELD_CLEARANCE_MM,
    };
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if let AttachmentKind::NameplateBracket {
                    plate_width_mm,
                    plate_height_mm,
                    insulation_thickness_mm,
                    standoff_mm,
                    ..
                } = &att.kind
                {
                    let mut truth = fallback;
                    truth.plate_width_mm = *plate_width_mm;
                    truth.plate_height_mm = *plate_height_mm;
                    truth.standoff_mm = if *standoff_mm > 0.0 {
                        *standoff_mm
                    } else {
                        *insulation_thickness_mm + NAMEPLATE_BRACKET_WELD_CLEARANCE_MM
                    };
                    return truth;
                }
            }
        }
    }
    fallback
}

/// 铭牌族节点详图公共画框：详图卡原点、宽、缩放与字高（由 details.rs 网格排布传入）
pub(crate) struct NameplateDetailFrame {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) w: f64,
    pub(crate) scale: f64,
    pub(crate) text_h: f64,
}

/// 独立静电接地板节点详图：板轮廓 + 双孔 φ11 + 尺寸文本（统一真值）
pub(crate) fn draw_grounding_lug_detail(
    sheet: &mut DrawingSheet,
    fr: &NameplateDetailFrame,
    truth: &GroundLugTruth,
) {
    let NameplateDetailFrame {
        x,
        y,
        w,
        scale,
        text_h,
    } = *fr;
    let cx = x + w * 0.5;
    let lug_w = 24.0 * scale;
    let lug_h = 11.0 * scale;
    let lx = cx - lug_w * 0.5;
    let ly = y + 12.0 * scale;

    sheet.add_rect("PV_OUTLINE", lx, ly, lug_w, lug_h);
    // 双孔 φ11 沿板宽对称：孔心半距 = 板宽一半 − 孔半径 − 2.5 mm 孔边距（与 3D 同源派生）
    let hole_r = GROUND_LUG_BOLT_HOLE_DIA_MM * 0.5 * scale;
    let half_pitch = (lug_w * 0.5 - hole_r - 2.5 * scale).max(hole_r + 2.0 * scale);
    let hole_y = ly + lug_h * 0.5;
    for hole_x in [cx - half_pitch, cx + half_pitch] {
        sheet.add_circle("PV_OUTLINE", hole_x, hole_y, hole_r);
        sheet.add_line(
            "PV_CENTER",
            hole_x - 3.8 * scale,
            hole_y,
            hole_x + 3.8 * scale,
            hole_y,
        );
        sheet.add_line(
            "PV_CENTER",
            hole_x,
            hole_y - 3.8 * scale,
            hole_x,
            hole_y + 3.8 * scale,
        );
    }

    sheet.add_text(
        "PV_TEXT",
        cx,
        ly + lug_h + 2.5 * scale,
        text_h * 0.66,
        0.0,
        TextAlign::Center,
        format!(
            "{:.0}×{:.0} δ={:.0} 双孔 φ{:.0} ({})",
            truth.effective_length_mm,
            truth.plate_width_mm,
            truth.plate_thickness_mm,
            GROUND_LUG_BOLT_HOLE_DIA_MM,
            truth.bolt_spec
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.76,
        0.0,
        TextAlign::Center,
        "静电接地板节点详图(不按比例)",
    );
}

/// 独立铭牌支架节点详图：U 型折弯支架 + 挂装铭牌片（统一真值 180×168×δ1.5）
pub(crate) fn draw_nameplate_bracket_detail(
    sheet: &mut DrawingSheet,
    fr: &NameplateDetailFrame,
    truth: &NameplateBracketTruth,
) {
    let NameplateDetailFrame {
        x,
        y,
        w,
        scale,
        text_h,
    } = *fr;
    let cx = x + w * 0.5;
    // 支架立板主轮廓（示意比例，随真值微调宽高比）
    let st_w =
        20.0 * scale * (truth.plate_width_mm / NAMEPLATE_BRACKET_PLATE_WIDTH_MM).clamp(0.7, 1.3);
    let st_h =
        13.0 * scale * (truth.plate_height_mm / NAMEPLATE_BRACKET_PLATE_HEIGHT_MM).clamp(0.7, 1.3);
    let standoff_len = 8.0
        * scale
        * (truth.standoff_mm / (40.0 + NAMEPLATE_BRACKET_WELD_CLEARANCE_MM)).clamp(0.6, 1.5);
    let px = cx - standoff_len * 0.5 - st_w * 0.5;
    let py = y + 13.0 * scale;

    // U 型折弯支架：背板 + 上下折边示意
    sheet.add_rect("PV_OUTLINE", px, py, st_w, st_h);
    sheet.add_line(
        "PV_OUTLINE",
        px + standoff_len * 0.5,
        py,
        px + standoff_len * 0.5 + 4.0 * scale,
        py,
    );
    sheet.add_line(
        "PV_OUTLINE",
        px + standoff_len * 0.5,
        py + st_h,
        px + standoff_len * 0.5 + 4.0 * scale,
        py + st_h,
    );
    // 挂装铭牌片（虚线轮廓示意统一真值 180×168×δ1.5）
    let np_w = 16.0 * scale * (NAMEPLATE_PLATE_WIDTH_MM / 180.0);
    let np_h = 10.0 * scale * (NAMEPLATE_PLATE_HEIGHT_MM / 168.0);
    let nx = px + st_w + 3.0 * scale;
    let ny = py + (st_h - np_h) * 0.5;
    sheet.add_rect("PV_HIDDEN", nx, ny, np_w, np_h);
    // 焊脚示意（背板与壳壁连接角焊缝，闭合折线三角）
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![(px - 3.0 * scale, py), (px, py), (px, py - 3.0 * scale)],
        true,
    );
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (px - 3.0 * scale, py + st_h),
            (px, py + st_h),
            (px, py + st_h + 3.0 * scale),
        ],
        true,
    );

    sheet.add_text(
        "PV_TEXT",
        cx,
        py + st_h + 2.5 * scale,
        text_h * 0.66,
        0.0,
        TextAlign::Center,
        format!(
            "{:.0}×{:.0} 外伸{:.0}（铭牌片 {:.0}×{:.0}×δ{:.0}）",
            truth.plate_width_mm,
            truth.plate_height_mm,
            truth.standoff_mm,
            NAMEPLATE_PLATE_WIDTH_MM,
            NAMEPLATE_PLATE_HEIGHT_MM,
            NAMEPLATE_PLATE_THICKNESS_MM
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        y + 3.8 * scale,
        text_h * 0.76,
        0.0,
        TextAlign::Center,
        "铭牌支架节点详图(不按比例)",
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::{Attachment, AttachmentKind, MainComponent, MainComponentKind};

    /// 构造含一个筒节的最小空文档
    fn empty_doc() -> PvDocument {
        PvDocument {
            schema_version: 1,
            title: "详图真值测试.pvdoc".to_string(),
            dirty: false,
            work_mode: pv_model::WorkMode::Design,
            meta: pv_model::ProjectMeta::default(),
            lining: pv_model::LiningSpec::default(),
            assemblies: Vec::new(),
            notes: Vec::new(),
            checkpoints: Vec::new(),
            standard_snapshot: None,
            next_node_id: 100,
        }
    }

    #[test]
    fn truth_falls_back_to_unified_constants_without_independent_nodes() {
        let doc = empty_doc();
        let lug = ground_lug_truth_from_doc(&doc);
        assert_eq!(
            lug.effective_length_mm,
            GROUND_LUG_EFFECTIVE_LEN_INSULATED_MM
        );
        assert_eq!(lug.plate_width_mm, GROUND_LUG_PLATE_WIDTH_MM);
        assert_eq!(lug.plate_thickness_mm, GROUND_LUG_PLATE_THICKNESS_MM);
        assert_eq!(lug.bolt_spec, GROUND_LUG_BOLT_SPEC);
        let bracket = nameplate_bracket_truth_from_doc(&doc);
        assert_eq!(bracket.plate_width_mm, NAMEPLATE_BRACKET_PLATE_WIDTH_MM);
        assert_eq!(bracket.plate_height_mm, NAMEPLATE_BRACKET_PLATE_HEIGHT_MM);
        assert_eq!(bracket.standoff_mm, NAMEPLATE_BRACKET_WELD_CLEARANCE_MM);
    }

    #[test]
    fn truth_reads_first_independent_node_fields() {
        let mut doc = empty_doc();
        let mut mc = MainComponent {
            id: 10,
            name: "筒体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 3000.0,
                thickness_mm: 12.0,
                length_mm: 6000.0,
            },
            attachments: Vec::new(),
            visual: Default::default(),
            mfg: Default::default(),
        };
        mc.attachments.push(Attachment {
            id: doc.alloc_id(),
            name: "静电接地板".to_string(),
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: AttachmentKind::GroundLug {
                axial_offset_mm: 900.0,
                angle_deg: 120.0,
                count: 2,
                effective_length_mm: 110.0,
                plate_width_mm: 55.0,
                plate_thickness_mm: 12.0,
                bolt_spec: "M12×40".to_string(),
                insulation_thickness_mm: 60.0,
                axial_datum: Default::default(),
            },
            visual: Default::default(),
            mfg: Default::default(),
        });
        doc.assemblies.push(pv_model::AssemblyPoint {
            id: 1,
            name: "装配点1".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: pv_model::Orientation::Horizontal,
            custom_frame: None,
            main_chain: vec![mc],
        });
        let lug = ground_lug_truth_from_doc(&doc);
        assert_eq!(lug.plate_width_mm, 55.0);
        assert_eq!(lug.plate_thickness_mm, 12.0);
        assert_eq!(lug.bolt_spec, "M12×40");
    }
}
