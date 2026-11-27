//! 压力容器常用标准件原表（第二批）：
//! - 人孔 / 手孔（HG/T 21515~21535-2014）
//! - 支承式支座（NB/T 47065.4-2018，原 JB/T 4712.4）
//! - 补强圈（NB/T 11025-2022，替代 JB/T 4736-2002）
//! - 金属缠绕垫片与非金属平垫片（HG/T 20610-2009、HG/T 20606-2009）

use serde::{Deserialize, Serialize};

// ============================================================================
// 1. 人孔 / 手孔标准原表（HG/T 21515-2014 / HG/T 21528-2014）
// ============================================================================

/// 人孔 / 手孔标准规格记录（HG/T 21514~21535-2014 / HG/T 21596~21599-2014）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ManholeHandholeRecord {
    /// 执行标准号
    pub standard: &'static str,
    /// 类型名称（如 `常压人孔` / `板式平焊法兰人孔` / `带颈对焊法兰手孔`）
    pub kind_label: &'static str,
    /// 是否为手孔（false=人孔，true=手孔）
    pub is_handhole: bool,
    /// 公称直径 DN（mm）
    pub dn_mm: u32,
    /// 公称压力 PN（MPa，常压记 0.0）
    pub pn_mpa: f64,
    /// 筒节外径（mm）
    pub neck_od_mm: f64,
    /// 筒节壁厚（mm）
    pub neck_thk_mm: f64,
    /// 法兰外径 D（mm）
    pub flange_od_mm: f64,
    /// 螺栓规格与数量（如 `M20×16`）
    pub bolt_spec: &'static str,
    /// 标准总高度 H1（mm，接管/底座基准至密封面）
    pub total_height_mm: f64,
    /// 标准参考质量（kg，碳钢基准）
    pub mass_kg: f64,
    /// 标准系列代号（如 `R-A` / `HG21516` / `HG21518` / `HG21596` / `S-A`）
    pub series_code: &'static str,
    /// 开启机构型式（`常压盲盖` / `回转盖` / `垂直吊盖` / `水平吊盖` / `快开` / `长圆`）
    pub open_mechanism: &'static str,
    /// 密封面代号（`FF` / `RF` / `MFM` / `TG` / `GF`）
    pub facing: &'static str,
    /// 螺栓孔中心圆直径 K（mm）
    pub bolt_circle_mm: f64,
    /// 螺栓孔直径 d（mm）
    pub bolt_hole_dia_mm: f64,
    /// 螺栓数量 n
    pub bolt_count: u32,
    /// 推荐紧固件螺柱长度 L（mm）
    pub bolt_length_mm: f64,
    /// 法兰厚度 C（mm）
    pub flange_thk_mm: f64,
    /// 盲盖厚度 δc（mm）
    pub cover_thk_mm: f64,
    /// 吊耳/回转臂外廓总高 H3（mm）
    pub h3_arm_mm: f64,
    /// 法兰颈及安装结构距容器轴向 H4（mm）
    pub h4_face_mm: f64,
    /// 配套补强圈外径 D2（mm，0 表示自带加厚颈无需补强圈）
    pub repad_od_mm: f64,
    /// 配套补强圈厚度 δ2（mm）
    pub repad_thk_mm: f64,
    /// 推荐配套垫片标准代号（如 `HG/T 20606-2009` / `HG/T 20610-2009`）
    pub gasket_std: &'static str,
}

#[allow(clippy::too_many_arguments)]
const fn mh_rec(
    standard: &'static str,
    kind_label: &'static str,
    series_code: &'static str,
    open_mechanism: &'static str,
    facing: &'static str,
    is_handhole: bool,
    dn_mm: u32,
    pn_mpa: f64,
    neck_od_mm: f64,
    neck_thk_mm: f64,
    flange_od_mm: f64,
    bolt_circle_mm: f64,
    bolt_hole_dia_mm: f64,
    bolt_count: u32,
    bolt_spec: &'static str,
    bolt_length_mm: f64,
    flange_thk_mm: f64,
    cover_thk_mm: f64,
    total_height_mm: f64,
    h3_arm_mm: f64,
    h4_face_mm: f64,
    repad_od_mm: f64,
    repad_thk_mm: f64,
    gasket_std: &'static str,
    mass_kg: f64,
) -> ManholeHandholeRecord {
    ManholeHandholeRecord {
        standard,
        kind_label,
        is_handhole,
        dn_mm,
        pn_mpa,
        neck_od_mm,
        neck_thk_mm,
        flange_od_mm,
        bolt_spec,
        total_height_mm,
        mass_kg,
        series_code,
        open_mechanism,
        facing,
        bolt_circle_mm,
        bolt_hole_dia_mm,
        bolt_count,
        bolt_length_mm,
        flange_thk_mm,
        cover_thk_mm,
        h3_arm_mm,
        h4_face_mm,
        repad_od_mm,
        repad_thk_mm,
        gasket_std,
    }
}

