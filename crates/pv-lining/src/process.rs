//! 湖阳工业 8 大特种防腐内衬标准化制造工艺卡与 9 步 ITP 见证点引擎

use crate::vent_and_card::LiningDetailSupplement;
use crate::{LiningSystem, PolyolefinGrade};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 质控见证点类别（H/W/R）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum WitnessLevel {
    /// H 点：停工待检点（质检员/监检员未签字严禁转入下道工序）
    HoldPoint,
    /// W 点：见证点
    WitnessPoint,
    /// R 点：资料记录审查点
    RecordPoint,
}

/// 质控流转卡单条工序节点
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ItpStep {
    /// 步序号
    pub step_no: u32,
    /// 工序名称
    pub step_name: String,
    /// 见证级别
    pub quality_level: WitnessLevel,
    /// 检验依据标准号
    pub standard_code: String,
    /// 合格指标要求
    pub acceptance_criteria: String,
}

/// 钢基体表面预处理质检门禁结构（依据 GB/T 8923.1 Sa 2.5 / ISO 8502-3）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct SubstrateSurfacePrepGate {
    /// 喷砂除锈等级
    pub blasting_grade: String,
    /// 表面粗糙度下限 Rz（μm）
    pub roughness_rz_um_min: f64,
    /// 表面粗糙度上限 Rz（μm）
    pub roughness_rz_um_max: f64,
    /// 内壁焊缝打磨余高上限（mm）
    pub max_weld_reinforcement_mm: f64,
    /// 内部转角过渡圆角半径下限（mm）
    pub min_internal_corner_radius_r_mm: f64,
    /// 外部转角倒圆半径下限（mm）
    pub min_external_corner_radius_r_mm: f64,
    /// 表面粉尘等级
    pub max_dust_level: String,
    /// 施工环境相对湿度上限（%）
    pub max_humidity_percent: f64,
    /// 钢板高于露点温度差下限（℃）
    pub min_steel_temp_above_dew_point_c: f64,
    /// 喷砂后至涂装施工最大间隔（h）
    pub max_open_time_hours: f64,
}

impl Default for SubstrateSurfacePrepGate {
    fn default() -> Self {
        Self {
            blasting_grade: "GB/T 8923.1 Sa 2.5 级 (近白级，清除全部铁锈与氧化皮)".to_string(),
            roughness_rz_um_min: 40.0,
            roughness_rz_um_max: 70.0,
            max_weld_reinforcement_mm: 0.5,
            min_internal_corner_radius_r_mm: 8.0,
            min_external_corner_radius_r_mm: 3.0,
            max_dust_level: "ISO 8502-3 胶带法评定 ≤ 2 级".to_string(),
            max_humidity_percent: 80.0,
            min_steel_temp_above_dew_point_c: 3.0,
            max_open_time_hours: 4.0,
        }
    }
}

/// 橡胶硫化规程专用参数（HG/T 20677）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct VulcanizationCondition {
    /// 硫化蒸汽压力（MPa）
    pub steam_pressure_mpa: f64,
    /// 硫化恒温（℃）
    pub temperature_c: f64,
    /// 保温保压时间（h）
    pub holding_time_hours: f64,
    /// 降温排汽速率上限（℃/min）
    pub cooling_rate_c_min: f64,
}

/// 施工工艺与热工/化学控制规程
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct LiningCuringThermalSpec {
    /// 底涂涂刷道数与干膜厚度要求
    pub primer_coating_spec: String,
    /// 胶粘剂体系与双组分配比
    pub adhesive_mixing_ratio: String,
    /// 加热熔融/烧结烘烤温度时间曲线
    pub heating_or_baking_curve: String,
    /// 橡胶硫化条件（仅橡胶体系）
    pub vulcanization_condition: Option<VulcanizationCondition>,
    /// 鳞片胶泥多道涂抹与间隔（仅玻璃鳞片）
    pub multi_coat_interval_spec: Option<String>,
    /// 模压成型压力（仅 PFA 模压）
    pub molding_pressure_mpa: Option<f64>,
    /// 冷却定型控制方式
    pub cooling_method: String,
}

