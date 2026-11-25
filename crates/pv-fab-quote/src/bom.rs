//! 标准化 BOM 聚合构建器（带 `WeightSource` 官标溯源标记）
//!
//! 聚合 `PvDocument`、`EvaluatedScene` 与 `pv-standards::StandardsCatalog`：
//! - 管法兰、设备法兰、鞍座优先查询国标/行标官方原表并标记 `WeightSource::StandardTable`
//! - 查无记录时安全回退至 `EvaluatedScene.props_by_id` 几何计算重并标记 `WeightSource::GeometricFallback`
//! - 内衬法兰翻边自动联动 `pv-lining::compute_extended_bolt_length` 核算加长螺栓

use crate::error::FabQuoteError;
use crate::material::{MaterialGroup, parse_material};
use pv_kernel::EvaluatedScene;
use pv_lining::compute_extended_bolt_length;
use pv_model::{
    AttachmentKind, LegType, LiftingLugKind, MainComponentKind, NodeId, PvDocument,
    SafetyReliefKind, SightGlassKind, SphericalHeadKind, TowerInternalKind,
};
use pv_standards::{
    EAR_LUG_SUPPORT_STANDARDS, FlangeStandard, FlangeType, StandardsCatalog, VesselFlangeType,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 构件重量数据溯源标记
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum WeightSource {
    /// 来自 `pv-standards` 官方标准原表
    StandardTable {
        /// 标准号与规格说明
        standard: String,
    },
    /// 查无官标记录，安全回退至 `pv-kernel` 三维几何解析计算重
    GeometricFallback,
    /// 官标只规定结构 / 型式、未给单重或尺寸表，按经验公式或按图几何估算的重量
    Estimated {
        /// 估算依据说明（含相关标准号与“标准未规定”的表述）
        basis: String,
    },
}

/// BOM 物料分类（驱动 14 列报价第 1 列主材费 vs 第 2 列外购标准件费分流）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum BomCategory {
    /// 主承压钢板（筒体、锥壳、球壳、裙座、平盖）
    MainPlate,
    /// 封头（含投料厚度毛坯重参考）
    Head,
    /// 外购管法兰（HG/T 20592 等）
    StandardFlange,
    /// 容器设备法兰（NB/T 47021~47023）
    VesselFlange,
    /// 密封垫片
    Gasket,
    /// 换热器管板
    Tubesheet,
    /// 换热管束（含折流板与拉杆）
    TubeBundle,
    /// 接管与补强圈
    NozzlePipe,
    /// 卧式鞍座
    Saddle,
    /// 耳座、加强圈、球罐支柱等结构附件
    SupportAndRing,
}

impl BomCategory {
    /// 高惠 BOM 三大结构分组标题
    #[must_use]
    pub const fn gaohui_section(self) -> &'static str {
        match self {
            Self::MainPlate
            | Self::Head
            | Self::VesselFlange
            | Self::Gasket
            | Self::Tubesheet
            | Self::TubeBundle => "一、主体承压构件",
            Self::NozzlePipe | Self::StandardFlange => "二、工艺管口及人孔组件",
            Self::Saddle | Self::SupportAndRing => "三、支座、吊耳及结构附件",
        }
    }

    /// 中文物料分类名称（供采购汇总表）
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::MainPlate => "主承压钢板",
            Self::Head => "封头",
            Self::StandardFlange => "管法兰/视镜标准件",
            Self::VesselFlange => "容器设备法兰",
            Self::Gasket => "密封垫片",
            Self::Tubesheet => "换热器管板",
            Self::TubeBundle => "换热管束",
            Self::NozzlePipe => "接管与补强圈",
            Self::Saddle => "卧式鞍座",
            Self::SupportAndRing => "支座/吊耳/内件与结构附件",
        }
    }
}

/// 单条标准化 BOM 明细行
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BomItem {
    pub node_id: NodeId,
    pub name: String,
    pub category: BomCategory,
    pub material: String,
    pub material_group: MaterialGroup,
    pub spec: String,
    /// 工艺下料尺寸（对齐高惠手册第 14/23 页，如 `3204×3000×10`、`Φ1520×14`）
    #[serde(default)]
    pub cutting_size: String,
    pub quantity: u32,
    /// 备件数量（默认 0，便于采购清单区分单台用量与备件）
    #[serde(default)]
    pub spare_quantity: u32,
    pub unit_weight_kg: f64,
    pub total_weight_kg: f64,
    pub weight_source: WeightSource,
    pub outer_area_m2: f64,
    pub inner_area_m2: f64,
    /// 构件内容积（m³，用于设备总容积汇总与水压试验注水核算）
    #[serde(default)]
    pub internal_volume_m3: f64,
    /// 制造工艺路线简码（如 `下料→卷圆→纵缝焊→校圆`、`外购入库→复验`）
    #[serde(default)]
    pub process_route: String,
    /// 管口分组位号（对齐高惠手册第 14 页 N1/N2/N3 按管口分组，非管口件为 None）
    #[serde(default)]
    pub nozzle_group: Option<String>,
    /// 是否归入第 2 列外购标准件及附件费（否则归入第 1 列主材费）
    pub is_standard_purchased: bool,
    /// 关联螺栓数量（法兰类）
    pub bolt_count: Option<u32>,
    /// 内衬翻边加长后推荐螺栓长度（mm，若启用内衬加长）
    pub extended_bolt_length_mm: Option<f64>,
    /// 备注列（对齐高惠 BOM：`S.S=25.921` 覆层净重、`运输鞍座(临时)` 等）
    #[serde(default)]
    pub remarks: String,
}

/// 整机 BOM 汇总结果
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BomSummary {
    pub items: Vec<BomItem>,
    pub total_net_weight_kg: f64,
    pub carbon_steel_weight_kg: f64,
    pub stainless_steel_weight_kg: f64,
    pub clad_plate_weight_kg: f64,
    pub standard_parts_weight_kg: f64,
    pub carbon_outer_area_m2: f64,
    pub stainless_surface_area_m2: f64,
    /// 设备内表面积总计（m²，用于衬里/酸洗核算，对齐高惠手册第 14 页）
    #[serde(default)]
    pub total_lining_inner_area_m2: f64,
    /// 设备外表面积总计（m²，仅含壳体/封头/外附件油漆保温面积，不含换热管束及塔内件）
    #[serde(default)]
    pub total_paint_outer_area_m2: f64,
    /// 换热管束理论换热面积总计（m²，与设备外表面油漆面积独立分列）
    #[serde(default)]
    pub total_heat_transfer_area_m2: f64,
    /// 设备内容积总计（m³，用于 TSG 21 划类与水压试验核算）
    #[serde(default)]
    pub total_internal_volume_m3: f64,
    pub total_tubesheet_holes: u32,
    pub total_bolts: u32,
    pub warnings: Vec<String>,
    /// 企业基础数据与图纸/BOM 表头模板（$公司名称/$项目名称/$装置或单元名称/$合同号/$图纸编号/$版本）
    #[serde(default)]
    pub enterprise_header: Option<pv_model::EnterpriseProfile>,
}

/// 高惠风格：按材料牌号与物料类别聚合的采购汇总行
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MaterialProcurementRow {
    pub category_label: String,
    pub material: String,
    pub sample_spec: String,
    pub total_quantity: u32,
    pub total_weight_kg: f64,
    pub weight_ratio_pct: f64,
    pub outer_area_m2: f64,
    pub inner_area_m2: f64,
    pub is_standard_purchased: bool,
}

/// 高惠风格：按管口位号（N1/N2/M1...）聚合的管口成套明细组
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NozzleGroupSummary {
    pub nozzle_tag: String,
    pub items: Vec<BomItem>,
    pub subtotal_weight_kg: f64,
    pub total_bolts: u32,
    pub extended_bolt_length_mm: Option<f64>,
}

impl BomSummary {
    /// 生成高惠风格「按材料汇总采购表」（按材料牌号 + 物料类别 + 采购属性聚合）
    #[must_use]
    pub fn material_procurement_summary(&self) -> Vec<MaterialProcurementRow> {
        let mut map: std::collections::BTreeMap<(String, String, bool), MaterialProcurementRow> =
            std::collections::BTreeMap::new();
        for item in &self.items {
            let key = (
                item.material.clone(),
                item.category.label().to_string(),
                item.is_standard_purchased,
            );
            let entry = map.entry(key).or_insert_with(|| MaterialProcurementRow {
                category_label: item.category.label().to_string(),
                material: item.material.clone(),
                sample_spec: item.cutting_size.clone(),
                total_quantity: 0,
                total_weight_kg: 0.0,
                weight_ratio_pct: 0.0,
                outer_area_m2: 0.0,
                inner_area_m2: 0.0,
                is_standard_purchased: item.is_standard_purchased,
            });
            entry.total_quantity = entry.total_quantity.saturating_add(item.quantity);
            entry.total_weight_kg += item.total_weight_kg;
            entry.outer_area_m2 += item.outer_area_m2;
            entry.inner_area_m2 += item.inner_area_m2;
        }
        let denom = self.total_net_weight_kg.max(1e-6);
        let mut rows: Vec<MaterialProcurementRow> = map.into_values().collect();
        for r in &mut rows {
            r.weight_ratio_pct = (r.total_weight_kg / denom) * 100.0;
        }
        rows.sort_by(|a, b| b.total_weight_kg.total_cmp(&a.total_weight_kg));
        rows
    }

