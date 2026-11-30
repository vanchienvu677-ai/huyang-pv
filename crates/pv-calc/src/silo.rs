//! 工业散料筒仓（Silo）Janssen 侧压力、仓壁厚度与锥斗容积计算引擎
//!
//! 依据经典 Janssen 深仓公式（与 GB 50077 / EN 1991-4 一致）：
//! `p_h(z) = (γ · R_h / μ) · (1 - exp(-μ · k · z / R_h))`
//! 其中水力半径 `R_h = D / 4`，`γ = ρ · g` 为散料重度（kN/m³），`μ` 为仓壁摩擦系数，`k` 为侧压力系数。

use crate::compliance::StrengthEstimator;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// 工业料仓设计输入参数
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SiloDesignInput {
    /// 筒仓内径 D（mm）
    pub diameter_mm: f64,
    /// 直筒仓壁高 H_cyl（mm）
    pub cylinder_height_mm: f64,
    /// 卸料锥斗垂直高 H_hopper（mm）
    pub hopper_height_mm: f64,
    /// 卸料口内径 d_out（mm）
    pub outlet_diameter_mm: f64,
    /// 散料堆积密度 ρ（kg/m³，如聚丙烯颗粒 550、水泥 1450、石英砂 1600）
    pub bulk_density_kg_m3: f64,
    /// 散料与仓壁摩擦系数 μ（如 0.35）
    pub wall_friction_mu: f64,
    /// 侧压力系数 k（常用 0.40~0.55）
    pub lateral_pressure_ratio_k: f64,
    /// 仓壁钢材许用应力 `[σ]`（MPa）
    pub allowable_stress_mpa: f64,
    /// 腐蚀/磨损裕量（mm）
    pub wear_allowance_mm: f64,
}

impl Default for SiloDesignInput {
    fn default() -> Self {
        Self {
            diameter_mm: 5000.0,
            cylinder_height_mm: 9000.0,
            hopper_height_mm: 3600.0,
            outlet_diameter_mm: 500.0,
            bulk_density_kg_m3: 850.0,
            wall_friction_mu: 0.38,
            lateral_pressure_ratio_k: 0.45,
            allowable_stress_mpa: 145.0,
            wear_allowance_mm: 2.0,
        }
    }
}

/// 料仓工程计算结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SiloCalcResult {
    /// 总有效容积（圆筒 + 锥斗，m³）
    pub total_volume_m3: f64,
    /// 最大满料散料总重（kg）
    pub max_stored_mass_kg: f64,
    /// 筒仓底部 Janssen 最大水平侧压力 `p_h_max`（kPa）
    pub max_horizontal_pressure_kpa: f64,
    /// 筒仓底部竖向压力 `p_v_max`（kPa）
    pub max_vertical_pressure_kpa: f64,
    /// 推荐仓壁名义厚度（mm）
    pub recommended_shell_thickness_mm: f64,
    /// 卸料锥斗半顶角（度，越陡越防架桥）
    pub hopper_half_angle_deg: f64,
}

/// 工业料仓计算引擎
pub struct SiloEngine;

impl SiloEngine {
    /// 执行 Janssen 侧压力、容积、物料重与仓壁厚初算
    #[must_use]
    pub fn calculate(input: &SiloDesignInput) -> SiloCalcResult {
        let d_m = (input.diameter_mm / 1000.0).max(0.5);
        let h_cyl_m = (input.cylinder_height_mm / 1000.0).max(0.5);
        let h_hop_m = (input.hopper_height_mm / 1000.0).max(0.2);
        let d_out_m = (input.outlet_diameter_mm / 1000.0).clamp(0.1, d_m * 0.8);

        let r1 = d_m * 0.5;
        let r2 = d_out_m * 0.5;
        let vol_cyl = PI * r1 * r1 * h_cyl_m;
        let vol_hop = (PI * h_hop_m / 3.0) * (r1 * r1 + r1 * r2 + r2 * r2);
        let total_volume_m3 = vol_cyl + vol_hop;
        let max_stored_mass_kg = total_volume_m3 * input.bulk_density_kg_m3.max(100.0);

        // Janssen 深仓侧压力公式（kPa）
        let gamma_kn_m3 = input.bulk_density_kg_m3.max(100.0) * 9.806_65 / 1000.0;
        let r_h = d_m * 0.25;
        let mu = input.wall_friction_mu.clamp(0.1, 0.9);
        let k = input.lateral_pressure_ratio_k.clamp(0.2, 0.9);

        let p_h_max_kpa = (gamma_kn_m3 * r_h / mu) * (1.0 - (-mu * k * h_cyl_m / r_h).exp());
        let p_v_max_kpa = p_h_max_kpa / k;

        // 仓壁环向拉力壁厚初算（MPa）
        let p_h_mpa = p_h_max_kpa / 1000.0;
        let calc_thk =
            (p_h_mpa * input.diameter_mm) / (2.0 * input.allowable_stress_mpa.max(60.0) * 0.85);
        let recommended_shell_thickness_mm = StrengthEstimator::round_up_plate_thickness(
            (calc_thk + input.wear_allowance_mm.max(0.0)).max(6.0),
        );

        let hopper_half_angle_deg = ((r1 - r2) / h_hop_m).atan().to_degrees();

        SiloCalcResult {
            total_volume_m3,
            max_stored_mass_kg,
            max_horizontal_pressure_kpa: p_h_max_kpa,
            max_vertical_pressure_kpa: p_v_max_kpa,
            recommended_shell_thickness_mm,
            hopper_half_angle_deg,
        }
    }