/// 关键检验指标与合格判定标准
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct LiningInspectionCriteria {
    /// 高压电火花探伤基准电压（kV）
    pub spark_test_voltage_kv: f64,
    /// 电火花探头扫描速度上限（mm/s）
    pub spark_test_speed_mm_s: f64,
    /// 电火花判定合格标准
    pub spark_test_acceptance: String,
    /// 负压试验真空度（MPa，玻璃鳞片为 0.0 免检）
    pub vacuum_test_pressure_mpa: f64,
    /// 负压保压时长（h）
    pub vacuum_test_duration_hours: f64,
    /// 负压保压允许最大压升（MPa）
    pub max_vacuum_pressure_drop_mpa: f64,
    /// 超声波测厚公差要求
    pub ultrasonic_thickness_tolerance: String,
    /// 剥离强度或划格试验要求
    pub adhesion_test_requirement: String,
    /// 通气小孔复验要求
    pub vent_hole_verification: String,
}

/// 8 大特种内衬标准化制造工艺卡主数据结构
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct LiningFabricationCard {
    /// 工艺编号，如 `HY-GY-PFA-2026-01`
    pub process_code: String,
    /// 工艺标题
    pub process_title: String,
    /// 设备位号
    pub vessel_tag: String,
    /// 材料标准全称
    pub lining_material_name: String,
    /// 体系类别
    pub lining_system_category: String,
    /// 介质最高耐温（℃）
    pub design_temperature_c: f64,
    /// 衬层名义厚度（mm）
    pub nominal_lining_thickness_mm: f64,
    /// 表面预处理质检门禁
    pub surface_prep_gate: SubstrateSurfacePrepGate,
    /// 热工与施工规程
    pub curing_thermal_spec: LiningCuringThermalSpec,
    /// 质检评定指标
    pub inspection_criteria: LiningInspectionCriteria,
    /// 专用 ITP 见证点流程（H/W/R 点）
    pub itp_steps: Vec<ItpStep>,
    /// 特殊施工注意事项与质量红线
    pub critical_quality_redlines: Vec<String>,
    /// 细部补充信息（通气检漏孔清单、分段法兰建议、翻边有效通径汇总与异常提醒；
    /// 由调用方按设备实况组装后回填，工艺卡引擎默认置 None，保持序列化向后兼容）
    #[serde(default)]
    pub detail_supplement: Option<LiningDetailSupplement>,
}

impl LiningFabricationCard {
    /// 导出紧凑 JSON
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }

    /// 导出格式化 JSON
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// 从 JSON 解析工艺卡
    pub fn from_json(json_str: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json_str)
    }
}

/// 内衬施工工艺规程（精简视图）
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, JsonSchema)]
pub struct LiningProcessSpec {
    pub process_code: String,
    pub process_title: String,
    pub lining_material: String,
    pub substrate_surface_prep: String,
    pub heating_or_adhesive_spec: String,
    pub welding_or_molding_spec: String,
    pub spark_test_voltage_kv: f64,
    pub spark_test_speed_mm_s: f64,
    pub vacuum_test_pressure_mpa: f64,
    pub vacuum_test_duration_hours: f64,
    pub special_instructions: Vec<String>,
}

/// 湖阳特种内衬工艺卡生成引擎
pub struct LiningProcessEngine;

