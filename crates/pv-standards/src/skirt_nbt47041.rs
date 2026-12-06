//! NB/T 47041-2014《塔式容器》裙座壳与地脚螺栓座系数表及应力计算。
//!
//! 数值逐条转录自原文并经高倍裁切复核（打印页 20~23、44~47）：
//! - 表3 裙座壳开缺口尺寸、表4 排气孔（管）规格和数量、表5 引出孔尺寸、
//!   表6 检查孔、图8 木垫板支承结构；
//! - 7.12 裙座壳轴向应力校核式(81)~(83)（跨中线公式已按左右半页拼合）；
//! - 7.13 地脚螺栓座：式(84)~(87) 基础环内/外径与厚度、式(88)~(90) 矩形板力矩、
//!   表15 矩形板力矩系数 Cx/Cy 全部 31 行、式(91) 地脚螺栓应力 σ_B。
//!
//! 忠实原文的口径说明：
//! - 表5 末档（引出管 DN >450~500，引出孔 660×600）原文印迹偏淡，转录待核，
//!   本模块不录入该档（DN 475 查表返回 `None`）；
//! - 表6 长圆形检查孔（450×500）数值待核，仅录入圆形检查孔 DN450；
//! - 式(81)~(83) 中的 B 按 GB/T 150.3 外压应力 B 曲线图求取，式(82) 的载荷
//!   组合系数 K 所在条款未转录，两者均作为函数输入透出，本模块不代查、不编造；
//! - 表15 查表超档时的线性内插为工程处理，非原文规定。

use serde::{Deserialize, Serialize};

/// 标准编号
pub const NBT47041_2014: &str = "NB/T 47041-2014";

/// 录入核验旗：表3~表6 与式(81)~(91) 逐条目读转录，表15 全 31 行逐格复核
/// （端点 −0.5000/0/−0.0139/0.1330 与单调性已验证）。
pub const SKIRT_NBT47041_TRANSCRIPTION_REVIEWED: bool = true;

/// 圆锥形裙座壳半锥角上限（6.2.1：不应超过 15°）
pub const SKIRT_MAX_CONE_HALF_ANGLE_DEG: f64 = 15.0;

/// 耐压试验工况许用值对屈服强度的折减系数（式(81)/(83)：0.9R_eL 或 0.9R_p0.2）
pub const SKIRT_HYDROTEST_YIELD_FACTOR: f64 = 0.9;

/// 裙座地脚螺栓许用应力（5.2.4：Q235 → 147 MPa；与 NB/T 47042 式(35) 符号节互证一致）
pub const SKIRT_ANCHOR_BOLT_Q235_MPA: f64 = 147.0;
/// 裙座地脚螺栓许用应力（5.2.4：Q345 → 170 MPa）
pub const SKIRT_ANCHOR_BOLT_Q345_MPA: f64 = 170.0;

// ---------- 表3 裙座壳开缺口尺寸 ----------

/// 表3 行：塔壳封头名义厚度档 → 缺口宽度 L1 与半径 R
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SkirtNotchBand {
    /// 名义厚度下界（mm，含；首档为 0.0）
    pub thickness_min_mm: f64,
    /// 下界是否开区间（">8~18" 等档为 `true`）
    pub thickness_min_exclusive: bool,
    /// 名义厚度上界（mm，含；">38" 档为 `None`）
    pub thickness_max_mm: Option<f64>,
    /// 缺口宽度 L1（mm；末档原文为"≥160"，此处录下限值）
    pub notch_width_l1_mm: f64,
    /// 缺口半径 R（mm；末档原文为"≥80"，此处录下限值）
    pub notch_radius_r_mm: f64,
}

/// 表3 裙座壳开缺口尺寸（逐格核录；末档宽度/半径原文为"≥"语义）
pub const SKIRT_NOTCH_TABLE: &[SkirtNotchBand] = &[
    SkirtNotchBand {
        thickness_min_mm: 0.0,
        thickness_min_exclusive: false,
        thickness_max_mm: Some(8.0),
        notch_width_l1_mm: 70.0,
        notch_radius_r_mm: 35.0,
    },
    SkirtNotchBand {
        thickness_min_mm: 8.0,
        thickness_min_exclusive: true,
        thickness_max_mm: Some(18.0),
        notch_width_l1_mm: 100.0,
        notch_radius_r_mm: 50.0,
    },
    SkirtNotchBand {
        thickness_min_mm: 18.0,
        thickness_min_exclusive: true,
        thickness_max_mm: Some(28.0),
        notch_width_l1_mm: 120.0,
        notch_radius_r_mm: 60.0,
    },
    SkirtNotchBand {
        thickness_min_mm: 28.0,
        thickness_min_exclusive: true,
        thickness_max_mm: Some(38.0),
        notch_width_l1_mm: 140.0,
        notch_radius_r_mm: 70.0,
    },
    SkirtNotchBand {
        thickness_min_mm: 38.0,
        thickness_min_exclusive: true,
        thickness_max_mm: None,
        notch_width_l1_mm: 160.0,
        notch_radius_r_mm: 80.0,
    },
];

