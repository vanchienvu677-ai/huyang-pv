//! 国家标准 / 行业标准附件原表库
//!
//! 覆盖压力容器高频标准件：
//! - NB/T 47065.2-2018 容器支座 第2部分：腿式支座（A/B 型及重型槽钢规格）
//! - NB/T 47065.3-2018 容器支座 第3部分：耳式支座（A/B 型）
//! - HG/T 21574-2018 化工设备吊耳设计选用规范（SP / AX / TP）
//! - HG/T 21619~21620-1986 压力容器视镜（圆形带颈 / 长圆形）
//! - NB/T 47027-2012 压力容器法兰用等长双头螺柱与螺母长度系列
//! - GB/T 16749-2018 压力容器波形膨胀节系列参数
//! - HG/T 21618-1998 丝网除沫器标准系列

use serde::{Deserialize, Serialize};

/// NB/T 47065.2-2018 腿式支座标准记录（含 A/B/C 型及垫板、盖板、底板细部参数）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LegSupportRecord {
    pub standard: &'static str,
    /// 系列代号（如 "A1"~"A5"、"B1"~"B5"）
    pub model_code: &'static str,
    /// 结构型式（"A" 管式/轻型、"B" 角钢/混合、"C" 重型槽钢）
    pub series_group: &'static str,
    /// 单腿最大许用载荷 Q（kN）
    pub max_load_kn: f64,
    /// 型材主尺寸（钢管外径或槽钢高度 mm）
    pub section_size_mm: f64,
    /// 型材标准名称（如 "Φ114×6"、"槽钢 14a"）
    pub section_spec: &'static str,
    /// 默认基准高度 H（mm）
    pub default_height_mm: f64,
    /// 地脚螺栓规格
    pub anchor_bolt: &'static str,
    /// 单根支腿参考质量（kg，按基准高度）
    pub unit_weight_kg: f64,
}

/// NB/T 47065.2 腿式支座细部尺寸五元组：`(垫板厚δ2, (垫板宽Aφ, 垫板长Ax), (盖板边长l, 厚δc), (底板边长B, 厚δb), 螺栓孔db)`
pub type LegDetailPlateDims = (f64, (f64, f64), (f64, f64), (f64, f64), f64);

impl LegSupportRecord {
    /// 按 NB/T 47065.2-2018 官方原表返回对应支腿垫板、盖板、底板标准细部尺寸（mm）
    ///
    /// 返回 `(垫板推荐厚δ2, 垫板宽×长(Aφ1, Ax1), 盖板或孔距尺寸l×厚δc, 底板边长B×厚δb, 螺栓孔db)`。
    /// 优先查 `LEG_SUPPORT_DETAIL_STANDARDS`（表 2/表 3/表 4）；
    /// 注：NB/T 47065.2 中垫板厚 `δ2` 随设备壳体名义厚度选取，此处无壳体壁厚入参时按规格分级取推荐值；
    /// 对未列入 2018 版表的旧系列（如槽钢、Φ219、∠75），沿用规格级配兜底。
    #[must_use]
    pub fn detail_plate_dims(&self) -> LegDetailPlateDims {
        let s = self.section_size_mm;
        let pad_thk: f64 = if s <= 100.0 {
            6.0
        } else if s <= 140.0 {
            8.0
        } else if s <= 180.0 {
            10.0
        } else {
            12.0
        };
        let cap_thk = pad_thk + 2.0;

        let official_type = if self.section_spec.contains('Φ') {
            Some("B")
        } else if self.section_spec.contains('∠') || self.section_spec.contains("角钢") {
            Some("A")
        } else if self.section_spec.contains('H') {
            Some("C")
        } else {
            None
        };

        if let Some(t) = official_type {
            let matched = crate::support_details::LEG_SUPPORT_DETAIL_STANDARDS
                .iter()
                .filter(|r| r.official_type == t && (r.section_size_mm - s).abs() <= 1.0)
                .find(|r| r.max_load_kn >= self.max_load_kn)
                .or_else(|| {
                    crate::support_details::LEG_SUPPORT_DETAIL_STANDARDS
                        .iter()
                        .find(|r| r.official_type == t && (r.section_size_mm - s).abs() <= 1.0)
                });
            if let Some(d) = matched {
                return (
                    pad_thk,
                    (d.pad_width_mm, d.pad_length_mm),
                    (d.cap_or_bolt_offset_mm, cap_thk),
                    (d.base_plate_b_mm, d.base_plate_thk_mm),
                    d.bolt_hole_dia_mm,
                );
            }
        }

        let pad_w = (s + 80.0).ceil();
        let pad_h = (s + 140.0).ceil();
        let cap_len = (s + 30.0).ceil();
        let base_len = (s + 100.0).ceil();
        let base_thk = (pad_thk + 6.0_f64).clamp(12.0, 26.0);
        let bolt_hole = match self.anchor_bolt {
            "M16" => 20.0,
            "M20" => 24.0,
            "M24" => 28.0,
            "M27" => 32.0,
            _ => 36.0,
        };
        (
            pad_thk,
            (pad_w, pad_h),
            (cap_len, cap_thk),
            (base_len, base_thk),
            bolt_hole,
        )
    }
}

/// NB/T 47065.2-2018 腿式支座常用标准系列表
pub const LEG_SUPPORT_STANDARDS: &[LegSupportRecord] = &[
    LegSupportRecord {
        standard: "NB/T 47065.2-2018",
        model_code: "B1",
        series_group: "B",
        max_load_kn: 15.0,
        section_size_mm: 89.0,
        section_spec: "无缝钢管 Φ89×5",
        default_height_mm: 1000.0,
        anchor_bolt: "M16",
        unit_weight_kg: 16.5,
    },
    LegSupportRecord {
        standard: "NB/T 47065.2-2018",
        model_code: "B2",
        series_group: "B",
        max_load_kn: 25.0,
        section_size_mm: 114.0,
        section_spec: "无缝钢管 Φ114×6",
        default_height_mm: 1200.0,
        anchor_bolt: "M20",
        unit_weight_kg: 26.8,
    },
    LegSupportRecord {
        standard: "NB/T 47065.2-2018",
        model_code: "B3",
        series_group: "B",
        max_load_kn: 40.0,
        section_size_mm: 140.0,
        section_spec: "无缝钢管 Φ140×7",
        default_height_mm: 1200.0,
        anchor_bolt: "M24",
        unit_weight_kg: 38.4,
    },
    LegSupportRecord {
        standard: "NB/T 47065.2-2018",
        model_code: "B4",
        series_group: "B",
        max_load_kn: 60.0,
        section_size_mm: 168.0,
        section_spec: "无缝钢管 Φ168×8",
        default_height_mm: 1500.0,
        anchor_bolt: "M24",
        unit_weight_kg: 58.2,
    },
    LegSupportRecord {
        standard: "NB/T 47065.2-2018",
        model_code: "B5",
        series_group: "B",
        max_load_kn: 90.0,
        section_size_mm: 219.0,
        section_spec: "无缝钢管 Φ219×10",
        default_height_mm: 1800.0,
        anchor_bolt: "M30",
        unit_weight_kg: 96.5,
    },
    LegSupportRecord {
        standard: "NB/T 47065.2-2018",
        model_code: "A1",
        series_group: "C",
        max_load_kn: 20.0,
        section_size_mm: 100.0,
        section_spec: "热轧槽钢 [10",
        default_height_mm: 1000.0,
        anchor_bolt: "M20",
        unit_weight_kg: 21.0,
    },
    LegSupportRecord {
        standard: "NB/T 47065.2-2018",
        model_code: "A2",
        series_group: "C",
        max_load_kn: 35.0,
        section_size_mm: 126.0,
        section_spec: "热轧槽钢 [12.6",
        default_height_mm: 1200.0,
        anchor_bolt: "M24",
        unit_weight_kg: 31.6,
    },
    LegSupportRecord {
        standard: "NB/T 47065.2-2018",
        model_code: "A3",
        series_group: "C",
        max_load_kn: 50.0,
        section_size_mm: 140.0,
        section_spec: "热轧槽钢 [14a",
        default_height_mm: 1200.0,
        anchor_bolt: "M24",
        unit_weight_kg: 41.2,
    },
    LegSupportRecord {
        standard: "NB/T 47065.2-2018",
        model_code: "A4",
        series_group: "C",
        max_load_kn: 75.0,
        section_size_mm: 160.0,
        section_spec: "热轧槽钢 [16a",
        default_height_mm: 1500.0,
        anchor_bolt: "M27",
        unit_weight_kg: 59.8,
    },
    LegSupportRecord {
        standard: "NB/T 47065.2-2018",
        model_code: "A5",
        series_group: "C",
        max_load_kn: 110.0,
        section_size_mm: 200.0,
        section_spec: "热轧槽钢 [20a",
        default_height_mm: 1800.0,
        anchor_bolt: "M30",
        unit_weight_kg: 88.4,
    },
    LegSupportRecord {
        standard: "NB/T 47065.2-2018",
        model_code: "L1",
        series_group: "A",
        max_load_kn: 12.0,
        section_size_mm: 75.0,
        section_spec: "等边角钢 ∠75×7",
        default_height_mm: 900.0,
        anchor_bolt: "M16",
        unit_weight_kg: 13.8,
    },
    LegSupportRecord {
        standard: "NB/T 47065.2-2018",
        model_code: "L2",
        series_group: "A",
        max_load_kn: 22.0,
        section_size_mm: 90.0,
        section_spec: "等边角钢 ∠90×8",
        default_height_mm: 1100.0,
        anchor_bolt: "M20",
        unit_weight_kg: 21.4,
    },
    LegSupportRecord {
        standard: "NB/T 47065.2-2018",
        model_code: "L3",
        series_group: "A",
        max_load_kn: 35.0,
        section_size_mm: 110.0,
        section_spec: "等边角钢 ∠110×10",
        default_height_mm: 1200.0,
        anchor_bolt: "M24",
        unit_weight_kg: 33.6,
    },
];

/// NB/T 47065.3-2018 耳式支座标准记录
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EarLugSupportRecord {
    pub standard: &'static str,
    pub model_code: &'static str,
    pub max_load_kn: f64,
    pub base_width_mm: f64,
    pub base_length_mm: f64,
    pub height_mm: f64,
    pub anchor_bolt: &'static str,
    pub unit_weight_kg: f64,
}

