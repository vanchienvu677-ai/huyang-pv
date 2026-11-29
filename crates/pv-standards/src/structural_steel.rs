//! 热轧型钢截面特性与理论米重标准表
//!
//! 覆盖标准：
//! - `GB/T 706-2016` 《热轧型钢》（等边角钢、槽钢、工字钢）
//! - `GB/T 11263-2017` 《热轧H型钢和剖分T型钢》
//!
//! 用于外压加强圈惯性矩 $I_x$ 校核、平台托架/梯子边梁/支腿型钢算重与选型。

use serde::{Deserialize, Serialize};

/// 热轧型钢截面大类
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum StructuralSectionKind {
    /// 等边角钢（∠b×d）
    EqualAngle,
    /// 热轧槽钢（[h）
    Channel,
    /// 热轧工字钢（Ih）
    IBeam,
    /// 热轧 H 型钢（HW / HM）
    HBeam,
}

/// 热轧型钢单条截面特性记录
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct StructuralSectionRecord {
    /// 型钢大类
    pub kind: StructuralSectionKind,
    /// 型号代号（如 `L50x5`、`[10`、`I16`、`HW150x150`）
    pub designation: &'static str,
    /// 截面高度 h（mm）
    pub height_h_mm: f64,
    /// 腿宽 / 翼缘宽 b（mm）
    pub width_b_mm: f64,
    /// 腰厚 / 腹板厚 d（mm）
    pub web_thk_mm: f64,
    /// 平均腿厚 / 翼缘厚 t（mm）
    pub flange_thk_mm: f64,
    /// 截面面积 A（cm²）
    pub area_cm2: f64,
    /// 理论米重（kg/m，按 ρ=7.85 g/cm³）
    pub weight_kg_m: f64,
    /// 强轴惯性矩 Ix（cm⁴）
    pub ix_cm4: f64,
    /// 强轴截面模量 Wx（cm³）
    pub wx_cm3: f64,
    /// 执行标准
    pub standard: &'static str,
}

