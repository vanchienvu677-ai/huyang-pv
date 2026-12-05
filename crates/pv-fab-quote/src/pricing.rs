//! 可序列化报价单价表 (`PricingProfile`) 与焊接工艺定额表 (`WeldProcessQuotaTable`)
//!
//! **严守数据溯源红线（GEMINI.md #8 & 设计文档第 0 章）**：
//! - 所有厂内采购单价、加工工时费率、损耗率、熔敷效率与利润率字段默认均为 `None`（标注 TBD），
//!   绝不在代码中硬编码编造市场价格或厂内定额。
//! - 唯一给出默认值的经营参数为 `vat_rate: 0.13`（国家税务总局现行国内工业制造一般纳税人标准增值税率 13%，支持按合同覆写）。

use crate::groove::{GrooveParams, GrooveType};
use crate::weld_extractor::WeldProcess;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 单种焊接工艺的熔敷转换与保护气定额（全部为可配 `Option`，默认 `None` / TBD）
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub struct SingleProcessQuota {
    /// 综合损耗/熔敷转换系数 η（实际消耗 = 理论熔敷重 / η；TBD：按厂内 WPS 实测标定）
    pub deposition_efficiency: Option<f64>,
    /// 综合熔敷率（kg/h，用于计算燃弧工时与保护气消耗；TBD）
    pub deposition_rate_kg_per_hr: Option<f64>,
    /// 焊剂/焊丝质量比（仅 SAW 埋弧焊使用；TBD）
    pub flux_to_wire_ratio: Option<f64>,
    /// 焊枪正面保护气流量（L/min，仅 GTAW/GMAW/FCAW 使用；TBD）
    pub gas_flow_l_per_min: Option<f64>,
    /// 提前送气/滞后停气与试气附加系数（TBD）
    pub gas_extra_factor: Option<f64>,
}

/// 全工艺焊接定额配置表（外部 JSON / 后续 `pv-storage` SQLite 注入）
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub struct WeldProcessQuotaTable {
    /// SMAW 焊条电弧焊定额（TBD）
    pub smaw: SingleProcessQuota,
    /// GTAW 钨极氩弧焊定额（TBD）
    pub gtaw: SingleProcessQuota,
    /// GMAW 实芯气保焊定额（TBD）
    pub gmaw: SingleProcessQuota,
    /// FCAW 药芯气保焊定额（TBD）
    pub fcaw: SingleProcessQuota,
    /// SAW 埋弧焊定额（TBD）
    pub saw: SingleProcessQuota,
    /// GTAW 打底层厚度（mm；TBD，按厂内 WPS 设定）
    pub gtaw_root_height_mm: Option<f64>,
    /// 复合板过渡层厚度（mm；TBD，按 NB/T 47015 工艺卡设定）
    pub clad_transition_thickness_mm: Option<f64>,
    /// 不锈钢背面充氩单位焊缝长度耗气量（L/m；TBD）
    pub back_purge_gas_l_per_m: Option<f64>,
    /// 标准气瓶有效充装容积（L/瓶；TBD）
    pub cylinder_gas_volume_l: Option<f64>,
}

impl WeldProcessQuotaTable {
    /// 按焊接方法读取对应定额配置
    #[must_use]
    pub const fn for_process(&self, process: WeldProcess) -> &SingleProcessQuota {
        match process {
            WeldProcess::Smaw => &self.smaw,
            WeldProcess::Gtaw => &self.gtaw,
            WeldProcess::Gmaw => &self.gmaw,
            WeldProcess::Fcaw => &self.fcaw,
            WeldProcess::Saw => &self.saw,
        }
    }
}

