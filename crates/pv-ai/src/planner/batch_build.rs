//! 批量参数化建模引擎（支持设备一览表 CSV/TSV/Excel、多 Sheet Excel 与多条件文件目录）
//!
//! 严格遵循 L4 无头分层（零 GUI/GPU 依赖），供桌面端与 `pv-cli batch-build` 共用：
//! - 设备一览表模式：自动识别表头列（位号/名称/型式/内径/直段长/壁厚/设计压力/设计温度/材料/介质/腐蚀裕量），逐行生成 `DesignSpec`；
//! - 多 Sheet / 多文件模式：对每个工作表或条件文件调用 `TemplatePlanner` 规划规格；
//! - 统一经 `selfcheck::build_from_spec` 构建并自检，汇总结构化 `BatchBuildReport` 与 UTF-8 BOM CSV 台账。

use crate::planner::{Planner as _, PlannerInput, TemplatePlanner};
use pv_engine::PvEngine;
use pv_engine::selfcheck::build_from_spec;
use pv_model::policy::csv_escape;
use pv_model::spec::{
    DesignConditions, DesignSpec, EquipmentIdentity, EquipmentKind, HeadKind, HeadSpec, Provenance,
    ShellSpec, Sourced, SupportKind, SupportsSpec,
};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// 单台待批量构建的设备规格条目
#[derive(Debug, Clone)]
pub struct BatchSpecEntry {
    /// 来源标签（如 `设备一览表 第2行`、`sheet2` 或文件名）
    pub source_label: String,
    /// 已规划完成的设备设计规格
    pub spec: DesignSpec,
}

/// 单台设备批量建机结果
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BatchBuildItemResult {
    pub source_label: String,
    pub equipment_tag: String,
    pub equipment_name: String,
    pub kind_label: String,
    pub ok: bool,
    pub converged: bool,
    pub tab_index: Option<usize>,
    pub dry_weight_kg: f64,
    pub operating_weight_kg: f64,
    pub tsg21_category: String,
    pub drc_warning_count: usize,
    pub message: String,
}

/// 批量建机汇总报告
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BatchBuildReport {
    pub total: usize,
    pub succeeded: usize,
    pub failed: usize,
    pub items: Vec<BatchBuildItemResult>,
}

impl BatchBuildReport {
    /// 导出带 UTF-8 BOM 的批量建机汇总 CSV（Excel 直接打开无乱码）
    #[must_use]
    pub fn to_csv(&self) -> String {
        let mut out = String::from(
            "\u{feff}来源,设备位号,设备名称,设备型式,状态,自检收敛,净重(kg),操作重(kg),TSG21划类,DRC提示数,说明\n",
        );
        for item in &self.items {
            let status = if item.ok { "成功" } else { "失败" };
            let conv = if item.converged {
                "通过"
            } else {
                "待复核"
            };
            let _ = writeln!(
                out,
                "{},{},{},{},{},{},{:.1},{:.1},{},{},{}",
                csv_escape(&item.source_label),
                csv_escape(&item.equipment_tag),
                csv_escape(&item.equipment_name),
                csv_escape(&item.kind_label),
                status,
                conv,
                item.dry_weight_kg,
                item.operating_weight_kg,
                csv_escape(&item.tsg21_category),
                item.drc_warning_count,
                csv_escape(&item.message),
            );
        }
        out
    }
}

fn user_val<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        provenance: Provenance::UserGiven,
    }
}

fn eng_default<T>(value: T) -> Sourced<T> {
    Sourced {
        value,
        provenance: Provenance::EngineeringDefault {
            needs_confirm: true,
        },
    }
}

fn tbd_val<T: Default>() -> Sourced<T> {
    Sourced {
        value: T::default(),
        provenance: Provenance::Tbd,
    }
}

/// 识别设备一览表表头列索引
#[derive(Debug, Default)]
struct EquipmentListCols {
    tag: Option<usize>,
    name: Option<usize>,
    kind: Option<usize>,
    di: Option<usize>,
    len: Option<usize>,
    thk: Option<usize>,
    pressure: Option<usize>,
    temp: Option<usize>,
    material: Option<usize>,
    medium: Option<usize>,
    corr: Option<usize>,
}

