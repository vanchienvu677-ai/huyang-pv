//! 压力容器焊缝自动推导提取器（A/B/C/D/E 类及换热器管头胀焊）
//!
// ! 严格遵循设计文档 1.3.1 自动推导规则： ! - A 类纵缝：筒节按钢板定尺有效宽度分段并计算纵缝条数；大直径封头拼缝；球壳瓜瓣纵环缝
//! - B 类环缝：主构件链相邻承压件交界面中径周长 + 筒节内部分段环缝
//! - C 类焊缝：平盖、管板、设备法兰与筒体的对接/角接环缝周长
//! - D 类焊缝：接管外径与父壳体相贯周长（`π * do`），带补强圈时叠加内外两圈角焊缝
//! - E 类及管头焊缝：鞍座、耳座、加强圈角焊缝，以及换热管束管头焊缝（直接读取 `EvaluatedScene.instanced_batches` 的真实管数）

use crate::error::FabQuoteError;
use crate::groove::GrooveType;
use crate::material::{MaterialClassification, MaterialGroup, parse_material};
use pv_kernel::EvaluatedScene;
use pv_model::{AttachmentKind, MainComponentKind, PvDocument, TubeBundleKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

/// GB/T 150.1 焊接接头类别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum WeldClass {
    /// A 类：圆筒纵向接头、球壳/封头拼缝
    ClassA,
    /// B 类：壳体环向接头、封头与筒体/锥壳连接环缝
    ClassB,
    /// C 类：平盖、管板、设备法兰与壳体连接接头
    ClassC,
    /// D 类：接管、人孔、补强圈与壳体连接接头
    ClassD,
    /// E 类：非受压件（鞍座、耳座、加强圈等）与受压件连接角焊缝
    ClassE,
    /// 换热管与管板连接焊缝（强度焊/密封焊）
    TubeToTubesheet,
}

impl WeldClass {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ClassA => "A类纵缝",
            Self::ClassB => "B类环缝",
            Self::ClassC => "C类法兰/管板缝",
            Self::ClassD => "D类接管/补强圈缝",
            Self::ClassE => "E类非受压附件缝",
            Self::TubeToTubesheet => "管头与管板焊缝",
        }
    }
}

/// 焊接方法分类
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
pub enum WeldProcess {
    /// 焊条电弧焊
    Smaw,
    /// 钨极氩弧焊
    Gtaw,
    /// 实芯焊丝气保焊
    Gmaw,
    /// 药芯焊丝气保焊
    Fcaw,
    /// 埋弧焊
    Saw,
}

impl WeldProcess {
    /// 英文标准代号
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::Smaw => "SMAW",
            Self::Gtaw => "GTAW",
            Self::Gmaw => "GMAW",
            Self::Fcaw => "FCAW",
            Self::Saw => "SAW",
        }
    }
}

/// 单条焊缝提取记录
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WeldSeamRecord {
    pub id: String,
    pub name: String,
    pub weld_class: WeldClass,
    pub material: String,
    pub material_group: MaterialGroup,
    pub thickness_mm: f64,
    pub length_mm: f64,
    pub groove_type: GrooveType,
    pub primary_process: WeldProcess,
    /// 是否采用 GTAW 打底（不锈钢与重要受压对接缝默认开启）
    pub uses_gtaw_root: bool,
    /// 是否需要背面充氩保护（不锈钢单面焊打底）
    pub requires_back_purge: bool,
    /// 复合板过渡层焊材推荐牌号（仅 `CladPlate` 激活时填充）
    #[serde(default)]
    pub clad_transition_consumable_tag: Option<String>,
    /// 复合板复层盖面焊材推荐牌号（仅 `CladPlate` 激活时填充）
    #[serde(default)]
    pub clad_overlay_consumable_tag: Option<String>,
    /// 复层 100% PT 渗透检测触发标志（复合板或复层接管强制 true）
    #[serde(default)]
    pub requires_100pct_clad_pt: bool,
    /// 结构/工艺附加说明（如浮头管板、兼作法兰管板、缩颈对接等）
    #[serde(default)]
    pub seam_process_note: String,
}

/// 判定换热器管板有效结构型式（优先消费侧表 `tubesheet_kind`，为空时从构件名称安全推断）
#[must_use]
pub(crate) fn resolved_tubesheet_kind(
    meta: &pv_model::MainPartExtraMeta,
    mc_name: &str,
) -> &'static str {
    let raw = meta.tubesheet_kind.trim();
    if raw.contains("浮头") || (raw.is_empty() && mc_name.contains("浮头")) {
        "浮头式"
    } else if raw.contains("夹持") || (raw.is_empty() && mc_name.contains("夹持")) {
        "夹持式"
    } else if raw.contains("兼作") || raw.contains("法兰") {
        "兼作法兰"
    } else if raw.contains("焊接") {
        "焊接式"
    } else {
        "固定管板"
    }
}

/// 根据复层不锈钢牌号推导过渡层与复层盖面推荐焊材
fn clad_consumable_tags(clad_grade: &str) -> (String, String) {
    let up = clad_grade.to_ascii_uppercase();
    if up.contains("316") || up.contains("022CR17") || up.contains("S316") {
        (
            "E309MoL-16 / ER309MoL".to_string(),
            "E316L-16 / ER316L".to_string(),
        )
    } else if up.contains("304") || up.contains("06CR19") || up.contains("S304") {
        (
            "E309L-16 / ER309L".to_string(),
            "E308L-16 / ER308L".to_string(),
        )
    } else {
        (
            "高合金过渡层焊材 (NB/T 47015)".to_string(),
            format!("{clad_grade} 匹配耐蚀复层焊材"),
        )
    }
}