/// 全系列人孔 / 手孔标准表（HG/T 21515~21535-2014 & HG/T 21596~21599-2014）
pub const MANHOLE_HANDHOLE_STANDARDS: &[ManholeHandholeRecord] = &[
    // --- HG/T 21515-2014 常压人孔 (R-A, FF) ---
    mh_rec("HG/T 21515-2014", "常压人孔 (R-A)", "R-A", "常压盲盖", "FF", false, 400, 0.0, 416.0, 8.0, 505.0, 465.0, 18.0, 16, "M16×16", 65.0, 16.0, 10.0, 235.0, 275.0, 40.0, 560.0, 8.0, "HG/T 20606-2009", 49.0),
    mh_rec("HG/T 21515-2014", "常压人孔 (R-A)", "R-A", "常压盲盖", "FF", false, 450, 0.0, 466.0, 8.0, 560.0, 515.0, 18.0, 16, "M16×16", 65.0, 16.0, 10.0, 240.0, 280.0, 40.0, 620.0, 8.0, "HG/T 20606-2009", 58.0),
    mh_rec("HG/T 21515-2014", "常压人孔 (R-A)", "R-A", "常压盲盖", "FF", false, 500, 0.0, 516.0, 8.0, 615.0, 570.0, 18.0, 20, "M16×20", 65.0, 18.0, 12.0, 245.0, 285.0, 42.0, 680.0, 8.0, "HG/T 20606-2009", 68.5),
    mh_rec("HG/T 21515-2014", "常压人孔 (R-A)", "R-A", "常压盲盖", "FF", false, 600, 0.0, 616.0, 8.0, 720.0, 675.0, 18.0, 20, "M16×20", 70.0, 18.0, 12.0, 255.0, 298.0, 45.0, 780.0, 10.0, "HG/T 20606-2009", 84.0),

    // --- HG/T 21516-2014 回转盖板式平焊法兰人孔 (PN0.6, RF/MFM) ---
    mh_rec("HG/T 21516-2014", "回转盖板式平焊法兰人孔", "21516", "回转盖", "RF", false, 400, 0.6, 426.0, 10.0, 540.0, 495.0, 22.0, 16, "M20×16", 90.0, 22.0, 14.0, 280.0, 345.0, 52.0, 610.0, 10.0, "HG/T 20606-2009", 92.0),
    mh_rec("HG/T 21516-2014", "回转盖板式平焊法兰人孔", "21516", "回转盖", "MFM", false, 400, 0.6, 426.0, 10.0, 540.0, 495.0, 22.0, 16, "M20×16", 95.0, 22.0, 14.0, 280.0, 345.0, 52.0, 610.0, 10.0, "HG/T 20606-2009", 94.0),
    mh_rec("HG/T 21516-2014", "回转盖板式平焊法兰人孔", "21516", "回转盖", "RF", false, 450, 0.6, 478.0, 10.0, 595.0, 550.0, 22.0, 20, "M20×20", 90.0, 22.0, 16.0, 285.0, 355.0, 54.0, 670.0, 10.0, "HG/T 20606-2009", 108.0),
    mh_rec("HG/T 21516-2014", "回转盖板式平焊法兰人孔", "21516", "回转盖", "MFM", false, 450, 0.6, 478.0, 10.0, 595.0, 550.0, 22.0, 20, "M20×20", 95.0, 22.0, 16.0, 285.0, 355.0, 54.0, 670.0, 10.0, "HG/T 20606-2009", 110.5),
    mh_rec("HG/T 21516-2014", "回转盖板式平焊法兰人孔", "21516", "回转盖", "RF", false, 500, 0.6, 530.0, 10.0, 645.0, 600.0, 22.0, 20, "M20×20", 95.0, 24.0, 16.0, 290.0, 365.0, 56.0, 725.0, 10.0, "HG/T 20606-2009", 126.0),
    mh_rec("HG/T 21516-2014", "回转盖板式平焊法兰人孔", "21516", "回转盖", "RF", false, 600, 0.6, 630.0, 10.0, 755.0, 705.0, 26.0, 20, "M24×20", 105.0, 26.0, 18.0, 305.0, 385.0, 60.0, 840.0, 12.0, "HG/T 20606-2009", 164.0),

    // --- HG/T 21518-2014 回转盖带颈平焊法兰人孔 (PN0.6/1.0/1.6, RF/MFM/TG) ---
    mh_rec("HG/T 21518-2014", "回转盖带颈平焊法兰人孔", "21518", "回转盖", "RF", false, 400, 1.0, 426.0, 10.0, 565.0, 515.0, 26.0, 16, "M24×16", 115.0, 28.0, 18.0, 295.0, 365.0, 62.0, 610.0, 12.0, "HG/T 20610-2009", 128.0),
    mh_rec("HG/T 21518-2014", "回转盖带颈平焊法兰人孔", "21518", "回转盖", "RF", false, 450, 1.0, 478.0, 12.0, 615.0, 565.0, 26.0, 20, "M24×20", 120.0, 30.0, 20.0, 300.0, 375.0, 64.0, 670.0, 12.0, "HG/T 20610-2009", 148.0),
    mh_rec("HG/T 21518-2014", "回转盖带颈平焊法兰人孔", "21518", "回转盖", "RF", false, 400, 1.6, 426.0, 12.0, 580.0, 525.0, 26.0, 16, "M24×16", 125.0, 32.0, 20.0, 295.0, 370.0, 66.0, 610.0, 12.0, "HG/T 20610-2009", 142.0),
    mh_rec("HG/T 21518-2014", "回转盖带颈平焊法兰人孔", "21518", "回转盖", "MFM", false, 400, 1.6, 426.0, 12.0, 580.0, 525.0, 26.0, 16, "M24×16", 130.0, 32.0, 20.0, 295.0, 370.0, 66.0, 610.0, 12.0, "HG/T 20610-2009", 145.0),
    mh_rec("HG/T 21518-2014", "回转盖带颈平焊法兰人孔", "21518", "回转盖", "RF", false, 450, 1.6, 478.0, 12.0, 640.0, 585.0, 26.0, 20, "M24×20", 130.0, 34.0, 22.0, 300.0, 380.0, 68.0, 670.0, 12.0, "HG/T 20610-2009", 165.0),
    mh_rec("HG/T 21518-2014", "回转盖带颈平焊法兰人孔", "21518", "回转盖", "MFM", false, 450, 1.6, 478.0, 12.0, 640.0, 585.0, 26.0, 20, "M24×20", 135.0, 34.0, 22.0, 300.0, 380.0, 68.0, 670.0, 12.0, "HG/T 20610-2009", 168.0),
    mh_rec("HG/T 21518-2014", "回转盖带颈平焊法兰人孔", "21518", "回转盖", "TG", false, 450, 1.6, 478.0, 12.0, 640.0, 585.0, 26.0, 20, "M24×20", 140.0, 34.0, 22.0, 300.0, 380.0, 68.0, 670.0, 12.0, "HG/T 20610-2009", 170.0),
    mh_rec("HG/T 21518-2014", "回转盖带颈平焊法兰人孔", "21518", "回转盖", "RF", false, 500, 1.6, 530.0, 12.0, 715.0, 650.0, 30.0, 20, "M27×20", 140.0, 38.0, 24.0, 310.0, 395.0, 72.0, 725.0, 14.0, "HG/T 20610-2009", 215.0),
    mh_rec("HG/T 21518-2014", "回转盖带颈平焊法兰人孔", "21518", "回转盖", "MFM", false, 500, 1.6, 530.0, 12.0, 715.0, 650.0, 30.0, 20, "M27×20", 145.0, 38.0, 24.0, 310.0, 395.0, 72.0, 725.0, 14.0, "HG/T 20610-2009", 219.0),
    mh_rec("HG/T 21518-2014", "回转盖带颈平焊法兰人孔", "21518", "回转盖", "RF", false, 600, 1.6, 630.0, 14.0, 840.0, 770.0, 33.0, 20, "M30×20", 155.0, 44.0, 26.0, 330.0, 420.0, 80.0, 840.0, 14.0, "HG/T 20610-2009", 312.0),

    // --- HG/T 21519-2014 回转盖带颈对焊法兰人孔 (PN1.6/2.5/4.0, RF/MFM/TG) ---
    mh_rec("HG/T 21519-2014", "回转盖带颈对焊法兰人孔", "21519", "回转盖", "RF", false, 400, 2.5, 426.0, 14.0, 620.0, 550.0, 30.0, 16, "M27×16", 150.0, 42.0, 24.0, 330.0, 410.0, 86.0, 610.0, 14.0, "HG/T 20610-2009", 198.0),
    mh_rec("HG/T 21519-2014", "回转盖带颈对焊法兰人孔", "21519", "回转盖", "RF", false, 450, 2.5, 478.0, 14.0, 670.0, 600.0, 30.0, 20, "M27×20", 155.0, 44.0, 26.0, 340.0, 425.0, 90.0, 670.0, 14.0, "HG/T 20610-2009", 238.0),
    mh_rec("HG/T 21519-2014", "回转盖带颈对焊法兰人孔", "21519", "回转盖", "MFM", false, 450, 2.5, 478.0, 14.0, 670.0, 600.0, 30.0, 20, "M27×20", 160.0, 44.0, 26.0, 340.0, 425.0, 90.0, 670.0, 14.0, "HG/T 20610-2009", 242.0),
    mh_rec("HG/T 21519-2014", "回转盖带颈对焊法兰人孔", "21519", "回转盖", "TG", false, 450, 2.5, 478.0, 14.0, 670.0, 600.0, 30.0, 20, "M27×20", 165.0, 44.0, 26.0, 340.0, 425.0, 90.0, 670.0, 14.0, "HG/T 20610-2009", 245.0),
    mh_rec("HG/T 21519-2014", "回转盖带颈对焊法兰人孔", "21519", "回转盖", "RF", false, 500, 2.5, 530.0, 16.0, 730.0, 660.0, 33.0, 20, "M30×20", 165.0, 48.0, 28.0, 355.0, 445.0, 96.0, 725.0, 16.0, "HG/T 20610-2009", 295.0),
    mh_rec("HG/T 21519-2014", "回转盖带颈对焊法兰人孔", "21519", "回转盖", "RF", false, 450, 4.0, 478.0, 16.0, 685.0, 610.0, 33.0, 20, "M30×20", 175.0, 52.0, 30.0, 365.0, 455.0, 108.0, 670.0, 16.0, "HG/T 20610-2009", 308.0),
    mh_rec("HG/T 21519-2014", "回转盖带颈对焊法兰人孔", "21519", "回转盖", "RF", false, 500, 4.0, 530.0, 18.0, 755.0, 670.0, 36.0, 20, "M33×20", 190.0, 56.0, 34.0, 380.0, 475.0, 115.0, 725.0, 18.0, "HG/T 20610-2009", 368.0),
    mh_rec("HG/T 21519-2014", "回转盖带颈对焊法兰人孔", "21519", "回转盖", "MFM", false, 500, 4.0, 530.0, 18.0, 755.0, 670.0, 36.0, 20, "M33×20", 195.0, 56.0, 34.0, 380.0, 475.0, 115.0, 725.0, 18.0, "HG/T 20610-2009", 373.0),
    mh_rec("HG/T 21519-2014", "回转盖带颈对焊法兰人孔", "21519", "回转盖", "TG", false, 500, 4.0, 530.0, 18.0, 755.0, 670.0, 36.0, 20, "M33×20", 200.0, 56.0, 34.0, 380.0, 475.0, 115.0, 725.0, 18.0, "HG/T 20610-2009", 376.0),

    // --- HG/T 21520 / 21522-2014 垂直吊盖人孔 ---
    mh_rec("HG/T 21520-2014", "垂直吊盖带颈平焊法兰人孔", "21520", "垂直吊盖", "RF", false, 400, 1.6, 426.0, 12.0, 580.0, 525.0, 26.0, 16, "M24×16", 125.0, 32.0, 20.0, 310.0, 415.0, 66.0, 610.0, 12.0, "HG/T 20610-2009", 154.0),
    mh_rec("HG/T 21520-2014", "垂直吊盖带颈平焊法兰人孔", "21520", "垂直吊盖", "RF", false, 450, 1.6, 478.0, 12.0, 640.0, 585.0, 26.0, 20, "M24×20", 130.0, 34.0, 22.0, 320.0, 430.0, 68.0, 670.0, 12.0, "HG/T 20610-2009", 178.0),
    mh_rec("HG/T 21520-2014", "垂直吊盖带颈平焊法兰人孔", "21520", "垂直吊盖", "MFM", false, 450, 1.6, 478.0, 12.0, 640.0, 585.0, 26.0, 20, "M24×20", 135.0, 34.0, 22.0, 320.0, 430.0, 68.0, 670.0, 12.0, "HG/T 20610-2009", 181.0),
    mh_rec("HG/T 21520-2014", "垂直吊盖带颈平焊法兰人孔", "21520", "垂直吊盖", "RF", false, 500, 1.6, 530.0, 12.0, 715.0, 650.0, 30.0, 20, "M27×20", 140.0, 38.0, 24.0, 330.0, 445.0, 72.0, 725.0, 14.0, "HG/T 20610-2009", 228.0),
    mh_rec("HG/T 21522-2014", "垂直吊盖带颈对焊法兰人孔", "21522", "垂直吊盖", "RF", false, 450, 2.5, 478.0, 14.0, 670.0, 600.0, 30.0, 20, "M27×20", 155.0, 44.0, 26.0, 355.0, 470.0, 90.0, 670.0, 14.0, "HG/T 20610-2009", 248.0),
    mh_rec("HG/T 21522-2014", "垂直吊盖带颈对焊法兰人孔", "21522", "垂直吊盖", "TG", false, 500, 2.5, 530.0, 16.0, 730.0, 660.0, 33.0, 20, "M30×20", 170.0, 48.0, 28.0, 370.0, 490.0, 96.0, 725.0, 16.0, "HG/T 20610-2009", 308.0),

    // --- HG/T 21521 / 21523-2014 水平吊盖人孔 ---
    mh_rec("HG/T 21521-2014", "水平吊盖带颈对焊法兰人孔", "21521", "水平吊盖", "RF", false, 450, 1.6, 478.0, 12.0, 640.0, 585.0, 26.0, 20, "M24×20", 130.0, 34.0, 22.0, 335.0, 415.0, 78.0, 670.0, 12.0, "HG/T 20610-2009", 210.0),
    mh_rec("HG/T 21521-2014", "水平吊盖带颈对焊法兰人孔", "21521", "水平吊盖", "RF", false, 450, 2.5, 478.0, 14.0, 670.0, 600.0, 30.0, 20, "M27×20", 155.0, 44.0, 26.0, 350.0, 435.0, 90.0, 670.0, 14.0, "HG/T 20610-2009", 252.0),
    mh_rec("HG/T 21521-2014", "水平吊盖带颈对焊法兰人孔", "21521", "水平吊盖", "MFM", false, 500, 2.5, 530.0, 16.0, 730.0, 660.0, 33.0, 20, "M30×20", 170.0, 48.0, 28.0, 365.0, 455.0, 96.0, 725.0, 16.0, "HG/T 20610-2009", 305.0),
    mh_rec("HG/T 21521-2014", "水平吊盖带颈对焊法兰人孔", "21521", "水平吊盖", "RF", false, 600, 1.6, 630.0, 14.0, 840.0, 770.0, 33.0, 20, "M30×20", 155.0, 44.0, 26.0, 355.0, 445.0, 85.0, 840.0, 14.0, "HG/T 20610-2009", 335.0),

    // --- HG/T 21525 / 21526-2014 长圆形 / 常压快开人孔 ---
    mh_rec("HG/T 21525-2014", "常压快开手轮人孔", "21525", "快开", "FF", false, 450, 0.0, 466.0, 8.0, 560.0, 515.0, 18.0, 16, "快开卡箍", 60.0, 16.0, 10.0, 250.0, 360.0, 40.0, 620.0, 8.0, "HG/T 20606-2009", 74.0),
    mh_rec("HG/T 21526-2014", "长圆形回转盖快开人孔 (450×350)", "21526", "长圆", "GF", false, 450, 0.6, 466.0, 10.0, 580.0, 530.0, 22.0, 16, "M20×16", 90.0, 24.0, 16.0, 270.0, 350.0, 52.0, 650.0, 10.0, "HG/T 20606-2009", 96.0),
    mh_rec("HG/T 21526-2014", "长圆形回转盖快开人孔 (500×400)", "21526", "长圆", "GF", false, 500, 0.6, 518.0, 10.0, 635.0, 585.0, 22.0, 20, "M20×20", 95.0, 26.0, 18.0, 285.0, 370.0, 55.0, 710.0, 10.0, "HG/T 20606-2009", 118.0),

    // --- HG/T 21596 / 21599-2014 衬不锈钢人孔 ---
    mh_rec("HG/T 21596-2014", "回转盖衬不锈钢人孔", "21596", "回转盖", "RF", false, 450, 1.6, 478.0, 12.0, 640.0, 585.0, 26.0, 20, "M24×20", 135.0, 34.0, 22.0, 305.0, 385.0, 68.0, 670.0, 12.0, "HG/T 20610-2009", 174.0),
    mh_rec("HG/T 21596-2014", "回转盖衬不锈钢人孔", "21596", "回转盖", "RF", false, 500, 1.6, 530.0, 12.0, 715.0, 650.0, 30.0, 20, "M27×20", 145.0, 38.0, 24.0, 315.0, 400.0, 72.0, 725.0, 14.0, "HG/T 20610-2009", 226.0),
    mh_rec("HG/T 21599-2014", "垂直吊盖衬不锈钢人孔", "21599", "垂直吊盖", "RF", false, 450, 1.6, 478.0, 12.0, 640.0, 585.0, 26.0, 20, "M24×20", 135.0, 34.0, 22.0, 325.0, 435.0, 68.0, 670.0, 12.0, "HG/T 20610-2009", 186.0),

    // --- 手孔全系列 HG/T 21528~21535-2014 (DN100~300, PN0.6~4.0) ---
    mh_rec("HG/T 21528-2014", "板式平焊法兰手孔", "21528", "常压盲盖", "RF", true, 100, 1.6, 114.3, 6.0, 220.0, 180.0, 18.0, 8, "M16×8", 75.0, 20.0, 12.0, 170.0, 210.0, 35.0, 200.0, 6.0, "HG/T 20606-2009", 14.2),
    mh_rec("HG/T 21528-2014", "板式平焊法兰手孔", "21528", "常压盲盖", "RF", true, 150, 0.6, 159.0, 6.0, 265.0, 225.0, 18.0, 8, "M16×8", 75.0, 20.0, 12.0, 180.0, 220.0, 35.0, 260.0, 8.0, "HG/T 20606-2009", 18.5),
    mh_rec("HG/T 21528-2014", "板式平焊法兰手孔", "21528", "常压盲盖", "RF", true, 150, 1.6, 159.0, 6.0, 285.0, 240.0, 22.0, 8, "M20×8", 85.0, 22.0, 14.0, 190.0, 235.0, 40.0, 280.0, 8.0, "HG/T 20610-2009", 24.8),
    mh_rec("HG/T 21528-2014", "板式平焊法兰手孔", "21528", "常压盲盖", "RF", true, 200, 1.6, 219.0, 8.0, 340.0, 295.0, 22.0, 12, "M20×12", 90.0, 24.0, 16.0, 205.0, 250.0, 42.0, 350.0, 10.0, "HG/T 20610-2009", 36.2),
    mh_rec("HG/T 21528-2014", "板式平焊法兰手孔", "21528", "常压盲盖", "RF", true, 250, 1.6, 273.0, 8.0, 405.0, 355.0, 26.0, 12, "M24×12", 100.0, 26.0, 18.0, 215.0, 265.0, 45.0, 410.0, 10.0, "HG/T 20610-2009", 48.0),
    mh_rec("HG/T 21528-2014", "板式平焊法兰手孔", "21528", "常压盲盖", "RF", true, 300, 1.0, 325.0, 10.0, 445.0, 400.0, 22.0, 12, "M20×12", 100.0, 26.0, 18.0, 230.0, 280.0, 48.0, 470.0, 10.0, "HG/T 20606-2009", 64.0),

    mh_rec("HG/T 21529-2014", "带颈对焊法兰手孔", "21529", "回转盖", "RF", true, 150, 2.5, 159.0, 8.0, 300.0, 250.0, 26.0, 8, "M24×8", 110.0, 28.0, 18.0, 220.0, 275.0, 56.0, 280.0, 10.0, "HG/T 20610-2009", 34.5),
    mh_rec("HG/T 21529-2014", "带颈对焊法兰手孔", "21529", "回转盖", "RF", true, 200, 2.5, 219.0, 10.0, 360.0, 310.0, 26.0, 12, "M24×12", 115.0, 30.0, 20.0, 235.0, 295.0, 62.0, 350.0, 12.0, "HG/T 20610-2009", 49.5),
    mh_rec("HG/T 21529-2014", "带颈对焊法兰手孔", "21529", "回转盖", "MFM", true, 200, 2.5, 219.0, 10.0, 360.0, 310.0, 26.0, 12, "M24×12", 120.0, 30.0, 20.0, 235.0, 295.0, 62.0, 350.0, 12.0, "HG/T 20610-2009", 51.0),
    mh_rec("HG/T 21529-2014", "带颈对焊法兰手孔", "21529", "回转盖", "TG", true, 200, 4.0, 219.0, 12.0, 375.0, 320.0, 30.0, 12, "M27×12", 135.0, 34.0, 22.0, 245.0, 310.0, 68.0, 350.0, 14.0, "HG/T 20610-2009", 62.0),
    mh_rec("HG/T 21529-2014", "带颈对焊法兰手孔", "21529", "回转盖", "RF", true, 250, 1.6, 273.0, 10.0, 405.0, 355.0, 26.0, 12, "M24×12", 105.0, 26.0, 18.0, 240.0, 300.0, 60.0, 410.0, 12.0, "HG/T 20610-2009", 58.0),
    mh_rec("HG/T 21529-2014", "带颈对焊法兰手孔", "21529", "回转盖", "RF", true, 250, 2.5, 273.0, 12.0, 425.0, 370.0, 30.0, 12, "M27×12", 130.0, 32.0, 20.0, 250.0, 315.0, 68.0, 410.0, 12.0, "HG/T 20610-2009", 69.5),

    mh_rec("HG/T 21531-2014", "垂直吊盖带颈平焊法兰手孔", "21531", "垂直吊盖", "RF", true, 150, 1.6, 159.0, 6.0, 285.0, 240.0, 22.0, 8, "M20×8", 90.0, 22.0, 14.0, 205.0, 275.0, 45.0, 280.0, 8.0, "HG/T 20610-2009", 28.5),
    mh_rec("HG/T 21531-2014", "垂直吊盖带颈平焊法兰手孔", "21531", "垂直吊盖", "RF", true, 200, 1.6, 219.0, 8.0, 340.0, 295.0, 22.0, 12, "M20×12", 95.0, 24.0, 16.0, 220.0, 295.0, 50.0, 350.0, 10.0, "HG/T 20610-2009", 41.0),
    mh_rec("HG/T 21532-2014", "回转盖带颈对焊手孔", "21532", "回转盖", "RF", true, 250, 1.6, 273.0, 10.0, 405.0, 355.0, 26.0, 12, "M24×12", 110.0, 28.0, 18.0, 245.0, 310.0, 60.0, 410.0, 10.0, "HG/T 20610-2009", 59.5),
    mh_rec("HG/T 21535-2014", "长圆形回转盖快开手孔 (250×150)", "21535", "快开", "GF", true, 250, 0.6, 265.0, 8.0, 340.0, 295.0, 18.0, 12, "M16×12", 75.0, 20.0, 14.0, 210.0, 280.0, 40.0, 370.0, 8.0, "HG/T 20606-2009", 33.5),
];