/// 按塔壳封头名义厚度查表3 缺口尺寸
#[must_use]
pub fn find_skirt_notch(thickness_mm: f64) -> Option<&'static SkirtNotchBand> {
    SKIRT_NOTCH_TABLE.iter().find(|b| {
        let below_min = if b.thickness_min_exclusive {
            thickness_mm <= b.thickness_min_mm
        } else {
            thickness_mm < b.thickness_min_mm
        };
        !below_min && b.thickness_max_mm.is_none_or(|max| thickness_mm <= max)
    })
}

// ---------- 表4 排气孔（管）规格和数量 ----------

/// 表4 行：塔壳圆筒内直径档 → 排气孔/排气管规格与数量
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct VentPipeBand {
    /// 塔壳圆筒内直径下界（mm，含；首档 600.0）
    pub di_min_mm: f64,
    /// 内直径上界（mm，含；">2400" 档为 `None`）
    pub di_max_mm: Option<f64>,
    /// 排气孔直径（mm）
    pub hole_dia_mm: f64,
    /// 排气孔最少数量（个；"≥4" 档录下限）
    pub hole_count_min: u32,
    /// 排气孔数量是否无上限（"≥4" 档为 `true`）
    pub hole_count_open_ended: bool,
    /// 排气孔中心线至裙座壳顶端的距离（mm）
    pub center_to_top_mm: f64,
    /// 排气管规格原文描述
    pub pipe_spec: &'static str,
    /// 排气管最少数量（个）
    pub pipe_count_min: u32,
    /// 排气管数量是否无上限
    pub pipe_count_open_ended: bool,
}

/// 表4 排气孔（管）规格和数量（逐格核录；6.5.1 无保温/防火层设排气孔，
/// 6.5.2 有保温/防火层按图5b)、c) 设排气管）
pub const VENT_PIPE_TABLE: &[VentPipeBand] = &[
    VentPipeBand {
        di_min_mm: 600.0,
        di_max_mm: Some(1200.0),
        hole_dia_mm: 80.0,
        hole_count_min: 2,
        hole_count_open_ended: false,
        center_to_top_mm: 140.0,
        pipe_spec: "φ89×4",
        pipe_count_min: 2,
        pipe_count_open_ended: false,
    },
    VentPipeBand {
        di_min_mm: 1200.0,
        di_max_mm: Some(2400.0),
        hole_dia_mm: 80.0,
        hole_count_min: 4,
        hole_count_open_ended: false,
        center_to_top_mm: 180.0,
        pipe_spec: "φ89×4",
        pipe_count_min: 4,
        pipe_count_open_ended: false,
    },
    VentPipeBand {
        di_min_mm: 2400.0,
        di_max_mm: None,
        hole_dia_mm: 100.0,
        hole_count_min: 4,
        hole_count_open_ended: true,
        center_to_top_mm: 220.0,
        pipe_spec: "φ108×4",
        pipe_count_min: 4,
        pipe_count_open_ended: true,
    },
];

/// 按塔壳圆筒内直径查表4 排气孔（管）规格和数量
#[must_use]
pub fn find_vent_pipe(di_mm: f64) -> Option<&'static VentPipeBand> {
    VENT_PIPE_TABLE
        .iter()
        .find(|b| di_mm >= b.di_min_mm && b.di_max_mm.is_none_or(|max| di_mm <= max))
}

// ---------- 表5 引出孔尺寸 ----------

/// 表5 行：引出管公称直径档 → 引出孔宽 d1 × 高 d2
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ExitHoleBand {
    /// 引出管 DN 下界（mm；首档 0.0 表示 ≤100 档）
    pub dn_min_mm: f64,
    /// 下界是否开区间
    pub dn_min_exclusive: bool,
    /// DN 上界（mm，含）
    pub dn_max_mm: Option<f64>,
    /// 引出孔宽度 d1（mm；引出孔为长圆形孔）
    pub hole_width_d1_mm: f64,
    /// 引出孔高度 d2（mm）
    pub hole_height_d2_mm: f64,
}

/// 表5 引出孔尺寸（逐格核录，DN ≤100 ~ >400~450 共 8 档）。
///
/// 末档（>450~500，引出孔 660×600）原文印迹偏淡、转录待核，本表**不录入**；
/// 该档 DN 查表返回 `None`，核对原文翻旗前不得按推算值放行。
pub const EXIT_HOLE_TABLE: &[ExitHoleBand] = &[
    ExitHoleBand {
        dn_min_mm: 0.0,
        dn_min_exclusive: false,
        dn_max_mm: Some(100.0),
        hole_width_d1_mm: 180.0,
        hole_height_d2_mm: 120.0,
    },
    ExitHoleBand {
        dn_min_mm: 100.0,
        dn_min_exclusive: true,
        dn_max_mm: Some(150.0),
        hole_width_d1_mm: 240.0,
        hole_height_d2_mm: 180.0,
    },
    ExitHoleBand {
        dn_min_mm: 150.0,
        dn_min_exclusive: true,
        dn_max_mm: Some(200.0),
        hole_width_d1_mm: 300.0,
        hole_height_d2_mm: 240.0,
    },
    ExitHoleBand {
        dn_min_mm: 200.0,
        dn_min_exclusive: true,
        dn_max_mm: Some(250.0),
        hole_width_d1_mm: 360.0,
        hole_height_d2_mm: 300.0,
    },
    ExitHoleBand {
        dn_min_mm: 250.0,
        dn_min_exclusive: true,
        dn_max_mm: Some(300.0),
        hole_width_d1_mm: 420.0,
        hole_height_d2_mm: 360.0,
    },
    ExitHoleBand {
        dn_min_mm: 300.0,
        dn_min_exclusive: true,
        dn_max_mm: Some(350.0),
        hole_width_d1_mm: 480.0,
        hole_height_d2_mm: 420.0,
    },
    ExitHoleBand {
        dn_min_mm: 350.0,
        dn_min_exclusive: true,
        dn_max_mm: Some(400.0),
        hole_width_d1_mm: 540.0,
        hole_height_d2_mm: 480.0,
    },
    ExitHoleBand {
        dn_min_mm: 400.0,
        dn_min_exclusive: true,
        dn_max_mm: Some(450.0),
        hole_width_d1_mm: 600.0,
        hole_height_d2_mm: 540.0,
    },
];

