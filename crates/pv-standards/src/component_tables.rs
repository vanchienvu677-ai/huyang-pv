//! 压力容器常用标准件原表（第二批）：
//! - 人孔 / 手孔（HG/T 21515~21535-2014）
//! - 支承式支座（NB/T 47065.4-2018，原 JB/T 4712.4）
//! - 补强圈（NB/T 11025-2022，替代 JB/T 4736-2002）
//! - 金属缠绕垫片与非金属平垫片（HG/T 20610-2009、HG/T 20606-2009）

use serde::{Deserialize, Serialize};

mod handholes;
pub use handholes::{HANDHOLE_TABLE_ROWS, HandholeTableRow};

// ============================================================================
// 1. 人孔 / 手孔标准原表（HG/T 21515~21527-2014 人孔 / HG/T 21528~21535-2014 手孔）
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
pub(crate) const fn mh_rec(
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

/// HG/T 21515~21527-2014 基础人孔表。手孔另见 `HANDHOLE_TABLE_ROWS`。
/// 勘误记录（2026-12 对原表复核）：PN1.6 各系列行原误录 PN10 钻孔口径
/// （DN400 16-Φ26 M24 / DN450 20-Φ26 M24），依 HG/T 20592-2009 表 8.2.2-3 与
/// 续表 8.2.9-4 原表（SO/BL/WN/PL DN400·DN450 PN16 均为 Φ30 M27）统一改
/// 16-Φ30 M27×16 / 20-Φ30 M27×20；各密封面行螺栓长度与总高 H1 待对
/// HG/T 21517-2014 表 2.0.2-3 原表逐行复核（TODO）。
pub const MANHOLE_HANDHOLE_STANDARDS: &[ManholeHandholeRecord] = &[
    // --- HG/T 21515-2014 常压人孔 (R-A, FF) ---
    mh_rec(
        "HG/T 21515-2014",
        "常压人孔 (R-A)",
        "R-A",
        "常压盲盖",
        "FF",
        false,
        400,
        0.0,
        416.0,
        8.0,
        505.0,
        465.0,
        18.0,
        16,
        "M16×16",
        65.0,
        16.0,
        10.0,
        235.0,
        275.0,
        40.0,
        560.0,
        8.0,
        "HG/T 20606-2009",
        49.0,
    ),
    mh_rec(
        "HG/T 21515-2014",
        "常压人孔 (R-A)",
        "R-A",
        "常压盲盖",
        "FF",
        false,
        450,
        0.0,
        466.0,
        8.0,
        560.0,
        515.0,
        18.0,
        16,
        "M16×16",
        65.0,
        16.0,
        10.0,
        240.0,
        280.0,
        40.0,
        620.0,
        8.0,
        "HG/T 20606-2009",
        58.0,
    ),
    mh_rec(
        "HG/T 21515-2014",
        "常压人孔 (R-A)",
        "R-A",
        "常压盲盖",
        "FF",
        false,
        500,
        0.0,
        516.0,
        8.0,
        615.0,
        570.0,
        18.0,
        20,
        "M16×20",
        65.0,
        18.0,
        12.0,
        245.0,
        285.0,
        42.0,
        680.0,
        8.0,
        "HG/T 20606-2009",
        68.5,
    ),
    mh_rec(
        "HG/T 21515-2014",
        "常压人孔 (R-A)",
        "R-A",
        "常压盲盖",
        "FF",
        false,
        600,
        0.0,
        616.0,
        8.0,
        720.0,
        675.0,
        18.0,
        20,
        "M16×20",
        70.0,
        18.0,
        12.0,
        255.0,
        298.0,
        45.0,
        780.0,
        10.0,
        "HG/T 20606-2009",
        84.0,
    ),
    // --- HG/T 21516-2014 回转盖板式平焊法兰人孔 (PN0.6, RF/MFM) ---
    mh_rec(
        "HG/T 21516-2014",
        "回转盖板式平焊法兰人孔",
        "21516",
        "回转盖",
        "RF",
        false,
        400,
        0.6,
        426.0,
        10.0,
        540.0,
        495.0,
        22.0,
        16,
        "M20×16",
        90.0,
        22.0,
        14.0,
        280.0,
        345.0,
        52.0,
        610.0,
        10.0,
        "HG/T 20606-2009",
        92.0,
    ),
    mh_rec(
        "HG/T 21516-2014",
        "回转盖板式平焊法兰人孔",
        "21516",
        "回转盖",
        "MFM",
        false,
        400,
        0.6,
        426.0,
        10.0,
        540.0,
        495.0,
        22.0,
        16,
        "M20×16",
        95.0,
        22.0,
        14.0,
        280.0,
        345.0,
        52.0,
        610.0,
        10.0,
        "HG/T 20606-2009",
        94.0,
    ),
    mh_rec(
        "HG/T 21516-2014",
        "回转盖板式平焊法兰人孔",
        "21516",
        "回转盖",
        "RF",
        false,
        450,
        0.6,
        478.0,
        10.0,
        595.0,
        550.0,
        22.0,
        20,
        "M20×20",
        90.0,
        22.0,
        16.0,
        285.0,
        355.0,
        54.0,
        670.0,
        10.0,
        "HG/T 20606-2009",
        108.0,
    ),
    mh_rec(
        "HG/T 21516-2014",
        "回转盖板式平焊法兰人孔",
        "21516",
        "回转盖",
        "MFM",
        false,
        450,
        0.6,
        478.0,
        10.0,
        595.0,
        550.0,
        22.0,
        20,
        "M20×20",
        95.0,
        22.0,
        16.0,
        285.0,
        355.0,
        54.0,
        670.0,
        10.0,
        "HG/T 20606-2009",
        110.5,
    ),
    mh_rec(
        "HG/T 21516-2014",
        "回转盖板式平焊法兰人孔",
        "21516",
        "回转盖",
        "RF",
        false,
        500,
        0.6,
        530.0,
        10.0,
        645.0,
        600.0,
        22.0,
        20,
        "M20×20",
        95.0,
        24.0,
        16.0,
        290.0,
        365.0,
        56.0,
        725.0,
        10.0,
        "HG/T 20606-2009",
        126.0,
    ),
    mh_rec(
        "HG/T 21516-2014",
        "回转盖板式平焊法兰人孔",
        "21516",
        "回转盖",
        "RF",
        false,
        600,
        0.6,
        630.0,
        10.0,
        755.0,
        705.0,
        26.0,
        20,
        "M24×20",
        105.0,
        26.0,
        18.0,
        305.0,
        385.0,
        60.0,
        840.0,
        12.0,
        "HG/T 20606-2009",
        164.0,
    ),
    // --- HG/T 21517-2014 回转盖带颈平焊法兰人孔 (PN1.0/1.6, RF/MFM/TG) ---
    mh_rec(
        "HG/T 21517-2014",
        "回转盖带颈平焊法兰人孔",
        "21517",
        "回转盖",
        "RF",
        false,
        400,
        1.0,
        426.0,
        10.0,
        565.0,
        515.0,
        26.0,
        16,
        "M24×16",
        115.0,
        28.0,
        18.0,
        295.0,
        365.0,
        62.0,
        610.0,
        12.0,
        "HG/T 20610-2009",
        128.0,
    ),
    mh_rec(
        "HG/T 21517-2014",
        "回转盖带颈平焊法兰人孔",
        "21517",
        "回转盖",
        "RF",
        false,
        450,
        1.0,
        478.0,
        12.0,
        615.0,
        565.0,
        26.0,
        20,
        "M24×20",
        120.0,
        30.0,
        20.0,
        300.0,
        375.0,
        64.0,
        670.0,
        12.0,
        "HG/T 20610-2009",
        148.0,
    ),
    mh_rec(
        "HG/T 21517-2014",
        "回转盖带颈平焊法兰人孔",
        "21517",
        "回转盖",
        "RF",
        false,
        400,
        1.6,
        426.0,
        12.0,
        580.0,
        525.0,
        30.0,
        16,
        "M27×16",
        125.0,
        32.0,
        20.0,
        295.0,
        370.0,
        66.0,
        610.0,
        12.0,
        "HG/T 20610-2009",
        142.0,
    ),
    mh_rec(
        "HG/T 21517-2014",
        "回转盖带颈平焊法兰人孔",
        "21517",
        "回转盖",
        "MFM",
        false,
        400,
        1.6,
        426.0,
        12.0,
        580.0,
        525.0,
        30.0,
        16,
        "M27×16",
        130.0,
        32.0,
        20.0,
        295.0,
        370.0,
        66.0,
        610.0,
        12.0,
        "HG/T 20610-2009",
        145.0,
    ),
    // DN450 PN1.6 RF 行勘误（2026-12 对 HG/T 21517-2014 表 2.0.2-3 原表复核）：
    // 筒节 Φ480×10（原误录 Φ478×12）、孔 20-Φ30 M27×120（原误录 PN10 钻孔口径
    // 20-Φ26 M24×130，与 HG/T 20592-2009 表 8.2.2-3 SO/BL DN450 PN16 原表一致）、
    // 总高 H1=240（原误录 300）。D640/K585 与 PN10 行区分无误。
    mh_rec(
        "HG/T 21517-2014",
        "回转盖带颈平焊法兰人孔",
        "21517",
        "回转盖",
        "RF",
        false,
        450,
        1.6,
        480.0,
        10.0,
        640.0,
        585.0,
        30.0,
        20,
        "M27×20",
        120.0,
        34.0,
        22.0,
        240.0,
        380.0,
        68.0,
        670.0,
        12.0,
        "HG/T 20610-2009",
        165.0,
    ),
    // DN450 PN1.6 MFM/TG 行：D/K/孔径/筒节为同一 DN 共通件，孔径随 RF 行同步勘误
    // （20-Φ30 M27，与 HG/T 20592 SO/BL DN450 PN16 一致）、筒节 Φ480×10；
    // 螺栓长度与总高 H1 各密封面行原表值待对 HG/T 21517-2014 原表复核（TODO）。
    mh_rec(
        "HG/T 21517-2014",
        "回转盖带颈平焊法兰人孔",
        "21517",
        "回转盖",
        "MFM",
        false,
        450,
        1.6,
        480.0,
        10.0,
        640.0,
        585.0,
        30.0,
        20,
        "M27×20",
        135.0,
        34.0,
        22.0,
        300.0,
        380.0,
        68.0,
        670.0,
        12.0,
        "HG/T 20610-2009",
        168.0,
    ),
    mh_rec(
        "HG/T 21517-2014",
        "回转盖带颈平焊法兰人孔",
        "21517",
        "回转盖",
        "TG",
        false,
        450,
        1.6,
        480.0,
        10.0,
        640.0,
        585.0,
        30.0,
        20,
        "M27×20",
        140.0,
        34.0,
        22.0,
        300.0,
        380.0,
        68.0,
        670.0,
        12.0,
        "HG/T 20610-2009",
        170.0,
    ),
    mh_rec(
        "HG/T 21517-2014",
        "回转盖带颈平焊法兰人孔",
        "21517",
        "回转盖",
        "RF",
        false,
        500,
        1.6,
        530.0,
        12.0,
        715.0,
        650.0,
        30.0,
        20,
        "M27×20",
        140.0,
        38.0,
        24.0,
        310.0,
        395.0,
        72.0,
        725.0,
        14.0,
        "HG/T 20610-2009",
        215.0,
    ),
    mh_rec(
        "HG/T 21517-2014",
        "回转盖带颈平焊法兰人孔",
        "21517",
        "回转盖",
        "MFM",
        false,
        500,
        1.6,
        530.0,
        12.0,
        715.0,
        650.0,
        30.0,
        20,
        "M27×20",
        145.0,
        38.0,
        24.0,
        310.0,
        395.0,
        72.0,
        725.0,
        14.0,
        "HG/T 20610-2009",
        219.0,
    ),
    mh_rec(
        "HG/T 21517-2014",
        "回转盖带颈平焊法兰人孔",
        "21517",
        "回转盖",
        "RF",
        false,
        600,
        1.6,
        630.0,
        14.0,
        840.0,
        770.0,
        33.0,
        20,
        "M30×20",
        155.0,
        44.0,
        26.0,
        330.0,
        420.0,
        80.0,
        840.0,
        14.0,
        "HG/T 20610-2009",
        312.0,
    ),
    // --- HG/T 21518-2014 回转盖带颈对焊法兰人孔 (PN2.5/4.0, RF/MFM/TG) ---
    mh_rec(
        "HG/T 21518-2014",
        "回转盖带颈对焊法兰人孔",
        "21518",
        "回转盖",
        "RF",
        false,
        400,
        2.5,
        426.0,
        14.0,
        620.0,
        550.0,
        30.0,
        16,
        "M27×16",
        150.0,
        42.0,
        24.0,
        330.0,
        410.0,
        86.0,
        610.0,
        14.0,
        "HG/T 20610-2009",
        198.0,
    ),
    mh_rec(
        "HG/T 21518-2014",
        "回转盖带颈对焊法兰人孔",
        "21518",
        "回转盖",
        "RF",
        false,
        450,
        2.5,
        478.0,
        14.0,
        670.0,
        600.0,
        30.0,
        20,
        "M27×20",
        155.0,
        44.0,
        26.0,
        340.0,
        425.0,
        90.0,
        670.0,
        14.0,
        "HG/T 20610-2009",
        238.0,
    ),
    mh_rec(
        "HG/T 21518-2014",
        "回转盖带颈对焊法兰人孔",
        "21518",
        "回转盖",
        "MFM",
        false,
        450,
        2.5,
        478.0,
        14.0,
        670.0,
        600.0,
        30.0,
        20,
        "M27×20",
        160.0,
        44.0,
        26.0,
        340.0,
        425.0,
        90.0,
        670.0,
        14.0,
        "HG/T 20610-2009",
        242.0,
    ),
    mh_rec(
        "HG/T 21518-2014",
        "回转盖带颈对焊法兰人孔",
        "21518",
        "回转盖",
        "TG",
        false,
        450,
        2.5,
        478.0,
        14.0,
        670.0,
        600.0,
        30.0,
        20,
        "M27×20",
        165.0,
        44.0,
        26.0,
        340.0,
        425.0,
        90.0,
        670.0,
        14.0,
        "HG/T 20610-2009",
        245.0,
    ),
    mh_rec(
        "HG/T 21518-2014",
        "回转盖带颈对焊法兰人孔",
        "21518",
        "回转盖",
        "RF",
        false,
        500,
        2.5,
        530.0,
        16.0,
        730.0,
        660.0,
        33.0,
        20,
        "M30×20",
        165.0,
        48.0,
        28.0,
        355.0,
        445.0,
        96.0,
        725.0,
        16.0,
        "HG/T 20610-2009",
        295.0,
    ),
    mh_rec(
        "HG/T 21518-2014",
        "回转盖带颈对焊法兰人孔",
        "21518",
        "回转盖",
        "RF",
        false,
        450,
        4.0,
        478.0,
        16.0,
        685.0,
        610.0,
        33.0,
        20,
        "M30×20",
        175.0,
        52.0,
        30.0,
        365.0,
        455.0,
        108.0,
        670.0,
        16.0,
        "HG/T 20610-2009",
        308.0,
    ),
    mh_rec(
        "HG/T 21518-2014",
        "回转盖带颈对焊法兰人孔",
        "21518",
        "回转盖",
        "RF",
        false,
        500,
        4.0,
        530.0,
        18.0,
        755.0,
        670.0,
        36.0,
        20,
        "M33×20",
        190.0,
        56.0,
        34.0,
        380.0,
        475.0,
        115.0,
        725.0,
        18.0,
        "HG/T 20610-2009",
        368.0,
    ),
    mh_rec(
        "HG/T 21518-2014",
        "回转盖带颈对焊法兰人孔",
        "21518",
        "回转盖",
        "MFM",
        false,
        500,
        4.0,
        530.0,
        18.0,
        755.0,
        670.0,
        36.0,
        20,
        "M33×20",
        195.0,
        56.0,
        34.0,
        380.0,
        475.0,
        115.0,
        725.0,
        18.0,
        "HG/T 20610-2009",
        373.0,
    ),
    mh_rec(
        "HG/T 21518-2014",
        "回转盖带颈对焊法兰人孔",
        "21518",
        "回转盖",
        "TG",
        false,
        500,
        4.0,
        530.0,
        18.0,
        755.0,
        670.0,
        36.0,
        20,
        "M33×20",
        200.0,
        56.0,
        34.0,
        380.0,
        475.0,
        115.0,
        725.0,
        18.0,
        "HG/T 20610-2009",
        376.0,
    ),
    // --- HG/T 21520 / 21521-2014 垂直吊盖人孔 ---
    mh_rec(
        "HG/T 21520-2014",
        "垂直吊盖带颈平焊法兰人孔",
        "21520",
        "垂直吊盖",
        "RF",
        false,
        400,
        1.6,
        426.0,
        12.0,
        580.0,
        525.0,
        30.0,
        16,
        "M27×16",
        125.0,
        32.0,
        20.0,
        310.0,
        415.0,
        66.0,
        610.0,
        12.0,
        "HG/T 20610-2009",
        154.0,
    ),
    mh_rec(
        "HG/T 21520-2014",
        "垂直吊盖带颈平焊法兰人孔",
        "21520",
        "垂直吊盖",
        "RF",
        false,
        450,
        1.6,
        478.0,
        12.0,
        640.0,
        585.0,
        30.0,
        20,
        "M27×20",
        130.0,
        34.0,
        22.0,
        320.0,
        430.0,
        68.0,
        670.0,
        12.0,
        "HG/T 20610-2009",
        178.0,
    ),
    mh_rec(
        "HG/T 21520-2014",
        "垂直吊盖带颈平焊法兰人孔",
        "21520",
        "垂直吊盖",
        "MFM",
        false,
        450,
        1.6,
        478.0,
        12.0,
        640.0,
        585.0,
        30.0,
        20,
        "M27×20",
        135.0,
        34.0,
        22.0,
        320.0,
        430.0,
        68.0,
        670.0,
        12.0,
        "HG/T 20610-2009",
        181.0,
    ),
    mh_rec(
        "HG/T 21520-2014",
        "垂直吊盖带颈平焊法兰人孔",
        "21520",
        "垂直吊盖",
        "RF",
        false,
        500,
        1.6,
        530.0,
        12.0,
        715.0,
        650.0,
        30.0,
        20,
        "M27×20",
        140.0,
        38.0,
        24.0,
        330.0,
        445.0,
        72.0,
        725.0,
        14.0,
        "HG/T 20610-2009",
        228.0,
    ),
    mh_rec(
        "HG/T 21521-2014",
        "垂直吊盖带颈对焊法兰人孔",
        "21521",
        "垂直吊盖",
        "RF",
        false,
        450,
        2.5,
        478.0,
        14.0,
        670.0,
        600.0,
        30.0,
        20,
        "M27×20",
        155.0,
        44.0,
        26.0,
        355.0,
        470.0,
        90.0,
        670.0,
        14.0,
        "HG/T 20610-2009",
        248.0,
    ),
    mh_rec(
        "HG/T 21521-2014",
        "垂直吊盖带颈对焊法兰人孔",
        "21521",
        "垂直吊盖",
        "TG",
        false,
        500,
        2.5,
        530.0,
        16.0,
        730.0,
        660.0,
        33.0,
        20,
        "M30×20",
        170.0,
        48.0,
        28.0,
        370.0,
        490.0,
        96.0,
        725.0,
        16.0,
        "HG/T 20610-2009",
        308.0,
    ),
    // --- HG/T 21524-2014 水平吊盖人孔 ---
    mh_rec(
        "HG/T 21524-2014",
        "水平吊盖带颈对焊法兰人孔",
        "21524",
        "水平吊盖",
        "RF",
        false,
        450,
        1.6,
        478.0,
        12.0,
        640.0,
        585.0,
        30.0,
        20,
        "M27×20",
        130.0,
        34.0,
        22.0,
        335.0,
        415.0,
        78.0,
        670.0,
        12.0,
        "HG/T 20610-2009",
        210.0,
    ),
    mh_rec(
        "HG/T 21524-2014",
        "水平吊盖带颈对焊法兰人孔",
        "21524",
        "水平吊盖",
        "RF",
        false,
        450,
        2.5,
        478.0,
        14.0,
        670.0,
        600.0,
        30.0,
        20,
        "M27×20",
        155.0,
        44.0,
        26.0,
        350.0,
        435.0,
        90.0,
        670.0,
        14.0,
        "HG/T 20610-2009",
        252.0,
    ),
    mh_rec(
        "HG/T 21524-2014",
        "水平吊盖带颈对焊法兰人孔",
        "21524",
        "水平吊盖",
        "MFM",
        false,
        500,
        2.5,
        530.0,
        16.0,
        730.0,
        660.0,
        33.0,
        20,
        "M30×20",
        170.0,
        48.0,
        28.0,
        365.0,
        455.0,
        96.0,
        725.0,
        16.0,
        "HG/T 20610-2009",
        305.0,
    ),
    mh_rec(
        "HG/T 21524-2014",
        "水平吊盖带颈对焊法兰人孔",
        "21524",
        "水平吊盖",
        "RF",
        false,
        600,
        1.6,
        630.0,
        14.0,
        840.0,
        770.0,
        33.0,
        20,
        "M30×20",
        155.0,
        44.0,
        26.0,
        355.0,
        445.0,
        85.0,
        840.0,
        14.0,
        "HG/T 20610-2009",
        335.0,
    ),
    // --- HG/T 21525 / 21526-2014 常压旋柄快开 / 椭圆形回转盖快开人孔 ---
    mh_rec(
        "HG/T 21525-2014",
        "常压旋柄快开人孔",
        "21525",
        "快开",
        "FF",
        false,
        450,
        0.0,
        466.0,
        8.0,
        560.0,
        515.0,
        18.0,
        16,
        "快开卡箍",
        60.0,
        16.0,
        10.0,
        250.0,
        360.0,
        40.0,
        620.0,
        8.0,
        "HG/T 20606-2009",
        74.0,
    ),
    mh_rec(
        "HG/T 21526-2014",
        "椭圆形回转盖快开人孔 (450×350)",
        "21526",
        "长圆",
        "GF",
        false,
        450,
        0.6,
        466.0,
        10.0,
        580.0,
        530.0,
        22.0,
        16,
        "M20×16",
        90.0,
        24.0,
        16.0,
        270.0,
        350.0,
        52.0,
        650.0,
        10.0,
        "HG/T 20606-2009",
        96.0,
    ),
    mh_rec(
        "HG/T 21526-2014",
        "椭圆形回转盖快开人孔 (500×400)",
        "21526",
        "长圆",
        "GF",
        false,
        500,
        0.6,
        518.0,
        10.0,
        635.0,
        585.0,
        22.0,
        20,
        "M20×20",
        95.0,
        26.0,
        18.0,
        285.0,
        370.0,
        55.0,
        710.0,
        10.0,
        "HG/T 20606-2009",
        118.0,
    ),
    // --- HG/T 21596 / 21599-2014 衬不锈钢人孔 ---
    mh_rec(
        "HG/T 21596-2014",
        "回转盖衬不锈钢人孔",
        "21596",
        "回转盖",
        "RF",
        false,
        450,
        1.6,
        478.0,
        12.0,
        640.0,
        585.0,
        30.0,
        20,
        "M27×20",
        135.0,
        34.0,
        22.0,
        305.0,
        385.0,
        68.0,
        670.0,
        12.0,
        "HG/T 20610-2009",
        174.0,
    ),
    mh_rec(
        "HG/T 21596-2014",
        "回转盖衬不锈钢人孔",
        "21596",
        "回转盖",
        "RF",
        false,
        500,
        1.6,
        530.0,
        12.0,
        715.0,
        650.0,
        30.0,
        20,
        "M27×20",
        145.0,
        38.0,
        24.0,
        315.0,
        400.0,
        72.0,
        725.0,
        14.0,
        "HG/T 20610-2009",
        226.0,
    ),
    mh_rec(
        "HG/T 21599-2014",
        "垂直吊盖衬不锈钢人孔",
        "21599",
        "垂直吊盖",
        "RF",
        false,
        450,
        1.6,
        478.0,
        12.0,
        640.0,
        585.0,
        30.0,
        20,
        "M27×20",
        135.0,
        34.0,
        22.0,
        325.0,
        435.0,
        68.0,
        670.0,
        12.0,
        "HG/T 20610-2009",
        186.0,
    ),
];

pub(crate) fn all_manhole_handhole_records() -> impl Iterator<Item = &'static ManholeHandholeRecord>
{
    MANHOLE_HANDHOLE_STANDARDS
        .iter()
        .chain(crate::manhole_ext::EXTRA_MANHOLE_RECORDS.iter())
        .chain(HANDHOLE_TABLE_ROWS.iter().map(|row| &row.assembly))
}

/// 按类型（人孔/手孔）、DN 与 PN 查询最匹配的标准原表记录
#[must_use]
pub fn find_manhole_handhole(
    is_handhole: bool,
    dn_mm: u32,
    pn_mpa: f64,
) -> Option<&'static ManholeHandholeRecord> {
    // 首选：DN/PN 不低于请求的最小规格（就近扩容属合法选型）
    all_manhole_handhole_records()
        .filter(|r| r.is_handhole == is_handhole && r.dn_mm >= dn_mm && r.pn_mpa + 1e-6 >= pn_mpa)
        .min_by(|a, b| {
            a.dn_mm
                .cmp(&b.dn_mm)
                .then_with(|| a.pn_mpa.total_cmp(&b.pn_mpa))
        })
}