/// 常用热轧型钢标准表（角钢 / 槽钢 / 工字钢 / H型钢）
pub const STRUCTURAL_SECTION_STANDARDS: &[StructuralSectionRecord] = &[
    // --- GB/T 706-2016 等边角钢 ---
    StructuralSectionRecord {
        kind: StructuralSectionKind::EqualAngle,
        designation: "L40x4",
        height_h_mm: 40.0,
        width_b_mm: 40.0,
        web_thk_mm: 4.0,
        flange_thk_mm: 4.0,
        area_cm2: 3.09,
        weight_kg_m: 2.42,
        ix_cm4: 4.58,
        wx_cm3: 1.59,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::EqualAngle,
        designation: "L50x5",
        height_h_mm: 50.0,
        width_b_mm: 50.0,
        web_thk_mm: 5.0,
        flange_thk_mm: 5.0,
        area_cm2: 4.80,
        weight_kg_m: 3.77,
        ix_cm4: 11.2,
        wx_cm3: 3.13,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::EqualAngle,
        designation: "L63x6",
        height_h_mm: 63.0,
        width_b_mm: 63.0,
        web_thk_mm: 6.0,
        flange_thk_mm: 6.0,
        area_cm2: 7.29,
        weight_kg_m: 5.72,
        ix_cm4: 27.1,
        wx_cm3: 6.00,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::EqualAngle,
        designation: "L75x6",
        height_h_mm: 75.0,
        width_b_mm: 75.0,
        web_thk_mm: 6.0,
        flange_thk_mm: 6.0,
        area_cm2: 8.80,
        weight_kg_m: 6.91,
        ix_cm4: 46.9,
        wx_cm3: 8.66,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::EqualAngle,
        designation: "L75x8",
        height_h_mm: 75.0,
        width_b_mm: 75.0,
        web_thk_mm: 8.0,
        flange_thk_mm: 8.0,
        area_cm2: 11.5,
        weight_kg_m: 9.03,
        ix_cm4: 60.2,
        wx_cm3: 11.3,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::EqualAngle,
        designation: "L90x8",
        height_h_mm: 90.0,
        width_b_mm: 90.0,
        web_thk_mm: 8.0,
        flange_thk_mm: 8.0,
        area_cm2: 13.9,
        weight_kg_m: 10.9,
        ix_cm4: 106.0,
        wx_cm3: 16.4,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::EqualAngle,
        designation: "L100x8",
        height_h_mm: 100.0,
        width_b_mm: 100.0,
        web_thk_mm: 8.0,
        flange_thk_mm: 8.0,
        area_cm2: 15.6,
        weight_kg_m: 12.3,
        ix_cm4: 147.0,
        wx_cm3: 20.4,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::EqualAngle,
        designation: "L100x10",
        height_h_mm: 100.0,
        width_b_mm: 100.0,
        web_thk_mm: 10.0,
        flange_thk_mm: 10.0,
        area_cm2: 19.3,
        weight_kg_m: 15.1,
        ix_cm4: 180.0,
        wx_cm3: 25.1,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::EqualAngle,
        designation: "L125x10",
        height_h_mm: 125.0,
        width_b_mm: 125.0,
        web_thk_mm: 10.0,
        flange_thk_mm: 10.0,
        area_cm2: 24.3,
        weight_kg_m: 19.1,
        ix_cm4: 360.0,
        wx_cm3: 39.8,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::EqualAngle,
        designation: "L125x12",
        height_h_mm: 125.0,
        width_b_mm: 125.0,
        web_thk_mm: 12.0,
        flange_thk_mm: 12.0,
        area_cm2: 28.9,
        weight_kg_m: 22.7,
        ix_cm4: 422.0,
        wx_cm3: 47.0,
        standard: "GB/T 706-2016",
    },
    // --- GB/T 706-2016 热轧槽钢 ---
    StructuralSectionRecord {
        kind: StructuralSectionKind::Channel,
        designation: "[8",
        height_h_mm: 80.0,
        width_b_mm: 43.0,
        web_thk_mm: 5.0,
        flange_thk_mm: 8.0,
        area_cm2: 10.2,
        weight_kg_m: 8.04,
        ix_cm4: 101.0,
        wx_cm3: 25.3,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::Channel,
        designation: "[10",
        height_h_mm: 100.0,
        width_b_mm: 48.0,
        web_thk_mm: 5.3,
        flange_thk_mm: 8.5,
        area_cm2: 12.7,
        weight_kg_m: 10.0,
        ix_cm4: 198.0,
        wx_cm3: 39.7,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::Channel,
        designation: "[12.6",
        height_h_mm: 126.0,
        width_b_mm: 53.0,
        web_thk_mm: 5.5,
        flange_thk_mm: 9.0,
        area_cm2: 15.7,
        weight_kg_m: 12.3,
        ix_cm4: 391.0,
        wx_cm3: 62.1,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::Channel,
        designation: "[14a",
        height_h_mm: 140.0,
        width_b_mm: 58.0,
        web_thk_mm: 6.0,
        flange_thk_mm: 9.5,
        area_cm2: 18.5,
        weight_kg_m: 14.5,
        ix_cm4: 564.0,
        wx_cm3: 80.5,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::Channel,
        designation: "[16a",
        height_h_mm: 160.0,
        width_b_mm: 63.0,
        web_thk_mm: 6.5,
        flange_thk_mm: 10.0,
        area_cm2: 22.0,
        weight_kg_m: 17.2,
        ix_cm4: 866.0,
        wx_cm3: 108.0,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::Channel,
        designation: "[18a",
        height_h_mm: 180.0,
        width_b_mm: 68.0,
        web_thk_mm: 7.0,
        flange_thk_mm: 10.5,
        area_cm2: 25.7,
        weight_kg_m: 20.2,
        ix_cm4: 1270.0,
        wx_cm3: 141.0,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::Channel,
        designation: "[20a",
        height_h_mm: 200.0,
        width_b_mm: 73.0,
        web_thk_mm: 7.0,
        flange_thk_mm: 11.0,
        area_cm2: 28.8,
        weight_kg_m: 22.6,
        ix_cm4: 1780.0,
        wx_cm3: 178.0,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::Channel,
        designation: "[25a",
        height_h_mm: 250.0,
        width_b_mm: 78.0,
        web_thk_mm: 7.0,
        flange_thk_mm: 12.0,
        area_cm2: 34.9,
        weight_kg_m: 27.4,
        ix_cm4: 3370.0,
        wx_cm3: 270.0,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::Channel,
        designation: "[28a",
        height_h_mm: 280.0,
        width_b_mm: 82.0,
        web_thk_mm: 7.5,
        flange_thk_mm: 12.5,
        area_cm2: 40.0,
        weight_kg_m: 31.4,
        ix_cm4: 4780.0,
        wx_cm3: 341.0,
        standard: "GB/T 706-2016",
    },
    // --- GB/T 706-2016 热轧工字钢 ---
    StructuralSectionRecord {
        kind: StructuralSectionKind::IBeam,
        designation: "I10",
        height_h_mm: 100.0,
        width_b_mm: 68.0,
        web_thk_mm: 4.5,
        flange_thk_mm: 7.6,
        area_cm2: 14.3,
        weight_kg_m: 11.2,
        ix_cm4: 245.0,
        wx_cm3: 49.0,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::IBeam,
        designation: "I14",
        height_h_mm: 140.0,
        width_b_mm: 80.0,
        web_thk_mm: 5.5,
        flange_thk_mm: 9.1,
        area_cm2: 21.5,
        weight_kg_m: 16.9,
        ix_cm4: 712.0,
        wx_cm3: 102.0,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::IBeam,
        designation: "I16",
        height_h_mm: 160.0,
        width_b_mm: 88.0,
        web_thk_mm: 6.0,
        flange_thk_mm: 9.9,
        area_cm2: 26.1,
        weight_kg_m: 20.5,
        ix_cm4: 1130.0,
        wx_cm3: 141.0,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::IBeam,
        designation: "I20a",
        height_h_mm: 200.0,
        width_b_mm: 100.0,
        web_thk_mm: 7.0,
        flange_thk_mm: 11.4,
        area_cm2: 35.5,
        weight_kg_m: 27.9,
        ix_cm4: 2370.0,
        wx_cm3: 237.0,
        standard: "GB/T 706-2016",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::IBeam,
        designation: "I25a",
        height_h_mm: 250.0,
        width_b_mm: 116.0,
        web_thk_mm: 8.0,
        flange_thk_mm: 13.0,
        area_cm2: 48.5,
        weight_kg_m: 38.1,
        ix_cm4: 5020.0,
        wx_cm3: 402.0,
        standard: "GB/T 706-2016",
    },
    // --- GB/T 11263-2017 热轧 H 型钢 ---
    StructuralSectionRecord {
        kind: StructuralSectionKind::HBeam,
        designation: "HW100x100",
        height_h_mm: 100.0,
        width_b_mm: 100.0,
        web_thk_mm: 6.0,
        flange_thk_mm: 8.0,
        area_cm2: 21.6,
        weight_kg_m: 16.9,
        ix_cm4: 378.0,
        wx_cm3: 75.6,
        standard: "GB/T 11263-2017",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::HBeam,
        designation: "HW150x150",
        height_h_mm: 150.0,
        width_b_mm: 150.0,
        web_thk_mm: 7.0,
        flange_thk_mm: 10.0,
        area_cm2: 39.7,
        weight_kg_m: 31.1,
        ix_cm4: 1620.0,
        wx_cm3: 216.0,
        standard: "GB/T 11263-2017",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::HBeam,
        designation: "HW200x200",
        height_h_mm: 200.0,
        width_b_mm: 200.0,
        web_thk_mm: 8.0,
        flange_thk_mm: 12.0,
        area_cm2: 63.5,
        weight_kg_m: 49.9,
        ix_cm4: 4720.0,
        wx_cm3: 472.0,
        standard: "GB/T 11263-2017",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::HBeam,
        designation: "HM200x150",
        height_h_mm: 194.0,
        width_b_mm: 150.0,
        web_thk_mm: 6.0,
        flange_thk_mm: 9.0,
        area_cm2: 38.1,
        weight_kg_m: 29.9,
        ix_cm4: 2630.0,
        wx_cm3: 271.0,
        standard: "GB/T 11263-2017",
    },
    StructuralSectionRecord {
        kind: StructuralSectionKind::HBeam,
        designation: "HM250x175",
        height_h_mm: 244.0,
        width_b_mm: 175.0,
        web_thk_mm: 7.0,
        flange_thk_mm: 11.0,
        area_cm2: 55.5,
        weight_kg_m: 43.6,
        ix_cm4: 6040.0,
        wx_cm3: 495.0,
        standard: "GB/T 11263-2017",
    },
];

/// 按型号代号（支持忽略空格、大小写与 `×`/`*`）查找热轧型钢截面特性
#[must_use]
pub fn find_structural_section(designation: &str) -> Option<&'static StructuralSectionRecord> {
    let norm: String = designation
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect::<String>()
        .replace(['×', '*'], "x")
        .replace('∠', "L")
        .to_ascii_uppercase();
    STRUCTURAL_SECTION_STANDARDS
        .iter()
        .find(|r| r.designation.to_ascii_uppercase() == norm)
}

/// 按外压加强圈所需最小惯性矩 `min_ix_cm4` 自动推荐最轻截面型钢（表内均不满足时返回 `None`，禁止静默返回强度不足截面）
#[must_use]
pub fn select_stiffening_section_by_ix(
    kind: StructuralSectionKind,
    min_ix_cm4: f64,
) -> Option<&'static StructuralSectionRecord> {
    if !min_ix_cm4.is_finite() || min_ix_cm4 < 0.0 {
        return None;
    }
    STRUCTURAL_SECTION_STANDARDS
        .iter()
        .filter(|r| r.kind == kind && r.ix_cm4 >= min_ix_cm4)
        .min_by(|a, b| a.weight_kg_m.total_cmp(&b.weight_kg_m))
}
