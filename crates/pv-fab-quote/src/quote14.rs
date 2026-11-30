//! 湖阳工业 14 列报价总引擎与审计汇总校验
//!
//! 严格审计不变量：
//! - `col12_total_cost == sum(col01..col11)`
//! - `tax_excluded_total == col12_total_cost + col13_profit`
//! - `col14_tax_inclusive_total == (col12_total_cost + col13_profit) * (1 + vat_rate)`
//! - 展示层按分（0.01 元）圆整并记录分位差额 `cent_rounding_diff_cny`

use crate::bom::{BomBuilder, BomSummary};
use crate::consumable::{ConsumableCalculator, WeldConsumableSummary};
use crate::error::FabQuoteError;
use crate::ndt_pwht::{NdtPwhtEngine, NdtPwhtReport};
use crate::pricing::PricingProfile;
use crate::weld_extractor::{WeldExtractionConfig, WeldExtractor};
use pv_calc::{
    MediumPhase, Tsg21Classifier, evaluate_document_lining_area, infer_medium_hazard_group,
};
use pv_kernel::EvaluatedScene;
use pv_model::{LiningKind, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 湖阳 14 列报价金额汇总表（单位：元 CNY）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Quote14Columns {
    /// 第 1 列：主材费
    pub col01_main_material: f64,
    /// 第 2 列：外购标准件及附件费
    pub col02_standard_parts: f64,
    /// 第 3 列：湖阳特种防腐内衬费
    pub col03_lining_cost: f64,
    /// 第 4 列：焊材与保护气费
    pub col04_welding_consumables: f64,
    /// 第 5 列：冷作与机加工费
    pub col05_cold_machining: f64,
    /// 第 6 列：焊接人工费
    pub col06_welding_labor: f64,
    /// 第 7 列：无损检测与检验试验费
    pub col07_ndt_inspection: f64,
    /// 第 8 列：焊后热处理（PWHT）费
    pub col08_pwht: f64,
    /// 第 9 列：表面处理与涂装费
    pub col09_surface_coating: f64,
    /// 第 10 列：包装与运输吊装费
    pub col10_packing_transport: f64,
    /// 第 11 列：设计、监检与管理费
    pub col11_design_mgmt: f64,
    /// 第 12 列：制造成本小计（不含税）= sum(col01..col11)
    pub col12_total_cost: f64,
    /// 第 13 列：预期利润
    pub col13_profit: f64,
    /// 第 14 列：含税总报价（含增值税）= (col12 + col13) * (1 + vat_rate)
    pub col14_tax_inclusive_total: f64,

    // --- 审计与衍生指标 ---
    /// 不含税总报价 = col12 + col13
    pub tax_excluded_total: f64,
    /// 增值税额 = tax_excluded_total * vat_rate
    pub vat_amount: f64,
    /// 采用的增值税率
    pub vat_rate: f64,
    /// 单吨制造成本（元/吨）
    pub unit_cost_cny_per_ton: f64,
    /// 分位圆整差额：`round_cent(col12) - sum(round_cent(col01..col11))`
    pub cent_rounding_diff_cny: f64,
}

impl Quote14Columns {
    /// 校验原始浮点精度下 14 列核心会计恒等式
    #[must_use]
    pub fn audit_invariants_ok(&self) -> bool {
        let sum_1_11 = self.col01_main_material
            + self.col02_standard_parts
            + self.col03_lining_cost
            + self.col04_welding_consumables
            + self.col05_cold_machining
            + self.col06_welding_labor
            + self.col07_ndt_inspection
            + self.col08_pwht
            + self.col09_surface_coating
            + self.col10_packing_transport
            + self.col11_design_mgmt;
        let expected_14 = (self.col12_total_cost + self.col13_profit) * (1.0 + self.vat_rate);
        (self.col12_total_cost - sum_1_11).abs() < 1e-6
            && (self.col14_tax_inclusive_total - expected_14).abs() < 1e-6
    }

    /// 返回按分（0.01 元）圆整后的展示版含税总价
    #[must_use]
    pub fn col14_display_cents(&self) -> f64 {
        round_cent(self.col14_tax_inclusive_total)
    }
}

/// 完整 14 列报价与焊材定额审计报告
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct QuoteReport {
    pub equipment_tag: String,
    pub equipment_name: String,
    pub profile_name: String,
    pub tsg21_category: String,
    pub requires_gov_inspection: bool,
    pub lining_net_area_m2: f64,
    pub lining_gross_area_m2: f64,
    pub oversize_transport: bool,
    pub bom: BomSummary,
    pub welds: WeldConsumableSummary,
    pub ndt_pwht: NdtPwhtReport,
    pub columns: Quote14Columns,
    pub missing_tbd_fields: Vec<String>,
    /// 因缺失关键厂内单价/费率而处于待核定 (TBD) 状态的 14 列列号（1..=14）
    #[serde(default)]
    pub tbd_columns: Vec<u8>,
    pub warnings: Vec<String>,
}

/// 按分（0.01 元）四舍五入
#[must_use]
pub fn round_cent(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn lining_price_key(kind: LiningKind) -> Option<&'static str> {
    // 统一取 pv-model 的 LiningKind::code()，禁止在本层另立牌号映射
    let code = kind.code();
    (code != "NONE").then_some(code)
}

/// 湖阳 14 列报价总计算引擎
pub struct Quote14Engine;

impl Quote14Engine {
    /// 执行整机 BOM 归集、焊缝提取、焊材定额、NDT/PWHT 判定与 14 列报价核算
    pub fn evaluate(
        doc: &PvDocument,
        scene: &EvaluatedScene,
        profile: &PricingProfile,
    ) -> Result<QuoteReport, FabQuoteError> {
        if !profile.vat_rate.is_finite() || profile.vat_rate < 0.0 {
            return Err(FabQuoteError::InvalidParameter(format!(
                "增值税率非法: {}",
                profile.vat_rate
            )));
        }

        let mut warnings = Vec::new();
        let missing_tbd_fields: Vec<String> = profile
            .missing_tbd_fields()
            .into_iter()
            .map(str::to_string)
            .collect();

        // 1. 标准化 BOM 聚合（含 pv-standards 官标溯源与内衬加长螺栓）
        let bom = BomBuilder::build(doc, scene, profile.saddle_use_solid_weight_override)?;
        warnings.extend(bom.warnings.iter().cloned());

        // 2. 自动提取 A/B/C/D/E 类及管头焊缝并计算焊材消耗
        let seams = WeldExtractor::extract(doc, scene, &WeldExtractionConfig::default())?;
        let welds = ConsumableCalculator::calculate(&seams, profile)?;
        warnings.extend(welds.warnings.iter().cloned());

        // 3. TSG 21 划类（委托给全库统一介质危害分组推断）
        let hazard = infer_medium_hazard_group(doc);
        let tsg21 = Tsg21Classifier::classify_document(
            doc,
            doc.meta.design_pressure_a_mpa,
            hazard,
            MediumPhase::GasOrLiquefiedGas,
        );

        // 4. 湖阳特种内衬面积核算
        let lining_summary = evaluate_document_lining_area(doc);
        let lining_net_area_m2 = if doc.lining.kind == LiningKind::None {
            0.0
        } else {
            lining_summary.total_net_area_m2
        };
        let lining_gross_area_m2 = if doc.lining.kind == LiningKind::None {
            0.0
        } else {
            lining_summary.total_gross_area_m2
        };

        // 5. NDT 与 PWHT 核算（遵守玻璃鳞片免负压试验红线）
        let ndt_pwht = NdtPwhtEngine::evaluate(
            doc,
            &tsg21,
            &seams,
            bom.total_net_weight_kg,
            lining_net_area_m2,
            profile,
        );
        warnings.extend(ndt_pwht.warnings.iter().cloned());

        // --- 逐列核算湖阳 14 列报价 ---

        // 第 1 列：主材费 = Σ(各材质净重 / 利用率 * 材质单价)
        let util = match profile.material_utilization_ratio {
            Some(u) if u > 0.0 && u <= 1.0 => u,
            Some(u) => {
                return Err(FabQuoteError::InvalidParameter(format!(
                    "材料利用率必须在 (0, 1] 之间: {u}"
                )));
            }
            None => 1.0,
        };
        let col01_main_material = (bom.carbon_steel_weight_kg / util)
            * profile
                .carbon_steel_price_cny_per_kg
                .unwrap_or(0.0)
                .max(0.0)
            + (bom.stainless_steel_weight_kg / util)
                * profile
                    .stainless_steel_price_cny_per_kg
                    .unwrap_or(0.0)
                    .max(0.0)
            + (bom.clad_plate_weight_kg / util)
                * profile.clad_plate_price_cny_per_kg.unwrap_or(0.0).max(0.0);

        // 第 2 列：外购标准件及附件费
        let col02_standard_parts = bom.standard_parts_weight_kg
            * profile
                .standard_part_price_cny_per_kg
                .unwrap_or(0.0)
                .max(0.0)
            + f64::from(bom.total_bolts) * profile.bolt_set_price_cny_each.unwrap_or(0.0).max(0.0);

        // 第 3 列：特种防腐内衬费（按 PricingProfile 配置单价表，不硬编码编造）
        let col03_lining_cost = if let Some(key) = lining_price_key(doc.lining.kind) {
            let unit_price = profile
                .lining_price_cny_per_m2
                .get(key)
                .copied()
                .unwrap_or(0.0)
                .max(0.0);
            if !profile.lining_price_cny_per_m2.contains_key(key) {
                warnings.push(format!(
                    "当前设备配置内衬「{key}」，但 PricingProfile.lining_price_cny_per_m2 未录入该体系单价 (TBD)"
                ));
            }
            let surcharge = profile
                .lining_nozzle_surcharge_factor
                .unwrap_or(1.0)
                .max(1.0);
            lining_gross_area_m2 * unit_price * surcharge
        } else {
            0.0
        };

        // 第 4 列：焊材与保护气费
        let col04_welding_consumables = welds.carbon_consumable_kg
            * profile
                .carbon_weld_consumable_cny_per_kg
                .unwrap_or(0.0)
                .max(0.0)
            + welds.stainless_consumable_kg
                * profile
                    .stainless_weld_consumable_cny_per_kg
                    .unwrap_or(0.0)
                    .max(0.0)
            + welds.transition_consumable_kg
                * profile
                    .transition_weld_consumable_cny_per_kg
                    .unwrap_or(0.0)
                    .max(0.0)
            + welds.saw_flux_kg * profile.saw_flux_cny_per_kg.unwrap_or(0.0).max(0.0)
            + welds.shielding_gas_cylinders
                * profile
                    .shielding_gas_cny_per_cylinder
                    .unwrap_or(0.0)
                    .max(0.0);

        // 第 5 列：冷作与机加工费（吨冷作加工费 + 管板钻孔费）
        let total_tons = bom.total_net_weight_kg / 1000.0;
        let col05_cold_machining = total_tons
            * profile.cold_work_cny_per_ton.unwrap_or(0.0).max(0.0)
            + f64::from(bom.total_tubesheet_holes)
                * profile.tubesheet_drill_cny_per_hole.unwrap_or(0.0).max(0.0);

        // 第 6 列：焊接人工费（燃弧工时 / 暂载率 × 焊工工时费率）
        let duty = match profile.welding_duty_cycle {
            Some(d) if d > 0.0 && d <= 1.0 => d,
            Some(d) => {
                return Err(FabQuoteError::InvalidParameter(format!(
                    "焊接暂载率必须在 (0, 1] 之间: {d}"
                )));
            }
            None => 1.0,
        };
        let col06_welding_labor = (welds.total_arc_hours / duty)
            * profile.welding_labor_cny_per_hr.unwrap_or(0.0).max(0.0);

        // 第 7 列：无损检测与检验试验费
        let col07_ndt_inspection = ndt_pwht.ndt_total_cny;

        // 第 8 列：焊后热处理（PWHT）费
        let col08_pwht = ndt_pwht.pwht_total_cny;

        // 第 9 列：表面处理与涂装费（碳钢外表面油漆 + 不锈钢酸洗钝化，不与第 3 列内衬内表面重复计费）
        let col09_surface_coating = bom.carbon_outer_area_m2
            * profile.carbon_paint_cny_per_m2.unwrap_or(0.0).max(0.0)
            + bom.stainless_surface_area_m2
                * profile
                    .stainless_pickling_cny_per_m2
                    .unwrap_or(0.0)
                    .max(0.0);

        // 第 10 列：包装与运输吊装费（基于 total_aabb 判定公路超限：宽 > 2550mm 或 高 > 4000mm 或 长 > 18100mm）
        let oversize_transport = if scene.total_aabb.is_valid() {
            let dx = f64::from(scene.total_aabb.max[0] - scene.total_aabb.min[0]);
            let dy = f64::from(scene.total_aabb.max[1] - scene.total_aabb.min[1]);
            let dz = f64::from(scene.total_aabb.max[2] - scene.total_aabb.min[2]);
            let mut dims = [dx, dy, dz];
            dims.sort_by(f64::total_cmp);
            // 最小外廓（宽）> 2550mm 或 中间外廓 > 3500mm 或 最大长 > 18100mm
            dims[0] > 2550.0 || dims[1] > 3500.0 || dims[2] > 18_100.0
        } else {
            false
        };
        let lining_wt_kg = if doc.lining.kind == LiningKind::None {
            0.0
        } else {
            lining_summary.lining_weight_kg
        };
        let ship_tons = (bom.total_net_weight_kg + lining_wt_kg) / 1000.0;
        let oversize_factor = if oversize_transport {
            profile.oversize_transport_factor.unwrap_or(1.0).max(1.0)
        } else {
            1.0
        };
        let col10_packing_transport = profile.packing_lifting_base_cny.unwrap_or(0.0).max(0.0)
            + ship_tons
                * profile.transport_distance_km.unwrap_or(0.0).max(0.0)
                * profile.transport_cny_per_ton_km.unwrap_or(0.0).max(0.0)
                * oversize_factor;

        // 第 11 列：设计、监检与管理费
        let direct_cost_1_10 = col01_main_material
            + col02_standard_parts
            + col03_lining_cost
            + col04_welding_consumables
            + col05_cold_machining
            + col06_welding_labor
            + col07_ndt_inspection
            + col08_pwht
            + col09_surface_coating
            + col10_packing_transport;
        let gov_fee = if tsg21.requires_gov_inspection {
            profile.gov_inspection_cny.unwrap_or(0.0).max(0.0)
        } else {
            0.0
        };
        let col11_design_mgmt = profile.design_engineering_cny.unwrap_or(0.0).max(0.0)
            + gov_fee
            + direct_cost_1_10 * profile.overhead_rate.unwrap_or(0.0).max(0.0);

        // 第 12 列：制造成本小计（不含税）
        let col12_total_cost = direct_cost_1_10 + col11_design_mgmt;

        // 第 13 列：预期利润
        let col13_profit = col12_total_cost * profile.profit_rate.unwrap_or(0.0).max(0.0);

        // 第 14 列：含税总报价
        let tax_excluded_total = col12_total_cost + col13_profit;
        let vat_amount = tax_excluded_total * profile.vat_rate;
        let col14_tax_inclusive_total = tax_excluded_total * (1.0 + profile.vat_rate);

        let unit_cost_cny_per_ton = if total_tons > 1e-6 {
            col12_total_cost / total_tons
        } else {
            0.0
        };

        let sum_rounded_1_11 = round_cent(col01_main_material)
            + round_cent(col02_standard_parts)
            + round_cent(col03_lining_cost)
            + round_cent(col04_welding_consumables)
            + round_cent(col05_cold_machining)
            + round_cent(col06_welding_labor)
            + round_cent(col07_ndt_inspection)
            + round_cent(col08_pwht)
            + round_cent(col09_surface_coating)
            + round_cent(col10_packing_transport)
            + round_cent(col11_design_mgmt);
        let cent_rounding_diff_cny = round_cent(round_cent(col12_total_cost) - sum_rounded_1_11);

        let columns = Quote14Columns {
            col01_main_material,
            col02_standard_parts,
            col03_lining_cost,
            col04_welding_consumables,
            col05_cold_machining,
            col06_welding_labor,
            col07_ndt_inspection,
            col08_pwht,
            col09_surface_coating,
            col10_packing_transport,
            col11_design_mgmt,
            col12_total_cost,
            col13_profit,
            col14_tax_inclusive_total,
            tax_excluded_total,
            vat_amount,
            vat_rate: profile.vat_rate,
            unit_cost_cny_per_ton,
            cent_rounding_diff_cny,
        };

        let mut tbd_columns = Vec::new();
        if (bom.carbon_steel_weight_kg > 0.0 && profile.carbon_steel_price_cny_per_kg.is_none())
            || (bom.stainless_steel_weight_kg > 0.0
                && profile.stainless_steel_price_cny_per_kg.is_none())
            || (bom.clad_plate_weight_kg > 0.0 && profile.clad_plate_price_cny_per_kg.is_none())
            || (bom.total_net_weight_kg > 0.0 && profile.material_utilization_ratio.is_none())
        {
            tbd_columns.push(1);
        }
        if (bom.standard_parts_weight_kg > 0.0 && profile.standard_part_price_cny_per_kg.is_none())
            || (bom.total_bolts > 0 && profile.bolt_set_price_cny_each.is_none())
        {
            tbd_columns.push(2);
        }
        if lining_price_key(doc.lining.kind).is_some_and(|key| {
            !profile.lining_price_cny_per_m2.contains_key(key)
                || profile.lining_nozzle_surcharge_factor.is_none()
        }) {
            tbd_columns.push(3);
        }
        if (welds.carbon_consumable_kg > 0.0 && profile.carbon_weld_consumable_cny_per_kg.is_none())
            || (welds.stainless_consumable_kg > 0.0
                && profile.stainless_weld_consumable_cny_per_kg.is_none())
            || (welds.transition_consumable_kg > 0.0
                && profile.transition_weld_consumable_cny_per_kg.is_none())
            || (welds.saw_flux_kg > 0.0 && profile.saw_flux_cny_per_kg.is_none())
            || (welds.shielding_gas_cylinders > 0.0
                && profile.shielding_gas_cny_per_cylinder.is_none())
        {
            tbd_columns.push(4);
        }
        if (total_tons > 0.0 && profile.cold_work_cny_per_ton.is_none())
            || (bom.total_tubesheet_holes > 0 && profile.tubesheet_drill_cny_per_hole.is_none())
        {
            tbd_columns.push(5);
        }
        if welds.total_arc_hours > 0.0
            && (profile.welding_labor_cny_per_hr.is_none() || profile.welding_duty_cycle.is_none())
        {
            tbd_columns.push(6);
        }
        if profile.pressure_test_base_cny.is_none()
            || profile.rt_film_cny_each.is_none()
            || profile.pt_mt_cny_per_m.is_none()
            || (lining_net_area_m2 > 0.0 && profile.spark_test_cny_per_m2.is_none())
            || (ndt_pwht.requires_vacuum_test && profile.vacuum_test_cny.is_none())
        {
            tbd_columns.push(7);
        }
        if ndt_pwht.pwht_triggered
            && (profile.pwht_cny_per_ton.is_none() || profile.pwht_min_furnace_cny.is_none())
        {
            tbd_columns.push(8);
        }
        if (bom.carbon_outer_area_m2 > 0.0 && profile.carbon_paint_cny_per_m2.is_none())
            || (bom.stainless_surface_area_m2 > 0.0
                && profile.stainless_pickling_cny_per_m2.is_none())
        {
            tbd_columns.push(9);
        }
        if profile.packing_lifting_base_cny.is_none()
            || profile.transport_distance_km.is_none()
            || profile.transport_cny_per_ton_km.is_none()
            || (oversize_transport && profile.oversize_transport_factor.is_none())
        {
            tbd_columns.push(10);
        }
        if profile.design_engineering_cny.is_none()
            || (tsg21.requires_gov_inspection && profile.gov_inspection_cny.is_none())
            || profile.overhead_rate.is_none()
        {
            tbd_columns.push(11);
        }
        if !tbd_columns.is_empty() {
            tbd_columns.push(12);
        }
        if profile.profit_rate.is_none() || tbd_columns.contains(&12) {
            tbd_columns.push(13);
        }
        if tbd_columns.contains(&12) || tbd_columns.contains(&13) {
            tbd_columns.push(14);
        }

        Ok(QuoteReport {
            equipment_tag: doc.meta.equipment_tag.clone(),
            equipment_name: doc.meta.equipment_name.clone(),
            profile_name: profile.profile_name.clone(),
            tsg21_category: tsg21.category_name,
            requires_gov_inspection: tsg21.requires_gov_inspection,
            lining_net_area_m2,
            lining_gross_area_m2,
            oversize_transport,
            bom,
            welds,
            ndt_pwht,
            columns,
            missing_tbd_fields,
            tbd_columns,
            warnings,
        })
    }
}

impl QuoteReport {
    /// 判断指定列号（1..=14）是否因缺失厂内单价/费率而处于待核定 (TBD) 状态
    #[must_use]
    pub fn column_is_tbd(&self, col_no: u8) -> bool {
        self.tbd_columns.contains(&col_no)
    }

    /// 格式化单列展示文本：缺失单价且金额为 0 时显式标出 `TBD`，避免静默显示 `¥0.00`
    #[must_use]
    pub fn format_column_amount(&self, col_no: u8, amount: f64) -> String {
        let rounded = round_cent(amount);
        if self.column_is_tbd(col_no) {
            if rounded.abs() < 1e-6 {
                "TBD（待录单价）".to_string()
            } else {
                format!("¥{rounded:.2} (含TBD)")
            }
        } else {
            format!("¥{rounded:.2}")
        }
    }

    /// 导出可浏览器直接打印 / 另存为 PDF 的湖阳工业 14 列正式报价单 A4 HTML
    #[must_use]
    pub fn to_printable_html(&self, company_name: &str, client: &str) -> String {
        use std::fmt::Write as _;
        let mut h = String::with_capacity(10_240);
        let company = if company_name.trim().is_empty() {
            "-"
        } else {
            company_name.trim()
        };
        let client_lbl = if client.trim().is_empty() {
            "-"
        } else {
            client.trim()
        };
        let c = &self.columns;
        let denom_cost = c.col12_total_cost.max(1e-6);
        let rows: [(&str, &str, f64, bool); 14] = [
            (
                "第01列",
                "主材费（碳钢/不锈钢/复合板，含利用率折算）",
                c.col01_main_material,
                false,
            ),
            (
                "第02列",
                "外购标准件及附件费（法兰/螺栓/垫片）",
                c.col02_standard_parts,
                false,
            ),
            (
                "第03列",
                "特种防腐内衬费（含管口附加系数）",
                c.col03_lining_cost,
                false,
            ),
            (
                "第04列",
                "焊材与保护气费（按坡口截面与工艺定额核算）",
                c.col04_welding_consumables,
                false,
            ),
            (
                "第05列",
                "冷作与机加工费（含管板数控钻孔）",
                c.col05_cold_machining,
                false,
            ),
            (
                "第06列",
                "焊接人工费（按燃弧工时与暂载率折算）",
                c.col06_welding_labor,
                false,
            ),
            (
                "第07列",
                "无损检测与检验试验费（RT/PT/水压/电火花）",
                c.col07_ndt_inspection,
                false,
            ),
            ("第08列", "焊后热处理 (PWHT) 费", c.col08_pwht, false),
            (
                "第09列",
                "表面处理与涂装费（油漆/酸洗钝化）",
                c.col09_surface_coating,
                false,
            ),
            (
                "第10列",
                "包装与运输吊装费（含超限运输系数）",
                c.col10_packing_transport,
                false,
            ),
            (
                "第11列",
                "设计、监检与工厂管理费",
                c.col11_design_mgmt,
                false,
            ),
            (
                "第12列",
                "制造成本小计（不含税）= sum(第01..11列)",
                c.col12_total_cost,
                true,
            ),
            ("第13列", "预期利润", c.col13_profit, false),
            (
                "第14列",
                "含税出厂总报价（含增值税）",
                c.col14_tax_inclusive_total,
                true,
            ),
        ];

        let _ = write!(
            h,
            r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'" />
<title>设备制造 14 列报价单 — {tag} ({name})</title>
<style>
  @page {{ size: A4 portrait; margin: 15mm 13mm; }}
  * {{ box-sizing: border-box; }}
  body {{
    font-family: "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", "Noto Sans CJK SC", sans-serif;
    color: #1f2937; background: #eef2f7; margin: 0; padding: 20px; font-size: 12px; line-height: 1.5;
  }}
  .toolbar {{
    max-width: 210mm; margin: 0 auto 12px auto; display: flex; justify-content: space-between;
    align-items: center; background: #fff; border: 1px solid #d2dbe6; border-radius: 6px; padding: 8px 14px;
  }}
  .toolbar button {{
    background: #1092a8; color: #fff; border: none; border-radius: 4px; padding: 6px 14px; font-size: 12px; cursor: pointer;
  }}
  .sheet {{
    max-width: 210mm; margin: 0 auto; background: #fff; border: 1px solid #cfd8e3;
    box-shadow: 0 4px 18px rgba(15,23,42,0.08); padding: 16mm 14mm;
  }}
  .header {{
    border-bottom: 2px solid #1092a8; padding-bottom: 10px; margin-bottom: 12px;
    display: flex; justify-content: space-between; align-items: flex-end;
  }}
  .header h1 {{ margin: 0 0 4px 0; font-size: 20px; color: #0d4a5e; }}
  .sub {{ font-size: 11.5px; color: #4b5563; }}
  .badge {{ display: inline-block; padding: 3px 10px; border-radius: 999px; font-size: 11px; font-weight: 600; background: #e6f6ec; color: #137333; border: 1px solid #a8dab5; }}
  .kpi-grid {{ display: grid; grid-template-columns: repeat(4, 1fr); gap: 8px; margin-bottom: 12px; }}
  .kpi {{ background: #f8fafc; border: 1px solid #d5e0ea; border-radius: 4px; padding: 7px 9px; }}
  .kpi .lbl {{ font-size: 10.5px; color: #64748b; }}
  .kpi .val {{ font-size: 14px; font-weight: 700; color: #0d4a5e; margin-top: 2px; font-variant-numeric: tabular-nums; }}
  table {{ width: 100%; border-collapse: collapse; margin-bottom: 10px; font-size: 11.5px; }}
  th, td {{ border: 1px solid #cbd5e1; padding: 5px 8px; }}
  th {{ background: #f1f6fa; color: #1e3a52; font-weight: 600; text-align: left; }}
  td.num, th.num {{ text-align: right; font-variant-numeric: tabular-nums; }}
  td.ctr, th.ctr {{ text-align: center; }}
  tr.hl td {{ background: #eef7fa; font-weight: 700; color: #0d4a5e; }}
  .warn-box {{ background: #fffbeb; border: 1px solid #f5d08a; border-radius: 4px; padding: 7px 10px; font-size: 11px; color: #92400e; margin-bottom: 10px; }}
  .sign-table {{ margin-top: 16px; }}
  .sign-table th {{ text-align: center; width: 25%; }}
  .sign-table td {{ height: 32px; text-align: center; color: #64748b; }}
  @media print {{
    body {{ background: #fff; padding: 0; }}
    .toolbar {{ display: none; }}
    .sheet {{ border: none; box-shadow: none; padding: 0; max-width: none; }}
  }}
</style>
</head>
<body>
<div class="toolbar">
  <span>PVStudio — 压力容器 14 列制造成本与报价单（A4 打印版）</span>
  <button onclick="window.print()">打印 / 另存为 PDF</button>
</div>
<div class="sheet">
  <div class="header">
    <div>
      <h1>压力容器设备制造 14 列报价单</h1>
      <div class="sub">制造单位：{company} &nbsp;|&nbsp; 建设单位：{client} &nbsp;|&nbsp; 位号：<strong>{tag}</strong>（{name}）</div>
      <div class="sub">单价配置：{prof} &nbsp;|&nbsp; 容器类别：{cat} &nbsp;|&nbsp; 增值税率：{vat:.0}%</div>
    </div>
    <span class="badge">{audit}</span>
  </div>
  <div class="kpi-grid">
    <div class="kpi"><div class="lbl">含税出厂总报价 (CNY)</div><div class="val">¥{total:.2}</div></div>
    <div class="kpi"><div class="lbl">制造成本小计 (不含税)</div><div class="val">¥{cost:.2}</div></div>
    <div class="kpi"><div class="lbl">整机净重 / 单吨成本</div><div class="val">{wt:.0} kg · ¥{ton:.0}/t</div></div>
    <div class="kpi"><div class="lbl">焊缝总长 / 衬里总面积</div><div class="val">{weld:.1} m · {lin:.1} m²</div></div>
  </div>
"#,
            tag = escape_html(&self.equipment_tag),
            name = escape_html(&self.equipment_name),
            company = escape_html(company),
            client = escape_html(client_lbl),
            prof = escape_html(&self.profile_name),
            cat = escape_html(&self.tsg21_category),
            vat = c.vat_rate * 100.0,
            audit = if c.audit_invariants_ok() {
                "14列会计恒等式校验通过"
            } else {
                "校验异常"
            },
            total = round_cent(c.col14_tax_inclusive_total),
            cost = round_cent(c.col12_total_cost),
            wt = self.bom.total_net_weight_kg,
            ton = c.unit_cost_cny_per_ton,
            weld = self.welds.total_weld_length_m,
            lin = self.lining_gross_area_m2,
        );

        if !self.missing_tbd_fields.is_empty() {
            let _ = writeln!(
                h,
                "  <div class=\"warn-box\">⚠ 尚有 {} 项厂内单价/费率待录入 (TBD)：{}；缺失项按 0 计入，本报价金额不完整，不得作为最终报价</div>",
                self.missing_tbd_fields.len(),
                escape_html(&self.missing_tbd_fields.join("、"))
            );
        }

        h.push_str(
            "  <table>\n    <thead><tr><th class=\"ctr\" style=\"width:12%\">列号</th><th>14 列费用项目</th><th class=\"num\" style=\"width:22%\">金额 (元 CNY)</th><th class=\"num\" style=\"width:14%\">占成本比</th></tr></thead>\n    <tbody>\n",
        );
        for (idx, (col_no, desc, val, hl)) in rows.iter().enumerate() {
            let col_idx = u8::try_from(idx + 1).unwrap_or(14);
            let is_tbd = self.column_is_tbd(col_idx);
            let pct = if is_tbd && round_cent(*val).abs() < 1e-6 {
                "TBD".to_string()
            } else if idx < 11 {
                format!("{:.1}%", (val / denom_cost) * 100.0)
            } else if idx == 11 {
                "100.0%".to_string()
            } else {
                "-".to_string()
            };
            let tr_cls = if *hl { " class=\"hl\"" } else { "" };
            let amt_str = self.format_column_amount(col_idx, *val);
            let _ = writeln!(
                h,
                "      <tr{tr_cls}><td class=\"ctr\">{col_no}</td><td>{desc}</td><td class=\"num\">{amt_str}</td><td class=\"num\">{pct}</td></tr>",
            );
        }
        let _ = write!(
            h,
            r#"    </tbody>
  </table>
  <div class="sub">不含税总报价：¥{ex:.2} &nbsp;|&nbsp; 增值税额 ({vat:.0}%)：¥{vat_amt:.2} &nbsp;|&nbsp; 分位圆整差额：¥{diff:.2} &nbsp;|&nbsp; 公路超限：{over}</div>
  <div class="sub" style="margin-top:6px;color:#64748b;">声明：本报价单依据当前录入之单价配置与工程模型测算生成，标有 TBD 的条目须以厂内采购/财务核定价格为准，最终合同价格以正式盖章商务文件为准。</div>
  <table class="sign-table">
    <thead><tr><th>报价编制</th><th>成本复核</th><th>商务审核</th><th>批准</th></tr></thead>
    <tbody><tr><td>签字 / 日期：</td><td>签字 / 日期：</td><td>签字 / 日期：</td><td>签字 / 日期：</td></tr></tbody>
  </table>
</div>
</body>
</html>
"#,
            ex = round_cent(c.tax_excluded_total),
            vat = c.vat_rate * 100.0,
            vat_amt = round_cent(c.vat_amount),
            diff = c.cent_rounding_diff_cny,
            over = if self.oversize_transport {
                "是（已计入超限系数）"
            } else {
                "否"
            },
        );
        h
    }
}

/// HTML 文本转义（P1-S5：含单引号纵深，覆盖以 `'` 定界的属性/JS 字符串上下文）
fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pricing::{GrooveTemplateProfile, SingleProcessQuota, WeldProcessQuotaTable};
    use pv_kernel::evaluate_document;
    use pv_model::{LiningSpec, presets};

    /// 构造单元测试专用报价夹具（仅用于单元测试验证会计恒等式与分支逻辑，非厂内真实定额）
    fn test_fixture_profile() -> PricingProfile {
        let mut lining_prices = std::collections::BTreeMap::new();
        lining_prices.insert("PTFE".to_string(), 400.0);
        lining_prices.insert("GlassFlake".to_string(), 200.0);

        PricingProfile {
            profile_name: "单元测试夹具表".to_string(),
            carbon_steel_price_cny_per_kg: Some(6.5),
            stainless_steel_price_cny_per_kg: Some(18.0),
            clad_plate_price_cny_per_kg: Some(14.0),
            material_utilization_ratio: Some(0.85),
            standard_part_price_cny_per_kg: Some(15.0),
            bolt_set_price_cny_each: Some(25.0),
            lining_price_cny_per_m2: lining_prices,
            lining_nozzle_surcharge_factor: Some(1.1),
            carbon_weld_consumable_cny_per_kg: Some(12.0),
            stainless_weld_consumable_cny_per_kg: Some(45.0),
            transition_weld_consumable_cny_per_kg: Some(60.0),
            saw_flux_cny_per_kg: Some(8.0),
            shielding_gas_cny_per_cylinder: Some(180.0),
            cold_work_cny_per_ton: Some(4000.0),
            tubesheet_drill_cny_per_hole: Some(18.0),
            welding_labor_cny_per_hr: Some(85.0),
            welding_duty_cycle: Some(0.45),
            rt_film_cny_each: Some(45.0),
            pt_mt_cny_per_m: Some(30.0),
            pressure_test_base_cny: Some(1800.0),
            spark_test_cny_per_m2: Some(15.0),
            vacuum_test_cny: Some(3200.0),
            pwht_cny_per_ton: Some(900.0),
            pwht_min_furnace_cny: Some(4500.0),
            carbon_paint_cny_per_m2: Some(55.0),
            stainless_pickling_cny_per_m2: Some(40.0),
            transport_distance_km: Some(300.0),
            transport_cny_per_ton_km: Some(0.8),
            oversize_transport_factor: Some(1.3),
            packing_lifting_base_cny: Some(1500.0),
            design_engineering_cny: Some(3000.0),
            gov_inspection_cny: Some(2800.0),
            overhead_rate: Some(0.12),
            profit_rate: Some(0.10),
            vat_rate: 0.13,
            saddle_use_solid_weight_override: false,
            weld_quotas: WeldProcessQuotaTable {
                smaw: SingleProcessQuota {
                    deposition_efficiency: Some(0.60),
                    deposition_rate_kg_per_hr: Some(1.4),
                    flux_to_wire_ratio: None,
                    gas_flow_l_per_min: None,
                    gas_extra_factor: None,
                },
                gtaw: SingleProcessQuota {
                    deposition_efficiency: Some(0.92),
                    deposition_rate_kg_per_hr: Some(0.8),
                    flux_to_wire_ratio: None,
                    gas_flow_l_per_min: Some(12.0),
                    gas_extra_factor: Some(1.15),
                },
                gmaw: SingleProcessQuota::default(),
                fcaw: SingleProcessQuota::default(),
                saw: SingleProcessQuota {
                    deposition_efficiency: Some(0.95),
                    deposition_rate_kg_per_hr: Some(4.5),
                    flux_to_wire_ratio: Some(1.2),
                    gas_flow_l_per_min: None,
                    gas_extra_factor: None,
                },
                gtaw_root_height_mm: Some(3.0),
                clad_transition_thickness_mm: Some(2.0),
                back_purge_gas_l_per_m: Some(25.0),
                cylinder_gas_volume_l: Some(6000.0),
            },
            groove_profile: GrooveTemplateProfile {
                root_gap_mm: Some(2.0),
                root_face_mm: Some(2.0),
                v_groove_angle_deg: Some(60.0),
                u_groove_angle_deg: Some(20.0),
                u_root_radius_mm: Some(6.0),
                cap_height_mm: Some(2.0),
                cap_extra_width_per_side_mm: Some(1.5),
                fillet_convexity_factor: Some(1.05),
            },
        }
    }

    #[test]
    fn quote14_audit_invariants_hold_on_3e_128_with_instanced_tubes() -> Result<(), FabQuoteError> {
        let doc = presets::preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);
        let profile = test_fixture_profile();

        let report = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert!(report.columns.audit_invariants_ok());
        assert!(report.columns.col01_main_material > 0.0);
        assert!(report.columns.col04_welding_consumables > 0.0);
        assert!(report.columns.col14_tax_inclusive_total > report.columns.col12_total_cost);
        // 管头焊缝必须成功读取 InstancedTubeBatch.instances.len()
        assert!(
            report
                .welds
                .seams
                .iter()
                .any(|s| s.weld_class == crate::weld_extractor::WeldClass::TubeToTubesheet)
        );
        Ok(())
    }

    /// P1-S5：报价单 HTML 必须携带 CSP meta，且用户可控的设备名称载荷必须被转义。
    #[test]
    fn quote14_printable_html_carries_csp_and_escapes_user_fields() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_3e_128_kettle_exchanger();
        doc.meta.equipment_name = r#"<script>alert('q')</script>"#.to_string();
        let scene = evaluate_document(&doc);
        let profile = test_fixture_profile();
        let report = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        let html = report.to_printable_html("示例制造单位", "示例建设单位");
        assert!(
            html.contains(r#"<meta http-equiv="Content-Security-Policy""#),
            "报价单 HTML 缺少 CSP meta"
        );
        assert!(!html.contains("<script>alert"), "设备名载荷未被转义");
        assert!(
            html.contains("&lt;script&gt;alert(&#39;q&#39;)&lt;/script&gt;"),
            "设备名应转义为 HTML 实体"
        );
        Ok(())
    }

    #[test]
    fn glass_flake_vessel_exempts_vacuum_test_fee_and_keeps_vent_hole_false()
    -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        doc.lining = LiningSpec {
            kind: LiningKind::GlassFlake,
            thickness_mm: 2.5,
            spark_test_kv: 10.0,
            vent_hole: false,
            extend_bolts: false,
        };
        let scene = evaluate_document(&doc);
        let profile = test_fixture_profile();

        let report = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        assert!(!doc.lining.vent_hole);
        assert!(!report.ndt_pwht.requires_vacuum_test);
        assert_eq!(report.ndt_pwht.vacuum_test_fee_cny, 0.0);
        assert!(report.ndt_pwht.requires_spark_test);
        assert!(report.columns.audit_invariants_ok());
        Ok(())
    }

    /// 审核 P1-S5 回归：报价单 HTML 对设备位号 / 客户名 / 公司名注入必须转义，
    /// 不得产生可执行脚本
    #[test]
    fn printable_html_escapes_script_injection_in_user_fields() -> Result<(), FabQuoteError> {
        let mut doc = presets::preset_3e_128_kettle_exchanger();
        doc.meta.equipment_tag = "<script>alert(1)</script>".to_string();
        doc.meta.client = "</script><img src=x onerror=alert(2)>".to_string();
        let scene = evaluate_document(&doc);
        let profile = test_fixture_profile();

        let report = Quote14Engine::evaluate(&doc, &scene, &profile)?;
        let html = report.to_printable_html("<script>co</script>", &doc.meta.client);
        assert!(!html.contains("<script>alert"), "设备位号注入未转义");
        assert!(
            !html.contains("</script><img"),
            "客户名逃逸出 script 上下文"
        );
        assert!(!html.contains("<img"), "客户名中的标签未转义为纯文本");
        assert!(!html.contains("<script>co"), "公司名注入未转义");
        Ok(())
    }
}
