//! 塔器裙座地脚螺栓座待签核尺寸表（M24 ~ M90，12 档）。
//!
//! 数据来自内部工程参考表，NB/T 47041-2014 第 6.8 节仅核对结构原则，不能据此作为官方尺寸。
//! 在原表来源与适用范围签核前，目录查询不返回这些记录。
//!
//! 符号勘误（对照 NB/T 47041-2014 7.1/图21）：d2 为垫板地脚螺栓孔径、d3 为
//! 盖板地脚螺栓孔径；基础环厚度 δb 在原文中按 7.13.1 式(86)/(87) 计算，本表
//! 16 mm 为内部参考值、待核（见 `SkirtChairDimRecord` 字段注释）。

use serde::{Deserialize, Serialize};

/// 单档地脚螺栓规格对应的裙座螺栓座推荐尺寸（mm）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SkirtChairDimRecord {
    /// 螺栓座规格代号（如 `"M36×4"`）
    pub bolt_spec: &'static str,
    /// 地脚螺栓公称直径 d（mm）
    pub bolt_dia_mm: u32,
    /// 筋板/螺栓座推荐高度 A（mm）
    pub height_a_mm: f64,
    /// 螺栓中心至基础环外缘距离 B（mm）
    pub outer_margin_b_mm: f64,
    /// 螺栓中心至裙座外壁距离 C（mm）
    pub inner_margin_c_mm: f64,
    /// 常规单座盖板切向宽度 D（mm）
    pub cap_width_d_mm: f64,
    /// 加宽/隔热型单座盖板切向宽度 (D)（mm）
    pub cap_width_wide_d_mm: f64,
    /// 两筋板内侧净距 L3（mm）
    pub rib_clear_span_l3_mm: f64,
    /// 推荐筋板厚度 δg（mm）
    pub rib_thickness_mm: f64,
    /// 推荐盖板厚度 δc（mm）
    pub cap_thickness_mm: f64,
    /// 推荐垫板厚度 δz（mm）
    pub pad_thickness_mm: f64,
    /// 垫板外宽 L1（mm）
    pub pad_width_l1_mm: f64,
    /// 垫板内宽 L5（mm）
    pub pad_inner_l5_mm: f64,
    /// 垫板槽口宽度 L4（mm）
    pub pad_slot_l4_mm: f64,
    /// 垫板地脚螺栓孔径 d2（mm；NB/T 47041-2014 7.1/图21，原"基础环螺栓孔径"命名有误）
    pub bolt_hole_d2_mm: f64,
    /// 盖板地脚螺栓孔径 d3（mm；NB/T 47041-2014 7.1/图21，原"垫圈外径"命名有误）
    pub washer_od_d3_mm: f64,
    /// 盖板螺栓孔径 d4（mm；内部参考表扩展档，NB/T 47041 图21 未列 d4 符号，待核）
    pub cap_hole_d4_mm: f64,
    /// 基础环参考厚度 δb（mm；内部参考表按 16 mm 统一硬编码，NB/T 47041 7.13.1
    /// 要求按式(86)/式(87) 计算确定——无筋板 δ_b=1.73·b·√(σ_bmax/[σ]_b)、
    /// 有筋板 δ_b=√(6M_s/[σ]_b)——本表数值待核，缺原文依据前禁编造各档差异化数值）
    pub base_ring_ref_thk_mm: f64,
}

/// 裙座螺栓座原文签核状态。
pub const SKIRT_CHAIR_TRANSCRIPTION_REVIEWED: bool = false;