/// 解析主构件有效焊接材料与复合板扩展属性（消费 `doc.get_clad(mc.id)`）
fn resolve_component_weld_material(
    doc: &PvDocument,
    mc: &pv_model::MainComponent,
    base_cls: &MaterialClassification,
) -> (String, MaterialGroup, Option<String>, Option<String>, bool) {
    let clad = doc.get_clad(mc.id);
    if clad.is_active() {
        let (trans_tag, over_tag) = clad_consumable_tags(&clad.clad_material);
        (
            clad.combined_material(&base_cls.normalized_grade),
            MaterialGroup::CladPlate {
                base_grade: base_cls.normalized_grade.clone(),
                clad_grade: clad.clad_material,
                clad_thickness_mm: clad.clad_thickness_mm,
            },
            Some(trans_tag),
            Some(over_tag),
            true,
        )
    } else {
        (
            base_cls.normalized_grade.clone(),
            base_cls.group.clone(),
            None,
            None,
            false,
        )
    }
}

/// 焊缝提取配置参数（钢板定尺宽度/长度，用于推导筒节分段与 A/B 类焊缝条数）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WeldExtractionConfig {
    /// 钢板定尺有效幅宽（mm，如 2000.0；未指定时默认 2000.0）
    pub plate_effective_width_mm: f64,
    /// 钢板最大定尺长度（mm，如 6000.0；展开周长超过该值拆分为多条 A 类纵缝）
    pub plate_max_length_mm: f64,
    /// 封头整板压制最大直径上限（mm，超过此直径计 1 条 A 类拼缝）
    pub head_single_plate_max_di_mm: f64,
}

impl Default for WeldExtractionConfig {
    fn default() -> Self {
        Self {
            plate_effective_width_mm: 2000.0,
            plate_max_length_mm: 6000.0,
            head_single_plate_max_di_mm: 2800.0,
        }
    }
}

/// 焊缝自动推导引擎
pub struct WeldExtractor;