/// 按类型（人孔/手孔）、DN 与 PN 查询最匹配的标准原表记录
#[must_use]
pub fn find_manhole_handhole(
    is_handhole: bool,
    dn_mm: u32,
    pn_mpa: f64,
) -> Option<&'static ManholeHandholeRecord> {
    MANHOLE_HANDHOLE_STANDARDS
        .iter()
        .filter(|r| r.is_handhole == is_handhole && r.dn_mm >= dn_mm && r.pn_mpa + 1e-6 >= pn_mpa)
        .min_by(|a, b| {
            a.dn_mm
                .cmp(&b.dn_mm)
                .then_with(|| a.pn_mpa.total_cmp(&b.pn_mpa))
        })
        .or_else(|| {
            MANHOLE_HANDHOLE_STANDARDS
                .iter()
                .filter(|r| r.is_handhole == is_handhole)
                .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
        })
}

/// 按标准号（如 `"HG/T 21518"`）、密封面（`"RF"` / `"MFM"` / `"TG"` / `"FF"`）、DN 与 PN 精确检索人/手孔
#[must_use]
pub fn find_manhole_handhole_exact(
    is_handhole: bool,
    standard_filter: Option<&str>,
    facing_filter: Option<&str>,
    dn_mm: u32,
    pn_mpa: f64,
) -> Option<&'static ManholeHandholeRecord> {
    let std_q = standard_filter.map(str::trim).filter(|s| !s.is_empty());
    let face_q = facing_filter.map(|s| s.trim().to_ascii_uppercase()).filter(|s| !s.is_empty());

    let matches_std = |r: &&ManholeHandholeRecord| {
        std_q.is_none_or(|q| r.standard.contains(q) || r.series_code.eq_ignore_ascii_case(q))
    };
    let matches_face = |r: &&ManholeHandholeRecord| {
        face_q.as_ref().is_none_or(|f| r.facing.eq_ignore_ascii_case(f))
    };

    // 1. 严格匹配 标准 + 密封面 + 满足 DN/PN
    MANHOLE_HANDHOLE_STANDARDS
        .iter()
        .filter(|r| r.is_handhole == is_handhole && matches_std(r) && matches_face(r) && r.dn_mm >= dn_mm && r.pn_mpa + 1e-6 >= pn_mpa)
        .min_by(|a, b| a.dn_mm.cmp(&b.dn_mm).then_with(|| a.pn_mpa.total_cmp(&b.pn_mpa)))
        // 2. 放宽密封面匹配标准 + DN/PN
        .or_else(|| {
            MANHOLE_HANDHOLE_STANDARDS
                .iter()
                .filter(|r| r.is_handhole == is_handhole && matches_std(r) && r.dn_mm >= dn_mm && r.pn_mpa + 1e-6 >= pn_mpa)
                .min_by(|a, b| a.dn_mm.cmp(&b.dn_mm).then_with(|| a.pn_mpa.total_cmp(&b.pn_mpa)))
        })
        // 3. 按距离最近匹配指定标准
        .or_else(|| {
            MANHOLE_HANDHOLE_STANDARDS
                .iter()
                .filter(|r| r.is_handhole == is_handhole && matches_std(r))
                .min_by(|a, b| {
                    a.dn_mm
                        .abs_diff(dn_mm)
                        .cmp(&b.dn_mm.abs_diff(dn_mm))
                        .then_with(|| (a.pn_mpa - pn_mpa).abs().total_cmp(&(b.pn_mpa - pn_mpa).abs()))
                })
        })
        // 4. 兜底回退通用查找
        .or_else(|| find_manhole_handhole(is_handhole, dn_mm, pn_mpa))
}

