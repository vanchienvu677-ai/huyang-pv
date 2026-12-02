//! 一键全套工程与商务交付包（离线归档 + 交付清单.md，保留离线 3D 看图包 HTML）

use crate::DocumentTab;
use pv_calc::{
    MediumHazardGroup, StrengthCalcReport, StrengthReportEngine, Tsg21ClassificationResult,
};
use pv_export::issue_gate::ExportComplianceContext;
use pv_export::{
    DwgExportOptions, DwgVersion, DxfExportOptions, ExportBomRow, ExportBomTable,
    FabricationDxfOptions, HtmlDeliveryOptions, StepExportOptions, export_all_part_drawings,
    export_dwg_native, export_dxf_r12, export_fabrication_dxf_r12, export_html_delivery_to_file,
    export_step_ap214, export_tech_spec_csv_to_file, export_tech_spec_docx_to_file,
    export_tech_spec_xlsx_to_file,
};
use pv_fab_quote::{
    BomCategory, CappEngine, CappProcessCard, QuoteEngine, QuoteReport, WeightSource,
};
use pv_kernel::EvaluatedScene;
use pv_model::{PvDocument, WorkMode};
use pv_storage::save_pvdoc;

/// 一键全套工程与商务交付包导出汇总结果
#[derive(Debug, Clone)]
pub struct DeliveryBundleSummary {
    /// 交付目录路径
    pub output_dir: String,
    /// 离线交付总目录清单路径 (`交付清单.md`)
    pub manifest_md_path: String,
    /// 已生成的全部文件名清单
    pub exported_files: Vec<String>,
    /// 交付包总字节数
    pub total_bytes: usize,
}

impl DocumentTab {
    /// 一键导出全套工程与商务交付包至目标目录，并生成总目录清单 `交付清单.md`
    pub fn export_delivery_bundle(
        &self,
        output_dir: &str,
        dxf_opts: &DxfExportOptions,
        step_opts: &StepExportOptions,
        hazard_group: MediumHazardGroup,
        check_full_vacuum: bool,
    ) -> Result<DeliveryBundleSummary, String> {
        let compliance = ExportComplianceContext::draft(dxf_opts.sei_gate.clone());
        self.export_delivery_bundle_with_compliance(
            output_dir,
            dxf_opts,
            step_opts,
            hazard_group,
            check_full_vacuum,
            &compliance,
        )
    }

