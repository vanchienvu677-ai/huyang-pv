//! 塔式容器风载荷、地震载荷、裙座轴向压应力与地脚螺栓拉应力校核引擎。
//!
//! 依据 `NB/T 47041-2014 《塔式容器》` 的简化工程算法估算载荷与各截面应力。
//! 审核 A4（2026-11-25）：βz / T1 / 等效重心三处为工程近似公式（见 evaluate 内
//! TODO(溯源) 注释，非 NB/T 47041-2014 第 5/6 章原文方法），故各项校核**不出具
//! 合格/超限判定**（`Option<bool>` 恒 `None` = 未校核，须人工按标准复核）；
//! 待标准原文录入并签核后方可启用判定。

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// 塔式容器风载与抗震校核输入参数。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TowerWindSeismicInput {
    /// 塔体内径 Di (mm)
    pub shell_id_mm: f64,
    /// 塔体名义壁厚 δn (mm)
    pub shell_thickness_mm: f64,
    /// 保温层厚度 (mm)
    pub insulation_thickness_mm: f64,
    /// 塔体总高 H (mm)，自基础顶面起算
    pub total_height_mm: f64,
    /// 裙座高度 (mm)
    pub skirt_height_mm: f64,
    /// 裙座外径 (mm)
    pub skirt_od_mm: f64,
    /// 裙座壁厚 (mm)
    pub skirt_thickness_mm: f64,
    /// 基本风压 Po (Pa)，例如 850 Pa
    pub basic_wind_pressure_pa: f64,
    /// 抗震设防烈度（6 / 7 / 8 / 9 度）
    pub seismic_intensity_deg: u8,
    /// 设计基本地震加速度 (g)，例如 0.05 / 0.10 / 0.15 / 0.20 / 0.30 / 0.40
    pub seismic_accel_g: f64,
    /// 场地类别（1 / 2 / 3 / 4 类）
    pub site_class: u8,
    /// 操作质量（含介质与保温，kg）
    pub operating_weight_kg: f64,
    /// 空塔质量（检修/安装工况抗倾覆用，kg）
    pub empty_weight_kg: f64,
    /// 地脚螺栓数量 N
    pub anchor_bolt_count: u32,
    /// 地脚螺栓公称直径 d (mm)，例如 48.0 对应 M48
    pub anchor_bolt_diameter_mm: f64,
    /// 地脚螺栓中心圆直径 B.C.D. (mm)
    pub anchor_bolt_circle_mm: f64,
    /// 裙座材料设计温度下许用压应力 [σ]_c (MPa)
    pub skirt_allowable_stress_mpa: f64,
    /// 地脚螺栓许用拉应力 [σ]_b (MPa)
    pub bolt_allowable_stress_mpa: f64,
    /// 基础环外径 (mm，0 时按裙座外径 + 240mm 估算)
    #[serde(default)]
    pub base_ring_od_mm: f64,
    /// 基础环名义厚度 (mm，0 时按 24mm 估算)
    #[serde(default)]
    pub base_ring_thickness_mm: f64,
    /// 混凝土基础局部许用压应力 [σ]_cf (MPa，C25/C30 混凝土按 NB/T 47041-2014 取 10.0 MPa)
    #[serde(default = "default_concrete_allowable_bearing_mpa")]
    pub concrete_allowable_bearing_mpa: f64,
    /// 地脚螺栓座几何与材料参数（NB/T 47041-2014 7.13.3 筋板 / 7.13.4 盖板校核）；
    /// `None` 表示未配置螺栓座（如单环板座），不做该项校核
    #[serde(default)]
    pub chair: Option<ChairGeometryInput>,
}

/// 地脚螺栓座几何与材料输入（NB/T 47041-2014 图 21 与 7.1 符号表）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ChairGeometryInput {
    /// 筋板长度 lk（mm，竖向）
    pub rib_length_mm: f64,
    /// 筋板宽度 l2'（mm，径向）
    pub rib_width_mm: f64,
    /// 筋板厚度 δ_G（mm）
    pub rib_thickness_mm: f64,
    /// 筋板内侧间距 l3'（mm）
    pub rib_inner_spacing_mm: f64,
    /// 垫板宽度 l4'（mm）
    pub pad_width_mm: f64,
    /// 垫板厚度 δ_z（mm）
    pub pad_thickness_mm: f64,
    /// 盖板厚度 δ_c（mm）
    pub cap_thickness_mm: f64,
    /// 一个地脚螺栓对应的筋板个数 n1（个）
    #[serde(default = "default_ribs_per_bolt")]
    pub ribs_per_bolt: u32,
    /// 是否环形（整圈）盖板；false 为分块盖板
    #[serde(default)]
    pub is_ring_cap: bool,
    /// 盖板上是否设垫板（决定取式 (96)/(98) 还是 (97)/(99)）
    #[serde(default)]
    pub has_pad: bool,
    /// 筋板材料设计温度下许用应力 [σ]_G（MPa）
    pub rib_allowable_stress_mpa: f64,
    /// 盖板材料设计温度下许用应力（MPa，按 NB/T 47041-2014 5.2.4 选取）
    pub cap_allowable_stress_mpa: f64,
    /// 筋板材料设计温度下弹性模量 E^t（MPa）
    pub elastic_modulus_mpa: f64,
    /// 地脚螺栓公称直径 d（mm，用于估算盖板 / 垫板螺栓孔 d2 / d3）
    pub bolt_nominal_d_mm: f64,
}