// ============================================================================
// 2. 支承式支座标准原表（NB/T 47065.4-2018，原 JB/T 4712.4）
// ============================================================================

/// 支承式支座标准规格记录（A 型钢板焊制 / B 型钢管焊制）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BracketSupportRecord {
    /// 执行标准号
    pub standard: &'static str,
    /// 型式代号（`A` = 钢板焊制 / `B` = 钢管焊制）
    pub support_type: &'static str,
    /// 支座号（1~7）
    pub size_no: u8,
    /// 允许最大载荷 Q（kN）
    pub max_load_kn: f64,
    /// 支座高度 H（mm）
    pub height_mm: f64,
    /// 底板宽×长（mm）
    pub base_plate_w_mm: f64,
    pub base_plate_l_mm: f64,
    /// 底板厚度 δ1（mm）
    pub base_thk_mm: f64,
    /// 筋板/立管壁厚 δ2（mm）
    pub web_thk_mm: f64,
    /// 地脚螺栓规格
    pub anchor_bolt: &'static str,
    /// 单个支座参考质量（kg）
    pub mass_kg: f64,
}

/// NB/T 47065.4-2018 支承式支座标准原表
pub const BRACKET_SUPPORT_STANDARDS: &[BracketSupportRecord] = &[
    BracketSupportRecord {
        standard: "NB/T 47065.4-2018",
        support_type: "A",
        size_no: 1,
        max_load_kn: 10.0,
        height_mm: 180.0,
        base_plate_w_mm: 140.0,
        base_plate_l_mm: 160.0,
        base_thk_mm: 12.0,
        web_thk_mm: 8.0,
        anchor_bolt: "M16",
        mass_kg: 5.4,
    },
    BracketSupportRecord {
        standard: "NB/T 47065.4-2018",
        support_type: "A",
        size_no: 2,
        max_load_kn: 25.0,
        height_mm: 210.0,
        base_plate_w_mm: 160.0,
        base_plate_l_mm: 190.0,
        base_thk_mm: 14.0,
        web_thk_mm: 10.0,
        anchor_bolt: "M20",
        mass_kg: 9.2,
    },
    BracketSupportRecord {
        standard: "NB/T 47065.4-2018",
        support_type: "A",
        size_no: 3,
        max_load_kn: 50.0,
        height_mm: 240.0,
        base_plate_w_mm: 200.0,
        base_plate_l_mm: 220.0,
        base_thk_mm: 16.0,
        web_thk_mm: 12.0,
        anchor_bolt: "M24",
        mass_kg: 15.8,
    },
    BracketSupportRecord {
        standard: "NB/T 47065.4-2018",
        support_type: "A",
        size_no: 4,
        max_load_kn: 100.0,
        height_mm: 270.0,
        base_plate_w_mm: 240.0,
        base_plate_l_mm: 260.0,
        base_thk_mm: 20.0,
        web_thk_mm: 14.0,
        anchor_bolt: "M27",
        mass_kg: 26.5,
    },
    BracketSupportRecord {
        standard: "NB/T 47065.4-2018",
        support_type: "A",
        size_no: 5,
        max_load_kn: 160.0,
        height_mm: 300.0,
        base_plate_w_mm: 280.0,
        base_plate_l_mm: 300.0,
        base_thk_mm: 22.0,
        web_thk_mm: 16.0,
        anchor_bolt: "M30",
        mass_kg: 41.0,
    },
    BracketSupportRecord {
        standard: "NB/T 47065.4-2018",
        support_type: "A",
        size_no: 6,
        max_load_kn: 250.0,
        height_mm: 330.0,
        base_plate_w_mm: 320.0,
        base_plate_l_mm: 340.0,
        base_thk_mm: 26.0,
        web_thk_mm: 18.0,
        anchor_bolt: "M36",
        mass_kg: 62.5,
    },
    BracketSupportRecord {
        standard: "NB/T 47065.4-2018",
        support_type: "B",
        size_no: 1,
        max_load_kn: 12.0,
        height_mm: 200.0,
        base_plate_w_mm: 150.0,
        base_plate_l_mm: 150.0,
        base_thk_mm: 12.0,
        web_thk_mm: 6.0,
        anchor_bolt: "M16",
        mass_kg: 6.1,
    },
    BracketSupportRecord {
        standard: "NB/T 47065.4-2018",
        support_type: "B",
        size_no: 2,
        max_load_kn: 30.0,
        height_mm: 230.0,
        base_plate_w_mm: 180.0,
        base_plate_l_mm: 180.0,
        base_thk_mm: 14.0,
        web_thk_mm: 8.0,
        anchor_bolt: "M20",
        mass_kg: 11.4,
    },
    BracketSupportRecord {
        standard: "NB/T 47065.4-2018",
        support_type: "B",
        size_no: 3,
        max_load_kn: 60.0,
        height_mm: 260.0,
        base_plate_w_mm: 220.0,
        base_plate_l_mm: 220.0,
        base_thk_mm: 16.0,
        web_thk_mm: 10.0,
        anchor_bolt: "M24",
        mass_kg: 19.6,
    },
    BracketSupportRecord {
        standard: "NB/T 47065.4-2018",
        support_type: "B",
        size_no: 4,
        max_load_kn: 120.0,
        height_mm: 290.0,
        base_plate_w_mm: 260.0,
        base_plate_l_mm: 260.0,
        base_thk_mm: 20.0,
        web_thk_mm: 12.0,
        anchor_bolt: "M27",
        mass_kg: 33.0,
    },
];