/// 按引出管公称直径查表5 引出孔尺寸。
///
/// DN >450~500 档因原文印迹待核未录入，该区间返回 `None`。
#[must_use]
pub fn find_exit_hole(dn_mm: f64) -> Option<&'static ExitHoleBand> {
    EXIT_HOLE_TABLE.iter().find(|b| {
        let below_min = if b.dn_min_exclusive {
            dn_mm <= b.dn_min_mm
        } else {
            dn_mm < b.dn_min_mm
        };
        !below_min && b.dn_max_mm.is_none_or(|max| dn_mm <= max)
    })
}

// ---------- 表6 检查孔与图8 木垫板 ----------

/// 圆形检查孔公称尺寸（表6：DN450）
pub const CHECK_HOLE_DN_MM: f64 = 450.0;
/// 检查孔数量下限（表6：1~2 个）
pub const CHECK_HOLE_COUNT_MIN: u32 = 1;
/// 检查孔数量上限（表6：1~2 个；裙座内直径较大时宜设 2 个）
pub const CHECK_HOLE_COUNT_MAX: u32 = 2;

/// 图8 木垫板弧面直径与引出管外径的最小裕量（d1 ≥ D + 25，mm）
pub const WOOD_PAD_DIAMETER_MARGIN_MM: f64 = 25.0;
/// 图8 木垫板固定螺钉规格（2-M6）
pub const WOOD_PAD_BOLT_SPEC: &str = "2-M6";
/// 图8 木垫板材质（松木）
pub const WOOD_PAD_MATERIAL: &str = "松木";

// ---------- 7.12 裙座壳轴向应力校核（式(81)~(83)） ----------

/// 裙座校核截面的载荷与截面特性（式(81)~(83) 共用输入）。
///
/// 弯矩与竖向力由调用方按工况组合后传入：式(81)/(83) 的弯矩项为
/// (0.3M_w + M_e)、竖向项为 m_max·g；式(82) 的弯矩项为 M_max^{h-h}、
/// 竖向项为 m_0·g + F_v^{h-h}（F_v 仅在最大弯矩为地震弯矩参与组合时计入）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SkirtSectionCase {
    /// 组合后弯矩（N·mm）
    pub bending_moment_n_mm: f64,
    /// 组合后竖向力（N）
    pub vertical_load_n: f64,
    /// 校核截面抗弯截面系数（式(81) 为 Z_sb、式(82)/(83) 为 Z_gm，mm³）
    pub section_modulus_mm3: f64,
    /// 校核截面受压截面积（式(81) 为 A_sb、式(82)/(83) 为 A_gm，mm²）
    pub section_area_mm2: f64,
    /// 锥壳半锥角 θ（deg；圆筒形裙座取 0）
    pub cone_half_angle_deg: f64,
    /// 外压应力 B（MPa；按 GB/T 150.3 外压应力 B 曲线图求取，本模块不代查）
    pub external_pressure_b_mpa: f64,
    /// 材料强度（MPa；式(81)/(83) 为 R_eL 或 R_p0.2，式(82) 为 [σ]_s^t）
    pub material_strength_mpa: f64,
}

/// 裙座轴向应力校核结果
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SkirtStressResult {
    /// 组合轴向应力（MPa）
    pub stress_mpa: f64,
    /// 许用值 min{B·cos²θ, 0.9R_eL} 或 min{K·B·cos²θ, K·[σ]_s^t}（MPa）
    pub allowable_mpa: f64,
    /// 是否满足（stress ≤ allowable）
    pub pass: bool,
}

/// 耐压试验时轴向应力校核（式(81) 底截面、式(83) 检查孔 h-h 截面共用）。
///
/// (1/cosθ)·[M/Z + m·g/A] ≤ min{ B·cos²θ, 0.9R_eL(或R_p0.2) }
#[must_use]
pub fn check_skirt_stress_hydrotest(case: &SkirtSectionCase) -> SkirtStressResult {
    let cos = case.cone_half_angle_deg.to_radians().cos();
    let stress = (case.bending_moment_n_mm / case.section_modulus_mm3
        + case.vertical_load_n / case.section_area_mm2)
        / cos;
    let allowable = (case.external_pressure_b_mpa * cos * cos)
        .min(SKIRT_HYDROTEST_YIELD_FACTOR * case.material_strength_mpa);
    SkirtStressResult {
        stress_mpa: stress,
        allowable_mpa: allowable,
        pass: stress <= allowable,
    }
}

