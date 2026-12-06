//! 高惠风格 BOM 导出（零部件明细表 CSV / 材料采购汇总表 CSV）
//!
//! 第 2A 批统一：分组明细 CSV 的件号来自单一 [`BomExportSnapshot`]（按结构分组 +
//! 构建原序），与平铺 CSV/Excel、交付包、2D 预览/DXF 四路唯一同值，不再分组重排后
//! 从 1 重新编号；材料采购汇总表采购属性按 [`ProcurementSource`] 三概念拆分展示。

use super::BomSummary;
use super::snapshot::BomExportSnapshot;

impl BomSummary {
    /// 导出高惠标准格式「零部件明细表 CSV」（按三大结构分组 + 分组小计 + 整机合计）
    ///
    /// 件号取自单一快照（分组次序即快照构建次序），表尾附重量守恒校验行
    /// （纳入合计 + 临时工装剔除项 == 全量明细）。
    #[must_use]
    pub fn to_gaohui_detail_csv(&self, equipment_tag: &str, equipment_name: &str) -> String {
        use std::fmt::Write as _;
        let snap = BomExportSnapshot::from_summary(self);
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
            "设备位号,{},设备名称,{},净重合计(kg),{:.2},临时工装剔除(kg),{:.2}",
            bom_csv_escape(equipment_tag),
            bom_csv_escape(equipment_name),
            self.total_net_weight_kg,
            snap.temp_tooling_weight_kg
        );
        csv.push_str("件号,结构分组,管口位号,图号/标准号(含年号全称),零件名称,规格描述,工艺下料尺寸,材料,单台数量,备件数,单重(kg),总重(kg),内表面积(m2)-衬里,外表面积(m2)-油漆,内容积(m3),螺栓套数,工艺路线,备注\n");
        for sec in super::snapshot::GAOHUI_SECTIONS {
            let sec_lines: Vec<_> = snap.lines.iter().filter(|l| l.section == *sec).collect();
            if sec_lines.is_empty() {
                continue;
            }
            let mut sec_wt = 0.0;
            let mut sec_in = 0.0;
            let mut sec_out = 0.0;
            let mut sec_vol = 0.0;
            for l in sec_lines {
                let grp = l.nozzle_tag.as_deref().unwrap_or("-");
                let bolts = l
                    .bolt_count
                    .map_or_else(|| "-".to_string(), |b| b.to_string());
                let _ = writeln!(
                    csv,
                    "{},{},{},{},{},{},{},{},{},{},{:.2},{:.2},{:.3},{:.3},{:.4},{},{},{}",
                    l.item_no,
                    sec,
                    bom_csv_escape(grp),
                    bom_csv_escape(&l.standard_or_drawing),
                    bom_csv_escape(&l.name),
                    bom_csv_escape(&l.spec),
                    bom_csv_escape(&l.cutting_size),
                    bom_csv_escape(&l.material),
                    l.quantity,
                    l.spare_quantity,
                    l.unit_weight_kg,
                    l.total_weight_kg,
                    l.inner_area_m2,
                    l.outer_area_m2,
                    l.internal_volume_m3,
                    bolts,
                    bom_csv_escape(&l.process_route),
                    bom_csv_escape(&l.remarks),
                );
                sec_wt += l.total_weight_kg;
                sec_in += l.inner_area_m2;
                sec_out += l.outer_area_m2;
                sec_vol += l.internal_volume_m3;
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
        // 重量守恒校验行（临时工装剔除口径显式披露，破坏即 Err 文本进备注）
        if let Err(violation) = self.assert_weight_conservation() {
            let _ = writeln!(
                csv,
                "守恒校验,异常,,,,,,,,,,,,,,,,{}`,",
                bom_csv_escape(&violation)
            );
        } else if snap.temp_tooling_weight_kg > 0.0 {
            let _ = writeln!(
                csv,
                "守恒校验,通过,,,,,,,,,,,,,,,纳入{:.2}kg+临时工装{:.2}kg=全量明细,,",
                self.total_net_weight_kg, snap.temp_tooling_weight_kg
            );
        }
        csv
    }

    /// 导出高惠标准格式「按材料汇总采购表 CSV」
    ///
    /// 第 2A 批改用重构版 [`super::procurement`] 汇总：完整合并键聚合、显式计量单位、
    /// 三概念拆分采购属性（自定义非标外购件不再误标「外购标准件」）、钢管累计净长与支数。
    #[must_use]
    pub fn to_gaohui_material_summary_csv(&self, equipment_tag: &str) -> String {
        use std::fmt::Write as _;
        let mut csv = String::with_capacity(2048);
        csv.push('\u{feff}');
        let _ = writeln!(
            csv,
            "设备位号,{},材料采购汇总表,纳入净重(kg),{:.2},临时工装剔除(kg),{:.2}",
            bom_csv_escape(equipment_tag),
            self.total_net_weight_kg,
            self.temp_tooling_weight_kg()
        );
        csv.push_str("序号,物料分类,材料牌号,采购规格(下单口径),执行标准/图号,计量单位,数量,钢管净长(m),钢管支数,净重(kg),占净重比(%),外表面积(m2),内表面积(m2),采购属性,询价门禁\n");
        for (idx, r) in self.procurement_summary_v2().iter().enumerate() {
            let _ = writeln!(
                csv,
                "{},{},{},{},{},{},{},{:.3},{},{:.2},{:.1}%,{:.3},{:.3},{},{}",
                idx + 1,
                bom_csv_escape(&r.key.material_class),
                bom_csv_escape(&r.key.material),
                bom_csv_escape(&r.key.spec),
                bom_csv_escape(&r.key.standard),
                r.unit.symbol(),
                r.quantity,
                r.total_net_length_m,
                r.pipe_piece_count,
                r.net_weight_kg,
                r.weight_ratio_pct,
                r.outer_area_m2,
                r.inner_area_m2,
                r.source.label(),
                if r.requires_inquiry {
                    "须逐项询价"
                } else {
                    "-"
                },
            );
        }
        csv
    }
}

fn bom_csv_escape(s: &str) -> String {
    // 高惠 CSV 直开：含逗号/引号/换行的字段加双引号转义
    let needs = s.contains(',') || s.contains('"') || s.contains('\n') || s.contains('\r');
    if needs {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}