    /// 执行高惠 5 分部全量料仓计算（分层物料质量 + 仓顶/筒体/料斗/裙座强度 + 水平地震力 + 可视化公式计算书）
    #[must_use]
    pub fn calculate_detailed(input: &SiloDetailedInput) -> SiloDetailedResult {
        let base = Self::calculate(&input.base);
        let rho_steel = input.steel_density_kg_m3.clamp(2500.0, 9000.0);
        let d_m = (input.base.diameter_mm / 1000.0).max(0.5);
        let d_out_m = (input.base.outlet_diameter_mm / 1000.0).clamp(0.1, d_m * 0.8);
        let h_cyl_m = (input.base.cylinder_height_mm / 1000.0).max(0.5);
        let h_hop_m = (input.base.hopper_height_mm / 1000.0).max(0.2);
        let bulk_rho = input.base.bulk_density_kg_m3.max(100.0);

        // 1. 料斗分层质量计算（对标高惠 CalculateView 第 1~N 层）
        let layers = input.hopper_layers.clamp(2, 12);
        let layer_h = h_hop_m / f64::from(layers);
        let r_top = d_m * 0.5;
        let r_bot = d_out_m * 0.5;
        let t_hop_m = (input.hopper_thickness_mm / 1000.0).max(0.003);
        let mut hopper_layer_steps = Vec::with_capacity(layers as usize);
        let mut hopper_shell_mass_kg = 0.0_f64;
        let mut hopper_material_mass_kg = 0.0_f64;

        for i in 0..layers {
            let f0 = f64::from(i) / f64::from(layers);
            let f1 = f64::from(i + 1) / f64::from(layers);
            let ra = r_bot + (r_top - r_bot) * f0;
            let rb = r_bot + (r_top - r_bot) * f1;
            let slant = ((rb - ra).powi(2) + layer_h * layer_h).sqrt();
            let shell_area = PI * (ra + rb) * slant;
            let m_z = shell_area * t_hop_m * rho_steel;
            let mat_vol = (PI * layer_h / 3.0) * (ra * ra + ra * rb + rb * rb);
            let m_4z = mat_vol * bulk_rho;
            let m_kz = m_z + m_4z;
            hopper_shell_mass_kg += m_z;
            hopper_material_mass_kg += m_4z;
            hopper_layer_steps.push(FormulaStep {
                title: format!("第 {} 层料斗质量", i + 1),
                symbol_lhs: format!("m_kz.{}", i + 1),
                symbol_rhs: format!("m_z.{} + m_4z.{}", i + 1, i + 1),
                substituted_rhs: format!("{m_z:.3} kg + {m_4z:.2} kg"),
                result_value: m_kz,
                unit: "kg".to_string(),
                status_ok: None,
            });
        }
        let hopper_total_mass_kg = hopper_shell_mass_kg + hopper_material_mass_kg;
        hopper_layer_steps.push(FormulaStep {
            title: "料斗总质量（含物料）".to_string(),
            symbol_lhs: "m_kz".to_string(),
            symbol_rhs: "sum(m_kz.i)".to_string(),
            substituted_rhs: format!(
                "{hopper_shell_mass_kg:.2} kg + {hopper_material_mass_kg:.2} kg"
            ),
            result_value: hopper_total_mass_kg,
            unit: "kg".to_string(),
            status_ok: None,
        });

        // 2. 仓顶质量 m_kd、筒体质量 m_t、裙座质量 m_q
        let roof_slope_rad = input.roof_angle_deg.clamp(5.0, 45.0).to_radians();
        let roof_slant = r_top / roof_slope_rad.cos();
        let roof_area = PI * r_top * roof_slant;
        let roof_plate_mass = roof_area * (input.roof_thickness_mm / 1000.0).max(0.003) * rho_steel;
        let roof_rib_mass = f64::from(input.roof_rib_count) * roof_slant * 0.0012 * rho_steel;
        let roof_total_mass_kg =
            roof_plate_mass + roof_rib_mass + input.roof_extra_mass_kg.max(0.0);

        let shell_mass_kg =
            PI * d_m * h_cyl_m * (input.shell_thickness_mm / 1000.0).max(0.004) * rho_steel;
        let skirt_h_m = (input.skirt_height_mm / 1000.0).max(0.5);
        let skirt_shell_mass =
            PI * d_m * skirt_h_m * (input.skirt_thickness_mm / 1000.0).max(0.006) * rho_steel;
        let base_ring_geom_ok = input.skirt_base_od_mm > input.skirt_base_id_mm + 1.0;
        let base_ring_area = PI
            * 0.25
            * ((input.skirt_base_od_mm / 1000.0).powi(2)
                - (input.skirt_base_id_mm / 1000.0).powi(2))
            .max(0.0);
        let base_ring_mass =
            base_ring_area * (input.skirt_base_thk_mm / 1000.0).max(0.01) * rho_steel;
        let skirt_mass_kg = skirt_shell_mass + base_ring_mass;

        let silo_body_mass_kg =
            roof_total_mass_kg + shell_mass_kg + skirt_mass_kg + hopper_shell_mass_kg;
        let ladder_mass_kg = input.ladder_platform_mass_kg.max(0.0);
        let cyl_material_mass_kg = PI * r_top * r_top * h_cyl_m * bulk_rho;
        let total_material_mass_kg = cyl_material_mass_kg + hopper_material_mass_kg;

        // 3. 料仓总水平地震力（等效质量 m_eq & 阻尼调整系数 η2）
        let equivalent_mass_kg = silo_body_mass_kg + ladder_mass_kg + 0.85 * total_material_mass_kg;
        let zeta = input.damping_ratio.clamp(0.01, 0.20);
        let damping_factor_eta2 = (1.0 + (0.05 - zeta) / (0.08 + 1.6 * zeta)).max(0.55);
        let alpha_max = input.seismic_alpha_max.clamp(0.04, 0.90);
        let horizontal_seismic_kn =
            equivalent_mass_kg * 9.806_65 * alpha_max * damping_factor_eta2 * 0.65 / 1000.0;

        // 4. 强度校核（仓壁、料斗、裙座地脚螺栓）
        let shell_eff_t =
            (input.shell_thickness_mm - input.base.wear_allowance_mm - input.shell_mill_tol_mm)
                .max(0.5);
        let shell_req_t = (base.max_horizontal_pressure_kpa / 1000.0) * input.base.diameter_mm
            / (2.0 * input.base.allowable_stress_mpa.max(40.0) * 0.85);
        let shell_ok = shell_eff_t >= shell_req_t;

        let hopper_eff_t =
            (input.hopper_thickness_mm - input.base.wear_allowance_mm - input.shell_mill_tol_mm)
                .max(0.5);
        let half_rad = base.hopper_half_angle_deg.clamp(10.0, 65.0).to_radians();
        let hopper_req_t = (base.max_horizontal_pressure_kpa / 1000.0) * input.base.diameter_mm
            / (2.0 * input.base.allowable_stress_mpa.max(40.0) * 0.85 * half_rad.cos().max(0.3));
        let hopper_ok = hopper_eff_t >= hopper_req_t;

        let cg_height_m = skirt_h_m + h_cyl_m * 0.45;
        let overturn_moment_knm = horizontal_seismic_kn * cg_height_m;
        let bolt_bcd_m =
            ((input.skirt_base_od_mm + input.skirt_base_id_mm) * 0.5 / 1000.0).max(d_m);
        let bolt_count = f64::from(input.skirt_bolt_count.max(4));
        let bolt_root_area_mm2 = PI
            * 0.25
            * (input.skirt_bolt_root_dia_mm - input.skirt_bolt_corr_mm)
                .max(6.0)
                .powi(2);
        let max_bolt_tension_n = ((4.0 * overturn_moment_knm * 1000.0 / (bolt_count * bolt_bcd_m))
            - (silo_body_mass_kg * 9.806_65 / bolt_count))
            .max(0.0);
        let anchor_bolt_stress_mpa = max_bolt_tension_n / bolt_root_area_mm2.max(1.0);
        let anchor_bolt_ok =
            base_ring_geom_ok && anchor_bolt_stress_mpa <= input.skirt_bolt_allow_mpa.max(80.0);

        let sections = vec![
            FormulaSection {
                heading: "1 料斗分层与仓顶质量计算".to_string(),
                steps: {
                    let mut s = hopper_layer_steps;
                    s.push(FormulaStep {
                        title: "仓顶总质量".to_string(),
                        symbol_lhs: "m_kd".to_string(),
                        symbol_rhs: "m_plate + m_rib + m_extra".to_string(),
                        substituted_rhs: format!(
                            "{roof_plate_mass:.2} kg + {roof_rib_mass:.2} kg + {:.2} kg",
                            input.roof_extra_mass_kg.max(0.0)
                        ),
                        result_value: roof_total_mass_kg,
                        unit: "kg".to_string(),
                        status_ok: None,
                    });
                    s
                },
            },
            FormulaSection {
                heading: "2 料仓总水平地震力计算".to_string(),
                steps: vec![
                    FormulaStep {
                        title: "料仓体质量".to_string(),
                        symbol_lhs: "m_i".to_string(),
                        symbol_rhs: "m_d + m_t + m_q + m_z".to_string(),
                        substituted_rhs: format!(
                            "{roof_total_mass_kg:.2} kg + {shell_mass_kg:.2} kg + {skirt_mass_kg:.2} kg + {hopper_shell_mass_kg:.2} kg"
                        ),
                        result_value: silo_body_mass_kg,
                        unit: "kg".to_string(),
                        status_ok: None,
                    },
                    FormulaStep {
                        title: "料仓扶梯质量".to_string(),
                        symbol_lhs: "m_2".to_string(),
                        symbol_rhs: "sum(m_2t) + sum(m_2q)".to_string(),
                        substituted_rhs: format!("{ladder_mass_kg:.2} kg"),
                        result_value: ladder_mass_kg,
                        unit: "kg".to_string(),
                        status_ok: None,
                    },
                    FormulaStep {
                        title: "操作时物料质量".to_string(),
                        symbol_lhs: "m_4".to_string(),
                        symbol_rhs: "m_4t + m_4z".to_string(),
                        substituted_rhs: format!(
                            "{cyl_material_mass_kg:.2} kg + {hopper_material_mass_kg:.2} kg"
                        ),
                        result_value: total_material_mass_kg,
                        unit: "kg".to_string(),
                        status_ok: None,
                    },
                    FormulaStep {
                        title: "料仓等效质量".to_string(),
                        symbol_lhs: "m_eq".to_string(),
                        symbol_rhs: "m_i + m_2 + 0.85 · m_4".to_string(),
                        substituted_rhs: format!(
                            "{silo_body_mass_kg:.2} kg + {ladder_mass_kg:.2} kg + 0.85 · {total_material_mass_kg:.2} kg"
                        ),
                        result_value: equivalent_mass_kg,
                        unit: "kg".to_string(),
                        status_ok: None,
                    },
                    FormulaStep {
                        title: "阻尼调整系数".to_string(),
                        symbol_lhs: "η_2".to_string(),
                        symbol_rhs: "max(1 + (0.05 - ζ) / (0.08 + 1.6·ζ); 0.55)".to_string(),
                        substituted_rhs: format!(
                            "max(1 + (0.05 - {zeta:.3}) / (0.08 + 1.6·{zeta:.3}); 0.55)"
                        ),
                        result_value: damping_factor_eta2,
                        unit: String::new(),
                        status_ok: None,
                    },
                    FormulaStep {
                        title: "总水平地震作用标准值".to_string(),
                        symbol_lhs: "F_Ek".to_string(),
                        symbol_rhs: "0.65 · α_max · η_2 · m_eq · g / 1000".to_string(),
                        substituted_rhs: format!(
                            "0.65 · {alpha_max:.3} · {damping_factor_eta2:.3} · {equivalent_mass_kg:.1} · 9.807 / 1000"
                        ),
                        result_value: horizontal_seismic_kn,
                        unit: "kN".to_string(),
                        status_ok: None,
                    },
                ],
            },
            FormulaSection {
                heading: "3 Janssen 侧压力与主要受压件校核".to_string(),
                steps: vec![
                    FormulaStep {
                        title: "Janssen 最大水平侧压力".to_string(),
                        symbol_lhs: "p_h,max".to_string(),
                        symbol_rhs: "(γ · R_h / μ) · (1 - exp(-μ·k·H / R_h))".to_string(),
                        substituted_rhs: format!(
                            "D={:.0}mm, H={:.0}mm, μ={:.2}, k={:.2}",
                            input.base.diameter_mm,
                            input.base.cylinder_height_mm,
                            input.base.wall_friction_mu,
                            input.base.lateral_pressure_ratio_k
                        ),
                        result_value: base.max_horizontal_pressure_kpa,
                        unit: "kPa".to_string(),
                        status_ok: None,
                    },
                    FormulaStep {
                        title: "仓壁计算厚度校核".to_string(),
                        symbol_lhs: "δ_c,shell".to_string(),
                        symbol_rhs: "p_h · D / (2 · [σ] · φ)".to_string(),
                        substituted_rhs: format!(
                            "{:.4} · {:.0} / (2 · {:.1} · 0.85)  [有效厚 {shell_eff_t:.2} mm]",
                            base.max_horizontal_pressure_kpa / 1000.0,
                            input.base.diameter_mm,
                            input.base.allowable_stress_mpa
                        ),
                        result_value: shell_req_t,
                        unit: "mm".to_string(),
                        status_ok: Some(shell_ok),
                    },
                    FormulaStep {
                        title: "卸料料斗计算厚度校核".to_string(),
                        symbol_lhs: "δ_c,hop".to_string(),
                        symbol_rhs: "p_h · D / (2 · [σ] · φ · cos α)".to_string(),
                        substituted_rhs: format!(
                            "α={:.1}°  [有效厚 {hopper_eff_t:.2} mm]",
                            base.hopper_half_angle_deg
                        ),
                        result_value: hopper_req_t,
                        unit: "mm".to_string(),
                        status_ok: Some(hopper_ok),
                    },
                    FormulaStep {
                        title: "裙座地脚螺栓拉应力校核".to_string(),
                        symbol_lhs: "σ_b".to_string(),
                        symbol_rhs: "F_b,max / A_root".to_string(),
                        substituted_rhs: format!(
                            "M_0={overturn_moment_knm:.1} kN·m, n={}, [σ]_b={:.1} MPa{}",
                            input.skirt_bolt_count.max(4),
                            input.skirt_bolt_allow_mpa,
                            if base_ring_geom_ok {
                                ""
                            } else {
                                " [基础环外径≤内径，参数异常]"
                            }
                        ),
                        result_value: anchor_bolt_stress_mpa,
                        unit: "MPa".to_string(),
                        status_ok: Some(anchor_bolt_ok),
                    },
                ],
            },
        ];

        let all_ok = shell_ok && hopper_ok && anchor_bolt_ok;
        let formula_report = FormulaReport {
            title: "工业料仓结构与地震力计算书".to_string(),
            standard_ref: "GB 50077 / GB 50011 / NB/T 47041".to_string(),
            summary_line: format!(
                "容积 {:.1} m³ | 等效质量 {:.1} t | 水平地震力 {:.1} kN | 校核结论: {}",
                base.total_volume_m3,
                equivalent_mass_kg / 1000.0,
                horizontal_seismic_kn,
                if all_ok {
                    "全部合格"
                } else {
                    "存在超限项"
                }
            ),
            sections,
        };

        SiloDetailedResult {
            base,
            hopper_total_mass_kg,
            roof_total_mass_kg,
            silo_body_mass_kg,
            total_material_mass_kg,
            equivalent_mass_kg,
            damping_factor_eta2,
            horizontal_seismic_kn,
            shell_ok,
            hopper_ok,
            anchor_bolt_ok,
            anchor_bolt_stress_mpa,
            formula_report,
        }
    }
}