/// 操作时检查孔或较大管线引出孔 h-h 截面轴向应力校核（式(82)）。
///
/// (1/cosθ)·[M_max/Z_gm + (m_0·g + F_v)/A_gm] ≤ min{ K·B·cos²θ, K·[σ]_s^t }；
/// `k` 为载荷组合系数（原文条款未转录，由调用方按 GB/T 150.1 相应规定提供）。
#[must_use]
pub fn check_skirt_stress_operating(case: &SkirtSectionCase, k: f64) -> SkirtStressResult {
    let cos = case.cone_half_angle_deg.to_radians().cos();
    let stress = (case.bending_moment_n_mm / case.section_modulus_mm3
        + case.vertical_load_n / case.section_area_mm2)
        / cos;
    let allowable =
        (k * case.external_pressure_b_mpa * cos * cos).min(k * case.material_strength_mpa);
    SkirtStressResult {
        stress_mpa: stress,
        allowable_mpa: allowable,
        pass: stress <= allowable,
    }
}

// ---------- 7.13.1 基础环（式(84)~(90)、表15） ----------

/// 基础环内/外径选取的裕量范围（式(84)/(85)：160~400 mm，选取后圆整）
pub const BASE_RING_DIAMETER_MARGIN_MM: (f64, f64) = (160.0, 400.0);

/// 基础环内径 D_ib = D_is − 裕量（式(84)；D_is 为裙座壳内径，mm）
#[must_use]
pub fn base_ring_inner_diameter(d_is_mm: f64, margin_mm: f64) -> f64 {
    d_is_mm - margin_mm
}

/// 基础环外径 D_ob = D_is + 裕量（式(85)；mm）
#[must_use]
pub fn base_ring_outer_diameter(d_is_mm: f64, margin_mm: f64) -> f64 {
    d_is_mm + margin_mm
}

/// 无筋板基础环厚度（式(86)：δ_b = 1.73·b·√(σ_bmax/[σ]_b)，mm；
/// b 为基础环外伸宽度，σ_bmax 与 [σ]_b 同单位 MPa）
#[must_use]
pub fn base_ring_thickness_no_rib(b_mm: f64, sigma_bmax_mpa: f64, allowable_mpa: f64) -> f64 {
    1.73 * b_mm * (sigma_bmax_mpa / allowable_mpa).sqrt()
}

/// 有筋板基础环厚度（式(87)：δ_b = √(6M_s/[σ]_b)，mm；M_s 为基础环板单位长度
/// 最大弯矩 N·mm/mm，按表15 系数由式(88)~(90) 求取）
#[must_use]
pub fn base_ring_thickness_with_rib(m_s_n_mm_per_mm: f64, allowable_mpa: f64) -> f64 {
    (6.0 * m_s_n_mm_per_mm / allowable_mpa).sqrt()
}

/// 基础环底面最大压应力双工况（σ_bmax，MPa）。
///
/// σ_bmax = max{ M_max/Z_b + (m_0·g + F_v)/A_b, (0.3M_w + M_e)/Z_b + m_max·g/A_b }；
/// F_v^{0-0} 仅在最大弯矩为地震弯矩参与组合时计入（已并入
/// `operating_vertical_load_n` 由调用方组合）。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BaseRingLoadCase {
    /// 操作工况弯矩 M_max^{0-0}（N·mm）
    pub operating_bending_n_mm: f64,
    /// 操作工况竖向力 m_0·g + F_v^{0-0}（N）
    pub operating_vertical_load_n: f64,
    /// 耐压试验工况弯矩 0.3M_w^{0-0} + M_e（N·mm）
    pub hydrotest_bending_n_mm: f64,
    /// 耐压试验工况竖向力 m_max·g（N）
    pub hydrotest_vertical_load_n: f64,
    /// 基础环抗弯截面系数 Z_b（mm³）
    pub section_modulus_zb_mm3: f64,
    /// 基础环受压截面积 A_b（mm²）
    pub section_area_ab_mm2: f64,
}

/// 计算基础环底面最大压应力 σ_bmax（MPa；取两工况较大值）
#[must_use]
pub fn base_ring_max_compression(case: &BaseRingLoadCase) -> f64 {
    let operating = case.operating_bending_n_mm / case.section_modulus_zb_mm3
        + case.operating_vertical_load_n / case.section_area_ab_mm2;
    let hydrotest = case.hydrotest_bending_n_mm / case.section_modulus_zb_mm3
        + case.hydrotest_vertical_load_n / case.section_area_ab_mm2;
    operating.max(hydrotest)
}

/// 表15 行：矩形板力矩系数（b/l → Cx、Cy）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RingMomentCoeffRow {
    /// 短边与长边之比 b/l
    pub b_over_l: f64,
    /// x 向力矩系数 Cx（无量纲，负值）
    pub cx: f64,
    /// y 向力矩系数 Cy（无量纲）
    pub cy: f64,
}

