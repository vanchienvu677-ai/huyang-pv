//! 高惠风格 BOM 三表导出（零部件明细表 CSV / 材料采购汇总表 CSV / A4 横向打印 HTML）

use super::{BomItem, BomSummary, WeightSource};

impl BomSummary {
    /// 导出高惠标准格式「零部件明细表 CSV」（按三大结构分组 + 分组小计 + 整机合计）
    #[must_use]
    pub fn to_gaohui_detail_csv(&self, equipment_tag: &str, equipment_name: &str) -> String {
        use std::fmt::Write as _;
        let mut csv = String::with_capacity(4096);
        csv.push('\u{feff}');
        if let Some(ent) = &self.enterprise_header {
            let _ = writeln!(
                csv,
                "公司名称,{},项目名称,{},装置或单元名称,{},合同号,{},图纸编号,{},版本,{}",
                bom_csv_escape(&ent.company_name),
                bom_csv_escape(&ent.project_name),
                bom_csv_escape(&ent.unit_name),
                bom_csv_escape(&ent.contract_no),
                bom_csv_escape(&ent.drawing_no),
                bom_csv_escape(&ent.revision)
            );
        }
        let _ = writeln!(
            csv,
            "设备位号,{},设备名称,{},净重合计(kg),{:.2}",
            bom_csv_escape(equipment_tag),
            bom_csv_escape(equipment_name),
            self.total_net_weight_kg
        );
        csv.push_str("件号,结构分组,管口位号,图号/标准号(含年号全称),零件名称,规格描述,工艺下料尺寸,材料,单台数量,备件数,单重(kg),总重(kg),内表面积(m2)-衬里,外表面积(m2)-油漆,内容积(m3),螺栓套数,工艺路线,备注\n");
        let sections = [
            "一、主体承压构件",
            "二、工艺管口及人孔组件",
            "三、支座、吊耳及结构附件",
        ];
        let mut item_no = 1_usize;
        for sec in sections {
            let sec_items: Vec<&BomItem> = self
                .items
                .iter()
                .filter(|it| it.category.gaohui_section() == sec)
                .collect();
            if sec_items.is_empty() {
                continue;
            }
            let mut sec_wt = 0.0;
            let mut sec_in = 0.0;
            let mut sec_out = 0.0;
            let mut sec_vol = 0.0;
            for it in &sec_items {
                let std_ref = match &it.weight_source {
                    WeightSource::StandardTable { standard } => standard.as_str(),
                    WeightSource::GeometricFallback => "自制件(3D解析重)",
                    WeightSource::Estimated { basis } => basis.as_str(),
                };
                let grp = it.nozzle_group.as_deref().unwrap_or("-");
                let bolts = it
                    .bolt_count
                    .map_or_else(|| "-".to_string(), |b| b.to_string());
                let _ = writeln!(
                    csv,
                    "{item_no},{sec},{},{},{},{},{},{},{},{},{:.2},{:.2},{:.3},{:.3},{:.4},{},{},{}",
                    bom_csv_escape(grp),
                    bom_csv_escape(std_ref),
                    bom_csv_escape(&it.name),
                    bom_csv_escape(&it.spec),
                    bom_csv_escape(&it.cutting_size),
                    bom_csv_escape(&it.material),
                    it.quantity,
                    it.spare_quantity,
                    it.unit_weight_kg,
                    it.total_weight_kg,
                    it.inner_area_m2,
                    it.outer_area_m2,
                    it.internal_volume_m3,
                    bolts,
                    bom_csv_escape(&it.process_route),
                    bom_csv_escape(&it.remarks),
                );
                sec_wt += it.total_weight_kg;
                sec_in += it.inner_area_m2;
                sec_out += it.outer_area_m2;
                sec_vol += it.internal_volume_m3;
                item_no += 1;
            }
            let _ = writeln!(
                csv,
                ",{sec} 小计,,,,,,,,,,{:.2},{:.3},{:.3},{:.4},,",
                sec_wt, sec_in, sec_out, sec_vol
            );
        }
        let _ = writeln!(
            csv,
            "合计,整机总计,,,,,,,,,,{:.2},{:.3},{:.3},{:.4},{},碳钢{:.1}kg/不锈钢{:.1}kg/外购标准件{:.1}kg",
            self.total_net_weight_kg,
            self.total_lining_inner_area_m2,
            self.total_paint_outer_area_m2,
            self.total_internal_volume_m3,
            self.total_bolts,
            self.carbon_steel_weight_kg,
            self.stainless_steel_weight_kg,
            self.standard_parts_weight_kg,
        );
        csv
    }

