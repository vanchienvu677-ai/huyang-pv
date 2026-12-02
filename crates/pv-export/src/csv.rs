//! 技术特性表统一行模型与 CSV 导出（v2.4.0 票2 T5）
//!
//! Word / Excel / CSV 三种导出共用 [`TechSpecTable`]：字段一律由
//! `ProjectMeta` 的 typed accessor（`TechSpecKey`）与 `EvaluatedScene` / `ExportTechSummary`
//! 取值，覆盖设计参数区与制造检验要求区全部行，避免三种格式各写一套字段清单而漂移。
//! 纯 Rust 实现，无 GUI / 网络依赖。

use crate::dto::{ExportReport, ExportStats, ExportTechSummary};
use crate::error::ExportError;
use pv_kernel::EvaluatedScene;
use pv_model::{PvDocument, TechSpecKey};
use std::path::Path;

/// 技术特性表单行（左列为项目名，右列为值）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechSpecRow {
    /// 项目名（图面左列 / CSV 第一列）
    pub label: String,
    /// 值（图面右列 / CSV 第二列）；缺失数据留空，不编造数值
    pub value: String,
    /// 是否为纯数值文本（决定 Times New Roman 字体）
    pub numeric: bool,
}

impl TechSpecRow {
    /// 构造一行并按内容判定数字字体（`0.60 / 0.80` 也算数值）
    #[must_use]
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> Self {
        let value = value.into();
        let numeric = is_numeric_text(&value);
        Self {
            label: label.into(),
            value,
            numeric,
        }
    }
}

/// 纯数值（含双腔 `a / b` 写法）判定，供 OOXML 数字字体选择使用
#[must_use]
pub fn is_numeric_text(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return false;
    }
    trimmed
        .split('/')
        .all(|part| part.trim().parse::<f64>().is_ok())
}

/// 技术特性表两区数据（设计参数区 + 制造检验要求区）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TechSpecTable {
    /// 表格标题
    pub title: String,
    /// 设计参数区行
    pub design_rows: Vec<TechSpecRow>,
    /// 制造检验要求区行
    pub inspection_rows: Vec<TechSpecRow>,
}