/// 单步工程公式推导节点（供 CalculateView 可视化公式视图与 HTML/PDF 导出共用）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FormulaStep {
    /// 步骤标题（如 `料仓等效质量`）
    pub title: String,
    /// 公式左端符号（如 `m_eq`）
    pub symbol_lhs: String,
    /// 公式右端符号表达式（如 `m_i + m_2 + 0.85 · m_4`）
    pub symbol_rhs: String,
    /// 带单位的数值代入表达式
    pub substituted_rhs: String,
    /// 最终计算结果
    pub result_value: f64,
    /// 物理单位（如 `kg`、`kN`、`MPa`）
    pub unit: String,
    /// 校核结论（`Some(true)` 合格、`Some(false)` 超限、`None` 中间步骤）
    pub status_ok: Option<bool>,
}

/// 公式计算书章节
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct FormulaSection {
    /// 章节标题
    pub heading: String,
    /// 章节内公式步骤列表
    pub steps: Vec<FormulaStep>,
}

/// 通用可视化公式计算书（对标高惠 `CalculateView`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
pub struct FormulaReport {
    /// 计算书标题
    pub title: String,
    /// 依据标准号
    pub standard_ref: String,
    /// 汇总结论行
    pub summary_line: String,
    /// 分章节公式推导内容
    pub sections: Vec<FormulaSection>,
}