impl EquipmentListCols {
    fn from_header_row(row: &[String]) -> Option<Self> {
        let mut cols = Self::default();
        for (idx, cell) in row.iter().enumerate() {
            let k = cell.trim().to_ascii_lowercase();
            if k.is_empty() {
                continue;
            }
            if cols.tag.is_none()
                && (k.contains("位号") || k == "tag" || k.contains("equipment_tag"))
            {
                cols.tag = Some(idx);
            } else if cols.name.is_none() && (k.contains("名称") || k == "name") {
                cols.name = Some(idx);
            } else if cols.kind.is_none()
                && (k.contains("型式") || k.contains("类型") || k == "kind" || k == "type")
            {
                cols.kind = Some(idx);
            } else if cols.di.is_none()
                && (k.contains("内径") || k.contains("直径") || k == "di" || k.starts_with("di("))
            {
                cols.di = Some(idx);
            } else if cols.len.is_none()
                && (k.contains("直段")
                    || k.contains("筒体长")
                    || k.contains("切线长")
                    || k.contains("长度")
                    || k.contains("总高")
                    || k.contains("高度")
                    || k == "l"
                    || k == "length")
            {
                cols.len = Some(idx);
            } else if cols.thk.is_none()
                && (k.contains("壁厚") || k.contains("厚度") || k == "thk" || k == "thickness")
            {
                cols.thk = Some(idx);
            } else if cols.pressure.is_none()
                && (k.contains("设计压力") || k.contains("压力") || k == "p" || k == "pressure")
            {
                cols.pressure = Some(idx);
            } else if cols.temp.is_none()
                && (k.contains("设计温度") || k.contains("温度") || k == "t" || k == "temp")
            {
                cols.temp = Some(idx);
            } else if cols.material.is_none()
                && (k.contains("材料")
                    || k.contains("材质")
                    || k.contains("主材")
                    || k == "material")
            {
                cols.material = Some(idx);
            } else if cols.medium.is_none() && (k.contains("介质") || k == "medium") {
                cols.medium = Some(idx);
            } else if cols.corr.is_none() && (k.contains("腐蚀") || k == "corr") {
                cols.corr = Some(idx);
            }
        }
        // 至少具备「内径」+「长度」+（「型式」或「位号」或「名称」）才认定为设备一览表，避免与管口表混淆
        let has_geo = cols.di.is_some() && cols.len.is_some();
        let has_id = cols.kind.is_some() || cols.tag.is_some() || cols.name.is_some();
        (has_geo && has_id).then_some(cols)
    }
}

fn parse_f64_cell(row: &[String], col: Option<usize>) -> Option<f64> {
    let raw = row.get(col?)?.trim();
    if raw.is_empty() {
        return None;
    }
    let cleaned: String = raw
        .chars()
        .skip_while(|c| !c.is_ascii_digit() && *c != '-' && *c != '.')
        .take_while(|c| c.is_ascii_digit() || *c == '-' || *c == '.')
        .collect();
    cleaned.parse::<f64>().ok().filter(|v| v.is_finite())
}