impl WeldExtractor {
    /// 从 `PvDocument` 与 `EvaluatedScene` 自动推导全部 A/B/C/D/E 类及管头焊缝清单
    pub fn extract(
        doc: &PvDocument,
        scene: &EvaluatedScene,
        config: &WeldExtractionConfig,
    ) -> Result<Vec<WeldSeamRecord>, FabQuoteError> {
        if config.plate_effective_width_mm <= 0.0 || config.plate_max_length_mm <= 0.0 {
            return Err(FabQuoteError::InvalidParameter(
                "钢板定尺宽/长度必须大于 0".to_string(),
            ));
        }

        let mut seams = Vec::new();
        let mut seq = 1_u32;

        let has_floating_head = doc.assemblies.iter().any(|ap| {
            ap.main_chain.iter().any(|m| {
                matches!(m.kind, MainComponentKind::Tubesheet { .. })
                    && resolved_tubesheet_kind(&doc.get_main_extra_meta(m.id), &m.name) == "浮头式"
            })
        });

        for ap in &doc.assemblies {
            let chain = &ap.main_chain;
            for (idx, mc) in chain.iter().enumerate() {
                let mat_cls = parse_material_or_unknown(&mc.material, mc.density_kg_m3);
                if mat_cls.group == MaterialGroup::NonWeldable {
                    continue;
                }
                let (eff_material, eff_group, clad_trans, clad_over, is_clad_mc) =
                    resolve_component_weld_material(doc, mc, &mat_cls);
                let mc_clad_note = if is_clad_mc {
                    "复合板复层100%PT"
                } else {
                    ""
                };

                // 1. 构件本体 A 类纵缝与分段 B 类环缝
                match &mc.kind {
                    MainComponentKind::Cylinder {
                        inner_diameter_mm,
                        thickness_mm,
                        length_mm,
                    } => {
                        let courses =
                            ((*length_mm / config.plate_effective_width_mm).ceil() as u32).max(1);
                        let unfold_len = PI * (*inner_diameter_mm + *thickness_mm);
                        let long_seams_per_course =
                            ((unfold_len / config.plate_max_length_mm).ceil() as u32).max(1);
                        let total_long_len = (*length_mm) * f64::from(long_seams_per_course);

                        seams.push(make_butt_seam_ex(
                            &mut seq,
                            format!(
                                "{} A类纵缝({}节×{}纵)",
                                mc.name, courses, long_seams_per_course
                            ),
                            WeldClass::ClassA,
                            &eff_material,
                            eff_group.clone(),
                            *thickness_mm,
                            total_long_len,
                            clad_trans.clone(),
                            clad_over.clone(),
                            is_clad_mc,
                            mc_clad_note.to_string(),
                        ));

                        // 筒节内部分段 B 类环缝
                        if courses > 1 {
                            let internal_circ_len = unfold_len * f64::from(courses - 1);
                            seams.push(make_butt_seam_ex(
                                &mut seq,
                                format!("{} 分段B类环缝({}条)", mc.name, courses - 1),
                                WeldClass::ClassB,
                                &eff_material,
                                eff_group.clone(),
                                *thickness_mm,
                                internal_circ_len,
                                clad_trans.clone(),
                                clad_over.clone(),
                                is_clad_mc,
                                mc_clad_note.to_string(),
                            ));
                        }
                    }
                    MainComponentKind::Cone {
                        d1_mm,
                        d2_mm,
                        thickness_mm,
                        length_mm,
                    } => {
                        let r_diff = (*d1_mm - *d2_mm).abs() * 0.5;
                        let slant = (length_mm * length_mm + r_diff * r_diff).sqrt();
                        seams.push(make_butt_seam_ex(
                            &mut seq,
                            format!("{} A类母线纵缝", mc.name),
                            WeldClass::ClassA,
                            &eff_material,
                            eff_group.clone(),
                            *thickness_mm,
                            slant,
                            clad_trans.clone(),
                            clad_over.clone(),
                            is_clad_mc,
                            mc_clad_note.to_string(),
                        ));
                    }
                    MainComponentKind::EllipticalHead {
                        inner_diameter_mm,
                        thickness_mm,
                        ..
                    }
                    | MainComponentKind::SphericalDishedHead {
                        inner_diameter_mm,
                        thickness_mm,
                        ..
                    } => {
                        if *inner_diameter_mm > config.head_single_plate_max_di_mm {
                            // 拼板封头 A 类拼缝近似为 1.15 * Di
                            seams.push(make_butt_seam_ex(
                                &mut seq,
                                format!("{} A类拼板焊缝", mc.name),
                                WeldClass::ClassA,
                                &eff_material,
                                eff_group.clone(),
                                *thickness_mm,
                                *inner_diameter_mm * 1.15,
                                clad_trans.clone(),
                                clad_over.clone(),
                                is_clad_mc,
                                mc_clad_note.to_string(),
                            ));
                        }
                    }
                    MainComponentKind::SphereShell {
                        inner_diameter_mm,
                        thickness_mm,
                        petal_bands,
                    } => {
                        let bands = (*petal_bands).max(2);
                        let circ = PI * (*inner_diameter_mm + *thickness_mm);
                        // 近似瓜瓣纬缝 + 经缝总长
                        let total_len = circ * f64::from(bands) + circ * 2.0;
                        seams.push(make_butt_seam_ex(
                            &mut seq,
                            format!("{} 球壳瓜瓣A类拼缝({}带)", mc.name, bands),
                            WeldClass::ClassA,
                            &eff_material,
                            eff_group.clone(),
                            *thickness_mm,
                            total_len,
                            clad_trans.clone(),
                            clad_over.clone(),
                            is_clad_mc,
                            mc_clad_note.to_string(),
                        ));
                    }
                    MainComponentKind::Skirt {
                        top_diameter_mm,
                        bottom_diameter_mm,
                        thickness_mm,
                        height_mm,
                        base_ring_od_mm,
                        base_ring_thickness_mm,
                        ..
                    } => {
                        let courses =
                            ((*height_mm / config.plate_effective_width_mm).ceil() as u32).max(1);
                        let mid_dia = 0.5 * (*top_diameter_mm + *bottom_diameter_mm);
                        let unfold_len = PI * (mid_dia + *thickness_mm);
                        let long_seams_per_course =
                            ((unfold_len / config.plate_max_length_mm).ceil() as u32).max(1);
                        let slant =
                            height_mm.hypot((*bottom_diameter_mm - *top_diameter_mm).abs() * 0.5);
                        let total_long_len = slant * f64::from(long_seams_per_course);

                        seams.push(make_butt_seam_ex(
                            &mut seq,
                            format!(
                                "{} 裙座A类纵缝({}节×{}纵)",
                                mc.name, courses, long_seams_per_course
                            ),
                            WeldClass::ClassA,
                            &eff_material,
                            eff_group.clone(),
                            *thickness_mm,
                            total_long_len,
                            clad_trans.clone(),
                            clad_over.clone(),
                            is_clad_mc,
                            mc_clad_note.to_string(),
                        ));

                        if courses > 1 {
                            seams.push(make_butt_seam_ex(
                                &mut seq,
                                format!("{} 裙座分段B类环缝({}条)", mc.name, courses - 1),
                                WeldClass::ClassB,
                                &eff_material,
                                eff_group.clone(),
                                *thickness_mm,
                                unfold_len * f64::from(courses - 1),
                                clad_trans.clone(),
                                clad_over.clone(),
                                is_clad_mc,
                                mc_clad_note.to_string(),
                            ));
                        }

                        if *base_ring_od_mm > *bottom_diameter_mm + 2.0 * *thickness_mm
                            && *base_ring_thickness_mm > 0.0
                        {
                            let ring_weld_len = PI * (*bottom_diameter_mm + *thickness_mm);
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 基础环E类双面角焊缝", mc.name),
                                weld_class: WeldClass::ClassE,
                                material: mat_cls.normalized_grade.clone(),
                                material_group: mat_cls.group.clone(),
                                thickness_mm: (*thickness_mm).min(*base_ring_thickness_mm).max(8.0),
                                length_mm: ring_weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                    }
                    MainComponentKind::TankBottom {
                        diameter_mm,
                        plate_thickness_mm,
                        ..
                    } => {
                        let seams_count = (diameter_mm / config.plate_effective_width_mm)
                            .ceil()
                            .max(1.0);
                        let weld_len = PI * *diameter_mm + seams_count * *diameter_mm * 0.8;
                        seams.push(WeldSeamRecord {
                            id: format!("W-{seq:03}"),
                            name: format!("{} 罐底板拼接及大角焊缝", mc.name),
                            weld_class: WeldClass::ClassE,
                            material: mat_cls.normalized_grade.clone(),
                            material_group: mat_cls.group.clone(),
                            thickness_mm: (*plate_thickness_mm).max(6.0),
                            length_mm: weld_len,
                            groove_type: GrooveType::FilletDouble,
                            primary_process: WeldProcess::Smaw,
                            uses_gtaw_root: false,
                            requires_back_purge: false,
                            clad_transition_consumable_tag: None,
                            clad_overlay_consumable_tag: None,
                            requires_100pct_clad_pt: false,
                            seam_process_note: String::new(),
                        });
                        seq += 1;
                    }
                    MainComponentKind::TankRoof {
                        diameter_mm,
                        thickness_mm,
                        rise_height_mm,
                        ..
                    } => {
                        let petal_len = (*diameter_mm * 0.5).hypot(*rise_height_mm);
                        let weld_len = PI * *diameter_mm + 4.0 * petal_len;
                        seams.push(WeldSeamRecord {
                            id: format!("W-{seq:03}"),
                            name: format!("{} 罐顶瓜瓣及包边角焊缝", mc.name),
                            weld_class: WeldClass::ClassE,
                            material: mat_cls.normalized_grade.clone(),
                            material_group: mat_cls.group.clone(),
                            thickness_mm: (*thickness_mm).max(5.0),
                            length_mm: weld_len,
                            groove_type: GrooveType::FilletSingle,
                            primary_process: WeldProcess::Smaw,
                            uses_gtaw_root: false,
                            requires_back_purge: false,
                            clad_transition_consumable_tag: None,
                            clad_overlay_consumable_tag: None,
                            requires_100pct_clad_pt: false,
                            seam_process_note: String::new(),
                        });
                        seq += 1;
                    }
                    MainComponentKind::ExpansionJoint {
                        thickness_mm,
                        length_mm,
                        ..
                    } => {
                        seams.push(make_butt_seam_ex(
                            &mut seq,
                            format!("{} 短接管A类纵缝", mc.name),
                            WeldClass::ClassA,
                            &eff_material,
                            eff_group.clone(),
                            (*thickness_mm).max(4.0),
                            (*length_mm * 0.35).max(80.0),
                            clad_trans.clone(),
                            clad_over.clone(),
                            is_clad_mc,
                            mc_clad_note.to_string(),
                        ));
                    }
                    _ => {}
                }

                // 2. 主构件链相邻交界面的 B 类 / C 类环缝
                if idx + 1 < chain.len() {
                    let next = &chain[idx + 1];
                    let next_cls = parse_material(&next.material, None).ok();
                    let next_weldable = next_cls
                        .as_ref()
                        .is_none_or(|c| c.group != MaterialGroup::NonWeldable);

                    let mc_extra = doc.get_main_extra_meta(mc.id);
                    let next_extra = doc.get_main_extra_meta(next.id);
                    let ts_kind_mc = resolved_tubesheet_kind(&mc_extra, &mc.name);
                    let ts_kind_next = resolved_tubesheet_kind(&next_extra, &next.name);

                    let is_bolted_component = |kind: &MainComponentKind, ts_kind: &str| -> bool {
                        matches!(
                            kind,
                            MainComponentKind::EquipmentFlange { .. }
                                | MainComponentKind::FlatCover { .. }
                        ) || (matches!(kind, MainComponentKind::Tubesheet { .. })
                            && matches!(ts_kind, "夹持式" | "兼作法兰"))
                    };

                    // 法兰/平盖/夹持式管板/兼作法兰管板 与 相邻法兰/平盖/夹持式管板 之间均为螺栓连接界面（非焊接接头）
                    let is_bolted_interface = (is_bolted_component(&mc.kind, ts_kind_mc)
                        && is_bolted_component(&next.kind, ts_kind_next))
                        || (matches!(mc.kind, MainComponentKind::Tubesheet { .. })
                            && ts_kind_mc == "夹持式"
                            && matches!(
                                next.kind,
                                MainComponentKind::EquipmentFlange { .. }
                                    | MainComponentKind::FlatCover { .. }
                                    | MainComponentKind::Gasket { .. }
                            ))
                        || (matches!(next.kind, MainComponentKind::Tubesheet { .. })
                            && ts_kind_next == "夹持式"
                            && matches!(
                                mc.kind,
                                MainComponentKind::EquipmentFlange { .. }
                                    | MainComponentKind::FlatCover { .. }
                                    | MainComponentKind::Gasket { .. }
                            ));

                    if next_weldable && !is_bolted_interface {
                        let (next_eff_mat, next_eff_grp, next_trans, next_over, next_clad) =
                            next_cls.as_ref().map_or_else(
                                || (next.material.clone(), eff_group.clone(), None, None, false),
                                |c| resolve_component_weld_material(doc, next, c),
                            );
                        let (joint_mat, joint_grp, joint_trans, joint_over, joint_clad) =
                            if is_clad_mc {
                                (
                                    eff_material.clone(),
                                    eff_group.clone(),
                                    clad_trans.clone(),
                                    clad_over.clone(),
                                    true,
                                )
                            } else if next_clad {
                                (next_eff_mat, next_eff_grp, next_trans, next_over, true)
                            } else {
                                (eff_material.clone(), eff_group.clone(), None, None, false)
                            };

                        let dia = mc.kind.end_diameter_mm().min(next.kind.end_diameter_mm());
                        let thk = main_wall_thickness_mm(&mc.kind)
                            .min(main_wall_thickness_mm(&next.kind))
                            .max(6.0);
                        let circ = PI * (dia + thk);
                        if circ > 1.0 {
                            if pv_model::is_skirt_nested_bottom_head(Some(mc), next)
                                || pv_model::is_skirt_nested_bottom_head(Some(next), mc)
                            {
                                seams.push(WeldSeamRecord {
                                    id: format!("W-{seq:03}"),
                                    name: format!("{}-{} 裙座搭接E类角焊缝", mc.name, next.name),
                                    weld_class: WeldClass::ClassE,
                                    material: joint_mat,
                                    material_group: joint_grp,
                                    thickness_mm: thk,
                                    length_mm: circ,
                                    groove_type: GrooveType::FilletDouble,
                                    primary_process: WeldProcess::Smaw,
                                    uses_gtaw_root: false,
                                    requires_back_purge: false,
                                    clad_transition_consumable_tag: joint_trans,
                                    clad_overlay_consumable_tag: joint_over,
                                    requires_100pct_clad_pt: joint_clad,
                                    seam_process_note: String::new(),
                                });
                                seq += 1;
                            } else {
                                let is_c_class = matches!(
                                    mc.kind,
                                    MainComponentKind::EquipmentFlange { .. }
                                        | MainComponentKind::Tubesheet { .. }
                                        | MainComponentKind::FlatCover { .. }
                                ) || matches!(
                                    next.kind,
                                    MainComponentKind::EquipmentFlange { .. }
                                        | MainComponentKind::Tubesheet { .. }
                                        | MainComponentKind::FlatCover { .. }
                                );
                                let wclass = if is_c_class {
                                    WeldClass::ClassC
                                } else {
                                    WeldClass::ClassB
                                };
                                let mut note = if joint_clad {
                                    "复合板复层100%PT".to_string()
                                } else {
                                    String::new()
                                };
                                if matches!(mc.kind, MainComponentKind::Tubesheet { .. }) {
                                    note.push_str(&format!(" {}管板接头", ts_kind_mc));
                                }
                                if matches!(next.kind, MainComponentKind::Tubesheet { .. }) {
                                    note.push_str(&format!(" {}管板接头", ts_kind_next));
                                }
                                seams.push(make_butt_seam_ex(
                                    &mut seq,
                                    format!("{}-{} 环缝", mc.name, next.name),
                                    wclass,
                                    &joint_mat,
                                    joint_grp,
                                    thk,
                                    circ,
                                    joint_trans,
                                    joint_over,
                                    joint_clad,
                                    note.trim().to_string(),
                                ));
                            }
                        }
                    }
                }

                // 3. 附属件 D 类、E 类及管头焊缝
                let parent_di = mc.kind.end_diameter_mm();
                let parent_thk = main_wall_thickness_mm(&mc.kind);
                for att in &mc.attachments {
                    let att_cls = parse_material_or_unknown(&att.material, att.density_kg_m3);
                    match &att.kind {
                        AttachmentKind::Nozzle {
                            dn_mm,
                            wall_thickness_mm,
                            has_repad,
                            ..
                        } => {
                            let pipe_od = dn_mm + 2.0 * wall_thickness_mm;
                            let noz_circ = PI * pipe_od;
                            let is_ss = att_cls.group == MaterialGroup::StainlessSteel
                                || att_cls.group.is_clad();
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("接管 {} D类主焊缝", att.name),
                                weld_class: WeldClass::ClassD,
                                material: att_cls.normalized_grade.clone(),
                                material_group: att_cls.group.clone(),
                                thickness_mm: (*wall_thickness_mm).max(parent_thk * 0.7),
                                length_mm: noz_circ,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: if is_ss {
                                    WeldProcess::Gtaw
                                } else {
                                    WeldProcess::Smaw
                                },
                                uses_gtaw_root: true,
                                requires_back_purge: is_ss,
                                clad_transition_consumable_tag: clad_trans.clone(),
                                clad_overlay_consumable_tag: clad_over.clone(),
                                requires_100pct_clad_pt: is_clad_mc,
                                seam_process_note: if is_clad_mc {
                                    "复合板壳体开孔接管100%PT".to_string()
                                } else {
                                    String::new()
                                },
                            });
                            seq += 1;

                            if *has_repad {
                                // 补强圈内外两圈角焊缝（内圈 π·do + 外圈 π·(1.55·do)）
                                let repad_len = PI * pipe_od + PI * (pipe_od * 1.55);
                                seams.push(WeldSeamRecord {
                                    id: format!("W-{seq:03}"),
                                    name: format!("接管 {} 补强圈内外角焊缝", att.name),
                                    weld_class: WeldClass::ClassD,
                                    material: att_cls.normalized_grade,
                                    material_group: att_cls.group,
                                    thickness_mm: parent_thk.min(16.0),
                                    length_mm: repad_len,
                                    groove_type: GrooveType::FilletSingle,
                                    primary_process: WeldProcess::Smaw,
                                    uses_gtaw_root: false,
                                    requires_back_purge: false,
                                    clad_transition_consumable_tag: None,
                                    clad_overlay_consumable_tag: None,
                                    requires_100pct_clad_pt: false,
                                    seam_process_note: String::new(),
                                });
                                seq += 1;
                            }
                        }
                        AttachmentKind::Saddle {
                            wrap_angle_deg,
                            width_mm,
                            ..
                        } => {
                            // 垫板周圈 + 腹板筋板角焊缝估算
                            let arc_len = (parent_di * 0.5) * wrap_angle_deg.to_radians();
                            let weld_len = 2.0 * (arc_len + *width_mm) + arc_len * 2.0;
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 垫板及腹板E类角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 10.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletSingle,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::SupportLug { count, .. } => {
                            // 单个耳座底板与双筋板焊缝约 1200mm
                            let weld_len = f64::from(*count) * 1200.0;
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} E类支座角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 10.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::StiffeningRing { thickness_mm, .. } => {
                            let ring_circ = PI * (parent_di + 2.0 * parent_thk);
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} E类双面角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: *thickness_mm,
                                length_mm: ring_circ,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::TubeBundle {
                            bundle_kind,
                            tube_od_mm,
                            ..
                        } => {
                            // 直接读取 M1.3 生成的 InstancedTubeBatch.instances.len() 真实直管腿数
                            let leg_count = scene
                                .instanced_batches
                                .iter()
                                .find(|b| b.node_id == att.id)
                                .map(|b| b.instances.len())
                                .unwrap_or(0);
                            if leg_count > 0 {
                                // 固定管板：每根管双端焊（×2）；U形管：每根管腿单端焊于管板（×1）
                                let ends_per_leg = match bundle_kind {
                                    TubeBundleKind::FixedTubesheet => 2.0,
                                    TubeBundleKind::UTube => 1.0,
                                };
                                let total_tube_weld_len =
                                    (leg_count as f64) * ends_per_leg * PI * *tube_od_mm;
                                seams.push(WeldSeamRecord {
                                    id: format!("W-{seq:03}"),
                                    name: format!(
                                        "{} 管头焊缝({}腿×{:.0}端)",
                                        att.name, leg_count, ends_per_leg
                                    ),
                                    weld_class: WeldClass::TubeToTubesheet,
                                    material: att_cls.normalized_grade,
                                    material_group: att_cls.group,
                                    thickness_mm: 3.0,
                                    length_mm: total_tube_weld_len,
                                    groove_type: GrooveType::FilletSingle,
                                    primary_process: WeldProcess::Gtaw,
                                    uses_gtaw_root: true,
                                    requires_back_purge: false,
                                    clad_transition_consumable_tag: None,
                                    clad_overlay_consumable_tag: None,
                                    requires_100pct_clad_pt: false,
                                    seam_process_note: if has_floating_head {
                                        "浮头可抽芯换热管头焊缝(需试压环试压)".to_string()
                                    } else {
                                        String::new()
                                    },
                                });
                                seq += 1;
                            }
                        }
                        AttachmentKind::SphereColumns {
                            count,
                            column_od_mm,
                            ..
                        } => {
                            let weld_len = f64::from(*count) * PI * *column_od_mm;
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 支柱E类角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 14.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::Platform {
                            sweep_angle_deg, ..
                        } => {
                            // 平台支耳与壳体连接 E 类角焊缝（按每 30° 一对支耳估算）
                            let brackets = ((sweep_angle_deg / 30.0).ceil() as u32).max(2);
                            let weld_len = f64::from(brackets) * 400.0;
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 支耳E类角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 8.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::Ladder {
                            start_elevation_mm,
                            end_elevation_mm,
                            ..
                        } => {
                            let span = (end_elevation_mm - start_elevation_mm).abs().max(1000.0);
                            let clips = ((span / 1500.0).ceil() as u32).max(2);
                            let weld_len = f64::from(clips) * 240.0;
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 梯架支耳E类角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 6.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletSingle,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::PreWeldClip {
                            count,
                            clip_width_mm,
                            clip_height_mm,
                            ..
                        } => {
                            let weld_len =
                                f64::from(*count) * 2.0 * (*clip_width_mm + *clip_height_mm);
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 预焊件E类角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 8.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::SupportLeg {
                            count,
                            section_size_mm,
                            ..
                        } => {
                            let weld_len = f64::from(*count) * (*section_size_mm * 5.0);
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 支腿E类角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 10.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::LiftingLug {
                            count,
                            projection_mm,
                            ..
                        } => {
                            let weld_len = f64::from(*count) * (*projection_mm * 4.5);
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 吊耳E类承重角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 12.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: true,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::SightGlass { dn_mm, .. } => {
                            let weld_len = PI * (*dn_mm + 20.0);
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("视镜 {} D类接管焊缝", att.name),
                                weld_class: WeldClass::ClassD,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 10.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: WeldProcess::Gtaw,
                                uses_gtaw_root: true,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::TowerInternal {
                            layer_count,
                            diameter_mm,
                            ..
                        } => {
                            // 塔盘/填料支承圈内壁 E 类间断角焊缝
                            let weld_len = f64::from(*layer_count) * PI * *diameter_mm * 0.4;
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 支承圈E类角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 6.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletSingle,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::NameplateAndGround { has_ground_lug, .. } => {
                            let weld_len = if *has_ground_lug { 420.0 } else { 320.0 };
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 支架及接地极E类角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 5.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletSingle,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::LevelGauge { dn_mm, .. } => {
                            // 上下两根引出管 D 类角焊缝
                            let weld_len = 2.0 * PI * (*dn_mm + 10.0);
                            let is_ss = att_cls.group == MaterialGroup::StainlessSteel
                                || att_cls.group.is_clad();
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("液位计 {} 上下引出管D类焊缝", att.name),
                                weld_class: WeldClass::ClassD,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 8.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: WeldProcess::Gtaw,
                                uses_gtaw_root: true,
                                requires_back_purge: is_ss,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::Handhole { dn_mm, .. } => {
                            let weld_len = PI * (*dn_mm + 16.0);
                            let is_ss = att_cls.group == MaterialGroup::StainlessSteel
                                || att_cls.group.is_clad();
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("手孔 {} D类接管焊缝", att.name),
                                weld_class: WeldClass::ClassD,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: parent_thk.clamp(8.0, 18.0),
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: if is_ss {
                                    WeldProcess::Gtaw
                                } else {
                                    WeldProcess::Smaw
                                },
                                uses_gtaw_root: true,
                                requires_back_purge: is_ss,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::InsulationSupportRing {
                            ring_count,
                            ring_thickness_mm,
                            ..
                        } => {
                            // 保温支承圈间断角焊缝（约 40% 周长）
                            let weld_len =
                                f64::from(*ring_count) * PI * (parent_di + 2.0 * parent_thk) * 0.4;
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} E类间断角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: (*ring_thickness_mm).max(5.0),
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletSingle,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::HelicalStrake {
                            height_mm,
                            pitch_mm,
                            starts,
                            thickness_mm,
                            ..
                        } => {
                            let turns = (*height_mm / (*pitch_mm).max(500.0)).max(0.25);
                            let r_shell = (parent_di + 2.0 * parent_thk) * 0.5;
                            let single_len = height_mm.hypot(turns * 2.0 * PI * r_shell);
                            let weld_len = 2.0 * f64::from((*starts).max(1)) * single_len;
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} E类双面螺旋角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: (*thickness_mm).max(6.0),
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::InternalBaffleOrPipe {
                            size_mm,
                            thickness_mm,
                            ..
                        } => {
                            let weld_len = (*size_mm * 2.5).max(300.0);
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 壳内E类角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: (*thickness_mm).max(6.0),
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletSingle,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::BracketSupport {
                            count,
                            base_width_mm,
                            ..
                        } => {
                            let weld_len = f64::from(*count) * (*base_width_mm * 4.5);
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 支承式支座E类角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 10.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::SafetyReliefDevice { dn_mm, .. }
                        | AttachmentKind::BreatherAndArrestor { dn_mm, .. }
                        | AttachmentKind::DrainAndVentSet { dn_mm, .. } => {
                            let weld_len = PI * (*dn_mm + 12.0);
                            let is_ss = att_cls.group == MaterialGroup::StainlessSteel
                                || att_cls.group.is_clad();
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 接管D类焊缝", att.name),
                                weld_class: WeldClass::ClassD,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: parent_thk.clamp(6.0, 14.0),
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: if is_ss {
                                    WeldProcess::Gtaw
                                } else {
                                    WeldProcess::Smaw
                                },
                                uses_gtaw_root: true,
                                requires_back_purge: is_ss,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::ExternalJacketOrCoil {
                            jacket_length_mm,
                            wall_thickness_mm,
                            coil_pitch_mm,
                            ..
                        } => {
                            let turns = (jacket_length_mm / coil_pitch_mm.max(120.0))
                                .ceil()
                                .max(2.0);
                            let weld_len = turns * 2.0 * PI * (parent_di + 2.0 * parent_thk);
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 夹套/半管C/E类连续角焊缝", att.name),
                                weld_class: WeldClass::ClassC,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: (*wall_thickness_mm).max(6.0),
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletSingle,
                                primary_process: WeldProcess::Gmaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::AgitatorAssembly {
                            shaft_diameter_mm, ..
                        } => {
                            // 顶置搅拌安装法兰与封头连接 D 类焊缝
                            let weld_len = PI * (*shaft_diameter_mm * 3.6);
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 安装口D类焊缝", att.name),
                                weld_class: WeldClass::ClassD,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 12.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletDouble,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: true,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                        AttachmentKind::CustomPart {
                            shape,
                            is_purchased,
                            ..
                        } => {
                            if !*is_purchased {
                                let ext = shape.bounding_extents_mm();
                                let weld_len = (ext[0] + ext[1]).clamp(120.0, 2400.0);
                                seams.push(WeldSeamRecord {
                                    id: format!("W-{seq:03}"),
                                    name: format!("{} 自定义非标件E类角焊缝", att.name),
                                    weld_class: WeldClass::ClassE,
                                    material: att_cls.normalized_grade,
                                    material_group: att_cls.group,
                                    thickness_mm: 6.0,
                                    length_mm: weld_len,
                                    groove_type: GrooveType::FilletSingle,
                                    primary_process: WeldProcess::Smaw,
                                    uses_gtaw_root: false,
                                    requires_back_purge: false,
                                    clad_transition_consumable_tag: None,
                                    clad_overlay_consumable_tag: None,
                                    requires_100pct_clad_pt: false,
                                    seam_process_note: String::new(),
                                });
                                seq += 1;
                            }
                        }
                        AttachmentKind::CathodicAnode { count, .. } => {
                            // 阳极支架铁脚壳内 E 类角焊缝
                            let weld_len = f64::from(*count) * 160.0;
                            seams.push(WeldSeamRecord {
                                id: format!("W-{seq:03}"),
                                name: format!("{} 支架E类角焊缝", att.name),
                                weld_class: WeldClass::ClassE,
                                material: att_cls.normalized_grade,
                                material_group: att_cls.group,
                                thickness_mm: 5.0,
                                length_mm: weld_len,
                                groove_type: GrooveType::FilletSingle,
                                primary_process: WeldProcess::Smaw,
                                uses_gtaw_root: false,
                                requires_back_purge: false,
                                clad_transition_consumable_tag: None,
                                clad_overlay_consumable_tag: None,
                                requires_100pct_clad_pt: false,
                                seam_process_note: String::new(),
                            });
                            seq += 1;
                        }
                    }
                }
            }
        }

        Ok(seams)
    }
}

fn parse_material_or_unknown(raw: &str, density_kg_m3: f64) -> MaterialClassification {
    parse_material(raw, None).unwrap_or_else(|_| MaterialClassification {
        normalized_grade: raw.to_string(),
        group: MaterialGroup::UnknownMaterial(raw.to_string()),
        weld_metal_density_kg_m3: if density_kg_m3 > 100.0 {
            density_kg_m3
        } else {
            0.0
        },
    })
}

#[allow(clippy::too_many_arguments)]
fn make_butt_seam_ex(
    seq: &mut u32,
    name: String,
    weld_class: WeldClass,
    material: &str,
    material_group: MaterialGroup,
    thickness_mm: f64,
    length_mm: f64,
    clad_transition_consumable_tag: Option<String>,
    clad_overlay_consumable_tag: Option<String>,
    requires_100pct_clad_pt: bool,
    seam_process_note: String,
) -> WeldSeamRecord {
    let id = format!("W-{:03}", *seq);
    *seq += 1;
    let groove_type = if thickness_mm <= 6.0 {
        GrooveType::SquareI
    } else if thickness_mm <= 24.0 {
        GrooveType::SingleV
    } else if thickness_mm <= 50.0 {
        GrooveType::DoubleX
    } else {
        GrooveType::DoubleU
    };
    let is_ss_or_clad = material_group == MaterialGroup::StainlessSteel || material_group.is_clad();
    let primary_process =
        if thickness_mm >= 10.0 && matches!(weld_class, WeldClass::ClassA | WeldClass::ClassB) {
            WeldProcess::Saw
        } else {
            WeldProcess::Smaw
        };
    let requires_back_purge = material_group == MaterialGroup::StainlessSteel;
    WeldSeamRecord {
        id,
        name,
        weld_class,
        material: material.to_string(),
        material_group,
        thickness_mm,
        length_mm,
        groove_type,
        primary_process,
        uses_gtaw_root: is_ss_or_clad || thickness_mm >= 12.0,
        requires_back_purge,
        clad_transition_consumable_tag,
        clad_overlay_consumable_tag,
        requires_100pct_clad_pt,
        seam_process_note,
    }
}

fn main_wall_thickness_mm(kind: &MainComponentKind) -> f64 {
    match kind {
        MainComponentKind::Cylinder { thickness_mm, .. }
        | MainComponentKind::EllipticalHead { thickness_mm, .. }
        | MainComponentKind::SphericalDishedHead { thickness_mm, .. }
        | MainComponentKind::ExpansionJoint { thickness_mm, .. }
        | MainComponentKind::Cone { thickness_mm, .. }
        | MainComponentKind::Gasket { thickness_mm, .. }
        | MainComponentKind::Tubesheet { thickness_mm, .. }
        | MainComponentKind::SphereShell { thickness_mm, .. }
        | MainComponentKind::FlatCover { thickness_mm, .. }
        | MainComponentKind::Skirt { thickness_mm, .. }
        | MainComponentKind::TankRoof { thickness_mm, .. } => *thickness_mm,
        MainComponentKind::TankBottom {
            plate_thickness_mm, ..
        } => *plate_thickness_mm,
        MainComponentKind::EquipmentFlange { height_mm, .. } => {
            (*height_mm * 0.25).clamp(12.0, 40.0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::{
        AssemblyPoint, LiningSpec, MainComponent, MfgStatus, Orientation, PartVisual, ProjectMeta,
        SphericalHeadKind, WorkMode,
    };

    #[test]
    fn extract_covers_skirt_dished_head_tank_and_expansion_joint() -> Result<(), FabQuoteError> {
        let doc = PvDocument {
            schema_version: 1,
            title: "WELD-ALL.pvdoc".to_string(),
            dirty: false,
            work_mode: WorkMode::Design,
            meta: ProjectMeta::default(),
            lining: LiningSpec::default(),
            assemblies: vec![AssemblyPoint {
                id: 1,
                name: "装配点1".to_string(),
                origin_mm: [0.0, 0.0, 0.0],
                orientation: Orientation::Vertical,
                custom_frame: None,
                main_chain: vec![
                    MainComponent {
                        id: 2,
                        name: "裙座1".to_string(),
                        material: "Q235B".to_string(),
                        density_kg_m3: 7850.0,
                        kind: MainComponentKind::Skirt {
                            top_diameter_mm: 3200.0,
                            bottom_diameter_mm: 3400.0,
                            thickness_mm: 16.0,
                            height_mm: 2800.0,
                            base_ring_od_mm: 3680.0,
                            base_ring_thickness_mm: 32.0,
                            anchor_bolt_count: 16,
                            anchor_bolt_size: "M48".to_string(),
                            anchor_bolt_circle_mm: 3540.0,
                            overlap_bottom_head: true,
                            chair_spec: Default::default(),
                        },
                        visual: PartVisual::default(),
                        mfg: MfgStatus::default(),
                        attachments: Vec::new(),
                    },
                    MainComponent {
                        id: 3,
                        name: "碟形底1".to_string(),
                        material: "Q345R".to_string(),
                        density_kg_m3: 7850.0,
                        kind: MainComponentKind::SphericalDishedHead {
                            head_kind: SphericalHeadKind::Torispherical,
                            inner_diameter_mm: 3200.0,
                            thickness_mm: 18.0,
                            crown_radius_mm: 2880.0,
                            knuckle_radius_mm: 320.0,
                            straight_flange_mm: 40.0,
                            flipped: true,
                            standard: "GB/T 25198-2023".to_string(),
                        },
                        visual: PartVisual::default(),
                        mfg: MfgStatus::default(),
                        attachments: Vec::new(),
                    },
                    MainComponent {
                        id: 4,
                        name: "膨胀节1".to_string(),
                        material: "S30408".to_string(),
                        density_kg_m3: 7930.0,
                        kind: MainComponentKind::ExpansionJoint {
                            inner_diameter_mm: 3200.0,
                            thickness_mm: 10.0,
                            length_mm: 600.0,
                            wave_count: 3,
                            wave_height_mm: 45.0,
                            wave_pitch_mm: 65.0,
                            ply_count: 1,
                            standard: "GB/T 16749-2018".to_string(),
                        },
                        visual: PartVisual::default(),
                        mfg: MfgStatus::default(),
                        attachments: Vec::new(),
                    },
                    MainComponent {
                        id: 5,
                        name: "常压罐底1".to_string(),
                        material: "Q235B".to_string(),
                        density_kg_m3: 7850.0,
                        kind: MainComponentKind::TankBottom {
                            diameter_mm: 3600.0,
                            plate_thickness_mm: 8.0,
                            annular_ring_thickness_mm: 10.0,
                            slope_ratio: 0.015,
                        },
                        visual: PartVisual::default(),
                        mfg: MfgStatus::default(),
                        attachments: Vec::new(),
                    },
                    MainComponent {
                        id: 6,
                        name: "常压罐顶1".to_string(),
                        material: "Q235B".to_string(),
                        density_kg_m3: 7850.0,
                        kind: MainComponentKind::TankRoof {
                            diameter_mm: 3600.0,
                            thickness_mm: 6.0,
                            rise_height_mm: 320.0,
                            roof_kind: pv_model::TankRoofKind::Cone,
                        },
                        visual: PartVisual::default(),
                        mfg: MfgStatus::default(),
                        attachments: Vec::new(),
                    },
                ],
            }],
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 20,
            standard_snapshot: None,
        };

        let scene = pv_kernel::evaluate_document(&doc);
        let seams = WeldExtractor::extract(&doc, &scene, &WeldExtractionConfig::default())?;
        assert!(
            seams
                .iter()
                .all(|s| s.length_mm > 0.0 && s.length_mm.is_finite())
        );
        assert!(seams.iter().any(|s| s.name.contains("裙座A类纵缝")));
        assert!(seams.iter().any(|s| s.name.contains("裙座分段B类环缝")));
        assert!(seams.iter().any(|s| s.name.contains("基础环E类双面角焊缝")));
        assert!(seams.iter().any(|s| s.name.contains("碟形底1 A类拼板焊缝")));
        assert!(
            seams
                .iter()
                .any(|s| s.name.contains("膨胀节1 短接管A类纵缝"))
        );
        assert!(
            seams
                .iter()
                .any(|s| s.name.contains("常压罐底1 罐底板拼接及大角焊缝"))
        );
        assert!(
            seams
                .iter()
                .any(|s| s.name.contains("常压罐顶1 罐顶瓜瓣及包边角焊缝"))
        );
        Ok(())
    }

    #[test]
    fn test_clad_and_tubesheet_kind_weld_rules() -> Result<(), FabQuoteError> {
        // 去除管板侧垫片使设备法兰2直连固定管板1，确保真实检验螺栓夹持分支
        let mut doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let chain = &mut doc.assemblies[0].main_chain;
        chain.retain(|m| !matches!(m.kind, MainComponentKind::Gasket { .. }));
        let ts_idx = chain
            .iter()
            .position(|m| matches!(m.kind, MainComponentKind::Tubesheet { .. }))
            .ok_or_else(|| FabQuoteError::InvalidParameter("缺管板".into()))?;
        let (first_ts, ts_name, flange_name) = (
            chain[ts_idx].id,
            chain[ts_idx].name.clone(),
            chain[ts_idx - 1].name.clone(),
        );
        let scene = pv_kernel::evaluate_document(&doc);

        // 基线（固定式）：直连法兰侧必生 C 类环缝
        let seams_base = WeldExtractor::extract(&doc, &scene, &WeldExtractionConfig::default())?;
        assert!(seams_base.iter().any(|s| s.weld_class == WeldClass::ClassC
            && s.name.contains(&flange_name)
            && s.name.contains(&ts_name)));

        // 1) 夹持式 / 2) 兼作法兰：法兰侧零焊缝，壳体侧保留带对应注解的 C 类环缝
        for (kind, note_key) in [("夹持式", "夹持式管板接头"), ("兼作法兰", "兼作法兰管板")]
        {
            let mut meta = doc.get_main_extra_meta(first_ts);
            meta.tubesheet_kind = kind.to_string();
            doc.set_main_extra_meta(first_ts, &meta);
            let seams = WeldExtractor::extract(&doc, &scene, &WeldExtractionConfig::default())?;
            assert!(
                !seams
                    .iter()
                    .any(|s| s.name.contains(&flange_name) && s.name.contains(&ts_name))
            );
            assert!(seams.iter().any(
                |s| s.weld_class == WeldClass::ClassC && s.seam_process_note.contains(note_key)
            ));
        }
        Ok(())
    }
}