impl FormulaReport {
    /// 按设备位号与计算书标题生成安全的文件名前缀（不含扩展名）
    #[must_use]
    pub fn suggested_file_stem(&self, equipment_tag: &str) -> String {
        let safe_tag: String = equipment_tag
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let tag_clean = safe_tag.trim_matches('_');
        let prefix = if tag_clean.is_empty() {
            "PV"
        } else {
            tag_clean
        };
        let kind_suffix = if self.title.contains("料仓") {
            "料仓计算书"
        } else if self.title.contains("吊耳") {
            "吊耳强度计算书"
        } else if self.title.contains("强度") || self.title.contains("GB/T 150") {
            "强度计算书"
        } else {
            "工程计算书"
        };
        format!("{prefix}_{kind_suffix}")
    }

    /// 渲染为独立 HTML 计算书（内含 A4 `@media print` 分页样式，浏览器打开可直接另存为标准 PDF）
    #[must_use]
    pub fn to_html(&self, decimals: usize) -> String {
        let prec = decimals.min(6);
        let mut out = String::from(
            "<!DOCTYPE html><html lang=\"zh-CN\"><head><meta charset=\"utf-8\">\
             <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'\">\
             <title>工程计算书</title><style>\
             @page{size:A4 portrait;margin:16mm 14mm;}\
             body{font-family:'PingFang SC','Microsoft YaHei',sans-serif;max-width:920px;margin:24px auto;padding:0 20px;color:#1f2937;line-height:1.7;}\
             h1{font-size:20px;border-bottom:2px solid #1d4ed8;padding-bottom:6px;margin-bottom:4px;}\
             .meta{color:#4b5563;font-size:13px;margin-bottom:14px;}\
             .summary{background:#eff6ff;border:1px solid #bfdbfe;padding:8px 12px;border-radius:6px;font-weight:600;margin-bottom:18px;}\
             h2{font-size:15px;color:#1e3a8a;margin-top:20px;border-left:4px solid #2563eb;padding-left:8px;page-break-after:avoid;break-after:avoid;}\
             .step{margin:10px 0 12px 10px;page-break-inside:avoid;break-inside:avoid;}\
             .step-title{font-size:13px;color:#374151;margin-bottom:2px;}\
             .eq{font-family:'Cambria Math','Times New Roman',serif;font-size:15px;}\
             .sym{color:#1d4ed8;font-style:italic;}\
             .unit{color:#15803d;font-size:13px;}\
             .res{font-weight:700;color:#111827;}\
             .ok{color:#15803d;font-weight:600;margin-left:8px;}\
             .ng{color:#dc2626;font-weight:600;margin-left:8px;}\
             @media print{body{margin:0;max-width:none;padding:0;}.summary{-webkit-print-color-adjust:exact;print-color-adjust:exact;}}\
             </style></head><body>",
        );
        self.append_body_html(&mut out, prec);
        out.push_str("</body></html>");
        out
    }