/// 按标准号或分册号、密封面、DN、PN 精确检索人/手孔。
/// 标准号与密封面均为必填过滤条件，缺少任一条件时返回 `None`。
#[must_use]
pub fn find_manhole_handhole_exact(
    is_handhole: bool,
    standard_filter: Option<&str>,
    facing_filter: Option<&str>,
    dn_mm: u32,
    pn_mpa: f64,
) -> Option<&'static ManholeHandholeRecord> {
    let std_q = standard_filter.map(str::trim).filter(|s| !s.is_empty())?;
    let face_q = facing_filter
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| !s.is_empty())?;

    if !pn_mpa.is_finite() || pn_mpa < 0.0 {
        return None;
    }

    all_manhole_handhole_records().find(|r| {
        r.is_handhole == is_handhole
            && r.dn_mm == dn_mm
            && (r.pn_mpa - pn_mpa).abs() <= 1e-6
            && (r.standard.eq_ignore_ascii_case(std_q) || r.series_code.eq_ignore_ascii_case(std_q))
            && r.facing.eq_ignore_ascii_case(&face_q)
    })
}

/// 《钢制人孔和手孔的类型与技术条件》——手孔无法归入具体分册（压力非法，或超出 21528~21535
/// 最高分册）时的通用引用
pub const MANHOLE_HANDHOLE_GENERIC_CITATION: &str =
    "HG/T 21514-2014 《钢制人孔和手孔的类型与技术条件》";