    /// 生成高惠风格「按管口位号分组明细表」（N1/N2/M1 接管 + 法兰 + 螺栓成套小计）
    #[must_use]
    pub fn nozzle_group_summary(&self) -> Vec<NozzleGroupSummary> {
        let mut order: Vec<String> = Vec::new();
        let mut groups: std::collections::HashMap<String, Vec<BomItem>> =
            std::collections::HashMap::new();
        for item in &self.items {
            if let Some(tag) = &item.nozzle_group {
                if !groups.contains_key(tag) {
                    order.push(tag.clone());
                }
                groups.entry(tag.clone()).or_default().push(item.clone());
            }
        }
        order
            .into_iter()
            .filter_map(|tag| {
                let list = groups.remove(&tag)?;
                let subtotal_weight_kg: f64 = list.iter().map(|i| i.total_weight_kg).sum();
                let total_bolts: u32 = list.iter().filter_map(|i| i.bolt_count).sum();
                let extended_bolt_length_mm = list
                    .iter()
                    .filter_map(|i| i.extended_bolt_length_mm)
                    .fold(None, |acc: Option<f64>, v| Some(acc.map_or(v, |a| a.max(v))));
                Some(NozzleGroupSummary {
                    nozzle_tag: tag,
                    items: list,
                    subtotal_weight_kg,
                    total_bolts,
                    extended_bolt_length_mm,
                })
            })
            .collect()
    }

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
                let bolts = it.bolt_count.map_or_else(|| "-".to_string(), |b| b.to_string());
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
                if r.is_standard_purchased { "外购标准件" } else { "主材/自制件" }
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
        let esc = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
        };

        let _ = write!(
            h,
            r#"<!DOCTYPE html>
<html lang="zh-CN">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1.0" />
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
            tag = esc(equipment_tag),
            name = esc(equipment_name),
            company = esc(company),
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
            let _ = writeln!(h, "      <tr class=\"sec\"><td colspan=\"13\">{sec}</td></tr>");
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
                    esc(std_ref),
                    esc(&it.name),
                    esc(&it.spec),
                    esc(&it.cutting_size),
                    esc(&it.material),
                    it.quantity,
                    it.unit_weight_kg,
                    it.total_weight_kg,
                    it.inner_area_m2,
                    it.outer_area_m2,
                    esc(&it.process_route),
                    esc(&it.remarks),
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
                esc(&r.category_label),
                esc(&r.material),
                esc(&r.sample_spec),
                r.total_quantity,
                r.total_weight_kg,
                r.weight_ratio_pct,
                r.outer_area_m2,
                r.inner_area_m2,
                if r.is_standard_purchased { "外购标准件" } else { "主材/自制件" },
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

/// 标准化 BOM 构建器
pub struct BomBuilder;

impl BomBuilder {
    /// 聚合 `PvDocument` + `EvaluatedScene` + `StandardsCatalog` 构建带溯源标记的 BOM
    ///
    /// - `saddle_use_solid_weight_override`：若为 `true`，鞍座优先取三维几何实体重（应对高惠文献 42 官标鞍座偏轻 6~12% 红线）。
    pub fn build(
        doc: &PvDocument,
        scene: &EvaluatedScene,
        saddle_use_solid_weight_override: bool,
    ) -> Result<BomSummary, FabQuoteError> {
        let mut items = Vec::new();
        let mut warnings = Vec::new();
        let mut internal_node_ids = std::collections::BTreeSet::new();
        let mut tower_internal_ids = std::collections::BTreeSet::new();
        let mut total_tubesheet_holes = 0_u32;
        let mut total_bolts = 0_u32;

        let extend_bolts = doc.lining.extend_bolts && doc.lining.thickness_mm > 0.0;

        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                let geom_props = scene.props_by_id.get(&mc.id).copied().unwrap_or_default();
                let mat_cls = match parse_material(&mc.material, None) {
                    Ok(c) => c,
                    Err(e) => {
                        warnings.push(format!("构件「{}」{e}，暂按碳钢归类提示人工复核", mc.name));
                        crate::material::MaterialClassification {
                            normalized_grade: mc.material.clone(),
                            group: MaterialGroup::CarbonSteel,
                            weld_metal_density_kg_m3: mc.density_kg_m3.max(7850.0),
                        }
                    }
                };

                let (category, is_std, unit_wt, wt_src, bolts, ext_bolt_len) = match &mc.kind {
                    MainComponentKind::Cylinder { .. }
                    | MainComponentKind::Cone { .. }
                    | MainComponentKind::SphereShell { .. }
                    | MainComponentKind::FlatCover { .. }
                    | MainComponentKind::Skirt { .. }
                    | MainComponentKind::TankBottom { .. }
                    | MainComponentKind::TankRoof { .. } => (
                        BomCategory::MainPlate,
                        false,
                        geom_props.weight_kg,
                        WeightSource::GeometricFallback,
                        None,
                        None,
                    ),
                    MainComponentKind::SphericalDishedHead {
                        head_kind,
                        inner_diameter_mm,
                        ..
                    } => {
                        let dn = inner_diameter_mm.round().max(0.0) as u32;
                        let std_rec = match head_kind {
                            SphericalHeadKind::Hemispherical => StandardsCatalog::find_head_hha(dn),
                            SphericalHeadKind::Torispherical => StandardsCatalog::find_head_tha(dn),
                            SphericalHeadKind::SphericalCap => StandardsCatalog::find_head_sdh(dn),
                        };
                        let src = if let Some(rec) = std_rec {
                            WeightSource::StandardTable {
                                standard: format!("{} {}{dn}", rec.full_standard(), head_kind.code()),
                            }
                        } else {
                            WeightSource::GeometricFallback
                        };
                        (BomCategory::Head, false, geom_props.weight_kg, src, None, None)
                    }
                    MainComponentKind::ExpansionJoint {
                        inner_diameter_mm,
                        wave_count,
                        ..
                    } => {
                        let dn = inner_diameter_mm.round().max(0.0) as u32;
                        let src = if let Some(rec) = StandardsCatalog::find_expansion_joint(dn) {
                            WeightSource::StandardTable {
                                standard: format!("{} DN{} ({}波)", rec.full_standard(), rec.dn_mm, wave_count),
                            }
                        } else {
                            WeightSource::GeometricFallback
                        };
                        (BomCategory::SupportAndRing, true, geom_props.weight_kg, src, None, None)
                    }
                    MainComponentKind::EllipticalHead {
                        inner_diameter_mm,
                        blank_thickness_mm,
                        thickness_mm,
                        ..
                    } => {
                        let dn = inner_diameter_mm.round().max(0.0) as u32;
                        let wt_ratio = if *thickness_mm > 0.0 && *blank_thickness_mm > *thickness_mm {
                            blank_thickness_mm / thickness_mm
                        } else {
                            1.0
                        };
                        let wt = geom_props.weight_kg * wt_ratio;
                        let src = if let Some(rec) = StandardsCatalog::find_head_eha(dn) {
                            WeightSource::StandardTable {
                                standard: format!("{} EHA{dn} (曲面内高 {:.0}mm)", rec.full_standard(), rec.inner_depth_hi),
                            }
                        } else {
                            WeightSource::GeometricFallback
                        };
                        (BomCategory::Head, false, wt, src, None, None)
                    }
                    MainComponentKind::EquipmentFlange {
                        inner_diameter_mm,
                        pn_mpa,
                        bolt_count,
                        height_mm,
                        ..
                    } => {
                        let dn = inner_diameter_mm.round().max(0.0) as u32;
                        let pn_bar = (pn_mpa * 10.0).round().max(0.0) as u32;
                        let (src, n_bolts, base_bolt_len) = if let Some(vf) =
                            StandardsCatalog::find_vessel_flange(
                                VesselFlangeType::LongWeldNeck,
                                pn_bar,
                                dn,
                            )
                            .or_else(|| {
                                StandardsCatalog::find_vessel_flange(
                                    VesselFlangeType::TypeBFlatWeld,
                                    pn_bar,
                                    dn,
                                )
                            })
                            .or_else(|| {
                                StandardsCatalog::find_vessel_flange(
                                    VesselFlangeType::TypeAFlatWeld,
                                    pn_bar,
                                    dn,
                                )
                            }) {
                            (
                                WeightSource::StandardTable {
                                    standard: format!("{} {}", vf.full_standard(), vf.spec_key),
                                },
                                vf.bolt_count,
                                vf.thickness_c * 2.4,
                            )
                        } else {
                            (
                                WeightSource::GeometricFallback,
                                *bolt_count,
                                height_mm * 1.6,
                            )
                        };
                        total_bolts = total_bolts.saturating_add(n_bolts);
                        let ext = extend_bolts.then(|| {
                            compute_extended_bolt_length(base_bolt_len, doc.lining.thickness_mm, 2)
                                .recommended_bolt_length_mm
                        });
                        (
                            BomCategory::VesselFlange,
                            true,
                            geom_props.weight_kg,
                            src,
                            Some(n_bolts),
                            ext,
                        )
                    }
                    MainComponentKind::Gasket { .. } => {
                        internal_node_ids.insert(mc.id);
                        (
                            BomCategory::Gasket,
                            true,
                            geom_props.weight_kg,
                            WeightSource::GeometricFallback,
                            None,
                            None,
                        )
                    }
                    MainComponentKind::Tubesheet { hole_count, .. } => {
                        total_tubesheet_holes = total_tubesheet_holes.saturating_add(*hole_count);
                        (
                            BomCategory::Tubesheet,
                            false,
                            geom_props.weight_kg,
                            WeightSource::GeometricFallback,
                            None,
                            None,
                        )
                    }
                };

                let clad = doc.get_clad(mc.id);
                let (mc_material, mc_group, mc_spec, mc_remarks) = if clad.is_active() {
                    let clad_wt = clad.clad_weight_kg(geom_props.inner_area_m2);
                    let spec_str = if let MainComponentKind::EllipticalHead {
                        inner_diameter_mm,
                        thickness_mm,
                        min_formed_thickness_mm,
                        straight_flange_mm,
                        ..
                    } = &mc.kind
                    {
                        clad.head_spec_description(
                            *inner_diameter_mm,
                            *thickness_mm,
                            *min_formed_thickness_mm,
                            *straight_flange_mm,
                        )
                    } else {
                        format!(
                            "{} [{}+{} δc={:.0}]",
                            mc.kind.spec_description(),
                            clad.clad_material,
                            mc.material,
                            clad.clad_thickness_mm
                        )
                    };
                    (
                        clad.combined_material(&mat_cls.normalized_grade),
                        MaterialGroup::CladPlate {
                            base_grade: mat_cls.normalized_grade.clone(),
                            clad_grade: clad.clad_material.clone(),
                            clad_thickness_mm: clad.clad_thickness_mm,
                        },
                        spec_str,
                        format!("S.S={clad_wt:.3}"),
                    )
                } else {
                    (
                        mat_cls.normalized_grade.clone(),
                        mat_cls.group.clone(),
                        mc.kind.spec_description(),
                        String::new(),
                    )
                };
                let main_item_idx = items.len();
                items.push(BomItem {
                    node_id: mc.id,
                    name: mc.name.clone(),
                    category,
                    material: mc_material,
                    material_group: mc_group,
                    spec: mc_spec,
                    cutting_size: main_component_cutting_size(&mc.kind, geom_props.unfold_length_mm),
                    quantity: 1,
                    spare_quantity: 0,
                    unit_weight_kg: unit_wt,
                    total_weight_kg: unit_wt,
                    weight_source: wt_src,
                    outer_area_m2: geom_props.outer_area_m2,
                    inner_area_m2: geom_props.inner_area_m2,
                    internal_volume_m3: geom_props.internal_volume_m3,
                    process_route: main_component_process_route(&mc.kind).to_string(),
                    nozzle_group: None,
                    is_standard_purchased: is_std,
                    bolt_count: bolts,
                    extended_bolt_length_mm: ext_bolt_len,
                    remarks: mc_remarks,
                });

                // 塔器裙座配地脚螺栓时，独立列出地脚螺栓标准件与螺栓座结构件 BOM 行
                if let MainComponentKind::Skirt {
                    bottom_diameter_mm,
                    thickness_mm,
                    base_ring_od_mm,
                    base_ring_thickness_mm,
                    anchor_bolt_count,
                    anchor_bolt_size,
                    anchor_bolt_circle_mm,
                    chair_spec,
                    ..
                } = &mc.kind
                    && *anchor_bolt_count > 0
                {
                    let size_lbl = if anchor_bolt_size.trim().is_empty() {
                        "M36"
                    } else {
                        anchor_bolt_size.trim()
                    };
                    let bolt_d_mm: f64 = size_lbl
                        .chars()
                        .skip_while(|c| !c.is_ascii_digit())
                        .take_while(|c| c.is_ascii_digit() || *c == '.')
                        .collect::<String>()
                        .parse::<f64>()
                        .unwrap_or(36.0)
                        .clamp(16.0, 72.0);
                    let bolt_len_m = (bolt_d_mm * 20.0).max(800.0) / 1000.0;
                    let unit_bolt_wt =
                        std::f64::consts::PI * (bolt_d_mm / 2000.0).powi(2) * bolt_len_m * 7850.0 * 1.15;
                    let tot_bolt_wt = unit_bolt_wt * f64::from(*anchor_bolt_count);
                    total_bolts = total_bolts.saturating_add(*anchor_bolt_count);
                    items.push(BomItem {
                        node_id: mc.id,
                        name: format!("{} 地脚螺栓", mc.name),
                        category: BomCategory::SupportAndRing,
                        material: "Q235B".to_string(),
                        material_group: MaterialGroup::CarbonSteel,
                        spec: format!(
                            "{anchor_bolt_count}-{size_lbl} BCD={anchor_bolt_circle_mm:.0}"
                        ),
                        cutting_size: format!("{size_lbl}×{:.0} (配双螺母垫圈)", bolt_len_m * 1000.0),
                        quantity: *anchor_bolt_count,
                        spare_quantity: 0,
                        unit_weight_kg: unit_bolt_wt,
                        total_weight_kg: tot_bolt_wt,
                        weight_source: WeightSource::Estimated {
                            basis: "按估算重量：L=max(20d,800)，根径与拉应力按 NB/T 47041-2014 式(91)(92)，标准未给单重表".to_string(),
                        },
                        outer_area_m2: 0.0,
                        inner_area_m2: 0.0,
                        internal_volume_m3: 0.0,
                        process_route: "外购标准件→现场预埋".to_string(),
                        nozzle_group: None,
                        is_standard_purchased: true,
                        bolt_count: Some(*anchor_bolt_count),
                        extended_bolt_length_mm: None,
                                remarks: String::new(),
                    });

                    // 螺栓座（圈座 / 加筋座）独立 BOM 明细行。
                    // 筋板与盖板的派生尺寸、钢材量取自 pv-kernel 的 skirt_chair_steel——3D 内核就是按它
                    // 把钢材计入裙座实体总重的；这里按内核的实际计入量从母裙座行扣减再单列，杜绝双计或漏计。
                    // 垫板 3D 未建模（SkirtChairSpec 只有厚度），其重量是 BOM 独有的增量，在备注中注明。
                    let chair_kind = chair_spec.chair_type.trim();
                    let skirt_od = bottom_diameter_mm + 2.0 * thickness_mm;
                    if !chair_kind.is_empty()
                        && let Some(chair) = pv_model::skirt_chair_steel(
                            *bottom_diameter_mm,
                            skirt_od,
                            *base_ring_od_mm,
                            *base_ring_thickness_mm,
                            *anchor_bolt_count,
                            *anchor_bolt_circle_mm,
                            chair_spec,
                        )
                        && chair.total_volume_m3() > 0.0
                    {
                        // 与 3D 内核同一密度（裙座实体重 ÷ 实体体积）；内核未给出体积时退回材料分类密度
                        let kernel_rho = if geom_props.solid_volume_m3 > 1.0e-9 {
                            geom_props.weight_kg / geom_props.solid_volume_m3
                        } else {
                            mat_cls.weld_metal_density_kg_m3
                        };
                        let rib_h = chair.rib_height_mm;
                        let rib_t = chair.rib_thickness_mm;
                        let cap_t = chair.cap_thickness_mm;
                        let pad_t = chair_spec.pad_thickness_mm.clamp(8.0, 50.0);
                        // 垫板边长按地脚螺栓直径估算，不是 NB/T 47041 的查表尺寸
                        // TODO(溯源): 待录入标准螺栓座尺寸表后以查表值替换
                        let pad_w = (bolt_d_mm * 2.4).max(75.0);
                        let pad_volume_m3 = f64::from(chair.bolt_count) * pad_w * pad_w * pad_t / 1.0e9;
                        let chair_steel_wt = chair.total_volume_m3() * kernel_rho;
                        let pad_wt = pad_volume_m3 * kernel_rho;
                        let chair_total_wt = chair_steel_wt + pad_wt;
                        if let Some(skirt_row) = items.get_mut(main_item_idx) {
                            let deduct = chair_steel_wt.min(skirt_row.total_weight_kg);
                            skirt_row.total_weight_kg = (skirt_row.total_weight_kg - deduct).max(0.0);
                            skirt_row.unit_weight_kg = skirt_row.total_weight_kg;
                        }
                        let chair_qty = if chair_kind == "圈座" { 1 } else { *anchor_bolt_count };
                        let unit_chair_wt = chair_total_wt / f64::from(chair_qty.max(1));
                        let remarks = format!(
                            "筋板盖板 {chair_steel_wt:.1}kg 与 3D 内核同源；含垫板估算 {pad_wt:.1}kg（{pad_w:.0}×{pad_w:.0}×δ{pad_t:.0}，3D 未建垫板，非查表尺寸）"
                        );
                        items.push(BomItem {
                            node_id: mc.id,
                            name: format!("{} 螺栓座({chair_kind})", mc.name),
                            category: BomCategory::SupportAndRing,
                            material: mat_cls.normalized_grade.clone(),
                            material_group: mat_cls.group.clone(),
                            spec: format!(
                                "NB/T 47041 {chair_kind} {anchor_bolt_count}孔 A={rib_h:.0}"
                            ),
                            cutting_size: format!(
                                "筋板δ{rib_t:.0}×H{rib_h:.0} 盖板δ{cap_t:.0} 垫板δ{pad_t:.0}{}",
                                if chair_spec.has_thermal_slot { " 顶带隔热槽" } else { "" }
                            ),
                            quantity: chair_qty,
                            spare_quantity: 0,
                            unit_weight_kg: unit_chair_wt,
                            total_weight_kg: chair_total_wt,
                            weight_source: WeightSource::Estimated {
                                basis: "按图几何计算：筋板盖板与 3D 内核同源、垫板按 2.4d 估算，NB/T 47041-2014 未规定螺栓座尺寸表".to_string(),
                            },
                            outer_area_m2: 0.0,
                            inner_area_m2: 0.0,
                            internal_volume_m3: 0.0,
                            process_route: "下料→组焊→基础环校平".to_string(),
                            nozzle_group: None,
                            is_standard_purchased: false,
                            bolt_count: None,
                            extended_bolt_length_mm: None,
                                remarks,
                        });
                    }
                }

                let parent_dn = mc.kind.end_diameter_mm().round().max(0.0) as u32;
                for att in &mc.attachments {
                    let att_props = scene.props_by_id.get(&att.id).copied().unwrap_or_default();
                    let att_cls = match parse_material(&att.material, None) {
                        Ok(c) => c,
                        Err(e) => {
                            warnings.push(format!(
                                "附属件「{}」{e}，暂按碳钢归类提示人工复核",
                                att.name
                            ));
                            crate::material::MaterialClassification {
                                normalized_grade: att.material.clone(),
                                group: MaterialGroup::CarbonSteel,
                                weld_metal_density_kg_m3: att.density_kg_m3.max(7850.0),
                            }
                        }
                    };

                    match &att.kind {
                        AttachmentKind::Nozzle {
                            dn_mm,
                            projection_mm,
                            wall_thickness_mm,
                            pn_mpa,
                            is_manhole,
                            flange_spec,
                            ..
                        } => {
                            let grp_tag = Some(att.name.clone());
                            if *pn_mpa <= 0.0 && !flange_spec.is_class_series() {
                                // 无焊法兰套管/裙座检查孔/排气孔：不查管法兰标准件，不计螺栓
                                items.push(BomItem {
                                    node_id: att.id,
                                    name: att.name.clone(),
                                    category: BomCategory::NozzlePipe,
                                    material: att_cls.normalized_grade,
                                    material_group: att_cls.group,
                                    spec: att.kind.spec_description(),
                                    cutting_size: format!(
                                        "DN{dn_mm:.0} 壁厚{wall_thickness_mm:.1} L={projection_mm:.0} (无焊法兰套管)"
                                    ),
                                    quantity: 1,
                                    spare_quantity: 0,
                                    unit_weight_kg: att_props.weight_kg,
                                    total_weight_kg: att_props.weight_kg,
                                    weight_source: WeightSource::GeometricFallback,
                                    outer_area_m2: att_props.outer_area_m2,
                                    inner_area_m2: att_props.inner_area_m2,
                                    internal_volume_m3: att_props.internal_volume_m3,
                                    process_route: "切管→坡口→组焊".to_string(),
                                    nozzle_group: grp_tag,
                                    is_standard_purchased: false,
                                    bolt_count: None,
                                    extended_bolt_length_mm: None,
                                remarks: String::new(),
                                });
                            } else {
                                let flg_std = if flange_spec.standard.contains("20623A") {
                                    FlangeStandard::Hgt20623A_2009
                                } else if flange_spec.standard.contains("20623B") {
                                    FlangeStandard::Hgt20623B_2009
                                } else if flange_spec.standard.contains("20615")
                                    || flange_spec.standard.contains("9124.2")
                                    || (flange_spec.standard.contains("3406") && flange_spec.is_class_series())
                                {
                                    FlangeStandard::Hgt20615_2009
                                } else {
                                    FlangeStandard::Hgt20592_2009
                                };
                                let flg_type = match flange_spec.flange_type.trim().to_ascii_uppercase().as_str() {
                                    "SO" => FlangeType::SlipOn,
                                    "PL" => FlangeType::PlateWeld,
                                    "BL" => FlangeType::Blind,
                                    "IF" => FlangeType::Integral,
                                    "SW" => FlangeType::SocketWeld,
                                    "TH" => FlangeType::Threaded,
                                    "LFSE" => FlangeType::LooseRingWelded,
                                    "PJ/SE" => FlangeType::LooseRingFlat,
                                    "LWN" => FlangeType::LongWeldNeck,
                                    _ => FlangeType::WeldNeck,
                                };
                                let query_p = if flange_spec.is_class_series() {
                                    f64::from(flange_spec.class_rating.unwrap_or(150))
                                } else {
                                    (pn_mpa * 10.0).round()
                                };
                                let p_disp = flange_spec.pressure_display(*pn_mpa);
                                // 配对 90° 弯头重预先核算：pv-kernel 已将弯头弧段计入 att_props.weight_kg，
                                // 拆分独立弯头 BOM 行前须从基重中扣减，避免管口净重双计。
                                let elbow_meta = if flange_spec.has_elbow {
                                    let is_sr = flange_spec.elbow_radius_kind.eq_ignore_ascii_case("SR");
                                    let elbow_code = if is_sr { "90°E(S)" } else { "90°E(L)" };
                                    let elbow_desc = if is_sr { "90°短半径弯头" } else { "90°长半径弯头" };
                                    let orient_note = if flange_spec.elbow_orient_deg.abs() > 0.5 {
                                        format!(" U={:.0}°", flange_spec.elbow_orient_deg)
                                    } else {
                                        String::new()
                                    };
                                    // 弯曲半径取 pv-standards 单一真源（GB/T 12459 标准表），与 3D 内核、
                                    // 管口弹窗共用，保证扣减量与几何实际计入量一致，杜绝双计/漏计。
                                    let elbow_r_mm = pv_standards::elbow_bend_radius_mm(
                                        *dn_mm,
                                        &flange_spec.elbow_radius_kind,
                                    );
                                    let elbow_arc_m =
                                        std::f64::consts::FRAC_PI_2 * (elbow_r_mm / 1000.0);
                                    let wt = (std::f64::consts::PI
                                        * ((*dn_mm + *wall_thickness_mm) / 1000.0)
                                        * (*wall_thickness_mm / 1000.0)
                                        * elbow_arc_m
                                        * att_cls.weld_metal_density_kg_m3)
                                        .max(0.5);
                                    Some((elbow_code, elbow_desc, orient_note, wt))
                                } else {
                                    None
                                };
                                let elbow_wt_deduct = elbow_meta.as_ref().map_or(0.0, |(_, _, _, w)| *w);
                                let base_nozzle_wt = (att_props.weight_kg - elbow_wt_deduct).max(0.0);

                                let flg_spec_line = format!(
                                    "DN{dn_mm:.0} {p_disp} {} {}",
                                    flange_spec.flange_type, flange_spec.facing
                                );
                                let (flange_wt, src, n_bolts, ext_len) = if let Some(frec) =
                                    StandardsCatalog::find_flange(flg_std, flg_type, query_p, *dn_mm)
                                        .or_else(|| StandardsCatalog::find_flange_20592_wn((pn_mpa * 10.0).round(), *dn_mm))
                                {
                                    let n_b = frec.bolt_count;
                                    total_bolts = total_bolts.saturating_add(n_b);
                                    let ext = extend_bolts.then(|| {
                                        compute_extended_bolt_length(
                                            frec.flange_thickness * 2.8,
                                            doc.lining.thickness_mm,
                                            2,
                                        )
                                        .recommended_bolt_length_mm
                                    });
                                    if let Some(m) = frec.mass_kg {
                                        (
                                            m,
                                            WeightSource::StandardTable {
                                                standard: format!(
                                                    "{} {} {} {} DN{:.0}",
                                                    flange_spec.full_standard_citation(),
                                                    flange_spec.flange_type,
                                                    frec.pressure_str,
                                                    flange_spec.facing,
                                                    frec.dn_mm
                                                ),
                                            },
                                            Some(n_b),
                                            ext,
                                        )
                                    } else {
                                        (
                                            base_nozzle_wt,
                                            WeightSource::GeometricFallback,
                                            Some(n_b),
                                            ext,
                                        )
                                    }
                                } else {
                                    (
                                        base_nozzle_wt,
                                        WeightSource::GeometricFallback,
                                        None,
                                        None,
                                    )
                                };

                                // 法兰独立锻件材料分类（高惠 PV 风格：接管与法兰支持独立分材）
                                let flg_mat_raw = flange_spec.effective_flange_material(&att.material);
                                let flg_cls = if flg_mat_raw == att.material {
                                    att_cls.clone()
                                } else {
                                    parse_material(flg_mat_raw, None).unwrap_or_else(|_| {
                                        crate::material::MaterialClassification {
                                            normalized_grade: flg_mat_raw.to_string(),
                                            group: att_cls.group.clone(),
                                            weld_metal_density_kg_m3: att_cls.weld_metal_density_kg_m3,
                                        }
                                    })
                                };
                                let mut pipe_cut_extra = String::new();
                                if flange_spec.internal_projection_mm > 1.0 {
                                    pipe_cut_extra.push_str(&format!(" +内伸L2={:.0}", flange_spec.internal_projection_mm));
                                }
                                if flange_spec.eccentricity_mm.abs() > 1.0 {
                                    pipe_cut_extra.push_str(&format!(" 偏心E={:.0}", flange_spec.eccentricity_mm));
                                }
                                if !flange_spec.reinforce_type.trim().is_empty() {
                                    pipe_cut_extra.push_str(&format!(" 补强:{}", flange_spec.reinforce_type.trim()));
                                }
                                if (flange_spec.tilt_angle_deg - 90.0).abs() > 0.5 {
                                    pipe_cut_extra.push_str(&format!(" α={:.0}°", flange_spec.tilt_angle_deg));
                                }
                                if *is_manhole && !flange_spec.manhole_open_dir.trim().is_empty() {
                                    pipe_cut_extra.push_str(&format!(" ({})", flange_spec.manhole_open_dir.trim()));
                                }

                                // 若官标查到法兰重且小于扣除弯头后的接管+法兰基重，则分别拆分接管与外购法兰
                                if matches!(src, WeightSource::StandardTable { .. })
                                    && base_nozzle_wt > flange_wt
                                {
                                    let pipe_wt = (base_nozzle_wt - flange_wt).max(0.0);
                                    items.push(BomItem {
                                        node_id: att.id,
                                        name: format!("{} 接管", att.name),
                                        category: BomCategory::NozzlePipe,
                                        material: att_cls.normalized_grade.clone(),
                                        material_group: att_cls.group.clone(),
                                        spec: att.kind.spec_description(),
                                        cutting_size: format!("Φ{dn_mm:.0}×{wall_thickness_mm:.1} L={projection_mm:.0}{pipe_cut_extra}"),
                                        quantity: 1,
                                        spare_quantity: 0,
                                        unit_weight_kg: pipe_wt,
                                        total_weight_kg: pipe_wt,
                                        weight_source: WeightSource::GeometricFallback,
                                        outer_area_m2: att_props.outer_area_m2,
                                        inner_area_m2: att_props.inner_area_m2,
                                        internal_volume_m3: att_props.internal_volume_m3,
                                        process_route: "切管→坡口→组焊".to_string(),
                                        nozzle_group: grp_tag.clone(),
                                        is_standard_purchased: false,
                                        bolt_count: None,
                                        extended_bolt_length_mm: None,
                                remarks: String::new(),
                                    });
                                    items.push(BomItem {
                                        node_id: att.id,
                                        name: format!("{} 管法兰", att.name),
                                        category: BomCategory::StandardFlange,
                                        material: flg_cls.normalized_grade.clone(),
                                        material_group: flg_cls.group.clone(),
                                        spec: flg_spec_line.clone(),
                                        cutting_size: format!("{flg_spec_line} 外购标准件"),
                                        quantity: 1,
                                        spare_quantity: 0,
                                        unit_weight_kg: flange_wt,
                                        total_weight_kg: flange_wt,
                                        weight_source: src,
                                        outer_area_m2: 0.0,
                                        inner_area_m2: 0.0,
                                        internal_volume_m3: 0.0,
                                        process_route: "外购入库→复验".to_string(),
                                        nozzle_group: grp_tag.clone(),
                                        is_standard_purchased: true,
                                        bolt_count: n_bolts,
                                        extended_bolt_length_mm: ext_len,
                                        remarks: String::new(),
                                    });
                                } else {
                                    items.push(BomItem {
                                        node_id: att.id,
                                        name: att.name.clone(),
                                        category: BomCategory::StandardFlange,
                                        material: flg_cls.normalized_grade.clone(),
                                        material_group: flg_cls.group.clone(),
                                        spec: att.kind.spec_description(),
                                        cutting_size: format!("{flg_spec_line} L={projection_mm:.0}{pipe_cut_extra}"),
                                        quantity: 1,
                                        spare_quantity: 0,
                                        unit_weight_kg: flange_wt,
                                        total_weight_kg: flange_wt,
                                        weight_source: src,
                                        outer_area_m2: att_props.outer_area_m2,
                                        inner_area_m2: att_props.inner_area_m2,
                                        internal_volume_m3: att_props.internal_volume_m3,
                                        process_route: "外购法兰+切管组焊".to_string(),
                                        nozzle_group: grp_tag.clone(),
                                        is_standard_purchased: true,
                                        bolt_count: n_bolts,
                                        extended_bolt_length_mm: ext_len,
                                        remarks: String::new(),
                                    });
                                }
                                // 管口配对密封垫片与双头螺柱/螺母成套明细行（严格区分 PN 欧标体系与 Class 美标体系）
                                let is_class_series = flange_spec.is_class_series();
                                let gasket_std_str = if is_class_series {
                                    "HG/T 20633-2009 《钢制管法兰用缠绕式垫片》"
                                } else {
                                    "HG/T 20610-2009 《钢制管法兰用缠绕式垫片(PN系列)》"
                                };
                                let fastener_std_code = if is_class_series {
                                    "HG/T 20634-2009"
                                } else {
                                    "HG/T 20613-2009"
                                };
                                let fastener_std_str = if is_class_series {
                                    "HG/T 20634-2009 《钢制管法兰用紧固件》"
                                } else {
                                    "HG/T 20613-2009 《钢制管法兰用紧固件(PN系列)》"
                                };
                                let gasket_wt = ((*dn_mm / 100.0) * 0.18).clamp(0.05, 4.5);
                                let gasket_mat = if doc.meta.material_preset.gasket.trim().is_empty() {
                                    "304缠绕垫".to_string()
                                } else {
                                    doc.meta.material_preset.gasket.trim().to_string()
                                };
                                items.push(BomItem {
                                    node_id: att.id,
                                    name: format!("{} 垫片", att.name),
                                    category: BomCategory::Gasket,
                                    material: gasket_mat,
                                    material_group: MaterialGroup::NonWeldable,
                                    spec: format!("DN{dn_mm:.0} {p_disp} {}", flange_spec.facing),
                                    cutting_size: format!("DN{dn_mm:.0}-{p_disp} 外购标准件"),
                                    quantity: 1,
                                    spare_quantity: 0,
                                    unit_weight_kg: gasket_wt,
                                    total_weight_kg: gasket_wt,
                                    weight_source: WeightSource::Estimated {
                                        basis: format!("{gasket_std_str}（标准规定结构型式，未给单重，按 DN 经验公式估算）"),
                                    },
                                    outer_area_m2: 0.0,
                                    inner_area_m2: 0.0,
                                    internal_volume_m3: 0.0,
                                    process_route: "外购入库→复验".to_string(),
                                    nozzle_group: grp_tag.clone(),
                                    is_standard_purchased: true,
                                    bolt_count: None,
                                    extended_bolt_length_mm: None,
                                    remarks: String::new(),
                                });
                                if let Some(nb) = n_bolts && nb > 0 {
                                    let stud_mat = if doc.meta.material_preset.fastener_bolt.trim().is_empty() {
                                        "35CrMoA".to_string()
                                    } else {
                                        doc.meta.material_preset.fastener_bolt.trim().to_string()
                                    };
                                    let stud_unit_wt = ((*dn_mm / 150.0) * 0.45).clamp(0.15, 3.2);
                                    items.push(BomItem {
                                        node_id: att.id,
                                        name: format!("{} 螺柱/螺母", att.name),
                                        category: BomCategory::StandardFlange,
                                        material: stud_mat,
                                        material_group: MaterialGroup::CarbonSteel,
                                        spec: format!("DN{dn_mm:.0} {p_disp} 全螺纹螺柱配双螺母 ×{nb}"),
                                        cutting_size: ext_len.map_or_else(
                                            || format!("{fastener_std_code} 成套紧固件 ×{nb}"),
                                            |l| format!("内衬加长 L={l:.0}mm ×{nb}"),
                                        ),
                                        quantity: nb,
                                        spare_quantity: 0,
                                        unit_weight_kg: stud_unit_wt,
                                        total_weight_kg: stud_unit_wt * f64::from(nb),
                                        weight_source: WeightSource::Estimated {
                                            basis: format!("{fastener_std_str}（成套标准，未给单重，按 DN 经验公式估算）"),
                                        },
                                        outer_area_m2: 0.0,
                                        inner_area_m2: 0.0,
                                        internal_volume_m3: 0.0,
                                        process_route: "外购入库→复验".to_string(),
                                        nozzle_group: grp_tag.clone(),
                                        is_standard_purchased: true,
                                        bolt_count: None,
                                        extended_bolt_length_mm: ext_len,
                                        remarks: String::new(),
                                    });
                                }
                                // 配对盲板法兰盖 (BL) 独立 BOM 行
                                if flange_spec.has_blind_flange {
                                    let bl_rec = StandardsCatalog::find_flange(
                                        flg_std,
                                        FlangeType::Blind,
                                        query_p,
                                        *dn_mm,
                                    );
                                    let bl_wt = bl_rec.and_then(|r| r.mass_kg).unwrap_or((flange_wt * 0.95).max(1.0));
                                    items.push(BomItem {
                                        node_id: att.id,
                                        name: format!("{} 法兰盖(BL)", att.name),
                                        category: BomCategory::StandardFlange,
                                        material: flg_cls.normalized_grade.clone(),
                                        material_group: flg_cls.group.clone(),
                                        spec: format!("DN{dn_mm:.0} {p_disp} BL {}", flange_spec.facing),
                                        cutting_size: format!("{} BL 外购标准件", flange_spec.short_standard_label()),
                                        quantity: 1,
                                        spare_quantity: 0,
                                        unit_weight_kg: bl_wt,
                                        total_weight_kg: bl_wt,
                                        weight_source: if bl_rec.is_some() {
                                            WeightSource::StandardTable {
                                                standard: format!("{} BL DN{dn_mm:.0}", flange_spec.full_standard_citation()),
                                            }
                                        } else {
                                            WeightSource::GeometricFallback
                                        },
                                        outer_area_m2: 0.0,
                                        inner_area_m2: 0.0,
                                        internal_volume_m3: 0.0,
                                        process_route: "外购入库→复验".to_string(),
                                        nozzle_group: grp_tag.clone(),
                                        is_standard_purchased: true,
                                        bolt_count: None,
                                        extended_bolt_length_mm: None,
                                remarks: String::new(),
                                    });
                                }
                                // 配对 90° 弯头 (GB/T 12459-2017，区分 LR=1.5D 长半径 / SR=1.0D 短半径) 独立 BOM 行
                                if let Some((elbow_code, elbow_desc, orient_note, elbow_wt)) = elbow_meta {
                                    items.push(BomItem {
                                        node_id: att.id,
                                        name: format!("{} 90°弯头", att.name),
                                        category: BomCategory::NozzlePipe,
                                        material: att_cls.normalized_grade.clone(),
                                        material_group: att_cls.group.clone(),
                                        spec: format!("{elbow_code} DN{dn_mm:.0}×{wall_thickness_mm:.1} GB/T 12459-2017{orient_note}"),
                                        cutting_size: format!("GB/T 12459-2017 {elbow_desc} DN{dn_mm:.0}{orient_note}"),
                                        quantity: 1,
                                        spare_quantity: 0,
                                        unit_weight_kg: elbow_wt,
                                        total_weight_kg: elbow_wt,
                                        weight_source: WeightSource::GeometricFallback,
                                        outer_area_m2: 0.0,
                                        inner_area_m2: 0.0,
                                        internal_volume_m3: 0.0,
                                        process_route: "外购入库→坡口→组焊".to_string(),
                                        nozzle_group: grp_tag,
                                        is_standard_purchased: true,
                                        bolt_count: None,
                                        extended_bolt_length_mm: None,
                                remarks: String::new(),
                                    });
                                }
                            }
                        }
                        AttachmentKind::Saddle {
                            wrap_angle_deg,
                            center_height_mm,
                            width_mm,
                            spec,
                            ..
                        } => {
                            let angle = wrap_angle_deg.round().max(0.0) as u32;
                            let req_type = if spec.saddle_type.trim().is_empty() {
                                "BI"
                            } else {
                                spec.saddle_type.trim()
                            };
                            let (wt, src) = if !saddle_use_solid_weight_override
                                && let Some(srec) = StandardsCatalog::find_saddle(req_type, angle, parent_dn)
                                    .or_else(|| StandardsCatalog::find_saddle("BI", angle, parent_dn))
                                    .or_else(|| StandardsCatalog::find_saddle("A", angle, parent_dn))
                                    .or_else(|| StandardsCatalog::find_saddle("BII", angle, parent_dn))
                            {
                                (
                                    srec.weight_kg,
                                    WeightSource::StandardTable {
                                        standard: format!("{} {}", srec.full_standard(), srec.model_key),
                                    },
                                )
                            } else {
                                (att_props.weight_kg, WeightSource::GeometricFallback)
                            };
                            let end_lbl = if spec.is_sliding { "S滑动端" } else { "F固定端" };
                            let pad_note = if spec.repad_material.trim().is_empty() {
                                String::new()
                            } else {
                                format!(" 垫板:{}", spec.repad_material.trim())
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::Saddle,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!(
                                    "{req_type}型({end_lbl}) 宽{width_mm:.0} H={center_height_mm:.0} {wrap_angle_deg:.0}°{pad_note}"
                                ),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: wt,
                                total_weight_kg: wt,
                                weight_source: src,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "下料→组焊→消应力".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: if spec.is_transport_saddle {
                                    "运输鞍座(临时)".to_string()
                                } else {
                                    String::new()
                                },
                            });
                        }
                        AttachmentKind::TubeBundle {
                            tube_od_mm,
                            tube_wall_thickness_mm,
                            length_mm,
                            baffle_count,
                            ..
                        } => {
                            internal_node_ids.insert(att.id);
                            let wt = pv_model::effective_tube_wall_thickness_mm(
                                *tube_od_mm,
                                *tube_wall_thickness_mm,
                            );
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::TubeBundle,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!(
                                    "Φ{tube_od_mm:.0}×{wt:.1} L={length_mm:.0} ({baffle_count}折流板)"
                                ),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::GeometricFallback,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: att_props.inner_area_m2,
                                internal_volume_m3: att_props.internal_volume_m3,
                                process_route: "切管→穿管→胀焊→试压 (GB/T 151-2014)".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::SupportLug { count, .. } => {
                            let (wt, src) = if let Some(rec) = EAR_LUG_SUPPORT_STANDARDS
                                .iter()
                                .find(|r| att.name.contains(r.model_code))
                                .or_else(|| StandardsCatalog::find_ear_lug_support(40.0))
                            {
                                (
                                    rec.unit_weight_kg * f64::from(*count),
                                    WeightSource::StandardTable {
                                        standard: format!("{} {} ×{count}", rec.full_standard(), rec.model_code),
                                    },
                                )
                            } else {
                                (att_props.weight_kg, WeightSource::GeometricFallback)
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("耳座组件 ×{count}"),
                                quantity: *count,
                                spare_quantity: 0,
                                unit_weight_kg: wt / f64::from((*count).max(1)),
                                total_weight_kg: wt,
                                weight_source: src,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "下料→组焊→涂装".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::SupportLeg {
                            leg_type,
                            count,
                            section_size_mm,
                            leg_height_mm,
                            ..
                        } => {
                            let grp = match leg_type {
                                LegType::TypeA => "A",
                                LegType::TypeC => "C",
                            };
                            let (wt, src) = if let Some(rec) = StandardsCatalog::find_leg_support(grp, *section_size_mm) {
                                (
                                    rec.unit_weight_kg * f64::from(*count),
                                    WeightSource::StandardTable {
                                        standard: format!("{} {} ({})", rec.full_standard(), rec.model_code, rec.section_spec),
                                    },
                                )
                            } else {
                                (att_props.weight_kg, WeightSource::GeometricFallback)
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("型材{section_size_mm:.0} L={leg_height_mm:.0}"),
                                quantity: *count,
                                spare_quantity: 0,
                                unit_weight_kg: wt / f64::from((*count).max(1)),
                                total_weight_kg: wt,
                                weight_source: src,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "型材下料→组焊→涂装".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::LiftingLug {
                            lug_kind,
                            count,
                            rated_load_ton,
                            projection_mm,
                            ..
                        } => {
                            let code = match lug_kind {
                                LiftingLugKind::PlateSide => "SP",
                                LiftingLugKind::TrunnionShaft => "AX",
                                LiftingLugKind::TopPlate => "TP",
                                LiftingLugKind::TailLug => "TL",
                            };
                            let (wt, src) = if let Some(rec) = StandardsCatalog::find_lifting_lug(code, *rated_load_ton) {
                                (
                                    rec.unit_weight_kg * f64::from(*count),
                                    WeightSource::StandardTable {
                                        standard: format!("{} {}-{:.0}t", rec.full_standard(), rec.lug_code, rec.rated_load_ton),
                                    },
                                )
                            } else {
                                (att_props.weight_kg, WeightSource::GeometricFallback)
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("{code}-{rated_load_ton:.0}t 外伸{projection_mm:.0}"),
                                quantity: *count,
                                spare_quantity: 0,
                                unit_weight_kg: wt / f64::from((*count).max(1)),
                                total_weight_kg: wt,
                                weight_source: src,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "下料→机加孔→组焊".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::SightGlass { glass_kind, dn_mm, pn_mpa, .. } => {
                            let is_oblong = *glass_kind == SightGlassKind::Oblong;
                            let dn = dn_mm.round().max(50.0) as u32;
                            let pn_bar = (pn_mpa * 10.0).round().max(6.0) as u32;
                            let (wt, src, n_bolts) = if let Some(rec) = StandardsCatalog::find_sight_glass(is_oblong, dn, pn_bar) {
                                total_bolts = total_bolts.saturating_add(rec.bolt_count);
                                (
                                    rec.unit_weight_kg,
                                    WeightSource::StandardTable {
                                        standard: format!("{} DN{} PN{}", rec.full_standard(), rec.dn_mm, rec.pn_bar),
                                    },
                                    Some(rec.bolt_count),
                                )
                            } else {
                                (att_props.weight_kg, WeightSource::GeometricFallback, None)
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::StandardFlange,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("DN{dn_mm:.0} PN{pn_mpa:.1} 外购成套"),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: wt,
                                total_weight_kg: wt,
                                weight_source: src,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "外购入库→复验".to_string(),
                                nozzle_group: Some(att.name.clone()),
                                is_standard_purchased: true,
                                bolt_count: n_bolts,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::TowerInternal {
                            internal_kind,
                            diameter_mm,
                            layer_count,
                            ..
                        } => {
                            internal_node_ids.insert(att.id);
                            tower_internal_ids.insert(att.id);
                            let src = if *internal_kind == TowerInternalKind::MeshDemister {
                                if let Some(rec) = StandardsCatalog::find_demister("SP") {
                                    WeightSource::StandardTable {
                                        standard: format!("{} {}型", rec.full_standard(), rec.mesh_type),
                                    }
                                } else {
                                    WeightSource::GeometricFallback
                                }
                            } else {
                                WeightSource::GeometricFallback
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("Φ{diameter_mm:.0} ×{layer_count}层"),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: src,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "预制/外购→塔内安装".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: *internal_kind == TowerInternalKind::MeshDemister,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::Platform {
                            width_mm,
                            sweep_angle_deg,
                            ..
                        } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("格栅宽{width_mm:.0} 包角{sweep_angle_deg:.0}°"),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: "HG/T 21543-2018 《化工设备梯子、平台设计规范》".to_string(),
                                },
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "型材下料→组焊→镀锌/涂装".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::Ladder {
                            start_elevation_mm,
                            end_elevation_mm,
                            width_mm,
                            is_spiral,
                            ..
                        } => {
                            let span = (end_elevation_mm - start_elevation_mm).abs();
                            let std_text = if *is_spiral {
                                "GB 4053.2-2009 《固定式钢梯及平台安全要求 第2部分：钢斜梯》 / HG/T 21543-2018 盘梯"
                            } else {
                                "GB 4053.1-2009 《固定式钢梯及平台安全要求 第1部分：钢直梯》"
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("梯宽{width_mm:.0} 梯高{span:.0}"),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: std_text.to_string(),
                                },
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "型材下料→组焊→镀锌/涂装".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::SphereColumns { .. }
                        | AttachmentKind::StiffeningRing { .. }
                        | AttachmentKind::PreWeldClip { .. } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: att.kind.spec_description(),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::GeometricFallback,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "下料→组焊→涂装".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::NameplateAndGround {
                            insulation_thickness_mm,
                            has_ground_lug,
                            ..
                        } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!(
                                    "210×140 支架高{:.0}{}",
                                    insulation_thickness_mm + 45.0,
                                    if *has_ground_lug { "+M10接地极" } else { "" }
                                ),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: "TSG 21-2016 《固定式压力容器安全技术监察规程》 铭牌与静电接地".to_string(),
                                },
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "标牌刻制→支架组焊".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: true,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::LevelGauge {
                            dn_mm,
                            center_distance_mm,
                            pn_mpa,
                            is_magnetic,
                            ..
                        } => {
                            let n_bolts = 8_u32;
                            total_bolts = total_bolts.saturating_add(n_bolts);
                            let pn_bar = (pn_mpa * 10.0).round().max(10.0) as u32;
                            let (wt, wt_src) = if let Some(rec) = StandardsCatalog::find_level_gauge(
                                *is_magnetic,
                                pn_bar,
                                *center_distance_mm,
                            ) {
                                let title = if *is_magnetic { "磁性浮子液位计" } else { "玻璃板液位计" };
                                (
                                    rec.assembly_weight_kg,
                                    WeightSource::StandardTable {
                                        standard: format!("{} 《{title}》 C={:.0}mm", rec.standard, rec.center_distance_mm),
                                    },
                                )
                            } else {
                                warnings.push(format!(
                                    "液位计「{}」（PN{pn_mpa:.1} MPa）超出内置标准表压力上限（PN40），BOM 暂按 3D 几何估算重，请人工核定外购单重",
                                    att.name
                                ));
                                let fallback_std = if *is_magnetic {
                                    "HG/T 21584-2016 《磁性浮子液位计》"
                                } else {
                                    "HG/T 21588-2016 《玻璃板液位计》"
                                };
                                (
                                    att_props.weight_kg,
                                    WeightSource::Estimated {
                                        basis: format!("{fallback_std}（超标准表范围，按3D几何估算重）"),
                                    },
                                )
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::StandardFlange,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("DN{dn_mm:.0} L={center_distance_mm:.0} PN{pn_mpa:.1} 外购成套"),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: wt,
                                total_weight_kg: wt,
                                weight_source: wt_src,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "外购成套→配对短管组焊".to_string(),
                                nozzle_group: Some(att.name.clone()),
                                is_standard_purchased: true,
                                bolt_count: Some(n_bolts),
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::Handhole {
                            dn_mm,
                            pn_mpa,
                            is_quick_open,
                            ..
                        } => {
                            let n_bolts = if *dn_mm >= 250.0 { 12 } else { 8 };
                            total_bolts = total_bolts.saturating_add(n_bolts);
                            let dn_u = dn_mm.round().max(100.0) as u32;
                            let (wt, wt_src) = if let Some(rec) = StandardsCatalog::find_manhole_handhole(true, dn_u, *pn_mpa) {
                                (
                                    rec.mass_kg,
                                    WeightSource::StandardTable {
                                        standard: format!("{} 《{}》 DN{}", rec.standard, rec.kind_label, rec.dn_mm),
                                    },
                                )
                            } else {
                                let fallback_std = if *is_quick_open {
                                    "HG/T 21531-2014 《垂直吊盖带颈平焊法兰手孔》"
                                } else {
                                    "HG/T 21528-2014 《板式平焊法兰手孔》"
                                };
                                (
                                    att_props.weight_kg,
                                    WeightSource::Estimated {
                                        basis: format!("{fallback_std}（超标准表范围，按3D几何估算重）"),
                                    },
                                )
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::StandardFlange,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("DN{dn_mm:.0} PN{pn_mpa:.1} 外购成套"),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: wt,
                                total_weight_kg: wt,
                                weight_source: wt_src,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: att_props.inner_area_m2,
                                internal_volume_m3: att_props.internal_volume_m3,
                                process_route: "外购成套→开孔组焊".to_string(),
                                nozzle_group: Some(att.name.clone()),
                                is_standard_purchased: true,
                                bolt_count: Some(n_bolts),
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::InsulationSupportRing {
                            ring_count,
                            ring_width_mm,
                            ring_thickness_mm,
                            ..
                        } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("扁钢 {ring_width_mm:.0}×{ring_thickness_mm:.0} ×{ring_count}圈"),
                                quantity: *ring_count,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg / f64::from((*ring_count).max(1)),
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: "HG/T 20583-2020 《钢制化工容器结构设计规范》 保温支承圈".to_string(),
                                },
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "下料→煨圆→间断角焊".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::HelicalStrake {
                            starts,
                            width_mm,
                            thickness_mm,
                            ..
                        } => {
                            let n = (*starts).max(1);
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!(
                                    "螺旋破风板 {width_mm:.0}×{thickness_mm:.0} L={:.0} ×{n}条",
                                    att_props.unfold_length_mm
                                ),
                                quantity: n,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg / f64::from(n),
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: "NB/T 47041-2014 《塔式容器》 螺旋破风板".to_string(),
                                },
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "数控下料→螺旋煨弯→双面角焊".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::InternalBaffleOrPipe {
                            baffle_kind,
                            size_mm,
                            thickness_mm,
                            ..
                        } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("{} {size_mm:.0}×{thickness_mm:.0}", baffle_kind.label()),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: "HG/T 20583-2020 《钢制化工容器结构设计规范》 内部防冲/导流件".to_string(),
                                },
                                outer_area_m2: 0.0,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "下料→成形→壳内组焊".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::BracketSupport {
                            count,
                            support_height_mm,
                            base_width_mm,
                            ..
                        } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("支承式支座 H={support_height_mm:.0} 宽{base_width_mm:.0} ×{count}"),
                                quantity: *count,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg / f64::from((*count).max(1)),
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: "NB/T 47065.4-2018 《容器支座 第4部分：支承式支座》".to_string(),
                                },
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "下料→组焊→涂装".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::SafetyReliefDevice {
                            device_kind,
                            dn_mm,
                            set_pressure_mpa,
                            ..
                        } => {
                            let n_bolts = if *dn_mm >= 100.0 { 8_u32 } else { 4_u32 };
                            total_bolts = total_bolts.saturating_add(n_bolts);
                            let dn_u = dn_mm.round().max(25.0) as u32;
                            let pn_bar = (set_pressure_mpa * 10.0).ceil().max(16.0) as u32;
                            let (wt, wt_src) = match device_kind {
                                SafetyReliefKind::SafetyValve => {
                                    if let Some(sv) = StandardsCatalog::find_safety_valve(dn_u, pn_bar) {
                                        (
                                            sv.unit_weight_kg,
                                            WeightSource::StandardTable {
                                                standard: format!("{} 《弹簧直接载荷式安全阀》 DN{}×{}", sv.standard, sv.inlet_dn_mm, sv.outlet_dn_mm),
                                            },
                                        )
                                    } else {
                                        warnings.push(format!(
                                            "安全阀「{}」（Pset={set_pressure_mpa:.2} MPa）超出内置标准表上限（PN40），BOM 暂按 3D 几何估算重，请人工核定",
                                            att.name
                                        ));
                                        (
                                            att_props.weight_kg,
                                            WeightSource::Estimated {
                                                basis: "GB/T 12243-2021 《弹簧直接载荷式安全阀》（超标准表范围，按3D几何估算重）".to_string(),
                                            },
                                        )
                                    }
                                }
                                SafetyReliefKind::RuptureDisc => {
                                    if let Some(rd) = StandardsCatalog::find_rupture_disc(dn_u, pn_bar) {
                                        (
                                            rd.assembly_weight_kg,
                                            WeightSource::StandardTable {
                                                standard: format!("{} 《爆破片安全装置 第1部分：基本要求》 DN{}", rd.standard, rd.dn_mm),
                                            },
                                        )
                                    } else {
                                        warnings.push(format!(
                                            "爆破片「{}」（Pset={set_pressure_mpa:.2} MPa）超出内置标准表上限（PN40），BOM 暂按 3D 几何估算重，请人工核定",
                                            att.name
                                        ));
                                        (
                                            att_props.weight_kg,
                                            WeightSource::Estimated {
                                                basis: "GB/T 567.1-2012 《爆破片安全装置 第1部分：基本要求》（超标准表范围，按3D几何估算重）".to_string(),
                                            },
                                        )
                                    }
                                }
                                SafetyReliefKind::ValveAndDisc => {
                                    let sv_wt = StandardsCatalog::find_safety_valve(dn_u, pn_bar).map(|r| r.unit_weight_kg);
                                    let rd_wt = StandardsCatalog::find_rupture_disc(dn_u, pn_bar).map(|r| r.assembly_weight_kg);
                                    match (sv_wt, rd_wt) {
                                        (Some(a), Some(b)) => (
                                            a + b,
                                            WeightSource::StandardTable {
                                                standard: "GB/T 12243-2021 《弹簧直接载荷式安全阀》 + GB/T 567.1-2012 《爆破片安全装置》".to_string(),
                                            },
                                        ),
                                        _ => {
                                            warnings.push(format!(
                                                "泄放串联总成「{}」（Pset={set_pressure_mpa:.2} MPa）超出内置标准表上限（PN40），BOM 暂按 3D 几何估算重，请人工核定",
                                                att.name
                                            ));
                                            (
                                                att_props.weight_kg,
                                                WeightSource::Estimated {
                                                    basis: "GB/T 12243-2021 + GB/T 567.1-2012（超标准表范围，按3D几何估算重）".to_string(),
                                                },
                                            )
                                        }
                                    }
                                }
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::StandardFlange,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("{} DN{dn_mm:.0} Pset={set_pressure_mpa:.2}MPa 外购成套", device_kind.label()),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: wt,
                                total_weight_kg: wt,
                                weight_source: wt_src,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "外购校验→定压铅封→安装".to_string(),
                                nozzle_group: Some(att.name.clone()),
                                is_standard_purchased: true,
                                bolt_count: Some(n_bolts),
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::ExternalJacketOrCoil {
                            jacket_kind,
                            jacket_length_mm,
                            gap_or_pipe_dn_mm,
                            wall_thickness_mm,
                            ..
                        } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::MainPlate,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("{} L={jacket_length_mm:.0} 规格{gap_or_pipe_dn_mm:.0}×{wall_thickness_mm:.0}", jacket_kind.label()),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: "NB/T 47003.1-2022 《常压容器》 / HG/T 20583-2020 夹套与半管".to_string(),
                                },
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "下料→卷圆/煨弯→全焊→夹套试压".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::AgitatorAssembly {
                            shaft_diameter_mm,
                            shaft_length_mm,
                            impeller_diameter_mm,
                            motor_power_kw,
                            ..
                        } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("{motor_power_kw:.1}kW 轴Φ{shaft_diameter_mm:.0}×L{shaft_length_mm:.0} 桨Φ{impeller_diameter_mm:.0}"),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: "HG/T 20569-2013 《机械搅拌设备》".to_string(),
                                },
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "外购成套→静平衡→安装试车".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: true,
                                bolt_count: Some(12),
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                            total_bolts = total_bolts.saturating_add(12);
                        }
                        AttachmentKind::BreatherAndArrestor {
                            dn_mm,
                            has_flame_arrestor,
                            ..
                        } => {
                            let n_bolts = 8_u32;
                            total_bolts = total_bolts.saturating_add(n_bolts);
                            let dn_u = dn_mm.round().max(50.0) as u32;
                            let kind_key = if *has_flame_arrestor { "COMBINED" } else { "BREATHER" };
                            let (wt, wt_src) = if let Some(rec) = StandardsCatalog::find_breather_arrestor(kind_key, dn_u) {
                                (
                                    rec.unit_weight_kg,
                                    WeightSource::StandardTable {
                                        standard: format!("{} DN{}", rec.standard, rec.dn_mm),
                                    },
                                )
                            } else {
                                (
                                    att_props.weight_kg,
                                    WeightSource::Estimated {
                                        basis: "GB/T 13347-2010 / SY/T 0511.1-2010（超标准表范围，按3D几何估算重）".to_string(),
                                    },
                                )
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::StandardFlange,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!(
                                    "DN{dn_mm:.0} {} 外购成套",
                                    if *has_flame_arrestor { "呼吸阀+阻火器" } else { "呼吸阀" }
                                ),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: wt,
                                total_weight_kg: wt,
                                weight_source: wt_src,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "外购入库→复验→顶口安装".to_string(),
                                nozzle_group: Some(att.name.clone()),
                                is_standard_purchased: true,
                                bolt_count: Some(n_bolts),
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::CathodicAnode {
                            count,
                            anode_length_mm,
                            unit_weight_kg,
                            ..
                        } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("阳极块 L={anode_length_mm:.0} ({unit_weight_kg:.1}kg/块)"),
                                quantity: *count,
                                spare_quantity: 0,
                                unit_weight_kg: *unit_weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: "GB/T 4948-2002 《铝-锌-铟系合金牺牲阳极》".to_string(),
                                },
                                outer_area_m2: 0.0,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "外购阳极→壳内支架焊接".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: true,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                        AttachmentKind::DrainAndVentSet {
                            dn_mm,
                            pn_mpa,
                            has_siphon_or_elbow,
                            ..
                        } => {
                            let n_bolts = 4_u32;
                            total_bolts = total_bolts.saturating_add(n_bolts);
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::NozzlePipe,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!(
                                    "DN{dn_mm:.0} PN{pn_mpa:.1}{}",
                                    if *has_siphon_or_elbow { " 含90°弯管" } else { "" }
                                ),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: "HG/T 20583-2020 《钢制化工容器结构设计规范》 排净/放空组件".to_string(),
                                },
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: att_props.inner_area_m2,
                                internal_volume_m3: att_props.internal_volume_m3,
                                process_route: "切管/弯头组对→坡口→D类焊".to_string(),
                                nozzle_group: Some(att.name.clone()),
                                is_standard_purchased: false,
                                bolt_count: Some(n_bolts),
                                extended_bolt_length_mm: None,
                                remarks: String::new(),
                            });
                        }
                    }
                }
            }
        }

        // 为全部主构件与附属件 BOM 行贯通「执行标准」：优先体现用户自定义标准，未命中标准原表时补齐构件默认执行标准
        for item in &mut items {
            let custom_std = doc
                .meta
                .extra_params
                .get(&format!("__std.{}", item.node_id))
                .map(|s| s.trim())
                .filter(|s| !s.is_empty());
            if let Some(custom) = custom_std {
                match &mut item.weight_source {
                    WeightSource::StandardTable { standard } => {
                        if !standard.contains(custom) {
                            *standard = format!("{custom} | {standard}");
                        }
                    }
                    WeightSource::GeometricFallback => {
                        item.weight_source = WeightSource::Estimated {
                            basis: format!("{custom} (3D解析重)"),
                        };
                    }
                    WeightSource::Estimated { basis } => {
                        if !basis.contains(custom) {
                            *basis = format!("{custom} | {basis}");
                        }
                    }
                }
            } else if matches!(item.weight_source, WeightSource::GeometricFallback) {
                let eff = doc.effective_standard(item.node_id);
                if !eff.is_empty() {
                    item.weight_source = WeightSource::Estimated {
                        basis: format!("{eff} (3D解析重)"),
                    };
                }
            }
        }

        // 项目设置：塔内件不计入 BOM 重量与报价（甲供/另行采购），从明细中剔除并如实提示
        if !doc.meta.bom_include_tower_internals && !tower_internal_ids.is_empty() {
            let (excluded, kept): (Vec<BomItem>, Vec<BomItem>) = items
                .into_iter()
                .partition(|it| tower_internal_ids.contains(&it.node_id));
            items = kept;
            if !excluded.is_empty() {
                let excluded_kg: f64 = excluded.iter().map(|it| it.total_weight_kg).sum();
                let names: Vec<&str> = excluded.iter().map(|it| it.name.as_str()).collect();
                warnings.push(format!(
                    "按项目设置，塔内件 {} 项（{}，合计 {excluded_kg:.1} kg）不计入 BOM 重量与报价；其支承圈焊缝仍计入焊材，3D 三态重量不受影响",
                    excluded.len(),
                    names.join("、")
                ));
            }
        }

        let mut total_net_weight_kg = 0.0;
        let mut carbon_steel_weight_kg = 0.0;
        let mut stainless_steel_weight_kg = 0.0;
        let mut clad_plate_weight_kg = 0.0;
        let mut standard_parts_weight_kg = 0.0;
        let mut carbon_outer_area_m2 = 0.0;
        let mut stainless_surface_area_m2 = 0.0;
        let mut total_lining_inner_area_m2 = 0.0;
        let mut total_paint_outer_area_m2 = 0.0;
        let mut total_heat_transfer_area_m2 = 0.0;
        let mut total_internal_volume_m3 = 0.0;

        for item in &items {
            let is_temp_transport = item.remarks.contains("运输鞍座(临时)");
            if !is_temp_transport {
                total_net_weight_kg += item.total_weight_kg;
            }
            if item.category == BomCategory::TubeBundle {
                total_heat_transfer_area_m2 += item.outer_area_m2;
            } else if !internal_node_ids.contains(&item.node_id) {
                total_lining_inner_area_m2 += item.inner_area_m2;
                total_paint_outer_area_m2 += item.outer_area_m2;
            }
            total_internal_volume_m3 += item.internal_volume_m3;
            if !is_temp_transport {
                if item.is_standard_purchased {
                    standard_parts_weight_kg += item.total_weight_kg;
                } else {
                    match item.material_group {
                        MaterialGroup::CarbonSteel => carbon_steel_weight_kg += item.total_weight_kg,
                        MaterialGroup::StainlessSteel => {
                            stainless_steel_weight_kg += item.total_weight_kg;
                        }
                        MaterialGroup::CladPlate { .. } => {
                            clad_plate_weight_kg += item.total_weight_kg;
                        }
                        MaterialGroup::NonWeldable => {}
                    }
                }
            }

            if item.category != BomCategory::TubeBundle
                && !internal_node_ids.contains(&item.node_id)
            {
                match item.material_group {
                    MaterialGroup::CarbonSteel | MaterialGroup::CladPlate { .. } => {
                        carbon_outer_area_m2 += item.outer_area_m2;
                    }
                    MaterialGroup::StainlessSteel => {
                        stainless_surface_area_m2 += item.outer_area_m2 + item.inner_area_m2;
                    }
                    MaterialGroup::NonWeldable => {}
                }
            }
        }

        Ok(BomSummary {
            items,
            total_net_weight_kg,
            carbon_steel_weight_kg,
            stainless_steel_weight_kg,
            clad_plate_weight_kg,
            standard_parts_weight_kg,
            carbon_outer_area_m2,
            stainless_surface_area_m2,
            total_lining_inner_area_m2,
            total_paint_outer_area_m2,
            total_heat_transfer_area_m2,
            total_internal_volume_m3,
            total_tubesheet_holes,
            total_bolts,
            warnings,
            enterprise_header: Some(doc.enterprise_profile()),
        })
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

/// 根据主构件几何类型与展开长计算工艺下料尺寸文本（对齐高惠手册第 14/23 页）
fn main_component_cutting_size(kind: &MainComponentKind, unfold_len_mm: f64) -> String {
    match kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
        } => {
            let unfold = if unfold_len_mm > 1.0 {
                unfold_len_mm
            } else {
                std::f64::consts::PI * (inner_diameter_mm + thickness_mm)
            };
            format!("{unfold:.0}×{length_mm:.0}×{thickness_mm:.0}")
        }
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm,
            blank_thickness_mm,
            straight_flange_mm,
            ..
        } => {
            let dm = inner_diameter_mm + thickness_mm;
            let d0 = if unfold_len_mm > 1.0 {
                unfold_len_mm
            } else {
                (1.38 * dm * dm + 4.0 * dm * straight_flange_mm).sqrt()
            };
            format!("Φ{d0:.0}×{blank_thickness_mm:.0}")
        }
        MainComponentKind::Cone {
            d1_mm,
            d2_mm,
            thickness_mm,
            length_mm,
        } => {
            let slant = ((0.5 * (d2_mm - d1_mm)).powi(2) + length_mm * length_mm).sqrt();
            let avg_unfold = std::f64::consts::PI * (0.5 * (d1_mm + d2_mm) + thickness_mm);
            format!("扇形近似 均展{avg_unfold:.0}×斜长{slant:.0}×{thickness_mm:.0}")
        }
        MainComponentKind::SphericalDishedHead {
            head_kind,
            inner_diameter_mm,
            thickness_mm,
            ..
        } => {
            let d0 = if unfold_len_mm > 1.0 {
                unfold_len_mm
            } else {
                let factor = match head_kind {
                    SphericalHeadKind::Hemispherical => std::f64::consts::SQRT_2,
                    SphericalHeadKind::Torispherical => 1.22,
                    SphericalHeadKind::SphericalCap => 1.15,
                };
                inner_diameter_mm * factor
            };
            format!("Φ{d0:.0}×{thickness_mm:.0}")
        }
        MainComponentKind::FlatCover {
            outer_diameter_mm,
            thickness_mm,
        } => format!("Φ{outer_diameter_mm:.0}×{thickness_mm:.0}"),
        MainComponentKind::Tubesheet {
            outer_diameter_mm,
            thickness_mm,
            ..
        } => format!("Φ{outer_diameter_mm:.0}×{thickness_mm:.0} (管板坯料)"),
        MainComponentKind::Skirt {
            top_diameter_mm,
            bottom_diameter_mm,
            thickness_mm,
            height_mm,
            base_ring_od_mm,
            base_ring_thickness_mm,
            chair_spec,
            ..
        } => {
            let slant = ((0.5 * (bottom_diameter_mm - top_diameter_mm)).powi(2)
                + height_mm * height_mm)
                .sqrt();
            let avg_u = std::f64::consts::PI
                * (0.5 * (top_diameter_mm + bottom_diameter_mm) + thickness_mm);
            let slot_tag = if chair_spec.has_thermal_slot { " 带隔热槽" } else { "" };
            if *base_ring_od_mm > 0.0 && *base_ring_thickness_mm > 0.0 {
                let chair_lbl = chair_spec.chair_type.trim();
                let chair_note = if chair_lbl.is_empty() {
                    String::new()
                } else {
                    format!(" ({chair_lbl})")
                };
                format!(
                    "{avg_u:.0}×{slant:.0}×{thickness_mm:.0} + 基础环Φ{base_ring_od_mm:.0}×{base_ring_thickness_mm:.0}{chair_note}{slot_tag}"
                )
            } else {
                format!("{avg_u:.0}×{slant:.0}×{thickness_mm:.0}{slot_tag}")
            }
        }
        MainComponentKind::SphereShell {
            inner_diameter_mm,
            thickness_mm,
            petal_bands,
        } => format!("瓜瓣{petal_bands}带 Φ{inner_diameter_mm:.0}×{thickness_mm:.0}"),
        MainComponentKind::TankBottom {
            diameter_mm,
            plate_thickness_mm,
            annular_ring_thickness_mm,
            ..
        } => format!("Φ{diameter_mm:.0} 中幅{plate_thickness_mm:.0}/边缘{annular_ring_thickness_mm:.0}"),
        MainComponentKind::TankRoof {
            diameter_mm,
            thickness_mm,
            ..
        } => format!("Φ{diameter_mm:.0}×{thickness_mm:.0} (排板下料)"),
        MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            height_mm,
            ..
        } => format!("Φ{outer_diameter_mm:.0}/Φ{inner_diameter_mm:.0}×{height_mm:.0}"),
        MainComponentKind::Gasket {
            inner_diameter_mm,
            outer_diameter_mm,
            thickness_mm,
        } => format!("Φ{outer_diameter_mm:.0}/Φ{inner_diameter_mm:.0}×{thickness_mm:.1}"),
        MainComponentKind::ExpansionJoint {
            inner_diameter_mm,
            length_mm,
            wave_count,
            ..
        } => format!("DN{inner_diameter_mm:.0} {wave_count}波 L={length_mm:.0}"),
    }
}

/// 根据主构件类型生成制造工艺路线简码
const fn main_component_process_route(kind: &MainComponentKind) -> &'static str {
    match kind {
        MainComponentKind::Cylinder { .. } | MainComponentKind::Skirt { .. } => {
            "下料→卷圆→纵缝焊→校圆"
        }
        MainComponentKind::Cone { .. } => "展开下料→卷锥→纵缝焊→校圆",
        MainComponentKind::EllipticalHead { .. }
        | MainComponentKind::SphericalDishedHead { .. } => "下料→压制成形→坡口→检验",
        MainComponentKind::SphereShell { .. } => "瓜瓣下料→压制→坡口→预组装",
        MainComponentKind::FlatCover { .. } => "下料→机加工→坡口",
        MainComponentKind::Tubesheet { .. } => "锻坯/下料→车削→数控钻孔",
        MainComponentKind::TankBottom { .. } | MainComponentKind::TankRoof { .. } => {
            "排板下料→坡口→现场组焊"
        }
        MainComponentKind::EquipmentFlange { .. } => "锻件外购→复验→组焊",
        MainComponentKind::Gasket { .. } | MainComponentKind::ExpansionJoint { .. } => {
            "外购入库→复验"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_kernel::evaluate_document;
    use pv_model::presets::preset_3e_128_kettle_exchanger;

    /// 项目开关「塔内件不计入重量与报价」：关闭后明细剔除、净重减少，并给出提示；默认计入
    #[test]
    fn tower_internals_can_be_excluded_from_bom_weight() -> Result<(), FabQuoteError> {
        let mut doc = preset_3e_128_kettle_exchanger();
        assert!(doc.meta.bom_include_tower_internals, "默认应计入");
        let id = doc.alloc_id();
        let host = doc
            .assemblies
            .iter_mut()
            .flat_map(|a| a.main_chain.iter_mut())
            .find(|m| matches!(m.kind, MainComponentKind::Cylinder { .. }))
            .ok_or_else(|| FabQuoteError::InvalidParameter("夹具前提：需要筒体".to_string()))?;
        host.attachments.push(pv_model::Attachment {
            id,
            name: "塔盘组T".to_string(),
            material: "S30408".to_string(),
            density_kg_m3: 7930.0,
            kind: AttachmentKind::TowerInternal {
                internal_kind: TowerInternalKind::SieveTray,
                axial_start_mm: 200.0,
                layer_count: 3,
                tray_spacing_mm: 450.0,
                layer_thickness_mm: 20.0,
                diameter_mm: 900.0,
                tray_start_no: 1,
                tray_no_step: 1,
            },
            visual: pv_model::PartVisual::default(),
            mfg: Default::default(),
        });
        let scene = evaluate_document(&doc);
        let with = BomBuilder::build(&doc, &scene, false)?;
        assert!(with.items.iter().any(|it| it.node_id == id));

        doc.meta.bom_include_tower_internals = false;
        let without = BomBuilder::build(&doc, &scene, false)?;
        assert!(without.items.iter().all(|it| it.node_id != id));
        assert!(without.total_net_weight_kg < with.total_net_weight_kg);
        assert!(without.warnings.iter().any(|w| w.contains("塔盘组T") && w.contains("不计入")));
        Ok(())
    }

    #[test]
    fn bom_includes_cutting_size_nozzle_group_and_lining_paint_volume_totals() {
        let doc = preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);
        let res = BomBuilder::build(&doc, &scene, false);
        assert!(res.is_ok());
        if let Ok(bom) = res {
            assert!(!bom.items.is_empty());
            assert!(bom.total_lining_inner_area_m2 > 0.0);
            assert!(bom.total_paint_outer_area_m2 > 0.0);
            assert!(bom.total_heat_transfer_area_m2 > 50.0);
            // 壳体油漆面积不应被换热管束的数百平米换热面积淹没
            assert!(bom.total_paint_outer_area_m2 < bom.total_heat_transfer_area_m2);
            assert!(bom.total_internal_volume_m3 > 0.0);
            assert!(bom.items.iter().all(|it| !it.cutting_size.is_empty() && !it.process_route.is_empty()));
            assert!(bom.items.iter().any(|it| it.nozzle_group.is_some()));
            assert!(!bom.material_procurement_summary().is_empty());
            assert!(!bom.nozzle_group_summary().is_empty());
            let detail_csv = bom.to_gaohui_detail_csv(&doc.meta.equipment_tag, &doc.meta.equipment_name);
            assert!(detail_csv.contains("一、主体承压构件"));
            assert!(detail_csv.contains("二、工艺管口及人孔组件"));
            let mat_csv = bom.to_gaohui_material_summary_csv(&doc.meta.equipment_tag);
            assert!(mat_csv.contains("材料采购汇总表"));
        }
    }

    #[test]
    fn bom_includes_skirt_anchor_bolts_and_base_ring_cutting_size() {
        let doc = pv_model::presets::preset_y101_spray_tower();
        let scene = evaluate_document(&doc);
        let res = BomBuilder::build(&doc, &scene, false);
        assert!(res.is_ok());
        if let Ok(bom) = res {
            let anchor_item = bom.items.iter().find(|it| it.name.contains("地脚螺栓"));
            assert!(anchor_item.is_some(), "Y-101 BOM 应包含裙座地脚螺栓标准件行");
            if let Some(item) = anchor_item {
                assert_eq!(item.quantity, 24);
                assert!(item.is_standard_purchased);
                assert!(item.total_weight_kg > 200.0);
            }
            let skirt_item = bom.items.iter().find(|it| it.name.contains("裙座") && !it.name.contains("地脚螺栓") && !it.name.contains("螺栓座"));
            assert!(
                skirt_item.is_some_and(|it| it.cutting_size.contains("基础环")),
                "裙座下料尺寸应标注基础环规格"
            );
            // 校验裙座行 / 螺栓座行与 3D 内核的拆分关系：裙座行恰好扣除内核计入的筋板盖板重，
            // 螺栓座行 = 筋板盖板重 + 垫板估算重（垫板 3D 未建模，是 BOM 独有的增量）
            if let Some(skirt_mc) = doc
                .assemblies
                .iter()
                .flat_map(|a| &a.main_chain)
                .find(|m| matches!(m.kind, MainComponentKind::Skirt { .. }))
                && let MainComponentKind::Skirt {
                    bottom_diameter_mm,
                    thickness_mm,
                    base_ring_od_mm,
                    base_ring_thickness_mm,
                    anchor_bolt_count,
                    anchor_bolt_circle_mm,
                    chair_spec,
                    ..
                } = &skirt_mc.kind
                && let Some(props) = scene.props_by_id.get(&skirt_mc.id)
            {
                let steel_volume_m3 = pv_model::skirt_chair_steel(
                    *bottom_diameter_mm,
                    *bottom_diameter_mm + 2.0 * *thickness_mm,
                    *base_ring_od_mm,
                    *base_ring_thickness_mm,
                    *anchor_bolt_count,
                    *anchor_bolt_circle_mm,
                    chair_spec,
                )
                .map_or(0.0, |c| c.total_volume_m3());
                let mut own_rows = bom
                    .items
                    .iter()
                    .filter(|it| it.node_id == skirt_mc.id && !it.name.contains("地脚螺栓"));
                let skirt_row = own_rows.find(|it| !it.name.contains("螺栓座"));
                let chair_row = own_rows.find(|it| it.name.contains("螺栓座"));
                assert_skirt_chair_split("Y-101 预设", props.weight_kg, props.solid_volume_m3, steel_volume_m3, skirt_row, chair_row);
            }
            assert!(bom.total_bolts >= 24);
        }
    }

    /// 校验裙座行 / 螺栓座行与 3D 内核的拆分关系：
    /// 裙座行 = 3D 裙座实体重 − 内核计入的筋板盖板重；螺栓座行 = 筋板盖板重 + 垫板估算重。
    fn assert_skirt_chair_split(
        case: &str,
        geom_wt: f64,
        geom_vol: f64,
        steel_vol: f64,
        skirt_row: Option<&BomItem>,
        chair_row: Option<&BomItem>,
    ) {
        let mut problems = Vec::new();
        let steel_wt = steel_vol * geom_wt / geom_vol;
        match skirt_row {
            None => problems.push("缺少裙座主行".to_string()),
            Some(row) if steel_vol > 0.0 => {
                if (row.total_weight_kg - (geom_wt - steel_wt)).abs() >= 1.0e-6 {
                    problems.push(format!(
                        "裙座行 {} 应恰好扣除内核计入的筋板盖板重，期望 {}",
                        row.total_weight_kg,
                        geom_wt - steel_wt
                    ));
                }
            }
            Some(row) => {
                if (row.total_weight_kg - geom_wt).abs() >= 1.0e-6 {
                    problems.push(format!("裙座行 {} 应等于 3D 实体重 {geom_wt}", row.total_weight_kg));
                }
            }
        }
        match chair_row {
            None if steel_vol > 0.0 => problems.push("内核计入筋板盖板却没有螺栓座行".to_string()),
            Some(row) if steel_vol <= 0.0 => problems.push(format!(
                "内核未计入筋板盖板却拆出了螺栓座行（{} kg）",
                row.total_weight_kg
            )),
            Some(row) => {
                if row.total_weight_kg <= steel_wt {
                    problems.push(format!(
                        "螺栓座行 {} 应大于筋板盖板重 {steel_wt}（含垫板）",
                        row.total_weight_kg
                    ));
                }
                if !row.remarks.contains("垫板") {
                    problems.push(format!("螺栓座行备注应注明垫板为估算：{}", row.remarks));
                }
            }
            None => {}
        }
        assert!(problems.is_empty(), "{case}: {problems:?}");
    }

    #[test]
    fn bom_skirt_chair_split_follows_the_kernel_for_every_chair_type() {
        let mut checked = 0;
        for chair_type in ["圈座", "加筋座", "单环板"] {
            let mut doc = pv_model::presets::preset_y101_spray_tower();
            if let Some(skirt_mc) = doc
                .assemblies
                .iter_mut()
                .flat_map(|a| &mut a.main_chain)
                .find(|m| matches!(m.kind, MainComponentKind::Skirt { .. }))
                && let MainComponentKind::Skirt { chair_spec, .. } = &mut skirt_mc.kind
            {
                chair_spec.chair_type = chair_type.to_string();
            }
            let scene = evaluate_document(&doc);
            if let Some(skirt_mc) = doc
                .assemblies
                .iter()
                .flat_map(|a| &a.main_chain)
                .find(|m| matches!(m.kind, MainComponentKind::Skirt { .. }))
                && let MainComponentKind::Skirt {
                    bottom_diameter_mm,
                    thickness_mm,
                    base_ring_od_mm,
                    base_ring_thickness_mm,
                    anchor_bolt_count,
                    anchor_bolt_circle_mm,
                    chair_spec,
                    ..
                } = &skirt_mc.kind
                && let Some(props) = scene.props_by_id.get(&skirt_mc.id)
                && let Ok(bom) = BomBuilder::build(&doc, &scene, false)
            {
                checked += 1;
                let steel_volume_m3 = pv_model::skirt_chair_steel(
                    *bottom_diameter_mm,
                    *bottom_diameter_mm + 2.0 * *thickness_mm,
                    *base_ring_od_mm,
                    *base_ring_thickness_mm,
                    *anchor_bolt_count,
                    *anchor_bolt_circle_mm,
                    chair_spec,
                )
                .map_or(0.0, |c| c.total_volume_m3());
                let mut own_rows = bom
                    .items
                    .iter()
                    .filter(|it| it.node_id == skirt_mc.id && !it.name.contains("地脚螺栓"));
                let skirt_row = own_rows.find(|it| !it.name.contains("螺栓座"));
                let chair_row = own_rows.find(|it| it.name.contains("螺栓座"));
                assert_skirt_chair_split(
                    chair_type,
                    props.weight_kg,
                    props.solid_volume_m3,
                    steel_volume_m3,
                    skirt_row,
                    chair_row,
                );
                match chair_type {
                    "单环板" => assert!(chair_row.is_none(), "单环板座不拆螺栓座行"),
                    "圈座" => assert!(chair_row.is_some_and(|r| r.quantity == 1), "圈座按 1 圈计"),
                    _ => assert!(chair_row.is_some_and(|r| r.quantity > 1), "加筋座按座数计"),
                }
            }
        }
        assert_eq!(checked, 3, "三种螺栓座型式都必须走到拆分校验");
    }

    #[test]
    fn estimated_weight_source_is_labelled_honestly_in_exports() {
        // 四类“标准只规定结构、未给单重”的构件必须标 Estimated，且估算依据要写清楚；
        // 不得再冒充 StandardTable（标准无表可查）
        let doc = pv_model::presets::preset_y101_spray_tower();
        let scene = evaluate_document(&doc);
        if let Ok(bom) = BomBuilder::build(&doc, &scene, false) {
            for it in &bom.items {
                if it.name.contains("地脚螺栓")
                    || it.name.contains("螺栓座")
                    || it.name.contains("垫片")
                    || it.name.contains("螺柱")
                {
                    assert!(
                        matches!(&it.weight_source, WeightSource::Estimated { basis } if !basis.trim().is_empty()),
                        "{} 必须标注 Estimated 且估算依据非空，不得冒充标准表来源",
                        it.name
                    );
                    if let WeightSource::Estimated { basis } = &it.weight_source {
                        assert!(
                            basis.contains("估算") || basis.contains("未规定") || basis.contains("未给"),
                            "{} 的依据应说明是估算/标准未规定：{basis}",
                            it.name
                        );
                    }
                }
            }
            // CSV 与 HTML 导出要能看到依据原文
            let csv = bom.to_gaohui_detail_csv(&doc.meta.equipment_tag, &doc.meta.equipment_name);
            assert!(csv.contains("NB/T 47041-2014 未规定螺栓座尺寸表"));
            assert!(csv.contains("按估算重量：L=max(20d,800)"));
        }
    }

    #[test]
    fn bom_nozzle_with_elbow_does_not_double_count_weight() {
        let mut doc = pv_model::presets::preset_y101_spray_tower();
        let mut target_id = None;
        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                for att in &mut mc.attachments {
                    if let AttachmentKind::Nozzle {
                        pn_mpa,
                        flange_spec,
                        ..
                    } = &mut att.kind
                        && *pn_mpa > 0.0
                    {
                        flange_spec.has_elbow = true;
                        flange_spec.elbow_radius_kind = "LR".to_string();
                        target_id = Some(att.id);
                        break;
                    }
                }
                if target_id.is_some() {
                    break;
                }
            }
            if target_id.is_some() {
                break;
            }
        }
        let scene = evaluate_document(&doc);
        let res = BomBuilder::build(&doc, &scene, false);
        assert!(res.is_ok());
        if let (Ok(bom), Some(nid)) = (res, target_id) {
            let att_geom_wt = scene.props_by_id.get(&nid).map_or(0.0, |p| p.weight_kg);
            let bom_nozzle_sum: f64 = bom
                .items
                .iter()
                .filter(|it| {
                    it.node_id == nid && !it.name.contains("垫片") && !it.name.contains("螺柱")
                })
                .map(|it| it.total_weight_kg)
                .sum();
            assert!(
                bom.items.iter().any(|it| it.node_id == nid && it.name.contains("90°弯头")),
                "启用弯头的管口应生成独立 90°弯头 BOM 行"
            );
            assert!(
                bom.items.iter().any(|it| it.node_id == nid && it.name.contains("垫片")),
                "法兰管口应生成配对 HG/T 20633-2009 垫片 BOM 行"
            );
            assert!(
                (bom_nozzle_sum - att_geom_wt).abs() < 1e-6,
                "管口+法兰+弯头 BOM 重量存在双计：bom={bom_nozzle_sum}, geom={att_geom_wt}"
            );
        }
    }
}