    /// 渲染为 Microsoft Word / WPS 兼容的 `.doc` 文档（Office Word HTML 封装，A4 页面与工程排版）
    #[must_use]
    pub fn to_word_doc(&self, decimals: usize) -> String {
        let prec = decimals.min(6);
        let mut out = String::from(
            "<html xmlns:o=\"urn:schemas-microsoft-com:office:office\" \
             xmlns:w=\"urn:schemas-microsoft-com:office:word\" \
             xmlns=\"http://www.w3.org/TR/REC-html40\">\
             <head><meta charset=\"utf-8\">\
             <title>工程计算书</title>\
             <style>\
             @page WordSection1{size:21.0cm 29.7cm;margin:2.0cm 1.8cm 2.0cm 1.8cm;}\
             div.WordSection1{page:WordSection1;}\
             body{font-family:'SimSun','Microsoft YaHei',serif;font-size:10.5pt;color:#111827;line-height:1.65;}\
             h1{font-family:'Microsoft YaHei','SimHei',sans-serif;font-size:16pt;color:#1e3a8a;border-bottom:1.5pt solid #1d4ed8;padding-bottom:4pt;margin-bottom:6pt;}\
             .meta{color:#4b5563;font-size:9.5pt;margin-bottom:10pt;}\
             .summary{background:#eff6ff;border:1pt solid #93c5fd;padding:6pt 10pt;font-weight:bold;margin-bottom:12pt;}\
             h2{font-family:'Microsoft YaHei','SimHei',sans-serif;font-size:12pt;color:#1e3a8a;margin-top:14pt;border-left:3pt solid #2563eb;padding-left:6pt;}\
             .step{margin:6pt 0 8pt 8pt;}\
             .step-title{font-size:10pt;color:#374151;margin-bottom:2pt;}\
             .eq{font-family:'Cambria Math','Times New Roman',serif;font-size:11pt;}\
             .sym{color:#1d4ed8;font-style:italic;}\
             .unit{color:#15803d;font-size:10pt;}\
             .res{font-weight:bold;color:#111827;}\
             .ok{color:#15803d;font-weight:bold;margin-left:6pt;}\
             .ng{color:#dc2626;font-weight:bold;margin-left:6pt;}\
             </style></head><body><div class=\"WordSection1\">",
        );
        self.append_body_html(&mut out, prec);
        out.push_str("</div></body></html>");
        out
    }