impl EarLugSupportRecord {
    /// 返回 NB/T 47065.3-2018 耳式支座细部尺寸（系列描述、底板厚 δ1、筋板厚 δ2、垫板 宽b3×长l3×厚δ3、螺栓孔距或偏心）
    ///
    /// 优先按型号代号查 `NB/T 47065.3-2018` 表 2/表 3/表 4 官方原表；若为自定义型号则按底板尺寸分级兜底。
    #[must_use]
    pub fn detail_dims(&self) -> (&'static str, f64, f64, (f64, f64, f64), f64) {
        let series = if self.model_code.starts_with('A') {
            "A型无长筋板"
        } else if self.model_code.starts_with('C') {
            "C型重型双筋板"
        } else {
            "B型带垫板"
        };
        if let Some(d) = crate::support_details::find_ear_lug_detail_by_code(self.model_code) {
            let pitch = if d.bolt_pitch_c_mm > 0.0 {
                d.bolt_pitch_c_mm
            } else {
                d.bolt_offset_s1_mm
            };
            return (
                series,
                d.base_thk_d1_mm,
                d.rib_thk_d2_mm,
                (d.pad_b3_mm, d.pad_l3_mm, d.pad_thk_d3_mm),
                pitch,
            );
        }
        let t1 = (self.base_width_mm * 0.08).round().clamp(12.0, 28.0);
        let t2 = (self.base_width_mm * 0.05).round().clamp(8.0, 18.0);
        let pad_w = self.base_width_mm + 40.0;
        let pad_l = self.height_mm + 50.0;
        let pad_t = if self.model_code.starts_with('A') {
            0.0
        } else {
            t2
        };
        let pitch = (self.base_width_mm * 0.52).round();
        (series, t1, t2, (pad_w, pad_l, pad_t), pitch)
    }
}

/// NB/T 47065.3-2018 耳式支座（表 2/表 3/表 4：A1~A8 / B1~B8 / C1~C8 全系列 24 档，按 I 类材料 Q235B 允许载荷排序）
pub const EAR_LUG_SUPPORT_STANDARDS: &[EarLugSupportRecord] = &[
    // --- 表 2：A 型耳式支座（A1 ~ A8） ---
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "A1",
        max_load_kn: 12.0,
        base_width_mm: 100.0,
        base_length_mm: 60.0,
        height_mm: 125.0,
        anchor_bolt: "M20",
        unit_weight_kg: 1.7,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "A2",
        max_load_kn: 21.0,
        base_width_mm: 125.0,
        base_length_mm: 80.0,
        height_mm: 160.0,
        anchor_bolt: "M20",
        unit_weight_kg: 3.0,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "A3",
        max_load_kn: 37.0,
        base_width_mm: 160.0,
        base_length_mm: 105.0,
        height_mm: 200.0,
        anchor_bolt: "M24",
        unit_weight_kg: 6.0,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "A4",
        max_load_kn: 75.0,
        base_width_mm: 200.0,
        base_length_mm: 140.0,
        height_mm: 250.0,
        anchor_bolt: "M24",
        unit_weight_kg: 11.1,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "A5",
        max_load_kn: 95.0,
        base_width_mm: 250.0,
        base_length_mm: 180.0,
        height_mm: 320.0,
        anchor_bolt: "M24",
        unit_weight_kg: 21.6,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "A6",
        max_load_kn: 148.0,
        base_width_mm: 320.0,
        base_length_mm: 230.0,
        height_mm: 400.0,
        anchor_bolt: "M30",
        unit_weight_kg: 42.7,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "A7",
        max_load_kn: 173.0,
        base_width_mm: 375.0,
        base_length_mm: 280.0,
        height_mm: 480.0,
        anchor_bolt: "M30",
        unit_weight_kg: 69.8,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "A8",
        max_load_kn: 254.0,
        base_width_mm: 480.0,
        base_length_mm: 360.0,
        height_mm: 600.0,
        anchor_bolt: "M30",
        unit_weight_kg: 123.9,
    },
    // --- 表 3：B 型耳式支座（B1 ~ B8） ---
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "B1",
        max_load_kn: 12.0,
        base_width_mm: 100.0,
        base_length_mm: 60.0,
        height_mm: 125.0,
        anchor_bolt: "M20",
        unit_weight_kg: 2.5,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "B2",
        max_load_kn: 21.0,
        base_width_mm: 125.0,
        base_length_mm: 80.0,
        height_mm: 160.0,
        anchor_bolt: "M20",
        unit_weight_kg: 4.3,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "B3",
        max_load_kn: 37.0,
        base_width_mm: 160.0,
        base_length_mm: 105.0,
        height_mm: 200.0,
        anchor_bolt: "M24",
        unit_weight_kg: 8.3,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "B4",
        max_load_kn: 75.0,
        base_width_mm: 200.0,
        base_length_mm: 140.0,
        height_mm: 250.0,
        anchor_bolt: "M24",
        unit_weight_kg: 15.7,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "B5",
        max_load_kn: 95.0,
        base_width_mm: 250.0,
        base_length_mm: 180.0,
        height_mm: 320.0,
        anchor_bolt: "M24",
        unit_weight_kg: 28.7,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "B6",
        max_load_kn: 148.0,
        base_width_mm: 320.0,
        base_length_mm: 230.0,
        height_mm: 400.0,
        anchor_bolt: "M30",
        unit_weight_kg: 53.9,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "B7",
        max_load_kn: 186.0,
        base_width_mm: 375.0,
        base_length_mm: 280.0,
        height_mm: 480.0,
        anchor_bolt: "M30",
        unit_weight_kg: 85.2,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "B8",
        max_load_kn: 254.0,
        base_width_mm: 480.0,
        base_length_mm: 360.0,
        height_mm: 600.0,
        anchor_bolt: "M30",
        unit_weight_kg: 146.0,
    },
    // --- 表 4：C 型耳式支座（C1 ~ C8） ---
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "C1",
        max_load_kn: 28.0,
        base_width_mm: 130.0,
        base_length_mm: 80.0,
        height_mm: 200.0,
        anchor_bolt: "M20",
        unit_weight_kg: 6.2,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "C2",
        max_load_kn: 49.0,
        base_width_mm: 160.0,
        base_length_mm: 80.0,
        height_mm: 250.0,
        anchor_bolt: "M24",
        unit_weight_kg: 9.0,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "C3",
        max_load_kn: 65.0,
        base_width_mm: 200.0,
        base_length_mm: 105.0,
        height_mm: 300.0,
        anchor_bolt: "M24",
        unit_weight_kg: 16.1,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "C4",
        max_load_kn: 105.0,
        base_width_mm: 250.0,
        base_length_mm: 140.0,
        height_mm: 360.0,
        anchor_bolt: "M24",
        unit_weight_kg: 28.9,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "C5",
        max_load_kn: 158.0,
        base_width_mm: 300.0,
        base_length_mm: 180.0,
        height_mm: 430.0,
        anchor_bolt: "M24",
        unit_weight_kg: 47.8,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "C6",
        max_load_kn: 188.0,
        base_width_mm: 360.0,
        base_length_mm: 230.0,
        height_mm: 480.0,
        anchor_bolt: "M30",
        unit_weight_kg: 74.8,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "C7",
        max_load_kn: 268.0,
        base_width_mm: 440.0,
        base_length_mm: 280.0,
        height_mm: 540.0,
        anchor_bolt: "M30",
        unit_weight_kg: 114.6,
    },
    EarLugSupportRecord {
        standard: "NB/T 47065.3-2018",
        model_code: "C8",
        max_load_kn: 292.0,
        base_width_mm: 540.0,
        base_length_mm: 360.0,
        height_mm: 650.0,
        anchor_bolt: "M30",
        unit_weight_kg: 181.3,
    },
];

/// HG/T 21574-2018 化工设备吊耳标准记录
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LiftingLugRecord {
    pub standard: &'static str,
    /// 型式代号："SP"(侧壁板式)、"AX"(轴式)、"TP"(顶板式)、"HP"(卧式板式)、"AP"(尾部吊耳)
    pub lug_code: &'static str,
    /// 公称起重量（t）
    pub rated_load_ton: f64,
    /// 推荐外伸长或轴伸长（mm）
    pub projection_mm: f64,
    /// 吊耳板厚或轴径（mm）
    pub thickness_or_dia_mm: f64,
    /// 销孔直径（mm，轴耳为 0）
    pub pin_hole_dia_mm: f64,
    /// 单件理论质量（kg，含垫板）
    pub unit_weight_kg: f64,
}

