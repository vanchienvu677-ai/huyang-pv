//! 新疆湖阳工业设备有限公司（企业内部标准件与防腐衬里尺寸表）
//!
//! 全部数值均逐格转译自技术工艺中心原始 Excel 台账（`/02-技术工艺中心/01-标准规范`）：
//! 1. `03-防腐内衬/04-设计与通用标准/衬里尺寸要求一览表.xlsx`（DN25~DN1000，21 档）
//! 2. `02-管道管件/法兰活套尺寸标准.xlsx`（Sheet1 PN1.0/PN1.6，DN25~DN600，17 档）
//! 3. `02-管道管件/衬氟垫片.xlsx`（Sheet1 PN1.0/PN1.6，DN25~DN500，16 档）
//! 4. `04-通用与其他/02-结构件与补强支座/吊装盲板.xlsx`（Sheet1 PN1.0/1.6，DN25~DN700，18 档）
//! 5. `04-通用与其他/03-材料与防腐数据/钢管标准(胡总确认)03.02.xlsx`（DN25~DN1000，21 档）
//! 6. `04-通用与其他/02-结构件与补强支座/放净环尺寸表.xlsx`（Sheet1 PN16，15 档）
//! 7. `02-管道管件/技术_衬里管件尺寸表.xlsx`（DN25~DN1000，21 档：90°/45°弯头、三通/四通、异径管）
//!
//! 说明：
//! - 所有查表函数均采用**精确匹配**，未收录规格返回 `None`，严禁静默降档或臆造插值。
//! - `吊装盲板.xlsx` Sheet2 中 DN600 外径存在原表笔误（`8330`）、`钢管标准(胡总确认)03.02.xlsx` 中 DN1200 国标外径存在原表笔误（`1020`），待技术工艺中心核准后再补充（TODO）。

use serde::{Deserialize, Serialize};

/// 湖阳防腐衬里与接管下料余量标准规格（`衬里尺寸要求一览表.xlsx`）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LiningThicknessSpec {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 衬 PO 管道壁厚（mm）
    pub po_pipe_mm: f64,
    /// 衬 PO 法兰面厚（mm）
    pub po_face_mm: f64,
    /// 模压四氟（PTFE）管道壁厚（mm）
    pub ptfe_mold_pipe_mm: f64,
    /// 模压四氟（PTFE）法兰面厚（mm）
    pub ptfe_mold_face_mm: f64,
    /// 自动焊下料余量（mm；DN25~DN50 原表标注 `/` 不适用，记为 `None`）
    pub cut_auto_weld_mm: Option<f64>,
    /// 手工水平焊下料余量（mm）
    pub cut_manual_horiz_mm: f64,
    /// 手工焊下料余量（mm）
    pub cut_manual_weld_mm: f64,
}

/// 湖阳衬里尺寸要求一览表（DN25~DN1000，共 21 档）
pub const HUYANG_LINING_THICKNESS_SPECS: &[LiningThicknessSpec] = &[
    LiningThicknessSpec {
        dn_mm: 25,
        po_pipe_mm: 3.0,
        po_face_mm: 3.0,
        ptfe_mold_pipe_mm: 5.0,
        ptfe_mold_face_mm: 8.0,
        cut_auto_weld_mm: None,
        cut_manual_horiz_mm: 5.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 32,
        po_pipe_mm: 3.0,
        po_face_mm: 3.0,
        ptfe_mold_pipe_mm: 5.0,
        ptfe_mold_face_mm: 8.0,
        cut_auto_weld_mm: None,
        cut_manual_horiz_mm: 5.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 40,
        po_pipe_mm: 3.0,
        po_face_mm: 3.0,
        ptfe_mold_pipe_mm: 5.0,
        ptfe_mold_face_mm: 8.0,
        cut_auto_weld_mm: None,
        cut_manual_horiz_mm: 5.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 50,
        po_pipe_mm: 3.0,
        po_face_mm: 3.0,
        ptfe_mold_pipe_mm: 5.0,
        ptfe_mold_face_mm: 8.0,
        cut_auto_weld_mm: None,
        cut_manual_horiz_mm: 5.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 65,
        po_pipe_mm: 3.0,
        po_face_mm: 3.0,
        ptfe_mold_pipe_mm: 5.0,
        ptfe_mold_face_mm: 10.0,
        cut_auto_weld_mm: Some(5.0),
        cut_manual_horiz_mm: 5.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 80,
        po_pipe_mm: 3.0,
        po_face_mm: 3.0,
        ptfe_mold_pipe_mm: 6.0,
        ptfe_mold_face_mm: 10.0,
        cut_auto_weld_mm: Some(5.0),
        cut_manual_horiz_mm: 5.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 100,
        po_pipe_mm: 4.0,
        po_face_mm: 4.0,
        ptfe_mold_pipe_mm: 6.0,
        ptfe_mold_face_mm: 10.0,
        cut_auto_weld_mm: Some(5.0),
        cut_manual_horiz_mm: 5.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 125,
        po_pipe_mm: 4.0,
        po_face_mm: 4.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 12.0,
        cut_auto_weld_mm: Some(5.0),
        cut_manual_horiz_mm: 5.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 150,
        po_pipe_mm: 5.0,
        po_face_mm: 5.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 12.0,
        cut_auto_weld_mm: Some(5.0),
        cut_manual_horiz_mm: 5.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 200,
        po_pipe_mm: 6.0,
        po_face_mm: 6.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 12.0,
        cut_auto_weld_mm: Some(8.0),
        cut_manual_horiz_mm: 5.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 250,
        po_pipe_mm: 6.0,
        po_face_mm: 6.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 15.0,
        cut_auto_weld_mm: Some(8.0),
        cut_manual_horiz_mm: 7.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 300,
        po_pipe_mm: 7.0,
        po_face_mm: 7.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 15.0,
        cut_auto_weld_mm: Some(8.0),
        cut_manual_horiz_mm: 7.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 350,
        po_pipe_mm: 7.0,
        po_face_mm: 7.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 15.0,
        cut_auto_weld_mm: Some(8.0),
        cut_manual_horiz_mm: 7.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 400,
        po_pipe_mm: 8.0,
        po_face_mm: 8.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 17.0,
        cut_auto_weld_mm: Some(10.0),
        cut_manual_horiz_mm: 7.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 450,
        po_pipe_mm: 8.0,
        po_face_mm: 8.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 17.0,
        cut_auto_weld_mm: Some(10.0),
        cut_manual_horiz_mm: 8.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 500,
        po_pipe_mm: 8.0,
        po_face_mm: 10.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 20.0,
        cut_auto_weld_mm: Some(10.0),
        cut_manual_horiz_mm: 8.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 600,
        po_pipe_mm: 8.0,
        po_face_mm: 10.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 20.0,
        cut_auto_weld_mm: Some(10.0),
        cut_manual_horiz_mm: 8.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 700,
        po_pipe_mm: 10.0,
        po_face_mm: 10.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 20.0,
        cut_auto_weld_mm: Some(10.0),
        cut_manual_horiz_mm: 10.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 800,
        po_pipe_mm: 10.0,
        po_face_mm: 10.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 20.0,
        cut_auto_weld_mm: Some(10.0),
        cut_manual_horiz_mm: 10.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 900,
        po_pipe_mm: 10.0,
        po_face_mm: 10.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 20.0,
        cut_auto_weld_mm: Some(10.0),
        cut_manual_horiz_mm: 10.0,
        cut_manual_weld_mm: 5.0,
    },
    LiningThicknessSpec {
        dn_mm: 1000,
        po_pipe_mm: 10.0,
        po_face_mm: 10.0,
        ptfe_mold_pipe_mm: 8.0,
        ptfe_mold_face_mm: 20.0,
        cut_auto_weld_mm: Some(10.0),
        cut_manual_horiz_mm: 10.0,
        cut_manual_weld_mm: 5.0,
    },
];

/// 湖阳法兰活套环尺寸标准（`法兰活套尺寸标准.xlsx`，Sheet1 PN1.0 / PN1.6）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LooseFlangeRingSpec {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 等静压活套外径（mm）
    pub od_isostatic_mm: f64,
    /// 直管/常规活套外径（mm）
    pub od_straight_mm: f64,
    /// 活套内径（mm）
    pub id_mm: f64,
    /// 活套环厚度（mm）
    pub thickness_mm: f64,
    /// 配套无凸台法兰厚度参考（mm）
    pub flange_no_boss_note_mm: f64,
}

/// 湖阳法兰活套尺寸标准表（PN1.0 / PN1.6，DN25~DN600，共 17 档）
pub const HUYANG_LOOSE_FLANGE_RING_SPECS: &[LooseFlangeRingSpec] = &[
    LooseFlangeRingSpec {
        dn_mm: 25,
        od_isostatic_mm: 70.0,
        od_straight_mm: 68.0,
        id_mm: 33.0,
        thickness_mm: 14.0,
        flange_no_boss_note_mm: 14.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 32,
        od_isostatic_mm: 81.0,
        od_straight_mm: 78.0,
        id_mm: 39.0,
        thickness_mm: 14.0,
        flange_no_boss_note_mm: 16.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 40,
        od_isostatic_mm: 91.0,
        od_straight_mm: 88.0,
        id_mm: 46.0,
        thickness_mm: 14.0,
        flange_no_boss_note_mm: 16.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 50,
        od_isostatic_mm: 106.0,
        od_straight_mm: 102.0,
        id_mm: 59.0,
        thickness_mm: 16.0,
        flange_no_boss_note_mm: 18.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 65,
        od_isostatic_mm: 126.0,
        od_straight_mm: 122.0,
        id_mm: 78.0,
        thickness_mm: 16.0,
        flange_no_boss_note_mm: 18.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 80,
        od_isostatic_mm: 141.0,
        od_straight_mm: 138.0,
        id_mm: 91.0,
        thickness_mm: 16.0,
        flange_no_boss_note_mm: 18.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 100,
        od_isostatic_mm: 161.0,
        od_straight_mm: 158.0,
        id_mm: 110.0,
        thickness_mm: 18.0,
        flange_no_boss_note_mm: 20.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 125,
        od_isostatic_mm: 191.0,
        od_straight_mm: 188.0,
        id_mm: 135.0,
        thickness_mm: 18.0,
        flange_no_boss_note_mm: 20.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 150,
        od_isostatic_mm: 217.0,
        od_straight_mm: 212.0,
        id_mm: 161.0,
        thickness_mm: 20.0,
        flange_no_boss_note_mm: 22.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 200,
        od_isostatic_mm: 272.0,
        od_straight_mm: 268.0,
        id_mm: 222.0,
        thickness_mm: 20.0,
        flange_no_boss_note_mm: 22.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 250,
        od_isostatic_mm: 327.0,
        od_straight_mm: 320.0,
        id_mm: 276.0,
        thickness_mm: 22.0,
        flange_no_boss_note_mm: 24.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 300,
        od_isostatic_mm: 377.0,
        od_straight_mm: 370.0,
        id_mm: 328.0,
        thickness_mm: 22.0,
        flange_no_boss_note_mm: 26.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 350,
        od_isostatic_mm: 437.0,
        od_straight_mm: 430.0,
        id_mm: 381.0,
        thickness_mm: 22.0,
        flange_no_boss_note_mm: 28.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 400,
        od_isostatic_mm: 488.0,
        od_straight_mm: 482.0,
        id_mm: 430.0,
        thickness_mm: 24.0,
        flange_no_boss_note_mm: 30.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 450,
        od_isostatic_mm: 538.0,
        od_straight_mm: 532.0,
        id_mm: 485.0,
        thickness_mm: 24.0,
        flange_no_boss_note_mm: 33.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 500,
        od_isostatic_mm: 593.0,
        od_straight_mm: 585.0,
        id_mm: 535.0,
        thickness_mm: 26.0,
        flange_no_boss_note_mm: 36.0,
    },
    LooseFlangeRingSpec {
        dn_mm: 600,
        od_isostatic_mm: 694.0,
        od_straight_mm: 685.0,
        id_mm: 636.0,
        thickness_mm: 26.0,
        flange_no_boss_note_mm: 40.0,
    },
];

/// 湖阳衬氟法兰垫片尺寸标准（`衬氟垫片.xlsx`，Sheet1 PN1.0 / PN1.6 相同）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PtfeGasketSpec {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 垫片内径 d（mm）
    pub id_mm: f64,
    /// 垫片外径 D（mm）
    pub od_mm: f64,
}

/// 湖阳衬氟垫片标准表（PN1.0 / PN1.6，DN25~DN500，共 16 档）
pub const HUYANG_PTFE_GASKET_SPECS: &[PtfeGasketSpec] = &[
    PtfeGasketSpec {
        dn_mm: 25,
        id_mm: 32.0,
        od_mm: 68.0,
    },
    PtfeGasketSpec {
        dn_mm: 32,
        id_mm: 38.0,
        od_mm: 79.0,
    },
    PtfeGasketSpec {
        dn_mm: 40,
        id_mm: 45.0,
        od_mm: 89.0,
    },
    PtfeGasketSpec {
        dn_mm: 50,
        id_mm: 57.0,
        od_mm: 104.0,
    },
    PtfeGasketSpec {
        dn_mm: 65,
        id_mm: 75.0,
        od_mm: 124.0,
    },
    PtfeGasketSpec {
        dn_mm: 80,
        id_mm: 90.0,
        od_mm: 139.0,
    },
    PtfeGasketSpec {
        dn_mm: 100,
        id_mm: 110.0,
        od_mm: 159.0,
    },
    PtfeGasketSpec {
        dn_mm: 125,
        id_mm: 130.0,
        od_mm: 189.0,
    },
    PtfeGasketSpec {
        dn_mm: 150,
        id_mm: 160.0,
        od_mm: 214.0,
    },
    PtfeGasketSpec {
        dn_mm: 200,
        id_mm: 220.0,
        od_mm: 269.0,
    },
    PtfeGasketSpec {
        dn_mm: 250,
        id_mm: 270.0,
        od_mm: 324.0,
    },
    PtfeGasketSpec {
        dn_mm: 300,
        id_mm: 325.0,
        od_mm: 374.0,
    },
    PtfeGasketSpec {
        dn_mm: 350,
        id_mm: 375.0,
        od_mm: 434.0,
    },
    PtfeGasketSpec {
        dn_mm: 400,
        id_mm: 425.0,
        od_mm: 486.0,
    },
    PtfeGasketSpec {
        dn_mm: 450,
        id_mm: 480.0,
        od_mm: 536.0,
    },
    PtfeGasketSpec {
        dn_mm: 500,
        id_mm: 530.0,
        od_mm: 591.0,
    },
];

