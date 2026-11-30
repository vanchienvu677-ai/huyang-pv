//! 高惠风格 BOM 导出（零部件明细表 CSV / 材料采购汇总表 CSV）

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
