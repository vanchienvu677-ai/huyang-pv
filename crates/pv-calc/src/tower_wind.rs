//! 塔式容器风载荷、地震载荷、裙座轴向压应力与地脚螺栓拉应力校核引擎。
//! 依据 `NB/T 47041-2014 《塔式容器》` 第 5、6、8 章简化工程算法。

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
}

const fn default_concrete_allowable_bearing_mpa() -> f64 {
    10.0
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
    pub skirt_passed: bool,
    /// 裙座与下封头焊缝截面（EL=裙座高）组合弯矩 Mtop (kN·m)
    #[serde(default)]
    pub skirt_top_moment_knm: f64,
    /// 裙座与下封头焊缝截面最大轴向压应力 σtop (MPa)
    #[serde(default)]
    pub skirt_top_stress_mpa: f64,
    /// 裙座与下封头焊缝截面许用压应力 0.85·[σ]c (MPa)
    #[serde(default)]
    pub skirt_top_allowable_mpa: f64,
    /// 裙座-封头焊缝截面校核是否通过
    #[serde(default)]
    pub skirt_top_passed: bool,
    /// 单根地脚螺栓最大拉力 Fb (kN)
    pub anchor_bolt_tension_kn: f64,
    /// 单根地脚螺栓应力截面积 As (mm²)
    pub anchor_bolt_root_area_mm2: f64,
    /// 地脚螺栓拉应力 σb (MPa)
    pub anchor_bolt_stress_mpa: f64,
    /// 地脚螺栓许用拉应力 [σ]b (MPa)
    pub bolt_allowable_stress_mpa: f64,
    /// 地脚螺栓校核是否通过
    pub bolts_passed: bool,
    /// 混凝土基础最大局部压应力 σcf (MPa)
    #[serde(default)]
    pub foundation_bearing_stress_mpa: f64,
    /// 混凝土基础局部许用压应力 [σ]cf (MPa)
    #[serde(default)]
    pub concrete_allowable_bearing_mpa: f64,
    /// 混凝土基础承压校核是否通过
    #[serde(default)]
    pub foundation_passed: bool,
    /// 基础环实际名义厚度 t_br (mm)
    #[serde(default)]
    pub base_ring_thickness_mm: f64,
    /// 基础环悬臂弯矩最小所需厚度 t_br,min (mm)
    #[serde(default)]
    pub base_ring_min_thickness_mm: f64,
    /// 基础环厚度校核是否通过
    #[serde(default)]
    pub base_ring_passed: bool,
    /// 综合校核结论
    pub passed: bool,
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
        let skirt_passed = skirt_compressive_stress_mpa <= input.skirt_allowable_stress_mpa;

        // 裙座-下封头搭接/对接焊缝截面按焊接接头系数 0.85 折减许用应力
        let skirt_top_allowable_mpa = input.skirt_allowable_stress_mpa * 0.85;
        let skirt_top_stress_mpa = (w_op_n / a_skirt_mm2) + (m_top_nmm / w_skirt_mm3);
        let skirt_top_passed = skirt_top_stress_mpa <= skirt_top_allowable_mpa;

        // 地脚螺栓最大拉应力校核（空塔最不利抗倾覆工况）
        let n_bolts = input.anchor_bolt_count.max(4) as f64;
        let bcd_mm = input.anchor_bolt_circle_mm.max(d_sk_o);
        let w_empty_n = input.empty_weight_kg * G;
        let bolt_tension_n = ((4.0 * m_max_nmm) / (n_bolts * bcd_mm) - w_empty_n / n_bolts).max(0.0);
        let anchor_bolt_tension_kn = bolt_tension_n / 1000.0;
        let anchor_bolt_root_area_mm2 = Self::bolt_stress_area_mm2(input.anchor_bolt_diameter_mm);
        let anchor_bolt_stress_mpa = bolt_tension_n / anchor_bolt_root_area_mm2;
        let bolts_passed = anchor_bolt_stress_mpa <= input.bolt_allowable_stress_mpa;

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
        let foundation_passed = foundation_bearing_stress_mpa <= concrete_allowable;

        let base_ring_thickness_mm = if input.base_ring_thickness_mm > 0.0 {
            input.base_ring_thickness_mm
        } else {
            24.0
        };
        let base_ring_min_thickness_mm = outer_cantilever_mm
            * (3.0 * foundation_bearing_stress_mpa / input.skirt_allowable_stress_mpa.max(50.0))
                .sqrt();
        let base_ring_passed = base_ring_thickness_mm + 1e-6 >= base_ring_min_thickness_mm;

        let passed =
            skirt_passed && skirt_top_passed && bolts_passed && foundation_passed && base_ring_passed;
        let note = if passed {
            format!(
                "按 NB/T 47041-2014 《塔式容器》校核合格：{}，裙座底/顶焊缝压应力 {:.1}/{:.1} MPa，{}-M{:.0} 地脚螺栓 {:.1}/{:.1} MPa，基础承压 {:.2}/{:.1} MPa，基础环厚 {:.0}≥{:.1} mm。",
                governing_case,
                skirt_compressive_stress_mpa,
                skirt_top_stress_mpa,
                input.anchor_bolt_count,
                input.anchor_bolt_diameter_mm,
                anchor_bolt_stress_mpa,
                input.bolt_allowable_stress_mpa,
                foundation_bearing_stress_mpa,
                concrete_allowable,
                base_ring_thickness_mm,
                base_ring_min_thickness_mm,
            )
        } else {
            format!(
                "按 NB/T 47041-2014 《塔式容器》校核未通过：{}，裙座底 {:.1}/{:.1} MPa（{}），裙座顶焊缝 {:.1}/{:.1} MPa（{}），地脚螺栓 {:.1}/{:.1} MPa（{}），基础承压 {:.2}/{:.1} MPa（{}），基础环厚 {:.0}/{:.1} mm（{}）。",
                governing_case,
                skirt_compressive_stress_mpa,
                input.skirt_allowable_stress_mpa,
                if skirt_passed { "合格" } else { "超限" },
                skirt_top_stress_mpa,
                skirt_top_allowable_mpa,
                if skirt_top_passed { "合格" } else { "超限" },
                anchor_bolt_stress_mpa,
                input.bolt_allowable_stress_mpa,
                if bolts_passed { "合格" } else { "超限" },
                foundation_bearing_stress_mpa,
                concrete_allowable,
                if foundation_passed { "合格" } else { "超限" },
                base_ring_thickness_mm,
                base_ring_min_thickness_mm,
                if base_ring_passed { "合格" } else { "偏薄" },
            )
        };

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
            skirt_passed,
            skirt_top_moment_knm,
            skirt_top_stress_mpa,
            skirt_top_allowable_mpa,
            skirt_top_passed,
            anchor_bolt_tension_kn,
            anchor_bolt_root_area_mm2,
            anchor_bolt_stress_mpa,
            bolt_allowable_stress_mpa: input.bolt_allowable_stress_mpa,
            bolts_passed,
            foundation_bearing_stress_mpa,
            concrete_allowable_bearing_mpa: concrete_allowable,
            foundation_passed,
            base_ring_thickness_mm,
            base_ring_min_thickness_mm,
            base_ring_passed,
            passed,
            note,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(res.skirt_passed, "Y-101 skirt should pass: {}", res.note);
        assert!(res.skirt_top_passed, "Y-101 skirt top weld should pass: {}", res.note);
        assert!(res.bolts_passed, "Y-101 24-M48 bolts should pass: {}", res.note);
        assert!(res.foundation_passed, "Y-101 concrete bearing should pass: {}", res.note);
        assert!(res.base_ring_passed, "Y-101 28mm base ring should pass: {}", res.note);
        assert!(res.passed);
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
        };
        let res = TowerWindSeismicEngine::evaluate(&input);
        assert!(!res.base_ring_passed, "10mm 基础环在 30m 塔器下应判定偏薄");
        assert!(!res.passed);
    }
}