/// 湖阳吊装盲板尺寸标准（`吊装盲板.xlsx`，Sheet1 PN1.0 / PN1.6）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LiftingBlindSpec {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 螺栓孔中心圆直径 K（mm）
    pub bcd_mm: f64,
    /// 螺栓孔直径 L（mm）
    pub bolt_hole_mm: f64,
    /// 螺栓孔数量 n
    pub bolt_count: u32,
    /// 盲板外径 D（mm）
    pub od_mm: f64,
    /// 盲板厚度 δ（mm）
    pub thickness_mm: f64,
}

/// 湖阳吊装盲板标准表（PN1.0 / PN1.6，DN25~DN700，共 18 档；Sheet2 含 DN600 原表笔误 8330 暂未收录，TODO）
pub const HUYANG_LIFTING_BLIND_SPECS: &[LiftingBlindSpec] = &[
    LiftingBlindSpec {
        dn_mm: 25,
        bcd_mm: 85.0,
        bolt_hole_mm: 10.0,
        bolt_count: 4,
        od_mm: 105.0,
        thickness_mm: 6.0,
    },
    LiftingBlindSpec {
        dn_mm: 32,
        bcd_mm: 100.0,
        bolt_hole_mm: 14.0,
        bolt_count: 4,
        od_mm: 130.0,
        thickness_mm: 6.0,
    },
    LiftingBlindSpec {
        dn_mm: 40,
        bcd_mm: 110.0,
        bolt_hole_mm: 14.0,
        bolt_count: 4,
        od_mm: 140.0,
        thickness_mm: 6.0,
    },
    LiftingBlindSpec {
        dn_mm: 50,
        bcd_mm: 125.0,
        bolt_hole_mm: 14.0,
        bolt_count: 4,
        od_mm: 150.0,
        thickness_mm: 6.0,
    },
    LiftingBlindSpec {
        dn_mm: 65,
        bcd_mm: 145.0,
        bolt_hole_mm: 14.0,
        bolt_count: 4,
        od_mm: 175.0,
        thickness_mm: 6.0,
    },
    LiftingBlindSpec {
        dn_mm: 80,
        bcd_mm: 160.0,
        bolt_hole_mm: 14.0,
        bolt_count: 4,
        od_mm: 190.0,
        thickness_mm: 6.0,
    },
    LiftingBlindSpec {
        dn_mm: 100,
        bcd_mm: 180.0,
        bolt_hole_mm: 14.0,
        bolt_count: 4,
        od_mm: 205.0,
        thickness_mm: 6.0,
    },
    LiftingBlindSpec {
        dn_mm: 125,
        bcd_mm: 210.0,
        bolt_hole_mm: 14.0,
        bolt_count: 4,
        od_mm: 245.0,
        thickness_mm: 6.0,
    },
    LiftingBlindSpec {
        dn_mm: 150,
        bcd_mm: 240.0,
        bolt_hole_mm: 18.0,
        bolt_count: 4,
        od_mm: 275.0,
        thickness_mm: 6.0,
    },
    LiftingBlindSpec {
        dn_mm: 200,
        bcd_mm: 295.0,
        bolt_hole_mm: 18.0,
        bolt_count: 4,
        od_mm: 330.0,
        thickness_mm: 8.0,
    },
    LiftingBlindSpec {
        dn_mm: 250,
        bcd_mm: 350.0,
        bolt_hole_mm: 18.0,
        bolt_count: 4,
        od_mm: 385.0,
        thickness_mm: 8.0,
    },
    LiftingBlindSpec {
        dn_mm: 300,
        bcd_mm: 400.0,
        bolt_hole_mm: 18.0,
        bolt_count: 4,
        od_mm: 435.0,
        thickness_mm: 8.0,
    },
    LiftingBlindSpec {
        dn_mm: 350,
        bcd_mm: 460.0,
        bolt_hole_mm: 18.0,
        bolt_count: 4,
        od_mm: 495.0,
        thickness_mm: 8.0,
    },
    LiftingBlindSpec {
        dn_mm: 400,
        bcd_mm: 515.0,
        bolt_hole_mm: 22.0,
        bolt_count: 4,
        od_mm: 555.0,
        thickness_mm: 8.0,
    },
    LiftingBlindSpec {
        dn_mm: 450,
        bcd_mm: 565.0,
        bolt_hole_mm: 22.0,
        bolt_count: 8,
        od_mm: 610.0,
        thickness_mm: 10.0,
    },
    LiftingBlindSpec {
        dn_mm: 500,
        bcd_mm: 620.0,
        bolt_hole_mm: 22.0,
        bolt_count: 8,
        od_mm: 664.0,
        thickness_mm: 10.0,
    },
    LiftingBlindSpec {
        dn_mm: 600,
        bcd_mm: 725.0,
        bolt_hole_mm: 26.0,
        bolt_count: 8,
        od_mm: 775.0,
        thickness_mm: 10.0,
    },
    LiftingBlindSpec {
        dn_mm: 700,
        bcd_mm: 840.0,
        bolt_hole_mm: 26.0,
        bolt_count: 8,
        od_mm: 890.0,
        thickness_mm: 10.0,
    },
];

/// 按公称直径精确查询湖阳衬里尺寸与下料余量（表外 DN 返回 `None`）
#[must_use]
pub fn find_huyang_lining_thickness(dn_mm: u32) -> Option<&'static LiningThicknessSpec> {
    HUYANG_LINING_THICKNESS_SPECS
        .iter()
        .find(|r| r.dn_mm == dn_mm)
}

/// 按公称直径精确查询湖阳 PN1.0/PN1.6 法兰活套环尺寸（表外 DN 返回 `None`）
#[must_use]
pub fn find_huyang_loose_flange_ring(dn_mm: u32) -> Option<&'static LooseFlangeRingSpec> {
    HUYANG_LOOSE_FLANGE_RING_SPECS
        .iter()
        .find(|r| r.dn_mm == dn_mm)
}

/// 按公称直径精确查询湖阳 PN1.0/PN1.6 衬氟垫片尺寸（表外 DN 返回 `None`）
#[must_use]
pub fn find_huyang_ptfe_gasket(dn_mm: u32) -> Option<&'static PtfeGasketSpec> {
    HUYANG_PTFE_GASKET_SPECS.iter().find(|r| r.dn_mm == dn_mm)
}

/// 按公称直径精确查询湖阳 PN1.0/PN1.6 吊装盲板尺寸（表外 DN 返回 `None`）
#[must_use]
pub fn find_huyang_lifting_blind(dn_mm: u32) -> Option<&'static LiftingBlindSpec> {
    HUYANG_LIFTING_BLIND_SPECS.iter().find(|r| r.dn_mm == dn_mm)
}

/// 湖阳确认钢管与内衬四氟管匹配标准（`钢管标准(胡总确认)03.02.xlsx`，DN25~DN1000）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ConfirmedPipeLinerSpec {
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 美标钢管外径（mm）
    pub asme_steel_od_mm: f64,
    /// 美标钢管壁厚（mm）
    pub asme_steel_thk_mm: f64,
    /// 国标钢管外径（mm）
    pub gb_steel_od_mm: f64,
    /// 国标钢管壁厚（mm）
    pub gb_steel_thk_mm: f64,
    /// 内衬四氟管美标外径（mm；DN600 及以上原表为 `/` 记为 `None`）
    pub ptfe_asme_od_mm: Option<f64>,
    /// 内衬四氟管国标外径（mm；DN600 及以上原表为 `/` 记为 `None`）
    pub ptfe_gb_od_mm: Option<f64>,
    /// 内衬四氟管壁厚（mm；DN600 及以上原表为 `/` 记为 `None`）
    pub ptfe_thk_mm: Option<f64>,
}

/// 湖阳确认钢管与内衬四氟管标准表（DN25~DN1000，共 21 档；DN1200 国标外径原表笔误 1020 暂未收录，TODO）
pub const HUYANG_CONFIRMED_PIPE_LINER_SPECS: &[ConfirmedPipeLinerSpec] = &[
    ConfirmedPipeLinerSpec {
        dn_mm: 25,
        asme_steel_od_mm: 34.0,
        asme_steel_thk_mm: 3.5,
        gb_steel_od_mm: 32.0,
        gb_steel_thk_mm: 3.0,
        ptfe_asme_od_mm: Some(27.0),
        ptfe_gb_od_mm: Some(26.0),
        ptfe_thk_mm: Some(2.5),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 32,
        asme_steel_od_mm: 42.0,
        asme_steel_thk_mm: 3.0,
        gb_steel_od_mm: 38.0,
        gb_steel_thk_mm: 3.0,
        ptfe_asme_od_mm: Some(36.0),
        ptfe_gb_od_mm: Some(32.0),
        ptfe_thk_mm: Some(2.5),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 40,
        asme_steel_od_mm: 48.0,
        asme_steel_thk_mm: 3.0,
        gb_steel_od_mm: 45.0,
        gb_steel_thk_mm: 3.0,
        ptfe_asme_od_mm: Some(42.0),
        ptfe_gb_od_mm: Some(39.0),
        ptfe_thk_mm: Some(2.5),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 50,
        asme_steel_od_mm: 60.0,
        asme_steel_thk_mm: 3.5,
        gb_steel_od_mm: 57.0,
        gb_steel_thk_mm: 3.5,
        ptfe_asme_od_mm: Some(53.0),
        ptfe_gb_od_mm: Some(50.0),
        ptfe_thk_mm: Some(2.5),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 65,
        asme_steel_od_mm: 76.0,
        asme_steel_thk_mm: 4.0,
        gb_steel_od_mm: 76.0,
        gb_steel_thk_mm: 3.5,
        ptfe_asme_od_mm: Some(68.0),
        ptfe_gb_od_mm: Some(69.0),
        ptfe_thk_mm: Some(3.0),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 80,
        asme_steel_od_mm: 89.0,
        asme_steel_thk_mm: 4.0,
        gb_steel_od_mm: 89.0,
        gb_steel_thk_mm: 4.0,
        ptfe_asme_od_mm: Some(81.0),
        ptfe_gb_od_mm: Some(81.0),
        ptfe_thk_mm: Some(3.0),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 100,
        asme_steel_od_mm: 114.0,
        asme_steel_thk_mm: 5.0,
        gb_steel_od_mm: 108.0,
        gb_steel_thk_mm: 4.0,
        ptfe_asme_od_mm: Some(104.0),
        ptfe_gb_od_mm: Some(100.0),
        ptfe_thk_mm: Some(3.0),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 125,
        asme_steel_od_mm: 140.0,
        asme_steel_thk_mm: 5.0,
        gb_steel_od_mm: 133.0,
        gb_steel_thk_mm: 4.5,
        ptfe_asme_od_mm: Some(130.0),
        ptfe_gb_od_mm: Some(124.0),
        ptfe_thk_mm: Some(3.0),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 150,
        asme_steel_od_mm: 168.0,
        asme_steel_thk_mm: 5.0,
        gb_steel_od_mm: 159.0,
        gb_steel_thk_mm: 5.0,
        ptfe_asme_od_mm: Some(158.0),
        ptfe_gb_od_mm: Some(149.0),
        ptfe_thk_mm: Some(4.0),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 200,
        asme_steel_od_mm: 219.0,
        asme_steel_thk_mm: 6.0,
        gb_steel_od_mm: 219.0,
        gb_steel_thk_mm: 6.0,
        ptfe_asme_od_mm: Some(206.0),
        ptfe_gb_od_mm: Some(206.0),
        ptfe_thk_mm: Some(5.0),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 250,
        asme_steel_od_mm: 273.0,
        asme_steel_thk_mm: 7.0,
        gb_steel_od_mm: 273.0,
        gb_steel_thk_mm: 7.0,
        ptfe_asme_od_mm: Some(258.0),
        ptfe_gb_od_mm: Some(258.0),
        ptfe_thk_mm: Some(5.0),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 300,
        asme_steel_od_mm: 325.0,
        asme_steel_thk_mm: 7.0,
        gb_steel_od_mm: 325.0,
        gb_steel_thk_mm: 7.0,
        ptfe_asme_od_mm: Some(310.0),
        ptfe_gb_od_mm: Some(310.0),
        ptfe_thk_mm: Some(5.0),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 350,
        asme_steel_od_mm: 356.0,
        asme_steel_thk_mm: 8.0,
        gb_steel_od_mm: 377.0,
        gb_steel_thk_mm: 8.0,
        ptfe_asme_od_mm: Some(338.0),
        ptfe_gb_od_mm: Some(359.0),
        ptfe_thk_mm: Some(5.0),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 400,
        asme_steel_od_mm: 406.0,
        asme_steel_thk_mm: 9.5,
        gb_steel_od_mm: 426.0,
        gb_steel_thk_mm: 8.0,
        ptfe_asme_od_mm: Some(385.0),
        ptfe_gb_od_mm: Some(408.0),
        ptfe_thk_mm: Some(5.0),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 450,
        asme_steel_od_mm: 457.0,
        asme_steel_thk_mm: 9.5,
        gb_steel_od_mm: 478.0,
        gb_steel_thk_mm: 8.0,
        ptfe_asme_od_mm: Some(436.0),
        ptfe_gb_od_mm: Some(460.0),
        ptfe_thk_mm: Some(5.0),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 500,
        asme_steel_od_mm: 508.0,
        asme_steel_thk_mm: 10.0,
        gb_steel_od_mm: 530.0,
        gb_steel_thk_mm: 9.0,
        ptfe_asme_od_mm: Some(486.0),
        ptfe_gb_od_mm: Some(510.0),
        ptfe_thk_mm: Some(6.0),
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 600,
        asme_steel_od_mm: 610.0,
        asme_steel_thk_mm: 10.0,
        gb_steel_od_mm: 630.0,
        gb_steel_thk_mm: 10.0,
        ptfe_asme_od_mm: None,
        ptfe_gb_od_mm: None,
        ptfe_thk_mm: None,
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 700,
        asme_steel_od_mm: 711.0,
        asme_steel_thk_mm: 10.0,
        gb_steel_od_mm: 720.0,
        gb_steel_thk_mm: 10.0,
        ptfe_asme_od_mm: None,
        ptfe_gb_od_mm: None,
        ptfe_thk_mm: None,
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 800,
        asme_steel_od_mm: 813.0,
        asme_steel_thk_mm: 10.0,
        gb_steel_od_mm: 820.0,
        gb_steel_thk_mm: 10.0,
        ptfe_asme_od_mm: None,
        ptfe_gb_od_mm: None,
        ptfe_thk_mm: None,
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 900,
        asme_steel_od_mm: 914.0,
        asme_steel_thk_mm: 10.0,
        gb_steel_od_mm: 920.0,
        gb_steel_thk_mm: 10.0,
        ptfe_asme_od_mm: None,
        ptfe_gb_od_mm: None,
        ptfe_thk_mm: None,
    },
    ConfirmedPipeLinerSpec {
        dn_mm: 1000,
        asme_steel_od_mm: 1016.0,
        asme_steel_thk_mm: 10.0,
        gb_steel_od_mm: 1020.0,
        gb_steel_thk_mm: 10.0,
        ptfe_asme_od_mm: None,
        ptfe_gb_od_mm: None,
        ptfe_thk_mm: None,
    },
];