/// 表15 矩形板力矩 Cx、Cy 系数表（打印页 47，b/l = 0 ~ 3.0 步长 0.1，全部 31 行
/// 逐格目读核录；Cx 单调收敛于 −0.0139、Cy 收敛于 0.1330，左右半页交界 1.6 行互证一致）
pub const RING_MOMENT_COEFF_TABLE: &[RingMomentCoeffRow] = &[
    RingMomentCoeffRow {
        b_over_l: 0.0,
        cx: -0.5000,
        cy: 0.0000,
    },
    RingMomentCoeffRow {
        b_over_l: 0.1,
        cx: -0.5000,
        cy: 0.0000,
    },
    RingMomentCoeffRow {
        b_over_l: 0.2,
        cx: -0.4900,
        cy: 0.0006,
    },
    RingMomentCoeffRow {
        b_over_l: 0.3,
        cx: -0.4480,
        cy: 0.0051,
    },
    RingMomentCoeffRow {
        b_over_l: 0.4,
        cx: -0.3850,
        cy: 0.0151,
    },
    RingMomentCoeffRow {
        b_over_l: 0.5,
        cx: -0.3190,
        cy: 0.0293,
    },
    RingMomentCoeffRow {
        b_over_l: 0.6,
        cx: -0.2600,
        cy: 0.0453,
    },
    RingMomentCoeffRow {
        b_over_l: 0.7,
        cx: -0.2120,
        cy: 0.0610,
    },
    RingMomentCoeffRow {
        b_over_l: 0.8,
        cx: -0.1730,
        cy: 0.0751,
    },
    RingMomentCoeffRow {
        b_over_l: 0.9,
        cx: -0.1420,
        cy: 0.0872,
    },
    RingMomentCoeffRow {
        b_over_l: 1.0,
        cx: -0.1180,
        cy: 0.0972,
    },
    RingMomentCoeffRow {
        b_over_l: 1.1,
        cx: -0.0995,
        cy: 0.1050,
    },
    RingMomentCoeffRow {
        b_over_l: 1.2,
        cx: -0.0846,
        cy: 0.1120,
    },
    RingMomentCoeffRow {
        b_over_l: 1.3,
        cx: -0.0726,
        cy: 0.1160,
    },
    RingMomentCoeffRow {
        b_over_l: 1.4,
        cx: -0.0629,
        cy: 0.1200,
    },
    RingMomentCoeffRow {
        b_over_l: 1.5,
        cx: -0.0550,
        cy: 0.1230,
    },
    RingMomentCoeffRow {
        b_over_l: 1.6,
        cx: -0.0485,
        cy: 0.1260,
    },
    RingMomentCoeffRow {
        b_over_l: 1.7,
        cx: -0.0430,
        cy: 0.1270,
    },
    RingMomentCoeffRow {
        b_over_l: 1.8,
        cx: -0.0384,
        cy: 0.1290,
    },
    RingMomentCoeffRow {
        b_over_l: 1.9,
        cx: -0.0345,
        cy: 0.1300,
    },
    RingMomentCoeffRow {
        b_over_l: 2.0,
        cx: -0.0312,
        cy: 0.1300,
    },
    RingMomentCoeffRow {
        b_over_l: 2.1,
        cx: -0.0283,
        cy: 0.1310,
    },
    RingMomentCoeffRow {
        b_over_l: 2.2,
        cx: -0.0258,
        cy: 0.1320,
    },
    RingMomentCoeffRow {
        b_over_l: 2.3,
        cx: -0.0236,
        cy: 0.1320,
    },
    RingMomentCoeffRow {
        b_over_l: 2.4,
        cx: -0.0217,
        cy: 0.1320,
    },
    RingMomentCoeffRow {
        b_over_l: 2.5,
        cx: -0.0200,
        cy: 0.1330,
    },
    RingMomentCoeffRow {
        b_over_l: 2.6,
        cx: -0.0185,
        cy: 0.1330,
    },
    RingMomentCoeffRow {
        b_over_l: 2.7,
        cx: -0.0171,
        cy: 0.1330,
    },
    RingMomentCoeffRow {
        b_over_l: 2.8,
        cx: -0.0159,
        cy: 0.1330,
    },
    RingMomentCoeffRow {
        b_over_l: 2.9,
        cx: -0.0149,
        cy: 0.1330,
    },
    RingMomentCoeffRow {
        b_over_l: 3.0,
        cx: -0.0139,
        cy: 0.1330,
    },
];

/// 按 b/l 查表15 矩形板力矩系数（返回 (Cx, Cy)）。
///
/// 精确档直取；档间线性内插为工程处理，**非原文规定**；b/l > 3.0 按末档端值
/// 外推（同属工程处理）；b/l < 0 无物理意义，返回 `None`。
#[must_use]
pub fn find_ring_moment_coeffs(b_over_l: f64) -> Option<(f64, f64)> {
    if b_over_l < 0.0 {
        return None;
    }
    if let Some(row) = RING_MOMENT_COEFF_TABLE
        .iter()
        .find(|r| (r.b_over_l - b_over_l).abs() < 1e-9)
    {
        return Some((row.cx, row.cy));
    }
    if b_over_l >= 3.0 {
        let last = RING_MOMENT_COEFF_TABLE.last()?;
        return Some((last.cx, last.cy));
    }
    let upper = RING_MOMENT_COEFF_TABLE
        .iter()
        .find(|r| r.b_over_l > b_over_l)?;
    let lower_idx = RING_MOMENT_COEFF_TABLE
        .iter()
        .position(|r| r.b_over_l == upper.b_over_l)?
        .checked_sub(1)?;
    let lower = &RING_MOMENT_COEFF_TABLE[lower_idx];
    let t = (b_over_l - lower.b_over_l) / (upper.b_over_l - lower.b_over_l);
    let cx = lower.cx + t * (upper.cx - lower.cx);
    let cy = lower.cy + t * (upper.cy - lower.cy);
    Some((cx, cy))
}