/// 待签核裙座螺栓座参考记录（M24×3 ~ M90×6，12 档）。
pub(crate) const SKIRT_CHAIR_DIM_PENDING_SOURCE: &[SkirtChairDimRecord] = &[
    SkirtChairDimRecord {
        bolt_spec: "M24×3",
        bolt_dia_mm: 24,
        height_a_mm: 200.0,
        outer_margin_b_mm: 55.0,
        inner_margin_c_mm: 45.0,
        cap_width_d_mm: 160.0,
        cap_width_wide_d_mm: 190.0,
        rib_clear_span_l3_mm: 70.0,
        rib_thickness_mm: 12.0,
        cap_thickness_mm: 16.0,
        pad_thickness_mm: 12.0,
        pad_width_l1_mm: 130.0,
        pad_inner_l5_mm: 100.0,
        pad_slot_l4_mm: 50.0,
        bolt_hole_d2_mm: 27.0,
        washer_od_d3_mm: 40.0,
        cap_hole_d4_mm: 50.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M27×3",
        bolt_dia_mm: 27,
        height_a_mm: 200.0,
        outer_margin_b_mm: 60.0,
        inner_margin_c_mm: 50.0,
        cap_width_d_mm: 170.0,
        cap_width_wide_d_mm: 200.0,
        rib_clear_span_l3_mm: 75.0,
        rib_thickness_mm: 12.0,
        cap_thickness_mm: 18.0,
        pad_thickness_mm: 12.0,
        pad_width_l1_mm: 140.0,
        pad_inner_l5_mm: 110.0,
        pad_slot_l4_mm: 60.0,
        bolt_hole_d2_mm: 30.0,
        washer_od_d3_mm: 43.0,
        cap_hole_d4_mm: 50.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M30×3.5",
        bolt_dia_mm: 30,
        height_a_mm: 250.0,
        outer_margin_b_mm: 65.0,
        inner_margin_c_mm: 55.0,
        cap_width_d_mm: 180.0,
        cap_width_wide_d_mm: 210.0,
        rib_clear_span_l3_mm: 80.0,
        rib_thickness_mm: 14.0,
        cap_thickness_mm: 20.0,
        pad_thickness_mm: 14.0,
        pad_width_l1_mm: 150.0,
        pad_inner_l5_mm: 120.0,
        pad_slot_l4_mm: 70.0,
        bolt_hole_d2_mm: 33.0,
        washer_od_d3_mm: 45.0,
        cap_hole_d4_mm: 50.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M36×4",
        bolt_dia_mm: 36,
        height_a_mm: 250.0,
        outer_margin_b_mm: 70.0,
        inner_margin_c_mm: 60.0,
        cap_width_d_mm: 200.0,
        cap_width_wide_d_mm: 230.0,
        rib_clear_span_l3_mm: 85.0,
        rib_thickness_mm: 16.0,
        cap_thickness_mm: 22.0,
        pad_thickness_mm: 16.0,
        pad_width_l1_mm: 160.0,
        pad_inner_l5_mm: 130.0,
        pad_slot_l4_mm: 80.0,
        bolt_hole_d2_mm: 39.0,
        washer_od_d3_mm: 50.0,
        cap_hole_d4_mm: 50.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M42×4.5",
        bolt_dia_mm: 42,
        height_a_mm: 300.0,
        outer_margin_b_mm: 75.0,
        inner_margin_c_mm: 65.0,
        cap_width_d_mm: 210.0,
        cap_width_wide_d_mm: 240.0,
        rib_clear_span_l3_mm: 90.0,
        rib_thickness_mm: 18.0,
        cap_thickness_mm: 24.0,
        pad_thickness_mm: 18.0,
        pad_width_l1_mm: 170.0,
        pad_inner_l5_mm: 140.0,
        pad_slot_l4_mm: 90.0,
        bolt_hole_d2_mm: 45.0,
        washer_od_d3_mm: 60.0,
        cap_hole_d4_mm: 60.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M48×5",
        bolt_dia_mm: 48,
        height_a_mm: 300.0,
        outer_margin_b_mm: 80.0,
        inner_margin_c_mm: 70.0,
        cap_width_d_mm: 220.0,
        cap_width_wide_d_mm: 260.0,
        rib_clear_span_l3_mm: 100.0,
        rib_thickness_mm: 20.0,
        cap_thickness_mm: 26.0,
        pad_thickness_mm: 20.0,
        pad_width_l1_mm: 190.0,
        pad_inner_l5_mm: 150.0,
        pad_slot_l4_mm: 100.0,
        bolt_hole_d2_mm: 51.0,
        washer_od_d3_mm: 65.0,
        cap_hole_d4_mm: 70.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M56×5.5",
        bolt_dia_mm: 56,
        height_a_mm: 350.0,
        outer_margin_b_mm: 85.0,
        inner_margin_c_mm: 75.0,
        cap_width_d_mm: 240.0,
        cap_width_wide_d_mm: 280.0,
        rib_clear_span_l3_mm: 110.0,
        rib_thickness_mm: 22.0,
        cap_thickness_mm: 30.0,
        pad_thickness_mm: 22.0,
        pad_width_l1_mm: 210.0,
        pad_inner_l5_mm: 170.0,
        pad_slot_l4_mm: 110.0,
        bolt_hole_d2_mm: 59.0,
        washer_od_d3_mm: 75.0,
        cap_hole_d4_mm: 80.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M64×6",
        bolt_dia_mm: 64,
        height_a_mm: 350.0,
        outer_margin_b_mm: 90.0,
        inner_margin_c_mm: 80.0,
        cap_width_d_mm: 260.0,
        cap_width_wide_d_mm: 300.0,
        rib_clear_span_l3_mm: 120.0,
        rib_thickness_mm: 22.0,
        cap_thickness_mm: 32.0,
        pad_thickness_mm: 24.0,
        pad_width_l1_mm: 220.0,
        pad_inner_l5_mm: 180.0,
        pad_slot_l4_mm: 120.0,
        bolt_hole_d2_mm: 67.0,
        washer_od_d3_mm: 85.0,
        cap_hole_d4_mm: 90.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M72×6",
        bolt_dia_mm: 72,
        height_a_mm: 400.0,
        outer_margin_b_mm: 95.0,
        inner_margin_c_mm: 85.0,
        cap_width_d_mm: 280.0,
        cap_width_wide_d_mm: 320.0,
        rib_clear_span_l3_mm: 130.0,
        rib_thickness_mm: 24.0,
        cap_thickness_mm: 36.0,
        pad_thickness_mm: 26.0,
        pad_width_l1_mm: 240.0,
        pad_inner_l5_mm: 190.0,
        pad_slot_l4_mm: 130.0,
        bolt_hole_d2_mm: 75.0,
        washer_od_d3_mm: 95.0,
        cap_hole_d4_mm: 100.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M76×6",
        bolt_dia_mm: 76,
        height_a_mm: 400.0,
        outer_margin_b_mm: 100.0,
        inner_margin_c_mm: 90.0,
        cap_width_d_mm: 290.0,
        cap_width_wide_d_mm: 340.0,
        rib_clear_span_l3_mm: 135.0,
        rib_thickness_mm: 24.0,
        cap_thickness_mm: 40.0,
        pad_thickness_mm: 26.0,
        pad_width_l1_mm: 250.0,
        pad_inner_l5_mm: 200.0,
        pad_slot_l4_mm: 140.0,
        bolt_hole_d2_mm: 79.0,
        washer_od_d3_mm: 100.0,
        cap_hole_d4_mm: 110.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M80×6",
        bolt_dia_mm: 80,
        height_a_mm: 450.0,
        outer_margin_b_mm: 105.0,
        inner_margin_c_mm: 95.0,
        cap_width_d_mm: 310.0,
        cap_width_wide_d_mm: 360.0,
        rib_clear_span_l3_mm: 140.0,
        rib_thickness_mm: 26.0,
        cap_thickness_mm: 40.0,
        pad_thickness_mm: 28.0,
        pad_width_l1_mm: 270.0,
        pad_inner_l5_mm: 220.0,
        pad_slot_l4_mm: 150.0,
        bolt_hole_d2_mm: 83.0,
        washer_od_d3_mm: 110.0,
        cap_hole_d4_mm: 120.0,
        base_ring_ref_thk_mm: 16.0,
    },
    SkirtChairDimRecord {
        bolt_spec: "M90×6",
        bolt_dia_mm: 90,
        height_a_mm: 450.0,
        outer_margin_b_mm: 115.0,
        inner_margin_c_mm: 105.0,
        cap_width_d_mm: 330.0,
        cap_width_wide_d_mm: 380.0,
        rib_clear_span_l3_mm: 150.0,
        rib_thickness_mm: 28.0,
        cap_thickness_mm: 46.0,
        pad_thickness_mm: 30.0,
        pad_width_l1_mm: 280.0,
        pad_inner_l5_mm: 230.0,
        pad_slot_l4_mm: 160.0,
        bolt_hole_d2_mm: 93.0,
        washer_od_d3_mm: 120.0,
        cap_hole_d4_mm: 130.0,
        base_ring_ref_thk_mm: 16.0,
    },
];