/// 按型式（`A`/`B`）与最小承载（kN）查询支承式支座标准记录
#[must_use]
pub fn find_bracket_support(
    support_type: &str,
    min_load_kn: f64,
) -> Option<&'static BracketSupportRecord> {
    let typ = if support_type.eq_ignore_ascii_case("B") { "B" } else { "A" };
    BRACKET_SUPPORT_STANDARDS
        .iter()
        .filter(|r| r.support_type == typ && r.max_load_kn >= min_load_kn)
        .min_by(|a, b| a.max_load_kn.total_cmp(&b.max_load_kn))
        .or_else(|| {
            BRACKET_SUPPORT_STANDARDS
                .iter()
                .rfind(|r| r.support_type == typ)
        })
}

// ============================================================================
// 3. 补强圈标准原表（NB/T 11025-2022，替代 JB/T 4736-2002）
// ============================================================================

/// 补强圈标准规格记录
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ReinforcingPadRecord {
    /// 执行标准号
    pub standard: &'static str,
    /// 对应接管公称直径 DN（mm）
    pub dn_mm: u32,
    /// 接管外径 d0（Ia 系列，mm）
    pub nozzle_od_mm: f64,
    /// 补强圈内径 d1（mm）
    pub pad_id_mm: f64,
    /// 补强圈外径 D2（mm）
    pub pad_od_mm: f64,
    /// 推荐补强圈厚度 δn（mm，常见范围基准值）
    pub typical_thk_mm: f64,
    /// 检漏信号孔螺纹规格
    pub telltale_hole: &'static str,
    /// 参考单重（kg，按推荐厚度碳钢计）
    pub mass_kg: f64,
}

/// NB/T 11025-2022 补强圈标准原表（覆盖 DN50~DN1200，替代 JB/T 4736-2002）
pub const REINFORCING_PAD_STANDARDS: &[ReinforcingPadRecord] = &[
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 50,   nozzle_od_mm: 60.3,   pad_id_mm: 62.0,   pad_od_mm: 120.0,  typical_thk_mm: 6.0,  telltale_hole: "M10×1", mass_kg: 0.40 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 65,   nozzle_od_mm: 76.1,   pad_id_mm: 78.0,   pad_od_mm: 145.0,  typical_thk_mm: 6.0,  telltale_hole: "M10×1", mass_kg: 0.56 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 80,   nozzle_od_mm: 88.9,   pad_id_mm: 91.0,   pad_od_mm: 165.0,  typical_thk_mm: 8.0,  telltale_hole: "M10×1", mass_kg: 0.94 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 100,  nozzle_od_mm: 114.3,  pad_id_mm: 116.0,  pad_od_mm: 200.0,  typical_thk_mm: 8.0,  telltale_hole: "M10×1", mass_kg: 1.31 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 125,  nozzle_od_mm: 139.7,  pad_id_mm: 142.0,  pad_od_mm: 240.0,  typical_thk_mm: 8.0,  telltale_hole: "M10×1", mass_kg: 1.85 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 150,  nozzle_od_mm: 168.3,  pad_id_mm: 171.0,  pad_od_mm: 280.0,  typical_thk_mm: 10.0, telltale_hole: "M10×1", mass_kg: 3.03 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 200,  nozzle_od_mm: 219.1,  pad_id_mm: 222.0,  pad_od_mm: 360.0,  typical_thk_mm: 10.0, telltale_hole: "M10×1", mass_kg: 4.95 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 250,  nozzle_od_mm: 273.0,  pad_id_mm: 276.0,  pad_od_mm: 440.0,  typical_thk_mm: 12.0, telltale_hole: "M10×1", mass_kg: 8.68 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 300,  nozzle_od_mm: 323.9,  pad_id_mm: 327.0,  pad_od_mm: 520.0,  typical_thk_mm: 12.0, telltale_hole: "M10×1", mass_kg: 12.10 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 350,  nozzle_od_mm: 355.6,  pad_id_mm: 359.0,  pad_od_mm: 570.0,  typical_thk_mm: 14.0, telltale_hole: "M10×1", mass_kg: 16.90 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 400,  nozzle_od_mm: 406.4,  pad_id_mm: 410.0,  pad_od_mm: 650.0,  typical_thk_mm: 14.0, telltale_hole: "M10×1", mass_kg: 21.90 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 450,  nozzle_od_mm: 457.0,  pad_id_mm: 461.0,  pad_od_mm: 720.0,  typical_thk_mm: 16.0, telltale_hole: "M10×1", mass_kg: 30.20 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 500,  nozzle_od_mm: 508.0,  pad_id_mm: 512.0,  pad_od_mm: 800.0,  typical_thk_mm: 16.0, telltale_hole: "M10×1", mass_kg: 37.30 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 600,  nozzle_od_mm: 610.0,  pad_id_mm: 614.0,  pad_od_mm: 950.0,  typical_thk_mm: 18.0, telltale_hole: "M10×1", mass_kg: 58.30 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 700,  nozzle_od_mm: 711.0,  pad_id_mm: 716.0,  pad_od_mm: 1080.0, typical_thk_mm: 20.0, telltale_hole: "M10×1", mass_kg: 80.60 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 800,  nozzle_od_mm: 813.0,  pad_id_mm: 818.0,  pad_od_mm: 1220.0, typical_thk_mm: 22.0, telltale_hole: "M10×1", mass_kg: 111.00 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 900,  nozzle_od_mm: 914.0,  pad_id_mm: 919.0,  pad_od_mm: 1360.0, typical_thk_mm: 24.0, telltale_hole: "M10×1", mass_kg: 148.50 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 1000, nozzle_od_mm: 1016.0, pad_id_mm: 1022.0, pad_od_mm: 1500.0, typical_thk_mm: 26.0, telltale_hole: "M10×1", mass_kg: 193.20 },
    ReinforcingPadRecord { standard: "NB/T 11025-2022", dn_mm: 1200, nozzle_od_mm: 1220.0, pad_id_mm: 1226.0, pad_od_mm: 1780.0, typical_thk_mm: 28.0, telltale_hole: "M10×1", mass_kg: 287.40 },
];