/// HG/T 21574-2018 常用吊耳标准系列表
pub const LIFTING_LUG_STANDARDS: &[LiftingLugRecord] = &[
    // SP 侧壁板式吊耳（单只公称吊重 3t~200t，大吨位 75t~200t 与 SP_LUG_DETAIL_STANDARDS 同源对齐）
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "SP",
        rated_load_ton: 3.0,
        projection_mm: 140.0,
        thickness_or_dia_mm: 16.0,
        pin_hole_dia_mm: 32.0,
        unit_weight_kg: 6.4,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "SP",
        rated_load_ton: 5.0,
        projection_mm: 170.0,
        thickness_or_dia_mm: 20.0,
        pin_hole_dia_mm: 38.0,
        unit_weight_kg: 11.2,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "SP",
        rated_load_ton: 10.0,
        projection_mm: 210.0,
        thickness_or_dia_mm: 24.0,
        pin_hole_dia_mm: 52.0,
        unit_weight_kg: 21.5,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "SP",
        rated_load_ton: 15.0,
        projection_mm: 250.0,
        thickness_or_dia_mm: 30.0,
        pin_hole_dia_mm: 62.0,
        unit_weight_kg: 36.0,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "SP",
        rated_load_ton: 20.0,
        projection_mm: 290.0,
        thickness_or_dia_mm: 36.0,
        pin_hole_dia_mm: 72.0,
        unit_weight_kg: 52.8,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "SP",
        rated_load_ton: 30.0,
        projection_mm: 340.0,
        thickness_or_dia_mm: 42.0,
        pin_hole_dia_mm: 85.0,
        unit_weight_kg: 84.5,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "SP",
        rated_load_ton: 50.0,
        projection_mm: 410.0,
        thickness_or_dia_mm: 50.0,
        pin_hole_dia_mm: 105.0,
        unit_weight_kg: 146.0,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "SP",
        rated_load_ton: 75.0,
        projection_mm: 440.0,
        thickness_or_dia_mm: 60.0,
        pin_hole_dia_mm: 120.0,
        unit_weight_kg: 168.31,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "SP",
        rated_load_ton: 100.0,
        projection_mm: 500.0,
        thickness_or_dia_mm: 70.0,
        pin_hole_dia_mm: 140.0,
        unit_weight_kg: 229.78,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "SP",
        rated_load_ton: 150.0,
        projection_mm: 600.0,
        thickness_or_dia_mm: 95.0,
        pin_hole_dia_mm: 160.0,
        unit_weight_kg: 373.62,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "SP",
        rated_load_ton: 200.0,
        projection_mm: 700.0,
        thickness_or_dia_mm: 120.0,
        pin_hole_dia_mm: 180.0,
        unit_weight_kg: 596.06,
    },
    // AX 轴式吊耳（HG/T 21574-2018 表 10.0.2/10.0.4：AXA-1~AXC-12，10t~300t）
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AX",
        rated_load_ton: 10.0,
        projection_mm: 120.0,
        thickness_or_dia_mm: 159.0,
        pin_hole_dia_mm: 0.0,
        unit_weight_kg: 16.7,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AX",
        rated_load_ton: 12.5,
        projection_mm: 130.0,
        thickness_or_dia_mm: 194.0,
        pin_hole_dia_mm: 0.0,
        unit_weight_kg: 23.6,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AX",
        rated_load_ton: 17.5,
        projection_mm: 140.0,
        thickness_or_dia_mm: 219.0,
        pin_hole_dia_mm: 0.0,
        unit_weight_kg: 30.7,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AX",
        rated_load_ton: 30.0,
        projection_mm: 150.0,
        thickness_or_dia_mm: 273.0,
        pin_hole_dia_mm: 0.0,
        unit_weight_kg: 47.4,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AX",
        rated_load_ton: 45.0,
        projection_mm: 160.0,
        thickness_or_dia_mm: 325.0,
        pin_hole_dia_mm: 0.0,
        unit_weight_kg: 63.8,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AX",
        rated_load_ton: 60.0,
        projection_mm: 180.0,
        thickness_or_dia_mm: 377.0,
        pin_hole_dia_mm: 0.0,
        unit_weight_kg: 93.5,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AX",
        rated_load_ton: 75.0,
        projection_mm: 200.0,
        thickness_or_dia_mm: 426.0,
        pin_hole_dia_mm: 0.0,
        unit_weight_kg: 136.2,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AX",
        rated_load_ton: 85.0,
        projection_mm: 220.0,
        thickness_or_dia_mm: 480.0,
        pin_hole_dia_mm: 0.0,
        unit_weight_kg: 170.0,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AX",
        rated_load_ton: 130.0,
        projection_mm: 250.0,
        thickness_or_dia_mm: 630.0,
        pin_hole_dia_mm: 0.0,
        unit_weight_kg: 240.5,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AX",
        rated_load_ton: 160.0,
        projection_mm: 250.0,
        thickness_or_dia_mm: 720.0,
        pin_hole_dia_mm: 0.0,
        unit_weight_kg: 292.5,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AX",
        rated_load_ton: 260.0,
        projection_mm: 250.0,
        thickness_or_dia_mm: 832.0,
        pin_hole_dia_mm: 0.0,
        unit_weight_kg: 378.2,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AX",
        rated_load_ton: 300.0,
        projection_mm: 300.0,
        thickness_or_dia_mm: 948.0,
        pin_hole_dia_mm: 0.0,
        unit_weight_kg: 659.8,
    },
    // TP 顶板式吊耳（HG/T 21574-2018 表 7.0.2/7.0.5-1：TP-1~TP-7，1t~15t）
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "TP",
        rated_load_ton: 1.0,
        projection_mm: 80.0,
        thickness_or_dia_mm: 16.0,
        pin_hole_dia_mm: 50.0,
        unit_weight_kg: 1.7,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "TP",
        rated_load_ton: 3.5,
        projection_mm: 140.0,
        thickness_or_dia_mm: 18.0,
        pin_hole_dia_mm: 50.0,
        unit_weight_kg: 4.4,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "TP",
        rated_load_ton: 7.5,
        projection_mm: 140.0,
        thickness_or_dia_mm: 24.0,
        pin_hole_dia_mm: 80.0,
        unit_weight_kg: 8.4,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "TP",
        rated_load_ton: 10.0,
        projection_mm: 140.0,
        thickness_or_dia_mm: 32.0,
        pin_hole_dia_mm: 100.0,
        unit_weight_kg: 12.0,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "TP",
        rated_load_ton: 12.5,
        projection_mm: 140.0,
        thickness_or_dia_mm: 34.0,
        pin_hole_dia_mm: 100.0,
        unit_weight_kg: 12.8,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "TP",
        rated_load_ton: 15.0,
        projection_mm: 150.0,
        thickness_or_dia_mm: 42.0,
        pin_hole_dia_mm: 105.0,
        unit_weight_kg: 18.9,
    },
    // HP 卧式板式吊耳（HG/T 21574-2018 表 8.0.2/8.0.4：HP-1~HP-6，3.5t~15t）
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "HP",
        rated_load_ton: 3.5,
        projection_mm: 140.0,
        thickness_or_dia_mm: 18.0,
        pin_hole_dia_mm: 50.0,
        unit_weight_kg: 7.3,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "HP",
        rated_load_ton: 7.5,
        projection_mm: 140.0,
        thickness_or_dia_mm: 24.0,
        pin_hole_dia_mm: 80.0,
        unit_weight_kg: 13.6,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "HP",
        rated_load_ton: 10.0,
        projection_mm: 140.0,
        thickness_or_dia_mm: 32.0,
        pin_hole_dia_mm: 100.0,
        unit_weight_kg: 18.3,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "HP",
        rated_load_ton: 12.5,
        projection_mm: 140.0,
        thickness_or_dia_mm: 34.0,
        pin_hole_dia_mm: 100.0,
        unit_weight_kg: 20.4,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "HP",
        rated_load_ton: 15.0,
        projection_mm: 140.0,
        thickness_or_dia_mm: 36.0,
        pin_hole_dia_mm: 100.0,
        unit_weight_kg: 23.4,
    },
    // AP 尾部吊耳（HG/T 21574-2018 表 11.0.2/11.0.3：APA-1~APB-10，10t~300t）
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AP",
        rated_load_ton: 10.0,
        projection_mm: 240.0,
        thickness_or_dia_mm: 12.0,
        pin_hole_dia_mm: 80.0,
        unit_weight_kg: 6.3,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AP",
        rated_load_ton: 15.0,
        projection_mm: 240.0,
        thickness_or_dia_mm: 16.0,
        pin_hole_dia_mm: 80.0,
        unit_weight_kg: 8.3,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AP",
        rated_load_ton: 25.0,
        projection_mm: 245.0,
        thickness_or_dia_mm: 24.0,
        pin_hole_dia_mm: 90.0,
        unit_weight_kg: 15.5,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AP",
        rated_load_ton: 35.0,
        projection_mm: 250.0,
        thickness_or_dia_mm: 30.0,
        pin_hole_dia_mm: 100.0,
        unit_weight_kg: 19.0,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AP",
        rated_load_ton: 50.0,
        projection_mm: 255.0,
        thickness_or_dia_mm: 40.0,
        pin_hole_dia_mm: 110.0,
        unit_weight_kg: 23.5,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AP",
        rated_load_ton: 75.0,
        projection_mm: 260.0,
        thickness_or_dia_mm: 36.0,
        pin_hole_dia_mm: 120.0,
        unit_weight_kg: 54.6,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AP",
        rated_load_ton: 100.0,
        projection_mm: 260.0,
        thickness_or_dia_mm: 40.0,
        pin_hole_dia_mm: 120.0,
        unit_weight_kg: 61.7,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AP",
        rated_load_ton: 150.0,
        projection_mm: 260.0,
        thickness_or_dia_mm: 60.0,
        pin_hole_dia_mm: 120.0,
        unit_weight_kg: 94.9,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AP",
        rated_load_ton: 200.0,
        projection_mm: 260.0,
        thickness_or_dia_mm: 100.0,
        pin_hole_dia_mm: 120.0,
        unit_weight_kg: 142.3,
    },
    LiftingLugRecord {
        standard: "HG/T 21574-2018",
        lug_code: "AP",
        rated_load_ton: 300.0,
        projection_mm: 270.0,
        thickness_or_dia_mm: 120.0,
        pin_hole_dia_mm: 140.0,
        unit_weight_kg: 239.0,
    },
];

/// HG/T 21574-2018 侧壁板式吊耳（SP）细部几何记录
///
/// 数据真源：VCAD 工程数据库 `lug/splug.dat`（`data/lug/splug.dat`），
/// 与 HG/T 21574-2018《化工设备吊耳设计选用规范》附录 A.2 侧壁式吊耳计算
/// 所用几何一一对应。各字段含义：
/// - `plate_s_mm`：吊耳板厚 S
/// - `pin_hole_dia_mm`：吊耳销孔直径 D
/// - `boss_dia_mm`：加强环外径 D1
/// - `boss_thk_mm`：加强环厚度 S2
/// - `edge_f_mm`：耳板边缘至销孔中心的水平距离 F
/// - `edge_g_mm`：耳板边缘至销孔中心的竖直距离 G
/// - `plate_h_mm`：吊耳板总高 H
/// - `pad_len_mm`：垫板长 Hsp
/// - `arm_l1_mm`：销孔中心至耳板根部（壳体外壁）的距离 L1
/// - `arm_l3_mm`：销孔中心至垫板上边缘的距离 L3（**标准 B-B 截面弯曲力臂**）
/// - `pad_lsp_mm`：垫板宽 Lsp
/// - `weld_leg_mm`：连接角焊缝焊脚高 r
/// - `pad_thk_mm`：垫板厚 S1
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpLugDetailRecord {
    /// 标准系列代号（"SP-1"~"SP-13"，对应公称吊重 3~200t；VCAD 数据源原命名为 SP-3~SP-200 吨位号）
    pub code: &'static str,
    /// 公称起重量（t）
    pub rated_load_ton: f64,
    /// 吊耳板厚 S（mm）
    pub plate_s_mm: f64,
    /// 销孔直径 D（mm）
    pub pin_hole_dia_mm: f64,
    /// 加强环外径 D1（mm）
    pub boss_dia_mm: f64,
    /// 加强环厚度 S2（mm）
    pub boss_thk_mm: f64,
    /// 耳板边缘至销孔中心水平距离 F（mm）
    pub edge_f_mm: f64,
    /// 耳板边缘至销孔中心竖直距离 G（mm）
    pub edge_g_mm: f64,
    /// 吊耳板总高 H（mm）
    pub plate_h_mm: f64,
    /// 垫板长 Hsp（mm）
    pub pad_len_mm: f64,
    /// 销孔中心至耳板根部距离 L1（mm）
    pub arm_l1_mm: f64,
    /// 销孔中心至垫板上边缘距离 L3（mm，标准弯曲力臂）
    pub arm_l3_mm: f64,
    /// 垫板宽 Lsp（mm）
    pub pad_lsp_mm: f64,
    /// 连接角焊缝焊脚高 r（mm）
    pub weld_leg_mm: f64,
    /// 垫板厚 S1（mm）
    pub pad_thk_mm: f64,
    /// 单件理论质量（kg，含垫板）
    pub unit_weight_kg: f64,
}

