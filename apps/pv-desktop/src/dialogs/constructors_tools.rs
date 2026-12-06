//! 工具类弹窗构造器（管口表工作台 / 公式计算器 / 自定义计算器，自 constructors.rs 拆出）

use super::*;

impl ActiveDialog {
    /// 新建统一「管口表管理工作台」弹窗（票 4 T4-B：合并批量管口导入 + 管口表双向联动）
    #[must_use]
    pub fn new_nozzle_workbench(doc: &pv_model::PvDocument, di_mm: f64, tab: usize) -> Self {
        /// 预置行包装为解析行（标注全默认 = 全部显式值，不标默认/推断）
        fn preset_row(spec: BatchNozzleSpec) -> pv_engine::BatchNozzleRowParsed {
            pv_engine::BatchNozzleRowParsed {
                spec,
                annotations: pv_engine::BatchNozzleRowAnnotations::default(),
            }
        }
        let proj = (di_mm * 0.5 + 320.0).max(650.0);
        Self::NozzleWorkbench {
            schedule_rows: extract_nozzle_schedule(doc),
            new_rows: vec![
                preset_row(BatchNozzleSpec {
                    name: "N1(进料)".to_string(),
                    dn_mm: 150.0,
                    projection_mm: proj,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 500.0,
                    angle_deg: 0.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    material: "Q345R".to_string(),
                    flange_spec: NozzleFlangeSpec::default(),
                }),
                preset_row(BatchNozzleSpec {
                    name: "N2(出料)".to_string(),
                    dn_mm: 150.0,
                    projection_mm: proj,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 1400.0,
                    angle_deg: 180.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    material: "Q345R".to_string(),
                    flange_spec: NozzleFlangeSpec::default(),
                }),
                preset_row(BatchNozzleSpec {
                    name: "L1(液位)".to_string(),
                    dn_mm: 80.0,
                    projection_mm: proj - 40.0,
                    wall_thickness_mm: 6.0,
                    axial_offset_mm: 950.0,
                    angle_deg: 90.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    material: "20#".to_string(),
                    flange_spec: NozzleFlangeSpec::default(),
                }),
            ],
            csv_paste: "位号,DN,外伸H,壁厚,轴向距,方位角,补强1/0,PN,材料,法兰标准,型式,密封面\nV1,80,950,6,300,0,0,1.6,20#,HG/T 20592-2009,WN,RF\nD1,100,950,8,1700,180,0,1.6,20#,HG/T 20592-2009,SO,RF".to_string(),
            csv_file_path: crate::default_output_file_path("nozzles.csv"),
            precheck: tools::nozzle_workbench::NozzleCsvPrecheck::default(),
            tab: tab.min(1),
            last_outcome: String::new(),
        }
    }

    /// 新建统一「工程计算器」弹窗——初始停在「标准公式计算书」页签
    #[must_use]
    pub fn new_formula_calculator(report: pv_engine::FormulaReport, decimals: usize) -> Self {
        Self::EngineeringCalculator {
            active_tab: 0,
            report: Some(report),
            math_mode: true,
            decimals,
            export_hint: String::new(),
            custom_title: "圆筒内压计算厚度".to_string(),
            custom_expr: "P * D / (2 * S * phi - P) + C".to_string(),
            custom_unit: "mm".to_string(),
            custom_vars: vec![
                ("P".to_string(), 1.6),
                ("D".to_string(), 1200.0),
                ("S".to_string(), 170.0),
                ("phi".to_string(), 1.0),
                ("C".to_string(), 2.8),
            ],
        }
    }

    /// 新建统一「工程计算器」弹窗——初始停在「自定义表达式」页签
    #[must_use]
    pub fn new_custom_calculator(
        custom_title: String,
        custom_expr: String,
        custom_unit: String,
        custom_vars: Vec<(String, f64)>,
    ) -> Self {
        Self::EngineeringCalculator {
            active_tab: 1,
            report: None,
            math_mode: true,
            decimals: 3,
            export_hint: String::new(),
            custom_title,
            custom_expr,
            custom_unit,
            custom_vars,
        }
    }
}
