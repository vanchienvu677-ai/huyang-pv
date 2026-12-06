//! 采购汇总口径与合并键重构（第 2A 批第四节缺陷落地）
//!
//! # 三概念彻底拆分（修复“自定义非标外购件误显示为外购标准件”）
//!
//! 历史实现把三个独立概念压进一个 `is_standard_purchased` 布尔：
//! 1. **采购来源** [`ProcurementSource`]——这东西从哪来（厂内自制 / 外购标准件 /
//!    外购非标按图定制 / 临时工装）；
//! 2. **标准符合性** `StandardConformance`（已有，保留）——尺寸是否与官标一致；
//! 3. **报价归类**——第 1 列主材费 vs 第 2 列外购标准件费（沿用 `BomItem::is_standard_purchased`，
//!    仅作报价分流，不再供采购表展示）。
//!
//! # 合并键重构（按物料大类携带完整采购下单字段与显式计量单位）
//!
//! - 钢板：牌号 + 产品标准 + 厚度 + 供货状态/复合结构；
//! - 钢管：标准 + 材质 + OD×t（含累计净长 `Lnet`、采购余量、支数）；
//! - 法兰/锻件/垫片/紧固件：物料类别 + 标准 + 型式 + DN/PN + 密封面 + 材质 + 符合性；
//! - 非标外购件：保留逐项询价门禁（`requires_inquiry`），不并入标准件行；
//! - 临时工装/运输附件：独立来源类，不混入采购主单与整机净重。

use super::{BomCategory, BomItem, BomSummary};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 采购来源（厂内自制 / 外购标准件 / 外购非标按图定制 / 临时工装）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ProcurementSource {
    /// 厂内自制（领主材厂内加工）
    ShopMade,
    /// 外购标准件（标准符合性为完全按标时可按标准单价直采）
    PurchasedStandard,
    /// 外购非标按图定制（须逐项询价 / TBD 门禁，不并入标准件行）
    PurchasedCustomNonStandard,
    /// 临时工装 / 运输附件（如临时运输鞍座，交付前拆除，不进整机净重与采购主单）
    TemporaryTooling,
}

impl ProcurementSource {
    /// 中文采购属性展示名（采购汇总表专用，与报价归类脱钩）
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ShopMade => "厂内自制",
            Self::PurchasedStandard => "外购标准件",
            Self::PurchasedCustomNonStandard => "外购非标(按图定制)",
            Self::TemporaryTooling => "临时工装/运输附件",
        }
    }

    /// 从单条 BOM 行推导采购来源（三概念拆分唯一入口）
    ///
    /// 判定优先级：临时工装标记 > 外购布尔 × 标准符合性。
    /// 报价分流布尔 `is_standard_purchased` 只影响“外购 vs 自制”报价列，
    /// 不再决定“标准件 vs 非标件”展示口径。
    #[must_use]
    pub fn from_item(item: &BomItem) -> Self {
        if item.is_temporary_tooling() {
            return Self::TemporaryTooling;
        }
        if !item.is_standard_purchased {
            return Self::ShopMade;
        }
        if item.standard_status.is_non_standard() {
            Self::PurchasedCustomNonStandard
        } else {
            Self::PurchasedStandard
        }
    }
}

/// 采购计量单位（显式化，禁止无单位汇总）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum ProcurementUnit {
    /// 张（钢板/管板类板材）
    Sheet,
    /// 支（钢管/管件/型钢单件）
    Piece,
    /// 件（法兰/封头/垫片等单件）
    Unit,
    /// 套（鞍座/支座/成套附件）
    Set,
    /// kg（重量计量）
    Kilogram,
}

impl ProcurementUnit {
    /// 中文单位符号
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Self::Sheet => "张",
            Self::Piece => "支",
            Self::Unit => "件",
            Self::Set => "套",
            Self::Kilogram => "kg",
        }
    }
}

/// 采购物料大类（拆开历史混装：法兰与紧固件按类别自然分列、接管与补强圈同属管件类）
#[must_use]
pub const fn procurement_material_class(category: BomCategory) -> &'static str {
    match category {
        BomCategory::MainPlate => "钢板",
        BomCategory::Head => "封头(外购冲压件)",
        BomCategory::StandardFlange => "管法兰(外购标准件)",
        BomCategory::SightGlassStandard => "视镜(外购标准件)",
        BomCategory::VesselFlange => "设备法兰(锻件)",
        BomCategory::Gasket => "垫片",
        BomCategory::Tubesheet => "管板(锻件/板材)",
        BomCategory::TubeBundle => "换热管束",
        BomCategory::NozzlePipe => "接管(钢管)",
        BomCategory::Saddle => "鞍座(外购/组焊)",
        BomCategory::SupportAndRing => "支座与结构附件",
    }
}