/// 湖阳放净环 / 衬里仪表三通尺寸标准（`放净环尺寸表.xlsx`，Sheet1 PN16）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct DrainRingSpec {
    /// 衬里工艺（`"PO"` 或 `"PTFE"`）
    pub lining: &'static str,
    /// 主管公称直径 DN（mm）
    pub main_dn_mm: u32,
    /// 支管公称直径 DN（mm）
    pub branch_dn_mm: u32,
    pub d1_mm: f64,
    pub d2_mm: f64,
    pub d3_mm: f64,
    pub h4_mm: f64,
    pub length_l_mm: f64,
    pub face_thk_mm: f64,
    pub steel_od_mm: f64,
    pub steel_thk_mm: f64,
}

/// 湖阳 PN16 放净环 / 衬里仪表三通标准表（共 15 档；DN500 原表 `615改为622` 按修订值 622 收录）
pub const HUYANG_DRAIN_RING_SPECS: &[DrainRingSpec] = &[
    DrainRingSpec {
        lining: "PO",
        main_dn_mm: 50,
        branch_dn_mm: 25,
        d1_mm: 34.0,
        d2_mm: 50.0,
        d3_mm: 105.0,
        h4_mm: 74.0,
        length_l_mm: 80.0,
        face_thk_mm: 3.0,
        steel_od_mm: 57.0,
        steel_thk_mm: 3.5,
    },
    DrainRingSpec {
        lining: "PO",
        main_dn_mm: 100,
        branch_dn_mm: 25,
        d1_mm: 34.0,
        d2_mm: 100.0,
        d3_mm: 160.0,
        h4_mm: 72.0,
        length_l_mm: 80.0,
        face_thk_mm: 4.0,
        steel_od_mm: 108.0,
        steel_thk_mm: 4.0,
    },
    DrainRingSpec {
        lining: "PO",
        main_dn_mm: 150,
        branch_dn_mm: 25,
        d1_mm: 34.0,
        d2_mm: 149.0,
        d3_mm: 215.0,
        h4_mm: 70.0,
        length_l_mm: 80.0,
        face_thk_mm: 5.0,
        steel_od_mm: 159.0,
        steel_thk_mm: 5.0,
    },
    DrainRingSpec {
        lining: "PO",
        main_dn_mm: 200,
        branch_dn_mm: 25,
        d1_mm: 34.0,
        d2_mm: 207.0,
        d3_mm: 270.0,
        h4_mm: 68.0,
        length_l_mm: 80.0,
        face_thk_mm: 6.0,
        steel_od_mm: 219.0,
        steel_thk_mm: 6.0,
    },
    DrainRingSpec {
        lining: "PTFE",
        main_dn_mm: 50,
        branch_dn_mm: 25,
        d1_mm: 47.0,
        d2_mm: 50.0,
        d3_mm: 105.0,
        h4_mm: 80.0,
        length_l_mm: 100.0,
        face_thk_mm: 10.0,
        steel_od_mm: 57.0,
        steel_thk_mm: 3.5,
    },
    DrainRingSpec {
        lining: "PTFE",
        main_dn_mm: 80,
        branch_dn_mm: 25,
        d1_mm: 47.0,
        d2_mm: 81.0,
        d3_mm: 140.0,
        h4_mm: 80.0,
        length_l_mm: 100.0,
        face_thk_mm: 10.0,
        steel_od_mm: 89.0,
        steel_thk_mm: 4.0,
    },
    DrainRingSpec {
        lining: "PTFE",
        main_dn_mm: 100,
        branch_dn_mm: 25,
        d1_mm: 47.0,
        d2_mm: 100.0,
        d3_mm: 160.0,
        h4_mm: 80.0,
        length_l_mm: 100.0,
        face_thk_mm: 10.0,
        steel_od_mm: 108.0,
        steel_thk_mm: 4.0,
    },
    DrainRingSpec {
        lining: "PTFE",
        main_dn_mm: 150,
        branch_dn_mm: 25,
        d1_mm: 47.0,
        d2_mm: 149.0,
        d3_mm: 215.0,
        h4_mm: 80.0,
        length_l_mm: 100.0,
        face_thk_mm: 10.0,
        steel_od_mm: 159.0,
        steel_thk_mm: 5.0,
    },
    DrainRingSpec {
        lining: "PTFE",
        main_dn_mm: 200,
        branch_dn_mm: 25,
        d1_mm: 47.0,
        d2_mm: 207.0,
        d3_mm: 270.0,
        h4_mm: 70.0,
        length_l_mm: 100.0,
        face_thk_mm: 15.0,
        steel_od_mm: 219.0,
        steel_thk_mm: 6.0,
    },
    DrainRingSpec {
        lining: "PTFE",
        main_dn_mm: 250,
        branch_dn_mm: 25,
        d1_mm: 47.0,
        d2_mm: 259.0,
        d3_mm: 325.0,
        h4_mm: 70.0,
        length_l_mm: 100.0,
        face_thk_mm: 15.0,
        steel_od_mm: 273.0,
        steel_thk_mm: 7.0,
    },
    DrainRingSpec {
        lining: "PTFE",
        main_dn_mm: 250,
        branch_dn_mm: 40,
        d1_mm: 47.0,
        d2_mm: 259.0,
        d3_mm: 325.0,
        h4_mm: 70.0,
        length_l_mm: 100.0,
        face_thk_mm: 15.0,
        steel_od_mm: 273.0,
        steel_thk_mm: 7.0,
    },
    DrainRingSpec {
        lining: "PTFE",
        main_dn_mm: 300,
        branch_dn_mm: 25,
        d1_mm: 47.0,
        d2_mm: 311.0,
        d3_mm: 380.0,
        h4_mm: 70.0,
        length_l_mm: 100.0,
        face_thk_mm: 15.0,
        steel_od_mm: 325.0,
        steel_thk_mm: 7.0,
    },
    DrainRingSpec {
        lining: "PTFE",
        main_dn_mm: 300,
        branch_dn_mm: 40,
        d1_mm: 47.0,
        d2_mm: 311.0,
        d3_mm: 380.0,
        h4_mm: 70.0,
        length_l_mm: 100.0,
        face_thk_mm: 15.0,
        steel_od_mm: 325.0,
        steel_thk_mm: 7.0,
    },
    DrainRingSpec {
        lining: "PTFE",
        main_dn_mm: 500,
        branch_dn_mm: 25,
        d1_mm: 47.0,
        d2_mm: 512.0,
        d3_mm: 622.0,
        h4_mm: 80.0,
        length_l_mm: 120.0,
        face_thk_mm: 20.0,
        steel_od_mm: 530.0,
        steel_thk_mm: 9.0,
    },
    DrainRingSpec {
        lining: "PTFE",
        main_dn_mm: 500,
        branch_dn_mm: 50,
        d1_mm: 59.0,
        d2_mm: 512.0,
        d3_mm: 622.0,
        h4_mm: 90.0,
        length_l_mm: 130.0,
        face_thk_mm: 20.0,
        steel_od_mm: 530.0,
        steel_thk_mm: 9.0,
    },
];

/// 按公称直径精确查询湖阳确认钢管与内衬四氟管匹配尺寸（表外 DN 返回 `None`）
#[must_use]
pub fn find_huyang_confirmed_pipe_liner(dn_mm: u32) -> Option<&'static ConfirmedPipeLinerSpec> {
    HUYANG_CONFIRMED_PIPE_LINER_SPECS
        .iter()
        .find(|r| r.dn_mm == dn_mm)
}

/// 按衬里工艺与主/支管 DN 精确查询湖阳 PN16 放净环尺寸（表外返回 `None`）
#[must_use]
pub fn find_huyang_drain_ring(
    lining: &str,
    main_dn_mm: u32,
    branch_dn_mm: u32,
) -> Option<&'static DrainRingSpec> {
    let key = lining.trim().to_ascii_uppercase();
    HUYANG_DRAIN_RING_SPECS.iter().find(|r| {
        r.lining.eq_ignore_ascii_case(&key)
            && r.main_dn_mm == main_dn_mm
            && r.branch_dn_mm == branch_dn_mm
    })
}

/// 湖阳衬里管件（90°/45°弯头、三通/四通、异径管）标准尺寸（`技术_衬里管件尺寸表.xlsx`）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LinedFittingSpec {
    /// 公称通径 DN（mm）
    pub dn_mm: u32,
    /// 90° 弯头中心至端面 A（mm；DN600 及以上按短半径构型）
    pub elbow90_center_to_face_a_mm: f64,
    /// 45° 弯头中心至端面 B（mm）
    pub elbow45_center_to_face_b_mm: f64,
    /// 三通 / 四通中心至端面 C（mm）
    pub tee_cross_center_to_face_c_mm: f64,
    /// 同心 / 偏心异径管端面至端面 H（mm）
    pub reducer_face_to_face_h_mm: f64,
    /// 钢衬 PO 管件内/端面衬厚（mm）
    pub po_lining_thk_mm: f64,
    /// 衬氟直管端面厚度（mm）
    pub ptfe_straight_face_thk_mm: f64,
    /// 衬氟弯头端面厚度（mm；原表 DN450 与 DN600 及以上留空记为 `None`）
    pub ptfe_elbow_face_thk_mm: Option<f64>,
}