/// 矩形板力矩输入量（式(89)/(90)）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RingMomentInput {
    /// 基础环外伸宽度 b（mm，图19/图20）
    pub width_b_mm: f64,
    /// 两相邻筋板最大内侧间距 l（mm，图20）
    pub rib_spacing_l_mm: f64,
}

/// x 向单位长度弯矩（式(89)：M_x = C_x·σ_bmax·b²，N·mm/mm）
#[must_use]
pub fn ring_moment_mx(cx: f64, sigma_bmax_mpa: f64, b_mm: f64) -> f64 {
    cx * sigma_bmax_mpa * b_mm * b_mm
}

/// y 向单位长度弯矩（式(90)：M_y = C_y·σ_bmax·l²，N·mm/mm）
#[must_use]
pub fn ring_moment_my(cy: f64, sigma_bmax_mpa: f64, l_mm: f64) -> f64 {
    cy * sigma_bmax_mpa * l_mm * l_mm
}

/// 基础环板单位长度最大弯矩（式(88)：M_s = max{|M_x|, |M_y|}，N·mm/mm）
#[must_use]
pub fn ring_design_moment(m_x_n_mm_per_mm: f64, m_y_n_mm_per_mm: f64) -> f64 {
    m_x_n_mm_per_mm.abs().max(m_y_n_mm_per_mm.abs())
}

// ---------- 式(91) 地脚螺栓应力 ----------

/// 地脚螺栓应力 σ_B 双工况输入（式(91)）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AnchorBoltLoadCase {
    /// 风弯矩 M_w^{0-0}（N·mm）
    pub wind_bending_n_mm: f64,
    /// 地震弯矩 M_E^{0-0}（N·mm）
    pub seismic_bending_n_mm: f64,
    /// 偏心弯矩 M_e（N·mm）
    pub eccentric_bending_n_mm: f64,
    /// 最小质量工况竖向力 m_min·g（N）
    pub min_weight_load_n: f64,
    /// 操作工况竖向力 m_0·g − F_v^{0-0}（N；F_v 仅在最大弯矩为地震弯矩参与组合时计入）
    pub operating_weight_load_n: f64,
    /// 基础环抗弯截面系数 Z_b（mm³）
    pub section_modulus_zb_mm3: f64,
    /// 基础环受压截面积 A_b（mm²）
    pub section_area_ab_mm2: f64,
}

/// 地脚螺栓应力 σ_B（式(91)，MPa；取两工况较大值）。
///
/// σ_B = max{ (M_w + M_e)/Z_b − m_min·g/A_b,
/// (M_E + 0.25M_w + M_e)/Z_b − (m_0·g − F_v)/A_b }。
/// σ_B ≤ 0 时塔自身稳定，仍应按设置要求数量配置地脚螺栓；σ_B > 0 时按 σ_B
/// 计算地脚螺栓螺纹根径（式(92)，本模块未实现）。
#[must_use]
pub fn anchor_bolt_stress_sigma_b(case: &AnchorBoltLoadCase) -> f64 {
    let wind_case = (case.wind_bending_n_mm + case.eccentric_bending_n_mm)
        / case.section_modulus_zb_mm3
        - case.min_weight_load_n / case.section_area_ab_mm2;
    let seismic_case =
        (case.seismic_bending_n_mm + 0.25 * case.wind_bending_n_mm + case.eccentric_bending_n_mm)
            / case.section_modulus_zb_mm3
            - case.operating_weight_load_n / case.section_area_ab_mm2;
    wind_case.max(seismic_case)
}

#[cfg(test)]
mod skirt_nbt47041_tests {
    use super::*;

    #[test]
    fn notch_table_matches_tab3() {
        assert_eq!(
            find_skirt_notch(8.0).map(|b| (b.notch_width_l1_mm, b.notch_radius_r_mm)),
            Some((70.0, 35.0))
        );
        assert_eq!(
            find_skirt_notch(8.1).map(|b| (b.notch_width_l1_mm, b.notch_radius_r_mm)),
            Some((100.0, 50.0))
        );
        assert_eq!(
            find_skirt_notch(20.0).map(|b| b.notch_width_l1_mm),
            Some(120.0)
        );
        assert_eq!(
            find_skirt_notch(38.0).map(|b| (b.notch_width_l1_mm, b.notch_radius_r_mm)),
            Some((140.0, 70.0))
        );
        assert_eq!(
            find_skirt_notch(50.0).map(|b| (b.notch_width_l1_mm, b.notch_radius_r_mm)),
            Some((160.0, 80.0))
        );
    }