/// 手孔分册选型结论：型式对应的 HG/T 21528~21535-2014 分册号、名称与出图引用，不含尺寸
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HandholeSeries {
    /// 分册号（如 `"21530"`，与标准表记录的 `series_code` 同口径）
    pub code: &'static str,
    /// 分册名称（如 `"带颈平焊法兰手孔"`）
    pub title: &'static str,
    /// 标准号（如 `"HG/T 21530-2014"`，与标准表记录的 `standard` 同口径）
    pub standard: &'static str,
    /// 出图 / 清单用标准引用（如 `"HG/T 21530-2014 《带颈平焊法兰手孔》"`）
    pub citation: &'static str,
}

impl HandholeSeries {
    /// 无法归入具体分册时退回的总则标准号
    pub const GENERIC_STANDARD: &'static str = "HG/T 21514-2014";
}

/// 模型手孔只有 DN / PN / 是否快开三个自由度，按 HG/T 21514-2014 表 2.0.1 与各分册适用范围
/// （工信部 2014-07-09 批准公告）归族：非快开 = 常压手孔 21528 / 板式平焊 21529(PN6) /
/// 带颈平焊 21530(PN10~16) / 带颈对焊 21531(PN25~63)；快开 = 常压快开 21533(<0.7bar) /
/// 旋柄快开 21534(PN2.5) / 回转盖快开 21535(PN6)。只给分册，是否收录尺寸行须另行检索；
/// 压力非有限、为负，或超出该族最高分册（非快开 PN63、快开 PN6，HG/T 21528~21535 无对应
/// 分册）时返回 `None`，由调用方改用总则引用并披露。
#[must_use]
pub fn select_handhole_series(pn_mpa: f64, is_quick_open: bool) -> Option<HandholeSeries> {
    if !pn_mpa.is_finite() || pn_mpa < 0.0 {
        return None;
    }
    macro_rules! series {
        ($code:literal, $title:literal) => {
            Some(HandholeSeries {
                code: $code,
                title: $title,
                standard: concat!("HG/T ", $code, "-2014"),
                citation: concat!("HG/T ", $code, "-2014 《", $title, "》"),
            })
        };
    }
    const ATM: f64 = 1e-6;
    if is_quick_open {
        if pn_mpa <= ATM {
            series!("21533", "常压快开手孔")
        } else if pn_mpa <= 0.25 + ATM {
            series!("21534", "旋柄快开手孔")
        } else if pn_mpa <= 0.6 + ATM {
            series!("21535", "回转盖快开手孔")
        } else {
            None // 快开手孔最高 PN6，不得给出额定压力不够的分册
        }
    } else if pn_mpa <= ATM {
        series!("21528", "常压手孔")
    } else if pn_mpa <= 0.6 + ATM {
        series!("21529", "板式平焊法兰手孔")
    } else if pn_mpa <= 1.6 + ATM {
        series!("21530", "带颈平焊法兰手孔")
    } else if pn_mpa <= 6.3 + ATM {
        series!("21531", "带颈对焊法兰手孔")
    } else {
        None // 非快开手孔最高 PN63
    }
}