impl LiningProcessEngine {
    /// 根据内衬体系生成施工工艺规程
    #[must_use]
    pub fn build_spec(lining: &LiningSystem) -> Option<LiningProcessSpec> {
        match lining {
            LiningSystem::None => None,
            LiningSystem::PfaMolded {
                thickness_mm,
                spark_voltage_kv,
                ..
            } => Some(LiningProcessSpec {
                process_code: "HY-GY-PFA-2026-01".to_string(),
                process_title: "电子级高纯 PFA 模压衬里制造检验工艺规程".to_string(),
                lining_material: format!("{thickness_mm:.1}mm 电子级/高纯 PFA 模压衬层"),
                substrate_surface_prep: "喷砂除锈等级达到 GB/T 8923.1 Sa 2.5 级，粗糙度 Rz 40~70μm；内壁焊缝打磨余高 ≤ 0.3mm 且圆滑过渡；转角圆角 R ≥ 8mm".to_string(),
                heating_or_adhesive_spec: "等静压加热模压成型，温度精准控制在 360~380℃，保压冷却定型".to_string(),
                welding_or_molding_spec: "整体等静压模压/模压紧衬，法兰一体外翻模压成型，无纵向环向拼缝".to_string(),
                spark_test_voltage_kv: *spark_voltage_kv,
                spark_test_speed_mm_s: 100.0,
                vacuum_test_pressure_mpa: -0.098,
                vacuum_test_duration_hours: 24.0,
                special_instructions: vec![
                    "【质量红线】高压电火花检测必须 100% 全覆盖探伤，零针孔、零击穿；严禁单点停留超 2 秒以防击穿衬层".to_string(),
                    "【负压测试】设备抽真空至 -0.098 MPa，保压 24 小时，内壁衬板严禁鼓包、脱层、塌陷，残余变形为零".to_string(),
                    "【法兰翻边】所有管口及人孔法兰密封面，翻边成型必须完整平服，密封面厚度减薄率 ≤ 15%".to_string(),
                    "【排气孔检查】检查所有壳体通气孔 (Vent Hole)，确保通气孔 100% 畅通有效".to_string(),
                ],
            }),
            LiningSystem::FepLined {
                thickness_mm,
                is_welded_sheet,
                adhesive_type,
                spark_voltage_kv,
            } => {
                let (title, vac_p, dur) = if *is_welded_sheet {
                    ("FEP 氟塑料板热熔焊接衬里制造工艺规程", -0.090, 12.0)
                } else {
                    ("FEP (F46) 紧衬贴衬/套衬制造检验工艺规程", -0.098, 24.0)
                };
                Some(LiningProcessSpec {
                    process_code: "HY-GY-FEP-2026-01".to_string(),
                    process_title: title.to_string(),
                    lining_material: format!("{thickness_mm:.1}mm FEP (F46) 氟塑料衬层"),
                    substrate_surface_prep: "喷砂除锈达到 Sa 2.5 级，粗糙度 Rz 40~70μm；内壁焊缝打磨余高 ≤ 0.5mm；内转角 R ≥ 6mm".to_string(),
                    heating_or_adhesive_spec: format!("采用 {adhesive_type}，双面均匀涂刷，常温或加温固化排气"),
                    welding_or_molding_spec: "板材对缝打 60° V型坡口；采用 FEP 专用焊条热风焊，风温 300~330℃，焊速 100~150mm/min".to_string(),
                    spark_test_voltage_kv: *spark_voltage_kv,
                    spark_test_speed_mm_s: 100.0,
                    vacuum_test_pressure_mpa: vac_p,
                    vacuum_test_duration_hours: dur,
                    special_instructions: vec![
                        "【电火花检测】100% 表面高压电火花探伤，重点检查焊条熔焊焊缝与翻边根部".to_string(),
                        "【翻边成型】密封面平服光洁，无气泡折痕".to_string(),
                    ],
                })
            }
            LiningSystem::RotomoldedPolyolefin {
                grade,
                thickness_mm,
                spark_voltage_kv,
            } => {
                let (grade_name, code, vac_p, max_temp_str) = match grade {
                    PolyolefinGrade::Po => ("PO 聚烯烃", "HY-GY-PO-2026-01", -0.095, "100℃"),
                    PolyolefinGrade::Pp => ("PP 聚丙烯", "HY-GY-PP-2026-01", -0.090, "110℃"),
                    PolyolefinGrade::Hdpe => ("HDPE 高密度聚乙烯", "HY-GY-PE-2026-01", -0.090, "70℃"),
                };
                Some(LiningProcessSpec {
                    process_code: code.to_string(),
                    process_title: format!("滚塑 {grade_name} 无缝整体衬里制造工艺规程"),
                    lining_material: format!(
                        "{thickness_mm:.1}mm 滚塑专用 {grade_name} 树脂粉料 (耐温 {max_temp_str})"
                    ),
                    substrate_surface_prep: "喷砂除锈 Sa 2.5 级，粗糙度 Rz 40~70μm，内壁焊缝满焊打磨平整 (余高 ≤ 0.5mm)，转角 R ≥ 10mm".to_string(),
                    heating_or_adhesive_spec: "大型滚塑热风循环炉三维双轴旋转加热塑化，炉温 210~230℃".to_string(),
                    welding_or_molding_spec: "无焊缝一体滚塑成型，风冷梯度降温，防止收缩内应力".to_string(),
                    spark_test_voltage_kv: *spark_voltage_kv,
                    spark_test_speed_mm_s: 100.0,
                    vacuum_test_pressure_mpa: vac_p,
                    vacuum_test_duration_hours: 8.0,
                    special_instructions: vec![
                        "整体无缝成型，厚度均匀公差 ±10%".to_string(),
                        "高压电火花 100% 扫查探伤零穿透".to_string(),
                    ],
                })
            }
            LiningSystem::SingleLayerAcidRubber {
                rubber_type,
                thickness_mm,
                spark_voltage_kv,
            } => Some(LiningProcessSpec {
                process_code: "HG/T 20677-SR-2026".to_string(),
                process_title: format!("单层耐酸橡胶衬里 ({rubber_type}) 施工与硫化规程"),
                lining_material: format!("{thickness_mm:.1}mm 单层耐酸橡胶板 ({rubber_type})"),
                substrate_surface_prep: "喷砂除锈 Sa 2.5 级，粗糙度 Rz 40~70μm；焊缝余高 ≤ 0.5mm；内转角 R ≥ 6mm".to_string(),
                heating_or_adhesive_spec: "涂刷专用氯丁底胶与贴胶两遍，晾置达指触干后贴合".to_string(),
                welding_or_molding_spec: "胶板斜度搭接 30~50mm，手压辊自中心向外滚压排除气泡；硫化罐饱和蒸汽 145±2℃ 0.38MPa 恒温 3h".to_string(),
                spark_test_voltage_kv: *spark_voltage_kv,
                spark_test_speed_mm_s: 100.0,
                vacuum_test_pressure_mpa: -0.085,
                vacuum_test_duration_hours: 6.0,
                special_instructions: vec![
                    "搭接拼缝紧密，无翘边与气泡".to_string(),
                    "硫化后检测硬度 Shore A 60~75，电火花探伤零漏电".to_string(),
                ],
            }),
            LiningSystem::DualLayerCompositeRubber {
                soft_layer_mm,
                hard_layer_mm,
                spark_voltage_kv,
            } => Some(LiningProcessSpec {
                process_code: "HG/T 20677-DR-2026".to_string(),
                process_title: "双层硬胶/软胶复合双层橡胶衬里 (3+3mm) 施工规程".to_string(),
                lining_material: format!(
                    "{soft_layer_mm:.1}mm 软胶缓冲底衬 + {hard_layer_mm:.1}mm 硬胶耐蚀面层 (总厚度 {:.1}mm)",
                    soft_layer_mm + hard_layer_mm
                ),
                substrate_surface_prep: "喷砂除锈 Sa 2.5 级，粗糙度 Rz 40~70μm；内壁焊缝打磨余高 ≤ 0.5mm；内转角过渡 R ≥ 8mm".to_string(),
                heating_or_adhesive_spec: "底层软胶专用底胶涂覆 2 遍；层间过渡胶浆涂覆；硫化罐 145℃ 0.40MPa 蒸汽硫化 4h".to_string(),
                welding_or_molding_spec: "底层与面层拼缝错开 ≥ 100mm；底层搭接 30mm，面层搭接 50mm；压辊充分滚压".to_string(),
                spark_test_voltage_kv: *spark_voltage_kv,
                spark_test_speed_mm_s: 100.0,
                vacuum_test_pressure_mpa: -0.095,
                vacuum_test_duration_hours: 12.0,
                special_instructions: vec![
                    "【错缝红线】底层软胶与面层硬胶所有拼缝，上下层错开间距必须严格 ≥ 100mm".to_string(),
                    "【共硫化】底层与面层共硫化一体成型，面层肖氏硬度 Shore D ≥ 65".to_string(),
                ],
            }),
            LiningSystem::ButylRubberIir {
                thickness_mm,
                spark_voltage_kv,
            } => Some(LiningProcessSpec {
                process_code: "HG/T 20677-IIR-2026".to_string(),
                process_title: "丁基橡胶 (IIR) 高气密衬里施工规程".to_string(),
                lining_material: format!("{thickness_mm:.1}mm 优质丁基橡胶 (IIR) 胶板"),
                substrate_surface_prep: "喷砂除锈 Sa 2.5 级，粗糙度 Rz 40~70μm；焊缝打磨余高 ≤ 0.5mm；内转角 R ≥ 6mm".to_string(),
                heating_or_adhesive_spec: "专用丁基胶水常温涂刷两道，加压排气赶净残留空气".to_string(),
                welding_or_molding_spec: "胶板 40mm 斜边搭接，硫化罐 152℃ 0.45MPa 加压蒸汽硫化 5h".to_string(),
                spark_test_voltage_kv: *spark_voltage_kv,
                spark_test_speed_mm_s: 100.0,
                vacuum_test_pressure_mpa: -0.092,
                vacuum_test_duration_hours: 12.0,
                special_instructions: vec![
                    "极低气体与水分渗透率，耐氧化性介质优异".to_string(),
                    "电火花探伤全检零针孔，负压保压无脱层".to_string(),
                ],
            }),
            LiningSystem::GlassFlakeVinylEster {
                thickness_mm,
                resin_base,
                flake_content_percent,
                spark_voltage_kv,
            } => Some(LiningProcessSpec {
                process_code: "HG/T 2640-GF-2026".to_string(),
                process_title: "高温乙烯基重防腐玻璃鳞片胶泥施工规程".to_string(),
                lining_material: format!(
                    "{thickness_mm:.1}mm 级乙烯基酯玻璃鳞片胶泥 ({resin_base}，鳞片含量 {flake_content_percent:.0}%)"
                ),
                substrate_surface_prep: "粗化喷砂 Sa 2.5 级，粗糙度 Rz 40~70μm；焊缝圆滑过渡余高 ≤ 0.8mm；转角 R ≥ 5mm；【红线】原位抹涂胶泥，严禁开通气排气孔！".to_string(),
                heating_or_adhesive_spec: "底涂封闭底漆 1 道 (干膜 30~50μm)；室温 15~30℃ 施工，相对湿度 ≤ 80%".to_string(),
                welding_or_molding_spec: "镘抹 2~3 道鳞片胶泥并定向消泡压辊；层间间隔 4~12h；面涂耐蚀面漆 1 道封孔封闭".to_string(),
                spark_test_voltage_kv: *spark_voltage_kv,
                spark_test_speed_mm_s: 80.0,
                vacuum_test_pressure_mpa: 0.0,
                vacuum_test_duration_hours: 0.0,
                special_instructions: vec![
                    "【迷宫效应】玻璃鳞片必须在滚压下沿基体表面平行定向排列，形成层叠迷宫抗渗透屏障".to_string(),
                    "【排气孔豁免】原位整体抹涂体系，严禁在壳体上开设通气排气孔，免除抽真空负压试验".to_string(),
                    "【附着力要求】拉拔法附着力试验 ≥ 6.0 MPa，高压电火花零针孔".to_string(),
                ],
            }),
            LiningSystem::PtfeSheetBonded {
                thickness_mm,
                adhesive_type,
                spark_voltage_kv,
            } => Some(LiningProcessSpec {
                process_code: "HY-GY-BC-2026-01".to_string(),
                process_title: "钢衬四氟 (PTFE 钠化板贴衬+PFA热风焊) 制造检验工艺规程".to_string(),
                lining_material: format!("{thickness_mm:.1}mm 优质悬浮 PTFE 单面钠化板 + PFA 焊条"),
                substrate_surface_prep: "内壁焊缝打磨余高 ≤ 0.5mm 且圆滑过渡；转角圆角 R ≥ 6mm；喷砂除锈等级达到 GB/T 8923.1 Sa 2.5 级，粗糙度 Rz 40~70μm".to_string(),
                heating_or_adhesive_spec: format!("采用 {adhesive_type}，双面均匀涂刷，胶层固化温度 20~25℃，加压排气赶尽气泡"),
                welding_or_molding_spec: "板材对缝打 60° V型坡口；采用 PFA 高纯度焊条进行多道热风挤出焊；风温 360~380℃，焊枪移动速度 100~150mm/min".to_string(),
                spark_test_voltage_kv: *spark_voltage_kv,
                spark_test_speed_mm_s: 100.0,
                vacuum_test_pressure_mpa: -0.098,
                vacuum_test_duration_hours: 24.0,
                special_instructions: vec![
                    "【质量红线】高压电火花检测必须 100% 全覆盖探伤，零针孔、零击穿；严禁单点停留超 2 秒".to_string(),
                    "【负压测试】设备抽真空至 -0.098 MPa，保压 24 小时，内壁衬板严禁鼓包、脱层、塌陷".to_string(),
                    "【排气孔检查】检查所有壳体通气孔 (Vent Hole)，确保通气孔畅通且未被胶水堵死".to_string(),
                ],
            }),
            LiningSystem::PtfeMoldedTight {
                thickness_mm,
                max_vacuum_mpa,
                spark_voltage_kv,
            } => Some(LiningProcessSpec {
                process_code: "HY-GY-PTFE-2026-01".to_string(),
                process_title: "钢衬四氟 (PTFE 等静压/模压紧衬) 制造检验工艺规程".to_string(),
                lining_material: format!("{thickness_mm:.1}mm 等静压高致密 PTFE 衬套/衬里管"),
                substrate_surface_prep: "钢壳内表面 Sa 2.5 喷砂除锈，粗糙度 Rz 40~70μm；转角 R ≥ 6mm；内壁光滑无毛刺、飞溅，焊缝余高 ≤ 0.5mm".to_string(),
                heating_or_adhesive_spec: "过盈套装加热装配或冷拔收缩拉入法，内衬套与钢壳过盈贴合".to_string(),
                welding_or_molding_spec: "法兰翻边加热至 350~370℃ 恒温，专用模具水冷保压翻边成型".to_string(),
                spark_test_voltage_kv: *spark_voltage_kv,
                spark_test_speed_mm_s: 100.0,
                vacuum_test_pressure_mpa: *max_vacuum_mpa,
                vacuum_test_duration_hours: 12.0,
                special_instructions: vec![
                    "耐强腐蚀与耐负压性能优异，全负压 -0.098 MPa 考验内衬结合牢固度".to_string(),
                    "高压电火花全数检测试验，重点检测翻边根部及焊口".to_string(),
                ],
            }),
        }
    }