    #[test]
    fn vent_pipe_table_matches_tab4() {
        let a = find_vent_pipe(800.0);
        assert_eq!(a.map(|b| b.hole_dia_mm), Some(80.0));
        assert_eq!(a.map(|b| b.hole_count_min), Some(2));
        assert_eq!(a.map(|b| b.center_to_top_mm), Some(140.0));
        let b = find_vent_pipe(2400.0);
        assert_eq!(b.map(|band| band.hole_count_min), Some(4));
        // 2400 归 1400~2400 档（含上界），2400.1 落 >2400 档
        let c = find_vent_pipe(3000.0);
        assert_eq!(c.map(|band| band.hole_dia_mm), Some(100.0));
        assert_eq!(c.map(|band| band.pipe_spec), Some("φ108×4"));
        assert_eq!(c.map(|band| band.hole_count_open_ended), Some(true));
        assert_eq!(find_vent_pipe(500.0), None);
    }

    #[test]
    fn exit_hole_table_matches_tab5_without_unverified_band() {
        assert_eq!(
            find_exit_hole(100.0).map(|b| (b.hole_width_d1_mm, b.hole_height_d2_mm)),
            Some((180.0, 120.0))
        );
        assert_eq!(
            find_exit_hole(100.1).map(|b| (b.hole_width_d1_mm, b.hole_height_d2_mm)),
            Some((240.0, 180.0))
        );
        assert_eq!(
            find_exit_hole(450.0).map(|b| (b.hole_width_d1_mm, b.hole_height_d2_mm)),
            Some((600.0, 540.0))
        );
        // >450~500 档印迹待核，未录入
        assert_eq!(find_exit_hole(450.1), None);
        assert_eq!(find_exit_hole(475.0), None);
        assert_eq!(EXIT_HOLE_TABLE.len(), 8);
    }

    #[test]
    fn ring_moment_table_matches_tab15_endpoints_and_monotonic() {
        assert_eq!(RING_MOMENT_COEFF_TABLE.len(), 31);
        // 端点
        assert_eq!(find_ring_moment_coeffs(0.0), Some((-0.5000, 0.0000)));
        assert_eq!(find_ring_moment_coeffs(1.0), Some((-0.1180, 0.0972)));
        assert_eq!(find_ring_moment_coeffs(1.6), Some((-0.0485, 0.1260)));
        assert_eq!(find_ring_moment_coeffs(3.0), Some((-0.0139, 0.1330)));
        // 单调性：Cx 严格不减、Cy 不减
        let mut prev_cx = -1.0;
        let mut prev_cy = -1.0;
        for row in RING_MOMENT_COEFF_TABLE {
            assert!(row.cx >= prev_cx, "Cx 在 b/l={} 出现回退", row.b_over_l);
            assert!(row.cy >= prev_cy, "Cy 在 b/l={} 出现回退", row.b_over_l);
            prev_cx = row.cx;
            prev_cy = row.cy;
        }
    }

    #[test]
    fn ring_moment_interpolation_is_engineering_not_original() {
        // 档间内插（工程处理）：b/l=0.55 → (0.5 档 + 0.6 档)/2
        let mid = find_ring_moment_coeffs(0.55);
        assert!(mid.is_some());
        let (cx, cy) = mid.unwrap_or_default();
        assert!((cx - (-0.3190 + -0.2600) / 2.0).abs() < 1e-9);
        assert!((cy - (0.0293 + 0.0453) / 2.0).abs() < 1e-9);
        // 超范围外推取端值（工程处理）
        assert_eq!(find_ring_moment_coeffs(5.0), Some((-0.0139, 0.1330)));
        // 负值无意义
        assert_eq!(find_ring_moment_coeffs(-0.1), None);
    }

    #[test]
    fn skirt_stress_checks_match_eq_81_to_83() {
        // 式(81)/(83)：θ=15°，手算互证
        let case = SkirtSectionCase {
            bending_moment_n_mm: 1.0e8,
            vertical_load_n: 5.0e5,
            section_modulus_mm3: 1.0e7,
            section_area_mm2: 5.0e4,
            cone_half_angle_deg: 15.0,
            external_pressure_b_mpa: 100.0,
            material_strength_mpa: 200.0,
        };
        let r = check_skirt_stress_hydrotest(&case);
        let cos15 = 15.0_f64.to_radians().cos();
        let expected_stress = (1.0e8 / 1.0e7 + 5.0e5 / 5.0e4) / cos15;
        assert!((r.stress_mpa - expected_stress).abs() < 1e-9);
        let expected_allow = (100.0 * cos15 * cos15).min(0.9 * 200.0);
        assert!((r.allowable_mpa - expected_allow).abs() < 1e-9);
        // 圆筒裙座 θ=0：cos=1
        let cyl = SkirtSectionCase {
            cone_half_angle_deg: 0.0,
            ..case
        };
        let r0 = check_skirt_stress_hydrotest(&cyl);
        assert!((r0.stress_mpa - 20.0).abs() < 1e-9);
        assert!(r0.pass);
        // 式(82)：K 系数参与许用值
        let r82 = check_skirt_stress_operating(&cyl, 1.2);
        let expected82 = (1.2_f64 * 100.0).min(1.2 * 200.0);
        assert!((r82.allowable_mpa - expected82).abs() < 1e-9);
        // 不满足工况
        let heavy = SkirtSectionCase {
            bending_moment_n_mm: 1.0e10,
            ..cyl
        };
        assert!(!check_skirt_stress_hydrotest(&heavy).pass);
    }