/// 手孔所属分册的标准号（如 `"HG/T 21530-2014"`，与标准表 `standard` 同口径）；
/// 无法归入分册（压力非法或超族）时为总则 `"HG/T 21514-2014"`
#[must_use]
pub fn handhole_series_standard(pn_mpa: f64, is_quick_open: bool) -> &'static str {
    select_handhole_series(pn_mpa, is_quick_open)
        .map_or(HandholeSeries::GENERIC_STANDARD, |s| s.standard)
}

/// 手孔默认结构按分册查精确 DN / PN。未指定材料时取原表第一种材料方案。
/// 其他结构、密封面及材料组合见 `HANDHOLE_TABLE_ROWS`。
#[must_use]
pub fn find_handhole(
    dn_mm: u32,
    pn_mpa: f64,
    is_quick_open: bool,
) -> Option<&'static ManholeHandholeRecord> {
    find_handhole_table_row(f64::from(dn_mm), pn_mpa, is_quick_open).map(|row| &row.assembly)
}

/// 按模型的手孔参数匹配原表，不对 DN 或 PN 取整。
#[must_use]
pub fn find_handhole_table_row(
    dn_mm: f64,
    pn_mpa: f64,
    is_quick_open: bool,
) -> Option<&'static HandholeTableRow> {
    let series = select_handhole_series(pn_mpa, is_quick_open)?;
    HANDHOLE_TABLE_ROWS.iter().find(|row| {
        !row.discouraged
            && row.assembly.series_code == series.code
            && (f64::from(row.assembly.dn_mm) - dn_mm).abs() <= 1e-6
            && (row.assembly.pn_mpa - pn_mpa).abs() <= 1e-6
    })
}

/// 返回标准表中 HG/T 21526 长圆人孔的短轴尺寸，仅接受已收录的精确 DN。
#[must_use]
pub fn oblong_manhole_short_axis_mm(dn_mm: u32) -> Option<u32> {
    MANHOLE_HANDHOLE_STANDARDS
        .iter()
        .find(|record| {
            !record.is_handhole && record.series_code == "21526" && record.dn_mm == dn_mm
        })
        .and_then(|record| record.kind_label.split_once('(')?.1.strip_suffix(')'))
        .and_then(|dimensions| dimensions.split_once('×')?.1.parse().ok())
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

/// 按型式（`A`/`B`）与最小承载（kN）查询支承式支座标准记录（超表上限返回 `None`，禁止静默降级）
#[must_use]
pub fn find_bracket_support(
    support_type: &str,
    min_load_kn: f64,
) -> Option<&'static BracketSupportRecord> {
    let typ = if support_type.eq_ignore_ascii_case("B") {
        "B"
    } else {
        "A"
    };
    BRACKET_SUPPORT_STANDARDS
        .iter()
        .filter(|r| r.support_type == typ && r.max_load_kn >= min_load_kn)
        .min_by(|a, b| a.max_load_kn.total_cmp(&b.max_load_kn))
}

// ============================================================================
// 3. 补强圈标准原表（NB/T 11025-2022，替代 JB/T 4736-2002）
// ============================================================================

/// NB/T 11025-2022 附录 A 表 A.1 补强圈数据来源。
pub const REINFORCING_PAD_SOURCE_SHA256: &str =
    "dbf81131de845bb8cc714d5047c26de174ff7f1d3a443041865aad4933ce3af8";
pub const REINFORCING_PAD_SOURCE_PDF: &str = "NBT 11025-2022补强圈.pdf";
pub const REINFORCING_PAD_SOURCE_PAGE: u8 = 5;
pub const REINFORCING_PAD_SOURCE_TABLE: &str = "附录 A 表 A.1";
pub const REINFORCING_PAD_THICKNESSES_MM: [u8; 14] =
    [4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24, 26, 28, 30];

/// 补强圈标准规格记录，保留表 A.1 的外径与厚度质量矩阵。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ReinforcingPadRecord {
    pub standard: &'static str,
    pub source_pdf: &'static str,
    pub source_sha256: &'static str,
    pub source_page: u8,
    pub source_table: &'static str,
    pub transcription_verified: bool,
    pub dn_mm: u32,
    pub pad_od_mm: f64,
    pub mass_by_thickness_kg: [f64; 14],
}

impl ReinforcingPadRecord {
    const fn new(dn_mm: u32, pad_od_mm: f64, mass_by_thickness_kg: [f64; 14]) -> Self {
        Self {
            standard: "NB/T 11025-2022",
            source_pdf: REINFORCING_PAD_SOURCE_PDF,
            source_sha256: REINFORCING_PAD_SOURCE_SHA256,
            source_page: REINFORCING_PAD_SOURCE_PAGE,
            source_table: REINFORCING_PAD_SOURCE_TABLE,
            transcription_verified: true,
            dn_mm,
            pad_od_mm,
            mass_by_thickness_kg,
        }
    }