    /// 导出高惠标准格式「按材料汇总采购表 CSV」
    #[must_use]
    pub fn to_gaohui_material_summary_csv(&self, equipment_tag: &str) -> String {
        use std::fmt::Write as _;
        let mut csv = String::with_capacity(2048);
        csv.push('\u{feff}');
        let _ = writeln!(
            csv,
            "设备位号,{},材料采购汇总表,总净重(kg),{:.2}",
            bom_csv_escape(equipment_tag),
            self.total_net_weight_kg
        );
        csv.push_str("序号,物料分类,材料牌号,代表规格/下料尺寸,汇总件数,汇总净重(kg),占净重比(%),外表面积(m2),内表面积(m2),采购属性\n");
        for (idx, r) in self.material_procurement_summary().iter().enumerate() {
            let _ = writeln!(
                csv,
                "{},{},{},{},{},{:.2},{:.1}%,{:.3},{:.3},{}",
                idx + 1,
                bom_csv_escape(&r.category_label),
                bom_csv_escape(&r.material),
                bom_csv_escape(&r.sample_spec),
                r.total_quantity,
                r.total_weight_kg,
                r.weight_ratio_pct,
                r.outer_area_m2,
                r.inner_area_m2,
                if r.is_standard_purchased {
                    "外购标准件"
                } else {
                    "主材/自制件"
                }
            );
        }
        csv
    }