/// HG/T 21574-2018 侧壁板式吊耳（SP）细部几何标准系列表
///
/// 真源：VCAD `lug/splug.dat`（原始列序 S D D1 S2 F G H Hsp L1 L3 Lsp r S1 u W1）
pub const SP_LUG_DETAIL_STANDARDS: &[SpLugDetailRecord] = &[
    SpLugDetailRecord {
        code: "SP-1",
        rated_load_ton: 3.0,
        plate_s_mm: 8.0,
        pin_hole_dia_mm: 50.0,
        boss_dia_mm: 100.0,
        boss_thk_mm: 6.0,
        edge_f_mm: 40.0,
        edge_g_mm: 15.0,
        plate_h_mm: 100.0,
        pad_len_mm: 130.0,
        arm_l1_mm: 60.0,
        arm_l3_mm: 80.0,
        pad_lsp_mm: 110.0,
        weld_leg_mm: 10.0,
        pad_thk_mm: 8.0,
        unit_weight_kg: 3.04,
    },
    SpLugDetailRecord {
        code: "SP-2",
        rated_load_ton: 5.0,
        plate_s_mm: 10.0,
        pin_hole_dia_mm: 50.0,
        boss_dia_mm: 100.0,
        boss_thk_mm: 6.0,
        edge_f_mm: 40.0,
        edge_g_mm: 15.0,
        plate_h_mm: 120.0,
        pad_len_mm: 150.0,
        arm_l1_mm: 60.0,
        arm_l3_mm: 80.0,
        pad_lsp_mm: 110.0,
        weld_leg_mm: 10.0,
        pad_thk_mm: 8.0,
        unit_weight_kg: 4.31,
    },
    SpLugDetailRecord {
        code: "SP-3",
        rated_load_ton: 8.0,
        plate_s_mm: 10.0,
        pin_hole_dia_mm: 50.0,
        boss_dia_mm: 100.0,
        boss_thk_mm: 8.0,
        edge_f_mm: 50.0,
        edge_g_mm: 15.0,
        plate_h_mm: 150.0,
        pad_len_mm: 180.0,
        arm_l1_mm: 80.0,
        arm_l3_mm: 80.0,
        pad_lsp_mm: 135.0,
        weld_leg_mm: 10.0,
        pad_thk_mm: 8.0,
        unit_weight_kg: 6.30,
    },
    SpLugDetailRecord {
        code: "SP-4",
        rated_load_ton: 10.0,
        plate_s_mm: 12.0,
        pin_hole_dia_mm: 80.0,
        boss_dia_mm: 160.0,
        boss_thk_mm: 8.0,
        edge_f_mm: 70.0,
        edge_g_mm: 25.0,
        plate_h_mm: 200.0,
        pad_len_mm: 250.0,
        arm_l1_mm: 140.0,
        arm_l3_mm: 110.0,
        pad_lsp_mm: 225.0,
        weld_leg_mm: 20.0,
        pad_thk_mm: 10.0,
        unit_weight_kg: 14.22,
    },
    SpLugDetailRecord {
        code: "SP-5",
        rated_load_ton: 15.0,
        plate_s_mm: 16.0,
        pin_hole_dia_mm: 80.0,
        boss_dia_mm: 160.0,
        boss_thk_mm: 10.0,
        edge_f_mm: 80.0,
        edge_g_mm: 25.0,
        plate_h_mm: 220.0,
        pad_len_mm: 270.0,
        arm_l1_mm: 140.0,
        arm_l3_mm: 110.0,
        pad_lsp_mm: 230.0,
        weld_leg_mm: 20.0,
        pad_thk_mm: 12.0,
        unit_weight_kg: 20.65,
    },
    SpLugDetailRecord {
        code: "SP-6",
        rated_load_ton: 20.0,
        plate_s_mm: 20.0,
        pin_hole_dia_mm: 80.0,
        boss_dia_mm: 160.0,
        boss_thk_mm: 10.0,
        edge_f_mm: 80.0,
        edge_g_mm: 30.0,
        plate_h_mm: 230.0,
        pad_len_mm: 290.0,
        arm_l1_mm: 140.0,
        arm_l3_mm: 110.0,
        pad_lsp_mm: 240.0,
        weld_leg_mm: 20.0,
        pad_thk_mm: 16.0,
        unit_weight_kg: 28.21,
    },
    SpLugDetailRecord {
        code: "SP-7",
        rated_load_ton: 25.0,
        plate_s_mm: 24.0,
        pin_hole_dia_mm: 90.0,
        boss_dia_mm: 180.0,
        boss_thk_mm: 10.0,
        edge_f_mm: 80.0,
        edge_g_mm: 35.0,
        plate_h_mm: 240.0,
        pad_len_mm: 310.0,
        arm_l1_mm: 140.0,
        arm_l3_mm: 120.0,
        pad_lsp_mm: 250.0,
        weld_leg_mm: 20.0,
        pad_thk_mm: 20.0,
        unit_weight_kg: 37.06,
    },
    SpLugDetailRecord {
        code: "SP-8",
        rated_load_ton: 35.0,
        plate_s_mm: 30.0,
        pin_hole_dia_mm: 100.0,
        boss_dia_mm: 200.0,
        boss_thk_mm: 12.0,
        edge_f_mm: 90.0,
        edge_g_mm: 40.0,
        plate_h_mm: 260.0,
        pad_len_mm: 340.0,
        arm_l1_mm: 160.0,
        arm_l3_mm: 145.0,
        pad_lsp_mm: 285.0,
        weld_leg_mm: 20.0,
        pad_thk_mm: 24.0,
        unit_weight_kg: 55.50,
    },
    SpLugDetailRecord {
        code: "SP-9",
        rated_load_ton: 50.0,
        plate_s_mm: 40.0,
        pin_hole_dia_mm: 110.0,
        boss_dia_mm: 220.0,
        boss_thk_mm: 16.0,
        edge_f_mm: 100.0,
        edge_g_mm: 50.0,
        plate_h_mm: 280.0,
        pad_len_mm: 380.0,
        arm_l1_mm: 160.0,
        arm_l3_mm: 200.0,
        pad_lsp_mm: 310.0,
        weld_leg_mm: 30.0,
        pad_thk_mm: 30.0,
        unit_weight_kg: 88.80,
    },
    SpLugDetailRecord {
        code: "SP-10",
        rated_load_ton: 75.0,
        plate_s_mm: 60.0,
        pin_hole_dia_mm: 120.0,
        boss_dia_mm: 240.0,
        boss_thk_mm: 16.0,
        edge_f_mm: 100.0,
        edge_g_mm: 60.0,
        plate_h_mm: 320.0,
        pad_len_mm: 440.0,
        arm_l1_mm: 160.0,
        arm_l3_mm: 280.0,
        pad_lsp_mm: 330.0,
        weld_leg_mm: 30.0,
        pad_thk_mm: 40.0,
        unit_weight_kg: 168.31,
    },
    SpLugDetailRecord {
        code: "SP-11",
        rated_load_ton: 100.0,
        plate_s_mm: 70.0,
        pin_hole_dia_mm: 140.0,
        boss_dia_mm: 280.0,
        boss_thk_mm: 28.0,
        edge_f_mm: 130.0,
        edge_g_mm: 65.0,
        plate_h_mm: 350.0,
        pad_len_mm: 480.0,
        arm_l1_mm: 180.0,
        arm_l3_mm: 320.0,
        pad_lsp_mm: 365.0,
        weld_leg_mm: 40.0,
        pad_thk_mm: 40.0,
        unit_weight_kg: 229.78,
    },
    SpLugDetailRecord {
        code: "SP-12",
        rated_load_ton: 150.0,
        plate_s_mm: 95.0,
        pin_hole_dia_mm: 160.0,
        boss_dia_mm: 320.0,
        boss_thk_mm: 30.0,
        edge_f_mm: 150.0,
        edge_g_mm: 65.0,
        plate_h_mm: 400.0,
        pad_len_mm: 530.0,
        arm_l1_mm: 220.0,
        arm_l3_mm: 380.0,
        pad_lsp_mm: 410.0,
        weld_leg_mm: 40.0,
        pad_thk_mm: 40.0,
        unit_weight_kg: 373.62,
    },
    SpLugDetailRecord {
        code: "SP-13",
        rated_load_ton: 200.0,
        plate_s_mm: 120.0,
        pin_hole_dia_mm: 180.0,
        boss_dia_mm: 360.0,
        boss_thk_mm: 36.0,
        edge_f_mm: 150.0,
        edge_g_mm: 75.0,
        plate_h_mm: 450.0,
        pad_len_mm: 600.0,
        arm_l1_mm: 250.0,
        arm_l3_mm: 450.0,
        pad_lsp_mm: 480.0,
        weld_leg_mm: 40.0,
        pad_thk_mm: 40.0,
        unit_weight_kg: 596.06,
    },
];

/// NB/T 47017-2011 视镜标准记录
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SightGlassRecord {
    pub standard: &'static str,
    pub is_oblong: bool,
    pub dn_mm: u32,
    pub pn_bar: u32,
    pub slot_length_mm: f64,
    pub outer_dia_or_width_mm: f64,
    pub bolt_spec: &'static str,
    pub bolt_count: u32,
    pub unit_weight_kg: f64,
}