/// 按物料大类推导计量单位
#[must_use]
pub const fn procurement_unit_for(category: BomCategory) -> ProcurementUnit {
    match category {
        BomCategory::MainPlate | BomCategory::Tubesheet => ProcurementUnit::Sheet,
        BomCategory::NozzlePipe | BomCategory::TubeBundle => ProcurementUnit::Piece,
        BomCategory::Head
        | BomCategory::StandardFlange
        | BomCategory::SightGlassStandard
        | BomCategory::VesselFlange
        | BomCategory::Gasket => ProcurementUnit::Unit,
        BomCategory::Saddle | BomCategory::SupportAndRing => ProcurementUnit::Set,
    }
}

/// 采购合并键载荷（完整采购下单字段；全字段严格相等才合并为一行）
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ProcurementMergeKey {
    /// 物料大类（采购类别）
    pub material_class: String,
    /// 材质牌号（如 `Q345R` / `S30408` / `35CrMoA`）
    pub material: String,
    /// 采购规格串（钢板为板幅×厚度，钢管为 ΦOD×t，法兰为 DN+PN+型式+密封面）
    pub spec: String,
    /// 标准/图号（含年号；自制件无标准时为空串，同类合并不受影响）
    pub standard: String,
    /// 标准完全符合（`true` 时可按标准件直采）
    pub standard_exact: bool,
}

impl ProcurementMergeKey {
    /// 从单条 BOM 行推导采购合并键（按物料大类携带下单字段）
    ///
    /// 钢管/管束规格串只携带截面口径（`ΦOD×t`）：单件净长是聚合量，走
    /// 强类型 `BomItem.net_length_mm` 累计——同截面不同长度的管子必须并成
    /// 同一采购行累计净长与定尺支数，合并键不得携带 `L=…` 拆行。
    #[must_use]
    pub fn from_item(item: &BomItem) -> Self {
        let spec = match item.category {
            BomCategory::NozzlePipe | BomCategory::TubeBundle => item.pipe_section_mm.map_or_else(
                || item.cutting_size.trim().to_string(),
                |(od, t)| format!("Φ{od:.0}×{t:.1}"),
            ),
            _ => item.cutting_size.trim().to_string(),
        };
        Self {
            material_class: procurement_material_class(item.category).to_string(),
            material: item.material.trim().to_string(),
            spec,
            standard: item.standard_text().unwrap_or_default(),
            standard_exact: item.standard_status.is_exact(),
        }
    }
}

/// 采购汇总行（重构版：显式单位、来源拆分、钢管净长/支数、逐项询价门禁）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ProcurementRow {
    /// 采购合并键（参与聚合，导出时逐列展开）
    pub key: ProcurementMergeKey,
    /// 采购来源（三概念拆分后的展示口径）
    pub source: ProcurementSource,
    /// 计量单位（显式化）
    pub unit: ProcurementUnit,
    /// 数量（按单位：钢板张数 / 钢管支数 / 法兰件数 / 鞍座套数）
    pub quantity: u32,
    /// 汇总净重（kg）
    pub net_weight_kg: f64,
    /// 钢管类：累计净长 `Lnet`（m，仅钢管/管束行非零）
    pub total_net_length_m: f64,
    /// 钢管类：支数（按 6 m 定尺折算，仅钢管行非零）
    pub pipe_piece_count: u32,
    /// 非标外购件询价门禁（`true` 时该行必须逐项询价，禁止按标准件单价直采）
    pub requires_inquiry: bool,
    /// 内表面积合计（m²，衬里口径）
    pub inner_area_m2: f64,
    /// 外表面积合计（m²，油漆口径）
    pub outer_area_m2: f64,
    /// 重量占整机净重比（%，分母为剔除临时工装后的整机净重）
    pub weight_ratio_pct: f64,
    /// 关联 BOM 行 ID 列表（溯源到明细）
    pub bom_line_ids: Vec<u64>,
}

/// 钢管行采购定尺长度（m）
const PIPE_STANDARD_LENGTH_M: f64 = 6.0;

impl BomSummary {
    /// 剔除临时工装/运输附件后的整机净重（kg，采购与总计共同口径）
    #[must_use]
    pub fn net_weight_excluding_temp_tooling_kg(&self) -> f64 {
        self.items
            .iter()
            .filter(|it| !it.is_temporary_tooling())
            .map(|it| it.total_weight_kg)
            .sum()
    }