    /// 生成标准化内衬制造工艺卡 `LiningFabricationCard`
    #[must_use]
    pub fn generate_fabrication_card(
        vessel_tag: &str,
        lining: &LiningSystem,
    ) -> Option<LiningFabricationCard> {
        let spec = Self::build_spec(lining)?;

        let prep_gate = SubstrateSurfacePrepGate {
            min_internal_corner_radius_r_mm: lining.min_corner_radius_r_mm(),
            max_weld_reinforcement_mm: lining.max_internal_weld_height_mm(),
            ..Default::default()
        };

        let vulcan_opt = match lining {
            LiningSystem::DualLayerCompositeRubber { .. } => Some(VulcanizationCondition {
                steam_pressure_mpa: 0.40,
                temperature_c: 145.0,
                holding_time_hours: 4.0,
                cooling_rate_c_min: 1.2,
            }),
            LiningSystem::SingleLayerAcidRubber { .. } => Some(VulcanizationCondition {
                steam_pressure_mpa: 0.38,
                temperature_c: 145.0,
                holding_time_hours: 3.0,
                cooling_rate_c_min: 1.5,
            }),
            LiningSystem::ButylRubberIir { .. } => Some(VulcanizationCondition {
                steam_pressure_mpa: 0.45,
                temperature_c: 152.0,
                holding_time_hours: 5.0,
                cooling_rate_c_min: 1.0,
            }),
            _ => None,
        };

        let curing_thermal = LiningCuringThermalSpec {
            primer_coating_spec: spec.heating_or_adhesive_spec.clone(),
            adhesive_mixing_ratio: "双组分改性环氧胶泥 A:B = 100:25 (质量比，按胶厂批号复核)"
                .to_string(),
            heating_or_baking_curve: spec.welding_or_molding_spec.clone(),
            vulcanization_condition: vulcan_opt,
            multi_coat_interval_spec: matches!(lining, LiningSystem::GlassFlakeVinylEster { .. })
                .then(|| "鳞片胶泥分 2~3 道抹涂，层间间隔 4~12 小时".to_string()),
            molding_pressure_mpa: matches!(lining, LiningSystem::PfaMolded { .. }).then_some(15.0),
            cooling_method: "梯度阶梯降温控制，降温速率 ≤ 1.5 ℃/min".to_string(),
        };

        let inspection_crit = LiningInspectionCriteria {
            spark_test_voltage_kv: spec.spark_test_voltage_kv,
            spark_test_speed_mm_s: spec.spark_test_speed_mm_s,
            spark_test_acceptance: "100% 表面连续扫查探伤，零针孔、零击穿".to_string(),
            vacuum_test_pressure_mpa: spec.vacuum_test_pressure_mpa,
            vacuum_test_duration_hours: spec.vacuum_test_duration_hours,
            max_vacuum_pressure_drop_mpa: 0.001,
            ultrasonic_thickness_tolerance: "厚度公差 -5% ~ +15%，转角减薄率 ≤ 15%".to_string(),
            adhesion_test_requirement: "剥离附着力 ≥ 5.0 N/mm (胶板) 或 拉开强度 ≥ 6.0 MPa (胶泥)"
                .to_string(),
            vent_hole_verification: if lining.requires_vent_holes() {
                "所有壳体通气小孔 (Vent Hole) 100% 压缩空气吹扫畅通有效".to_string()
            } else {
                "涂抹胶泥整体成型，严禁并免除通气孔开孔".to_string()
            },
        };

        let mut itp = Vec::new();
        Self::append_itp_steps(lining, &mut itp);

        Some(LiningFabricationCard {
            process_code: spec.process_code,
            process_title: spec.process_title,
            vessel_tag: vessel_tag.to_string(),
            lining_material_name: spec.lining_material,
            lining_system_category: lining.name().to_string(),
            design_temperature_c: lining.max_temperature_c(),
            nominal_lining_thickness_mm: lining.thickness_mm(),
            surface_prep_gate: prep_gate,
            curing_thermal_spec: curing_thermal,
            inspection_criteria: inspection_crit,
            itp_steps: itp,
            critical_quality_redlines: spec.special_instructions,
            detail_supplement: None,
        })
    }