    /// 一键导出全套工程与商务交付包（显式传入 `ExportComplianceContext` 统一执行签发合规门禁）
    pub fn export_delivery_bundle_with_compliance(
        &self,
        output_dir: &str,
        dxf_opts: &DxfExportOptions,
        step_opts: &StepExportOptions,
        hazard_group: MediumHazardGroup,
        check_full_vacuum: bool,
        compliance: &ExportComplianceContext,
    ) -> Result<DeliveryBundleSummary, String> {
        compliance
            .check_formal_preconditions()
            .map_err(|e| format!("交付包签发合规拦截：{e}"))?;
        let dir = std::path::Path::new(output_dir);
        std::fs::create_dir_all(dir).map_err(|e| format!("创建交付目录 {output_dir} 失败：{e}"))?;

        let safe_tag: String = self
            .doc
            .meta
            .equipment_tag
            .chars()
            .map(|c| {
                if matches!(
                    c,
                    '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | ' '
                ) {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let safe_tag = if safe_tag.is_empty() {
            "vessel".to_string()
        } else {
            safe_tag
        };
        let eq_name = &self.doc.meta.equipment_name;

        let (tsg, tech) = self.build_export_tech_summary();

        let quote_rep = QuoteEngine::evaluate(&self.doc, &self.scene, &self.pricing_profile)
            .map_err(|e| format!("生成 14 列报价与 BOM 失败：{e}"))?;
        let strength_rep =
            StrengthReportEngine::evaluate(&self.doc, hazard_group, check_full_vacuum);
        let capp_card = CappEngine::generate(&self.doc, &self.scene, &self.pricing_profile)
            .map_err(|e| format!("生成 CAPP 制造工艺过程卡失败：{e}"))?;

        let export_bom = ExportBomTable {
            rows: quote_rep
                .bom
                .items
                .iter()
                .enumerate()
                .map(|(idx, item)| {
                    let is_nozzle_part = matches!(
                        item.category,
                        BomCategory::NozzlePipe | BomCategory::StandardFlange
                    );
                    ExportBomRow {
                        item_no: (idx + 1) as u32,
                        standard_or_drawing: match &item.weight_source {
                            WeightSource::StandardTable { standard } => standard.clone(),
                            WeightSource::GeometricFallback => String::new(),
                            WeightSource::Estimated { basis } => basis.clone(),
                        },
                        name: item.name.clone(),
                        spec: item.spec.clone(),
                        quantity: item.quantity,
                        material: item.material.clone(),
                        unit_weight_kg: item.unit_weight_kg,
                        total_weight_kg: item.total_weight_kg,
                        remark: String::new(),
                        is_nozzle_part,
                        nozzle_tag: is_nozzle_part.then(|| item.name.clone()),
                    }
                })
                .collect(),
            total_weight_kg: quote_rep.bom.total_net_weight_kg,
        };

        let mut entries: Vec<(&'static str, &'static str, String, usize)> = Vec::with_capacity(12);
        let mut total_bytes = 0_usize;

        // 1. 2D DXF 工程施工图
        let dxf_name = format!("{safe_tag}_施工图.dxf");
        let dxf_path = dir.join(&dxf_name);
        let dxf_str = dxf_path.to_string_lossy().to_string();
        let dxf_rep = export_dxf_r12(
            &dxf_str,
            &self.doc,
            &self.scene,
            Some(&export_bom),
            Some(&tech),
            dxf_opts,
        )
        .map_err(|e| format!("导出 2D DXF 失败：{e}"))?;
        compliance
            .enforce_dxf_file(&dxf_path)
            .map_err(|e| format!("2D DXF 签发合规拦截：{e}"))?;
        let dxf_bytes = std::fs::metadata(&dxf_path)
            .map(|m| m.len() as usize)
            .unwrap_or(dxf_rep.stats.byte_len);
        total_bytes += dxf_bytes;
        entries.push((
            "2D 工程施工图 (DXF R12)",
            "AutoCAD AC1009 标准图框、主视图、管口方位图、展开排板与四大工程表",
            dxf_name,
            dxf_bytes,
        ));

        // 1a. 原生二进制 AutoCAD 2018 (.dwg) 2D 工程施工图
        compliance
            .check_text_fields(&[
                &self.doc.meta.design_code,
                &tech.tsg21_category,
                &tech.ndt_requirement,
            ])
            .map_err(|e| format!("原生 DWG 签发合规拦截：{e}"))?;
        let dwg_name = format!("{safe_tag}_施工图.dwg");
        let dwg_path = dir.join(&dwg_name);
        let dwg_str = dwg_path.to_string_lossy().to_string();
        let dwg_opts = DwgExportOptions {
            dxf_options: dxf_opts.clone(),
            version: DwgVersion::R2018,
            verify_roundtrip: true,
        };
        let dwg_rep = export_dwg_native(
            &dwg_str,
            &self.doc,
            &self.scene,
            Some(&export_bom),
            Some(&tech),
            &dwg_opts,
        )
        .map_err(|e| format!("导出原生 DWG 失败：{e}"))?;
        total_bytes += dwg_rep.stats.byte_len;
        entries.push((
            "2D 工程施工图 (原生 AutoCAD 2018 DWG)",
            "纯 Rust 生成 AC1032 原生二进制 DWG，含 I/II/III 节点放大圈联动与 9 列明细表",
            dwg_name,
            dwg_rep.stats.byte_len,
        ));

        // 1b. 独立部件图集（管板/支座/裙座/法兰人孔/筒节封头，同步输出 DXF + 原生 DWG）
        let parts_dir_name = format!("{safe_tag}_部件图集");
        let parts_dir = dir.join(&parts_dir_name);
        let parts_rep = export_all_part_drawings(
            &parts_dir,
            &self.doc,
            &self.scene,
            dxf_opts.encoding,
            true,
            DwgVersion::R2018,
        )
        .map_err(|e| format!("导出独立部件图集失败：{e}"))?;
        for f in &parts_rep.files {
            compliance
                .enforce_dxf_file(std::path::Path::new(&f.dxf_path))
                .map_err(|e| format!("独立部件图集签发合规拦截：{e}"))?;
        }
        let parts_bytes: usize = parts_rep
            .files
            .iter()
            .map(|f| {
                let dxf_b = std::fs::metadata(&f.dxf_path)
                    .map(|m| m.len() as usize)
                    .unwrap_or(0);
                let dwg_b = f
                    .dwg_path
                    .as_deref()
                    .and_then(|p| std::fs::metadata(p).ok())
                    .map(|m| m.len() as usize)
                    .unwrap_or(0);
                dxf_b + dwg_b
            })
            .sum();
        total_bytes += parts_bytes;
        if parts_rep.part_count > 0 {
            entries.push((
                "独立部件图集 (DXF + 原生 DWG)",
                "管板、支座/裙座、法兰/人孔、筒节/封头独立 A2/A3 零件图（含标题栏与公差粗糙度）",
                parts_dir_name,
                parts_bytes,
            ));
        }

        // 1c. 独立车间制造排板与开孔下料图 (DXF R12)
        let fab_dxf_name = format!("{safe_tag}_制造图.dxf");
        let fab_dxf_path = dir.join(&fab_dxf_name);
        let fab_dxf_str = fab_dxf_path.to_string_lossy().to_string();
        let fab_opts = FabricationDxfOptions {
            encoding: dxf_opts.encoding,
            ..Default::default()
        };
        let fab_dxf_rep =
            export_fabrication_dxf_r12(&fab_dxf_str, &self.doc, &self.scene, &fab_opts)
                .map_err(|e| format!("导出制造排板 DXF 失败：{e}"))?;
        compliance
            .enforce_dxf_file(&fab_dxf_path)
            .map_err(|e| format!("制造排板 DXF 签发合规拦截：{e}"))?;
        let fab_dxf_bytes = std::fs::metadata(&fab_dxf_path)
            .map(|m| m.len() as usize)
            .unwrap_or(fab_dxf_rep.stats.byte_len);
        total_bytes += fab_dxf_bytes;
        entries.push((
            "制造排板与开孔下料图 (DXF R12)",
            "筒体/裙座按板宽分幅排板、A/B类纵环缝错缝、马鞍相贯开孔曲线与封头/环板下料图",
            fab_dxf_name,
            fab_dxf_bytes,
        ));

        // 2. STEP AP214 三维装配模型
        let step_name = format!("{safe_tag}_三维装配.stp");
        let step_path = dir.join(&step_name);
        let step_str = step_path.to_string_lossy().to_string();
        let step_rep = export_step_ap214(&step_str, &self.doc, &self.scene, Some(&tech), step_opts)
            .map_err(|e| format!("导出 STEP AP214 失败：{e}"))?;
        total_bytes += step_rep.stats.byte_len;
        entries.push((
            "3D 装配模型 (STEP AP214)",
            "ISO 10303-21 精确回转体与中文属性树，可直接导入 SolidWorks / Creo / PDMS",
            step_name,
            step_rep.stats.byte_len,
        ));

        // 3. GB/T 150-2024 强度设计计算书 Markdown
        let strength_name = format!("{safe_tag}_GB150强度计算书.md");
        let strength_md = StrengthReportEngine::to_markdown(&strength_rep);
        std::fs::write(dir.join(&strength_name), strength_md.as_bytes())
            .map_err(|e| format!("写出强度计算书 Markdown 失败：{e}"))?;
        total_bytes += strength_md.len();
        entries.push((
            "GB/T 150-2024 强度设计计算书 (Markdown)",
            "含 TSG 21 划类、逐件壁厚/MAWP、等面积法开孔补强与未校核元件披露",
            strength_name,
            strength_md.len(),
        ));

        // 4. 湖阳 14 列设备报价单 CSV
        let quote_name = format!("{safe_tag}_14列报价单.csv");
        let quote_csv = quote_rep.to_csv();
        std::fs::write(dir.join(&quote_name), quote_csv.as_bytes())
            .map_err(|e| format!("写出 14 列报价单 CSV 失败：{e}"))?;
        total_bytes += quote_csv.len();
        entries.push((
            "压力容器 14 列设备报价单 (CSV)",
            "含 14 列费用拆解、TBD 缺口状态列（UTF-8 BOM，可直接用 Excel 打开）",
            quote_name,
            quote_csv.len(),
        ));

        // 5. BOM 物料明细表 CSV
        let bom_name = format!("{safe_tag}_BOM明细表.csv");
        let bom_csv = quote_rep
            .bom
            .to_gaohui_detail_csv(&self.doc.meta.equipment_tag, eq_name);
        std::fs::write(dir.join(&bom_name), bom_csv.as_bytes())
            .map_err(|e| format!("写出 BOM 明细表 CSV 失败：{e}"))?;
        total_bytes += bom_csv.len();
        entries.push((
            "压力容器 BOM 零部件明细表 (CSV)",
            "含三大分组明细、工艺下料尺寸与重量来源（UTF-8 BOM，可直接用 Excel 打开）",
            bom_name,
            bom_csv.len(),
        ));

        // 6. CAPP 制造工艺过程卡 Markdown
        let capp_name = format!("{safe_tag}_CAPP工艺过程卡.md");
        let capp_md = CappEngine::to_markdown(&capp_card);
        std::fs::write(dir.join(&capp_name), capp_md.as_bytes())
            .map_err(|e| format!("写出 CAPP 工艺卡 Markdown 失败：{e}"))?;
        total_bytes += capp_md.len();
        entries.push((
            "CAPP 制造工艺过程卡 (Markdown)",
            "含 H/W/R 质控点、全流程依据标准与工艺参数要点",
            capp_name,
            capp_md.len(),
        ));

        // 7. 离线 3D 看图包 HTML（保留）
        let view_name = format!("{safe_tag}_离线3D看图包.html");
        let view_path = dir.join(&view_name);
        let view_str = view_path.to_string_lossy().to_string();
        let view_rep = export_html_delivery_to_file(
            &view_str,
            &self.doc,
            &self.scene,
            Some(&export_bom),
            Some(&tech),
            &HtmlDeliveryOptions {
                default_workshop_mode: self.doc.work_mode == WorkMode::Workshop,
                ..Default::default()
            },
        )
        .map_err(|e| format!("导出离线 3D 看图包失败：{e}"))?;
        total_bytes += view_rep.stats.byte_len;
        entries.push((
            "PVStudio 离线 3D 看图包",
            "零依赖浏览器三维交互看图与车间制造进度看板，可直接发给业主或车间班组",
            view_name,
            view_rep.stats.byte_len,
        ));

        // 7a. 独立技术特性表 Word (.docx) / Excel (.xlsx) / CSV（三格式同源于 accessor 行模型）
        let tech_docx_name = format!("{safe_tag}_技术特性表.docx");
        let tech_docx_str = dir.join(&tech_docx_name).to_string_lossy().to_string();
        let tech_docx_rep =
            export_tech_spec_docx_to_file(&tech_docx_str, &self.doc, &self.scene, Some(&tech))
                .map_err(|e| format!("导出技术特性表 Word 失败：{e}"))?;
        total_bytes += tech_docx_rep.stats.byte_len;
        entries.push((
            "技术特性表 (Word .docx)",
            "设计参数区 + 制造检验要求区全字段，黑白全框线、黑体标题、宋体正文、Times New Roman 数字",
            tech_docx_name,
            tech_docx_rep.stats.byte_len,
        ));

        let tech_xlsx_name = format!("{safe_tag}_技术特性表.xlsx");
        let tech_xlsx_str = dir.join(&tech_xlsx_name).to_string_lossy().to_string();
        let tech_xlsx_rep =
            export_tech_spec_xlsx_to_file(&tech_xlsx_str, &self.doc, &self.scene, Some(&tech))
                .map_err(|e| format!("导出技术特性表 Excel 失败：{e}"))?;
        total_bytes += tech_xlsx_rep.stats.byte_len;
        entries.push((
            "技术特性表 (Excel .xlsx)",
            "两区逐行与 Word 同源，单元格全框线，数字采用 Times New Roman 字体",
            tech_xlsx_name,
            tech_xlsx_rep.stats.byte_len,
        ));

        let tech_csv_name = format!("{safe_tag}_技术特性表.csv");
        let tech_csv_str = dir.join(&tech_csv_name).to_string_lossy().to_string();
        let tech_csv_rep =
            export_tech_spec_csv_to_file(&tech_csv_str, &self.doc, &self.scene, Some(&tech))
                .map_err(|e| format!("导出技术特性表 CSV 失败：{e}"))?;
        total_bytes += tech_csv_rep.stats.byte_len;
        entries.push((
            "技术特性表 (CSV)",
            "含容器类别、全容积、主体材质、试验要求、净重补列（UTF-8 BOM）",
            tech_csv_name,
            tech_csv_rep.stats.byte_len,
        ));

        // 8. 原生参数化项目归档文件 (.pvdoc)
        let pvdoc_name = format!("{safe_tag}.pvdoc");
        let pvdoc_path = dir.join(&pvdoc_name);
        let pvdoc_str = pvdoc_path.to_string_lossy().to_string();
        let pvdoc_bytes =
            save_pvdoc(&pvdoc_str, &self.doc).map_err(|e| format!("归档 .pvdoc 文档失败：{e}"))?;
        total_bytes += pvdoc_bytes;
        entries.push((
            "PVStudio 参数化源文档 (.pvdoc)",
            "保留全部装配链、内衬配方、审图批注与方案快照，支持后续二次改型",
            pvdoc_name,
            pvdoc_bytes,
        ));

        // 9. 生成交付总目录清单 交付清单.md
        let manifest_md = render_delivery_bundle_manifest_md(
            &self.doc,
            &self.scene,
            &tsg,
            &strength_rep,
            &quote_rep,
            &capp_card,
            &entries,
        );
        let manifest_path = dir.join("交付清单.md");
        std::fs::write(&manifest_path, manifest_md.as_bytes())
            .map_err(|e| format!("写出交付清单 交付清单.md 失败：{e}"))?;
        total_bytes += manifest_md.len();

        let mut exported_files: Vec<String> = entries.into_iter().map(|e| e.2).collect();
        exported_files.push("交付清单.md".to_string());

        Ok(DeliveryBundleSummary {
            output_dir: output_dir.to_string(),
            manifest_md_path: manifest_path.to_string_lossy().to_string(),
            exported_files,
            total_bytes,
        })
    }
}

fn render_delivery_bundle_manifest_md(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tsg: &Tsg21ClassificationResult,
    strength: &StrengthCalcReport,
    quote: &QuoteReport,
    capp: &CappProcessCard,
    entries: &[(&'static str, &'static str, String, usize)],
) -> String {
    use std::fmt::Write as _;
    let company = if doc.meta.company_name.trim().is_empty() {
        "PVStudio"
    } else {
        doc.meta.company_name.trim()
    };
    let total_cny = quote.columns.col14_display_cents();
    let quote_note = if quote.missing_tbd_fields.is_empty() {
        format!("¥{total_cny:.2}")
    } else {
        format!(
            "¥{total_cny:.2}（含 {} 项待录单价 TBD）",
            quote.missing_tbd_fields.len()
        )
    };
    let unchecked_n = strength.unchecked_components.len();
    let strength_status = if !strength.all_passed {
        if unchecked_n > 0 {
            format!("存在不合格项，另有 {unchecked_n} 个未校核")
        } else {
            "存在不合格项".to_string()
        }
    } else if unchecked_n == 0 {
        "全部合格".to_string()
    } else if strength.components.is_empty() {
        format!("无已校核受压主件，{unchecked_n} 个受压元件未校核")
    } else {
        format!("已校核项合格，{unchecked_n} 个受压元件未校核")
    };

    let mut out = String::with_capacity(2048);
    let _ = writeln!(
        out,
        "# {}（{}）— 全套工程与商务交付包\n",
        doc.meta.equipment_tag, doc.meta.equipment_name
    );
    let _ = writeln!(out, "- 制造/设计单位：{company}");
    let _ = writeln!(out, "- 设计规范：{}", doc.meta.design_code);
    let _ = writeln!(out, "- 法定划类：{}", tsg.category_name);
    let _ = writeln!(out, "- 设计介质：{}", doc.meta.medium);
    let _ = writeln!(out, "- GB/T 150 强度校核：{strength_status}");
    let _ = writeln!(
        out,
        "- 设备净重 / 操作重 / 试压重：{:.0} / {:.0} / {:.0} kg",
        scene.summary.dry_weight_kg,
        scene.summary.operating_weight_kg,
        scene.summary.hydro_test_weight_kg
    );
    let _ = writeln!(
        out,
        "- 焊缝总长 / CAPP 工序：{:.2} m / {} 道",
        capp.total_weld_length_m,
        capp.steps.len()
    );
    let _ = writeln!(out, "- 14 列含税报价汇总：{quote_note}\n");
    out.push_str(
        "## 交付文件清单\n\n| 交付项 | 文件名 | 大小 | 说明 |\n| :--- | :--- | ---: | :--- |\n",
    );
    for (title, desc, filename, byte_len) in entries {
        let kb = (*byte_len as f64) / 1024.0;
        let _ = writeln!(out, "| {title} | `{filename}` | {kb:.1} KB | {desc} |");
    }
    let _ = writeln!(
        out,
        "\n> 由 PVStudio v{} 离线生成。",
        env!("CARGO_PKG_VERSION")
    );
    out
}