impl TechSpecTable {
    /// 从文档、场景与法定划类摘要构造全字段技术特性表
    #[must_use]
    pub fn from_document(
        doc: &PvDocument,
        scene: &EvaluatedScene,
        tech: Option<&ExportTechSummary>,
    ) -> Self {
        let meta = &doc.meta;
        let extra = |key: &str| {
            meta.extra_params
                .get(key)
                .map(|s| s.trim().to_string())
                .unwrap_or_default()
        };
        let typed = |key: TechSpecKey| meta.tech_spec_value_text(key).unwrap_or_default();
        let atm = meta.design_pressure_a_mpa <= 0.0;

        let mut shell_mats: Vec<String> = Vec::new();
        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                let mat = mc.material.trim();
                if !mat.is_empty() && !shell_mats.iter().any(|m| m.as_str() == mat) {
                    shell_mats.push(mat.to_string());
                }
            }
        }
        shell_mats.truncate(3);

        let category = tech
            .map(|t| t.tsg21_category.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if atm {
                    "常压(ATM)".to_string()
                } else {
                    scene.summary.tsg21_category.clone()
                }
            });
        let ndt = typed(TechSpecKey::NdtRequirement);
        let ndt = if ndt.is_empty() {
            tech.map(|t| t.ndt_requirement.trim().to_string())
                .unwrap_or_default()
        } else {
            ndt
        };
        let test_req = tech
            .map(|t| t.pressure_test_desc.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                if atm {
                    "盛水试漏 48h".to_string()
                } else {
                    String::new()
                }
            });

        let design_rows = vec![
            TechSpecRow::new("设备位号", meta.equipment_tag.trim()),
            TechSpecRow::new("设备名称", meta.equipment_name.trim()),
            TechSpecRow::new("建设单位", meta.client.trim()),
            TechSpecRow::new("设计单位", meta.company_name.trim()),
            TechSpecRow::new("设备类型", meta.equipment_type.trim()),
            TechSpecRow::new("设计规范", meta.design_code.trim()),
            TechSpecRow::new("设计寿命(年)", meta.design_life_years.to_string()),
            TechSpecRow::new("设计年限备注", typed(TechSpecKey::DesignLifeNote)),
            TechSpecRow::new(
                "壳程设计压力(MPa)",
                format!("{:.3}", meta.design_pressure_a_mpa),
            ),
            TechSpecRow::new(
                "管程设计压力(MPa)",
                format!("{:.3}", meta.design_pressure_b_mpa),
            ),
            TechSpecRow::new("工作压力(MPa)", typed(TechSpecKey::WorkingPressureMpa)),
            TechSpecRow::new("壳程设计温度(℃)", format!("{:.1}", meta.design_temp_a_c)),
            TechSpecRow::new("管程设计温度(℃)", format!("{:.1}", meta.design_temp_b_c)),
            TechSpecRow::new("工作温度(℃)", typed(TechSpecKey::WorkingTempC)),
            TechSpecRow::new("介质名称", meta.medium.trim()),
            TechSpecRow::new(
                "介质密度(kg/m3)",
                format!("{:.1}", meta.fluid_density_kg_m3),
            ),
            TechSpecRow::new("介质相态", typed(TechSpecKey::MediumPhase)),
            TechSpecRow::new("TSG21介质分组", typed(TechSpecKey::Tsg21MediumGroup)),
            TechSpecRow::new(
                "全容积(m3)",
                format!("{:.2}", scene.summary.total_internal_vol_m3),
            ),
            TechSpecRow::new("容器类别", category),
            TechSpecRow::new("焊接接头系数", format!("{:.2}", meta.weld_joint_efficiency)),
            TechSpecRow::new("腐蚀裕量A(mm)", format!("{:.1}", meta.corr_allow_a_mm)),
            TechSpecRow::new("腐蚀裕量B(mm)", format!("{:.1}", meta.corr_allow_b_mm)),
            TechSpecRow::new("主体材质", shell_mats.join(" / ")),
            TechSpecRow::new("净重(kg)", format!("{:.0}", scene.summary.dry_weight_kg)),
            TechSpecRow::new(
                "操作重量(kg)",
                format!("{:.0}", scene.summary.operating_weight_kg),
            ),
            TechSpecRow::new(
                "充水重量(kg)",
                format!("{:.0}", scene.summary.hydro_test_weight_kg),
            ),
            TechSpecRow::new("基本风压Po(Pa)", extra("基本风压Po(Pa)")),
            TechSpecRow::new("地面粗糙度类别", extra("地面粗糙度类别")),
            TechSpecRow::new("抗震设防烈度", extra("抗震设防烈度")),
            TechSpecRow::new("场地类别", extra("场地类别")),
            TechSpecRow::new("基本雪压(Pa)", extra("基本雪压(Pa)")),
            TechSpecRow::new("充装系数", extra("充装系数")),
            TechSpecRow::new("设计外压/负压(MPa)", extra("DesignExPressureA")),
            TechSpecRow::new("保温材料", typed(TechSpecKey::InsulationMaterial)),
            TechSpecRow::new("保温层厚度(mm)", typed(TechSpecKey::InsulationThicknessMm)),
            TechSpecRow::new("填料信息", typed(TechSpecKey::FillerInfo)),
            TechSpecRow::new("接管材料", extra("mtpipenameA")),
            TechSpecRow::new("垫片材料", extra("mtgasketnameA")),
            TechSpecRow::new("特种设备设计许可级别", extra("PERMISSIONLEVEL")),
            TechSpecRow::new("图签状态", extra("dwgdescription")),
        ];

        let lining = if doc.lining.kind == pv_model::LiningKind::None {
            String::new()
        } else {
            format!(
                "{} {:.1}mm (电火花 {:.0}kV)",
                doc.lining.kind.label(),
                doc.lining.thickness_mm,
                doc.lining.spark_test_kv
            )
        };
        let inspection_rows = vec![
            TechSpecRow::new("焊接规程", extra("焊接规程")),
            TechSpecRow::new("焊材标准", extra("焊材标准")),
            TechSpecRow::new("焊后热处理", typed(TechSpecKey::Pwht)),
            TechSpecRow::new("无损检测要求", ndt),
            TechSpecRow::new("泄漏试验", typed(TechSpecKey::LeakTest)),
            TechSpecRow::new("试验要求", test_req),
            TechSpecRow::new("安全技术规范", extra("安全技术规范")),
            TechSpecRow::new("介质特性", extra("介质特性")),
            TechSpecRow::new("油漆包装运输", extra("油漆包装运输")),
            TechSpecRow::new("特种防腐内衬", lining),
            TechSpecRow::new("监检说明", typed(TechSpecKey::SupervisionNote)),
            TechSpecRow::new(
                "附加技术要求",
                tech.map(|t| t.extra_tech_notes.join("；"))
                    .unwrap_or_default(),
            ),
        ];

        Self {
            title: format!(
                "{} {} 技术特性表",
                meta.equipment_tag.trim(),
                meta.equipment_name.trim()
            ),
            design_rows,
            inspection_rows,
        }
    }

    /// 两区全部行（设计参数区在前，制造检验要求区在后）
    #[must_use]
    pub fn all_rows(&self) -> Vec<&TechSpecRow> {
        self.design_rows
            .iter()
            .chain(self.inspection_rows.iter())
            .collect()
    }

    /// 按项目名精确查找值（供一致性测试与下游复用）
    #[must_use]
    pub fn find(&self, label: &str) -> Option<&str> {
        self.all_rows()
            .into_iter()
            .find(|row| row.label == label)
            .map(|row| row.value.as_str())
    }
}

