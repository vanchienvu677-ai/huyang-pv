//! 一键全套工程与商务交付包（8 合 1 离线归档 + index.html 导航页）

use crate::DocumentTab;
use pv_calc::{
    MediumHazardGroup, MediumPhase, StrengthCalcReport, StrengthReportEngine,
    Tsg21ClassificationResult,
};
use pv_export::{
    DwgExportOptions, DwgVersion, DxfExportOptions, ExportBomRow, ExportBomTable,
    ExportTechSummary, FabricationDxfOptions, HtmlDeliveryOptions, StepExportOptions,
    export_all_part_drawings, export_dwg_native, export_dxf_r12, export_fabrication_dxf_r12,
    export_html_delivery_to_file, export_step_ap214,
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
    /// 离线总目录索引页路径 (`index.html`)
    pub index_html_path: String,
    /// 已生成的全部文件名清单
    pub exported_files: Vec<String>,
    /// 交付包总字节数
    pub total_bytes: usize,
}

impl DocumentTab {
    /// 一键导出全套工程与商务交付包至目标目录，并生成离线可点击总目录 `index.html`
    pub fn export_delivery_bundle(
        &self,
        output_dir: &str,
        dxf_opts: &DxfExportOptions,
        step_opts: &StepExportOptions,
        hazard_group: MediumHazardGroup,
        check_full_vacuum: bool,
    ) -> Result<DeliveryBundleSummary, String> {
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
        let company = &self.doc.meta.company_name;
        let client = &self.doc.meta.client;
        let eq_name = &self.doc.meta.equipment_name;

        let tsg = self.classify_tsg21(
            self.doc.meta.design_pressure_a_mpa,
            hazard_group,
            MediumPhase::GasOrLiquefiedGas,
        );
        let (st, s20) = self.primary_shell_stresses();
        let ptest = self.compute_pressure_test(st, s20);
        let tech = ExportTechSummary {
            tsg21_category: tsg.category_name.clone(),
            requires_gov_inspection: tsg.requires_gov_inspection,
            pressure_test_desc: ptest.describe(),
            ndt_requirement: format!("{:.0}% RT", tsg.recommended_ndt_ratio_pct),
            extra_tech_notes: Vec::new(),
        };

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

        let mut entries: Vec<(&'static str, &'static str, String, usize, bool)> =
            Vec::with_capacity(12);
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
        total_bytes += dxf_rep.stats.byte_len;
        entries.push((
            "2D 工程施工图 (DXF R12)",
            "AutoCAD AC1009 标准图框、主视图、管口方位图、展开排板与四大工程表",
            dxf_name,
            dxf_rep.stats.byte_len,
            false,
        ));

        // 1a. 原生二进制 AutoCAD 2018 (.dwg) 2D 工程施工图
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
            false,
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
                false,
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
        total_bytes += fab_dxf_rep.stats.byte_len;
        entries.push((
            "制造排板与开孔下料图 (DXF R12)",
            "筒体/裙座按板宽分幅排板、A/B类纵环缝错缝、马鞍相贯开孔曲线与封头/环板下料图",
            fab_dxf_name,
            fab_dxf_rep.stats.byte_len,
            false,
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
            false,
        ));

        // 3. GB/T 150-2024 强度设计计算书打印版 HTML
        let strength_name = format!("{safe_tag}_GB150强度计算书_打印版.html");
        let strength_html = StrengthReportEngine::to_printable_html(&strength_rep, company);
        std::fs::write(dir.join(&strength_name), strength_html.as_bytes())
            .map_err(|e| format!("写出强度计算书 HTML 失败：{e}"))?;
        total_bytes += strength_html.len();
        entries.push((
            "GB/T 150-2024 强度设计计算书",
            "A4 纵向打印版：含 TSG 21 划类、逐件壁厚/MAWP、等面积法开孔补强与四级签审",
            strength_name,
            strength_html.len(),
            true,
        ));

        // 4. 湖阳 14 列设备报价单打印版 HTML
        let quote_name = format!("{safe_tag}_14列报价单_打印版.html");
        let quote_html = quote_rep.to_printable_html(company, client);
        std::fs::write(dir.join(&quote_name), quote_html.as_bytes())
            .map_err(|e| format!("写出 14 列报价单 HTML 失败：{e}"))?;
        total_bytes += quote_html.len();
        entries.push((
            "压力容器 14 列设备报价单",
            "A4 纵向打印版：含 14 列费用拆解、单吨成本、焊缝指标、TBD 缺口提示与商务签审",
            quote_name,
            quote_html.len(),
            true,
        ));

        // 5. BOM 物料明细打印版 HTML
        let bom_name = format!("{safe_tag}_BOM明细表_打印版.html");
        let bom_html =
            quote_rep
                .bom
                .to_gaohui_printable_html(&self.doc.meta.equipment_tag, eq_name, company);
        std::fs::write(dir.join(&bom_name), bom_html.as_bytes())
            .map_err(|e| format!("写出 BOM 明细表 HTML 失败：{e}"))?;
        total_bytes += bom_html.len();
        entries.push((
            "压力容器 BOM 零部件与采购汇总表",
            "A4 横向打印版：含三大分组明细、工艺下料尺寸、材料采购汇总与管口成套明细",
            bom_name,
            bom_html.len(),
            true,
        ));

        // 6. CAPP 制造工艺过程卡打印版 HTML
        let capp_name = format!("{safe_tag}_CAPP工艺过程卡_打印版.html");
        let capp_html = CappEngine::to_printable_html(&capp_card, company);
        std::fs::write(dir.join(&capp_name), capp_html.as_bytes())
            .map_err(|e| format!("写出 CAPP 工艺卡 HTML 失败：{e}"))?;
        total_bytes += capp_html.len();
        entries.push((
            "CAPP 制造工艺过程卡",
            "A4 横向打印版：含 H/W/R 质控点徽章、全流程依据标准、车间检验员签字栏与四级签审",
            capp_name,
            capp_html.len(),
            true,
        ));

        // 7. 离线 3D 看图包 HTML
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
            true,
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
            false,
        ));

        // 9. 生成总目录离线导航页 index.html
        let index_html = render_delivery_bundle_index_html(
            &self.doc,
            &self.scene,
            &tsg,
            &strength_rep,
            &quote_rep,
            &capp_card,
            &entries,
        );
        let index_path = dir.join("index.html");
        std::fs::write(&index_path, index_html.as_bytes())
            .map_err(|e| format!("写出交付目录索引 index.html 失败：{e}"))?;
        total_bytes += index_html.len();

        let mut exported_files: Vec<String> = entries.into_iter().map(|e| e.2).collect();
        exported_files.push("index.html".to_string());

        Ok(DeliveryBundleSummary {
            output_dir: output_dir.to_string(),
            index_html_path: index_path.to_string_lossy().to_string(),
            exported_files,
            total_bytes,
        })
    }
}