/// 坡口几何参数模板配置
///
/// 优先使用显式配置字段；缺失的坡口标准尺寸字段（角度、间隙、钝边、U 形根部半径）
/// 自动按厚度区间查询 `pv_standards::recommend_gb985_geometry`（GB/T 985.1-2008 / 985.2-2008）。
/// 余高 `cap_height_mm` 与盖面增宽 `cap_extra_width_per_side_mm` 属于工艺参数，未配置时返回 `None`。
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, JsonSchema)]
pub struct GrooveTemplateProfile {
    /// 根部间隙 b（mm；未填时按 GB/T 985 查表）
    pub root_gap_mm: Option<f64>,
    /// 钝边高度 p（mm；未填时按 GB/T 985 查表）
    pub root_face_mm: Option<f64>,
    /// 单 V / X 坡口总角度 α（deg；未填时按 GB/T 985 查表）
    pub v_groove_angle_deg: Option<f64>,
    /// U 形坡口总角度 2β（deg；未填时按 GB/T 985 查表）
    pub u_groove_angle_deg: Option<f64>,
    /// U 形坡口根部半径 R（mm；未填时按 GB/T 985 查表）
    pub u_root_radius_mm: Option<f64>,
    /// 正面余高 h_cap（mm；TBD）
    pub cap_height_mm: Option<f64>,
    /// 盖面单边增宽 e（mm；TBD）
    pub cap_extra_width_per_side_mm: Option<f64>,
    /// 角焊缝凸度系数（TBD）
    pub fillet_convexity_factor: Option<f64>,
}

impl GrooveTemplateProfile {
    /// 依据配置与焊缝厚度构造 `GrooveParams`（缺失标准坡口尺寸自动回落 GB/T 985 查表，超出标准区间或缺工艺余高时返回 `None`）
    #[must_use]
    pub fn build_params(&self, groove_type: GrooveType, thickness_mm: f64) -> Option<GrooveParams> {
        let cap_h = self.cap_height_mm?;
        let cap_e = self.cap_extra_width_per_side_mm?;
        let lookup =
            || pv_standards::recommend_gb985_geometry(None, groove_type.gb985_key(), thickness_mm);

        match groove_type {
            GrooveType::FilletSingle | GrooveType::FilletDouble => {
                let k_conv = self.fillet_convexity_factor?;
                Some(GrooveParams::fillet(
                    groove_type == GrooveType::FilletDouble,
                    thickness_mm.max(3.0),
                    k_conv,
                ))
            }
            GrooveType::SquareI => {
                let rec = lookup();
                let root_gap_mm = self
                    .root_gap_mm
                    .or_else(|| rec.as_ref().map(|r| r.root_gap_mm))?;
                Some(GrooveParams {
                    groove_type,
                    thickness_mm,
                    root_gap_mm,
                    root_face_mm: 0.0,
                    groove_angle_deg: 0.0,
                    cap_height_mm: cap_h,
                    cap_extra_width_per_side_mm: cap_e,
                    double_sided: true,
                    back_cap_width_mm: 0.0,
                    back_cap_height_mm: cap_h,
                    front_depth_ratio: 0.5,
                    u_root_radius_mm: 0.0,
                    back_gouge_depth_mm: 0.0,
                    back_gouge_width_mm: 0.0,
                    fillet_leg_mm: 0.0,
                    fillet_convexity_factor: 1.0,
                })
            }
            GrooveType::SingleV | GrooveType::DoubleX => {
                let rec = lookup();
                let root_gap_mm = self
                    .root_gap_mm
                    .or_else(|| rec.as_ref().map(|r| r.root_gap_mm))?;
                let root_face_mm = self
                    .root_face_mm
                    .or_else(|| rec.as_ref().map(|r| r.root_face_mm))?;
                let groove_angle_deg = self
                    .v_groove_angle_deg
                    .or_else(|| rec.as_ref().map(|r| r.total_groove_angle_deg))?;
                Some(GrooveParams {
                    groove_type,
                    thickness_mm,
                    root_gap_mm,
                    root_face_mm,
                    groove_angle_deg,
                    cap_height_mm: cap_h,
                    cap_extra_width_per_side_mm: cap_e,
                    double_sided: groove_type == GrooveType::DoubleX,
                    back_cap_width_mm: 0.0,
                    back_cap_height_mm: if groove_type == GrooveType::DoubleX {
                        cap_h
                    } else {
                        0.0
                    },
                    front_depth_ratio: 0.5,
                    u_root_radius_mm: 0.0,
                    back_gouge_depth_mm: 0.0,
                    back_gouge_width_mm: 0.0,
                    fillet_leg_mm: 0.0,
                    fillet_convexity_factor: 1.0,
                })
            }
            GrooveType::SingleU | GrooveType::DoubleU => {
                let rec = lookup();
                let root_gap_mm = self
                    .root_gap_mm
                    .or_else(|| rec.as_ref().map(|r| r.root_gap_mm))?;
                let root_face_mm = self
                    .root_face_mm
                    .or_else(|| rec.as_ref().map(|r| r.root_face_mm))?;
                let groove_angle_deg = self
                    .u_groove_angle_deg
                    .or_else(|| rec.as_ref().map(|r| r.total_groove_angle_deg))?;
                let u_root_radius_mm = self
                    .u_root_radius_mm
                    .or_else(|| rec.as_ref().map(|r| r.u_root_radius_mm))?;
                Some(GrooveParams {
                    groove_type,
                    thickness_mm,
                    root_gap_mm,
                    root_face_mm,
                    groove_angle_deg,
                    cap_height_mm: cap_h,
                    cap_extra_width_per_side_mm: cap_e,
                    double_sided: groove_type == GrooveType::DoubleU,
                    back_cap_width_mm: 0.0,
                    back_cap_height_mm: if groove_type == GrooveType::DoubleU {
                        cap_h
                    } else {
                        0.0
                    },
                    front_depth_ratio: 0.5,
                    u_root_radius_mm,
                    back_gouge_depth_mm: 0.0,
                    back_gouge_width_mm: 0.0,
                    fillet_leg_mm: 0.0,
                    fillet_convexity_factor: 1.0,
                })
            }
        }
    }
}