    #[must_use]
    pub fn mass_for_thickness(&self, thickness_mm: f64) -> Option<f64> {
        REINFORCING_PAD_THICKNESSES_MM
            .iter()
            .position(|&value| (f64::from(value) - thickness_mm).abs() <= 1e-6)
            .map(|index| self.mass_by_thickness_kg[index])
    }
}

/// NB/T 11025-2022 附录 A 表 A.1 推荐规格，含 DN175 / DN225 两行。
pub const REINFORCING_PAD_STANDARDS: &[ReinforcingPadRecord] = &[
    ReinforcingPadRecord::new(
        50,
        130.0,
        [
            0.32, 0.48, 0.64, 0.80, 0.96, 1.12, 1.28, 1.43, 1.59, 1.75, 1.91, 2.07, 2.23, 2.57,
        ],
    ),
    ReinforcingPadRecord::new(
        65,
        160.0,
        [
            0.47, 0.71, 0.95, 1.18, 1.42, 1.66, 1.89, 2.13, 2.37, 2.60, 2.84, 3.08, 3.31, 3.55,
        ],
    ),
    ReinforcingPadRecord::new(
        80,
        180.0,
        [
            0.59, 0.88, 1.17, 1.46, 1.75, 2.04, 2.34, 2.63, 2.92, 3.22, 3.51, 3.81, 4.10, 4.38,
        ],
    ),
    ReinforcingPadRecord::new(
        100,
        200.0,
        [
            0.68, 1.02, 1.35, 1.69, 2.03, 2.37, 2.71, 3.05, 3.38, 3.72, 4.06, 4.40, 4.74, 5.08,
        ],
    ),
    ReinforcingPadRecord::new(
        125,
        250.0,
        [
            1.08, 1.62, 2.16, 2.70, 3.24, 3.77, 4.31, 4.85, 5.39, 5.93, 6.47, 7.01, 7.55, 8.09,
        ],
    ),
    ReinforcingPadRecord::new(
        150,
        300.0,
        [
            1.56, 2.35, 3.13, 3.91, 4.69, 5.48, 6.26, 7.04, 7.82, 8.60, 9.38, 10.20, 10.90, 11.70,
        ],
    ),
    ReinforcingPadRecord::new(
        175,
        350.0,
        [
            2.23, 3.34, 4.46, 5.57, 6.69, 7.80, 8.92, 10.00, 11.10, 12.30, 13.40, 14.50, 15.60,
            16.60,
        ],
    ),
    ReinforcingPadRecord::new(
        200,
        400.0,
        [
            2.72, 4.08, 5.44, 6.80, 8.16, 9.52, 10.90, 12.20, 13.60, 14.90, 16.30, 17.70, 19.00,
            20.40,
        ],
    ),
    ReinforcingPadRecord::new(
        225,
        440.0,
        [
            3.24, 4.87, 6.49, 8.11, 9.74, 11.40, 13.00, 14.60, 16.20, 17.80, 19.50, 21.10, 22.70,
            24.30,
        ],
    ),
    ReinforcingPadRecord::new(
        250,
        480.0,
        [
            3.79, 5.68, 7.58, 9.47, 11.40, 13.30, 15.20, 17.00, 18.90, 20.80, 22.70, 24.60, 26.50,
            28.40,
        ],
    ),
    ReinforcingPadRecord::new(
        300,
        550.0,
        [
            4.79, 7.18, 9.58, 12.00, 14.40, 16.80, 19.20, 21.60, 24.00, 26.30, 28.70, 31.10, 33.50,
            36.00,
        ],
    ),
    ReinforcingPadRecord::new(
        350,
        620.0,
        [
            5.90, 8.85, 11.80, 14.80, 17.70, 20.60, 23.60, 26.60, 29.50, 32.40, 35.40, 38.30,
            41.30, 44.20,
        ],
    ),
    ReinforcingPadRecord::new(
        400,
        680.0,
        [
            6.84, 10.30, 13.70, 17.10, 20.50, 24.00, 27.40, 31.00, 34.20, 37.60, 41.00, 44.50,
            48.00, 51.40,
        ],
    ),
    ReinforcingPadRecord::new(
        450,
        760.0,
        [
            8.47, 12.70, 16.90, 21.20, 25.40, 29.60, 33.90, 38.10, 42.30, 46.50, 50.80, 55.00,
            59.20, 63.50,
        ],
    ),
    ReinforcingPadRecord::new(
        500,
        840.0,
        [
            10.40, 15.60, 20.70, 25.90, 31.10, 36.30, 41.50, 46.70, 51.80, 57.00, 62.20, 67.40,
            72.50, 77.70,
        ],
    ),
    ReinforcingPadRecord::new(
        600,
        980.0,
        [
            13.80, 20.60, 27.50, 34.40, 41.30, 48.20, 55.10, 62.00, 68.90, 75.70, 82.60, 89.50,
            96.40, 103.30,
        ],
    ),
];

