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
    SightGlassKind, SphericalHeadKind, TowerInternalKind,
};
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
    /// 设备外表面积总计（m²，用于油漆/保温核算，对齐高惠手册第 14 页）
    #[serde(default)]
    pub total_paint_outer_area_m2: f64,
    /// 设备内容积总计（m³，用于 TSG 21 划类与水压试验核算）
    #[serde(default)]
    pub total_internal_volume_m3: f64,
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
                            dn_mm,
                            projection_mm,
                            wall_thickness_mm,
                            pn_mpa,
                            ..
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
                                                "HG/T 20592-2009 《钢制管法兰（PN系列）》 WN {} DN{:.0}",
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

                            let grp_tag = Some(att.name.clone());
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
                                    cutting_size: format!("Φ{dn_mm:.0}×{wall_thickness_mm:.1} L={projection_mm:.0}"),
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
                                });
                                items.push(BomItem {
                                    node_id: att.id,
                                    name: format!("{} 管法兰", att.name),
                                    category: BomCategory::StandardFlange,
                                    material: att_cls.normalized_grade,
                                    material_group: att_cls.group,
                                    spec: format!("DN{dn_mm:.0} PN{pn_mpa:.1}"),
                                    cutting_size: format!("DN{dn_mm:.0} PN{pn_mpa:.1} 外购标准件"),
                                    quantity: 1,
                                    spare_quantity: 0,
                                    unit_weight_kg: flange_wt,
                                    total_weight_kg: flange_wt,
                                    weight_source: src,
                                    outer_area_m2: 0.0,
                                    inner_area_m2: 0.0,
                                    internal_volume_m3: 0.0,
                                    process_route: "外购入库→复验".to_string(),
                                    nozzle_group: grp_tag,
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
                                    cutting_size: format!("DN{dn_mm:.0} PN{pn_mpa:.1} L={projection_mm:.0}"),
                                    quantity: 1,
                                    spare_quantity: 0,
                                    unit_weight_kg: flange_wt,
                                    total_weight_kg: flange_wt,
                                    weight_source: src,
                                    outer_area_m2: att_props.outer_area_m2,
                                    inner_area_m2: att_props.inner_area_m2,
                                    internal_volume_m3: att_props.internal_volume_m3,
                                    process_route: "外购法兰+切管组焊".to_string(),
                                    nozzle_group: grp_tag,
                                    is_standard_purchased: true,
                                    bolt_count: n_bolts,
                                    extended_bolt_length_mm: ext_len,
                                });
                            }
                        }
                        AttachmentKind::Saddle {
                            wrap_angle_deg,
                            center_height_mm,
                            width_mm,
                            ..
                        } => {
                            let angle = wrap_angle_deg.round().max(0.0) as u32;
                            let (wt, src) = if !saddle_use_solid_weight_override
                                && let Some(srec) = StandardsCatalog::find_saddle("BI", angle, parent_dn)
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
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::Saddle,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("宽{width_mm:.0} H={center_height_mm:.0} {wrap_angle_deg:.0}°"),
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
                            });
                        }
                        AttachmentKind::TubeBundle {
                            tube_od_mm,
                            length_mm,
                            baffle_count,
                            ..
                        } => {
                            items.push(BomItem {
                                node_id: att.id,
                                name: att.name.clone(),
                                category: BomCategory::TubeBundle,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                spec: att.kind.spec_description(),
                                cutting_size: format!("Φ{tube_od_mm:.0} L={length_mm:.0} ({baffle_count}折流板)"),
                                quantity: 1,
                                spare_quantity: 0,
                                unit_weight_kg: att_props.weight_kg,
                                total_weight_kg: att_props.weight_kg,
                                weight_source: WeightSource::StandardTable {
                                    standard: "GB/T 151-2014 《热交换器》 换热管束".to_string(),
                                },
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: att_props.inner_area_m2,
                                internal_volume_m3: att_props.internal_volume_m3,
                                process_route: "切管→穿管→胀焊→试压".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
                            });
                        }
                        AttachmentKind::SupportLug { count, .. } => {
                            let (wt, src) = if let Some(rec) = StandardsCatalog::find_ear_lug_support(40.0) {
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
                            });
                        }
                        AttachmentKind::TowerInternal {
                            internal_kind,
                            diameter_mm,
                            layer_count,
                            ..
                        } => {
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
                            });
                        }
                        AttachmentKind::Ladder {
                            start_elevation_mm,
                            end_elevation_mm,
                            width_mm,
                            ..
                        } => {
                            let span = (end_elevation_mm - start_elevation_mm).abs();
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
                                    standard: "GB 4053.1-2009 《固定式钢梯及平台安全要求 第1部分：钢直梯》".to_string(),
                                },
                                outer_area_m2: att_props.outer_area_m2,
                                inner_area_m2: 0.0,
                                internal_volume_m3: 0.0,
                                process_route: "型材下料→组焊→镀锌/涂装".to_string(),
                                nozzle_group: None,
                                is_standard_purchased: false,
                                bolt_count: None,
                                extended_bolt_length_mm: None,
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
        let mut total_lining_inner_area_m2 = 0.0;
        let mut total_paint_outer_area_m2 = 0.0;
        let mut total_internal_volume_m3 = 0.0;

        for item in &items {
            total_net_weight_kg += item.total_weight_kg;
            total_lining_inner_area_m2 += item.inner_area_m2;
            total_paint_outer_area_m2 += item.outer_area_m2;
            total_internal_volume_m3 += item.internal_volume_m3;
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
            total_lining_inner_area_m2,
            total_paint_outer_area_m2,
            total_internal_volume_m3,
            total_tubesheet_holes,
            total_bolts,
            warnings,
        })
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
            format!("展开{avg_unfold:.0}×斜长{slant:.0}×{thickness_mm:.0}")
        }
        MainComponentKind::SphericalDishedHead {
            inner_diameter_mm,
            thickness_mm,
            ..
        } => {
            let d0 = if unfold_len_mm > 1.0 {
                unfold_len_mm
            } else {
                inner_diameter_mm * 1.25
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
        } => {
            let avg_u = std::f64::consts::PI * (0.5 * (top_diameter_mm + bottom_diameter_mm) + thickness_mm);
            format!("{avg_u:.0}×{height_mm:.0}×{thickness_mm:.0}")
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
            assert!(bom.total_internal_volume_m3 > 0.0);
            assert!(bom.items.iter().all(|it| !it.cutting_size.is_empty() && !it.process_route.is_empty()));
            assert!(bom.items.iter().any(|it| it.nozzle_group.is_some()));
        }
    }
}