    fn append_body_html(&self, out: &mut String, prec: usize) {
        out.push_str(&format!("<h1>{}</h1>", escape_html(&self.title)));
        out.push_str(&format!(
            "<div class=\"meta\">依据标准：{}</div>",
            escape_html(&self.standard_ref)
        ));
        out.push_str(&format!(
            "<div class=\"summary\">{}</div>",
            escape_html(&self.summary_line)
        ));
        for sec in &self.sections {
            out.push_str(&format!("<h2>{}</h2>", escape_html(&sec.heading)));
            for st in &sec.steps {
                let badge = match st.status_ok {
                    Some(true) => "<span class=\"ok\">✓ 合格</span>",
                    Some(false) => "<span class=\"ng\">✗ 超限</span>",
                    None => "",
                };
                let unit_html = if st.unit.is_empty() {
                    String::new()
                } else {
                    format!(" <span class=\"unit\">{}</span>", escape_html(&st.unit))
                };
                out.push_str(&format!(
                    "<div class=\"step\"><div class=\"step-title\">{}：</div>\
                     <div class=\"eq\"><span class=\"sym\">{}</span> = <span class=\"sym\">{}</span> = {} = <span class=\"res\">{:.prec$}</span>{}{}</div></div>",
                    escape_html(&st.title),
                    escape_html(&st.symbol_lhs),
                    escape_html(&st.symbol_rhs),
                    escape_html(&st.substituted_rhs),
                    st.result_value,
                    unit_html,
                    badge,
                    prec = prec
                ));
            }
        }
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

/// 高惠 5 页签料仓详细计算输入（设计主体 / 仓顶 / 筒体 / 料斗 / 裙座）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SiloDetailedInput {
    /// 基础主体参数（直径、仓壁高、锥斗高、出口径、堆积密度、摩擦与许用应力）
    pub base: SiloDesignInput,
    /// 结构材料密度（kg/m³，碳钢 7850、铝合金 2700）
    pub steel_density_kg_m3: f64,
    /// 阻尼比 ζ（常用 0.03）
    pub damping_ratio: f64,
    /// 水平地震影响系数最大值 α_max（7度 0.08 / 8度 0.16）
    pub seismic_alpha_max: f64,
    /// 扶梯与平台附件质量（kg）
    pub ladder_platform_mass_kg: f64,
    // 仓顶参数
    /// 仓顶板与水平夹角（°）
    pub roof_angle_deg: f64,
    /// 仓顶板厚度（mm）
    pub roof_thickness_mm: f64,
    /// 仓顶径向加强筋数量
    pub roof_rib_count: u32,
    /// 仓顶其他附件质量（kg）
    pub roof_extra_mass_kg: f64,
    // 筒体与料斗参数
    /// 筒体名义厚度（mm）
    pub shell_thickness_mm: f64,
    /// 材料负偏差 C1（mm）
    pub shell_mill_tol_mm: f64,
    /// 料斗名义厚度（mm）
    pub hopper_thickness_mm: f64,
    /// 料斗计算分层数（默认 5 层）
    pub hopper_layers: u32,
    // 裙座参数
    /// 裙座高度（mm）
    pub skirt_height_mm: f64,
    /// 裙座筒体厚度（mm）
    pub skirt_thickness_mm: f64,
    /// 基础环内径（mm）
    pub skirt_base_id_mm: f64,
    /// 基础环外径（mm）
    pub skirt_base_od_mm: f64,
    /// 基础环厚度（mm）
    pub skirt_base_thk_mm: f64,
    /// 地脚螺栓个数
    pub skirt_bolt_count: u32,
    /// 地脚螺栓型号 M（mm）
    pub skirt_bolt_size_m: f64,
    /// 地脚螺栓螺纹小径（mm）
    pub skirt_bolt_root_dia_mm: f64,
    /// 地脚螺栓腐蚀裕量（mm）
    pub skirt_bolt_corr_mm: f64,
    /// 地脚螺栓许用应力（MPa）
    pub skirt_bolt_allow_mpa: f64,
}

impl Default for SiloDetailedInput {
    fn default() -> Self {
        Self {
            base: SiloDesignInput::default(),
            steel_density_kg_m3: 7850.0,
            damping_ratio: 0.03,
            seismic_alpha_max: 0.16,
            ladder_platform_mass_kg: 824.0,
            roof_angle_deg: 25.0,
            roof_thickness_mm: 8.0,
            roof_rib_count: 16,
            roof_extra_mass_kg: 120.0,
            shell_thickness_mm: 10.0,
            shell_mill_tol_mm: 0.5,
            hopper_thickness_mm: 12.0,
            hopper_layers: 5,
            skirt_height_mm: 4500.0,
            skirt_thickness_mm: 14.0,
            skirt_base_id_mm: 4820.0,
            skirt_base_od_mm: 5260.0,
            skirt_base_thk_mm: 36.0,
            skirt_bolt_count: 24,
            skirt_bolt_size_m: 36.0,
            skirt_bolt_root_dia_mm: 28.67,
            skirt_bolt_corr_mm: 3.0,
            skirt_bolt_allow_mpa: 170.0,
        }
    }
}

/// 料仓 5 分部详细计算结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SiloDetailedResult {
    pub base: SiloCalcResult,
    pub hopper_total_mass_kg: f64,
    pub roof_total_mass_kg: f64,
    pub silo_body_mass_kg: f64,
    pub total_material_mass_kg: f64,
    pub equivalent_mass_kg: f64,
    pub damping_factor_eta2: f64,
    pub horizontal_seismic_kn: f64,
    pub shell_ok: bool,
    pub hopper_ok: bool,
    pub anchor_bolt_ok: bool,
    pub anchor_bolt_stress_mpa: f64,
    pub formula_report: FormulaReport,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn janssen_silo_pressure_stays_below_hydrostatic_and_volume_matches() {
        let inp = SiloDesignInput::default();
        let res = SiloEngine::calculate(&inp);
        assert!(res.total_volume_m3 > 195.0 && res.total_volume_m3 < 210.0);
        // Janssen 侧压力因仓壁摩擦承载，严格小于无摩擦静液压力 k*γ*H
        let hydro_kpa =
            inp.lateral_pressure_ratio_k * (inp.bulk_density_kg_m3 * 9.806_65 / 1000.0) * 9.0;
        assert!(res.max_horizontal_pressure_kpa > 0.0);
        assert!(res.max_horizontal_pressure_kpa < hydro_kpa);
        assert!(res.hopper_half_angle_deg > 25.0 && res.hopper_half_angle_deg < 45.0);
    }

    #[test]
    fn detailed_silo_calc_produces_formula_report_and_damping() {
        let inp = SiloDetailedInput::default();
        let res = SiloEngine::calculate_detailed(&inp);
        assert!((res.damping_factor_eta2 - 1.15625).abs() < 0.01);
        assert!(res.equivalent_mass_kg > res.silo_body_mass_kg);
        assert!(!res.formula_report.sections.is_empty());
        let html = res.formula_report.to_html(3);
        assert!(html.contains("η_2"));
        // P1-S5：计算书 HTML 必须携带 CSP meta（禁外链资源）
        assert!(
            html.contains(r#"<meta http-equiv="Content-Security-Policy""#),
            "工程计算书 HTML 缺少 CSP meta"
        );
    }

    /// P1-S5：计算书标题等用户可控内容必须经 HTML 转义后嵌入。
    #[test]
    fn formula_report_escapes_user_controlled_title() {
        let report = FormulaReport {
            title: r#"<script>alert('s')</script>"#.to_string(),
            ..FormulaReport::default()
        };
        let html = report.to_html(3);
        assert!(!html.contains("<script>alert"), "标题载荷未被转义");
        assert!(html.contains("&lt;script&gt;"), "标题应转义为 HTML 实体");
    }
}