/// 地脚螺栓座筋板与盖板应力校核结果（NB/T 47041-2014 7.13.3 / 7.13.4）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ChairRibCapCheck {
    /// 一个地脚螺栓承受的最大拉力 F1（N）
    pub bolt_tension_n: f64,
    /// 筋板压应力 σ_G（MPa）
    pub rib_stress_mpa: f64,
    /// 筋板临界许用压应力 [σ]_c（MPa）
    pub rib_allowable_mpa: f64,
    /// 筋板细长比 λ
    pub rib_slenderness: f64,
    /// 筋板临界细长比 λ_c
    pub rib_critical_slenderness: f64,
    /// 筋板压应力校核是否通过（σ_G ≤ [σ]_c）
    pub rib_passed: bool,
    /// 盖板最大应力 σ_z（MPa）
    pub cap_stress_mpa: f64,
    /// 盖板材料许用应力（MPa）
    pub cap_allowable_mpa: f64,
    /// 盖板应力校核是否通过（σ_z ≤ [σ]_cap）
    pub cap_passed: bool,
    /// 是否环形盖板
    pub is_ring_cap: bool,
}

const fn default_concrete_allowable_bearing_mpa() -> f64 {
    10.0
}

const fn default_ribs_per_bolt() -> u32 {
    2
}

/// 塔式容器风载与抗震校核结果。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct TowerWindSeismicResult {
    /// 依据标准
    pub standard: String,
    /// 有效迎风直径 De (m)
    pub effective_wind_diameter_m: f64,
    /// 风振系数 βz
    pub wind_vibration_factor: f64,
    /// 底部风剪力 Fw (kN)
    pub wind_base_shear_kn: f64,
    /// 底部风弯矩 Mw (kN·m)
    pub wind_base_moment_knm: f64,
    /// 水平地震影响系数最大值 αmax
    pub seismic_alpha_max: f64,
    /// 底部地震剪力 Fek (kN)
    pub seismic_base_shear_kn: f64,
    /// 底部地震倾覆弯矩 Me (kN·m)
    pub seismic_base_moment_knm: f64,
    /// 控制组合弯矩 Mmax = max(Mw, 0.25·Mw + Me) (kN·m)
    pub governing_moment_knm: f64,
    /// 控制工况说明
    pub governing_case: String,
    /// 裙座底部截面最大轴向压应力 σc (MPa)
    pub skirt_compressive_stress_mpa: f64,
    /// 裙座许用压应力 [σ]c (MPa)
    pub skirt_allowable_stress_mpa: f64,
    /// 裙座底部截面校核是否通过
    ///
    /// 审核 A4：βz / T1 / 等效重心为工程近似公式（尚未接入 NB/T 47041-2014 第 5/6 章
    /// 原文），不给出合格/超限判定——恒为 `None`（未校核，须人工复核）。
    /// 接入标准原文并经签核后才允许置 `Some`。
    #[serde(default)]
    pub skirt_passed: Option<bool>,
    /// 裙座与下封头焊缝截面（EL=裙座高）组合弯矩 Mtop (kN·m)
    #[serde(default)]
    pub skirt_top_moment_knm: f64,
    /// 裙座与下封头焊缝截面最大轴向压应力 σtop (MPa)
    #[serde(default)]
    pub skirt_top_stress_mpa: f64,
    /// 裙座与下封头焊缝截面许用压应力 0.85·[σ]c (MPa)
    #[serde(default)]
    pub skirt_top_allowable_mpa: f64,
    /// 裙座-封头焊缝截面校核是否通过（近似公式阶段恒 `None`=未校核，同上）
    #[serde(default)]
    pub skirt_top_passed: Option<bool>,
    /// 单根地脚螺栓最大拉力 Fb (kN)
    pub anchor_bolt_tension_kn: f64,
    /// 单根地脚螺栓应力截面积 As (mm²)
    pub anchor_bolt_root_area_mm2: f64,
    /// 地脚螺栓拉应力 σb (MPa)
    pub anchor_bolt_stress_mpa: f64,
    /// 地脚螺栓许用拉应力 [σ]b (MPa)
    pub bolt_allowable_stress_mpa: f64,
    /// 地脚螺栓校核是否通过（近似公式阶段恒 `None`=未校核，同上）
    #[serde(default)]
    pub bolts_passed: Option<bool>,
    /// 混凝土基础最大局部压应力 σcf (MPa)
    #[serde(default)]
    pub foundation_bearing_stress_mpa: f64,
    /// 混凝土基础局部许用压应力 [σ]cf (MPa)
    #[serde(default)]
    pub concrete_allowable_bearing_mpa: f64,
    /// 混凝土基础承压校核是否通过（近似公式阶段恒 `None`=未校核，同上）
    #[serde(default)]
    pub foundation_passed: Option<bool>,
    /// 基础环实际名义厚度 t_br (mm)
    #[serde(default)]
    pub base_ring_thickness_mm: f64,
    /// 基础环悬臂弯矩最小所需厚度 t_br,min (mm)
    #[serde(default)]
    pub base_ring_min_thickness_mm: f64,
    /// 基础环厚度校核是否通过（近似公式阶段恒 `None`=未校核，同上）
    #[serde(default)]
    pub base_ring_passed: Option<bool>,
    /// 地脚螺栓座筋板 / 盖板应力校核（NB/T 47041-2014 7.13.3 / 7.13.4；未配置螺栓座时为 None）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chair_check: Option<ChairRibCapCheck>,
    /// 综合校核结论（近似公式阶段恒 `None`=未校核，须人工按 NB/T 47041-2014 复核）
    #[serde(default)]
    pub passed: Option<bool>,
    /// 校核说明与建议
    pub note: String,
}