/// NB/T 47017-2011 视镜标准系列表
pub const SIGHT_GLASS_STANDARDS: &[SightGlassRecord] = &[
    // 现行 NB/T 47017-2011 《压力容器视镜》 带颈/平焊圆形视镜 (PN0.6 / PN1.0 / PN1.6 / PN2.5)
    SightGlassRecord {
        standard: "NB/T 47017-2011",
        is_oblong: false,
        dn_mm: 50,
        pn_bar: 6,
        slot_length_mm: 0.0,
        outer_dia_or_width_mm: 150.0,
        bolt_spec: "M12",
        bolt_count: 4,
        unit_weight_kg: 4.8,
    },
    SightGlassRecord {
        standard: "NB/T 47017-2011",
        is_oblong: false,
        dn_mm: 80,
        pn_bar: 6,
        slot_length_mm: 0.0,
        outer_dia_or_width_mm: 185.0,
        bolt_spec: "M16",
        bolt_count: 4,
        unit_weight_kg: 8.4,
    },
    SightGlassRecord {
        standard: "NB/T 47017-2011",
        is_oblong: false,
        dn_mm: 100,
        pn_bar: 6,
        slot_length_mm: 0.0,
        outer_dia_or_width_mm: 210.0,
        bolt_spec: "M16",
        bolt_count: 4,
        unit_weight_kg: 11.2,
    },
    SightGlassRecord {
        standard: "NB/T 47017-2011",
        is_oblong: false,
        dn_mm: 150,
        pn_bar: 6,
        slot_length_mm: 0.0,
        outer_dia_or_width_mm: 265.0,
        bolt_spec: "M16",
        bolt_count: 8,
        unit_weight_kg: 19.8,
    },
    SightGlassRecord {
        standard: "NB/T 47017-2011",
        is_oblong: false,
        dn_mm: 80,
        pn_bar: 16,
        slot_length_mm: 0.0,
        outer_dia_or_width_mm: 200.0,
        bolt_spec: "M16",
        bolt_count: 8,
        unit_weight_kg: 11.4,
    },
    SightGlassRecord {
        standard: "NB/T 47017-2011",
        is_oblong: false,
        dn_mm: 100,
        pn_bar: 16,
        slot_length_mm: 0.0,
        outer_dia_or_width_mm: 220.0,
        bolt_spec: "M16",
        bolt_count: 8,
        unit_weight_kg: 14.6,
    },
    SightGlassRecord {
        standard: "NB/T 47017-2011",
        is_oblong: false,
        dn_mm: 150,
        pn_bar: 16,
        slot_length_mm: 0.0,
        outer_dia_or_width_mm: 285.0,
        bolt_spec: "M20",
        bolt_count: 8,
        unit_weight_kg: 26.8,
    },
    SightGlassRecord {
        standard: "NB/T 47017-2011",
        is_oblong: false,
        dn_mm: 200,
        pn_bar: 16,
        slot_length_mm: 0.0,
        outer_dia_or_width_mm: 340.0,
        bolt_spec: "M20",
        bolt_count: 12,
        unit_weight_kg: 41.2,
    },
    SightGlassRecord {
        standard: "NB/T 47017-2011",
        is_oblong: true,
        dn_mm: 100,
        pn_bar: 25,
        slot_length_mm: 320.0,
        outer_dia_or_width_mm: 185.0,
        bolt_spec: "M20",
        bolt_count: 12,
        unit_weight_kg: 31.0,
    },
];

mod nbt47027;
pub use nbt47027::{NBT47027_THREAD_SPECS, StudBoltThreadSpec, find_nbt47027_thread};

/// 双头螺柱装配估算。螺母尺寸优先采用 NB/T 47027-2012 对应规格。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StudBoltCalcResult {
    pub standard: &'static str,
    pub bolt_dia_mm: u32,
    pub grip_length_mm: f64,
    pub estimated_length_mm: f64,
    pub one_side_protrusion_mm: f64,
    pub designation: String,
    pub unit_assembly_weight_kg: f64,
}

/// 估算配对法兰的螺柱装配长度。NB/T 47027 表 1 规定单端螺纹长度，
/// 总长按夹紧厚度、双螺母和外露余量估算，向上取到 5 mm。
pub fn calc_nbt47027_stud(
    bolt_dia_mm: f64,
    flange_ring_t_mm: f64,
    gasket_t_mm: f64,
    lining_extra_mm: f64,
) -> StudBoltCalcResult {
    let diameter = bolt_dia_mm.round().max(0.0) as u32;
    let diameter_mm = f64::from(diameter);
    let spec = find_nbt47027_thread(diameter);
    let nut_height = spec.map_or(diameter_mm, StudBoltThreadSpec::max_nut_height_mm);
    let thread_allowance = spec.map_or(0.2 * diameter_mm, |s| 2.5 * s.pitch_mm);
    let thread = spec.map_or_else(|| format!("M{diameter}"), |s| s.thread.to_string());
    let grip = 2.0 * flange_ring_t_mm.max(0.0) + gasket_t_mm.max(0.0) + lining_extra_mm.max(0.0);
    let min_len = grip + 2.0 * (nut_height + thread_allowance);
    let step = 5.0;
    let std_len = (min_len / step).ceil() * step;
    let protrusion = (std_len - grip) * 0.5;
    let d_m = diameter_mm / 1000.0;
    let stud_vol = std::f64::consts::PI * (d_m * 0.5).powi(2) * (std_len / 1000.0);
    let nut_vol = 2.0 * 1.9 * d_m * d_m * (nut_height / 1000.0);
    let weight_kg = (stud_vol + nut_vol) * 7850.0;

    StudBoltCalcResult {
        standard: if spec.is_some() {
            "NB/T 47027-2012"
        } else {
            "非标估算"
        },
        bolt_dia_mm: diameter,
        grip_length_mm: grip,
        estimated_length_mm: std_len,
        one_side_protrusion_mm: protrusion,
        designation: format!("螺柱 {thread}×{std_len:.0}（估算）"),
        unit_assembly_weight_kg: (weight_kg * 100.0).round() / 100.0,
    }
}

mod bellows;
mod demister;
mod demister_assemblies;
mod legacy_sight_glass;

pub use bellows::{
    BellowsForm, EXPANSION_JOINT_STANDARDS, ExpansionJointStandardRecord, find_bellows_wave,
    find_expansion_joint,
};
pub use demister::{
    DEMISTER_REFERENCE_DENSITY_KG_M3, DEMISTER_STANDARDS, DemisterStandardRecord, find_demister,
};
pub use demister_assemblies::{
    DEMISTER_ASSEMBLY_ROWS, DemisterAssemblyRow, DemisterInstallation, find_demister_assembly,
};
pub use legacy_sight_glass::{
    LEGACY_SIGHT_GLASS_STANDARDS, LegacySightGlassRecord, find_legacy_sight_glass,
};

/// 按系列与规格尺寸查找最近的 NB/T 47065.2-2018 腿式支座记录
pub fn find_leg_support(
    series_group: &str,
    section_size_mm: f64,
) -> Option<&'static LegSupportRecord> {
    let target = series_group.trim().to_uppercase();
    LEG_SUPPORT_STANDARDS
        .iter()
        .filter(|r| r.series_group == target)
        .min_by(|a, b| {
            (a.section_size_mm - section_size_mm)
                .abs()
                .total_cmp(&(b.section_size_mm - section_size_mm).abs())
        })
}

/// 按许用载荷查找 NB/T 47065.3-2018 耳式支座记录（超表上限返回 `None`，禁止静默降级）
pub fn find_ear_lug_support(min_load_kn: f64) -> Option<&'static EarLugSupportRecord> {
    EAR_LUG_SUPPORT_STANDARDS
        .iter()
        .find(|r| r.max_load_kn >= min_load_kn)
}

/// 按型式代号（SP/AX/TP）与单只公称起重量（t）查找满足起重的 HG/T 21574-2018 吊耳记录
///
/// 超表上限返回 `None`（禁止静默降级到更小规格）。
pub fn find_lifting_lug(lug_code: &str, rated_load_ton: f64) -> Option<&'static LiftingLugRecord> {
    let code = lug_code.trim().to_uppercase();
    LIFTING_LUG_STANDARDS
        .iter()
        .filter(|r| r.lug_code == code)
        .find(|r| r.rated_load_ton >= rated_load_ton)
}

/// 按额定起重量（t）查找 HG/T 21574-2018 侧壁板式吊耳（SP）细部几何记录
///
/// 超表上限时返回 `None`（不静默降级到更小规格），由调用方显式披露。
#[must_use]
pub fn find_sp_lug_detail(rated_load_ton: f64) -> Option<&'static SpLugDetailRecord> {
    SP_LUG_DETAIL_STANDARDS
        .iter()
        .find(|r| r.rated_load_ton >= rated_load_ton)
}

/// 按形状、DN 与压力下限查 NB/T 47017。旧标准的 Pg 规格使用独立入口。
pub fn find_sight_glass(
    is_oblong: bool,
    dn_mm: u32,
    pn_bar: u32,
) -> Option<&'static SightGlassRecord> {
    SIGHT_GLASS_STANDARDS
        .iter()
        .filter(|r| r.is_oblong == is_oblong && r.dn_mm == dn_mm && r.pn_bar >= pn_bar)
        .min_by_key(|r| r.pn_bar)
}

/// 国家标准 / 行业标准完整引用条目（严格包含年号与完整标准名称）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct StandardCitation {
    /// 带年号的完整标准编号（如 "GB/T 25198-2023"）
    pub code_with_year: &'static str,
    /// 完整标准名称（如 "压力容器封头"）
    pub full_title: &'static str,
}

impl StandardCitation {
    /// 输出规范格式：`GB/T 25198-2023 《压力容器封头》`
    #[must_use]
    pub fn display_full(&self) -> String {
        format!("{} 《{}》", self.code_with_year, self.full_title)
    }
}