/// 按地脚螺栓规格字符串（如 `"M36"`、`"M36×4"`、`"4-M36"`、`"36"`）精确查询螺栓座工程推荐尺寸（表外返回 `None`）
///
/// 优先以 `M` 锚定直径数字——鞍座模块的螺栓字段使用 `"4-M36"` 等带数量前缀格式，
/// 直接从首个数字解析会错取数量（审计 P1 修正，2026-12-04）。
#[must_use]
pub fn find_skirt_chair_dim(bolt_spec: &str) -> Option<&'static SkirtChairDimRecord> {
    if !SKIRT_CHAIR_TRANSCRIPTION_REVIEWED {
        return None;
    }
    find_skirt_chair_dim_in_records(SKIRT_CHAIR_DIM_PENDING_SOURCE, bolt_spec)
}

pub(crate) fn find_skirt_chair_dim_in_records(
    records: &'static [SkirtChairDimRecord],
    bolt_spec: &str,
) -> Option<&'static SkirtChairDimRecord> {
    let trimmed = bolt_spec.trim();
    let digits: String = match trimmed.find(['M', 'm']) {
        // "4-M36" / "M36×4" → 从 M 后取数字
        Some(idx) => trimmed[idx + 'M'.len_utf8()..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect(),
        // 纯数字/前缀数字（"36"）→ 退回首段数字
        None => trimmed
            .chars()
            .skip_while(|c| !c.is_ascii_digit())
            .take_while(char::is_ascii_digit)
            .collect(),
    };
    let dia: u32 = digits.parse().ok()?;
    records.iter().find(|r| r.bolt_dia_mm == dia)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skirt_chair_dim_lookup_matches_qzlsz_table() -> Result<(), &'static str> {
        let m36 = find_skirt_chair_dim_in_records(SKIRT_CHAIR_DIM_PENDING_SOURCE, "M36")
            .ok_or("M36 should exist in pending-source reference data")?;
        assert_eq!(m36.rib_clear_span_l3_mm, 85.0);
        assert_eq!(m36.cap_width_d_mm, 200.0);
        assert_eq!(m36.pad_width_l1_mm, 160.0);

        let m48 = find_skirt_chair_dim_in_records(SKIRT_CHAIR_DIM_PENDING_SOURCE, "M48×5")
            .ok_or("M48×5 should exist in pending-source reference data")?;
        assert_eq!(m48.rib_clear_span_l3_mm, 100.0);
        assert_eq!(m48.height_a_mm, 300.0);

        assert!(find_skirt_chair_dim_in_records(SKIRT_CHAIR_DIM_PENDING_SOURCE, "M16").is_none());
        assert!(find_skirt_chair_dim("").is_none());
        assert!(find_skirt_chair_dim("M36").is_none());
        Ok(())
    }
}