/// 湖阳衬里管件标准尺寸表（DN25~DN1000，共 21 档）
pub const HUYANG_LINED_FITTING_SPECS: &[LinedFittingSpec] = &[
    LinedFittingSpec {
        dn_mm: 25,
        elbow90_center_to_face_a_mm: 95.0,
        elbow45_center_to_face_b_mm: 44.0,
        tee_cross_center_to_face_c_mm: 90.0,
        reducer_face_to_face_h_mm: 150.0,
        po_lining_thk_mm: 3.0,
        ptfe_straight_face_thk_mm: 8.0,
        ptfe_elbow_face_thk_mm: Some(8.0),
    },
    LinedFittingSpec {
        dn_mm: 32,
        elbow90_center_to_face_a_mm: 105.0,
        elbow45_center_to_face_b_mm: 51.0,
        tee_cross_center_to_face_c_mm: 95.0,
        reducer_face_to_face_h_mm: 150.0,
        po_lining_thk_mm: 3.0,
        ptfe_straight_face_thk_mm: 8.0,
        ptfe_elbow_face_thk_mm: Some(8.0),
    },
    LinedFittingSpec {
        dn_mm: 40,
        elbow90_center_to_face_a_mm: 120.0,
        elbow45_center_to_face_b_mm: 57.0,
        tee_cross_center_to_face_c_mm: 100.0,
        reducer_face_to_face_h_mm: 150.0,
        po_lining_thk_mm: 3.0,
        ptfe_straight_face_thk_mm: 8.0,
        ptfe_elbow_face_thk_mm: Some(10.0),
    },
    LinedFittingSpec {
        dn_mm: 50,
        elbow90_center_to_face_a_mm: 130.0,
        elbow45_center_to_face_b_mm: 64.0,
        tee_cross_center_to_face_c_mm: 115.0,
        reducer_face_to_face_h_mm: 150.0,
        po_lining_thk_mm: 3.0,
        ptfe_straight_face_thk_mm: 8.0,
        ptfe_elbow_face_thk_mm: Some(10.0),
    },
    LinedFittingSpec {
        dn_mm: 65,
        elbow90_center_to_face_a_mm: 140.0,
        elbow45_center_to_face_b_mm: 76.0,
        tee_cross_center_to_face_c_mm: 125.0,
        reducer_face_to_face_h_mm: 150.0,
        po_lining_thk_mm: 3.0,
        ptfe_straight_face_thk_mm: 10.0,
        ptfe_elbow_face_thk_mm: Some(12.0),
    },
    LinedFittingSpec {
        dn_mm: 80,
        elbow90_center_to_face_a_mm: 145.0,
        elbow45_center_to_face_b_mm: 76.0,
        tee_cross_center_to_face_c_mm: 140.0,
        reducer_face_to_face_h_mm: 150.0,
        po_lining_thk_mm: 3.0,
        ptfe_straight_face_thk_mm: 10.0,
        ptfe_elbow_face_thk_mm: Some(12.0),
    },
    LinedFittingSpec {
        dn_mm: 100,
        elbow90_center_to_face_a_mm: 155.0,
        elbow45_center_to_face_b_mm: 102.0,
        tee_cross_center_to_face_c_mm: 165.0,
        reducer_face_to_face_h_mm: 150.0,
        po_lining_thk_mm: 4.0,
        ptfe_straight_face_thk_mm: 10.0,
        ptfe_elbow_face_thk_mm: Some(15.0),
    },
    LinedFittingSpec {
        dn_mm: 125,
        elbow90_center_to_face_a_mm: 195.0,
        elbow45_center_to_face_b_mm: 115.0,
        tee_cross_center_to_face_c_mm: 190.0,
        reducer_face_to_face_h_mm: 180.0,
        po_lining_thk_mm: 4.0,
        ptfe_straight_face_thk_mm: 12.0,
        ptfe_elbow_face_thk_mm: Some(15.0),
    },
    LinedFittingSpec {
        dn_mm: 150,
        elbow90_center_to_face_a_mm: 230.0,
        elbow45_center_to_face_b_mm: 120.0,
        tee_cross_center_to_face_c_mm: 205.0,
        reducer_face_to_face_h_mm: 180.0,
        po_lining_thk_mm: 5.0,
        ptfe_straight_face_thk_mm: 12.0,
        ptfe_elbow_face_thk_mm: Some(15.0),
    },
    LinedFittingSpec {
        dn_mm: 200,
        elbow90_center_to_face_a_mm: 305.0,
        elbow45_center_to_face_b_mm: 124.0,
        tee_cross_center_to_face_c_mm: 230.0,
        reducer_face_to_face_h_mm: 180.0,
        po_lining_thk_mm: 6.0,
        ptfe_straight_face_thk_mm: 12.0,
        ptfe_elbow_face_thk_mm: Some(15.0),
    },
    LinedFittingSpec {
        dn_mm: 250,
        elbow90_center_to_face_a_mm: 380.0,
        elbow45_center_to_face_b_mm: 155.0,
        tee_cross_center_to_face_c_mm: 280.0,
        reducer_face_to_face_h_mm: 200.0,
        po_lining_thk_mm: 6.0,
        ptfe_straight_face_thk_mm: 15.0,
        ptfe_elbow_face_thk_mm: Some(17.0),
    },
    LinedFittingSpec {
        dn_mm: 300,
        elbow90_center_to_face_a_mm: 455.0,
        elbow45_center_to_face_b_mm: 186.0,
        tee_cross_center_to_face_c_mm: 305.0,
        reducer_face_to_face_h_mm: 200.0,
        po_lining_thk_mm: 7.0,
        ptfe_straight_face_thk_mm: 15.0,
        ptfe_elbow_face_thk_mm: Some(17.0),
    },
    LinedFittingSpec {
        dn_mm: 350,
        elbow90_center_to_face_a_mm: 535.0,
        elbow45_center_to_face_b_mm: 217.0,
        tee_cross_center_to_face_c_mm: 380.0,
        reducer_face_to_face_h_mm: 250.0,
        po_lining_thk_mm: 7.0,
        ptfe_straight_face_thk_mm: 15.0,
        ptfe_elbow_face_thk_mm: Some(17.0),
    },
    LinedFittingSpec {
        dn_mm: 400,
        elbow90_center_to_face_a_mm: 610.0,
        elbow45_center_to_face_b_mm: 249.0,
        tee_cross_center_to_face_c_mm: 380.0,
        reducer_face_to_face_h_mm: 300.0,
        po_lining_thk_mm: 8.0,
        ptfe_straight_face_thk_mm: 17.0,
        ptfe_elbow_face_thk_mm: Some(20.0),
    },
    LinedFittingSpec {
        dn_mm: 450,
        elbow90_center_to_face_a_mm: 685.0,
        elbow45_center_to_face_b_mm: 280.0,
        tee_cross_center_to_face_c_mm: 430.0,
        reducer_face_to_face_h_mm: 350.0,
        po_lining_thk_mm: 8.0,
        ptfe_straight_face_thk_mm: 17.0,
        ptfe_elbow_face_thk_mm: None,
    },
    LinedFittingSpec {
        dn_mm: 500,
        elbow90_center_to_face_a_mm: 760.0,
        elbow45_center_to_face_b_mm: 311.0,
        tee_cross_center_to_face_c_mm: 430.0,
        reducer_face_to_face_h_mm: 400.0,
        po_lining_thk_mm: 10.0,
        ptfe_straight_face_thk_mm: 20.0,
        ptfe_elbow_face_thk_mm: Some(20.0),
    },
    LinedFittingSpec {
        dn_mm: 600,
        elbow90_center_to_face_a_mm: 610.0,
        elbow45_center_to_face_b_mm: 372.0,
        tee_cross_center_to_face_c_mm: 490.0,
        reducer_face_to_face_h_mm: 450.0,
        po_lining_thk_mm: 10.0,
        ptfe_straight_face_thk_mm: 20.0,
        ptfe_elbow_face_thk_mm: None,
    },
    LinedFittingSpec {
        dn_mm: 700,
        elbow90_center_to_face_a_mm: 710.0,
        elbow45_center_to_face_b_mm: 430.0,
        tee_cross_center_to_face_c_mm: 550.0,
        reducer_face_to_face_h_mm: 540.0,
        po_lining_thk_mm: 12.0,
        ptfe_straight_face_thk_mm: 22.0,
        ptfe_elbow_face_thk_mm: None,
    },
    LinedFittingSpec {
        dn_mm: 800,
        elbow90_center_to_face_a_mm: 810.0,
        elbow45_center_to_face_b_mm: 488.0,
        tee_cross_center_to_face_c_mm: 610.0,
        reducer_face_to_face_h_mm: 620.0,
        po_lining_thk_mm: 12.0,
        ptfe_straight_face_thk_mm: 24.0,
        ptfe_elbow_face_thk_mm: None,
    },
    LinedFittingSpec {
        dn_mm: 900,
        elbow90_center_to_face_a_mm: 910.0,
        elbow45_center_to_face_b_mm: 548.0,
        tee_cross_center_to_face_c_mm: 670.0,
        reducer_face_to_face_h_mm: 700.0,
        po_lining_thk_mm: 15.0,
        ptfe_straight_face_thk_mm: 28.0,
        ptfe_elbow_face_thk_mm: None,
    },
    LinedFittingSpec {
        dn_mm: 1000,
        elbow90_center_to_face_a_mm: 1010.0,
        elbow45_center_to_face_b_mm: 608.0,
        tee_cross_center_to_face_c_mm: 740.0,
        reducer_face_to_face_h_mm: 770.0,
        po_lining_thk_mm: 18.0,
        ptfe_straight_face_thk_mm: 30.0,
        ptfe_elbow_face_thk_mm: None,
    },
];

/// 按公称通径精确查询湖阳衬里管件（弯头/三通/异径管）标准尺寸（表外 DN 返回 `None`）
#[must_use]
pub fn find_huyang_lined_fitting(dn_mm: u32) -> Option<&'static LinedFittingSpec> {
    HUYANG_LINED_FITTING_SPECS.iter().find(|r| r.dn_mm == dn_mm)
}

/// 湖阳四氟管翻边模具标准尺寸（`技术_四氟管、模具数据.xlsx`，Sheet2 国标 / Sheet3 美标）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PtfeFlareMoldSpec {
    /// 公称通径 DN（mm）
    pub dn_mm: u32,
    /// 密封面尺寸（mm）
    pub seal_od_mm: f64,
    /// 法兰内径（mm）
    pub flange_id_mm: f64,
    /// 密封面宽度（mm）
    pub seal_width_mm: f64,
    /// 四氟管内径（mm）
    pub ptfe_pipe_id_mm: f64,
    /// 初翻边模具 L1 = 密封尺寸 + 5（mm）
    pub l1_mm: f64,
    /// 初翻边模具 H1（mm）
    pub h1_mm: f64,
    /// 初翻边模具 L3 = 密封面宽度 + 5（mm）
    pub l3_mm: f64,
    /// 初翻边模具 L2 = 四氟管内径 - 4（mm）
    pub l2_mm: f64,
    /// 初翻边模具 H2（mm；美标 DN350~DN500 原表留空记为 `None`）
    pub h2_mm: Option<f64>,
    /// 初翻边模具 H3（mm）
    pub h3_mm: f64,
    /// 精压平模具 L4 = 密封尺寸 + 10（mm）
    pub flat_l4_mm: f64,
    /// 精压平模具 H4（mm）
    pub flat_h4_mm: f64,
    /// 精压平模具 H5（mm）
    pub flat_h5_mm: f64,
}

/// 湖阳国标四氟翻边模具标准表（DN25~DN500，共 16 档）
pub const HUYANG_PTFE_FLARE_MOLD_GB_SPECS: &[PtfeFlareMoldSpec] = &[
    PtfeFlareMoldSpec {
        dn_mm: 25,
        seal_od_mm: 65.0,
        flange_id_mm: 33.0,
        seal_width_mm: 32.0,
        ptfe_pipe_id_mm: 21.0,
        l1_mm: 70.0,
        h1_mm: 12.0,
        l3_mm: 37.0,
        l2_mm: 17.0,
        h2_mm: Some(26.8),
        h3_mm: 20.0,
        flat_l4_mm: 75.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 30.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 32,
        seal_od_mm: 78.0,
        flange_id_mm: 39.0,
        seal_width_mm: 39.0,
        ptfe_pipe_id_mm: 27.0,
        l1_mm: 83.0,
        h1_mm: 12.0,
        l3_mm: 44.0,
        l2_mm: 23.0,
        h2_mm: Some(33.1),
        h3_mm: 20.0,
        flat_l4_mm: 88.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 30.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 40,
        seal_od_mm: 85.0,
        flange_id_mm: 46.0,
        seal_width_mm: 39.0,
        ptfe_pipe_id_mm: 34.0,
        l1_mm: 90.0,
        h1_mm: 12.0,
        l3_mm: 44.0,
        l2_mm: 30.0,
        h2_mm: Some(33.1),
        h3_mm: 20.0,
        flat_l4_mm: 95.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 40.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 50,
        seal_od_mm: 100.0,
        flange_id_mm: 59.0,
        seal_width_mm: 41.0,
        ptfe_pipe_id_mm: 45.0,
        l1_mm: 105.0,
        h1_mm: 12.0,
        l3_mm: 46.0,
        l2_mm: 41.0,
        h2_mm: Some(34.0),
        h3_mm: 20.0,
        flat_l4_mm: 110.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 40.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 65,
        seal_od_mm: 120.0,
        flange_id_mm: 75.0,
        seal_width_mm: 45.0,
        ptfe_pipe_id_mm: 63.0,
        l1_mm: 125.0,
        h1_mm: 12.0,
        l3_mm: 50.0,
        l2_mm: 59.0,
        h2_mm: Some(38.5),
        h3_mm: 30.0,
        flat_l4_mm: 130.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 40.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 80,
        seal_od_mm: 135.0,
        flange_id_mm: 91.0,
        seal_width_mm: 44.0,
        ptfe_pipe_id_mm: 75.0,
        l1_mm: 140.0,
        h1_mm: 12.0,
        l3_mm: 49.0,
        l2_mm: 71.0,
        h2_mm: Some(36.0),
        h3_mm: 30.0,
        flat_l4_mm: 145.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 45.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 100,
        seal_od_mm: 155.0,
        flange_id_mm: 110.0,
        seal_width_mm: 45.0,
        ptfe_pipe_id_mm: 94.0,
        l1_mm: 160.0,
        h1_mm: 12.0,
        l3_mm: 50.0,
        l2_mm: 90.0,
        h2_mm: Some(37.0),
        h3_mm: 30.0,
        flat_l4_mm: 165.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 45.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 125,
        seal_od_mm: 185.0,
        flange_id_mm: 135.0,
        seal_width_mm: 50.0,
        ptfe_pipe_id_mm: 118.0,
        l1_mm: 190.0,
        h1_mm: 15.0,
        l3_mm: 55.0,
        l2_mm: 114.0,
        h2_mm: Some(41.0),
        h3_mm: 35.0,
        flat_l4_mm: 195.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 50.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 150,
        seal_od_mm: 210.0,
        flange_id_mm: 161.0,
        seal_width_mm: 49.0,
        ptfe_pipe_id_mm: 141.0,
        l1_mm: 215.0,
        h1_mm: 15.0,
        l3_mm: 54.0,
        l2_mm: 137.0,
        h2_mm: Some(38.5),
        h3_mm: 35.0,
        flat_l4_mm: 220.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 50.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 200,
        seal_od_mm: 265.0,
        flange_id_mm: 222.0,
        seal_width_mm: 43.0,
        ptfe_pipe_id_mm: 196.0,
        l1_mm: 270.0,
        h1_mm: 15.0,
        l3_mm: 48.0,
        l2_mm: 192.0,
        h2_mm: Some(29.5),
        h3_mm: 35.0,
        flat_l4_mm: 275.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 60.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 250,
        seal_od_mm: 320.0,
        flange_id_mm: 276.0,
        seal_width_mm: 44.0,
        ptfe_pipe_id_mm: 248.0,
        l1_mm: 325.0,
        h1_mm: 15.0,
        l3_mm: 49.0,
        l2_mm: 244.0,
        h2_mm: Some(29.0),
        h3_mm: 35.0,
        flat_l4_mm: 330.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 60.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 300,
        seal_od_mm: 375.0,
        flange_id_mm: 328.0,
        seal_width_mm: 47.0,
        ptfe_pipe_id_mm: 300.0,
        l1_mm: 380.0,
        h1_mm: 15.0,
        l3_mm: 52.0,
        l2_mm: 296.0,
        h2_mm: Some(32.0),
        h3_mm: 35.0,
        flat_l4_mm: 385.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 60.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 350,
        seal_od_mm: 435.0,
        flange_id_mm: 380.0,
        seal_width_mm: 55.0,
        ptfe_pipe_id_mm: 349.0,
        l1_mm: 440.0,
        h1_mm: 15.0,
        l3_mm: 60.0,
        l2_mm: 345.0,
        h2_mm: Some(38.0),
        h3_mm: 35.0,
        flat_l4_mm: 445.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 70.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 400,
        seal_od_mm: 485.0,
        flange_id_mm: 430.0,
        seal_width_mm: 55.0,
        ptfe_pipe_id_mm: 398.0,
        l1_mm: 490.0,
        h1_mm: 15.0,
        l3_mm: 60.0,
        l2_mm: 394.0,
        h2_mm: Some(37.5),
        h3_mm: 35.0,
        flat_l4_mm: 495.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 80.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 450,
        seal_od_mm: 545.0,
        flange_id_mm: 484.0,
        seal_width_mm: 61.0,
        ptfe_pipe_id_mm: 450.0,
        l1_mm: 550.0,
        h1_mm: 15.0,
        l3_mm: 66.0,
        l2_mm: 446.0,
        h2_mm: Some(42.0),
        h3_mm: 35.0,
        flat_l4_mm: 555.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 80.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 500,
        seal_od_mm: 608.0,
        flange_id_mm: 534.0,
        seal_width_mm: 74.0,
        ptfe_pipe_id_mm: 495.0,
        l1_mm: 613.0,
        h1_mm: 15.0,
        l3_mm: 79.0,
        l2_mm: 491.0,
        h2_mm: Some(51.5),
        h3_mm: 35.0,
        flat_l4_mm: 618.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 80.0,
    },
];