/// 按接管公称通径 DN 精确查询补强圈标准原表，未收录档返回 `None`。
#[must_use]
pub fn find_reinforcing_pad(dn_mm: u32) -> Option<&'static ReinforcingPadRecord> {
    REINFORCING_PAD_STANDARDS
        .iter()
        .find(|record| record.dn_mm == dn_mm)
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
    GasketStandardRecord {
        standard: "HG/T 20610-2009",
        gasket_type: "D型金属缠绕垫(带内外环)",
        is_spiral_wound: true,
        dn_mm: 25,
        pn_bar: 40,
        inner_dia_mm: 34.0,
        sealing_od_mm: 52.0,
        outer_ring_od_mm: 71.0,
        thickness_mm: 4.5,
        mass_kg: 0.08,
    },
    GasketStandardRecord {
        standard: "HG/T 20610-2009",
        gasket_type: "D型金属缠绕垫(带内外环)",
        is_spiral_wound: true,
        dn_mm: 50,
        pn_bar: 40,
        inner_dia_mm: 62.0,
        sealing_od_mm: 86.0,
        outer_ring_od_mm: 107.0,
        thickness_mm: 4.5,
        mass_kg: 0.16,
    },
    GasketStandardRecord {
        standard: "HG/T 20610-2009",
        gasket_type: "D型金属缠绕垫(带内外环)",
        is_spiral_wound: true,
        dn_mm: 80,
        pn_bar: 40,
        inner_dia_mm: 91.0,
        sealing_od_mm: 120.0,
        outer_ring_od_mm: 142.0,
        thickness_mm: 4.5,
        mass_kg: 0.25,
    },
    GasketStandardRecord {
        standard: "HG/T 20610-2009",
        gasket_type: "D型金属缠绕垫(带内外环)",
        is_spiral_wound: true,
        dn_mm: 100,
        pn_bar: 16,
        inner_dia_mm: 116.0,
        sealing_od_mm: 149.0,
        outer_ring_od_mm: 162.0,
        thickness_mm: 4.5,
        mass_kg: 0.30,
    },
    GasketStandardRecord {
        standard: "HG/T 20610-2009",
        gasket_type: "D型金属缠绕垫(带内外环)",
        is_spiral_wound: true,
        dn_mm: 150,
        pn_bar: 16,
        inner_dia_mm: 171.0,
        sealing_od_mm: 203.0,
        outer_ring_od_mm: 218.0,
        thickness_mm: 4.5,
        mass_kg: 0.44,
    },
    GasketStandardRecord {
        standard: "HG/T 20610-2009",
        gasket_type: "D型金属缠绕垫(带内外环)",
        is_spiral_wound: true,
        dn_mm: 200,
        pn_bar: 16,
        inner_dia_mm: 222.0,
        sealing_od_mm: 257.0,
        outer_ring_od_mm: 273.0,
        thickness_mm: 4.5,
        mass_kg: 0.60,
    },
    GasketStandardRecord {
        standard: "HG/T 20610-2009",
        gasket_type: "D型金属缠绕垫(带内外环)",
        is_spiral_wound: true,
        dn_mm: 250,
        pn_bar: 16,
        inner_dia_mm: 276.0,
        sealing_od_mm: 312.0,
        outer_ring_od_mm: 329.0,
        thickness_mm: 4.5,
        mass_kg: 0.78,
    },
    GasketStandardRecord {
        standard: "HG/T 20610-2009",
        gasket_type: "D型金属缠绕垫(带内外环)",
        is_spiral_wound: true,
        dn_mm: 300,
        pn_bar: 16,
        inner_dia_mm: 327.0,
        sealing_od_mm: 365.0,
        outer_ring_od_mm: 384.0,
        thickness_mm: 4.5,
        mass_kg: 0.98,
    },
    GasketStandardRecord {
        standard: "HG/T 20610-2009",
        gasket_type: "D型金属缠绕垫(带内外环)",
        is_spiral_wound: true,
        dn_mm: 400,
        pn_bar: 16,
        inner_dia_mm: 410.0,
        sealing_od_mm: 464.0,
        outer_ring_od_mm: 489.0,
        thickness_mm: 4.5,
        mass_kg: 1.48,
    },
    GasketStandardRecord {
        standard: "HG/T 20610-2009",
        gasket_type: "D型金属缠绕垫(带内外环)",
        is_spiral_wound: true,
        dn_mm: 500,
        pn_bar: 16,
        inner_dia_mm: 512.0,
        sealing_od_mm: 572.0,
        outer_ring_od_mm: 617.0,
        thickness_mm: 4.5,
        mass_kg: 2.25,
    },
    GasketStandardRecord {
        standard: "HG/T 20610-2009",
        gasket_type: "D型金属缠绕垫(带内外环)",
        is_spiral_wound: true,
        dn_mm: 600,
        pn_bar: 16,
        inner_dia_mm: 614.0,
        sealing_od_mm: 678.0,
        outer_ring_od_mm: 734.0,
        thickness_mm: 4.5,
        mass_kg: 3.10,
    },
    // --- HG/T 20606-2009 非金属平垫片 (RF，PTFE/柔性石墨) ---
    GasketStandardRecord {
        standard: "HG/T 20606-2009",
        gasket_type: "RF非金属平垫(PTFE/石墨)",
        is_spiral_wound: false,
        dn_mm: 25,
        pn_bar: 16,
        inner_dia_mm: 34.0,
        sealing_od_mm: 71.0,
        outer_ring_od_mm: 71.0,
        thickness_mm: 3.0,
        mass_kg: 0.02,
    },
    GasketStandardRecord {
        standard: "HG/T 20606-2009",
        gasket_type: "RF非金属平垫(PTFE/石墨)",
        is_spiral_wound: false,
        dn_mm: 50,
        pn_bar: 16,
        inner_dia_mm: 61.0,
        sealing_od_mm: 107.0,
        outer_ring_od_mm: 107.0,
        thickness_mm: 3.0,
        mass_kg: 0.04,
    },
    GasketStandardRecord {
        standard: "HG/T 20606-2009",
        gasket_type: "RF非金属平垫(PTFE/石墨)",
        is_spiral_wound: false,
        dn_mm: 80,
        pn_bar: 16,
        inner_dia_mm: 90.0,
        sealing_od_mm: 142.0,
        outer_ring_od_mm: 142.0,
        thickness_mm: 3.0,
        mass_kg: 0.06,
    },
    GasketStandardRecord {
        standard: "HG/T 20606-2009",
        gasket_type: "RF非金属平垫(PTFE/石墨)",
        is_spiral_wound: false,
        dn_mm: 100,
        pn_bar: 16,
        inner_dia_mm: 115.0,
        sealing_od_mm: 162.0,
        outer_ring_od_mm: 162.0,
        thickness_mm: 3.0,
        mass_kg: 0.07,
    },
    GasketStandardRecord {
        standard: "HG/T 20606-2009",
        gasket_type: "RF非金属平垫(PTFE/石墨)",
        is_spiral_wound: false,
        dn_mm: 150,
        pn_bar: 16,
        inner_dia_mm: 169.0,
        sealing_od_mm: 218.0,
        outer_ring_od_mm: 218.0,
        thickness_mm: 3.0,
        mass_kg: 0.10,
    },
    GasketStandardRecord {
        standard: "HG/T 20606-2009",
        gasket_type: "RF非金属平垫(PTFE/石墨)",
        is_spiral_wound: false,
        dn_mm: 200,
        pn_bar: 16,
        inner_dia_mm: 220.0,
        sealing_od_mm: 273.0,
        outer_ring_od_mm: 273.0,
        thickness_mm: 3.0,
        mass_kg: 0.14,
    },
    GasketStandardRecord {
        standard: "HG/T 20606-2009",
        gasket_type: "RF非金属平垫(PTFE/石墨)",
        is_spiral_wound: false,
        dn_mm: 250,
        pn_bar: 16,
        inner_dia_mm: 274.0,
        sealing_od_mm: 329.0,
        outer_ring_od_mm: 329.0,
        thickness_mm: 3.0,
        mass_kg: 0.18,
    },
    GasketStandardRecord {
        standard: "HG/T 20606-2009",
        gasket_type: "RF非金属平垫(PTFE/石墨)",
        is_spiral_wound: false,
        dn_mm: 300,
        pn_bar: 16,
        inner_dia_mm: 325.0,
        sealing_od_mm: 384.0,
        outer_ring_od_mm: 384.0,
        thickness_mm: 3.0,
        mass_kg: 0.22,
    },
    GasketStandardRecord {
        standard: "HG/T 20606-2009",
        gasket_type: "RF非金属平垫(PTFE/石墨)",
        is_spiral_wound: false,
        dn_mm: 400,
        pn_bar: 16,
        inner_dia_mm: 408.0,
        sealing_od_mm: 489.0,
        outer_ring_od_mm: 489.0,
        thickness_mm: 3.0,
        mass_kg: 0.36,
    },
    GasketStandardRecord {
        standard: "HG/T 20606-2009",
        gasket_type: "RF非金属平垫(PTFE/石墨)",
        is_spiral_wound: false,
        dn_mm: 500,
        pn_bar: 16,
        inner_dia_mm: 510.0,
        sealing_od_mm: 617.0,
        outer_ring_od_mm: 617.0,
        thickness_mm: 3.0,
        mass_kg: 0.62,
    },
    GasketStandardRecord {
        standard: "HG/T 20606-2009",
        gasket_type: "RF非金属平垫(PTFE/石墨)",
        is_spiral_wound: false,
        dn_mm: 600,
        pn_bar: 16,
        inner_dia_mm: 612.0,
        sealing_od_mm: 734.0,
        outer_ring_od_mm: 734.0,
        thickness_mm: 3.0,
        mass_kg: 0.85,
    },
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
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 150,
        nps_label: "1\"",
        dn_mm: 25,
        flange_od_mm: 110.0,
        bcd_mm: 79.4,
        bolt_count: 4,
        bolt_hole_mm: 16.0,
        stud_spec: "1/2\"-13UNC",
        flange_thk_mm: 14.3,
        rf_od_mm: 50.8,
        mass_kg: 1.1,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 150,
        nps_label: "2\"",
        dn_mm: 50,
        flange_od_mm: 150.0,
        bcd_mm: 120.7,
        bolt_count: 4,
        bolt_hole_mm: 19.0,
        stud_spec: "5/8\"-11UNC",
        flange_thk_mm: 19.1,
        rf_od_mm: 92.1,
        mass_kg: 2.7,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 150,
        nps_label: "3\"",
        dn_mm: 80,
        flange_od_mm: 190.0,
        bcd_mm: 152.4,
        bolt_count: 4,
        bolt_hole_mm: 19.0,
        stud_spec: "5/8\"-11UNC",
        flange_thk_mm: 23.9,
        rf_od_mm: 127.0,
        mass_kg: 5.2,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 150,
        nps_label: "4\"",
        dn_mm: 100,
        flange_od_mm: 230.0,
        bcd_mm: 190.5,
        bolt_count: 8,
        bolt_hole_mm: 19.0,
        stud_spec: "5/8\"-11UNC",
        flange_thk_mm: 23.9,
        rf_od_mm: 157.2,
        mass_kg: 7.5,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 150,
        nps_label: "6\"",
        dn_mm: 150,
        flange_od_mm: 280.0,
        bcd_mm: 241.3,
        bolt_count: 8,
        bolt_hole_mm: 22.0,
        stud_spec: "3/4\"-10UNC",
        flange_thk_mm: 25.4,
        rf_od_mm: 215.9,
        mass_kg: 11.8,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 150,
        nps_label: "8\"",
        dn_mm: 200,
        flange_od_mm: 345.0,
        bcd_mm: 298.5,
        bolt_count: 8,
        bolt_hole_mm: 22.0,
        stud_spec: "3/4\"-10UNC",
        flange_thk_mm: 28.6,
        rf_od_mm: 269.9,
        mass_kg: 19.2,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 150,
        nps_label: "10\"",
        dn_mm: 250,
        flange_od_mm: 405.0,
        bcd_mm: 362.0,
        bolt_count: 12,
        bolt_hole_mm: 25.5,
        stud_spec: "7/8\"-9UNC",
        flange_thk_mm: 30.2,
        rf_od_mm: 323.8,
        mass_kg: 26.8,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 150,
        nps_label: "12\"",
        dn_mm: 300,
        flange_od_mm: 485.0,
        bcd_mm: 431.8,
        bolt_count: 12,
        bolt_hole_mm: 25.5,
        stud_spec: "7/8\"-9UNC",
        flange_thk_mm: 31.8,
        rf_od_mm: 381.0,
        mass_kg: 40.5,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 150,
        nps_label: "16\"",
        dn_mm: 400,
        flange_od_mm: 595.0,
        bcd_mm: 539.8,
        bolt_count: 16,
        bolt_hole_mm: 28.5,
        stud_spec: "1\"-8UNC",
        flange_thk_mm: 36.6,
        rf_od_mm: 469.9,
        mass_kg: 66.0,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 150,
        nps_label: "20\"",
        dn_mm: 500,
        flange_od_mm: 700.0,
        bcd_mm: 635.0,
        bolt_count: 20,
        bolt_hole_mm: 32.0,
        stud_spec: "1-1/8\"-8UN",
        flange_thk_mm: 42.9,
        rf_od_mm: 584.2,
        mass_kg: 102.0,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 150,
        nps_label: "24\"",
        dn_mm: 600,
        flange_od_mm: 815.0,
        bcd_mm: 749.3,
        bolt_count: 20,
        bolt_hole_mm: 35.0,
        stud_spec: "1-1/4\"-8UN",
        flange_thk_mm: 47.7,
        rf_od_mm: 692.2,
        mass_kg: 148.0,
    },
    // Class 300 (PN50)
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 300,
        nps_label: "2\"",
        dn_mm: 50,
        flange_od_mm: 165.0,
        bcd_mm: 127.0,
        bolt_count: 8,
        bolt_hole_mm: 19.0,
        stud_spec: "5/8\"-11UNC",
        flange_thk_mm: 22.3,
        rf_od_mm: 92.1,
        mass_kg: 3.8,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 300,
        nps_label: "4\"",
        dn_mm: 100,
        flange_od_mm: 255.0,
        bcd_mm: 200.0,
        bolt_count: 8,
        bolt_hole_mm: 22.0,
        stud_spec: "3/4\"-10UNC",
        flange_thk_mm: 31.8,
        rf_od_mm: 157.2,
        mass_kg: 12.2,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 300,
        nps_label: "6\"",
        dn_mm: 150,
        flange_od_mm: 320.0,
        bcd_mm: 269.9,
        bolt_count: 12,
        bolt_hole_mm: 22.0,
        stud_spec: "3/4\"-10UNC",
        flange_thk_mm: 36.6,
        rf_od_mm: 215.9,
        mass_kg: 21.5,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 300,
        nps_label: "8\"",
        dn_mm: 200,
        flange_od_mm: 380.0,
        bcd_mm: 330.2,
        bolt_count: 12,
        bolt_hole_mm: 25.5,
        stud_spec: "7/8\"-9UNC",
        flange_thk_mm: 41.3,
        rf_od_mm: 269.9,
        mass_kg: 33.4,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 300,
        nps_label: "12\"",
        dn_mm: 300,
        flange_od_mm: 520.0,
        bcd_mm: 450.8,
        bolt_count: 16,
        bolt_hole_mm: 32.0,
        stud_spec: "1-1/8\"-8UN",
        flange_thk_mm: 50.8,
        rf_od_mm: 381.0,
        mass_kg: 68.5,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 300,
        nps_label: "16\"",
        dn_mm: 400,
        flange_od_mm: 650.0,
        bcd_mm: 571.5,
        bolt_count: 20,
        bolt_hole_mm: 35.0,
        stud_spec: "1-1/4\"-8UN",
        flange_thk_mm: 57.2,
        rf_od_mm: 469.9,
        mass_kg: 118.0,
    },
    // Class 600 (PN110)
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 600,
        nps_label: "2\"",
        dn_mm: 50,
        flange_od_mm: 165.0,
        bcd_mm: 127.0,
        bolt_count: 8,
        bolt_hole_mm: 19.0,
        stud_spec: "5/8\"-11UNC",
        flange_thk_mm: 25.4,
        rf_od_mm: 92.1,
        mass_kg: 5.1,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 600,
        nps_label: "4\"",
        dn_mm: 100,
        flange_od_mm: 275.0,
        bcd_mm: 215.9,
        bolt_count: 8,
        bolt_hole_mm: 25.5,
        stud_spec: "7/8\"-9UNC",
        flange_thk_mm: 38.1,
        rf_od_mm: 157.2,
        mass_kg: 19.5,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 600,
        nps_label: "6\"",
        dn_mm: 150,
        flange_od_mm: 355.0,
        bcd_mm: 292.1,
        bolt_count: 12,
        bolt_hole_mm: 28.5,
        stud_spec: "1\"-8UNC",
        flange_thk_mm: 47.7,
        rf_od_mm: 215.9,
        mass_kg: 38.2,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 600,
        nps_label: "8\"",
        dn_mm: 200,
        flange_od_mm: 420.0,
        bcd_mm: 349.2,
        bolt_count: 12,
        bolt_hole_mm: 32.0,
        stud_spec: "1-1/8\"-8UN",
        flange_thk_mm: 55.6,
        rf_od_mm: 269.9,
        mass_kg: 58.0,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 600,
        nps_label: "12\"",
        dn_mm: 300,
        flange_od_mm: 560.0,
        bcd_mm: 489.0,
        bolt_count: 20,
        bolt_hole_mm: 35.0,
        stud_spec: "1-1/4\"-8UN",
        flange_thk_mm: 66.7,
        rf_od_mm: 381.0,
        mass_kg: 112.0,
    },
    // Class 900 / 1500
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 900,
        nps_label: "4\"",
        dn_mm: 100,
        flange_od_mm: 290.0,
        bcd_mm: 235.0,
        bolt_count: 8,
        bolt_hole_mm: 32.0,
        stud_spec: "1-1/8\"-8UN",
        flange_thk_mm: 44.5,
        rf_od_mm: 157.2,
        mass_kg: 26.5,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 900,
        nps_label: "6\"",
        dn_mm: 150,
        flange_od_mm: 380.0,
        bcd_mm: 317.5,
        bolt_count: 12,
        bolt_hole_mm: 32.0,
        stud_spec: "1-1/8\"-8UN",
        flange_thk_mm: 55.6,
        rf_od_mm: 215.9,
        mass_kg: 53.0,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 1500,
        nps_label: "4\"",
        dn_mm: 100,
        flange_od_mm: 310.0,
        bcd_mm: 241.3,
        bolt_count: 8,
        bolt_hole_mm: 35.0,
        stud_spec: "1-1/4\"-8UN",
        flange_thk_mm: 54.0,
        rf_od_mm: 157.2,
        mass_kg: 36.8,
    },
    AsmeClassFlangeRecord {
        standard: "HG/T 20615-2009",
        class_rating: 1500,
        nps_label: "6\"",
        dn_mm: 150,
        flange_od_mm: 395.0,
        bcd_mm: 317.5,
        bolt_count: 12,
        bolt_hole_mm: 38.0,
        stud_spec: "1-3/8\"-8UN",
        flange_thk_mm: 82.6,
        rf_od_mm: 215.9,
        mass_kg: 82.0,
    },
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

        // 手孔原表待按 HG/T 21528~21535-2014 原文补录（审计 P0-7）：未补录时落空；
        // 补录后只允许命中不低于请求规格的手孔行（不得跨分册冒充，见 find_handhole_never_crosses_series）
        if let Some(hh) = find_manhole_handhole(true, 150, 1.6) {
            assert!(hh.is_handhole && hh.dn_mm >= 150 && hh.pn_mpa + 1e-6 >= 1.6);
        }

        let br = find_bracket_support("A", 45.0).ok_or("bracket")?;
        assert_eq!(br.size_no, 3);
        assert!(br.max_load_kn >= 45.0);

        let pad = find_reinforcing_pad(150).ok_or("pad")?;
        assert_eq!(pad.pad_od_mm, 300.0);
        assert_eq!(pad.mass_for_thickness(10.0), Some(3.91));
        assert!(find_reinforcing_pad(175).is_some());
        assert!(find_reinforcing_pad(225).is_some());
        assert!(find_reinforcing_pad(700).is_none());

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
        let tg_mh = find_manhole_handhole_exact(false, Some("21517"), Some("TG"), 450, 1.6)
            .ok_or("manhole tg")?;
        assert_eq!(tg_mh.facing, "TG");
        assert_eq!(tg_mh.dn_mm, 450);

        let lined_mh = find_manhole_handhole_exact(false, Some("21596"), Some("RF"), 450, 1.6)
            .ok_or("manhole lined")?;
        assert_eq!(lined_mh.standard, "HG/T 21596-2014");
        assert_eq!(oblong_manhole_short_axis_mm(450), Some(350));
        assert_eq!(oblong_manhole_short_axis_mm(500), Some(400));
        assert_eq!(oblong_manhole_short_axis_mm(600), None);

        Ok(())
    }
}