fn text_cell(row: &[String], col: Option<usize>) -> String {
    col.and_then(|i| row.get(i))
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

fn infer_equipment_kind(kind_text: &str, name_text: &str, tag_text: &str) -> EquipmentKind {
    let combined = format!("{kind_text} {name_text}");
    if combined.contains("U形管") || combined.contains("U型管") {
        return EquipmentKind::UTubeHeatExchanger;
    }
    if combined.contains("换热器") || combined.contains("冷凝器") || combined.contains("再沸器")
    {
        return EquipmentKind::FixedHeatExchanger;
    }
    if combined.contains("喷淋塔") {
        return EquipmentKind::SprayTower;
    }
    if combined.contains("塔") {
        return EquipmentKind::Tower;
    }
    if combined.contains("常压") && (combined.contains("储罐") || combined.contains("储槽")) {
        return EquipmentKind::AtmosphericStorageTank;
    }
    if combined.contains("立式") || combined.contains("反应釜") || combined.contains("缓冲罐")
    {
        return EquipmentKind::VerticalVessel;
    }
    if combined.contains("卧式") || combined.contains("储罐") || combined.contains("储槽") {
        return EquipmentKind::HorizontalVessel;
    }
    let tag_up = tag_text.trim().to_ascii_uppercase();
    if tag_up.starts_with('E') {
        EquipmentKind::FixedHeatExchanger
    } else if tag_up.starts_with('T') {
        EquipmentKind::Tower
    } else if tag_up.starts_with('V') || tag_up.starts_with('R') {
        EquipmentKind::VerticalVessel
    } else {
        EquipmentKind::HorizontalVessel
    }
}

/// 从二维表格行解析「设备一览表」，每行生成一台 `BatchSpecEntry`
#[must_use]
pub fn parse_equipment_list_rows(rows: &[Vec<String>], source_prefix: &str) -> Vec<BatchSpecEntry> {
    let Some((hdr_idx, cols)) = rows
        .iter()
        .enumerate()
        .take(12)
        .find_map(|(i, r)| EquipmentListCols::from_header_row(r).map(|c| (i, c)))
    else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for (offset, row) in rows.iter().skip(hdr_idx + 1).enumerate() {
        let Some(di) = parse_f64_cell(row, cols.di).filter(|&v| v > 100.0) else {
            continue;
        };
        let Some(len) = parse_f64_cell(row, cols.len).filter(|&v| v > 100.0) else {
            continue;
        };
        let row_no = hdr_idx + offset + 2;
        let tag = {
            let t = text_cell(row, cols.tag);
            if t.is_empty() {
                format!("EQ-{:02}", out.len() + 1)
            } else {
                t
            }
        };
        let name = text_cell(row, cols.name);
        let kind_txt = text_cell(row, cols.kind);
        let kind = infer_equipment_kind(&kind_txt, &name, &tag);
        let thk = parse_f64_cell(row, cols.thk)
            .filter(|&v| v >= 3.0)
            .map(user_val)
            .unwrap_or_else(|| eng_default((di * 0.01).ceil().max(6.0)));
        let mat = {
            let m = text_cell(row, cols.material);
            if m.is_empty() { "Q345R".to_string() } else { m }
        };
        let pressure = parse_f64_cell(row, cols.pressure)
            .map(user_val)
            .unwrap_or_else(tbd_val);
        let temp = parse_f64_cell(row, cols.temp)
            .map(user_val)
            .unwrap_or_else(tbd_val);
        let corr = parse_f64_cell(row, cols.corr)
            .map(user_val)
            .unwrap_or_else(|| eng_default(1.0));
        let medium = text_cell(row, cols.medium);

        let supports = match kind {
            EquipmentKind::HorizontalVessel
            | EquipmentKind::FixedHeatExchanger
            | EquipmentKind::UTubeHeatExchanger => Some(SupportsSpec {
                kind: SupportKind::Saddle,
                count: 2,
                material: eng_default("Q235B".to_string()),
            }),
            EquipmentKind::VerticalVessel => Some(SupportsSpec {
                kind: SupportKind::SupportLug,
                count: 4,
                material: eng_default("Q235B".to_string()),
            }),
            _ => None,
        };

        let head_thk = eng_default((thk.value + 2.0).max(6.0));
        let head_mat = eng_default(mat.clone());
        let heads = if matches!(
            kind,
            EquipmentKind::HorizontalVessel
                | EquipmentKind::VerticalVessel
                | EquipmentKind::Tower
                | EquipmentKind::SprayTower
        ) {
            vec![
                HeadSpec {
                    kind: HeadKind::Elliptical,
                    thickness_mm: head_thk.clone(),
                    material: head_mat.clone(),
                },
                HeadSpec {
                    kind: HeadKind::Elliptical,
                    thickness_mm: head_thk,
                    material: head_mat,
                },
            ]
        } else {
            Vec::new()
        };

        let mut spec = DesignSpec {
            spec_version: pv_model::spec::CURRENT_SPEC_VERSION,
            identity: EquipmentIdentity {
                equipment_tag: tag,
                equipment_name: name,
                client: String::new(),
                company_name: None,
                design_code: None,
            },
            kind,
            conditions: DesignConditions {
                design_pressure_a_mpa: pressure,
                design_temp_a_c: temp,
                corr_allow_a_mm: corr,
                weld_joint_efficiency: eng_default(0.85),
                medium,
                ..Default::default()
            },
            shell: ShellSpec {
                di_mm: user_val(di),
                straight_length_mm: user_val(len),
                thickness_mm: thk,
                material: user_val(mat),
            },
            heads,
            nozzles: Vec::new(),
            supports,
            lining: None,
            template_ref: None,
            open_questions: Vec::new(),
        };
        spec.sync_open_questions();
        out.push(BatchSpecEntry {
            source_label: format!("{source_prefix} 第{row_no}行"),
            spec,
        });
    }
    out
}

/// 将 CSV / TSV 文本拆分为二维单元格行，尝试解析设备一览表
#[must_use]
pub fn parse_equipment_list_csv(raw: &str, source_prefix: &str) -> Vec<BatchSpecEntry> {
    let clean = raw.trim_start_matches('\u{feff}');
    let rows: Vec<Vec<String>> = clean
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| {
            let sep = if l.contains('\t') { '\t' } else { ',' };
            l.split(sep)
                .map(|c| c.trim().trim_matches('"').to_string())
                .collect()
        })
        .collect();
    parse_equipment_list_rows(&rows, source_prefix)
}