/// 湖阳 14 列报价外部单价与费率配置表
///
/// 所有厂内单价、损耗率、工时费率与利润率字段默认均为 `None`（TBD），由厂内采购/财务台账 JSON 注入。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PricingProfile {
    /// 方案名称（如 `"湖阳2026Q4厂内报价表"`）
    pub profile_name: String,

    // --- 第 1 列：主材费 ---
    /// 碳钢板材单价（元/kg；TBD）
    pub carbon_steel_price_cny_per_kg: Option<f64>,
    /// 不锈钢板材/管材单价（元/kg；TBD）
    pub stainless_steel_price_cny_per_kg: Option<f64>,
    /// 复合板综合单价（元/kg；TBD）
    pub clad_plate_price_cny_per_kg: Option<f64>,
    /// 主材下料利用率（0 < u <= 1，如 0.85；TBD）
    pub material_utilization_ratio: Option<f64>,

    // --- 第 2 列：外购标准件及附件费 ---
    /// 外购标准法兰/锻件/垫片综合单价（元/kg；TBD）
    pub standard_part_price_cny_per_kg: Option<f64>,
    /// 标准螺栓副单价（元/套；TBD）
    pub bolt_set_price_cny_each: Option<f64>,

    // --- 第 3 列：湖阳特种防腐内衬费 ---
    /// 按内衬体系名称/代号配置的单价（元/m²；TBD，键如 `"PTFE"`, `"PFA"`, `"FEP"`, `"PO"`, `"PP/PE"`, `"Rubber"`, `"ButylRubber"`, `"GlassFlake"`）
    pub lining_price_cny_per_m2: BTreeMap<String, f64>,
    /// 管口翻边与复杂内件附加系数（如 1.0~1.2；TBD）
    pub lining_nozzle_surcharge_factor: Option<f64>,

    // --- 第 4 列：焊材与保护气费 ---
    /// 碳钢焊材单价（元/kg；TBD）
    pub carbon_weld_consumable_cny_per_kg: Option<f64>,
    /// 不锈钢焊材单价（元/kg；TBD）
    pub stainless_weld_consumable_cny_per_kg: Option<f64>,
    /// 复合板过渡层高合金焊材单价（元/kg；TBD）
    pub transition_weld_consumable_cny_per_kg: Option<f64>,
    /// 埋弧焊焊剂单价（元/kg；TBD）
    pub saw_flux_cny_per_kg: Option<f64>,
    /// 保护气单瓶价格（元/瓶；TBD）
    pub shielding_gas_cny_per_cylinder: Option<f64>,

    // --- 第 5 列：冷作与机加工费 ---
    /// 冷作铆焊吨加工费（元/吨；TBD）
    pub cold_work_cny_per_ton: Option<f64>,
    /// 管板数控钻孔单孔加工费（元/孔；TBD）
    pub tubesheet_drill_cny_per_hole: Option<f64>,

    // --- 第 6 列：焊接人工费 ---
    /// 焊工综合工时费率（元/小时；TBD）
    pub welding_labor_cny_per_hr: Option<f64>,
    /// 焊接暂载率与组对打磨系数（工时 = 燃弧工时 / 暂载率；TBD）
    pub welding_duty_cycle: Option<f64>,

    // --- 第 7 列：无损检测与检验试验费 ---
    /// RT 射线拍片单价（元/张，按 300mm 有效片长折算；TBD）
    pub rt_film_cny_each: Option<f64>,
    /// PT/MT 表面探伤单价（元/m；TBD）
    pub pt_mt_cny_per_m: Option<f64>,
    /// 耐压试验组织费（元/启用承压腔；TBD）
    pub pressure_test_base_cny: Option<f64>,
    /// 内衬高压电火花探伤单价（元/m²；TBD）
    pub spark_test_cny_per_m2: Option<f64>,
    /// 内衬抽真空全负压试验费（元/台，玻璃鳞片自动免除；TBD）
    pub vacuum_test_cny: Option<f64>,

    // --- 第 8 列：焊后热处理（PWHT）费 ---
    /// PWHT 吨价（元/吨；TBD）
    pub pwht_cny_per_ton: Option<f64>,
    /// PWHT 最低炉次起炉费（元/炉；TBD）
    pub pwht_min_furnace_cny: Option<f64>,

    // --- 第 9 列：表面处理与涂装费 ---
    /// 碳钢外表面喷砂 Sa2.5 + 油漆综合单价（元/m²；TBD）
    pub carbon_paint_cny_per_m2: Option<f64>,
    /// 不锈钢酸洗钝化综合单价（元/m²；TBD）
    pub stainless_pickling_cny_per_m2: Option<f64>,

    // --- 第 10 列：包装与运输吊装费 ---
    /// 运输里程（km；TBD）
    pub transport_distance_km: Option<f64>,
    /// 吨公里运价（元/(吨·km)；TBD）
    pub transport_cny_per_ton_km: Option<f64>,
    /// 超限大件附加系数（如超宽/超高时启用；TBD）
    pub oversize_transport_factor: Option<f64>,
    /// 包装与厂内吊装固定费（元/台；TBD）
    pub packing_lifting_base_cny: Option<f64>,

    // --- 第 11 列：设计、监检与管理费 ---
    /// 设计与工艺编制费（元/台；TBD）
    pub design_engineering_cny: Option<f64>,
    /// 特检院法定监检费（元/台，仅需监检容器计入；TBD）
    pub gov_inspection_cny: Option<f64>,
    /// 工厂管理费率（占第 1~10 列直接成本比例；TBD）
    pub overhead_rate: Option<f64>,

    // --- 第 13~14 列：利润与税率 ---
    /// 预期利润率（占第 12 列制造成本比例；TBD）
    pub profit_rate: Option<f64>,
    /// 增值税率（国家税务总局现行国内工业制造一般纳税人标准税率 13%，可按合同覆写）
    pub vat_rate: f64,

    /// 鞍座是否采用三维实体重覆盖官标重（高惠文献 42 红线开关）
    pub saddle_use_solid_weight_override: bool,
    /// 焊接工艺定额表
    pub weld_quotas: WeldProcessQuotaTable,
    /// 坡口几何参数模板
    pub groove_profile: GrooveTemplateProfile,
}