    /// 临时工装/运输附件净重（kg）
    #[must_use]
    pub fn temp_tooling_weight_kg(&self) -> f64 {
        self.items
            .iter()
            .filter(|it| it.is_temporary_tooling())
            .map(|it| it.total_weight_kg)
            .sum()
    }

    /// 重量守恒断言：分项合计（剔除临时工装）+ 临时工装 == 全量明细（容差 0.05 kg）
    ///
    /// 返回 `Err(偏差文本)` 供表尾校验展示，`Ok(())` 表示守恒成立。
    ///
    /// # Errors
    /// 守恒破坏时返回包含分项与全量数值的偏差描述。
    pub fn assert_weight_conservation(&self) -> Result<(), String> {
        let full_total: f64 = self.items.iter().map(|it| it.total_weight_kg).sum();
        let kept = self.net_weight_excluding_temp_tooling_kg();
        let temp = self.temp_tooling_weight_kg();
        let diff = (kept + temp - full_total).abs();
        if diff > 0.05 {
            return Err(format!(
                "重量守恒校验失败：纳入项 {kept:.2} kg + 临时工装剔除项 {temp:.2} kg ≠ 全量明细 {full_total:.2} kg（偏差 {diff:.3} kg）"
            ));
        }
        Ok(())
    }

    /// 重构版采购汇总：按完整合并键聚合、显式单位、三概念拆分来源
    ///
    /// - 分母 `weight_ratio_pct` 用剔除临时工装后的净重（与整机净重口径一致）；
    /// - 非标外购行置 `requires_inquiry=true`（逐项询价/TBD 门禁）；
    /// - 每行携带溯源 `bom_line_ids`（稳定件号审计链）。
    #[must_use]
    pub fn procurement_summary_v2(&self) -> Vec<ProcurementRow> {
        let mut rows: Vec<ProcurementRow> = Vec::new();
        let denom_net_kg = self.net_weight_excluding_temp_tooling_kg().max(1e-6);
        for (line_idx, item) in self.items.iter().enumerate() {
            let source = ProcurementSource::from_item(item);
            let key = ProcurementMergeKey::from_item(item);
            let unit = procurement_unit_for(item.category);
            let line_id = self
                .bom_line_ids
                .get(line_idx)
                .copied()
                .unwrap_or((line_idx + 1) as u64);

            // 同键行合并（数量/重量/面积累加；溯源 ID 追加）
            let slot = rows.iter_mut().find(|r| r.key == key && r.source == source);
            if let Some(row) = slot {
                row.quantity = row.quantity.saturating_add(item.quantity);
                row.net_weight_kg += item.total_weight_kg;
                row.inner_area_m2 += item.inner_area_m2;
                row.outer_area_m2 += item.outer_area_m2;
                if item.category == BomCategory::NozzlePipe
                    && let Some(l) = item.net_length_mm
                    && l > 0.0
                {
                    row.total_net_length_m += l / 1000.0;
                }
                if !row.bom_line_ids.contains(&line_id) {
                    row.bom_line_ids.push(line_id);
                }
                continue;
            }

            // 钢管/管束类：净长读强类型字段（mm → m），不再从下料文本猜 `L=`
            let net_len_m = if matches!(
                item.category,
                BomCategory::NozzlePipe | BomCategory::TubeBundle
            ) {
                item.net_length_mm.map_or(0.0, |l| l / 1000.0)
            } else {
                0.0
            };
            let pieces = if net_len_m > 0.0 {
                (net_len_m / PIPE_STANDARD_LENGTH_M).ceil().max(1.0)
            } else {
                f64::from(item.quantity.max(1))
            };
            rows.push(ProcurementRow {
                key,
                source,
                unit,
                quantity: item.quantity,
                net_weight_kg: item.total_weight_kg,
                total_net_length_m: net_len_m,
                pipe_piece_count: u32::try_from(pieces as u64).unwrap_or(1),
                requires_inquiry: source == ProcurementSource::PurchasedCustomNonStandard,
                inner_area_m2: item.inner_area_m2,
                outer_area_m2: item.outer_area_m2,
                weight_ratio_pct: 0.0,
                bom_line_ids: vec![line_id],
            });
        }
        for r in &mut rows {
            r.weight_ratio_pct = (r.net_weight_kg / denom_net_kg) * 100.0;
        }
        rows.sort_by(|a, b| {
            b.net_weight_kg
                .total_cmp(&a.net_weight_kg)
                .then_with(|| a.key.material_class.cmp(&b.key.material_class))
        });
        rows
    }
}

impl std::fmt::Display for ProcurementSource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

impl std::fmt::Display for ProcurementUnit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.symbol())
    }
}