/// 湖阳美标四氟翻边模具标准表（DN25~DN500，共 16 档）
pub const HUYANG_PTFE_FLARE_MOLD_ASME_SPECS: &[PtfeFlareMoldSpec] = &[
    PtfeFlareMoldSpec {
        dn_mm: 25,
        seal_od_mm: 50.8,
        flange_id_mm: 34.5,
        seal_width_mm: 16.3,
        ptfe_pipe_id_mm: 22.0,
        l1_mm: 55.8,
        h1_mm: 12.0,
        l3_mm: 21.3,
        l2_mm: 18.0,
        h2_mm: Some(26.8),
        h3_mm: 20.0,
        flat_l4_mm: 60.8,
        flat_h4_mm: 10.0,
        flat_h5_mm: 30.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 32,
        seal_od_mm: 63.5,
        flange_id_mm: 43.5,
        seal_width_mm: 20.0,
        ptfe_pipe_id_mm: 31.0,
        l1_mm: 68.5,
        h1_mm: 12.0,
        l3_mm: 25.0,
        l2_mm: 27.0,
        h2_mm: Some(33.0),
        h3_mm: 20.0,
        flat_l4_mm: 73.5,
        flat_h4_mm: 10.0,
        flat_h5_mm: 30.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 40,
        seal_od_mm: 73.0,
        flange_id_mm: 49.5,
        seal_width_mm: 23.5,
        ptfe_pipe_id_mm: 37.0,
        l1_mm: 78.0,
        h1_mm: 12.0,
        l3_mm: 28.5,
        l2_mm: 33.0,
        h2_mm: Some(33.0),
        h3_mm: 20.0,
        flat_l4_mm: 83.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 40.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 50,
        seal_od_mm: 92.1,
        flange_id_mm: 61.5,
        seal_width_mm: 30.6,
        ptfe_pipe_id_mm: 48.0,
        l1_mm: 97.1,
        h1_mm: 12.0,
        l3_mm: 35.6,
        l2_mm: 44.0,
        h2_mm: Some(34.0),
        h3_mm: 20.0,
        flat_l4_mm: 102.1,
        flat_h4_mm: 10.0,
        flat_h5_mm: 40.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 65,
        seal_od_mm: 104.8,
        flange_id_mm: 77.6,
        seal_width_mm: 27.2,
        ptfe_pipe_id_mm: 62.0,
        l1_mm: 109.8,
        h1_mm: 12.0,
        l3_mm: 32.2,
        l2_mm: 58.0,
        h2_mm: Some(38.5),
        h3_mm: 30.0,
        flat_l4_mm: 114.8,
        flat_h4_mm: 10.0,
        flat_h5_mm: 40.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 80,
        seal_od_mm: 127.0,
        flange_id_mm: 90.5,
        seal_width_mm: 36.5,
        ptfe_pipe_id_mm: 75.0,
        l1_mm: 132.0,
        h1_mm: 12.0,
        l3_mm: 41.5,
        l2_mm: 71.0,
        h2_mm: Some(36.0),
        h3_mm: 30.0,
        flat_l4_mm: 137.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 45.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 100,
        seal_od_mm: 157.2,
        flange_id_mm: 116.0,
        seal_width_mm: 41.2,
        ptfe_pipe_id_mm: 98.0,
        l1_mm: 162.2,
        h1_mm: 12.0,
        l3_mm: 46.2,
        l2_mm: 94.0,
        h2_mm: Some(37.0),
        h3_mm: 30.0,
        flat_l4_mm: 167.2,
        flat_h4_mm: 10.0,
        flat_h5_mm: 45.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 125,
        seal_od_mm: 185.7,
        flange_id_mm: 143.5,
        seal_width_mm: 42.2,
        ptfe_pipe_id_mm: 124.0,
        l1_mm: 190.7,
        h1_mm: 15.0,
        l3_mm: 47.2,
        l2_mm: 120.0,
        h2_mm: Some(41.0),
        h3_mm: 35.0,
        flat_l4_mm: 195.7,
        flat_h4_mm: 10.0,
        flat_h5_mm: 50.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 150,
        seal_od_mm: 215.9,
        flange_id_mm: 170.5,
        seal_width_mm: 45.4,
        ptfe_pipe_id_mm: 150.0,
        l1_mm: 220.9,
        h1_mm: 15.0,
        l3_mm: 50.4,
        l2_mm: 146.0,
        h2_mm: Some(38.5),
        h3_mm: 35.0,
        flat_l4_mm: 225.9,
        flat_h4_mm: 10.0,
        flat_h5_mm: 50.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 200,
        seal_od_mm: 269.9,
        flange_id_mm: 221.5,
        seal_width_mm: 48.4,
        ptfe_pipe_id_mm: 196.0,
        l1_mm: 274.9,
        h1_mm: 15.0,
        l3_mm: 53.4,
        l2_mm: 192.0,
        h2_mm: Some(34.0),
        h3_mm: 35.0,
        flat_l4_mm: 279.9,
        flat_h4_mm: 10.0,
        flat_h5_mm: 60.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 250,
        seal_od_mm: 323.8,
        flange_id_mm: 276.5,
        seal_width_mm: 47.3,
        ptfe_pipe_id_mm: 248.0,
        l1_mm: 328.8,
        h1_mm: 15.0,
        l3_mm: 52.3,
        l2_mm: 244.0,
        h2_mm: Some(32.0),
        h3_mm: 35.0,
        flat_l4_mm: 333.8,
        flat_h4_mm: 10.0,
        flat_h5_mm: 60.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 300,
        seal_od_mm: 381.0,
        flange_id_mm: 328.0,
        seal_width_mm: 53.0,
        ptfe_pipe_id_mm: 300.0,
        l1_mm: 386.0,
        h1_mm: 15.0,
        l3_mm: 58.0,
        l2_mm: 296.0,
        h2_mm: Some(37.0),
        h3_mm: 35.0,
        flat_l4_mm: 391.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 60.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 350,
        seal_od_mm: 412.8,
        flange_id_mm: 360.0,
        seal_width_mm: 52.8,
        ptfe_pipe_id_mm: 328.0,
        l1_mm: 417.8,
        h1_mm: 15.0,
        l3_mm: 57.8,
        l2_mm: 324.0,
        h2_mm: None,
        h3_mm: 35.0,
        flat_l4_mm: 422.8,
        flat_h4_mm: 10.0,
        flat_h5_mm: 70.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 400,
        seal_od_mm: 470.0,
        flange_id_mm: 411.0,
        seal_width_mm: 59.0,
        ptfe_pipe_id_mm: 375.0,
        l1_mm: 475.0,
        h1_mm: 15.0,
        l3_mm: 64.0,
        l2_mm: 371.0,
        h2_mm: None,
        h3_mm: 35.0,
        flat_l4_mm: 480.0,
        flat_h4_mm: 10.0,
        flat_h5_mm: 80.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 450,
        seal_od_mm: 533.4,
        flange_id_mm: 462.0,
        seal_width_mm: 71.4,
        ptfe_pipe_id_mm: 426.0,
        l1_mm: 538.4,
        h1_mm: 15.0,
        l3_mm: 76.4,
        l2_mm: 422.0,
        h2_mm: None,
        h3_mm: 35.0,
        flat_l4_mm: 543.4,
        flat_h4_mm: 10.0,
        flat_h5_mm: 80.0,
    },
    PtfeFlareMoldSpec {
        dn_mm: 500,
        seal_od_mm: 584.2,
        flange_id_mm: 513.5,
        seal_width_mm: 70.7,
        ptfe_pipe_id_mm: 474.0,
        l1_mm: 589.2,
        h1_mm: 15.0,
        l3_mm: 75.7,
        l2_mm: 470.0,
        h2_mm: None,
        h3_mm: 35.0,
        flat_l4_mm: 594.2,
        flat_h4_mm: 10.0,
        flat_h5_mm: 80.0,
    },
];

/// 按国标/美标体系与公称通径精确查询湖阳四氟翻边模具尺寸（表外 DN 返回 `None`）
#[must_use]
pub fn find_huyang_ptfe_flare_mold(
    is_asme: bool,
    dn_mm: u32,
) -> Option<&'static PtfeFlareMoldSpec> {
    let table = if is_asme {
        HUYANG_PTFE_FLARE_MOLD_ASME_SPECS
    } else {
        HUYANG_PTFE_FLARE_MOLD_GB_SPECS
    };
    table.iter().find(|r| r.dn_mm == dn_mm)
}

/// 湖阳衬氟视镜标准尺寸（`衬氟管道及管件尺寸数据.xlsx` Sheet5，PN1.6，-20~180℃）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PtfeSightGlassSpec {
    /// 公称通径 DN（mm）
    pub dn_mm: u32,
    /// 主体铁胚规格 T
    pub body_pipe_spec: &'static str,
    /// 视镜铁胚规格 T1
    pub sight_pipe_spec: &'static str,
    /// 密封面外径 A（mm）
    pub seal_od_mm: f64,
    /// 衬后通径 D1（mm）
    pub bore_id_mm: f64,
    /// 密封面翻边厚 t（mm）
    pub seal_thk_mm: f64,
    /// 视镜总长 C1（mm）
    pub length_c1_mm: f64,
    /// 视镜支管长 C2（mm）
    pub sight_len_c2_mm: f64,
    /// 镜片规格 F（外径×厚度 mm）
    pub glass_spec: &'static str,
    /// 法兰外径 D（mm）
    pub flange_od_mm: f64,
    /// 螺栓孔中心距 K（mm）
    pub bcd_mm: f64,
    /// 法兰厚度 C（mm）
    pub flange_thk_mm: f64,
}

/// 湖阳衬氟视镜标准表（PN1.6，DN15~DN300，共 14 档）
pub const HUYANG_PTFE_SIGHT_GLASS_SPECS: &[PtfeSightGlassSpec] = &[
    PtfeSightGlassSpec {
        dn_mm: 15,
        body_pipe_spec: "34×3",
        sight_pipe_spec: "38×3",
        seal_od_mm: 40.0,
        bore_id_mm: 17.0,
        seal_thk_mm: 7.0,
        length_c1_mm: 160.0,
        sight_len_c2_mm: 70.0,
        glass_spec: "60×15",
        flange_od_mm: 90.0,
        bcd_mm: 65.0,
        flange_thk_mm: 11.0,
    },
    PtfeSightGlassSpec {
        dn_mm: 20,
        body_pipe_spec: "38×3",
        sight_pipe_spec: "45×3",
        seal_od_mm: 50.0,
        bore_id_mm: 19.0,
        seal_thk_mm: 7.0,
        length_c1_mm: 170.0,
        sight_len_c2_mm: 75.0,
        glass_spec: "65×15",
        flange_od_mm: 100.0,
        bcd_mm: 75.0,
        flange_thk_mm: 11.0,
    },
    PtfeSightGlassSpec {
        dn_mm: 25,
        body_pipe_spec: "45×3",
        sight_pipe_spec: "48×3",
        seal_od_mm: 60.0,
        bore_id_mm: 23.0,
        seal_thk_mm: 7.0,
        length_c1_mm: 180.0,
        sight_len_c2_mm: 80.0,
        glass_spec: "78×15",
        flange_od_mm: 110.0,
        bcd_mm: 85.0,
        flange_thk_mm: 12.0,
    },
    PtfeSightGlassSpec {
        dn_mm: 32,
        body_pipe_spec: "48×3",
        sight_pipe_spec: "57×3",
        seal_od_mm: 70.0,
        bore_id_mm: 27.0,
        seal_thk_mm: 7.0,
        length_c1_mm: 200.0,
        sight_len_c2_mm: 90.0,
        glass_spec: "85×15",
        flange_od_mm: 130.0,
        bcd_mm: 100.0,
        flange_thk_mm: 13.0,
    },
    PtfeSightGlassSpec {
        dn_mm: 40,
        body_pipe_spec: "57×3.5",
        sight_pipe_spec: "68×4",
        seal_od_mm: 80.0,
        bore_id_mm: 35.0,
        seal_thk_mm: 7.0,
        length_c1_mm: 230.0,
        sight_len_c2_mm: 100.0,
        glass_spec: "100×15",
        flange_od_mm: 140.0,
        bcd_mm: 110.0,
        flange_thk_mm: 14.0,
    },
    PtfeSightGlassSpec {
        dn_mm: 50,
        body_pipe_spec: "68×4",
        sight_pipe_spec: "89×4",
        seal_od_mm: 95.0,
        bore_id_mm: 45.0,
        seal_thk_mm: 7.0,
        length_c1_mm: 244.0,
        sight_len_c2_mm: 115.0,
        glass_spec: "120×15",
        flange_od_mm: 155.0,
        bcd_mm: 125.0,
        flange_thk_mm: 14.0,
    },
    PtfeSightGlassSpec {
        dn_mm: 65,
        body_pipe_spec: "89×4",
        sight_pipe_spec: "108×4",
        seal_od_mm: 115.0,
        bore_id_mm: 64.0,
        seal_thk_mm: 10.0,
        length_c1_mm: 264.0,
        sight_len_c2_mm: 140.0,
        glass_spec: "135×15",
        flange_od_mm: 175.0,
        bcd_mm: 145.0,
        flange_thk_mm: 16.0,
    },
    PtfeSightGlassSpec {
        dn_mm: 80,
        body_pipe_spec: "108×4",
        sight_pipe_spec: "114×4",
        seal_od_mm: 130.0,
        bore_id_mm: 78.0,
        seal_thk_mm: 10.0,
        length_c1_mm: 276.0,
        sight_len_c2_mm: 160.0,
        glass_spec: "155×15",
        flange_od_mm: 190.0,
        bcd_mm: 160.0,
        flange_thk_mm: 16.0,
    },
    PtfeSightGlassSpec {
        dn_mm: 100,
        body_pipe_spec: "114×4",
        sight_pipe_spec: "114×4",
        seal_od_mm: 150.0,
        bore_id_mm: 87.0,
        seal_thk_mm: 10.0,
        length_c1_mm: 304.0,
        sight_len_c2_mm: 170.0,
        glass_spec: "155×15",
        flange_od_mm: 210.0,
        bcd_mm: 180.0,
        flange_thk_mm: 18.0,
    },
    PtfeSightGlassSpec {
        dn_mm: 125,
        body_pipe_spec: "140×5",
        sight_pipe_spec: "140×5",
        seal_od_mm: 180.0,
        bore_id_mm: 110.0,
        seal_thk_mm: 10.0,
        length_c1_mm: 380.0,
        sight_len_c2_mm: 240.0,
        glass_spec: "180×20",
        flange_od_mm: 240.0,
        bcd_mm: 210.0,
        flange_thk_mm: 20.0,
    },
    PtfeSightGlassSpec {
        dn_mm: 150,
        body_pipe_spec: "168×5",
        sight_pipe_spec: "168×5",
        seal_od_mm: 205.0,
        bore_id_mm: 130.0,
        seal_thk_mm: 10.0,
        length_c1_mm: 400.0,
        sight_len_c2_mm: 260.0,
        glass_spec: "210×20",
        flange_od_mm: 275.0,
        bcd_mm: 240.0,
        flange_thk_mm: 20.0,
    },
    PtfeSightGlassSpec {
        dn_mm: 200,
        body_pipe_spec: "219×6.5",
        sight_pipe_spec: "219×6.5",
        seal_od_mm: 265.0,
        bore_id_mm: 180.0,
        seal_thk_mm: 10.0,
        length_c1_mm: 460.0,
        sight_len_c2_mm: 280.0,
        glass_spec: "265×20",
        flange_od_mm: 330.0,
        bcd_mm: 295.0,
        flange_thk_mm: 20.0,
    },
    PtfeSightGlassSpec {
        dn_mm: 250,
        body_pipe_spec: "273×8",
        sight_pipe_spec: "273×8",
        seal_od_mm: 320.0,
        bore_id_mm: 230.0,
        seal_thk_mm: 12.0,
        length_c1_mm: 550.0,
        sight_len_c2_mm: 345.0,
        glass_spec: "320×20",
        flange_od_mm: 385.0,
        bcd_mm: 350.0,
        flange_thk_mm: 23.0,
    },
    PtfeSightGlassSpec {
        dn_mm: 300,
        body_pipe_spec: "325×8",
        sight_pipe_spec: "325×8",
        seal_od_mm: 365.0,
        bore_id_mm: 280.0,
        seal_thk_mm: 12.0,
        length_c1_mm: 600.0,
        sight_len_c2_mm: 400.0,
        glass_spec: "370×20",
        flange_od_mm: 435.0,
        bcd_mm: 400.0,
        flange_thk_mm: 23.0,
    },
];