/// 从单个 `.xlsx` 文件解析批量设备规格：
/// 解析 `.xlsx` / `.xls` 工作簿为批量设备规格：
/// 1) 优先识别任意工作表中的「设备一览表（多行多台设备）」；
/// 2) 否则按「每张工作表 = 1 台设备」逐表调用 `TemplatePlanner`。
pub fn parse_xlsx_batch_specs(path: &Path) -> Result<Vec<BatchSpecEntry>, String> {
    let sheets = pv_storage::extract_xlsx_sheets(path).map_err(|e| e.to_string())?;
    parse_sheets_batch_specs(&sheets, "Excel")
}

/// 从已解析工作表集合提取批量设备规格（供 `.xlsx` 与 `.xls` 共用）
pub fn parse_sheets_batch_specs(
    sheets: &[pv_storage::XlsxSheetRows],
    source_tag: &str,
) -> Result<Vec<BatchSpecEntry>, String> {
    let mut entries = Vec::new();
    for sheet in sheets {
        let list = parse_equipment_list_rows(&sheet.rows, &sheet.name);
        if !list.is_empty() {
            entries.extend(list);
        }
    }
    if !entries.is_empty() {
        return Ok(entries);
    }
    // 回退：多工作表各代表一台设备
    for sheet in sheets {
        if sheet.rows.is_empty() {
            continue;
        }
        let text = sheet
            .rows
            .iter()
            .map(|r| r.join("\t"))
            .collect::<Vec<_>>()
            .join("\n");
        let input = PlannerInput {
            nl: Some(text),
            csv: None,
            templates: Vec::new(),
        };
        if let Ok(spec) = TemplatePlanner.plan(&input) {
            entries.push(BatchSpecEntry {
                source_label: format!("{source_tag}/{}", sheet.name),
                spec,
            });
        }
    }
    Ok(entries)
}

/// 递归收集目录下的工程条件文件（`.xlsx`/`.xls`/`.docx`/`.doc`/`.pdf`/图片/`.csv`/`.tsv`/`.json`/`.txt`/`.md`，上限 100 份）
#[must_use]
pub fn collect_batch_spec_files(root: &Path, max_depth: usize) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: usize, max_depth: usize, out: &mut Vec<PathBuf>) {
        if depth > max_depth || out.len() >= 100 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in rd.flatten() {
            if out.len() >= 100 {
                break;
            }
            let p = entry.path();
            if p.is_dir() {
                let skip = p
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| n.starts_with('.') || n == "target" || n == "node_modules");
                if !skip {
                    walk(&p, depth + 1, max_depth, out);
                }
            } else if is_batch_condition_file(&p) {
                out.push(p);
            }
        }
    }
    let mut found = Vec::new();
    if root.is_file() {
        if is_batch_condition_file(root) {
            found.push(root.to_path_buf());
        }
    } else if root.is_dir() {
        walk(root, 0, max_depth, &mut found);
        found.sort();
    }
    found
}