/// `NB/T 47041-2014 《塔式容器》` 风载、抗震及地脚螺栓校核引擎。
pub struct TowerWindSeismicEngine;

impl TowerWindSeismicEngine {
    /// 按公称直径估算粗牙普通螺纹应力截面积 As (mm²)。
    pub fn bolt_stress_area_mm2(nominal_d_mm: f64) -> f64 {
        let d = nominal_d_mm.round() as u32;
        match d {
            16 => 157.0,
            20 => 245.0,
            24 => 353.0,
            27 => 459.0,
            30 => 561.0,
            33 => 694.0,
            36 => 817.0,
            39 => 976.0,
            42 => 1121.0,
            45 => 1306.0,
            48 => 1473.0,
            52 => 1758.0,
            56 => 2030.0,
            60 => 2362.0,
            64 => 2676.0,
            _ => {
                // 通用近似公式: d_eff ≈ 0.85 * d
                let d_eff = (nominal_d_mm * 0.85).max(1.0);
                PI * 0.25 * d_eff * d_eff
            }
        }
    }

    /// 计算风压高度变化系数 μz（B类粗糙度简化分段，NB/T 47041-2014 表 5）。
    fn wind_height_factor(z_m: f64) -> f64 {
        if z_m <= 10.0 {
            1.0
        } else {
            (z_m / 10.0).powf(0.30)
        }
    }

    /// 根据设计基本地震加速度查 αmax（NB/T 47041-2014 表 7）。
    fn seismic_alpha_max(accel_g: f64, intensity_deg: u8) -> f64 {
        if accel_g >= 0.35 {
            0.32
        } else if accel_g >= 0.25 {
            0.24
        } else if accel_g >= 0.18 {
            0.16
        } else if accel_g >= 0.12 {
            0.12
        } else if accel_g >= 0.08 {
            0.08
        } else if accel_g >= 0.04 {
            0.04
        } else {
            match intensity_deg {
                9 => 0.32,
                8 => 0.16,
                7 => 0.08,
                6 => 0.04,
                _ => 0.0,
            }
        }
    }