/// 按公称通径精确查询湖阳 PN1.6 衬氟视镜尺寸（表外 DN 返回 `None`）
#[must_use]
pub fn find_huyang_ptfe_sight_glass(dn_mm: u32) -> Option<&'static PtfeSightGlassSpec> {
    HUYANG_PTFE_SIGHT_GLASS_SPECS
        .iter()
        .find(|r| r.dn_mm == dn_mm)
}

/// 湖阳衬氟直管标准尺寸（`衬氟管道及管件尺寸数据.xlsx` Sheet1，PN1.6，-20~180℃，单根最大长 4m）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PtfeLinedPipeSpec {
    /// 公称通径 DN（mm）
    pub dn_mm: u32,
    /// 钢管规格 T
    pub steel_pipe_spec: &'static str,
    /// 密封面外径 A（mm）
    pub seal_od_mm: f64,
    /// 衬后通径 D1（mm）
    pub bore_id_mm: f64,
    /// 密封面翻边厚 t（mm）
    pub seal_thk_mm: f64,
    /// 四氟管外径 B（mm）
    pub ptfe_od_mm: f64,
    /// 法兰外径 D（mm）
    pub flange_od_mm: f64,
    /// 螺栓孔中心距 K（mm）
    pub bcd_mm: f64,
    /// 法兰厚度 C（mm）
    pub flange_thk_mm: f64,
    /// 管内衬里壁厚（mm）
    pub lining_thk_mm: f64,
}

/// 湖阳衬氟直管标准表（PN1.6，DN15~DN300，共 14 档）
pub const HUYANG_PTFE_LINED_PIPE_SPECS: &[PtfeLinedPipeSpec] = &[
    PtfeLinedPipeSpec {
        dn_mm: 15,
        steel_pipe_spec: "25×2.5",
        seal_od_mm: 40.0,
        bore_id_mm: 16.0,
        seal_thk_mm: 2.0,
        ptfe_od_mm: 20.0,
        flange_od_mm: 90.0,
        bcd_mm: 65.0,
        flange_thk_mm: 11.0,
        lining_thk_mm: 2.0,
    },
    PtfeLinedPipeSpec {
        dn_mm: 20,
        steel_pipe_spec: "30×3",
        seal_od_mm: 50.0,
        bore_id_mm: 20.0,
        seal_thk_mm: 2.0,
        ptfe_od_mm: 25.0,
        flange_od_mm: 100.0,
        bcd_mm: 75.0,
        flange_thk_mm: 11.0,
        lining_thk_mm: 2.0,
    },
    PtfeLinedPipeSpec {
        dn_mm: 25,
        steel_pipe_spec: "34×3",
        seal_od_mm: 60.0,
        bore_id_mm: 24.0,
        seal_thk_mm: 2.0,
        ptfe_od_mm: 29.0,
        flange_od_mm: 110.0,
        bcd_mm: 85.0,
        flange_thk_mm: 12.0,
        lining_thk_mm: 2.0,
    },
    PtfeLinedPipeSpec {
        dn_mm: 32,
        steel_pipe_spec: "42×3",
        seal_od_mm: 70.0,
        bore_id_mm: 32.0,
        seal_thk_mm: 2.0,
        ptfe_od_mm: 37.0,
        flange_od_mm: 130.0,
        bcd_mm: 100.0,
        flange_thk_mm: 13.0,
        lining_thk_mm: 2.0,
    },
    PtfeLinedPipeSpec {
        dn_mm: 40,
        steel_pipe_spec: "45×3",
        seal_od_mm: 80.0,
        bore_id_mm: 34.0,
        seal_thk_mm: 2.5,
        ptfe_od_mm: 40.0,
        flange_od_mm: 140.0,
        bcd_mm: 110.0,
        flange_thk_mm: 14.0,
        lining_thk_mm: 2.5,
    },
    PtfeLinedPipeSpec {
        dn_mm: 50,
        steel_pipe_spec: "57×3.5",
        seal_od_mm: 95.0,
        bore_id_mm: 45.0,
        seal_thk_mm: 2.5,
        ptfe_od_mm: 54.0,
        flange_od_mm: 155.0,
        bcd_mm: 125.0,
        flange_thk_mm: 14.0,
        lining_thk_mm: 2.5,
    },
    PtfeLinedPipeSpec {
        dn_mm: 65,
        steel_pipe_spec: "76×4",
        seal_od_mm: 115.0,
        bore_id_mm: 63.0,
        seal_thk_mm: 2.5,
        ptfe_od_mm: 68.0,
        flange_od_mm: 175.0,
        bcd_mm: 145.0,
        flange_thk_mm: 16.0,
        lining_thk_mm: 2.5,
    },
    PtfeLinedPipeSpec {
        dn_mm: 80,
        steel_pipe_spec: "89×4",
        seal_od_mm: 130.0,
        bore_id_mm: 75.0,
        seal_thk_mm: 3.0,
        ptfe_od_mm: 82.0,
        flange_od_mm: 190.0,
        bcd_mm: 160.0,
        flange_thk_mm: 16.0,
        lining_thk_mm: 3.0,
    },
    PtfeLinedPipeSpec {
        dn_mm: 100,
        steel_pipe_spec: "108×4",
        seal_od_mm: 150.0,
        bore_id_mm: 94.0,
        seal_thk_mm: 3.0,
        ptfe_od_mm: 101.0,
        flange_od_mm: 210.0,
        bcd_mm: 180.0,
        flange_thk_mm: 18.0,
        lining_thk_mm: 3.0,
    },
    PtfeLinedPipeSpec {
        dn_mm: 125,
        steel_pipe_spec: "133×4.5",
        seal_od_mm: 180.0,
        bore_id_mm: 117.0,
        seal_thk_mm: 3.5,
        ptfe_od_mm: 126.0,
        flange_od_mm: 240.0,
        bcd_mm: 210.0,
        flange_thk_mm: 20.0,
        lining_thk_mm: 3.5,
    },
    PtfeLinedPipeSpec {
        dn_mm: 150,
        steel_pipe_spec: "159×5",
        seal_od_mm: 205.0,
        bore_id_mm: 141.0,
        seal_thk_mm: 4.0,
        ptfe_od_mm: 151.0,
        flange_od_mm: 275.0,
        bcd_mm: 240.0,
        flange_thk_mm: 20.0,
        lining_thk_mm: 4.0,
    },
    PtfeLinedPipeSpec {
        dn_mm: 200,
        steel_pipe_spec: "219×6.5",
        seal_od_mm: 265.0,
        bore_id_mm: 198.0,
        seal_thk_mm: 4.0,
        ptfe_od_mm: 204.0,
        flange_od_mm: 330.0,
        bcd_mm: 295.0,
        flange_thk_mm: 20.0,
        lining_thk_mm: 4.0,
    },
    PtfeLinedPipeSpec {
        dn_mm: 250,
        steel_pipe_spec: "273×8",
        seal_od_mm: 320.0,
        bore_id_mm: 247.0,
        seal_thk_mm: 5.0,
        ptfe_od_mm: 257.0,
        flange_od_mm: 385.0,
        bcd_mm: 350.0,
        flange_thk_mm: 23.0,
        lining_thk_mm: 5.0,
    },
    PtfeLinedPipeSpec {
        dn_mm: 300,
        steel_pipe_spec: "325×8",
        seal_od_mm: 365.0,
        bore_id_mm: 299.0,
        seal_thk_mm: 5.0,
        ptfe_od_mm: 309.0,
        flange_od_mm: 435.0,
        bcd_mm: 400.0,
        flange_thk_mm: 23.0,
        lining_thk_mm: 5.0,
    },
];

/// 按公称通径精确查询湖阳 PN1.6 衬氟直管尺寸（表外 DN 返回 `None`）
#[must_use]
pub fn find_huyang_ptfe_lined_pipe(dn_mm: u32) -> Option<&'static PtfeLinedPipeSpec> {
    HUYANG_PTFE_LINED_PIPE_SPECS
        .iter()
        .find(|r| r.dn_mm == dn_mm)
}

/// 湖阳衬氟异径短管标准尺寸（`衬氟管道及管件尺寸数据.xlsx` Sheet6，PN1.6，-20~180℃）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PtfeReducerSpec {
    /// 大端公称通径 DN（mm）
    pub dn_mm: u32,
    /// 铁胚规格 T
    pub body_pipe_spec: &'static str,
    /// 密封面外径 A（mm）
    pub seal_od_mm: f64,
    /// 衬后通径 D1（mm）
    pub bore_id_mm: f64,
    /// 密封面翻边厚 t（mm）
    pub seal_thk_mm: f64,
    /// 结构高度 H（mm）
    pub height_h_mm: f64,
    /// 小头法兰外径 D（mm）
    pub small_flange_od_mm: f64,
    /// 小头法兰中心距 K（mm）
    pub small_bcd_mm: f64,
    /// 小头法兰厚度 C（mm）
    pub small_flange_thk_mm: f64,
}