/// 全部内置国家标准 / 行业标准总表（均带年号与完整标准名称，覆盖国标/行标/ASME 及工程常用标准）
pub const ALL_STANDARD_CITATIONS: &[StandardCitation] = &[
    // 容器规范与建造规程
    StandardCitation {
        code_with_year: "GB/T 150.1~150.4-2024",
        full_title: "压力容器",
    },
    StandardCitation {
        code_with_year: "GB/T 150.3-2024",
        full_title: "压力容器 第3部分：设计",
    },
    StandardCitation {
        code_with_year: crate::GB151_CURRENT_STANDARD,
        full_title: "热交换器",
    },
    StandardCitation {
        code_with_year: "GB/T 12337-2014",
        full_title: "钢制球形储罐",
    },
    StandardCitation {
        code_with_year: "GB 50341-2014",
        full_title: "立式圆筒形钢制焊接油罐设计规范",
    },
    StandardCitation {
        code_with_year: "NB/T 47003.1-2022",
        full_title: "常压容器 第1部分：钢制焊接常压容器",
    },
    StandardCitation {
        code_with_year: "NB/T 47041-2014",
        full_title: "塔式容器",
    },
    StandardCitation {
        code_with_year: "HG/T 20582-2020",
        full_title: "钢制化工容器强度计算规范",
    },
    StandardCitation {
        code_with_year: "HG/T 20583-2020",
        full_title: "钢制化工容器结构设计规范",
    },
    StandardCitation {
        code_with_year: "TSG 21-2016",
        full_title: "固定式压力容器安全技术监察规程",
    },
    // 封头与膨胀节
    StandardCitation {
        code_with_year: "GB/T 25198-2023",
        full_title: "压力容器封头",
    },
    StandardCitation {
        code_with_year: "GB/T 16749-2018",
        full_title: "压力容器波形膨胀节",
    },
    // 材料标准（钢板、钢管、锻件、型钢）
    StandardCitation {
        code_with_year: "GB/T 713.2-2023",
        full_title: "承压设备用钢板和钢带 第2部分：规定温度性能的非合金钢和合金钢",
    },
    StandardCitation {
        code_with_year: "GB/T 713.4-2023",
        full_title: "承压设备用钢板和钢带 第4部分：规定低温性能的镍合金钢",
    },
    StandardCitation {
        code_with_year: "GB/T 713.7-2023",
        full_title: "承压设备用钢板和钢带 第7部分：不锈钢和耐热钢",
    },
    StandardCitation {
        code_with_year: "GB/T 3274-2017",
        full_title: "碳素结构钢和低合金结构钢热轧钢板和钢带",
    },
    StandardCitation {
        code_with_year: "GB/T 3077-2015",
        full_title: "合金结构钢",
    },
    StandardCitation {
        code_with_year: "GB/T 706-2016",
        full_title: "热轧型钢",
    },
    StandardCitation {
        code_with_year: "GB/T 9948-2025",
        full_title: "石油裂化用无缝钢管",
    },
    StandardCitation {
        code_with_year: "GB/T 13296-2023",
        full_title: "锅炉、热交换器用不锈钢无缝钢管",
    },
    StandardCitation {
        code_with_year: "GB/T 3091-2025",
        full_title: "低压流体输送用焊接钢管",
    },
    StandardCitation {
        code_with_year: "GB/T 6479-2013",
        full_title: "高压化肥设备用无缝钢管",
    },
    StandardCitation {
        code_with_year: "GB/T 33974-2017",
        full_title: "压力容器用不锈钢锻件",
    },
    StandardCitation {
        code_with_year: "NB/T 47008-2017",
        full_title: "承压设备用碳素钢和合金钢锻件",
    },
    StandardCitation {
        code_with_year: "NB/T 47009-2017",
        full_title: "低温承压设备用合金钢锻件",
    },
    StandardCitation {
        code_with_year: "NB/T 47010-2017",
        full_title: "承压设备用不锈钢和耐热钢锻件",
    },
    // 设备法兰、管法兰、垫片与紧固件
    StandardCitation {
        code_with_year: "NB/T 47020-2012",
        full_title: "压力容器法兰分类与技术条件",
    },
    StandardCitation {
        code_with_year: "NB/T 47021-2012",
        full_title: "甲型平焊法兰",
    },
    StandardCitation {
        code_with_year: "NB/T 47022-2012",
        full_title: "乙型平焊法兰",
    },
    StandardCitation {
        code_with_year: "NB/T 47023-2012",
        full_title: "长颈对焊法兰",
    },
    StandardCitation {
        code_with_year: "NB/T 47024-2012",
        full_title: "非金属软垫片",
    },
    StandardCitation {
        code_with_year: "NB/T 47025-2012",
        full_title: "缠绕垫片",
    },
    StandardCitation {
        code_with_year: "NB/T 47027-2012",
        full_title: "压力容器法兰用紧固件",
    },
    StandardCitation {
        code_with_year: "HG/T 20592-2009",
        full_title: "钢制管法兰（PN系列）",
    },
    StandardCitation {
        code_with_year: "HG/T 20606-2009",
        full_title: "钢制管法兰用非金属平垫片（PN系列）",
    },
    StandardCitation {
        code_with_year: "HG/T 20610-2009",
        full_title: "钢制管法兰用缠绕式垫片（PN系列）",
    },
    StandardCitation {
        code_with_year: "HG/T 20613-2009",
        full_title: "钢制管法兰用紧固件（PN系列）",
    },
    StandardCitation {
        code_with_year: "HG/T 20615-2009",
        full_title: "钢制管法兰（Class系列）",
    },
    StandardCitation {
        code_with_year: "HG/T 20623-2009",
        full_title: "大直径钢制管法兰（Class系列）",
    },
    StandardCitation {
        code_with_year: "HG/T 20631-2009",
        full_title: "钢制管法兰用缠绕式垫片（Class系列）",
    },
    StandardCitation {
        code_with_year: "HG/T 20634-2009",
        full_title: "钢制管法兰用紧固件（Class系列）",
    },
    StandardCitation {
        code_with_year: "SH/T 3430-2018",
        full_title: "石油化工钢制管法兰、垫片、紧固件选用规范",
    },
    StandardCitation {
        code_with_year: "ASME B16.5-2025",
        full_title: "Pipe Flanges and Flanged Fittings (NPS 1/2 Through NPS 24)",
    },
    StandardCitation {
        code_with_year: "ASME B16.20-2023",
        full_title: "Metallic Gaskets for Pipe Flanges",
    },
    StandardCitation {
        code_with_year: "ASME B18.2.1-2012",
        full_title: "Square, Hex, Heavy Hex, and Askew Head Bolts",
    },
    StandardCitation {
        code_with_year: "ASME B18.2.2-2022",
        full_title: "Nuts for General Applications",
    },
    StandardCitation {
        code_with_year: "ASME B18.31.2-2014",
        full_title: "Continuous Thread Studs and Double-End Studs",
    },
    StandardCitation {
        code_with_year: "ASME PCC-1-2022",
        full_title: "Pressure Boundary Bolted Flange Joint Assembly",
    },
    StandardCitation {
        code_with_year: "GB/T 6170-2015",
        full_title: "1型六角螺母",
    },
    StandardCitation {
        code_with_year: "GB/T 5783-2016",
        full_title: "六角头螺栓 全螺纹",
    },
    StandardCitation {
        code_with_year: "GB/T 5782-2016",
        full_title: "六角头螺栓",
    },
    StandardCitation {
        code_with_year: "GB/T 41-2016",
        full_title: "1型六角螺母 C级",
    },
    StandardCitation {
        code_with_year: "GB/T 95-2002",
        full_title: "平垫圈 C级",
    },
    StandardCitation {
        code_with_year: "GB/T 97.2-2002",
        full_title: "平垫圈 倒角型 A级",
    },
    StandardCitation {
        code_with_year: "GB/T 1231-2024",
        full_title: "钢结构用高强度大六角头螺栓、大六角螺母、垫圈技术条件",
    },
    // 管件、补强圈、人孔、手孔、支座与化工附件
    StandardCitation {
        code_with_year: "GB/T 12459-2025",
        full_title: "钢制对焊管件 类型与参数",
    },
    StandardCitation {
        code_with_year: "NB/T 11025-2022",
        full_title: "补强圈（替代 JB/T 4736）",
    },
    StandardCitation {
        code_with_year: "HG/T 21515-2014",
        full_title: "常压人孔",
    },
    StandardCitation {
        code_with_year: "HG/T 21524-2014",
        full_title: "水平吊盖带颈对焊法兰人孔",
    },
    StandardCitation {
        code_with_year: "HG/T 21529-2014",
        full_title: "板式平焊法兰手孔",
    },
    StandardCitation {
        code_with_year: "NB/T 47017-2011",
        full_title: "压力容器视镜",
    },
    StandardCitation {
        code_with_year: "NB/T 47065.1-2018",
        full_title: "容器支座 第1部分：鞍式支座",
    },
    StandardCitation {
        code_with_year: "NB/T 47065.2-2018",
        full_title: "容器支座 第2部分：腿式支座",
    },
    StandardCitation {
        code_with_year: "NB/T 47065.3-2018",
        full_title: "容器支座 第3部分：耳式支座",
    },
    StandardCitation {
        code_with_year: "NB/T 47065.4-2018",
        full_title: "容器支座 第4部分：支承式支座",
    },
    StandardCitation {
        code_with_year: "HG/T 21543-2009",
        full_title: "圆形塔平台通用图",
    },
    StandardCitation {
        code_with_year: "HG/T 21574-2018",
        full_title: "化工设备吊耳设计选用规范",
    },
    StandardCitation {
        code_with_year: "HG/T 21584-2016",
        full_title: "磁性浮子液位计",
    },
    StandardCitation {
        code_with_year: "HG/T 21618-1998",
        full_title: "丝网除沫器",
    },
    StandardCitation {
        code_with_year: "HG/T 21619-1986",
        full_title: "压力容器视镜（圆形带颈视镜）",
    },
    StandardCitation {
        code_with_year: "HG/T 21620-1986",
        full_title: "压力容器视镜（长圆形视镜）",
    },
    // 审核更正：HG/T 21639-2005 为《塔顶吊柱》（代替 HG/T 21639-1980），并非焊接接管标准
    StandardCitation {
        code_with_year: "HG/T 21639-2005",
        full_title: "塔顶吊柱",
    },
    StandardCitation {
        code_with_year: "HG/T 20569-2013",
        full_title: "机械搅拌设备",
    },
    StandardCitation {
        code_with_year: "SH/T 3098-2011",
        full_title: "石油化工塔器设计规范（含保温支承圈）",
    },
    StandardCitation {
        code_with_year: "GB 4053.1-2009",
        full_title: "固定式钢梯及平台安全要求 第1部分：钢直梯",
    },
    StandardCitation {
        code_with_year: "GB 4053.1-2025",
        full_title: "固定式金属梯及平台安全要求 第1部分：直梯",
    },
    StandardCitation {
        code_with_year: "GB/T 12243-2021",
        full_title: "弹簧直接载荷式安全阀",
    },
    StandardCitation {
        code_with_year: "SY/T 0511.1-2010",
        full_title: "石油储罐附件 第1部分：呼吸阀",
    },
    StandardCitation {
        code_with_year: "GB/T 4948-2002",
        full_title: "铝-锌-铟系合金牺牲阳极",
    },
    // 防腐衬里、管法兰扩展与新增标准
    StandardCitation {
        code_with_year: "GB/T 9124.1-2019",
        full_title: "钢制管法兰 第1部分：PN系列",
    },
    StandardCitation {
        code_with_year: "GB/T 9124.2-2019",
        full_title: "钢制管法兰 第2部分：Class系列",
    },
    StandardCitation {
        code_with_year: "SH/T 3406-2022",
        full_title: "石油化工钢制管法兰",
    },
    StandardCitation {
        code_with_year: "HG/T 20611-2009",
        full_title: "钢制管法兰用金属齿形组合垫片（PN系列）",
    },
    StandardCitation {
        code_with_year: "HG/T 20612-2009",
        full_title: "钢制管法兰用金属环垫（PN/Class RTJ系列）",
    },
    StandardCitation {
        code_with_year: "GB/T 14383-2021",
        full_title: "锻制承插焊和螺纹管件",
    },
    StandardCitation {
        code_with_year: "GB/T 799-2020",
        full_title: "地脚螺栓",
    },
    StandardCitation {
        code_with_year: "GB/T 97.1-2002",
        full_title: "平垫圈 A级",
    },
    StandardCitation {
        code_with_year: "GB/T 11263-2017",
        full_title: "热轧H型钢和剖分T型钢",
    },
    StandardCitation {
        code_with_year: "GB/T 8163-2018",
        full_title: "输送流体用无缝钢管",
    },
    StandardCitation {
        code_with_year: "NB/T 47026-2012",
        full_title: "金属包垫片",
    },
    StandardCitation {
        code_with_year: "NB/T 47065.5-2018",
        full_title: "容器支座 第5部分：刚性环支座",
    },
    StandardCitation {
        code_with_year: "HG/T 21520-2014",
        full_title: "垂直吊盖带颈平焊法兰人孔",
    },
    StandardCitation {
        code_with_year: "HG/T 21526-2014",
        full_title: "椭圆形回转盖快开人孔",
    },
    StandardCitation {
        code_with_year: "HG/T 21528-2014",
        full_title: "常压手孔",
    },
    StandardCitation {
        code_with_year: "HG/T 21531-2014",
        full_title: "带颈对焊法兰手孔",
    },
    StandardCitation {
        code_with_year: "HG/T 21588-2016",
        full_title: "玻璃板液位计",
    },
    StandardCitation {
        code_with_year: "GB/T 567.1-2012",
        full_title: "爆破片安全装置 第1部分：基本要求",
    },
    StandardCitation {
        code_with_year: "GB/T 13347-2010",
        full_title: "石油气体管道阻火器",
    },
    StandardCitation {
        code_with_year: "SH/T 3007-2014",
        full_title: "石油化工储运系统罐区设计规范",
    },
    // 梯子、平台与钢格栅板标准体系
    StandardCitation {
        code_with_year: "GB 4053.2-2009",
        full_title: "固定式钢梯及平台安全要求 第2部分：钢斜梯",
    },
    StandardCitation {
        code_with_year: "GB 4053.3-2009",
        full_title: "固定式钢梯及平台安全要求 第3部分：工业防护栏杆及钢平台",
    },
    StandardCitation {
        code_with_year: "D-CV510901C-2024",
        full_title: "设备平台标准图（中石化 SEI）",
    },
    StandardCitation {
        code_with_year: "YB/T 4001.1-2019",
        full_title: "钢格栅板及配套件 第1部分：钢格栅板",
    },
    // 防腐衬里体系（湖阳核心特色，溯源官方原件）
    StandardCitation {
        code_with_year: "HG/T 20538-2016",
        full_title: "衬塑（PP、PE、PVC）钢管和管件",
    },
    StandardCitation {
        code_with_year: "HG/T 20677-2013",
        full_title: "橡胶衬里化工设备设计规范",
    },
    StandardCitation {
        code_with_year: "HG/T 20678-2023",
        full_title: "化工设备衬里钢壳设计标准",
    },
    StandardCitation {
        code_with_year: "HG/T 4088-2009",
        full_title: "塑料衬里设备通用技术条件",
    },
    StandardCitation {
        code_with_year: "HG/T 4089-2022",
        full_title: "塑料衬里设备 水压试验方法",
    },
    StandardCitation {
        code_with_year: "HG/T 4090-2022",
        full_title: "塑料衬里设备 电火花试验方法",
    },
    StandardCitation {
        code_with_year: "HG/T 4091-2022",
        full_title: "塑料衬里设备 耐温试验方法",
    },
    StandardCitation {
        code_with_year: "HG/T 4092-2022",
        full_title: "塑料衬里设备 热胀冷缩试验方法",
    },
    StandardCitation {
        code_with_year: "HG/T 4093-2022",
        full_title: "塑料衬里设备 衬里耐负压试验方法",
    },
    StandardCitation {
        code_with_year: "GB/T 23711.1-2019",
        full_title: "塑料衬里压力容器试验方法 第1部分：电火花试验",
    },
    StandardCitation {
        code_with_year: "T/ZZB 0242-2017",
        full_title: "聚四氟乙烯衬里容器",
    },
    StandardCitation {
        code_with_year: "HG/T 4112-2009",
        full_title: "塑料衬里储槽和罐式容器技术条件",
    },
    StandardCitation {
        code_with_year: "HG/T 4277-2011",
        full_title: "钢制塑料衬里塔式容器技术条件",
    },
    StandardCitation {
        code_with_year: "HG/T 4304-2012",
        full_title: "耐蚀聚烯烃（PO）塑料衬里技术条件",
    },
    StandardCitation {
        code_with_year: "HG 20528-1992",
        full_title: "衬里钢管用承插环松套钢制管法兰",
    },
    // 衬不锈钢人孔、管架、搅拌凸缘与管件/新国标垫片紧固件
    StandardCitation {
        code_with_year: "HG/T 21596-2014",
        full_title: "回转盖衬不锈钢人孔",
    },
    StandardCitation {
        code_with_year: "HG/T 21597-2014",
        full_title: "回转拱盖快开衬不锈钢人孔",
    },
    StandardCitation {
        code_with_year: "HG/T 21598-2014",
        full_title: "水平吊盖衬不锈钢人孔",
    },
    StandardCitation {
        code_with_year: "HG/T 21599-2014",
        full_title: "垂直吊盖衬不锈钢人孔",
    },
    StandardCitation {
        code_with_year: "HG/T 21629-2021",
        full_title: "管架标准图",
    },
    StandardCitation {
        code_with_year: "HG/T 21563-1995",
        full_title: "搅拌传动装置系统组合选用及技术要求",
    },
    StandardCitation {
        code_with_year: "HG/T 21564-1995",
        full_title: "搅拌传动装置 凸缘法兰",
    },
    StandardCitation {
        code_with_year: "GB/T 17185-2012",
        full_title: "钢制法兰管件",
    },
    StandardCitation {
        code_with_year: "GB/T 13402-2019",
        full_title: "大直径钢制管法兰",
    },
    StandardCitation {
        code_with_year: "GB/T 9125.1-2020",
        full_title: "钢制管法兰连接用紧固件 第1部分：PN系列",
    },
    StandardCitation {
        code_with_year: "GB/T 9125.2-2020",
        full_title: "钢制管法兰连接用紧固件 第2部分：Class系列",
    },
    StandardCitation {
        code_with_year: "GB/T 9126.1-2023",
        full_title: "管法兰用非金属平垫片 第1部分：PN系列",
    },
    StandardCitation {
        code_with_year: "GB/T 9126.2-2023",
        full_title: "管法兰用非金属平垫片 第2部分：Class系列",
    },
    StandardCitation {
        code_with_year: "GB/T 9128.1-2023",
        full_title: "钢制管法兰用金属环垫 第1部分：PN系列",
    },
    StandardCitation {
        code_with_year: "GB/T 9128.2-2023",
        full_title: "钢制管法兰用金属环垫 第2部分：Class系列",
    },
    StandardCitation {
        code_with_year: "GB/T 19675.1-2023",
        full_title: "管法兰用柔性石墨复合增强垫片 第1部分：PN系列",
    },
    StandardCitation {
        code_with_year: "GB/T 19675.2-2023",
        full_title: "管法兰用柔性石墨复合增强垫片 第2部分：Class系列",
    },
    StandardCitation {
        code_with_year: "GB/T 43079.1-2023",
        full_title: "钢制管法兰、垫片及紧固件选用规定 第1部分：PN系列",
    },
    StandardCitation {
        code_with_year: "GB/T 43079.2-2023",
        full_title: "钢制管法兰、垫片及紧固件选用规定 第2部分：Class系列",
    },
    StandardCitation {
        code_with_year: "HG/T 20607-2009",
        full_title: "钢制管法兰用聚四氟乙烯包覆垫片（PN系列）",
    },
    StandardCitation {
        code_with_year: "HG/T 20628-2009",
        full_title: "钢制管法兰用聚四氟乙烯包覆垫片（Class系列）",
    },
    // 无损检测、焊接与涂装
    StandardCitation {
        code_with_year: "NB/T 47013.2-2015",
        full_title: "承压设备无损检测 第2部分：射线检测",
    },
    StandardCitation {
        code_with_year: "NB/T 47013.3-2023",
        full_title: "承压设备无损检测 第3部分：超声检测",
    },
    StandardCitation {
        code_with_year: "NB/T 47013.4-2015",
        full_title: "承压设备无损检测 第4部分：磁粉检测",
    },
    StandardCitation {
        code_with_year: "NB/T 47013.5-2015",
        full_title: "承压设备无损检测 第5部分：渗透检测",
    },
    StandardCitation {
        code_with_year: "NB/T 47013.11-2023",
        full_title: "承压设备无损检测 第11部分：射线数字成像检测",
    },
    StandardCitation {
        code_with_year: "NB/T 47013.14-2023",
        full_title: "承压设备无损检测 第14部分：射线计算机辅助成像检测",
    },
    StandardCitation {
        code_with_year: "NB/T 47015-2023",
        full_title: "压力容器焊接规程",
    },
    StandardCitation {
        code_with_year: "NB/T 47018.1-2017",
        full_title: "承压设备用焊接材料订货技术条件 第1部分：采购通则",
    },
    StandardCitation {
        code_with_year: "NB/T 47018.2-2017",
        full_title: "承压设备用焊接材料订货技术条件 第2部分：钢焊条",
    },
    StandardCitation {
        code_with_year: "NB/T 47018.3-2017",
        full_title: "承压设备用焊接材料订货技术条件 第3部分：气体保护电弧焊丝和填充丝",
    },
    StandardCitation {
        code_with_year: "NB/T 47018.4-2022",
        full_title: "承压设备用焊接材料订货技术条件 第4部分：埋弧焊钢焊丝和焊剂",
    },
    StandardCitation {
        code_with_year: "NB/T 47018.5-2017",
        full_title: "承压设备用焊接材料订货技术条件 第5部分：堆焊用不锈钢焊带和焊剂",
    },
    StandardCitation {
        code_with_year: "NB/T 47018.6-2022",
        full_title: "承压设备用焊接材料订货技术条件 第6部分：铝及铝合金焊丝和填充丝",
    },
    StandardCitation {
        code_with_year: "NB/T 47018.7-2022",
        full_title: "承压设备用焊接材料订货技术条件 第7部分：钛及钛合金焊丝和填充丝",
    },
    StandardCitation {
        code_with_year: "NB/T 47018.8-2022",
        full_title: "承压设备用焊接材料订货技术条件 第8部分：锆及锆合金焊丝和填充丝",
    },
    StandardCitation {
        code_with_year: "NB/T 10558-2021",
        full_title: "压力容器涂敷与运输包装",
    },
];