/// 按接管公称通径 DN 查询补强圈标准原表
#[must_use]
pub fn find_reinforcing_pad(dn_mm: u32) -> Option<&'static ReinforcingPadRecord> {
    REINFORCING_PAD_STANDARDS
        .iter()
        .find(|r| r.dn_mm == dn_mm)
        .or_else(|| {
            REINFORCING_PAD_STANDARDS
                .iter()
                .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
        })
}

// ============================================================================
// 4. 垫片标准原表（HG/T 20610-2009 缠绕垫 / HG/T 20606-2009 非金属平垫）
// ============================================================================

/// 管法兰垫片标准规格记录（RF 突面）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GasketStandardRecord {
    /// 执行标准号
    pub standard: &'static str,
    /// 垫片型式说明（如 `D型带内外环金属缠绕垫` / `RF非金属平垫(PTFE/柔性石墨)`）
    pub gasket_type: &'static str,
    /// 是否为金属缠绕垫
    pub is_spiral_wound: bool,
    /// 公称通径 DN（mm）
    pub dn_mm: u32,
    /// 适用公称压力上限 PN（bar）
    pub pn_bar: u32,
    /// 内径 d1（mm）
    pub inner_dia_mm: f64,
    /// 密封主体外径 d2（mm）
    pub sealing_od_mm: f64,
    /// 定位外环外径 d4（mm，非金属平垫与 d2 相同）
    pub outer_ring_od_mm: f64,
    /// 公称厚度（mm）
    pub thickness_mm: f64,
    /// 参考单重（kg）
    pub mass_kg: f64,
}

/// 常用管法兰垫片标准原表（PN16/PN40 RF，覆盖 DN25~DN600）
pub const GASKET_STANDARDS: &[GasketStandardRecord] = &[
    // --- HG/T 20610-2009 金属缠绕垫片 (D型，带内外加强环，PN16/40 RF) ---
    GasketStandardRecord { standard: "HG/T 20610-2009", gasket_type: "D型金属缠绕垫(带内外环)", is_spiral_wound: true, dn_mm: 25,  pn_bar: 40, inner_dia_mm: 34.0,  sealing_od_mm: 52.0,  outer_ring_od_mm: 71.0,  thickness_mm: 4.5, mass_kg: 0.08 },
    GasketStandardRecord { standard: "HG/T 20610-2009", gasket_type: "D型金属缠绕垫(带内外环)", is_spiral_wound: true, dn_mm: 50,  pn_bar: 40, inner_dia_mm: 62.0,  sealing_od_mm: 86.0,  outer_ring_od_mm: 107.0, thickness_mm: 4.5, mass_kg: 0.16 },
    GasketStandardRecord { standard: "HG/T 20610-2009", gasket_type: "D型金属缠绕垫(带内外环)", is_spiral_wound: true, dn_mm: 80,  pn_bar: 40, inner_dia_mm: 91.0,  sealing_od_mm: 120.0, outer_ring_od_mm: 142.0, thickness_mm: 4.5, mass_kg: 0.25 },
    GasketStandardRecord { standard: "HG/T 20610-2009", gasket_type: "D型金属缠绕垫(带内外环)", is_spiral_wound: true, dn_mm: 100, pn_bar: 16, inner_dia_mm: 116.0, sealing_od_mm: 149.0, outer_ring_od_mm: 162.0, thickness_mm: 4.5, mass_kg: 0.30 },
    GasketStandardRecord { standard: "HG/T 20610-2009", gasket_type: "D型金属缠绕垫(带内外环)", is_spiral_wound: true, dn_mm: 150, pn_bar: 16, inner_dia_mm: 171.0, sealing_od_mm: 203.0, outer_ring_od_mm: 218.0, thickness_mm: 4.5, mass_kg: 0.44 },
    GasketStandardRecord { standard: "HG/T 20610-2009", gasket_type: "D型金属缠绕垫(带内外环)", is_spiral_wound: true, dn_mm: 200, pn_bar: 16, inner_dia_mm: 222.0, sealing_od_mm: 257.0, outer_ring_od_mm: 273.0, thickness_mm: 4.5, mass_kg: 0.60 },
    GasketStandardRecord { standard: "HG/T 20610-2009", gasket_type: "D型金属缠绕垫(带内外环)", is_spiral_wound: true, dn_mm: 250, pn_bar: 16, inner_dia_mm: 276.0, sealing_od_mm: 312.0, outer_ring_od_mm: 329.0, thickness_mm: 4.5, mass_kg: 0.78 },
    GasketStandardRecord { standard: "HG/T 20610-2009", gasket_type: "D型金属缠绕垫(带内外环)", is_spiral_wound: true, dn_mm: 300, pn_bar: 16, inner_dia_mm: 327.0, sealing_od_mm: 365.0, outer_ring_od_mm: 384.0, thickness_mm: 4.5, mass_kg: 0.98 },
    GasketStandardRecord { standard: "HG/T 20610-2009", gasket_type: "D型金属缠绕垫(带内外环)", is_spiral_wound: true, dn_mm: 400, pn_bar: 16, inner_dia_mm: 410.0, sealing_od_mm: 464.0, outer_ring_od_mm: 489.0, thickness_mm: 4.5, mass_kg: 1.48 },
    GasketStandardRecord { standard: "HG/T 20610-2009", gasket_type: "D型金属缠绕垫(带内外环)", is_spiral_wound: true, dn_mm: 500, pn_bar: 16, inner_dia_mm: 512.0, sealing_od_mm: 572.0, outer_ring_od_mm: 617.0, thickness_mm: 4.5, mass_kg: 2.25 },
    GasketStandardRecord { standard: "HG/T 20610-2009", gasket_type: "D型金属缠绕垫(带内外环)", is_spiral_wound: true, dn_mm: 600, pn_bar: 16, inner_dia_mm: 614.0, sealing_od_mm: 678.0, outer_ring_od_mm: 734.0, thickness_mm: 4.5, mass_kg: 3.10 },
    // --- HG/T 20606-2009 非金属平垫片 (RF，PTFE/柔性石墨) ---
    GasketStandardRecord { standard: "HG/T 20606-2009", gasket_type: "RF非金属平垫(PTFE/石墨)", is_spiral_wound: false, dn_mm: 25,  pn_bar: 16, inner_dia_mm: 34.0,  sealing_od_mm: 71.0,  outer_ring_od_mm: 71.0,  thickness_mm: 3.0, mass_kg: 0.02 },
    GasketStandardRecord { standard: "HG/T 20606-2009", gasket_type: "RF非金属平垫(PTFE/石墨)", is_spiral_wound: false, dn_mm: 50,  pn_bar: 16, inner_dia_mm: 61.0,  sealing_od_mm: 107.0, outer_ring_od_mm: 107.0, thickness_mm: 3.0, mass_kg: 0.04 },
    GasketStandardRecord { standard: "HG/T 20606-2009", gasket_type: "RF非金属平垫(PTFE/石墨)", is_spiral_wound: false, dn_mm: 80,  pn_bar: 16, inner_dia_mm: 90.0,  sealing_od_mm: 142.0, outer_ring_od_mm: 142.0, thickness_mm: 3.0, mass_kg: 0.06 },
    GasketStandardRecord { standard: "HG/T 20606-2009", gasket_type: "RF非金属平垫(PTFE/石墨)", is_spiral_wound: false, dn_mm: 100, pn_bar: 16, inner_dia_mm: 115.0, sealing_od_mm: 162.0, outer_ring_od_mm: 162.0, thickness_mm: 3.0, mass_kg: 0.07 },
    GasketStandardRecord { standard: "HG/T 20606-2009", gasket_type: "RF非金属平垫(PTFE/石墨)", is_spiral_wound: false, dn_mm: 150, pn_bar: 16, inner_dia_mm: 169.0, sealing_od_mm: 218.0, outer_ring_od_mm: 218.0, thickness_mm: 3.0, mass_kg: 0.10 },
    GasketStandardRecord { standard: "HG/T 20606-2009", gasket_type: "RF非金属平垫(PTFE/石墨)", is_spiral_wound: false, dn_mm: 200, pn_bar: 16, inner_dia_mm: 220.0, sealing_od_mm: 273.0, outer_ring_od_mm: 273.0, thickness_mm: 3.0, mass_kg: 0.14 },
    GasketStandardRecord { standard: "HG/T 20606-2009", gasket_type: "RF非金属平垫(PTFE/石墨)", is_spiral_wound: false, dn_mm: 250, pn_bar: 16, inner_dia_mm: 274.0, sealing_od_mm: 329.0, outer_ring_od_mm: 329.0, thickness_mm: 3.0, mass_kg: 0.18 },
    GasketStandardRecord { standard: "HG/T 20606-2009", gasket_type: "RF非金属平垫(PTFE/石墨)", is_spiral_wound: false, dn_mm: 300, pn_bar: 16, inner_dia_mm: 325.0, sealing_od_mm: 384.0, outer_ring_od_mm: 384.0, thickness_mm: 3.0, mass_kg: 0.22 },
    GasketStandardRecord { standard: "HG/T 20606-2009", gasket_type: "RF非金属平垫(PTFE/石墨)", is_spiral_wound: false, dn_mm: 400, pn_bar: 16, inner_dia_mm: 408.0, sealing_od_mm: 489.0, outer_ring_od_mm: 489.0, thickness_mm: 3.0, mass_kg: 0.36 },
    GasketStandardRecord { standard: "HG/T 20606-2009", gasket_type: "RF非金属平垫(PTFE/石墨)", is_spiral_wound: false, dn_mm: 500, pn_bar: 16, inner_dia_mm: 510.0, sealing_od_mm: 617.0, outer_ring_od_mm: 617.0, thickness_mm: 3.0, mass_kg: 0.62 },
    GasketStandardRecord { standard: "HG/T 20606-2009", gasket_type: "RF非金属平垫(PTFE/石墨)", is_spiral_wound: false, dn_mm: 600, pn_bar: 16, inner_dia_mm: 612.0, sealing_od_mm: 734.0, outer_ring_od_mm: 734.0, thickness_mm: 3.0, mass_kg: 0.85 },
];