/// 湖阳衬氟异径短管标准表（PN1.6，DN20~DN300，共 13 档）
pub const HUYANG_PTFE_REDUCER_SPECS: &[PtfeReducerSpec] = &[
    PtfeReducerSpec {
        dn_mm: 20,
        body_pipe_spec: "34×3",
        seal_od_mm: 50.0,
        bore_id_mm: 17.0,
        seal_thk_mm: 7.0,
        height_h_mm: 70.0,
        small_flange_od_mm: 100.0,
        small_bcd_mm: 75.0,
        small_flange_thk_mm: 11.0,
    },
    PtfeReducerSpec {
        dn_mm: 25,
        body_pipe_spec: "45×3",
        seal_od_mm: 60.0,
        bore_id_mm: 19.0,
        seal_thk_mm: 7.0,
        height_h_mm: 70.0,
        small_flange_od_mm: 110.0,
        small_bcd_mm: 85.0,
        small_flange_thk_mm: 12.0,
    },
    PtfeReducerSpec {
        dn_mm: 32,
        body_pipe_spec: "48×3",
        seal_od_mm: 70.0,
        bore_id_mm: 27.0,
        seal_thk_mm: 7.0,
        height_h_mm: 70.0,
        small_flange_od_mm: 130.0,
        small_bcd_mm: 100.0,
        small_flange_thk_mm: 13.0,
    },
    PtfeReducerSpec {
        dn_mm: 40,
        body_pipe_spec: "57×3",
        seal_od_mm: 80.0,
        bore_id_mm: 35.0,
        seal_thk_mm: 7.0,
        height_h_mm: 80.0,
        small_flange_od_mm: 140.0,
        small_bcd_mm: 110.0,
        small_flange_thk_mm: 14.0,
    },
    PtfeReducerSpec {
        dn_mm: 50,
        body_pipe_spec: "76×4",
        seal_od_mm: 95.0,
        bore_id_mm: 45.0,
        seal_thk_mm: 7.0,
        height_h_mm: 100.0,
        small_flange_od_mm: 155.0,
        small_bcd_mm: 125.0,
        small_flange_thk_mm: 14.0,
    },
    PtfeReducerSpec {
        dn_mm: 65,
        body_pipe_spec: "89×4",
        seal_od_mm: 115.0,
        bore_id_mm: 64.0,
        seal_thk_mm: 10.0,
        height_h_mm: 100.0,
        small_flange_od_mm: 175.0,
        small_bcd_mm: 145.0,
        small_flange_thk_mm: 16.0,
    },
    PtfeReducerSpec {
        dn_mm: 80,
        body_pipe_spec: "108×4",
        seal_od_mm: 130.0,
        bore_id_mm: 80.0,
        seal_thk_mm: 10.0,
        height_h_mm: 110.0,
        small_flange_od_mm: 190.0,
        small_bcd_mm: 160.0,
        small_flange_thk_mm: 16.0,
    },
    PtfeReducerSpec {
        dn_mm: 100,
        body_pipe_spec: "114×4",
        seal_od_mm: 150.0,
        bore_id_mm: 87.0,
        seal_thk_mm: 10.0,
        height_h_mm: 110.0,
        small_flange_od_mm: 210.0,
        small_bcd_mm: 180.0,
        small_flange_thk_mm: 18.0,
    },
    PtfeReducerSpec {
        dn_mm: 125,
        body_pipe_spec: "133×4.5",
        seal_od_mm: 180.0,
        bore_id_mm: 110.0,
        seal_thk_mm: 10.0,
        height_h_mm: 130.0,
        small_flange_od_mm: 240.0,
        small_bcd_mm: 210.0,
        small_flange_thk_mm: 20.0,
    },
    PtfeReducerSpec {
        dn_mm: 150,
        body_pipe_spec: "159×4.5",
        seal_od_mm: 205.0,
        bore_id_mm: 130.0,
        seal_thk_mm: 10.0,
        height_h_mm: 150.0,
        small_flange_od_mm: 275.0,
        small_bcd_mm: 240.0,
        small_flange_thk_mm: 20.0,
    },
    PtfeReducerSpec {
        dn_mm: 200,
        body_pipe_spec: "219×6.5",
        seal_od_mm: 260.0,
        bore_id_mm: 180.0,
        seal_thk_mm: 10.0,
        height_h_mm: 180.0,
        small_flange_od_mm: 330.0,
        small_bcd_mm: 295.0,
        small_flange_thk_mm: 20.0,
    },
    PtfeReducerSpec {
        dn_mm: 250,
        body_pipe_spec: "273×8",
        seal_od_mm: 315.0,
        bore_id_mm: 230.0,
        seal_thk_mm: 12.0,
        height_h_mm: 200.0,
        small_flange_od_mm: 385.0,
        small_bcd_mm: 350.0,
        small_flange_thk_mm: 23.0,
    },
    PtfeReducerSpec {
        dn_mm: 300,
        body_pipe_spec: "325×8",
        seal_od_mm: 365.0,
        bore_id_mm: 280.0,
        seal_thk_mm: 12.0,
        height_h_mm: 220.0,
        small_flange_od_mm: 435.0,
        small_bcd_mm: 400.0,
        small_flange_thk_mm: 23.0,
    },
];

/// 按公称通径精确查询湖阳 PN1.6 衬氟异径短管尺寸（表外 DN 返回 `None`）
#[must_use]
pub fn find_huyang_ptfe_reducer(dn_mm: u32) -> Option<&'static PtfeReducerSpec> {
    HUYANG_PTFE_REDUCER_SPECS.iter().find(|r| r.dn_mm == dn_mm)
}

/// 湖阳衬氟弯头/等径三通/等径四通细部标准尺寸（`衬氟管道及管件尺寸数据.xlsx` Sheet2~4，PN1.6，-20~180℃）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PtfeElbowTeeCrossSpec {
    /// 公称通径 DN（mm）
    pub dn_mm: u32,
    /// 钢管铁胚规格 T
    pub body_pipe_spec: &'static str,
    /// 密封面外径 A（mm）
    pub seal_od_mm: f64,
    /// 衬后通径 D1（mm）
    pub bore_id_mm: f64,
    /// 密封面翻边厚 t（mm）
    pub seal_thk_mm: f64,
    /// 弯头/三通/四通中心高 C1（mm）
    pub center_height_c1_mm: f64,
    /// 三通/四通总长 C2+C3（mm）
    pub tee_cross_span_mm: f64,
    /// 法兰外径 D（mm）
    pub flange_od_mm: f64,
    /// 螺栓孔中心距 K（mm）
    pub bcd_mm: f64,
    /// 法兰厚度 C（mm）
    pub flange_thk_mm: f64,
    /// 管件内衬里厚（mm）
    pub lining_thk_mm: f64,
}

/// 湖阳衬氟弯头/三通/四通细部标准表（PN1.6，DN15~DN300，共 14 档）
///
/// TODO(审核待核准)：当前表中 `center_height_c1_mm` 与 `tee_cross_span_mm` 数值
/// （160/70~600/400）与 `HUYANG_PTFE_SIGHT_GLASS_SPECS` 视镜表完全一致，且存在
/// “总长 C2+C3 小于中心高 C1”的几何矛盾，须对照 `HG/T 20538-2016` 第 4.3~4.4 节
/// 与原始台账 Sheet2~4 复核确认后方可用于自动建模与出图。
pub const HUYANG_PTFE_ELBOW_TEE_CROSS_SPECS: &[PtfeElbowTeeCrossSpec] = &[
    PtfeElbowTeeCrossSpec {
        dn_mm: 15,
        body_pipe_spec: "34×3",
        seal_od_mm: 40.0,
        bore_id_mm: 17.0,
        seal_thk_mm: 7.0,
        center_height_c1_mm: 160.0,
        tee_cross_span_mm: 70.0,
        flange_od_mm: 90.0,
        bcd_mm: 65.0,
        flange_thk_mm: 11.0,
        lining_thk_mm: 5.5,
    },
    PtfeElbowTeeCrossSpec {
        dn_mm: 20,
        body_pipe_spec: "38×3",
        seal_od_mm: 50.0,
        bore_id_mm: 19.0,
        seal_thk_mm: 7.0,
        center_height_c1_mm: 170.0,
        tee_cross_span_mm: 75.0,
        flange_od_mm: 100.0,
        bcd_mm: 75.0,
        flange_thk_mm: 11.0,
        lining_thk_mm: 6.5,
    },
    PtfeElbowTeeCrossSpec {
        dn_mm: 25,
        body_pipe_spec: "45×3",
        seal_od_mm: 60.0,
        bore_id_mm: 23.0,
        seal_thk_mm: 7.0,
        center_height_c1_mm: 180.0,
        tee_cross_span_mm: 80.0,
        flange_od_mm: 110.0,
        bcd_mm: 85.0,
        flange_thk_mm: 12.0,
        lining_thk_mm: 8.0,
    },
    PtfeElbowTeeCrossSpec {
        dn_mm: 32,
        body_pipe_spec: "48×3",
        seal_od_mm: 70.0,
        bore_id_mm: 27.0,
        seal_thk_mm: 7.0,
        center_height_c1_mm: 200.0,
        tee_cross_span_mm: 90.0,
        flange_od_mm: 130.0,
        bcd_mm: 100.0,
        flange_thk_mm: 13.0,
        lining_thk_mm: 7.5,
    },
    PtfeElbowTeeCrossSpec {
        dn_mm: 40,
        body_pipe_spec: "57×3.5",
        seal_od_mm: 80.0,
        bore_id_mm: 35.0,
        seal_thk_mm: 7.0,
        center_height_c1_mm: 230.0,
        tee_cross_span_mm: 100.0,
        flange_od_mm: 140.0,
        bcd_mm: 110.0,
        flange_thk_mm: 14.0,
        lining_thk_mm: 7.5,
    },
    PtfeElbowTeeCrossSpec {
        dn_mm: 50,
        body_pipe_spec: "68×4",
        seal_od_mm: 95.0,
        bore_id_mm: 45.0,
        seal_thk_mm: 7.0,
        center_height_c1_mm: 244.0,
        tee_cross_span_mm: 115.0,
        flange_od_mm: 155.0,
        bcd_mm: 125.0,
        flange_thk_mm: 14.0,
        lining_thk_mm: 7.5,
    },
    PtfeElbowTeeCrossSpec {
        dn_mm: 65,
        body_pipe_spec: "89×4",
        seal_od_mm: 115.0,
        bore_id_mm: 64.0,
        seal_thk_mm: 10.0,
        center_height_c1_mm: 264.0,
        tee_cross_span_mm: 140.0,
        flange_od_mm: 175.0,
        bcd_mm: 145.0,
        flange_thk_mm: 16.0,
        lining_thk_mm: 8.5,
    },
    PtfeElbowTeeCrossSpec {
        dn_mm: 80,
        body_pipe_spec: "108×4",
        seal_od_mm: 130.0,
        bore_id_mm: 78.0,
        seal_thk_mm: 10.0,
        center_height_c1_mm: 276.0,
        tee_cross_span_mm: 160.0,
        flange_od_mm: 190.0,
        bcd_mm: 160.0,
        flange_thk_mm: 16.0,
        lining_thk_mm: 11.0,
    },
    PtfeElbowTeeCrossSpec {
        dn_mm: 100,
        body_pipe_spec: "114×4",
        seal_od_mm: 150.0,
        bore_id_mm: 87.0,
        seal_thk_mm: 10.0,
        center_height_c1_mm: 304.0,
        tee_cross_span_mm: 170.0,
        flange_od_mm: 210.0,
        bcd_mm: 180.0,
        flange_thk_mm: 18.0,
        lining_thk_mm: 9.5,
    },
    PtfeElbowTeeCrossSpec {
        dn_mm: 125,
        body_pipe_spec: "140×5",
        seal_od_mm: 180.0,
        bore_id_mm: 110.0,
        seal_thk_mm: 10.0,
        center_height_c1_mm: 380.0,
        tee_cross_span_mm: 240.0,
        flange_od_mm: 240.0,
        bcd_mm: 210.0,
        flange_thk_mm: 20.0,
        lining_thk_mm: 10.0,
    },
    PtfeElbowTeeCrossSpec {
        dn_mm: 150,
        body_pipe_spec: "168×5",
        seal_od_mm: 205.0,
        bore_id_mm: 130.0,
        seal_thk_mm: 10.0,
        center_height_c1_mm: 400.0,
        tee_cross_span_mm: 260.0,
        flange_od_mm: 275.0,
        bcd_mm: 240.0,
        flange_thk_mm: 20.0,
        lining_thk_mm: 14.0,
    },
    PtfeElbowTeeCrossSpec {
        dn_mm: 200,
        body_pipe_spec: "219×6.5",
        seal_od_mm: 265.0,
        bore_id_mm: 180.0,
        seal_thk_mm: 10.0,
        center_height_c1_mm: 460.0,
        tee_cross_span_mm: 280.0,
        flange_od_mm: 330.0,
        bcd_mm: 295.0,
        flange_thk_mm: 20.0,
        lining_thk_mm: 13.0,
    },
    PtfeElbowTeeCrossSpec {
        dn_mm: 250,
        body_pipe_spec: "273×8",
        seal_od_mm: 320.0,
        bore_id_mm: 230.0,
        seal_thk_mm: 12.0,
        center_height_c1_mm: 550.0,
        tee_cross_span_mm: 345.0,
        flange_od_mm: 385.0,
        bcd_mm: 350.0,
        flange_thk_mm: 23.0,
        lining_thk_mm: 13.5,
    },
    PtfeElbowTeeCrossSpec {
        dn_mm: 300,
        body_pipe_spec: "325×8",
        seal_od_mm: 365.0,
        bore_id_mm: 280.0,
        seal_thk_mm: 12.0,
        center_height_c1_mm: 600.0,
        tee_cross_span_mm: 400.0,
        flange_od_mm: 435.0,
        bcd_mm: 400.0,
        flange_thk_mm: 23.0,
        lining_thk_mm: 14.5,
    },
];

/// 按公称通径精确查询湖阳 PN1.6 衬氟弯头/三通/四通细部尺寸（未核准或表外 DN 返回 `None`）
#[must_use]
pub fn find_huyang_ptfe_elbow_tee_cross(dn_mm: u32) -> Option<&'static PtfeElbowTeeCrossSpec> {
    if !HUYANG_PTFE_ELBOW_TEE_CROSS_APPROVED {
        return None;
    }
    HUYANG_PTFE_ELBOW_TEE_CROSS_SPECS
        .iter()
        .find(|r| r.dn_mm == dn_mm)
}

/// 仅限手册只读预览未核准的湖阳 PN1.6 衬氟弯头/三通/四通细部尺寸（严禁用于下料与出图）
#[must_use]
pub fn preview_unapproved_ptfe_elbow_tee_cross(
    dn_mm: u32,
) -> Option<&'static PtfeElbowTeeCrossSpec> {
    HUYANG_PTFE_ELBOW_TEE_CROSS_SPECS
        .iter()
        .find(|r| r.dn_mm == dn_mm)
}

/// 审核 P0-1 软冻结核准状态：`false` 表示本表尚未核准。
///
/// 核准前置条件（缺一不可）：① 对照 HG/T 20538-2016 第 4.3~4.4 节与原始台账 Sheet2~4
/// 修复"三通/四通总长 C2+C3 小于中心高 C1"的几何矛盾；② 同步翻本旗为 `true`，
/// 此时几何不变量回归测试才会真正放行。数据修复与翻旗必须同一提交完成。
pub const HUYANG_PTFE_ELBOW_TEE_CROSS_APPROVED: bool = false;

/// 未核准状态下随表展示的强提示文案（UI 各展示处必须原样可见，禁止静默）
pub const HUYANG_PTFE_ELBOW_TEE_CROSS_UNAPPROVED_NOTE: &str = "⚠ 待核准：本表数值存在几何矛盾（总长小于中心高），须对照 HG/T 20538-2016 核准后方可用于下料与出图";

#[cfg(test)]
mod tests {
    use super::*;