    /// 导出可浏览器直接打印 / 另存为 PDF 的高惠风格 A4 横向 BOM 明细与材料汇总 HTML
    #[must_use]
    pub fn to_gaohui_printable_html(
        &self,
        equipment_tag: &str,
        equipment_name: &str,
        company_name: &str,
    ) -> String {
        use std::fmt::Write as _;
        let mut h = String::with_capacity(14_336);
        let company = if company_name.trim().is_empty() {
            "-"
        } else {
            company_name.trim()
        };
        let _ = write!(
            h,
            r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'" />
<title>压力容器 BOM 零部件明细与材料汇总表 — {tag} ({name})</title>
<style>
  @page {{ size: A4 landscape; margin: 12mm 11mm; }}
  * {{ box-sizing: border-box; }}
  body {{
    font-family: "PingFang SC", "Hiragino Sans GB", "Microsoft YaHei", "Noto Sans CJK SC", sans-serif;
    color: #1f2937; background: #eef2f7; margin: 0; padding: 18px; font-size: 11px; line-height: 1.45;
  }}
  .toolbar {{
    max-width: 297mm; margin: 0 auto 10px auto; display: flex; justify-content: space-between;
    align-items: center; background: #fff; border: 1px solid #d2dbe6; border-radius: 6px; padding: 8px 14px;
  }}
  .toolbar button {{
    background: #1092a8; color: #fff; border: none; border-radius: 4px; padding: 6px 14px; font-size: 12px; cursor: pointer;
  }}
  .sheet {{
    max-width: 297mm; margin: 0 auto; background: #fff; border: 1px solid #cfd8e3;
    box-shadow: 0 4px 18px rgba(15,23,42,0.08); padding: 12mm 12mm;
  }}
  .header {{ border-bottom: 2px solid #1092a8; padding-bottom: 8px; margin-bottom: 10px; }}
  .header h1 {{ margin: 0 0 4px 0; font-size: 18px; color: #0d4a5e; }}
  .sub {{ font-size: 11px; color: #475569; }}
  .summary-bar {{
    background: #f1f6fa; border: 1px solid #d5e0ea; border-radius: 4px; padding: 6px 10px;
    margin-bottom: 10px; font-size: 11px; color: #0d4a5e; font-weight: 600;
  }}
  h2 {{ font-size: 13px; color: #0d4a5e; border-left: 3px solid #1092a8; padding-left: 7px; margin: 12px 0 6px 0; }}
  table {{ width: 100%; border-collapse: collapse; margin-bottom: 10px; font-size: 10.5px; }}
  th, td {{ border: 1px solid #cbd5e1; padding: 4px 5px; }}
  th {{ background: #f1f6fa; color: #1e3a52; font-weight: 600; text-align: center; }}
  td.num {{ text-align: right; font-variant-numeric: tabular-nums; }}
  td.ctr {{ text-align: center; }}
  tr.sec td {{ background: #e8f4f8; font-weight: 700; color: #0d4a5e; }}
  tr.subtot td {{ background: #f8fafc; font-weight: 600; color: #334155; }}
  tr.grand td {{ background: #e0f2f7; font-weight: 700; color: #0d4a5e; }}
  .sign-table {{ margin-top: 14px; }}
  .sign-table th {{ width: 25%; }}
  .sign-table td {{ height: 28px; text-align: center; color: #64748b; }}
  @media print {{
    body {{ background: #fff; padding: 0; }}
    .toolbar {{ display: none; }}
    .sheet {{ border: none; box-shadow: none; padding: 0; max-width: none; }}
    tr {{ break-inside: avoid; }}
  }}
</style>
</head>
<body>
<div class="toolbar">
  <span>PVStudio — 压力容器 BOM 零部件明细与材料采购汇总表（A4 横向打印版）</span>
  <button onclick="window.print()">打印 / 另存为 PDF</button>
</div>
<div class="sheet">
  <div class="header">
    <h1>压力容器 BOM 零部件明细表与材料采购汇总表</h1>
    <div class="sub">单位：{company} &nbsp;|&nbsp; 设备位号：<strong>{tag}</strong> &nbsp;|&nbsp; 设备名称：<strong>{name}</strong></div>
  </div>
  <div class="summary-bar">
    总净重：{wt:.1} kg（碳钢 {cs:.1} / 不锈钢 {ss:.1} / 复合板 {clad:.1} / 外购标准件 {std:.1} kg） &nbsp;|&nbsp;
    螺栓：{bolts} 套 &nbsp;|&nbsp; 衬里内面积：{ain:.2} m² &nbsp;|&nbsp; 油漆外面积：{aout:.2} m² &nbsp;|&nbsp; 总容积：{vol:.3} m³
  </div>

  <h2>一、零部件明细表（按三大结构分组）</h2>
  <table>
    <thead>
      <tr>
        <th>件号</th><th>图号/标准号（含年号全称）</th><th>零件名称</th><th>规格描述</th><th>工艺下料尺寸</th>
        <th>材料</th><th>数量</th><th>单重(kg)</th><th>总重(kg)</th><th>内面积(m²)</th><th>外面积(m²)</th><th>工艺路线</th><th>备注</th>
      </tr>
    </thead>
    <tbody>
"#,
            tag = pv_text::escape_html(equipment_tag),
            name = pv_text::escape_html(equipment_name),
            company = pv_text::escape_html(company),
            wt = self.total_net_weight_kg,
            cs = self.carbon_steel_weight_kg,
            ss = self.stainless_steel_weight_kg,
            clad = self.clad_plate_weight_kg,
            std = self.standard_parts_weight_kg,
            bolts = self.total_bolts,
            ain = self.total_lining_inner_area_m2,
            aout = self.total_paint_outer_area_m2,
            vol = self.total_internal_volume_m3,
        );

        let sections = [
            "一、主体承压构件",
            "二、工艺管口及人孔组件",
            "三、支座、吊耳及结构附件",
        ];
        let mut item_no = 1_usize;
        for sec in sections {
            let sec_items: Vec<&BomItem> = self
                .items
                .iter()
                .filter(|it| it.category.gaohui_section() == sec)
                .collect();
            if sec_items.is_empty() {
                continue;
            }
            let _ = writeln!(
                h,
                "      <tr class=\"sec\"><td colspan=\"13\">{sec}</td></tr>"
            );
            let (mut swt, mut sin, mut sout) = (0.0, 0.0, 0.0);
            for it in &sec_items {
                let std_ref = match &it.weight_source {
                    WeightSource::StandardTable { standard } => standard.as_str(),
                    WeightSource::GeometricFallback => "自制件（3D解析重）",
                    WeightSource::Estimated { basis } => basis.as_str(),
                };
                let _ = writeln!(
                    h,
                    "      <tr><td class=\"ctr\">{item_no:02}</td><td>{}</td><td><strong>{}</strong></td><td>{}</td><td>{}</td><td class=\"ctr\">{}</td><td class=\"ctr\">{}</td><td class=\"num\">{:.2}</td><td class=\"num\">{:.2}</td><td class=\"num\">{:.3}</td><td class=\"num\">{:.3}</td><td>{}</td><td>{}</td></tr>",
                    pv_text::escape_html(std_ref),
                    pv_text::escape_html(&it.name),
                    pv_text::escape_html(&it.spec),
                    pv_text::escape_html(&it.cutting_size),
                    pv_text::escape_html(&it.material),
                    it.quantity,
                    it.unit_weight_kg,
                    it.total_weight_kg,
                    it.inner_area_m2,
                    it.outer_area_m2,
                    pv_text::escape_html(&it.process_route),
                    pv_text::escape_html(&it.remarks),
                );
                swt += it.total_weight_kg;
                sin += it.inner_area_m2;
                sout += it.outer_area_m2;
                item_no += 1;
            }
            let _ = writeln!(
                h,
                "      <tr class=\"subtot\"><td colspan=\"8\">{sec} 小计（{} 项）</td><td class=\"num\">{swt:.2}</td><td class=\"num\">{sin:.3}</td><td class=\"num\">{sout:.3}</td><td colspan=\"2\"></td></tr>",
                sec_items.len()
            );
        }
        let _ = writeln!(
            h,
            "      <tr class=\"grand\"><td colspan=\"8\">整机合计（共 {} 项，螺栓 {} 套）</td><td class=\"num\">{:.2}</td><td class=\"num\">{:.3}</td><td class=\"num\">{:.3}</td><td colspan=\"2\">总容积 {:.3} m³</td></tr>",
            self.items.len(),
            self.total_bolts,
            self.total_net_weight_kg,
            self.total_lining_inner_area_m2,
            self.total_paint_outer_area_m2,
            self.total_internal_volume_m3,
        );
        h.push_str("    </tbody>\n  </table>\n");

        h.push_str(
            "  <h2>二、材料采购汇总表</h2>\n  <table>\n    <thead><tr><th>序号</th><th>物料分类</th><th>材料牌号</th><th>代表规格/下料尺寸</th><th>汇总件数</th><th>汇总净重(kg)</th><th>占净重比</th><th>外面积(m²)</th><th>内面积(m²)</th><th>采购属性</th></tr></thead>\n    <tbody>\n",
        );
        for (idx, r) in self.material_procurement_summary().iter().enumerate() {
            let _ = writeln!(
                h,
                "      <tr><td class=\"ctr\">{:02}</td><td>{}</td><td class=\"ctr\"><strong>{}</strong></td><td>{}</td><td class=\"ctr\">{}</td><td class=\"num\">{:.2}</td><td class=\"num\">{:.1}%</td><td class=\"num\">{:.3}</td><td class=\"num\">{:.3}</td><td class=\"ctr\">{}</td></tr>",
                idx + 1,
                pv_text::escape_html(&r.category_label),
                pv_text::escape_html(&r.material),
                pv_text::escape_html(&r.sample_spec),
                r.total_quantity,
                r.total_weight_kg,
                r.weight_ratio_pct,
                r.outer_area_m2,
                r.inner_area_m2,
                if r.is_standard_purchased {
                    "外购标准件"
                } else {
                    "主材/自制件"
                },
            );
        }
        h.push_str(
            r#"    </tbody>
  </table>
  <table class="sign-table">
    <thead><tr><th>编制</th><th>校核</th><th>审核</th><th>审定</th></tr></thead>
    <tbody><tr><td>签字 / 日期：</td><td>签字 / 日期：</td><td>签字 / 日期：</td><td>签字 / 日期：</td></tr></tbody>
  </table>
</div>
</body>
</html>
"#,
        );
        h
    }
}

fn bom_csv_escape(s: &str) -> String {
    let starts_formula = match s.as_bytes().first() {
        Some(b'=' | b'+' | b'@' | b'\t' | b'\r') => true,
        Some(b'-') => s.len() > 1 && s.trim().parse::<f64>().is_err(),
        _ => false,
    };
    let safe: std::borrow::Cow<'_, str> = if starts_formula {
        std::borrow::Cow::Owned(format!("'{s}"))
    } else {
        std::borrow::Cow::Borrowed(s)
    };
    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe.into_owned()
    }
}