#[cfg(test)]
mod exact_fallback_tests {
    use super::*;

    /// 审计④号项回归：exact 查询四级降级链的边界语义必须钉死——
    /// 完全超表（不可达的 DN/PN 组合）必须返回 None 而非最近邻冒充。
    #[test]
    fn exact_lookup_returns_none_for_out_of_table_combination() {
        // DN600 人孔 PN4.0：表内不存在该组合，四级链全部落空
        let miss = find_manhole_handhole_exact(true, Some("21528"), Some("RF"), 600, 4.0);
        assert!(
            miss.is_none(),
            "超表组合不得静默返回最近邻记录（审计④号项）"
        );

        // 已收录组合必须精确命中（防降级语义误伤正常路径）
        let hit = find_manhole_handhole_exact(false, Some("21517"), Some("RF"), 450, 1.6);
        assert!(hit.is_some(), "已收录 DN450 PN1.6 人孔必须命中");
        if let Some(hit) = hit {
            assert_eq!(hit.dn_mm, 450);
            assert!((hit.pn_mpa - 1.6).abs() <= 1e-6);
        }

        assert!(find_manhole_handhole_exact(false, None, Some("RF"), 450, 1.6).is_none());
        assert!(find_manhole_handhole_exact(false, Some("21517"), None, 450, 1.6).is_none());
        assert!(find_manhole_handhole_exact(false, Some("2151"), Some("RF"), 450, 1.6).is_none());
        assert!(find_manhole_handhole_exact(false, Some("21517"), Some("RJ"), 450, 1.6).is_none());
    }