impl Default for PricingProfile {
    fn default() -> Self {
        Self {
            profile_name: "未配置单价表 (TBD)".to_string(),
            carbon_steel_price_cny_per_kg: None,
            stainless_steel_price_cny_per_kg: None,
            clad_plate_price_cny_per_kg: None,
            material_utilization_ratio: None,
            standard_part_price_cny_per_kg: None,
            bolt_set_price_cny_each: None,
            lining_price_cny_per_m2: BTreeMap::new(),
            lining_nozzle_surcharge_factor: None,
            carbon_weld_consumable_cny_per_kg: None,
            stainless_weld_consumable_cny_per_kg: None,
            transition_weld_consumable_cny_per_kg: None,
            saw_flux_cny_per_kg: None,
            shielding_gas_cny_per_cylinder: None,
            cold_work_cny_per_ton: None,
            tubesheet_drill_cny_per_hole: None,
            welding_labor_cny_per_hr: None,
            welding_duty_cycle: None,
            rt_film_cny_each: None,
            pt_mt_cny_per_m: None,
            pressure_test_base_cny: None,
            spark_test_cny_per_m2: None,
            vacuum_test_cny: None,
            pwht_cny_per_ton: None,
            pwht_min_furnace_cny: None,
            carbon_paint_cny_per_m2: None,
            stainless_pickling_cny_per_m2: None,
            transport_distance_km: None,
            transport_cny_per_ton_km: None,
            oversize_transport_factor: None,
            packing_lifting_base_cny: None,
            design_engineering_cny: None,
            gov_inspection_cny: None,
            overhead_rate: None,
            profit_rate: None,
            vat_rate: 0.13,
            saddle_use_solid_weight_override: false,
            weld_quotas: WeldProcessQuotaTable::default(),
            groove_profile: GrooveTemplateProfile::default(),
        }
    }
}