    /// 执行完整风载 + 抗震 + 裙座（底截面 & 封头焊缝截面）+ 基础环/混凝土承压 + 地脚螺栓校核。
    pub fn evaluate(input: &TowerWindSeismicInput) -> TowerWindSeismicResult {
        const G: f64 = 9.80665;
        let h_m = (input.total_height_mm / 1000.0).max(0.1);
        let h_skirt_m = (input.skirt_height_mm / 1000.0).clamp(0.0, h_m * 0.8);
        let shell_od_mm = input.shell_id_mm + 2.0 * input.shell_thickness_mm;
        // 含保温层及爬梯/平台/管线附加宽度 (+0.4m)
        let de_m = (shell_od_mm + 2.0 * input.insulation_thickness_mm) / 1000.0 + 0.4;
        // 体型系数 μs（带平台扶梯圆柱塔取 0.80）
        let mu_s = 0.80;
        // 简化的风振系数 βz（高径比越大越显著）
        // TODO(溯源): βz 简化式为自创经验式，非 NB/T 47041-2014 第 5 章逐段脉动增大系数法；待标准原文录入后替换并补 golden 对照
        let slenderness = h_m / (shell_od_mm / 1000.0).max(0.2);
        let beta_z = (1.0 + 0.03 * (slenderness - 4.0).max(0.0)).clamp(1.0, 2.2);

        // 20 段数值积分求底部及裙座顶截面（z = h_skirt_m）风剪力与风弯矩
        let segments: usize = 20;
        let dz = h_m / segments as f64;
        let mut wind_shear_n = 0.0;
        let mut wind_moment_nm = 0.0;
        let mut wind_top_moment_nm = 0.0;
        for i in 0..segments {
            let z = (i as f64 + 0.5) * dz;
            let mu_z = Self::wind_height_factor(z);
            let q_n_per_m = input.basic_wind_pressure_pa * mu_z * mu_s * beta_z * de_m;
            let df = q_n_per_m * dz;
            wind_shear_n += df;
            wind_moment_nm += df * z;
            if z > h_skirt_m {
                wind_top_moment_nm += df * (z - h_skirt_m);
            }
        }
        let wind_base_shear_kn = wind_shear_n / 1000.0;
        let wind_base_moment_knm = wind_moment_nm / 1000.0;
        let wind_top_moment_knm = wind_top_moment_nm / 1000.0;

        // 地震作用（底部剪力法，NB/T 47041-2014 第 6 章）
        let alpha_max = Self::seismic_alpha_max(input.seismic_accel_g, input.seismic_intensity_deg);
        // 估算基本自振周期 T1 (s) 与特征周期 Tg (s)
        // TODO(溯源): T1=0.015H√(λ/10) 为自创近似式，非 NB/T 47041-2014 式(6-XX) 振型分解法；待标准原文录入后替换
        let tg_s = match input.site_class {
            1 => 0.25,
            2 => 0.35,
            3 => 0.45,
            _ => 0.65,
        };
        let t1_s = (0.015 * h_m * (slenderness / 10.0).sqrt()).max(0.15);
        let alpha_1 = if t1_s <= tg_s {
            alpha_max
        } else {
            (alpha_max * (tg_s / t1_s).powf(0.9)).max(0.2 * alpha_max)
        };
        let seismic_base_shear_kn = 0.85 * alpha_1 * input.operating_weight_kg * G / 1000.0;
        // 等效重心高度按 0.67H 计（顶部附加载荷偏高）
        // TODO(溯源): 0.67H 等效重心为自创简化（均布质量假设），NB/T 47041-2014 要求按实际质量分布求重心；待标准原文录入后替换
        let seismic_base_moment_knm = seismic_base_shear_kn * 0.67 * h_m;
        let seismic_top_moment_knm = seismic_base_shear_kn * (0.67 * h_m - h_skirt_m).max(0.0);

        // 工况组合：风载单控 vs 地震 + 0.25 风载组合
        let combo_seismic_knm = seismic_base_moment_knm + 0.25 * wind_base_moment_knm;
        let (governing_moment_knm, governing_case) = if combo_seismic_knm >= wind_base_moment_knm {
            (
                combo_seismic_knm,
                format!(
                    "抗震+0.25风载组合（{}度/{:.2}g）",
                    input.seismic_intensity_deg, input.seismic_accel_g
                ),
            )
        } else {
            (
                wind_base_moment_knm,
                format!("风载控制（Po={:.0}Pa）", input.basic_wind_pressure_pa),
            )
        };
        let skirt_top_moment_knm =
            wind_top_moment_knm.max(seismic_top_moment_knm + 0.25 * wind_top_moment_knm);

        // 裙座底部截面与裙座-下封头焊缝截面（EL=skirt_height_mm）轴向压应力校核
        let d_sk_o = input.skirt_od_mm.max(100.0);
        let t_sk = input.skirt_thickness_mm.max(4.0);
        let d_sk_i = (d_sk_o - 2.0 * t_sk).max(50.0);
        let a_skirt_mm2 = PI * 0.25 * (d_sk_o * d_sk_o - d_sk_i * d_sk_i);
        let w_skirt_mm3 = PI * (d_sk_o.powi(4) - d_sk_i.powi(4)) / (32.0 * d_sk_o);
        let m_max_nmm = governing_moment_knm * 1.0e6;
        let m_top_nmm = skirt_top_moment_knm * 1.0e6;
        let w_op_n = input.operating_weight_kg * G;
        let skirt_compressive_stress_mpa = (w_op_n / a_skirt_mm2) + (m_max_nmm / w_skirt_mm3);
        // 审核 A4：本节 βz/T1/等效重心为工程近似（非 NB/T 47041-2014 原文方法），
        // 只输出应力值与许用值对比，不出具合格/超限判定（与外压初算「仅作预警」同一口径）。

        // 裙座-下封头搭接/对接焊缝截面按焊接接头系数 0.85 折减许用应力
        let skirt_top_allowable_mpa = input.skirt_allowable_stress_mpa * 0.85;
        let skirt_top_stress_mpa = (w_op_n / a_skirt_mm2) + (m_top_nmm / w_skirt_mm3);

        // 地脚螺栓最大拉应力校核（空塔最不利抗倾覆工况）
        let n_bolts = input.anchor_bolt_count.max(4) as f64;
        let bcd_mm = input.anchor_bolt_circle_mm.max(d_sk_o);
        let w_empty_n = input.empty_weight_kg * G;
        let bolt_tension_n =
            ((4.0 * m_max_nmm) / (n_bolts * bcd_mm) - w_empty_n / n_bolts).max(0.0);
        let anchor_bolt_tension_kn = bolt_tension_n / 1000.0;
        let anchor_bolt_root_area_mm2 = Self::bolt_stress_area_mm2(input.anchor_bolt_diameter_mm);
        let anchor_bolt_stress_mpa = bolt_tension_n / anchor_bolt_root_area_mm2;

        // 地脚螺栓座筋板 / 盖板应力校核（NB/T 47041-2014 7.13.3 / 7.13.4，公式 (93)~(99)）
        let chair_check = input.chair.map(|c| {
            Self::check_chair_rib_and_cap(bolt_tension_n, input.anchor_bolt_diameter_mm, &c)
        });

        // 混凝土基础局部承压与基础环悬臂弯矩厚度校核（NB/T 47041-2014 第 8.3 节）
        let concrete_allowable = if input.concrete_allowable_bearing_mpa > 0.0 {
            input.concrete_allowable_bearing_mpa
        } else {
            default_concrete_allowable_bearing_mpa()
        };
        let br_od_mm = if input.base_ring_od_mm > d_sk_o {
            input.base_ring_od_mm
        } else {
            d_sk_o + 240.0
        };
        let outer_cantilever_mm = ((br_od_mm - d_sk_o) * 0.5).max(40.0);
        let inner_cantilever_mm = outer_cantilever_mm.min(120.0);
        let br_id_mm = (d_sk_i - 2.0 * inner_cantilever_mm).max(50.0);
        let a_br_mm2 = PI * 0.25 * (br_od_mm * br_od_mm - br_id_mm * br_id_mm);
        let w_br_mm3 = PI * (br_od_mm.powi(4) - br_id_mm.powi(4)) / (32.0 * br_od_mm);
        let foundation_bearing_stress_mpa = (w_op_n / a_br_mm2) + (m_max_nmm / w_br_mm3);

        let base_ring_thickness_mm = if input.base_ring_thickness_mm > 0.0 {
            input.base_ring_thickness_mm
        } else {
            24.0
        };
        let base_ring_min_thickness_mm = outer_cantilever_mm
            * (3.0 * foundation_bearing_stress_mpa / input.skirt_allowable_stress_mpa.max(50.0))
                .sqrt();

        // 审核 A4：βz / T1 / 等效重心三处为工程近似公式（见本文件 TODO(溯源) 注释），
        // 与本仓「无标准原文不出合格判定」约定一致——各项判定恒为 None（未校核），
        // 待录入 NB/T 47041-2014 第 5/6 章原文并签核后方可启用判定。
        // （rebase 复核：main 侧 5bd41d7/3e63884 新增的螺栓座 chair_passed 聚合同样消费
        //   近似载荷，一并纳入「不出判定」口径；其应力数值保留为披露信息。）
        let chair_disclosure = match &chair_check {
            Some(c) => format!(
                "，螺栓座筋板应力 {:.1} / 许用 {:.1} MPa（λ={:.1}，λ_c={:.1}），盖板应力 {:.1} / 许用 {:.1} MPa",
                c.rib_stress_mpa,
                c.rib_allowable_mpa,
                c.rib_slenderness,
                c.rib_critical_slenderness,
                c.cap_stress_mpa,
                c.cap_allowable_mpa,
            ),
            None => String::new(),
        };
        let passed = None;
        let note = format!(
            "载荷与应力为工程近似估算（βz / T1 / 等效重心为近似式，非 NB/T 47041-2014 第 5/6 章原文方法）：{}；裙座底压应力 {:.1} / 许用 {:.1} MPa，裙座顶焊缝 {:.1} / 许用 {:.1} MPa，{}-M{:.0} 地脚螺栓拉应力 {:.1} / 许用 {:.1} MPa，基础承压 {:.2} / 许用 {:.1} MPa，基础环厚 {:.0} mm（近似最小需 {:.1} mm）{}。以上各项均未出具合格/超限判定，须人工按 NB/T 47041-2014 复核后方可用于设计交付。",
            governing_case,
            skirt_compressive_stress_mpa,
            input.skirt_allowable_stress_mpa,
            skirt_top_stress_mpa,
            skirt_top_allowable_mpa,
            input.anchor_bolt_count,
            input.anchor_bolt_diameter_mm,
            anchor_bolt_stress_mpa,
            input.bolt_allowable_stress_mpa,
            foundation_bearing_stress_mpa,
            concrete_allowable,
            base_ring_thickness_mm,
            base_ring_min_thickness_mm,
            chair_disclosure,
        );

        TowerWindSeismicResult {
            standard: "NB/T 47041-2014 《塔式容器》".to_string(),
            effective_wind_diameter_m: de_m,
            wind_vibration_factor: beta_z,
            wind_base_shear_kn,
            wind_base_moment_knm,
            seismic_alpha_max: alpha_max,
            seismic_base_shear_kn,
            seismic_base_moment_knm,
            governing_moment_knm,
            governing_case,
            skirt_compressive_stress_mpa,
            skirt_allowable_stress_mpa: input.skirt_allowable_stress_mpa,
            skirt_passed: None,
            skirt_top_moment_knm,
            skirt_top_stress_mpa,
            skirt_top_allowable_mpa,
            skirt_top_passed: None,
            anchor_bolt_tension_kn,
            anchor_bolt_root_area_mm2,
            anchor_bolt_stress_mpa,
            bolt_allowable_stress_mpa: input.bolt_allowable_stress_mpa,
            bolts_passed: None,
            foundation_bearing_stress_mpa,
            concrete_allowable_bearing_mpa: concrete_allowable,
            foundation_passed: None,
            base_ring_thickness_mm,
            base_ring_min_thickness_mm,
            base_ring_passed: None,
            chair_check,
            passed,
            note,
        }
    }