    /// 审计④号项回归：宽松查询（find_manhole_handhole）允许 DN 上就近扩容，
    /// 但不得返回比请求更小的 DN（防「降级到更小规格」隐患）。
    #[test]
    fn loose_lookup_never_returns_smaller_dn() {
        for &dn in &[450_u32, 500, 600] {
            if let Some(r) = find_manhole_handhole(false, dn, 1.0) {
                assert!(
                    r.dn_mm >= dn,
                    "宽松查询返回了更小规格 DN{}<{}（静默降级）",
                    r.dn_mm,
                    dn
                );
            }
        }
    }

    /// 审计 P0-7 回归：手孔各行必须落在所属分册的适用压力范围内
    /// （工信部 2014-07-09 批准公告；新补录分册须先在此登记适用范围）。
    #[test]
    fn handhole_rows_stay_within_series_scope() {
        let scope = |code: &str| match code {
            "21528" | "21533" => Some((0.0, 0.0)), // 常压（<0.7bar）
            "21529" | "21535" => Some((0.0, 0.6)), // PN6
            "21534" => Some((0.0, 0.25)),          // PN2.5
            "21530" => Some((1.0, 1.6)),           // PN10~PN16
            "21531" => Some((2.5, 6.3)),           // PN25~PN63
            "21532" => Some((4.0, 6.3)),           // PN40~PN63
            _ => None,
        };
        for r in MANHOLE_HANDHOLE_STANDARDS.iter().filter(|r| r.is_handhole) {
            let in_scope = scope(r.series_code)
                .is_some_and(|(lo, hi)| r.pn_mpa >= lo - 1e-6 && r.pn_mpa <= hi + 1e-6);
            assert!(
                in_scope,
                "{} DN{} PN{} 超出所属分册适用范围，或该分册未登记适用范围",
                r.standard, r.dn_mm, r.pn_mpa
            );
        }
    }

    /// 审计 P0-7 回归：手孔分册选型须与 HG/T 21514-2014 表 2.0.1 及各分册适用范围一致
    #[test]
    fn select_handhole_series_follows_hgt21514_type_table() {
        let code = |pn: f64, quick: bool| select_handhole_series(pn, quick).map(|s| s.code);
        assert_eq!(code(0.0, false), Some("21528"));
        assert_eq!(code(0.6, false), Some("21529"));
        assert_eq!(code(1.0, false), Some("21530"));
        assert_eq!(code(1.6, false), Some("21530"));
        assert_eq!(code(2.5, false), Some("21531"));
        assert_eq!(code(6.3, false), Some("21531"));
        assert_eq!(code(0.0, true), Some("21533"));
        assert_eq!(code(0.25, true), Some("21534"));
        assert_eq!(code(0.6, true), Some("21535"));
        assert_eq!(code(f64::NAN, false), None);
        assert_eq!(code(-0.1, true), None);
        // 超出该族最高分册（快开 PN6、非快开 PN63）：不得给出额定压力不够的分册
        assert_eq!(code(1.0, true), None);
        assert_eq!(code(6.4, false), None);
        assert_eq!(
            select_handhole_series(1.6, false).map(|s| s.citation),
            Some("HG/T 21530-2014 《带颈平焊法兰手孔》")
        );
    }

    /// 审计 P0-7 回归：手孔检索只在所属分册内就近扩容——快开手孔不得被盲板手孔行顶替，
    /// 分册无收录行时返回 `None`，不得跨分册冒充。
    #[test]
    fn find_handhole_never_crosses_series() {
        // 各组合的命中只允许落在所属分册；该分册未补录时为 None
        for (dn, pn, quick, code) in [
            (250_u32, 0.6_f64, true, "21535"),
            (150, 0.25, true, "21534"),
            (200, 0.0, true, "21533"),
            (150, 0.6, false, "21529"),
            (200, 2.5, false, "21531"),
            (150, 4.0, false, "21531"),
            (200, 1.6, false, "21530"),
            (150, 0.0, false, "21528"),
        ] {
            let got = find_handhole(dn, pn, quick).map(|r| r.series_code);
            assert!(
                got.is_none_or(|c| c == code),
                "DN{dn} PN{pn} 快开={quick}：命中分册应为 {code}（未收录则 None），实际 {got:?}"
            );
            // 就近扩容只许升档：命中的 DN/PN 不得低于请求
            if let Some(r) = find_handhole(dn, pn, quick) {
                assert!(r.dn_mm >= dn && r.pn_mpa + 1e-6 >= pn);
            }
        }
        // 快开 DN200 PN1.6（新建手孔对话框默认值）：快开手孔最高 PN6，不得拿盲板手孔行顶替
        assert!(find_handhole(200, 1.6, true).is_none());
        assert!(find_handhole(150, f64::NAN, false).is_none());
    }
}

#[cfg(test)]
mod manhole_drilling_errata_tests {
    use super::*;

    /// 2026-12 勘误回归：PN1.6 各系列人孔/手孔行不得再录 PN10 钻孔口径
    /// （DN400 16-Φ26 M24 / DN450 20-Φ26 M24），依 HG/T 20592-2009 表 8.2.2-3
    /// 与续表 8.2.9-4（SO/BL/WN/PL DN400·DN450 PN16 均为 Φ30 M27）必须为 Φ30 M27；
    /// PN1.0 行保留 26/M24（与 20592 PN10 原表一致），不得误伤。
    #[test]
    fn pn16_manhole_rows_use_pn16_drilling_from_hgt20592() {
        for r in MANHOLE_HANDHOLE_STANDARDS.iter() {
            if r.pn_mpa == 1.6 && matches!(r.dn_mm, 400 | 450) {
                assert_eq!(
                    r.bolt_hole_dia_mm, 30.0,
                    "{} DN{} PN1.6 钻孔口径应为 Φ30（HG/T 20592 PN16 原表）",
                    r.standard, r.dn_mm
                );
                assert!(
                    r.bolt_spec.starts_with("M27"),
                    "{} DN{} PN1.6 螺栓应为 M27，实际 {}",
                    r.standard,
                    r.dn_mm,
                    r.bolt_spec
                );
            }
            if r.pn_mpa == 1.0 && matches!(r.dn_mm, 400 | 450) {
                assert_eq!(
                    r.bolt_hole_dia_mm, 26.0,
                    "{} DN{} PN1.0 钻孔口径应为 Φ26（PN10 原表），不得被 PN1.6 勘误误伤",
                    r.standard, r.dn_mm
                );
            }
        }
    }

    /// 3E-128 C1（DN450 PN1.6 RF）勘误值钉死：D640/K585/20-Φ30 M27×120、
    /// 筒节 Φ480×10、总高 H1=240（HG/T 21517-2014 表 2.0.2-3 原表复核）。
    #[test]
    fn hgt21517_dn450_pn16_rf_row_matches_errata() -> Result<(), Box<dyn std::error::Error>> {
        let r = find_manhole_handhole_exact(false, Some("21517"), Some("RF"), 450, 1.6)
            .ok_or("21517 RF 450 PN1.6 应命中")?;
        assert_eq!(r.flange_od_mm, 640.0);
        assert_eq!(r.bolt_circle_mm, 585.0);
        assert_eq!(r.bolt_count, 20);
        assert_eq!(r.bolt_hole_dia_mm, 30.0);
        assert_eq!(r.bolt_spec, "M27×20");
        assert_eq!(r.bolt_length_mm, 120.0);
        assert_eq!(r.neck_od_mm, 480.0);
        assert_eq!(r.neck_thk_mm, 10.0);
        assert_eq!(r.total_height_mm, 240.0);
        Ok(())
    }
}
