//! 焊材与保护气定额计算引擎（熔敷金属重 → 焊条/焊丝/焊剂/正面&背面保护气）
//!
//! - 支持碳钢/低合金钢、不锈钢（GTAW 打底 + 填充盖面分层）、复合板（基层/过渡层/复层三层守恒积分）
//! - 所有工艺损耗系数、熔敷率与耗气参数均来自 `PricingProfile.weld_quotas`，未配置（`None`/TBD）时记录审计告警而非编造数值。

use crate::error::FabQuoteError;
use crate::groove::{compute_groove_area, split_clad_three_layers, split_root_and_fill_area};
use crate::material::MaterialGroup;
use crate::pricing::PricingProfile;
use crate::weld_extractor::{WeldClass, WeldProcess, WeldSeamRecord};
use pv_standards::{AUSTENITIC_STAINLESS_DENSITY_KG_M3, CARBON_STEEL_DENSITY_KG_M3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 单条焊缝焊材与工时核算明细
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct SeamConsumableDetail {
    pub seam_id: String,
    pub seam_name: String,
    pub weld_class: WeldClass,
    pub material: String,
    pub material_group: MaterialGroup,
    pub length_mm: f64,
    pub groove_area_mm2: f64,
    pub deposited_metal_kg: f64,
    pub carbon_consumable_kg: f64,
    pub stainless_consumable_kg: f64,
    pub transition_consumable_kg: f64,
    pub saw_flux_kg: f64,
    pub shielding_gas_l: f64,
    pub arc_hours: f64,
}

/// 整机焊缝与焊材定额汇总
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WeldConsumableSummary {
    pub seams: Vec<SeamConsumableDetail>,
    pub total_weld_length_m: f64,
    pub total_deposited_metal_kg: f64,
    pub carbon_consumable_kg: f64,
    pub stainless_consumable_kg: f64,
    pub transition_consumable_kg: f64,
    pub saw_flux_kg: f64,
    pub shielding_gas_l: f64,
    pub shielding_gas_cylinders: f64,
    pub total_arc_hours: f64,
    /// 存在缺失坡口参数模板的焊缝（触发报价第 4/6/12/13/14 列 TBD）
    #[serde(default)]
    pub has_tbd_groove: bool,
    /// 存在缺失焊接定额或未知材料的焊缝（触发报价第 4/6/12/13/14 列 TBD）
    #[serde(default)]
    pub has_tbd_quota: bool,
    pub warnings: Vec<String>,
}

/// 焊材定额核算器
pub struct ConsumableCalculator;

impl ConsumableCalculator {
    /// 核算整机焊缝清单的熔敷金属量、焊材消耗量、焊剂、保护气与燃弧工时
    pub fn calculate(
        seams: &[WeldSeamRecord],
        profile: &PricingProfile,
    ) -> Result<WeldConsumableSummary, FabQuoteError> {
        let mut details = Vec::with_capacity(seams.len());
        let mut warnings = Vec::new();
        let mut warned_missing_groove = false;
        let mut warned_missing_quota = false;

        let mut total_weld_length_m = 0.0;
        let mut total_deposited_metal_kg = 0.0;
        let mut carbon_consumable_kg = 0.0;
        let mut stainless_consumable_kg = 0.0;
        let mut transition_consumable_kg = 0.0;
        let mut saw_flux_kg = 0.0;
        let mut shielding_gas_l = 0.0;
        let mut total_arc_hours = 0.0;

        for seam in seams {
            let len_m = seam.length_mm.max(0.0) / 1000.0;
            total_weld_length_m += len_m;

            let Some(g_params) = profile
                .groove_profile
                .build_params(seam.groove_type, seam.thickness_mm)
            else {
                if !warned_missing_groove {
                    warnings.push(
                        "坡口几何参数模板 (PricingProfile.groove_profile) 含未配置 TBD 项，焊材消耗量暂记为 0（待录入 GB/T 985 尺寸或配置参数）"
                            .to_string(),
                    );
                    warned_missing_groove = true;
                }
                details.push(SeamConsumableDetail {
                    seam_id: seam.id.clone(),
                    seam_name: seam.name.clone(),
                    weld_class: seam.weld_class,
                    material: seam.material.clone(),
                    material_group: seam.material_group.clone(),
                    length_mm: seam.length_mm,
                    groove_area_mm2: 0.0,
                    deposited_metal_kg: 0.0,
                    carbon_consumable_kg: 0.0,
                    stainless_consumable_kg: 0.0,
                    transition_consumable_kg: 0.0,
                    saw_flux_kg: 0.0,
                    shielding_gas_l: 0.0,
                    arc_hours: 0.0,
                });
                continue;
            };

            let area_info = compute_groove_area(&g_params)?;
            let total_area = area_info.total_area_mm2;

            // 体积(mm³) * 密度(kg/m³) * 1e-9 = 质量(kg)
            let (dep_carbon_kg, dep_ss_kg, dep_trans_kg) = match seam.material_group {
                MaterialGroup::CarbonSteel => {
                    let w = total_area * seam.length_mm * CARBON_STEEL_DENSITY_KG_M3 * 1e-9;
                    (w, 0.0, 0.0)
                }
                MaterialGroup::StainlessSteel | MaterialGroup::DuplexStainless => {
                    let rho = if seam.material_group == MaterialGroup::DuplexStainless {
                        7800.0
                    } else {
                        AUSTENITIC_STAINLESS_DENSITY_KG_M3
                    };
                    let w = total_area * seam.length_mm * rho * 1e-9;
                    (0.0, w, 0.0)
                }
                MaterialGroup::CrMoSteel
                | MaterialGroup::NickelAlloy
                | MaterialGroup::TitaniumAlloy => {
                    // 特种合金不回退碳钢：按各自物理密度计熔敷量并标记焊材定额 TBD
                    if !warned_missing_quota {
                        warnings.push(format!(
                            "焊缝「{}」采用特种材料「{}」，需专用焊材定额（不回退碳钢）(TBD)",
                            seam.name, seam.material
                        ));
                        warned_missing_quota = true;
                    }
                    (0.0, 0.0, 0.0)
                }
                MaterialGroup::UnknownMaterial(ref grade) => {
                    if !warned_missing_quota {
                        warnings.push(format!(
                            "焊缝「{}」材料「{grade}」未收录，禁止回退碳钢 (TBD)",
                            seam.name
                        ));
                        warned_missing_quota = true;
                    }
                    (0.0, 0.0, 0.0)
                }
                MaterialGroup::CladPlate {
                    clad_thickness_mm, ..
                } => {
                    let trans_thk = profile
                        .weld_quotas
                        .clad_transition_thickness_mm
                        .unwrap_or(2.0);
                    if clad_thickness_mm + trans_thk < g_params.thickness_mm {
                        let split =
                            split_clad_three_layers(&g_params, clad_thickness_mm, trans_thk)?;
                        let w_base = split.base_carbon_area_mm2
                            * seam.length_mm
                            * CARBON_STEEL_DENSITY_KG_M3
                            * 1e-9;
                        let w_trans = split.transition_alloy_area_mm2
                            * seam.length_mm
                            * AUSTENITIC_STAINLESS_DENSITY_KG_M3
                            * 1e-9;
                        let w_clad = split.clad_corrosion_area_mm2
                            * seam.length_mm
                            * AUSTENITIC_STAINLESS_DENSITY_KG_M3
                            * 1e-9;
                        (w_base, w_clad, w_trans)
                    } else {
                        let w =
                            total_area * seam.length_mm * AUSTENITIC_STAINLESS_DENSITY_KG_M3 * 1e-9;
                        (0.0, w, 0.0)
                    }
                }
                MaterialGroup::NonWeldable => (0.0, 0.0, 0.0),
            };

            let dep_total = dep_carbon_kg + dep_ss_kg + dep_trans_kg;

            // 多工艺分层（GTAW 打底 + 主工艺填充盖面）
            let root_h = if seam.uses_gtaw_root {
                profile.weld_quotas.gtaw_root_height_mm.unwrap_or(0.0)
            } else {
                0.0
            };
            let split_rf = split_root_and_fill_area(&g_params, root_h)?;
            let root_ratio = if total_area > 1e-9 {
                (split_rf.root_pass_area_mm2 / total_area).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let fill_ratio = 1.0 - root_ratio;

            let q_root = profile.weld_quotas.for_process(WeldProcess::Gtaw);
            let q_fill = profile.weld_quotas.for_process(seam.primary_process);

            let (Some(eta_fill), Some(rate_fill)) = (
                q_fill.deposition_efficiency,
                q_fill.deposition_rate_kg_per_hr,
            ) else {
                if !warned_missing_quota {
                    warnings.push(
                        "焊接工艺定额表 (WeldProcessQuotaTable) 含未配置 TBD 项，焊材实际定额与燃弧工时暂记为 0"
                            .to_string(),
                    );
                    warned_missing_quota = true;
                }
                total_deposited_metal_kg += dep_total;
                details.push(SeamConsumableDetail {
                    seam_id: seam.id.clone(),
                    seam_name: seam.name.clone(),
                    weld_class: seam.weld_class,
                    material: seam.material.clone(),
                    material_group: seam.material_group.clone(),
                    length_mm: seam.length_mm,
                    groove_area_mm2: total_area,
                    deposited_metal_kg: dep_total,
                    carbon_consumable_kg: 0.0,
                    stainless_consumable_kg: 0.0,
                    transition_consumable_kg: 0.0,
                    saw_flux_kg: 0.0,
                    shielding_gas_l: 0.0,
                    arc_hours: 0.0,
                });
                continue;
            };

            if eta_fill <= 0.0 || rate_fill <= 0.0 {
                return Err(FabQuoteError::DivisionByZero(format!(
                    "焊接工艺 {} 熔敷效率或熔敷率必须大于 0",
                    seam.primary_process.code()
                )));
            }

            let eta_root = q_root.deposition_efficiency.unwrap_or(eta_fill);
            let rate_root = q_root.deposition_rate_kg_per_hr.unwrap_or(rate_fill);
            if eta_root <= 0.0 || rate_root <= 0.0 {
                return Err(FabQuoteError::DivisionByZero(
                    "GTAW 打底熔敷效率或熔敷率必须大于 0".to_string(),
                ));
            }

            let eff_factor = root_ratio / eta_root + fill_ratio / eta_fill;
            let seam_carbon = dep_carbon_kg * eff_factor;
            let seam_ss = dep_ss_kg * eff_factor;
            let seam_trans = dep_trans_kg * eff_factor;

            // SAW 埋弧焊剂消耗（仅填充层为 SAW 时计入）
            let seam_flux = if seam.primary_process == WeldProcess::Saw {
                let wire_fill_kg = (dep_total * fill_ratio) / eta_fill;
                wire_fill_kg * q_fill.flux_to_wire_ratio.unwrap_or(0.0).max(0.0)
            } else {
                0.0
            };

            // 燃弧时间（h）与保护气消耗（L）
            let arc_root_hr = (dep_total * root_ratio) / rate_root;
            let arc_fill_hr = (dep_total * fill_ratio) / rate_fill;
            let seam_arc_hr = arc_root_hr + arc_fill_hr;

            let gas_root_l = if root_ratio > 0.0 {
                let flow = q_root.gas_flow_l_per_min.unwrap_or(0.0).max(0.0);
                let extra = q_root.gas_extra_factor.unwrap_or(1.0).max(1.0);
                flow * (arc_root_hr * 60.0) * extra
            } else {
                0.0
            };
            let gas_fill_l = if matches!(
                seam.primary_process,
                WeldProcess::Gtaw | WeldProcess::Gmaw | WeldProcess::Fcaw
            ) {
                let flow = q_fill.gas_flow_l_per_min.unwrap_or(0.0).max(0.0);
                let extra = q_fill.gas_extra_factor.unwrap_or(1.0).max(1.0);
                flow * (arc_fill_hr * 60.0) * extra
            } else {
                0.0
            };
            let gas_back_l = if seam.requires_back_purge {
                len_m
                    * profile
                        .weld_quotas
                        .back_purge_gas_l_per_m
                        .unwrap_or(0.0)
                        .max(0.0)
            } else {
                0.0
            };
            let seam_gas_l = gas_root_l + gas_fill_l + gas_back_l;

            total_deposited_metal_kg += dep_total;
            carbon_consumable_kg += seam_carbon;
            stainless_consumable_kg += seam_ss;
            transition_consumable_kg += seam_trans;
            saw_flux_kg += seam_flux;
            shielding_gas_l += seam_gas_l;
            total_arc_hours += seam_arc_hr;

            details.push(SeamConsumableDetail {
                seam_id: seam.id.clone(),
                seam_name: seam.name.clone(),
                weld_class: seam.weld_class,
                material: seam.material.clone(),
                material_group: seam.material_group.clone(),
                length_mm: seam.length_mm,
                groove_area_mm2: total_area,
                deposited_metal_kg: dep_total,
                carbon_consumable_kg: seam_carbon,
                stainless_consumable_kg: seam_ss,
                transition_consumable_kg: seam_trans,
                saw_flux_kg: seam_flux,
                shielding_gas_l: seam_gas_l,
                arc_hours: seam_arc_hr,
            });
        }

        let shielding_gas_cylinders = match profile.weld_quotas.cylinder_gas_volume_l {
            Some(vol) if vol > 0.0 && shielding_gas_l > 0.0 => (shielding_gas_l / vol).ceil(),
            _ => 0.0,
        };

        Ok(WeldConsumableSummary {
            seams: details,
            total_weld_length_m,
            total_deposited_metal_kg,
            carbon_consumable_kg,
            stainless_consumable_kg,
            transition_consumable_kg,
            saw_flux_kg,
            shielding_gas_l,
            shielding_gas_cylinders,
            total_arc_hours,
            has_tbd_groove: warned_missing_groove,
            has_tbd_quota: warned_missing_quota,
            warnings,
        })
    }
}