fn bundle_html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 16);
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn render_delivery_bundle_index_html(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    tsg: &Tsg21ClassificationResult,
    strength: &StrengthCalcReport,
    quote: &QuoteReport,
    capp: &CappProcessCard,
    entries: &[(&'static str, &'static str, String, usize, bool)],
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
    let strength_badge = if !strength.all_passed {
        if unchecked_n > 0 {
            format!("<span class=\"badge fail\">存在不合格项，另有 {unchecked_n} 个未校核</span>")
        } else {
            "<span class=\"badge fail\">存在不合格项</span>".to_string()
        }
    } else if unchecked_n == 0 {
        "<span class=\"badge ok\">全部合格</span>".to_string()
    } else if strength.components.is_empty() {
        format!(
            "<span class=\"badge warn\">无已校核受压主件，{unchecked_n} 个受压元件未校核</span>"
        )
    } else {
        format!("<span class=\"badge warn\">已校核项合格，{unchecked_n} 个受压元件未校核</span>")
    };

    let mut out = String::with_capacity(6144);
    let _ = writeln!(
        out,
        "<!DOCTYPE html>\n<html lang=\"zh-CN\">\n<head>\n<meta charset=\"UTF-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'\">\n\
         <title>{} 全套工程与商务交付包</title>\n<style>",
        bundle_html_escape(&doc.meta.equipment_tag)
    );
    out.push_str(
        "body{font-family:'PingFang SC','Microsoft YaHei',sans-serif;background:#f3f6fb;color:#1a2533;margin:0;padding:24px;}\n\
         .wrap{max-width:1080px;margin:0 auto;}\n\
         .hero{background:linear-gradient(135deg,#164680,#2166b8);color:#fff;border-radius:10px;padding:20px 24px;box-shadow:0 4px 16px rgba(20,56,104,.16);margin-bottom:18px;}\n\
         .hero .co{font-size:13px;opacity:.9;margin-bottom:4px;}\n\
         .hero h1{margin:0 0 8px 0;font-size:22px;letter-spacing:.5px;}\n\
         .hero .meta{font-size:13px;opacity:.95;display:flex;flex-wrap:wrap;gap:14px;}\n\
         .kpi-grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:12px;margin-bottom:18px;}\n\
         .kpi{background:#fff;border:1px solid #d7e2f0;border-radius:8px;padding:12px 14px;}\n\
         .kpi .lbl{font-size:12px;color:#5a6b80;margin-bottom:4px;}\n\
         .kpi .val{font-size:16px;font-weight:700;color:#143866;}\n\
         .badge{display:inline-block;padding:2px 8px;border-radius:10px;font-size:12px;font-weight:700;}\n\
         .badge.ok{background:#e3f6ea;color:#117a3c;}\n\
         .badge.fail{background:#fdeaea;color:#b82525;}\n\
         .badge.warn{background:#fef7e0;color:#8a5300;}\n\
         .cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(310px,1fr));gap:12px;}\n\
         .card{background:#fff;border:1px solid #d5e0ee;border-radius:8px;padding:14px 16px;display:flex;flex-direction:column;justify-content:space-between;}\n\
         .card h3{margin:0 0 6px 0;font-size:15px;color:#153b6e;}\n\
         .card p{margin:0 0 12px 0;font-size:12.5px;color:#4a5c72;line-height:1.5;}\n\
         .card .foot{display:flex;justify-content:space-between;align-items:center;font-size:12px;color:#6c7d91;}\n\
         .btn{display:inline-block;background:#1e62b5;color:#fff;text-decoration:none;padding:5px 12px;border-radius:5px;font-weight:600;font-size:12px;}\n\
         .btn:hover{background:#164d91;}\n\
         .btn.sec{background:#eef4fc;color:#1a4f94;border:1px solid #c3d6ef;}\n\
         .footer{margin-top:18px;font-size:12px;color:#6c7d91;text-align:center;}\n",
    );
    out.push_str("</style>\n</head>\n<body>\n<div class=\"wrap\">\n");
    let _ = writeln!(
        out,
        "<div class=\"hero\">\n  <div class=\"co\">{}</div>\n  <h1>{}（{}）— 全套工程与商务交付包</h1>\n  <div class=\"meta\"><span>设计规范：{}</span><span>划类：{}</span><span>介质：{}</span></div>\n</div>",
        bundle_html_escape(company),
        bundle_html_escape(&doc.meta.equipment_tag),
        bundle_html_escape(&doc.meta.equipment_name),
        bundle_html_escape(&doc.meta.design_code),
        bundle_html_escape(&tsg.category_name),
        bundle_html_escape(&doc.meta.medium),
    );
    let _ = writeln!(
        out,
        "<div class=\"kpi-grid\">\n  <div class=\"kpi\"><div class=\"lbl\">GB/T 150 强度校核结论</div><div class=\"val\">{}</div></div>\n  <div class=\"kpi\"><div class=\"lbl\">设备净重 / 操作重 / 试压重</div><div class=\"val\">{:.0} / {:.0} / {:.0} kg</div></div>\n  <div class=\"kpi\"><div class=\"lbl\">焊缝总长 / CAPP 工序</div><div class=\"val\">{:.2} m / {} 道</div></div>\n  <div class=\"kpi\"><div class=\"lbl\">14 列含税报价汇总</div><div class=\"val\">{}</div></div>\n</div>\n<div class=\"cards\">",
        strength_badge,
        scene.summary.dry_weight_kg,
        scene.summary.operating_weight_kg,
        scene.summary.hydro_test_weight_kg,
        capp.total_weld_length_m,
        capp.steps.len(),
        bundle_html_escape(&quote_note),
    );
    for (title, desc, filename, byte_len, is_html) in entries {
        let kb = (*byte_len as f64) / 1024.0;
        let (btn_cls, btn_txt, target) = if *is_html {
            ("btn", "打开预览 / 打印 PDF", " target=\"_blank\"")
        } else {
            ("btn sec", "打开 / 下载文件", "")
        };
        let _ = writeln!(
            out,
            "<div class=\"card\">\n  <div><h3>{}</h3><p>{}</p></div>\n  <div class=\"foot\"><span>{} ({:.1} KB)</span><a class=\"{}\" href=\"./{}\"{}>{}</a></div>\n</div>",
            bundle_html_escape(title),
            bundle_html_escape(desc),
            bundle_html_escape(filename),
            kb,
            btn_cls,
            bundle_html_escape(filename),
            target,
            btn_txt,
        );
    }
    out.push_str(&format!(
        "</div>\n<div class=\"footer\">由 PVStudio v{} 压力容器三维参数化与数字化交付平台离线生成 · 全部打印版 HTML 支持浏览器 Cmd+P / Ctrl+P 另存为 PDF</div>\n</div>\n</body>\n</html>\n",
        env!("CARGO_PKG_VERSION")
    ));
    out
}