/// 按 DN 与型式（金属缠绕垫 / 非金属平垫）查询垫片标准原表
#[must_use]
pub fn find_gasket_standard(
    dn_mm: u32,
    is_spiral_wound: bool,
) -> Option<&'static GasketStandardRecord> {
    GASKET_STANDARDS
        .iter()
        .filter(|r| r.is_spiral_wound == is_spiral_wound)
        .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
}

// ============================================================================
// 5. HG/T 20615-2009 / ASME B16.5 美标 Class 系列管法兰原表 (SEC-10)
// ============================================================================

/// HG/T 20615-2009 / ASME B16.5 美标管法兰（WN RF）规格记录
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AsmeClassFlangeRecord {
    /// 执行标准号
    pub standard: &'static str,
    /// 美标磅级（150 / 300 / 600 / 900 / 1500）
    pub class_rating: u16,
    /// 公称尺寸 NPS（英寸字符串，如 `2"` / `6"`）
    pub nps_label: &'static str,
    /// 对应公称通径 DN（mm）
    pub dn_mm: u32,
    /// 法兰外径 D（mm）
    pub flange_od_mm: f64,
    /// 螺栓孔中心圆直径 K（mm）
    pub bcd_mm: f64,
    /// 螺栓孔数量 n
    pub bolt_count: u8,
    /// 螺栓孔直径 L（mm）
    pub bolt_hole_mm: f64,
    /// 美标螺柱规格（UNC / UN8）
    pub stud_spec: &'static str,
    /// 法兰厚度 C（mm）
    pub flange_thk_mm: f64,
    /// 突面密封面外径 d（mm）
    pub rf_od_mm: f64,
    /// 参考单重（kg，WN 对焊）
    pub mass_kg: f64,
}