    /// 注入 9 步全闭环内衬防腐专用 ITP 见证节点（含 4 大核心 H 点）
    pub fn append_itp_steps(lining: &LiningSystem, itp_steps: &mut Vec<ItpStep>) {
        let Some(spec) = Self::build_spec(lining) else {
            return;
        };

        let vent_criteria = if lining.requires_vent_holes() {
            "压缩空气吹扫，保证通气小孔 100% 畅通且无金属毛刺焊渣堵塞".to_string()
        } else {
            "【玻璃鳞片红线】核验壳体未开设通气小孔".to_string()
        };

        let vac_step_name = if lining.requires_negative_pressure_test() {
            format!(
                "设备全负压试验 ({:.3} MPa 抽真空保压)",
                spec.vacuum_test_pressure_mpa
            )
        } else {
            "负压试验豁免确认（原位抹涂玻璃鳞片免检）".to_string()
        };
        let vac_criteria = if lining.requires_negative_pressure_test() {
            format!(
                "真空度达到 {:.3} MPa，保压 {:.1} 小时，压升 ≤ 0.001 MPa，内衬层零鼓包、零塌陷、零脱落",
                spec.vacuum_test_pressure_mpa, spec.vacuum_test_duration_hours
            )
        } else {
            "原位抹涂胶泥体系免除抽真空负压试验，改以拉拔附着力 ≥ 6.0 MPa 替代确认".to_string()
        };

        let entries = [
            (
                "内衬基体表面预处理及几何门禁验收".to_string(),
                WitnessLevel::HoldPoint,
                "GB/T 8923.1 / GB/T 150.4".to_string(),
                spec.substrate_surface_prep,
            ),
            (
                "壳体通气排气孔 (Vent Hole) 核验".to_string(),
                WitnessLevel::WitnessPoint,
                "工艺卡 / 设计图样".to_string(),
                vent_criteria,
            ),
            (
                "基体底涂涂刷与施工环境温湿度监测".to_string(),
                WitnessLevel::WitnessPoint,
                spec.process_code.clone(),
                "相对湿度 ≤ 80%，钢板表面温度高于露点至少 3℃，底涂涂刷厚度达标无漏涂".to_string(),
            ),
            (
                "内衬主层施工及拼缝空间避让检查".to_string(),
                WitnessLevel::WitnessPoint,
                "工艺规程 / 焊缝避让规范".to_string(),
                format!(
                    "{}，{}；内衬拼缝与母材焊缝间距 ≥ 50mm (优选 ≥ 100mm)，双层橡胶错缝 ≥ 100mm",
                    spec.heating_or_adhesive_spec, spec.welding_or_molding_spec
                ),
            ),
            (
                "烘烤/硫化/熔融/固化温控曲线记录审查".to_string(),
                WitnessLevel::RecordPoint,
                "热工控制规范".to_string(),
                "自动温控记录仪曲线完整，升温速率、恒温时间与降温速率严格符合工艺规程".to_string(),
            ),
            (
                format!(
                    "内衬高压电火花针孔探伤 ({:.1}kV 100%全检)",
                    spec.spark_test_voltage_kv
                ),
                WitnessLevel::HoldPoint,
                "GB/T 23711.1 / HG/T 20677".to_string(),
                format!(
                    "测试电压 {:.1} kV，移动速度 ≤ {:.0} mm/s，100% 表面探伤零针孔、零击穿",
                    spec.spark_test_voltage_kv, spec.spark_test_speed_mm_s
                ),
            ),
            (
                "衬层膜厚测定与结合强度复验".to_string(),
                WitnessLevel::WitnessPoint,
                "GB/T 23711.2 / HG/T 20677".to_string(),
                "超声波测厚在公差范围内，转角减薄率 ≤ 15%；试板附着力试验达标".to_string(),
            ),
            (
                vac_step_name,
                WitnessLevel::HoldPoint,
                "HG/T 20677-2013 / 工艺要求".to_string(),
                vac_criteria,
            ),
            (
                "法兰翻边密封面尺寸及排气孔畅通复验".to_string(),
                WitnessLevel::HoldPoint,
                "图样设计要求".to_string(),
                "密封面平整光洁无气泡折痕，翻边厚度符合要求，通气小孔复验合格".to_string(),
            ),
        ];

        for (step_no, (step_name, quality_level, standard_code, acceptance_criteria)) in
            (itp_steps.len() as u32 + 1..).zip(entries)
        {
            itp_steps.push(ItpStep {
                step_no,
                step_name,
                quality_level,
                standard_code,
                acceptance_criteria,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_systems_generate_valid_cards_and_9_itp_steps() -> Result<(), String> {
        let cases = [
            (
                LiningSystem::PfaMolded {
                    thickness_mm: 4.5,
                    is_electronic_grade: true,
                    spark_voltage_kv: 15.0,
                },
                "HY-GY-PFA-2026-01",
            ),
            (
                LiningSystem::FepLined {
                    thickness_mm: 3.0,
                    is_welded_sheet: false,
                    adhesive_type: "高温环氧".to_string(),
                    spark_voltage_kv: 12.0,
                },
                "HY-GY-FEP-2026-01",
            ),
            (
                LiningSystem::RotomoldedPolyolefin {
                    grade: PolyolefinGrade::Po,
                    thickness_mm: 5.0,
                    spark_voltage_kv: 15.0,
                },
                "HY-GY-PO-2026-01",
            ),
            (
                LiningSystem::RotomoldedPolyolefin {
                    grade: PolyolefinGrade::Pp,
                    thickness_mm: 4.5,
                    spark_voltage_kv: 12.0,
                },
                "HY-GY-PP-2026-01",
            ),
            (
                LiningSystem::SingleLayerAcidRubber {
                    rubber_type: "耐酸天然胶".to_string(),
                    thickness_mm: 4.0,
                    spark_voltage_kv: 10.0,
                },
                "HG/T 20677-SR-2026",
            ),
            (
                LiningSystem::DualLayerCompositeRubber {
                    soft_layer_mm: 3.0,
                    hard_layer_mm: 3.0,
                    spark_voltage_kv: 6.0,
                },
                "HG/T 20677-DR-2026",
            ),
            (
                LiningSystem::ButylRubberIir {
                    thickness_mm: 4.0,
                    spark_voltage_kv: 12.0,
                },
                "HG/T 20677-IIR-2026",
            ),
            (
                LiningSystem::GlassFlakeVinylEster {
                    thickness_mm: 2.5,
                    resin_base: "酚醛乙烯基".to_string(),
                    flake_content_percent: 25.0,
                    spark_voltage_kv: 10.0,
                },
                "HG/T 2640-GF-2026",
            ),
        ];

        for (sys, expected_code) in cases {
            let card = LiningProcessEngine::generate_fabrication_card("V-TEST", &sys)
                .ok_or_else(|| format!("工艺卡生成失败: {expected_code}"))?;
            assert_eq!(card.process_code, expected_code);
            assert_eq!(card.itp_steps.len(), 9);
            let h_count = card
                .itp_steps
                .iter()
                .filter(|s| s.quality_level == WitnessLevel::HoldPoint)
                .count();
            assert_eq!(h_count, 4);

            let json = card.to_json_pretty().map_err(|e| e.to_string())?;
            let roundtrip = LiningFabricationCard::from_json(&json).map_err(|e| e.to_string())?;
            assert_eq!(card, roundtrip);
        }
        Ok(())
    }

    #[test]
    fn rubber_vulcanization_and_glass_flake_exemption() -> Result<(), String> {
        let dual = LiningSystem::DualLayerCompositeRubber {
            soft_layer_mm: 3.0,
            hard_layer_mm: 3.0,
            spark_voltage_kv: 15.0,
        };
        let card = LiningProcessEngine::generate_fabrication_card("V-DR", &dual)
            .ok_or("双层橡胶工艺卡缺失")?;
        let vul = card
            .curing_thermal_spec
            .vulcanization_condition
            .ok_or("双层橡胶必须有硫化参数")?;
        assert_eq!(vul.temperature_c, 145.0);
        assert_eq!(vul.steam_pressure_mpa, 0.40);
        assert_eq!(vul.holding_time_hours, 4.0);

        let gf = LiningSystem::GlassFlakeVinylEster {
            thickness_mm: 2.5,
            resin_base: "酚醛乙烯基".to_string(),
            flake_content_percent: 25.0,
            spark_voltage_kv: 10.0,
        };
        let gf_card = LiningProcessEngine::generate_fabrication_card("V-GF", &gf)
            .ok_or("玻璃鳞片工艺卡缺失")?;
        assert!(
            gf_card
                .curing_thermal_spec
                .vulcanization_condition
                .is_none()
        );
        assert!(
            gf_card
                .curing_thermal_spec
                .multi_coat_interval_spec
                .is_some()
        );
        assert!(
            gf_card
                .inspection_criteria
                .vent_hole_verification
                .contains("免除通气孔")
        );
        Ok(())
    }
}