    #[test]
    fn base_ring_geometry_and_thickness_match_eq_84_to_87() {
        // 式(84)/(85)：裕量 160~400
        assert_eq!(BASE_RING_DIAMETER_MARGIN_MM, (160.0, 400.0));
        assert!((base_ring_inner_diameter(2000.0, 200.0) - 1800.0).abs() < 1e-9);
        assert!((base_ring_outer_diameter(2000.0, 200.0) - 2200.0).abs() < 1e-9);
        // 式(86)：δ_b = 1.73·b·√(σ_bmax/[σ]_b)
        let d86 = base_ring_thickness_no_rib(100.0, 40.0, 140.0);
        assert!((d86 - 1.73 * 100.0 * (40.0 / 140.0_f64).sqrt()).abs() < 1e-9);
        // 式(87)：δ_b = √(6M_s/[σ]_b)
        let d87 = base_ring_thickness_with_rib(8000.0, 140.0);
        assert!((d87 - (6.0 * 8000.0 / 140.0_f64).sqrt()).abs() < 1e-9);
    }

    #[test]
    fn base_ring_stress_and_moments_match_eq_88_to_90() {
        // σ_bmax 取两工况较大值
        let case = BaseRingLoadCase {
            operating_bending_n_mm: 5.0e8,
            operating_vertical_load_n: 2.0e6,
            hydrotest_bending_n_mm: 3.0e8,
            hydrotest_vertical_load_n: 4.0e6,
            section_modulus_zb_mm3: 1.0e8,
            section_area_ab_mm2: 1.0e5,
        };
        let sigma = base_ring_max_compression(&case);
        let operating_term: f64 = 5.0e8 / 1.0e8 + 2.0e6 / 1.0e5;
        let hydrotest_term: f64 = 3.0e8 / 1.0e8 + 4.0e6 / 1.0e5;
        let expected = operating_term.max(hydrotest_term);
        assert!((sigma - expected).abs() < 1e-9);
        assert!((sigma - 43.0).abs() < 1e-9);
        // 式(89)/(90)/(88)
        let mx = ring_moment_mx(-0.3190, 7.0, 200.0);
        assert!((mx - -0.3190 * 7.0 * 200.0 * 200.0).abs() < 1e-9);
        let my = ring_moment_my(0.0293, 7.0, 300.0);
        assert!((my - 0.0293 * 7.0 * 300.0 * 300.0).abs() < 1e-9);
        assert!((ring_design_moment(mx, my) - mx.abs().max(my.abs())).abs() < 1e-9);
    }

    #[test]
    fn anchor_bolt_stress_matches_eq_91() {
        let case = AnchorBoltLoadCase {
            wind_bending_n_mm: 4.0e8,
            seismic_bending_n_mm: 6.0e8,
            eccentric_bending_n_mm: 1.0e7,
            min_weight_load_n: 1.0e6,
            operating_weight_load_n: 3.0e6,
            section_modulus_zb_mm3: 1.0e8,
            section_area_ab_mm2: 1.0e5,
        };
        let sigma_b = anchor_bolt_stress_sigma_b(&case);
        let wind_case: f64 = (4.0e8 + 1.0e7) / 1.0e8 - 1.0e6 / 1.0e5;
        let seismic_case: f64 = (6.0e8 + 0.25 * 4.0e8 + 1.0e7) / 1.0e8 - 3.0e6 / 1.0e5;
        assert!((sigma_b - wind_case.max(seismic_case)).abs() < 1e-9);
        assert!((sigma_b - (-5.9)).abs() < 1e-9);
        // σ_B ≤ 0：自身稳定，仍需按构造配置地脚螺栓
        let stable = AnchorBoltLoadCase {
            wind_bending_n_mm: 0.0,
            seismic_bending_n_mm: 0.0,
            eccentric_bending_n_mm: 0.0,
            ..case
        };
        assert!(anchor_bolt_stress_sigma_b(&stable) <= 0.0);
    }

    #[test]
    fn constants_match_5_2_4_and_6_2_1_and_fig8() {
        assert_eq!(SKIRT_ANCHOR_BOLT_Q235_MPA, 147.0);
        assert_eq!(SKIRT_ANCHOR_BOLT_Q345_MPA, 170.0);
        assert_eq!(SKIRT_MAX_CONE_HALF_ANGLE_DEG, 15.0);
        assert_eq!(CHECK_HOLE_DN_MM, 450.0);
        assert_eq!(CHECK_HOLE_COUNT_MIN, 1);
        assert_eq!(CHECK_HOLE_COUNT_MAX, 2);
        assert_eq!(WOOD_PAD_DIAMETER_MARGIN_MM, 25.0);
        assert_eq!(WOOD_PAD_BOLT_SPEC, "2-M6");
        assert_eq!(WOOD_PAD_MATERIAL, "松木");
    }
}