    fn approx_eq(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn lining_thickness_table_is_complete_and_strictly_ascending() {
        assert_eq!(HUYANG_LINING_THICKNESS_SPECS.len(), 21);
        for pair in HUYANG_LINING_THICKNESS_SPECS.windows(2) {
            assert!(pair[0].dn_mm < pair[1].dn_mm);
        }
        assert!(find_huyang_lining_thickness(15).is_none());
        assert!(find_huyang_lining_thickness(1200).is_none());

        if let Some(dn50) = find_huyang_lining_thickness(50) {
            assert!(approx_eq(dn50.po_pipe_mm, 3.0));
            assert!(approx_eq(dn50.ptfe_mold_face_mm, 8.0));
            assert!(dn50.cut_auto_weld_mm.is_none());
        } else {
            unreachable!("DN50 must exist in HUYANG_LINING_THICKNESS_SPECS");
        }

        if let Some(dn65) = find_huyang_lining_thickness(65) {
            assert!(approx_eq(dn65.ptfe_mold_face_mm, 10.0));
            assert!(dn65.cut_auto_weld_mm.is_some_and(|v| approx_eq(v, 5.0)));
        } else {
            unreachable!("DN65 must exist in HUYANG_LINING_THICKNESS_SPECS");
        }

        if let Some(dn1000) = find_huyang_lining_thickness(1000) {
            assert!(approx_eq(dn1000.po_pipe_mm, 10.0));
            assert!(approx_eq(dn1000.po_face_mm, 10.0));
            assert!(approx_eq(dn1000.ptfe_mold_face_mm, 20.0));
            assert!(dn1000.cut_auto_weld_mm.is_some_and(|v| approx_eq(v, 10.0)));
            assert!(approx_eq(dn1000.cut_manual_horiz_mm, 10.0));
        } else {
            unreachable!("DN1000 must exist in HUYANG_LINING_THICKNESS_SPECS");
        }
    }

    #[test]
    fn loose_flange_ring_table_is_consistent_and_exact() {
        assert_eq!(HUYANG_LOOSE_FLANGE_RING_SPECS.len(), 17);
        for pair in HUYANG_LOOSE_FLANGE_RING_SPECS.windows(2) {
            assert!(pair[0].dn_mm < pair[1].dn_mm);
        }
        for row in HUYANG_LOOSE_FLANGE_RING_SPECS {
            assert!(row.od_isostatic_mm > row.od_straight_mm);
            assert!(row.od_straight_mm > row.id_mm);
            assert!(row.thickness_mm > 0.0);
        }
        assert!(find_huyang_loose_flange_ring(20).is_none());
        assert!(find_huyang_loose_flange_ring(700).is_none());

        if let Some(r) = find_huyang_loose_flange_ring(200) {
            assert!(approx_eq(r.od_isostatic_mm, 272.0));
            assert!(approx_eq(r.od_straight_mm, 268.0));
            assert!(approx_eq(r.id_mm, 222.0));
            assert!(approx_eq(r.thickness_mm, 20.0));
            assert!(approx_eq(r.flange_no_boss_note_mm, 22.0));
        } else {
            unreachable!("DN200 must exist in HUYANG_LOOSE_FLANGE_RING_SPECS");
        }
    }

    #[test]
    fn ptfe_gasket_table_is_consistent_and_exact() {
        assert_eq!(HUYANG_PTFE_GASKET_SPECS.len(), 16);
        for pair in HUYANG_PTFE_GASKET_SPECS.windows(2) {
            assert!(pair[0].dn_mm < pair[1].dn_mm);
        }
        for row in HUYANG_PTFE_GASKET_SPECS {
            assert!(row.od_mm > row.id_mm);
        }
        assert!(find_huyang_ptfe_gasket(600).is_none());

        if let Some(g) = find_huyang_ptfe_gasket(150) {
            assert!(approx_eq(g.id_mm, 160.0));
            assert!(approx_eq(g.od_mm, 214.0));
        } else {
            unreachable!("DN150 must exist in HUYANG_PTFE_GASKET_SPECS");
        }
    }

    #[test]
    fn lifting_blind_table_is_consistent_and_exact() {
        assert_eq!(HUYANG_LIFTING_BLIND_SPECS.len(), 18);
        for pair in HUYANG_LIFTING_BLIND_SPECS.windows(2) {
            assert!(pair[0].dn_mm < pair[1].dn_mm);
        }
        for row in HUYANG_LIFTING_BLIND_SPECS {
            assert!(row.od_mm > row.bcd_mm);
            assert!(row.bolt_count >= 4);
            assert!(row.thickness_mm >= 6.0);
        }
        assert!(find_huyang_lifting_blind(800).is_none());

        if let Some(b) = find_huyang_lifting_blind(500) {
            assert!(approx_eq(b.bcd_mm, 620.0));
            assert!(approx_eq(b.bolt_hole_mm, 22.0));
            assert_eq!(b.bolt_count, 8);
            assert!(approx_eq(b.od_mm, 664.0));
            assert!(approx_eq(b.thickness_mm, 10.0));
        } else {
            unreachable!("DN500 must exist in HUYANG_LIFTING_BLIND_SPECS");
        }
    }

    #[test]
    fn confirmed_pipe_liner_and_drain_ring_tables_are_exact() {
        assert_eq!(HUYANG_CONFIRMED_PIPE_LINER_SPECS.len(), 21);
        for pair in HUYANG_CONFIRMED_PIPE_LINER_SPECS.windows(2) {
            assert!(pair[0].dn_mm < pair[1].dn_mm);
        }
        assert!(find_huyang_confirmed_pipe_liner(1200).is_none());
        if let Some(p150) = find_huyang_confirmed_pipe_liner(150) {
            assert!(approx_eq(p150.asme_steel_od_mm, 168.0));
            assert!(approx_eq(p150.gb_steel_od_mm, 159.0));
            assert!(p150.ptfe_gb_od_mm.is_some_and(|v| approx_eq(v, 149.0)));
            assert!(p150.ptfe_thk_mm.is_some_and(|v| approx_eq(v, 4.0)));
        } else {
            unreachable!("DN150 must exist in HUYANG_CONFIRMED_PIPE_LINER_SPECS");
        }
        if let Some(p600) = find_huyang_confirmed_pipe_liner(600) {
            assert!(p600.ptfe_thk_mm.is_none());
        } else {
            unreachable!("DN600 must exist in HUYANG_CONFIRMED_PIPE_LINER_SPECS");
        }

        assert_eq!(HUYANG_DRAIN_RING_SPECS.len(), 15);
        assert!(find_huyang_drain_ring("PTFE", 500, 50).is_some_and(|r| approx_eq(r.d3_mm, 622.0)));
        assert!(
            find_huyang_drain_ring("PO", 100, 25).is_some_and(|r| approx_eq(r.length_l_mm, 80.0))
        );
        assert!(find_huyang_drain_ring("PTFE", 999, 25).is_none());
    }

    #[test]
    fn lined_fitting_table_is_complete_and_exact() {
        assert_eq!(HUYANG_LINED_FITTING_SPECS.len(), 21);
        for pair in HUYANG_LINED_FITTING_SPECS.windows(2) {
            assert!(pair[0].dn_mm < pair[1].dn_mm);
        }
        assert!(find_huyang_lined_fitting(15).is_none());
        if let Some(f100) = find_huyang_lined_fitting(100) {
            assert!(approx_eq(f100.elbow90_center_to_face_a_mm, 155.0));
            assert!(approx_eq(f100.elbow45_center_to_face_b_mm, 102.0));
            assert!(approx_eq(f100.tee_cross_center_to_face_c_mm, 165.0));
            assert!(
                f100.ptfe_elbow_face_thk_mm
                    .is_some_and(|v| approx_eq(v, 15.0))
            );
        } else {
            unreachable!("DN100 must exist in HUYANG_LINED_FITTING_SPECS");
        }
        if let Some(f450) = find_huyang_lined_fitting(450) {
            assert!(f450.ptfe_elbow_face_thk_mm.is_none());
        } else {
            unreachable!("DN450 must exist in HUYANG_LINED_FITTING_SPECS");
        }
    }

    #[test]
    fn ptfe_flare_mold_gb_and_asme_tables_are_complete_and_exact() {
        assert_eq!(HUYANG_PTFE_FLARE_MOLD_GB_SPECS.len(), 16);
        assert_eq!(HUYANG_PTFE_FLARE_MOLD_ASME_SPECS.len(), 16);
        for pair in HUYANG_PTFE_FLARE_MOLD_GB_SPECS.windows(2) {
            assert!(pair[0].dn_mm < pair[1].dn_mm);
        }
        for pair in HUYANG_PTFE_FLARE_MOLD_ASME_SPECS.windows(2) {
            assert!(pair[0].dn_mm < pair[1].dn_mm);
        }
        assert!(find_huyang_ptfe_flare_mold(false, 600).is_none());
        assert!(find_huyang_ptfe_flare_mold(true, 15).is_none());
        if let Some(gb100) = find_huyang_ptfe_flare_mold(false, 100) {
            assert!(approx_eq(gb100.seal_od_mm, 155.0));
            assert!(approx_eq(gb100.flat_l4_mm, 165.0));
            assert!(gb100.h2_mm.is_some_and(|v| approx_eq(v, 37.0)));
        } else {
            unreachable!("DN100 GB flare mold must exist");
        }
        if let Some(asme350) = find_huyang_ptfe_flare_mold(true, 350) {
            assert!(approx_eq(asme350.seal_od_mm, 412.8));
            assert!(asme350.h2_mm.is_none());
        } else {
            unreachable!("DN350 ASME flare mold must exist");
        }
    }

    #[test]
    fn ptfe_sight_glass_table_is_complete_and_exact() {
        assert_eq!(HUYANG_PTFE_SIGHT_GLASS_SPECS.len(), 14);
        for pair in HUYANG_PTFE_SIGHT_GLASS_SPECS.windows(2) {
            assert!(pair[0].dn_mm < pair[1].dn_mm);
        }
        assert!(find_huyang_ptfe_sight_glass(400).is_none());
        if let Some(sg100) = find_huyang_ptfe_sight_glass(100) {
            assert!(approx_eq(sg100.length_c1_mm, 304.0));
            assert_eq!(sg100.glass_spec, "155×15");
        } else {
            unreachable!("DN100 PTFE sight glass must exist");
        }
    }

    #[test]
    fn ptfe_lined_pipe_table_is_complete_and_exact() {
        assert_eq!(HUYANG_PTFE_LINED_PIPE_SPECS.len(), 14);
        for pair in HUYANG_PTFE_LINED_PIPE_SPECS.windows(2) {
            assert!(pair[0].dn_mm < pair[1].dn_mm);
        }
        assert!(find_huyang_ptfe_lined_pipe(350).is_none());
        if let Some(p150) = find_huyang_ptfe_lined_pipe(150) {
            assert_eq!(p150.steel_pipe_spec, "159×5");
            assert!(approx_eq(p150.ptfe_od_mm, 151.0));
            assert!(approx_eq(p150.lining_thk_mm, 4.0));
        } else {
            unreachable!("DN150 PTFE lined pipe must exist");
        }
    }

    #[test]
    fn ptfe_reducer_table_is_complete_and_exact() {
        assert_eq!(HUYANG_PTFE_REDUCER_SPECS.len(), 13);
        for pair in HUYANG_PTFE_REDUCER_SPECS.windows(2) {
            assert!(pair[0].dn_mm < pair[1].dn_mm);
        }
        assert!(find_huyang_ptfe_reducer(15).is_none());
        if let Some(r100) = find_huyang_ptfe_reducer(100) {
            assert_eq!(r100.body_pipe_spec, "114×4");
            assert!(approx_eq(r100.height_h_mm, 110.0));
        } else {
            unreachable!("DN100 PTFE reducer must exist");
        }
    }

    #[test]
    fn ptfe_elbow_tee_cross_table_is_complete_and_exact() {
        assert_eq!(HUYANG_PTFE_ELBOW_TEE_CROSS_SPECS.len(), 14);
        for pair in HUYANG_PTFE_ELBOW_TEE_CROSS_SPECS.windows(2) {
            assert!(pair[0].dn_mm < pair[1].dn_mm);
        }
        assert!(preview_unapproved_ptfe_elbow_tee_cross(400).is_none());
        if let Some(e150) = preview_unapproved_ptfe_elbow_tee_cross(150) {
            assert_eq!(e150.body_pipe_spec, "168×5");
            assert!(approx_eq(e150.center_height_c1_mm, 400.0));
            assert!(approx_eq(e150.tee_cross_span_mm, 260.0));
            assert!(approx_eq(e150.lining_thk_mm, 14.0));
        } else {
            unreachable!("DN150 PTFE elbow/tee/cross must exist");
        }
    }

    #[test]
    fn test_unapproved_ptfe_table_blocked() {
        const {
            assert!(!HUYANG_PTFE_ELBOW_TEE_CROSS_APPROVED);
        }
        assert!(find_huyang_ptfe_elbow_tee_cross(150).is_none());
        assert!(preview_unapproved_ptfe_elbow_tee_cross(150).is_some());
    }

    /// 审核 P0-1 回归：矛盾数据未修复前，软冻结旗必须保持 false。
    /// 数据修复与翻旗须同一提交完成——翻旗后本测试的几何不变量检查才真正放行。
    /// （三个条件并入一条运行期断言，避免对常量旗裸断言触发 clippy::assertions_on_constants）
    #[test]
    fn ptfe_elbow_tee_cross_stays_soft_frozen_until_geometry_verified() {
        let consistent = HUYANG_PTFE_ELBOW_TEE_CROSS_SPECS
            .iter()
            .all(|r| r.tee_cross_span_mm >= r.center_height_c1_mm);
        let note_present = HUYANG_PTFE_ELBOW_TEE_CROSS_UNAPPROVED_NOTE.contains("待核准");
        assert!(
            !consistent && !HUYANG_PTFE_ELBOW_TEE_CROSS_APPROVED && note_present,
            "P0-1 软冻结必须成立：①表内存在总长 C2+C3 < 中心高 C1 的矛盾 \
             ②APPROVED 旗保持 false ③未核准提示文案在场；\
             修复数据后须同一提交翻旗为 true（届时几何不变量才会放行）"
        );
    }
}