/// 判断路径是否属于可参与批量建模的工程条件文件
#[must_use]
pub fn is_batch_condition_file(path: &Path) -> bool {
    let ext = path
        .extension()
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    matches!(
        ext.as_str(),
        "xlsx" | "xls" | "docx" | "doc" | "pdf" | "csv" | "tsv" | "json" | "txt" | "md"
    ) || pv_storage::is_supported_image_ext(&ext)
}

/// 从单个文件（任意支持格式）提取 1 台或多台设备规格
pub fn load_batch_specs_from_path(path: &Path) -> Result<Vec<BatchSpecEntry>, String> {
    let ext = path
        .extension()
        .and_then(|n| n.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let label = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file")
        .to_string();

    match ext.as_str() {
        "xlsx" => parse_xlsx_batch_specs(path),
        "xls" => {
            let sheets = pv_storage::extract_xls_sheets(path).map_err(|e| e.to_string())?;
            parse_sheets_batch_specs(&sheets, "Excel(.xls)")
        }
        "docx" | "doc" | "pdf" => {
            let text = match ext.as_str() {
                "docx" => pv_storage::extract_docx_plain_text(path),
                "doc" => pv_storage::extract_doc_plain_text(path),
                _ => pv_storage::extract_pdf_plain_text(path),
            }
            .map_err(|e| e.to_string())?;
            plan_text_as_batch_entry(&label, text)
        }
        other if pv_storage::is_supported_image_ext(other) => {
            let text = pv_storage::extract_image_plain_text(path).map_err(|e| e.to_string())?;
            plan_text_as_batch_entry(&label, text)
        }
        "json" => {
            let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            if let Ok(specs) = serde_json::from_str::<Vec<DesignSpec>>(&raw) {
                return Ok(specs
                    .into_iter()
                    .enumerate()
                    .map(|(i, spec)| BatchSpecEntry {
                        source_label: format!("{label}#{}", i + 1),
                        spec,
                    })
                    .collect());
            }
            let spec = pv_model::spec::parse_spec_json(&raw)?;
            Ok(vec![BatchSpecEntry {
                source_label: label,
                spec,
            }])
        }
        "csv" | "tsv" => {
            let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            let list = parse_equipment_list_csv(&raw, &label);
            if !list.is_empty() {
                return Ok(list);
            }
            let spec = TemplatePlanner
                .plan(&PlannerInput {
                    nl: None,
                    csv: Some(raw),
                    templates: Vec::new(),
                })
                .map_err(|e| format!("{e:?}"))?;
            Ok(vec![BatchSpecEntry {
                source_label: label,
                spec,
            }])
        }
        _ => {
            let raw = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
            plan_text_as_batch_entry(&label, raw)
        }
    }
}

/// 将任意纯文本（TXT/MD/Word/PDF/OCR）规划为单台批量建机条目（允许回退从多行表格抽取列表）
fn plan_text_as_batch_entry(label: &str, text: String) -> Result<Vec<BatchSpecEntry>, String> {
    let list = parse_equipment_list_csv(&text, label);
    if !list.is_empty() {
        return Ok(list);
    }
    let spec = TemplatePlanner
        .plan(&PlannerInput {
            nl: Some(text),
            csv: None,
            templates: Vec::new(),
        })
        .map_err(|e| format!("{e:?}"))?;
    Ok(vec![BatchSpecEntry {
        source_label: label.to_string(),
        spec,
    }])
}

/// 批量构建全部规格条目并输出汇总报告（每台成功设备新建一个独立文档标签页）
pub fn run_batch_build(engine: &mut PvEngine, entries: &[BatchSpecEntry]) -> BatchBuildReport {
    let mut report = BatchBuildReport {
        total: entries.len(),
        ..Default::default()
    };
    for entry in entries {
        let tag = if entry.spec.identity.equipment_tag.trim().is_empty() {
            format!("EQ-{:02}", report.items.len() + 1)
        } else {
            entry.spec.identity.equipment_tag.clone()
        };
        let name = entry.spec.identity.equipment_name.clone();
        let kind_label = format!("{:?}", entry.spec.kind);
        match build_from_spec(engine, &entry.spec) {
            Ok(sc) => {
                report.succeeded += 1;
                let (dry_w, op_w, tsg) = engine
                    .tabs
                    .get(sc.tab_index)
                    .map(|t| {
                        (
                            t.scene.summary.dry_weight_kg,
                            t.scene.summary.operating_weight_kg,
                            t.scene.summary.tsg21_category.clone(),
                        )
                    })
                    .unwrap_or_default();
                report.items.push(BatchBuildItemResult {
                    source_label: entry.source_label.clone(),
                    equipment_tag: tag,
                    equipment_name: name,
                    kind_label,
                    ok: true,
                    converged: sc.converged,
                    tab_index: Some(sc.tab_index),
                    dry_weight_kg: dry_w,
                    operating_weight_kg: op_w,
                    tsg21_category: tsg,
                    drc_warning_count: sc.drc.len(),
                    message: format!("标签页 #{} 构建完成", sc.tab_index + 1),
                });
            }
            Err(err) => {
                report.failed += 1;
                report.items.push(BatchBuildItemResult {
                    source_label: entry.source_label.clone(),
                    equipment_tag: tag,
                    equipment_name: name,
                    kind_label,
                    ok: false,
                    converged: false,
                    tab_index: None,
                    dry_weight_kg: 0.0,
                    operating_weight_kg: 0.0,
                    tsg21_category: String::new(),
                    drc_warning_count: 0,
                    message: format!("{err:?}"),
                });
            }
        }
    }
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_equipment_list_csv_and_builds_multiple_vessels() {
        let csv = "\
设备位号,设备名称,型式,内径(mm),直段长(mm),壁厚(mm),设计压力(MPa),设计温度(℃),材料,介质
V-101,原料缓冲罐,立式容器,1400,3200,12,1.6,80,Q345R,甲醇
V-102,产品储槽,卧式储罐,1800,5000,14,1.0,60,Q345R,液氨
T-201,吸收塔,塔器,1600,12000,16,0.8,95,S30408,工艺气
";
        let entries = parse_equipment_list_csv(csv, "清单.csv");
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].spec.identity.equipment_tag, "V-101");
        assert_eq!(entries[1].spec.kind, EquipmentKind::HorizontalVessel);
        assert_eq!(entries[2].spec.shell.material.value, "S30408");

        let mut engine = PvEngine::new();
        let report = run_batch_build(&mut engine, &entries);
        assert_eq!(report.total, 3);
        assert_eq!(report.succeeded, 3);
        assert_eq!(report.failed, 0);
        let csv_out = report.to_csv();
        assert!(csv_out.contains("V-101"));
        assert!(csv_out.contains("V-102"));
        assert!(csv_out.contains("T-201"));

        let formula_report = BatchBuildReport {
            total: 1,
            succeeded: 1,
            failed: 0,
            items: vec![BatchBuildItemResult {
                source_label: "=IMPORTXML(\"evil\")".to_string(),
                equipment_tag: "+SUM(1,2)".to_string(),
                equipment_name: "正常,名称".to_string(),
                kind_label: "@cmd".to_string(),
                ok: true,
                converged: true,
                tab_index: Some(0),
                dry_weight_kg: 100.0,
                operating_weight_kg: 200.0,
                tsg21_category: "第I类".to_string(),
                drc_warning_count: 0,
                message: "-evil_cmd".to_string(),
            }],
        };
        let escaped_csv = formula_report.to_csv();
        assert!(escaped_csv.contains("\"'=IMPORTXML(\"\"evil\"\")\""));
        assert!(escaped_csv.contains("'+SUM(1,2)"));
        assert!(escaped_csv.contains("\"正常,名称\""));
        assert!(escaped_csv.contains("'@cmd"));
        assert!(escaped_csv.contains("'-evil_cmd"));
    }
}