/// 按构件类型中文名返回推荐执行标准下拉候选项（覆盖全部主构件与附属件）
#[must_use]
pub fn standard_options_for_component(type_label: &str) -> &'static [&'static str] {
    if type_label.contains("封头") {
        &[
            "GB/T 25198-2023",
            "GB/T 150.3-2024",
            "NB/T 47003.1-2022",
            "GB/T 713.2-2023",
            "GB/T 713.7-2023",
        ]
    } else if type_label.contains("设备法兰") {
        &[
            "NB/T 47021-2012",
            "NB/T 47022-2012",
            "NB/T 47023-2012",
            "NB/T 47020-2012",
            "ASME B16.5-2025",
            "NB/T 47008-2017",
            "NB/T 47010-2017",
        ]
    } else if type_label.contains("垫片") {
        &[
            "NB/T 47024-2012",
            "NB/T 47025-2012",
            "NB/T 47026-2012",
            "HG/T 20606-2009",
            "HG/T 20610-2009",
            "HG/T 20611-2009",
            "HG/T 20612-2009",
            "HG/T 20631-2009",
            "ASME B16.20-2023",
        ]
    } else if type_label.contains("管板") || type_label.contains("管束") {
        &[
            crate::GB151_CURRENT_STANDARD,
            "GB/T 150.3-2024",
            "GB/T 13296-2023",
            "GB/T 9948-2025",
            "NB/T 47008-2017",
        ]
    } else if type_label.contains("膨胀节") {
        &["GB/T 16749-2018", "GB/T 150.3-2024", "HG/T 20583-2020"]
    } else if type_label.contains("裙座")
        || type_label.contains("塔内件")
        || type_label.contains("破风")
    {
        &[
            "NB/T 47041-2014",
            "SH/T 3098-2011",
            "GB/T 150.3-2024",
            "HG/T 21618-1998",
        ]
    } else if type_label.contains("球") {
        &["GB/T 12337-2014", "GB/T 150.3-2024", "GB/T 713.2-2023"]
    } else if type_label.contains("罐底") || type_label.contains("罐顶") {
        &[
            "NB/T 47003.1-2022",
            "GB 50341-2014",
            "SH/T 3007-2014",
            "GB/T 713.2-2023",
        ]
    } else if type_label.contains("人孔") {
        &[
            "HG/T 21515-2014",
            "HG/T 21520-2014",
            "HG/T 21521-2014",
            "HG/T 21526-2014",
            "HG/T 21596-2014",
            "HG/T 21597-2014",
            "HG/T 21598-2014",
            "HG/T 21599-2014",
            "HG/T 20592-2009",
            "HG/T 20615-2009",
            "NB/T 11025-2022",
        ]
    } else if type_label.contains("手孔") {
        &[
            "HG/T 21528-2014",
            "HG/T 21529-2014",
            "HG/T 21531-2014",
            "HG/T 20592-2009",
            "HG/T 20615-2009",
        ]
    } else if type_label.contains("弯头")
        || type_label.contains("三通")
        || type_label.contains("异径")
        || type_label.contains("管帽")
        || type_label.contains("管件")
    {
        &[
            "GB/T 12459-2025",
            "GB/T 14383-2021",
            "GB/T 17185-2012",
            "HG/T 20538-2016",
        ]
    } else if type_label.contains("接管")
        || type_label.contains("排净")
        || type_label.contains("放空")
    {
        &[
            "HG/T 20592-2009",
            "HG/T 20615-2009",
            "HG/T 20623-2009",
            "GB/T 9124.1-2019",
            "GB/T 9124.2-2019",
            "GB/T 13402-2019",
            "SH/T 3406-2022",
            "ASME B16.5-2025",
            "SH/T 3430-2018",
            "GB/T 9948-2025",
            "GB/T 8163-2018",
            "GB/T 13296-2023",
            "GB/T 3091-2025",
            "GB/T 12459-2025",
            "GB/T 14383-2021",
            "GB/T 17185-2012",
            "NB/T 11025-2022",
        ]
    } else if type_label.contains("鞍座") {
        &["NB/T 47065.1-2018", "GB/T 713.2-2023", "GB/T 3274-2017"]
    } else if type_label.contains("支腿") {
        &["NB/T 47065.2-2018", "GB/T 9948-2025", "GB/T 3091-2025"]
    } else if type_label.contains("耳座") {
        &["NB/T 47065.3-2018", "GB/T 3274-2017"]
    } else if type_label.contains("支承") {
        &["NB/T 47065.4-2018", "NB/T 47065.5-2018", "GB/T 3274-2017"]
    } else if type_label.contains("平台")
        || type_label.contains("爬梯")
        || type_label.contains("盘梯")
        || type_label.contains("直梯")
        || type_label.contains("斜梯")
    {
        &[
            "D-CV510901C-2024",
            "HG/T 21543-2009",
            "GB 4053.1-2009",
            "GB 4053.1-2025",
            "GB 4053.2-2009",
            "GB 4053.3-2009",
            "YB/T 4001.1-2019",
            "GB/T 706-2016",
            "GB/T 11263-2017",
            "GB/T 3274-2017",
        ]
    } else if type_label.contains("吊耳") || type_label.contains("预焊件") {
        &[
            "HG/T 21574-2018",
            "HG/T 21639-2005",
            "HG/T 21629-2021",
            "HG/T 20583-2020",
            "GB/T 713.2-2023",
        ]
    } else if type_label.contains("视镜") {
        &["NB/T 47017-2011", "HG/T 21619-1986", "HG/T 21620-1986"]
    } else if type_label.contains("液位计") {
        &["HG/T 21584-2016", "HG/T 21588-2016", "HG/T 20592-2009"]
    } else if type_label.contains("保温") {
        &["SH/T 3098-2011", "HG/T 20583-2020"]
    } else if type_label.contains("安全阀") || type_label.contains("爆破") {
        &[
            "GB/T 12243-2021",
            "GB/T 567.1-2012",
            "TSG 21-2016",
            "HG/T 20592-2009",
        ]
    } else if type_label.contains("夹套") || type_label.contains("半管") {
        &["HG/T 20582-2020", "GB/T 150.3-2024", "GB/T 9948-2025"]
    } else if type_label.contains("搅拌") {
        &[
            "HG/T 20569-2013",
            "HG/T 21563-1995",
            "HG/T 21564-1995",
            "HG/T 20583-2020",
        ]
    } else if type_label.contains("呼吸") || type_label.contains("阻火") {
        &[
            "SY/T 0511.1-2010",
            "GB/T 13347-2010",
            "SH/T 3007-2014",
            "NB/T 47003.1-2022",
        ]
    } else if type_label.contains("衬里")
        || type_label.contains("四氟")
        || type_label.contains("衬胶")
    {
        &[
            "HG/T 20678-2023",
            "HG/T 4088-2009",
            "HG/T 4090-2022",
            "GB/T 23711.1-2019",
            "T/ZZB 0242-2017",
            "HG/T 4304-2012",
            "HG/T 20538-2016",
            "HG/T 20677-2013",
            "NB/T 10558-2021",
        ]
    } else if type_label.contains("阳极") {
        &["GB/T 4948-2002", "NB/T 10558-2021"]
    } else if type_label.contains("铭牌") || type_label.contains("接地") {
        &["TSG 21-2016", "HG/T 20583-2020"]
    } else {
        &[
            "GB/T 150.3-2024",
            "GB/T 150.1~150.4-2024",
            "NB/T 47003.1-2022",
            "HG/T 20583-2020",
            "GB/T 713.2-2023",
            "GB/T 713.7-2023",
            "GB/T 9948-2025",
            "GB/T 13296-2023",
            "NB/T 47015-2023",
        ]
    }
}