impl PricingProfile {
    /// 列出全部尚未录入的 TBD 配置项（覆盖全部 33 个 `Option<f64>` 单价/费率字段，供 UI 与审计报告透明提示）
    #[must_use]
    pub fn missing_tbd_fields(&self) -> Vec<&'static str> {
        let mut missing = Vec::new();
        let checks: [(&'static str, Option<f64>); 33] = [
            (
                "carbon_steel_price_cny_per_kg",
                self.carbon_steel_price_cny_per_kg,
            ),
            (
                "stainless_steel_price_cny_per_kg",
                self.stainless_steel_price_cny_per_kg,
            ),
            (
                "clad_plate_price_cny_per_kg",
                self.clad_plate_price_cny_per_kg,
            ),
            (
                "material_utilization_ratio",
                self.material_utilization_ratio,
            ),
            (
                "standard_part_price_cny_per_kg",
                self.standard_part_price_cny_per_kg,
            ),
            ("bolt_set_price_cny_each", self.bolt_set_price_cny_each),
            (
                "lining_nozzle_surcharge_factor",
                self.lining_nozzle_surcharge_factor,
            ),
            (
                "carbon_weld_consumable_cny_per_kg",
                self.carbon_weld_consumable_cny_per_kg,
            ),
            (
                "stainless_weld_consumable_cny_per_kg",
                self.stainless_weld_consumable_cny_per_kg,
            ),
            (
                "transition_weld_consumable_cny_per_kg",
                self.transition_weld_consumable_cny_per_kg,
            ),
            ("saw_flux_cny_per_kg", self.saw_flux_cny_per_kg),
            (
                "shielding_gas_cny_per_cylinder",
                self.shielding_gas_cny_per_cylinder,
            ),
            ("cold_work_cny_per_ton", self.cold_work_cny_per_ton),
            (
                "tubesheet_drill_cny_per_hole",
                self.tubesheet_drill_cny_per_hole,
            ),
            ("welding_labor_cny_per_hr", self.welding_labor_cny_per_hr),
            ("welding_duty_cycle", self.welding_duty_cycle),
            ("rt_film_cny_each", self.rt_film_cny_each),
            ("pt_mt_cny_per_m", self.pt_mt_cny_per_m),
            ("pressure_test_base_cny", self.pressure_test_base_cny),
            ("spark_test_cny_per_m2", self.spark_test_cny_per_m2),
            ("vacuum_test_cny", self.vacuum_test_cny),
            ("pwht_cny_per_ton", self.pwht_cny_per_ton),
            ("pwht_min_furnace_cny", self.pwht_min_furnace_cny),
            ("carbon_paint_cny_per_m2", self.carbon_paint_cny_per_m2),
            (
                "stainless_pickling_cny_per_m2",
                self.stainless_pickling_cny_per_m2,
            ),
            ("transport_distance_km", self.transport_distance_km),
            ("transport_cny_per_ton_km", self.transport_cny_per_ton_km),
            ("oversize_transport_factor", self.oversize_transport_factor),
            ("packing_lifting_base_cny", self.packing_lifting_base_cny),
            ("design_engineering_cny", self.design_engineering_cny),
            ("gov_inspection_cny", self.gov_inspection_cny),
            ("overhead_rate", self.overhead_rate),
            ("profit_rate", self.profit_rate),
        ];
        for (name, val) in checks {
            if val.is_none() {
                missing.push(name);
            }
        }
        missing
    }
}
