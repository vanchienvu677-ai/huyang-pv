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
use pv_model::{AttachmentKind, MainComponentKind, NodeId, PvDocument};
use pv_standards::{StandardsCatalog, VesselFlangeType};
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

/// 单条标准化 BOM 明细行
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BomItem {
    pub node_id: NodeId,
    pub name: String,
    pub category: BomCategory,
    pub material: String,
    pub material_group: MaterialGroup,
    pub spec: String,
    pub quantity: u32,
    pub unit_weight_kg: f64,
    pub total_weight_kg: f64,
    pub weight_source: WeightSource,
    pub outer_area_m2: f64,
    pub inner_area_m2: f64,
    /// 是否归入第 2 列外购标准件及附件费（否则归入第 1 列主材费）
    pub is_standard_purchased: bool,
    /// 关联螺栓数量（法兰类）
    pub bolt_count: Option<u32>,
    /// 内衬翻边加长后推荐螺栓长度（mm，若启用内衬加长）
    pub extended_bolt_length_mm: Option<f64>,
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
    pub total_tubesheet_holes: u32,
    pub total_bolts: u32,
    pub warnings: Vec<String>,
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
                    MainComponentKind::SphericalDishedHead { .. } => (
                        BomCategory::Head,
                        false,
                        geom_props.weight_kg,
                        WeightSource::GeometricFallback,
                        None,
                        None,
                    ),
                    MainComponentKind::ExpansionJoint { .. } => (
                        BomCategory::SupportAndRing,
                        true,
                        geom_props.weight_kg,
                        WeightSource::GeometricFallback,
                        None,
                        None,
                    ),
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
                                standard: format!("GB/T 25198 EHA{dn} (曲面内高 {:.0}mm)", rec.inner_depth_hi),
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
                            }) {
                            (
                                WeightSource::StandardTable {
                                    standard: format!("{} {}", vf.standard, vf.spec_key),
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
                    MainComponentKind::Gasket { .. } => (
                        BomCategory::Gasket,
                        true,
                        geom_props.weight_kg,
                        WeightSource::GeometricFallback,
                        None,
                        None,
                    ),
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

                items.push(BomItem {
                    node_id: mc.id,
                    name: mc.name.clone(),
                    category,
                    material: mat_cls.normalized_grade.clone(),
                    material_group: mat_cls.group.clone(),
                    spec: mc.kind.spec_description(),
                    quantity: 1,
                    unit_weight_kg: unit_wt,
                    total_weight_kg: unit_wt,
                    weight_source: wt_src,
                    outer_area_m2: geom_props.outer_area_m2,
                    inner_area_m2: geom_props.inner_area_m2,
                    is_standard_purchased: is_std,
                    bolt_count: bolts,
                    extended_bolt_length_mm: ext_bolt_len,
                });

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
                            dn_mm, pn_mpa, ..
                        } => {
                            let pn_bar = (pn_mpa * 10.0).round();
                            let (flange_wt, src, n_bolts, ext_len) = if let Some(frec) =
                                StandardsCatalog::find_flange_20592_wn(pn_bar, *dn_mm)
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
                                                "HG/T 20592-2009 WN {} DN{:.0}",
                                                frec.pressure_str, frec.dn_mm
                                            ),
                                        },
                                        Some(n_b),
                                        ext,
                                    )
                                } else {
                                    (
                                        att_props.weight_kg,
                                        WeightSource::GeometricFallback,
                                        Some(n_b),
                                        ext,
                                    )
                                }
                            } else {
                                (
                                    att_props.weight_kg,
                                    WeightSource::GeometricFallback,
                                    None,
                                    None,
                                )
                            };

                            // 若官标查到法兰重且小于整套接管+法兰几何重，则分别拆分接管与外购法兰
                            if matches!(src, WeightSource::StandardTable { .. })
                                && att_props.weight_kg > flange_wt
                            {
                                let pipe_wt = (att_props.weight_kg - flange_wt).max(0.0);
                                items.push(BomItem {
                                    node_id: att.id,
                                    name: format!("{} 接管", att.name),
                                    category: BomCategory::NozzlePipe,
                                    material: att_cls.normalized_grade.clone(),
                                    material_group: att_cls.group.clone(),
                                    spec: att.kind.spec_description(),
                                    quantity: 1,
                                    unit_weight_kg: pipe_wt,
                                    total_weight_kg: pipe_wt,
                                    weight_source: WeightSource::GeometricFallback,
                                    outer_area_m2: att_props.outer_area_m2,
                                    inner_area_m2: att_props.inner_area_m2,
                                    is_standard_purchased: false,
                                    bolt_count: None,
                                    extended_bolt_length_mm: None,
                                });
                                items.push(BomItem {
                                    node_id: att.id,
                                    name: format!("{} 管法兰", att.name),
                                    category: BomCategory::StandardFlange,
                                    material: att_cls.normalized_grade,
                                    material_group: att_cls.group,
                                    spec: format!("DN{dn_mm:.0} PN{pn_mpa:.1}"),
                                    quantity: 1,
                                    unit_weight_kg: flange_wt,
                                    total_weight_kg: flange_wt,
                                    weight_source: src,
                                    outer_area_m2: 0.0,
                                    inner_area_m2: 0.0,
                                    is_standard_purchased: true,
                                    bolt_count: n_bolts,
                                    extended_bolt_length_mm: ext_len,
                                });
                            } else {
                                items.push(BomItem {
                                    node_id: att.id,
                                    name: att.name.clone(),
                                    category: BomCategory::StandardFlange,
                                    material: att_cls.normalized_grade,
                                    material_group: att_cls.group,
                                    spec: att.kind.spec_description(),
                                    quantity: 1,
                                    unit_weight_kg: flange_wt,
                                    total_weight_kg: flange_wt,
                                    weight_source: src,
                                    outer_area_m2: att_props.outer_area_m2,
                                    inner_area_m2: att_props.inner_area_m2,
                                    is_standard_purchased: true,
                                    bolt_count: n_bolts,
                                    extended_bolt_length_mm: ext_len,
                                });
                            }
                        }
                        AttachmentKind::Saddle { wrap_angle_deg, .. } => {
                            let angle = wrap_angle_deg.round().max(0.0) as u32;
                            let (wt, src) = if !saddle_use_solid_weight_override
                                && let Some(srec) = StandardsCatalog::find_saddle("BI", angle, parent_dn)
                                    .or_else(|| StandardsCatalog::find_saddle("A", angle, parent_dn))
                                    .or_else(|| StandardsCatalog::find_saddle("BII", angle, parent_dn))
                            {
                                (
                                    srec.weight_kg,
                                    WeightSource::StandardTable {
                                        standard: format!("{} {}", srec.standard, srec.model_key),
                                    },
                                )
                            } else {
                                (att_props.weight_kg, WeightSource::GeometricFallback)
                            };
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::Saddle,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                quantity: 1,
                                unit_weight_kg: wt,
                                total_weight_kg: wt,
                                weight_source: src,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                            });
                        }
                        AttachmentKind::TubeBundle { .. } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::TubeBundle,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                quantity: 1,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::GeometricFallback,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: att_props.inner_area_m2,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                            });
                        }
                        AttachmentKind::SupportLug { .. }
                        | AttachmentKind::SphereColumns { .. }
                        | AttachmentKind::StiffeningRing { .. }
                        | AttachmentKind::Platform { .. }
                        | AttachmentKind::Ladder { .. }
                        | AttachmentKind::PreWeldClip { .. }
                        | AttachmentKind::SupportLeg { .. }
                        | AttachmentKind::LiftingLug { .. }
                        | AttachmentKind::SightGlass { .. }
                        | AttachmentKind::TowerInternal { .. } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::SupportAndRing,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                quantity: 1,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::GeometricFallback,
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                            });
                        }
                    }
                }
            }
        }

        let mut total_net_weight_kg = 0.0;
        let mut carbon_steel_weight_kg = 0.0;
        let mut stainless_steel_weight_kg = 0.0;
        let mut clad_plate_weight_kg = 0.0;
        let mut standard_parts_weight_kg = 0.0;
        let mut carbon_outer_area_m2 = 0.0;
        let mut stainless_surface_area_m2 = 0.0;

        for item in &items {
            total_net_weight_kg += item.total_weight_kg;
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

        Ok(BomSummary {
            items,
            total_net_weight_kg,
            carbon_steel_weight_kg,
            stainless_steel_weight_kg,
            clad_plate_weight_kg,
            standard_parts_weight_kg,
            carbon_outer_area_m2,
            stainless_surface_area_m2,
            total_tubesheet_holes,
            total_bolts,
            warnings,
        })
    }
}