/// CSV 字段转义（含逗号/引号/换行时加引号，内部引号翻倍）
#[must_use]
pub fn escape_csv(raw: &str) -> String {
    if raw.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", raw.replace('"', "\"\""))
    } else {
        raw.to_string()
    }
}

/// 生成技术特性表 CSV 字符串（UTF-8 BOM + 两列，Excel 可直接打开）
pub fn export_tech_spec_csv_to_string(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
) -> Result<(String, ExportStats), ExportError> {
    let table = TechSpecTable::from_document(doc, scene, tech);
    let rows = table.all_rows();
    let mut out = String::from("\u{feff}项目,数值\n");
    for row in &rows {
        out.push_str(&escape_csv(&row.label));
        out.push(',');
        out.push_str(&escape_csv(&row.value));
        out.push('\n');
    }
    let byte_len = out.len();
    Ok((
        out,
        ExportStats {
            byte_len,
            entity_count: rows.len(),
            instanced_tube_count: 0,
            tube_prototype_count: 0,
        },
    ))
}

/// 写出技术特性表 CSV 文件
pub fn export_tech_spec_csv_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tech: Option<&ExportTechSummary>,
) -> Result<ExportReport, ExportError> {
    let path = path.as_ref();
    let (csv, stats) = export_tech_spec_csv_to_string(doc, scene, tech)?;
    std::fs::write(path, csv.as_bytes())
        .map_err(|e| ExportError::Io(format!("技术特性表 CSV 写入失败: {e}")))?;
    Ok(ExportReport {
        format: "技术特性表 CSV".to_string(),
        output_path: Some(path.to_string_lossy().to_string()),
        stats,
        warnings: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{excel, word};
    use pv_kernel::evaluate_document;
    use pv_model::presets::preset_3e_128_kettle_exchanger;
    use pv_model::{TechSpecMediumGroup, TechSpecMediumPhase};
    use std::io::{Cursor, Read as _};

    /// 用 typed accessor 构造 ProjectMeta，作为三种导出一致性的唯一输入
    fn build_accessor_doc() -> PvDocument {
        let mut doc = preset_3e_128_kettle_exchanger();
        let meta = &mut doc.meta;
        meta.equipment_tag = "T-ACCESSOR".to_string();
        meta.equipment_name = "技术特性表联测".to_string();
        meta.set_working_pressure_mpa(Some(0.75));
        meta.set_working_temp_c(Some(120.0));
        meta.set_ndt_requirement(Some("A/B:100%RT-II"));
        meta.set_pwht(Some("整体热处理"));
        meta.set_leak_test(Some("气密性试验 0.5MPa"));
        meta.set_insulation_material(Some("岩棉"));
        meta.set_insulation_thickness_mm(Some(90.0));
        meta.set_medium_phase(Some(TechSpecMediumPhase::GasOrLiquefiedGas));
        meta.set_tsg21_medium_group(Some(TechSpecMediumGroup::Group2General));
        meta.set_design_life_note(Some("20年（不含衬里）"));
        meta.set_supervision_note(Some("按压力容器设计制造但不属于压力容器"));
        meta.set_filler_info(Some("不锈钢规整填料 3000mm"));
        meta.extra_params
            .insert("容器类别".to_string(), "Ⅱ类".to_string());
        doc
    }

    /// T5 DoD：accessor 构造 → 三种导出 → 解包/解析断言行，逐字段一致
    #[test]
    fn accessor_fields_reach_csv_docx_and_xlsx() -> Result<(), ExportError> {
        let doc = build_accessor_doc();
        let scene = evaluate_document(&doc);
        let table = TechSpecTable::from_document(&doc, &scene, None);

        let expected = [
            ("工作压力(MPa)", "0.75"),
            ("工作温度(℃)", "120"),
            ("无损检测要求", "A/B:100%RT-II"),
            ("焊后热处理", "整体热处理"),
            ("泄漏试验", "气密性试验 0.5MPa"),
            ("保温材料", "岩棉"),
            ("保温层厚度(mm)", "90"),
            ("介质相态", TechSpecMediumPhase::GasOrLiquefiedGas.label()),
            ("TSG21介质分组", TechSpecMediumGroup::Group2General.label()),
            ("设计年限备注", "20年（不含衬里）"),
            ("监检说明", "按压力容器设计制造但不属于压力容器"),
            ("填料信息", "不锈钢规整填料 3000mm"),
        ];
        // 每个 TechSpecKey 的 typed 值都进入行模型
        for (label, value) in expected {
            assert_eq!(
                table.find(label),
                Some(value),
                "accessor 值未进入技术特性表行：{label}"
            );
        }
        // 补列字段齐全
        for label in ["容器类别", "全容积(m3)", "主体材质", "试验要求", "净重(kg)"]
        {
            assert!(table.find(label).is_some(), "缺少 CSV 补列：{label}");
        }

        let (csv, _) = export_tech_spec_csv_to_string(&doc, &scene, None)?;
        assert!(csv.starts_with('\u{feff}'), "CSV 应带 UTF-8 BOM");
        for (label, value) in expected {
            assert!(
                csv.contains(&format!("{label},{value}")),
                "CSV 缺行：{label}"
            );
        }

        let (docx, _) = word::export_tech_spec_docx_to_bytes(&doc, &scene, None)?;
        let mut archive = zip::ZipArchive::new(Cursor::new(docx))
            .map_err(|e| ExportError::Io(format!("解包 docx 失败: {e}")))?;
        let mut document = String::new();
        archive
            .by_name("word/document.xml")
            .map_err(|e| ExportError::Io(format!("读取 document.xml 失败: {e}")))?
            .read_to_string(&mut document)
            .map_err(|e| ExportError::Io(format!("读取 document.xml 文本失败: {e}")))?;
        assert!(document.contains("设计参数区"));
        assert!(document.contains("制造检验要求区"));
        assert!(document.contains("宋体"));
        assert!(document.contains("黑体"));
        assert!(document.contains("Times New Roman"));
        for (_, value) in expected {
            assert!(
                document.contains(&word::escape_xml(value)),
                "Word 缺值：{value}"
            );
        }

        let (xlsx, _) = excel::export_tech_spec_xlsx_to_bytes(&doc, &scene, None)?;
        let mut archive = zip::ZipArchive::new(Cursor::new(xlsx))
            .map_err(|e| ExportError::Io(format!("解包 xlsx 失败: {e}")))?;
        let mut sheet = String::new();
        archive
            .by_name("xl/worksheets/sheet1.xml")
            .map_err(|e| ExportError::Io(format!("读取 sheet1.xml 失败: {e}")))?
            .read_to_string(&mut sheet)
            .map_err(|e| ExportError::Io(format!("读取 sheet1.xml 文本失败: {e}")))?;
        assert!(sheet.contains("设计参数区"));
        assert!(sheet.contains("制造检验要求区"));
        for (_, value) in expected {
            assert!(
                sheet.contains(&word::escape_xml(value)),
                "Excel 缺值：{value}"
            );
        }
        Ok(())
    }

    #[test]
    fn escape_csv_quotes_commas_and_newlines() {
        assert_eq!(escape_csv("普通值"), "普通值");
        assert_eq!(escape_csv("a,b"), "\"a,b\"");
        assert_eq!(escape_csv("a\"b"), "\"a\"\"b\"");
        assert_eq!(escape_csv("a\nb"), "\"a\nb\"");
    }
}