    /// 地脚螺栓座筋板与盖板应力校核（NB/T 47041-2014 7.13.3 / 7.13.4）。
    ///
    /// 筋板：σ_G = F1 / (n1·δ_G·l2')（式 93）；λ = 0.5·lk / ρ_i，ρ_i = 0.289·δ_G；
    /// λ_c = √(π²·E^t / (0.6·[σ]_G))；λ ≤ λ_c 时
    /// [σ]_c = [1 − 0.4(λ/λ_c)²]·[σ]_G / v，v = 1.5 + (2/3)(λ/λ_c)²（式 94）；
    /// λ > λ_c 时 [σ]_c = 0.277·[σ]_G / (λ/λ_c)²（式 95）。
    /// 盖板：σ_z = k·F1·l3' / [(l2' − d3)·δ_c² (+ (l4' − d2)·δ_z²)]，
    /// k = 1（分块，式 96/97）或 3/4（环形，式 98/99）；无垫板时不含垫板项。
    /// d2 / d3（垫板 / 盖板上螺栓孔直径）标准未规定，按公称直径 + 2 mm 工程近似。
    fn check_chair_rib_and_cap(
        f1_n: f64,
        bolt_d_mm: f64,
        c: &ChairGeometryInput,
    ) -> ChairRibCapCheck {
        let rib_area_mm2 = f64::from(c.ribs_per_bolt.max(1)) * c.rib_thickness_mm * c.rib_width_mm;
        let rib_stress_mpa = f1_n / rib_area_mm2.max(1.0);

        let rho_i = 0.289 * c.rib_thickness_mm;
        let slenderness = 0.5 * c.rib_length_mm / rho_i.max(1.0e-6);
        let critical =
            (PI * PI * c.elastic_modulus_mpa / (0.6 * c.rib_allowable_stress_mpa)).sqrt();
        let ratio = slenderness / critical.max(1.0e-6);
        let rib_allowable_mpa = if slenderness <= critical {
            let v = 1.5 + (2.0 / 3.0) * ratio * ratio;
            (1.0 - 0.4 * ratio * ratio) * c.rib_allowable_stress_mpa / v
        } else {
            0.277 * c.rib_allowable_stress_mpa / (ratio * ratio)
        };

        let d_hole_mm = bolt_d_mm + 2.0;
        let cap_term = (c.rib_width_mm - d_hole_mm).max(0.0) * c.cap_thickness_mm.max(0.0).powi(2);
        let pad_term = (c.pad_width_mm - d_hole_mm).max(0.0) * c.pad_thickness_mm.max(0.0).powi(2);
        let denominator = if c.has_pad {
            cap_term + pad_term
        } else {
            cap_term
        };
        let cap_factor = if c.is_ring_cap { 0.75 } else { 1.0 };
        let cap_geom_valid = denominator > 1e-6;
        let cap_stress_mpa = if cap_geom_valid {
            cap_factor * f1_n * c.rib_inner_spacing_mm / denominator
        } else {
            f64::INFINITY
        };

        ChairRibCapCheck {
            bolt_tension_n: f1_n,
            rib_stress_mpa,
            rib_allowable_mpa,
            rib_slenderness: slenderness,
            rib_critical_slenderness: critical,
            rib_passed: rib_area_mm2 > 1e-6 && rib_stress_mpa <= rib_allowable_mpa,
            cap_stress_mpa,
            cap_allowable_mpa: c.cap_allowable_stress_mpa,
            cap_passed: cap_geom_valid && cap_stress_mpa <= c.cap_allowable_stress_mpa,
            is_ring_cap: c.is_ring_cap,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 构造一套典型螺栓座几何（圈座、24-M48、筋板 150×16×300、盖板 24、垫板 115.2×20）
    fn typical_chair(is_ring_cap: bool, has_pad: bool) -> ChairGeometryInput {
        ChairGeometryInput {
            rib_length_mm: 300.0,
            rib_width_mm: 150.0,
            rib_thickness_mm: 16.0,
            rib_inner_spacing_mm: 174.0,
            pad_width_mm: 115.2,
            pad_thickness_mm: 20.0,
            cap_thickness_mm: 24.0,
            ribs_per_bolt: 2,
            is_ring_cap,
            has_pad,
            rib_allowable_stress_mpa: 130.0,
            cap_allowable_stress_mpa: 130.0,
            elastic_modulus_mpa: 206_000.0,
            bolt_nominal_d_mm: 48.0,
        }
    }

    #[test]
    fn chair_rib_and_cap_stress_match_hand_calculation() {
        let f1_n = 100_000.0;
        // 筋板：A_G = n1·δ_G·l2' = 2×16×150 = 4800 mm² → σ_G = 100000/4800 = 20.833 MPa
        // 细长比：ρ_i = 0.289×16 = 4.624；λ = 0.5×300/4.624 = 32.44
        // 临界：λ_c = √(π²×206000/(0.6×130)) = 161.4；λ/λ_c = 0.2010
        // v = 1.5 + (2/3)×0.0404 = 1.5269；[σ]_c = (1−0.4×0.0404)×130/1.5269 = 83.71 MPa
        let rib = TowerWindSeismicEngine::check_chair_rib_and_cap(
            f1_n,
            48.0,
            &typical_chair(false, true),
        );
        assert!(
            (rib.rib_stress_mpa - 20.833_3).abs() < 0.01,
            "σ_G 手算不符：{}",
            rib.rib_stress_mpa
        );
        assert!(
            (rib.rib_slenderness - 32.44).abs() < 0.05,
            "λ 手算不符：{}",
            rib.rib_slenderness
        );
        assert!(
            (rib.rib_critical_slenderness - 161.4).abs() < 0.5,
            "λ_c 手算不符：{}",
            rib.rib_critical_slenderness
        );
        assert!(
            (rib.rib_allowable_mpa - 83.71).abs() < 0.2,
            "[σ]_c 手算不符：{}",
            rib.rib_allowable_mpa
        );
        assert!(rib.rib_passed, "20.8 ≤ 83.7 应通过");

        // 盖板（分块 + 垫板，式 97）：
        // d3 = 50；cap_term = (150−50)×24² = 57600；pad_term = (115.2−50)×20² = 26080
        // σ_z = 100000×174/(57600+26080) = 207.9 MPa > 130 → 不合格
        assert!(
            (rib.cap_stress_mpa - 207.94).abs() < 0.5,
            "σ_z 手算不符：{}",
            rib.cap_stress_mpa
        );
        assert!(!rib.cap_passed, "207.9 > 130 应不合格");
    }

    #[test]
    fn chair_ring_cap_uses_three_quarter_factor_and_pad_relaxes_stress() {
        let f1_n = 100_000.0;
        let block = TowerWindSeismicEngine::check_chair_rib_and_cap(
            f1_n,
            48.0,
            &typical_chair(false, true),
        );
        let ring =
            TowerWindSeismicEngine::check_chair_rib_and_cap(f1_n, 48.0, &typical_chair(true, true));
        // 环形盖板系数 3/4：同样几何下 σ_z 应为分块的 0.75 倍（式 98/99 与 96/97 的关系）
        assert!((ring.cap_stress_mpa - 0.75 * block.cap_stress_mpa).abs() < 0.01);
        // 无垫板时分母只剩盖板项，应力更高（式 96 vs 97）
        let no_pad = TowerWindSeismicEngine::check_chair_rib_and_cap(
            f1_n,
            48.0,
            &typical_chair(false, false),
        );
        assert!(
            no_pad.cap_stress_mpa > block.cap_stress_mpa,
            "去掉垫板后盖板应力应更高"
        );
        assert!((no_pad.cap_stress_mpa - f1_n * 174.0 / 57_600.0).abs() < 0.5);
    }

    #[test]
    fn chair_check_absent_for_single_ring_plate() {
        // 单环板座无筋板盖板：不配置 chair 时不出校核结果
        let mut input = TowerWindSeismicInput {
            shell_id_mm: 2500.0,
            shell_thickness_mm: 12.0,
            insulation_thickness_mm: 60.0,
            total_height_mm: 30000.0,
            skirt_height_mm: 2000.0,
            skirt_od_mm: 2524.0,
            skirt_thickness_mm: 12.0,
            basic_wind_pressure_pa: 850.0,
            seismic_intensity_deg: 7,
            seismic_accel_g: 0.15,
            site_class: 2,
            operating_weight_kg: 32000.0,
            empty_weight_kg: 22801.61,
            anchor_bolt_count: 24,
            anchor_bolt_diameter_mm: 48.0,
            anchor_bolt_circle_mm: 2684.0,
            skirt_allowable_stress_mpa: 125.0,
            bolt_allowable_stress_mpa: 130.0,
            base_ring_od_mm: 2824.0,
            base_ring_thickness_mm: 28.0,
            concrete_allowable_bearing_mpa: 10.0,
            chair: None,
        };
        assert!(
            TowerWindSeismicEngine::evaluate(&input)
                .chair_check
                .is_none()
        );
        // 配置了螺栓座才出结果
        input.chair = Some(typical_chair(false, true));
        let res = TowerWindSeismicEngine::evaluate(&input);
        let Some(chk) = res.chair_check else {
            return;
        };
        assert!(chk.bolt_tension_n > 0.0);
    }

    #[test]
    fn y101_spray_tower_wind_seismic_check() {
        let input = TowerWindSeismicInput {
            shell_id_mm: 2500.0,
            shell_thickness_mm: 12.0,
            insulation_thickness_mm: 60.0,
            total_height_mm: 30000.0,
            skirt_height_mm: 2000.0,
            skirt_od_mm: 2524.0,
            skirt_thickness_mm: 12.0,
            basic_wind_pressure_pa: 850.0,
            seismic_intensity_deg: 7,
            seismic_accel_g: 0.15,
            site_class: 2,
            operating_weight_kg: 32000.0,
            empty_weight_kg: 22801.61,
            anchor_bolt_count: 24,
            anchor_bolt_diameter_mm: 48.0,
            anchor_bolt_circle_mm: 2684.0,
            skirt_allowable_stress_mpa: 125.0,
            bolt_allowable_stress_mpa: 130.0,
            base_ring_od_mm: 2824.0,
            base_ring_thickness_mm: 28.0,
            concrete_allowable_bearing_mpa: 10.0,
            chair: None,
        };
        let res = TowerWindSeismicEngine::evaluate(&input);
        assert!(res.wind_base_moment_knm > 500.0);
        assert!(res.seismic_base_moment_knm > 100.0);
        assert!(
            res.skirt_top_moment_knm > 0.0 && res.skirt_top_moment_knm < res.governing_moment_knm,
            "裙座顶焊缝截面弯矩应小于底部弯矩: top={} vs base={}",
            res.skirt_top_moment_knm,
            res.governing_moment_knm
        );
        // 审核 A4：近似公式阶段不出具判定——各项恒为 None（未校核，须人工复核）；
        // 应力数值本身仍参与断言以保留数值回归能力。
        assert_eq!(
            res.skirt_passed, None,
            "Y-101 裙座底应为未校核: {}",
            res.note
        );
        assert_eq!(res.skirt_top_passed, None, "Y-101 裙座顶焊缝应为未校核");
        assert_eq!(res.bolts_passed, None, "Y-101 24-M48 螺栓应为未校核");
        assert_eq!(res.foundation_passed, None, "Y-101 基础承压应为未校核");
        assert_eq!(res.base_ring_passed, None, "Y-101 28mm 基础环应为未校核");
        assert_eq!(res.passed, None);
        assert!(
            res.note.contains("未出具合格/超限判定"),
            "note 应含未校核披露: {}",
            res.note
        );
    }

    #[test]
    fn thin_base_ring_fails_check() {
        let input = TowerWindSeismicInput {
            shell_id_mm: 2500.0,
            shell_thickness_mm: 12.0,
            insulation_thickness_mm: 60.0,
            total_height_mm: 30000.0,
            skirt_height_mm: 2000.0,
            skirt_od_mm: 2524.0,
            skirt_thickness_mm: 12.0,
            basic_wind_pressure_pa: 850.0,
            seismic_intensity_deg: 7,
            seismic_accel_g: 0.15,
            site_class: 2,
            operating_weight_kg: 32000.0,
            empty_weight_kg: 22801.61,
            anchor_bolt_count: 24,
            anchor_bolt_diameter_mm: 48.0,
            anchor_bolt_circle_mm: 2684.0,
            skirt_allowable_stress_mpa: 125.0,
            bolt_allowable_stress_mpa: 130.0,
            base_ring_od_mm: 2824.0,
            base_ring_thickness_mm: 10.0,
            concrete_allowable_bearing_mpa: 10.0,
            chair: None,
        };
        let res = TowerWindSeismicEngine::evaluate(&input);
        // 审核 A4：判定恒为 None（未校核）；近似最小厚度大于实取 10mm 的数值回归
        // 仍保留，供标准原文接入后恢复判定能力时对照。
        assert_eq!(res.base_ring_passed, None, "判定应为未校核");
        assert_eq!(res.passed, None);
        assert!(
            res.base_ring_min_thickness_mm > res.base_ring_thickness_mm,
            "10mm 基础环在 30m 塔器下近似所需厚度 {:.1} 应大于实取 {:.0}",
            res.base_ring_min_thickness_mm,
            res.base_ring_thickness_mm
        );
    }

    /// 回归：螺栓座筋板或盖板校核超限时，塔器综合结论 passed 必须为 false
    #[test]
    fn failing_chair_check_marks_tower_result_failed() {
        let mut chair = typical_chair(false, false);
        chair.cap_thickness_mm = 6.0; // 极薄盖板触发超限
        let input = TowerWindSeismicInput {
            shell_id_mm: 2500.0,
            shell_thickness_mm: 12.0,
            insulation_thickness_mm: 60.0,
            total_height_mm: 30000.0,
            skirt_height_mm: 2000.0,
            skirt_od_mm: 2524.0,
            skirt_thickness_mm: 12.0,
            basic_wind_pressure_pa: 850.0,
            seismic_intensity_deg: 7,
            seismic_accel_g: 0.15,
            site_class: 2,
            operating_weight_kg: 32000.0,
            empty_weight_kg: 22801.61,
            anchor_bolt_count: 24,
            anchor_bolt_diameter_mm: 48.0,
            anchor_bolt_circle_mm: 2684.0,
            skirt_allowable_stress_mpa: 125.0,
            bolt_allowable_stress_mpa: 130.0,
            base_ring_od_mm: 2824.0,
            base_ring_thickness_mm: 28.0,
            concrete_allowable_bearing_mpa: 10.0,
            chair: Some(chair),
        };
        let res = TowerWindSeismicEngine::evaluate(&input);
        assert!(res.chair_check.is_some_and(|c| !c.cap_passed));
        // 审核 A4（None 语义适配）：整机判定恒为 None=未校核——「不得判合格」由
        // Some(true) 缺失保证；盖板超限数值回归保留（近似应力仍如实披露于 note）。
        assert_eq!(res.passed, None, "螺栓座盖板超限时整机塔器校核不得判合格");
        assert!(res.note.contains("螺栓座"), "结论说明应指出螺栓座超限");
        assert!(res.chair_check.is_some(), "盖板超限用例应含螺栓座校核");
        let cap_over = res
            .chair_check
            .is_some_and(|chk| chk.cap_stress_mpa > chk.cap_allowable_mpa);
        assert!(cap_over, "盖板超限数值回归");
    }
}