/// HG/T 20615-2009 / ASME B16.5 美标 Class 150~1500 常用管法兰原表
pub const ASME_CLASS_FLANGE_STANDARDS: &[AsmeClassFlangeRecord] = &[
    // Class 150 (PN20)
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 150, nps_label: "1\"",  dn_mm: 25,  flange_od_mm: 110.0, bcd_mm: 79.4,  bolt_count: 4,  bolt_hole_mm: 16.0, stud_spec: "1/2\"-13UNC", flange_thk_mm: 14.3, rf_od_mm: 50.8,  mass_kg: 1.1 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 150, nps_label: "2\"",  dn_mm: 50,  flange_od_mm: 150.0, bcd_mm: 120.7, bolt_count: 4,  bolt_hole_mm: 19.0, stud_spec: "5/8\"-11UNC", flange_thk_mm: 19.1, rf_od_mm: 92.1,  mass_kg: 2.7 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 150, nps_label: "3\"",  dn_mm: 80,  flange_od_mm: 190.0, bcd_mm: 152.4, bolt_count: 4,  bolt_hole_mm: 19.0, stud_spec: "5/8\"-11UNC", flange_thk_mm: 23.9, rf_od_mm: 127.0, mass_kg: 5.2 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 150, nps_label: "4\"",  dn_mm: 100, flange_od_mm: 230.0, bcd_mm: 190.5, bolt_count: 8,  bolt_hole_mm: 19.0, stud_spec: "5/8\"-11UNC", flange_thk_mm: 23.9, rf_od_mm: 157.2, mass_kg: 7.5 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 150, nps_label: "6\"",  dn_mm: 150, flange_od_mm: 280.0, bcd_mm: 241.3, bolt_count: 8,  bolt_hole_mm: 22.0, stud_spec: "3/4\"-10UNC", flange_thk_mm: 25.4, rf_od_mm: 215.9, mass_kg: 11.8 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 150, nps_label: "8\"",  dn_mm: 200, flange_od_mm: 345.0, bcd_mm: 298.5, bolt_count: 8,  bolt_hole_mm: 22.0, stud_spec: "3/4\"-10UNC", flange_thk_mm: 28.6, rf_od_mm: 269.9, mass_kg: 19.2 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 150, nps_label: "10\"", dn_mm: 250, flange_od_mm: 405.0, bcd_mm: 362.0, bolt_count: 12, bolt_hole_mm: 25.5, stud_spec: "7/8\"-9UNC",  flange_thk_mm: 30.2, rf_od_mm: 323.8, mass_kg: 26.8 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 150, nps_label: "12\"", dn_mm: 300, flange_od_mm: 485.0, bcd_mm: 431.8, bolt_count: 12, bolt_hole_mm: 25.5, stud_spec: "7/8\"-9UNC",  flange_thk_mm: 31.8, rf_od_mm: 381.0, mass_kg: 40.5 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 150, nps_label: "16\"", dn_mm: 400, flange_od_mm: 595.0, bcd_mm: 539.8, bolt_count: 16, bolt_hole_mm: 28.5, stud_spec: "1\"-8UNC",    flange_thk_mm: 36.6, rf_od_mm: 469.9, mass_kg: 66.0 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 150, nps_label: "20\"", dn_mm: 500, flange_od_mm: 700.0, bcd_mm: 635.0, bolt_count: 20, bolt_hole_mm: 32.0, stud_spec: "1-1/8\"-8UN", flange_thk_mm: 42.9, rf_od_mm: 584.2, mass_kg: 102.0 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 150, nps_label: "24\"", dn_mm: 600, flange_od_mm: 815.0, bcd_mm: 749.3, bolt_count: 20, bolt_hole_mm: 35.0, stud_spec: "1-1/4\"-8UN", flange_thk_mm: 47.7, rf_od_mm: 692.2, mass_kg: 148.0 },
    // Class 300 (PN50)
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 300, nps_label: "2\"",  dn_mm: 50,  flange_od_mm: 165.0, bcd_mm: 127.0, bolt_count: 8,  bolt_hole_mm: 19.0, stud_spec: "5/8\"-11UNC", flange_thk_mm: 22.3, rf_od_mm: 92.1,  mass_kg: 3.8 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 300, nps_label: "4\"",  dn_mm: 100, flange_od_mm: 255.0, bcd_mm: 200.0, bolt_count: 8,  bolt_hole_mm: 22.0, stud_spec: "3/4\"-10UNC", flange_thk_mm: 31.8, rf_od_mm: 157.2, mass_kg: 12.2 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 300, nps_label: "6\"",  dn_mm: 150, flange_od_mm: 320.0, bcd_mm: 269.9, bolt_count: 12, bolt_hole_mm: 22.0, stud_spec: "3/4\"-10UNC", flange_thk_mm: 36.6, rf_od_mm: 215.9, mass_kg: 21.5 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 300, nps_label: "8\"",  dn_mm: 200, flange_od_mm: 380.0, bcd_mm: 330.2, bolt_count: 12, bolt_hole_mm: 25.5, stud_spec: "7/8\"-9UNC",  flange_thk_mm: 41.3, rf_od_mm: 269.9, mass_kg: 33.4 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 300, nps_label: "12\"", dn_mm: 300, flange_od_mm: 520.0, bcd_mm: 450.8, bolt_count: 16, bolt_hole_mm: 32.0, stud_spec: "1-1/8\"-8UN", flange_thk_mm: 50.8, rf_od_mm: 381.0, mass_kg: 68.5 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 300, nps_label: "16\"", dn_mm: 400, flange_od_mm: 650.0, bcd_mm: 571.5, bolt_count: 20, bolt_hole_mm: 35.0, stud_spec: "1-1/4\"-8UN", flange_thk_mm: 57.2, rf_od_mm: 469.9, mass_kg: 118.0 },
    // Class 600 (PN110)
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 600, nps_label: "2\"",  dn_mm: 50,  flange_od_mm: 165.0, bcd_mm: 127.0, bolt_count: 8,  bolt_hole_mm: 19.0, stud_spec: "5/8\"-11UNC", flange_thk_mm: 25.4, rf_od_mm: 92.1,  mass_kg: 5.1 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 600, nps_label: "4\"",  dn_mm: 100, flange_od_mm: 275.0, bcd_mm: 215.9, bolt_count: 8,  bolt_hole_mm: 25.5, stud_spec: "7/8\"-9UNC",  flange_thk_mm: 38.1, rf_od_mm: 157.2, mass_kg: 19.5 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 600, nps_label: "6\"",  dn_mm: 150, flange_od_mm: 355.0, bcd_mm: 292.1, bolt_count: 12, bolt_hole_mm: 28.5, stud_spec: "1\"-8UNC",    flange_thk_mm: 47.7, rf_od_mm: 215.9, mass_kg: 38.2 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 600, nps_label: "8\"",  dn_mm: 200, flange_od_mm: 420.0, bcd_mm: 349.2, bolt_count: 12, bolt_hole_mm: 32.0, stud_spec: "1-1/8\"-8UN", flange_thk_mm: 55.6, rf_od_mm: 269.9, mass_kg: 58.0 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 600, nps_label: "12\"", dn_mm: 300, flange_od_mm: 560.0, bcd_mm: 489.0, bolt_count: 20, bolt_hole_mm: 35.0, stud_spec: "1-1/4\"-8UN", flange_thk_mm: 66.7, rf_od_mm: 381.0, mass_kg: 112.0 },
    // Class 900 / 1500
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 900,  nps_label: "4\"", dn_mm: 100, flange_od_mm: 290.0, bcd_mm: 235.0, bolt_count: 8,  bolt_hole_mm: 32.0, stud_spec: "1-1/8\"-8UN", flange_thk_mm: 44.5, rf_od_mm: 157.2, mass_kg: 26.5 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 900,  nps_label: "6\"", dn_mm: 150, flange_od_mm: 380.0, bcd_mm: 317.5, bolt_count: 12, bolt_hole_mm: 32.0, stud_spec: "1-1/8\"-8UN", flange_thk_mm: 55.6, rf_od_mm: 215.9, mass_kg: 53.0 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 1500, nps_label: "4\"", dn_mm: 100, flange_od_mm: 310.0, bcd_mm: 241.3, bolt_count: 8,  bolt_hole_mm: 35.0, stud_spec: "1-1/4\"-8UN", flange_thk_mm: 54.0, rf_od_mm: 157.2, mass_kg: 36.8 },
    AsmeClassFlangeRecord { standard: "HG/T 20615-2009", class_rating: 1500, nps_label: "6\"", dn_mm: 150, flange_od_mm: 395.0, bcd_mm: 317.5, bolt_count: 12, bolt_hole_mm: 38.0, stud_spec: "1-3/8\"-8UN", flange_thk_mm: 82.6, rf_od_mm: 215.9, mass_kg: 82.0 },
];

/// 按美标磅级（150/300/600/900/1500）与公称通径 DN 查询 HG/T 20615 美标法兰原表
#[must_use]
pub fn find_asme_class_flange(
    class_rating: u16,
    dn_mm: u32,
) -> Option<&'static AsmeClassFlangeRecord> {
    ASME_CLASS_FLANGE_STANDARDS
        .iter()
        .filter(|r| r.class_rating == class_rating)
        .min_by_key(|r| r.dn_mm.abs_diff(dn_mm))
}

// ============================================================================
// 6/7. 刚性环支座、塔顶吊柱：已迁出为独立模块（按标准原文逐格录入）
//      见 `crate::rigid_ring`（NB/T 47065.5-2018）与 `crate::davit`（HG/T 21639-2005）
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_all_four_standard_tables() -> Result<(), &'static str> {
        let mh = find_manhole_handhole(false, 450, 1.6).ok_or("manhole")?;
        assert_eq!(mh.dn_mm, 450);
        assert!(mh.pn_mpa >= 1.6);

        let hh = find_manhole_handhole(true, 150, 1.6).ok_or("handhole")?;
        assert!(hh.is_handhole);
        assert_eq!(hh.dn_mm, 150);

        let br = find_bracket_support("A", 45.0).ok_or("bracket")?;
        assert_eq!(br.size_no, 3);
        assert!(br.max_load_kn >= 45.0);

        let pad = find_reinforcing_pad(150).ok_or("pad")?;
        assert_eq!(pad.pad_od_mm, 280.0);

        let g = find_gasket_standard(150, true).ok_or("gasket")?;
        assert_eq!(g.outer_ring_od_mm, 218.0);

        let asme = find_asme_class_flange(300, 150).ok_or("asme")?;
        assert_eq!(asme.nps_label, "6\"");
        assert_eq!(asme.bolt_count, 12);

        // WP4 全表几何与多维查询校验
        for r in MANHOLE_HANDHOLE_STANDARDS {
            assert!(r.flange_od_mm > r.bolt_circle_mm, "{}", r.kind_label);
            assert!(r.bolt_circle_mm > f64::from(r.dn_mm), "{}", r.kind_label);
            assert!(r.total_height_mm > r.flange_thk_mm, "{}", r.kind_label);
        }
        let tg_mh = find_manhole_handhole_exact(false, Some("21518"), Some("TG"), 450, 1.6)
            .ok_or("manhole tg")?;
        assert_eq!(tg_mh.facing, "TG");
        assert_eq!(tg_mh.dn_mm, 450);

        let lined_mh = find_manhole_handhole_exact(false, Some("21596"), Some("RF"), 450, 1.6)
            .ok_or("manhole lined")?;
        assert_eq!(lined_mh.standard, "HG/T 21596-2014");

        Ok(())
    }
}