impl LegSupportRecord {
    /// 完整标准编号（含年号）与标准名称
    #[must_use]
    pub fn full_standard(&self) -> String {
        format!("{} 《容器支座 第2部分：腿式支座》", self.standard)
    }
}

impl EarLugSupportRecord {
    /// 完整标准编号（含年号）与标准名称
    #[must_use]
    pub fn full_standard(&self) -> String {
        format!("{} 《容器支座 第3部分：耳式支座》", self.standard)
    }
}

impl LiftingLugRecord {
    /// 完整标准编号（含年号）与标准名称
    #[must_use]
    pub fn full_standard(&self) -> String {
        format!("{} 《化工设备吊耳设计选用规范》", self.standard)
    }
}

impl SightGlassRecord {
    /// 完整标准编号（含年号）与标准名称
    #[must_use]
    pub fn full_standard(&self) -> String {
        if self.is_oblong {
            format!("{} 《压力容器视镜（长圆形视镜）》", self.standard)
        } else {
            format!("{} 《压力容器视镜（圆形带颈视镜）》", self.standard)
        }
    }
}

impl StudBoltCalcResult {
    /// 完整标准编号（含年号）与标准名称
    #[must_use]
    pub fn full_standard(&self) -> String {
        format!("{} 《压力容器法兰用紧固件》", self.standard)
    }
}

impl ExpansionJointStandardRecord {
    /// 完整标准编号（含年号）与标准名称
    #[must_use]
    pub fn full_standard(&self) -> String {
        format!("{} 《压力容器波形膨胀节》", self.standard)
    }
}

impl DemisterStandardRecord {
    /// 完整标准编号（含年号）与标准名称
    #[must_use]
    pub fn full_standard(&self) -> String {
        format!("{} 《丝网除沫器》", self.standard)
    }
}

#[cfg(test)]
#[path = "accessories_tests.rs"]
mod tests;
