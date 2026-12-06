//! 附件枚举解耦与旧档无损迁移（第 2C 批：铭牌支架 / 静电接地板彻底独立）
//!
//! 本模块承载两类内容：
//! 1. 从 `attachments.rs` 拆出的通用小枚举（`AxialDatum` / `SafetyReliefKind` / `JacketKind`），
//!    对外仍通过 `pv_model::*` 路径 re-export，旧代码零改动；
//! 2. 独立附件变体的 serde 默认值、三端（3D / BOM / DXF）统一尺寸真值常量，
//!    以及旧 `.pvdoc` / `.ghpv` 中 `NameplateAndGround` 组合节点的无损自动迁移。
//!
//! 迁移铁律：旧档加载后一律拆为「1 个独立铭牌支架 + （有接地时）1 个独立静电接地板」，
//! 保留原节点 ID、材质与位置语义，严禁丢弃任何历史附件。

use crate::attachment_std_fields::AttachmentExtraSpec;
use crate::document::{MainComponent, PvDocument};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 判断当前主构件是否为套入前一件裙座顶部搭接焊的下封头（切线位于裙座顶标高）
///
/// （自 `document.rs` 迁入，经 `pv_model::is_skirt_nested_bottom_head` 保持旧路径）
#[must_use]
pub fn is_skirt_nested_bottom_head(prev: Option<&MainComponent>, curr: &MainComponent) -> bool {
    let prev_is_overlap_skirt = matches!(
        prev.map(|m| &m.kind),
        Some(crate::MainComponentKind::Skirt {
            overlap_bottom_head: true,
            ..
        })
    );
    let curr_is_bottom_head = matches!(
        curr.kind,
        crate::MainComponentKind::EllipticalHead { flipped: true, .. }
            | crate::MainComponentKind::SphericalDishedHead { flipped: true, .. }
    );
    prev_is_overlap_skirt && curr_is_bottom_head
}

/// 附属件轴向定位基准（参考底模「定位基准」：距起始位置 / 封头切线）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum AxialDatum {
    /// 轴向偏移相对父主构件起点（默认）
    #[default]
    ComponentStart,
    /// 轴向偏移相对所在封头切线（立式下封头切线 EL0）
    HeadTangent,
}

impl AxialDatum {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ComponentStart => "父构件起点",
            Self::HeadTangent => "封头切线",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 2] = [Self::ComponentStart, Self::HeadTangent];
}

/// 安全泄放装置型式（TSG 21-2016 / GB/T 12243 / GB/T 567）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum SafetyReliefKind {
    /// 弹簧全启式安全阀
    #[default]
    SafetyValve,
    /// 爆破片装置
    RuptureDisc,
    /// 爆破片 + 安全阀串联组合
    ValveAndDisc,
}

impl SafetyReliefKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SafetyValve => "安全阀",
            Self::RuptureDisc => "爆破片装置",
            Self::ValveAndDisc => "安全阀+爆破片",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 3] = [Self::SafetyValve, Self::RuptureDisc, Self::ValveAndDisc];
}

/// 容器外夹套 / 盘管型式（NB/T 47003.1 / HG/T 20583）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum JacketKind {
    /// 整体圆筒夹套
    #[default]
    OverallJacket,
    /// 外半管螺旋盘管
    HalfPipeCoil,
    /// 蜂窝/弥勒板夹套
    DimpleJacket,
}

impl JacketKind {
    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OverallJacket => "整体夹套",
            Self::HalfPipeCoil => "外半管盘管",
            Self::DimpleJacket => "蜂窝夹套",
        }
    }

    /// 全部选项
    pub const ALL: [Self; 3] = [Self::OverallJacket, Self::HalfPipeCoil, Self::DimpleJacket];
}

/// 解析参考底模「角度表达式」：方位角以 `*` 分隔（也接受 `,` `，` `、` 与空白），如 `160*200*240*280`。
///
/// 空串返回空列表（表示按数量均布）；每个角度须为 [0, 360) 内的有限数且互不重复，最多 360 个。
pub fn parse_azimuth_expression(expr: &str) -> Result<Vec<f64>, String> {
    let mut out: Vec<f64> = Vec::new();
    for tok in expr
        .split(|c: char| c == '*' || c == ',' || c == '，' || c == '、' || c.is_whitespace())
        .filter(|s| !s.is_empty())
    {
        let a: f64 = tok
            .parse()
            .map_err(|_| format!("「{tok}」不是有效的角度数值"))?;
        if !a.is_finite() || !(0.0..360.0).contains(&a) {
            return Err(format!("方位角 {tok}° 须在 0~360°（不含 360°）范围内"));
        }
        if out.iter().any(|b| (b - a).abs() < 0.01) {
            return Err(format!("方位角 {tok}° 重复"));
        }
        out.push(a);
        if out.len() > 360 {
            return Err("方位角数量不得超过 360 个".to_string());
        }
    }
    Ok(out)
}

/// 把方位角列表格式化回参考底模「角度表达式」（`*` 分隔，整数不带小数）
#[must_use]
pub fn format_azimuth_expression(azimuths_deg: &[f64]) -> String {
    azimuths_deg
        .iter()
        .map(|a| {
            if (a - a.round()).abs() < 1e-9 {
                format!("{a:.0}")
            } else {
                format!("{a}")
            }
        })
        .collect::<Vec<_>>()
        .join("*")
}

// ---------------------------------------------------------------------------
// 铭牌支架 / 静电接地板三端统一尺寸真值（3D 几何、BOM、DXF 节点详图共用同一常量，
// 消除历史「200×175 vs 210×140 vs 110×50」三套尺寸打架）
// ---------------------------------------------------------------------------

/// 铭牌支架立板宽度（mm，可选标准幅面 200×140 / 210×140，默认取 200）
pub const NAMEPLATE_BRACKET_PLATE_WIDTH_MM: f64 = 200.0;
/// 铭牌支架立板高度（mm）
pub const NAMEPLATE_BRACKET_PLATE_HEIGHT_MM: f64 = 140.0;
/// 铭牌支架外伸自动值 = 保温厚度 + 40 焊脚余量（mm）
pub const NAMEPLATE_BRACKET_WELD_CLEARANCE_MM: f64 = 40.0;
/// 铭牌支架外伸上限（mm，超过按夹持值生成）
pub const NAMEPLATE_BRACKET_STANDOFF_MAX_MM: f64 = 260.0;
/// 挂装铭牌片宽（mm，TSG 21-2016 常规幅面）
pub const NAMEPLATE_PLATE_WIDTH_MM: f64 = 180.0;
/// 挂装铭牌片高（mm）
pub const NAMEPLATE_PLATE_HEIGHT_MM: f64 = 168.0;
/// 挂装铭牌片厚（mm）
pub const NAMEPLATE_PLATE_THICKNESS_MM: f64 = 1.5;

/// 静电接地板有效伸出长度（mm，保温型大型设备，SH/T 3097-2017 4.4.4d）
pub const GROUND_LUG_EFFECTIVE_LEN_INSULATED_MM: f64 = 110.0;
/// 静电接地板有效伸出长度（mm，小型设备，SH/T 3097-2017 4.4.4d）
pub const GROUND_LUG_EFFECTIVE_LEN_BARE_MM: f64 = 60.0;
/// 静电接地板板宽（mm，SH/T 3097-2017 4.4.4d：截面不宜小于 50×10）
pub const GROUND_LUG_PLATE_WIDTH_MM: f64 = 50.0;
/// 静电接地板板厚（mm）
pub const GROUND_LUG_PLATE_THICKNESS_MM: f64 = 10.0;
/// 静电接地板接地螺栓规格（SH/T 3097-2017 4.4.4e 要求不应小于 M10；×30 安装长度为工程核定值）
pub const GROUND_LUG_BOLT_SPEC: &str = "M10×30";
/// 静电接地板螺栓孔直径（mm，φ11 配 M10 螺栓，双孔为工程核定值）
pub const GROUND_LUG_BOLT_HOLE_DIA_MM: f64 = 11.0;
/// 旧组合节点中接地板相对铭牌的默认轴向退让（mm，迁移兜底值）
pub const LEGACY_GROUND_LUG_Z_BACKOFF_MM: f64 = 220.0;
/// 大设备判定阈值：设备最大直径 ≥ 2.5 m 或容积 ≥ 50 m³ 时接地板不少于 2 处
pub const GROUND_LUG_LARGE_DIA_MM: f64 = 2500.0;
/// 大设备判定阈值（容积，m³）
pub const GROUND_LUG_LARGE_VOLUME_M3: f64 = 50.0;

/// 独立铭牌支架变体：铭牌幅面宽度 serde 默认值
#[must_use]
pub fn default_nameplate_plate_width_mm() -> f64 {
    NAMEPLATE_BRACKET_PLATE_WIDTH_MM
}

/// 独立铭牌支架变体：铭牌幅面高度 serde 默认值
#[must_use]
pub fn default_nameplate_plate_height_mm() -> f64 {
    NAMEPLATE_BRACKET_PLATE_HEIGHT_MM
}

/// 独立静电接地板变体：数量 serde 默认值（不少于 2 处）
#[must_use]
pub fn default_ground_lug_count() -> u32 {
    2
}

/// 独立静电接地板变体：有效伸出长度 serde 默认值（保温型 110 mm）
#[must_use]
pub fn default_ground_lug_effective_length_mm() -> f64 {
    GROUND_LUG_EFFECTIVE_LEN_INSULATED_MM
}

/// 独立静电接地板变体：板宽 serde 默认值
#[must_use]
pub fn default_ground_lug_plate_width_mm() -> f64 {
    GROUND_LUG_PLATE_WIDTH_MM
}

/// 独立静电接地板变体：板厚 serde 默认值
#[must_use]
pub fn default_ground_lug_plate_thickness_mm() -> f64 {
    GROUND_LUG_PLATE_THICKNESS_MM
}

/// 独立静电接地板变体：接地螺栓规格 serde 默认值
#[must_use]
pub fn default_ground_lug_bolt_spec() -> String {
    GROUND_LUG_BOLT_SPEC.to_string()
}

/// 由保温厚度推导铭牌支架外伸（保温厚度 + 40 焊脚余量，夹持至 260 mm 上限）
#[must_use]
pub fn nameplate_standoff_from_insulation(insulation_thickness_mm: f64) -> f64 {
    (insulation_thickness_mm.max(0.0) + NAMEPLATE_BRACKET_WELD_CLEARANCE_MM)
        .min(NAMEPLATE_BRACKET_STANDOFF_MAX_MM)
}

/// 旧组合节点迁移时的接地板数量推导（与历史几何规则严格同源，保证几何零漂移）：
/// `extra.ground_lug_count > 0` 时取覆写值；否则按同装配链最大直径 / 容积判定大设备
/// （≥2.5 m 或 ≥50 m³ 时 `max(2, 圆周每 30 m 一处)`），小设备 1 处。
#[must_use]
fn legacy_ground_lug_count(extra: &AttachmentExtraSpec, max_dia_mm: f64, est_vol_m3: f64) -> u32 {
    if extra.ground_lug_count > 0 {
        return extra.ground_lug_count;
    }
    let is_large =
        max_dia_mm >= GROUND_LUG_LARGE_DIA_MM || est_vol_m3 >= GROUND_LUG_LARGE_VOLUME_M3;
    if !is_large {
        1
    } else {
        ((std::f64::consts::PI * max_dia_mm) / 30_000.0)
            .ceil()
            .max(2.0) as u32
    }
}

/// 汇总某主构件附件链推导旧档接地板数量所需的设备最大直径与估算容积
fn chain_geometry(doc: &PvDocument, mc_id: u64) -> (f64, f64) {
    let mut max_dia_mm = 0.0_f64;
    let mut est_vol_m3 = 0.0_f64;
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            max_dia_mm = max_dia_mm.max(mc.kind.end_diameter_mm());
            if mc.id != mc_id {
                continue;
            }
            use crate::MainComponentKind as K;
            match &mc.kind {
                K::Cylinder {
                    inner_diameter_mm,
                    length_mm,
                    ..
                } => {
                    let r_m = inner_diameter_mm / 2000.0;
                    est_vol_m3 += std::f64::consts::PI * r_m * r_m * (length_mm / 1000.0);
                }
                K::Cone {
                    d1_mm,
                    d2_mm,
                    length_mm,
                    ..
                } => {
                    let r_m = (d1_mm + d2_mm) / 4000.0;
                    est_vol_m3 += std::f64::consts::PI * r_m * r_m * (length_mm / 1000.0);
                }
                K::SphereShell {
                    inner_diameter_mm, ..
                } => {
                    let r_m = inner_diameter_mm / 2000.0;
                    est_vol_m3 += (4.0 / 3.0) * std::f64::consts::PI * r_m.powi(3);
                }
                _ => {}
            }
        }
    }
    (max_dia_mm, est_vol_m3)
}

/// 清除旧节点侧表键中已被独立变体显式承载的串台字段（保温退让 / 接地数量 / 接地独立标高）
fn strip_legacy_extra_keys(meta: &mut crate::ProjectMeta, node_id: u64) {
    let key = format!("__att_extra.{node_id}");
    let Some(raw) = meta.extra_params.get(&key) else {
        return;
    };
    let Ok(mut parsed) = serde_json::from_str::<AttachmentExtraSpec>(raw) else {
        return;
    };
    parsed.insulation_gap_mm = 0.0;
    parsed.ground_lug_count = 0;
    parsed.ground_independent_z_mm = 0.0;
    if parsed.is_empty() {
        meta.extra_params.remove(&key);
    } else if let Ok(json) = serde_json::to_string(&parsed) {
        meta.extra_params.insert(key, json);
    }
}

/// 旧 `.pvdoc` / `.ghpv` 加载后的铭牌与接地板无损自动迁移（幂等）。
///
/// 遇到旧 `NameplateAndGround` 组合节点时：
/// 1. 原节点就地改写为独立 [`crate::AttachmentKind::NameplateBracket`]（保留原 ID / 名称 / 材质 / 外观）；
/// 2. 原节点带静电接地（`has_ground_lug` 或侧表接地键任一命中）时，紧随其后插入 1 个
///    独立 [`crate::AttachmentKind::GroundLug`] 新节点：
///    - 轴向位置优先读侧表 `ground_independent_z_mm`，否则按旧几何规则 `铭牌位置 - 220 mm`；
///    - 数量与历史几何规则严格同源（见 [`legacy_ground_lug_count`]），保证迁移前后几何零漂移；
///    - 有效伸出长度按保温有无取 110 / 60 mm，板 50×δ10，接地螺栓 `M10×30`（双孔 φ11）。
///
/// 迁移后旧节点侧表键中的 `insulation_gap_mm` / `ground_lug_count` / `ground_independent_z_mm`
/// 三个串台字段被清空（其语义已由独立变体显式字段承载）。
pub fn migrate_legacy_attachments(doc: &mut PvDocument) {
    // 第一遍（只读）：收集全部旧组合节点的参数与所在主构件链几何，避免借用冲突
    struct LegacyNode {
        mc_id: u64,
        att_id: u64,
        axial_offset_mm: f64,
        angle_deg: f64,
        insulation_thickness_mm: f64,
        has_ground_lug: bool,
        extra: AttachmentExtraSpec,
        max_dia_mm: f64,
        est_vol_m3: f64,
    }
    let mut legacy_nodes: Vec<LegacyNode> = Vec::new();
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                let crate::AttachmentKind::NameplateAndGround {
                    axial_offset_mm,
                    angle_deg,
                    insulation_thickness_mm,
                    has_ground_lug,
                } = att.kind
                else {
                    continue;
                };
                let (max_dia_mm, est_vol_m3) = chain_geometry(doc, mc.id);
                legacy_nodes.push(LegacyNode {
                    mc_id: mc.id,
                    att_id: att.id,
                    axial_offset_mm,
                    angle_deg,
                    insulation_thickness_mm,
                    has_ground_lug,
                    extra: doc.get_attachment_extra(att.id),
                    max_dia_mm,
                    est_vol_m3,
                });
            }
        }
    }
    if legacy_nodes.is_empty() {
        return;
    }
    // 第二遍（可变）：就地改写铭牌支架并在其后插入独立接地板
    let mut next_free_id = doc.next_node_id;
    let mut migrated = false;
    for node in &legacy_nodes {
        for ap in &mut doc.assemblies {
            let Some(mc) = ap.main_chain.iter_mut().find(|m| m.id == node.mc_id) else {
                continue;
            };
            let Some(pos) = mc.attachments.iter().position(|a| a.id == node.att_id) else {
                continue;
            };
            let bracket = crate::AttachmentKind::NameplateBracket {
                axial_offset_mm: node.axial_offset_mm,
                angle_deg: node.angle_deg,
                insulation_thickness_mm: node.insulation_thickness_mm,
                plate_width_mm: default_nameplate_plate_width_mm(),
                plate_height_mm: default_nameplate_plate_height_mm(),
                // 侧表保温退让（历史串台字段）> 0 时固化为显式外伸，否则 0 = 运行时自动推导
                standoff_mm: if node.extra.insulation_gap_mm > 1.0 {
                    nameplate_standoff_from_insulation(node.extra.insulation_gap_mm)
                } else {
                    0.0
                },
                axial_datum: AxialDatum::ComponentStart,
            };
            mc.attachments[pos].kind = bracket;
            let wants_ground = node.has_ground_lug
                || node.extra.ground_lug_count > 0
                || node.extra.ground_independent_z_mm > 1.0;
            if wants_ground {
                let ground_z = if node.extra.ground_independent_z_mm > 1.0 {
                    node.extra.ground_independent_z_mm
                } else {
                    node.axial_offset_mm - LEGACY_GROUND_LUG_Z_BACKOFF_MM
                };
                let insul = node.insulation_thickness_mm.clamp(0.0, 200.0);
                let effective_len = if insul > 1.0 {
                    GROUND_LUG_EFFECTIVE_LEN_INSULATED_MM
                } else {
                    GROUND_LUG_EFFECTIVE_LEN_BARE_MM
                };
                let ground = crate::Attachment {
                    id: next_free_id,
                    name: "静电接地板".to_string(),
                    material: mc.attachments[pos].material.clone(),
                    density_kg_m3: mc.attachments[pos].density_kg_m3,
                    kind: crate::AttachmentKind::GroundLug {
                        axial_offset_mm: ground_z,
                        angle_deg: node.angle_deg,
                        count: legacy_ground_lug_count(
                            &node.extra,
                            node.max_dia_mm,
                            node.est_vol_m3,
                        ),
                        effective_length_mm: effective_len,
                        plate_width_mm: GROUND_LUG_PLATE_WIDTH_MM,
                        plate_thickness_mm: GROUND_LUG_PLATE_THICKNESS_MM,
                        bolt_spec: default_ground_lug_bolt_spec(),
                        insulation_thickness_mm: insul,
                        axial_datum: AxialDatum::ComponentStart,
                    },
                    visual: mc.attachments[pos].visual,
                    mfg: crate::MfgStatus::default(),
                };
                next_free_id += 1;
                mc.attachments.insert(pos + 1, ground);
                migrated = true;
            }
            strip_legacy_extra_keys(&mut doc.meta, node.att_id);
            break;
        }
    }
    if migrated {
        doc.next_node_id = next_free_id;
        doc.dirty = true;
    }
}

/// 管板/管束级别标签是否为「I 级」（精确匹配核）。
///
/// 修复历史缺陷：`contains("I级")` 会把 `II级` / `III级` 误判为 I 级
/// （字符串 `II级` 同样包含子串 `I级`），此处改为全串精确比对，
/// 支持罗马数字 / 中文数字 / 英文 Grade 三种写法，两侧空白忽略。
#[must_use]
pub fn tubesheet_grade_label_is_first_class(label: &str) -> bool {
    let t = label.trim();
    t.eq_ignore_ascii_case("I")
        || t.eq_ignore_ascii_case("Grade I")
        || matches!(t, "I级" | "Ⅰ级" | "I 级" | "一级")
}

/// 泄放装置供货成套模式（影响采购行项拆分与整定/爆破压力联动口径）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema, Default)]
#[serde(rename_all = "snake_case")]
pub enum ReliefSupplyMode {
    /// 未指定（旧档默认，消费端按 device_kind 推导，零语义漂移）
    #[default]
    Unspecified,
    /// 单装安全阀（只采购安全阀）
    ValveOnly,
    /// 单装爆破片（只采购爆破片）
    BurstDiscOnly,
    /// 阀+片串联成套（同一供应商成套供货，整定/爆破压力联动）
    ValveDiscSeries,
    /// 阀与片分开采购（两个采购行项）
    SeparateProcurement,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Attachment, AttachmentKind, MainComponent, MainComponentKind, PvDocument};

    /// 构造含一个筒节与一个旧组合铭牌节点的最小文档
    fn doc_with_legacy(
        ground_z: f64,
        gap_mm: f64,
        lug_count: u32,
    ) -> Result<PvDocument, Box<dyn std::error::Error>> {
        let mut doc = PvDocument {
            schema_version: 1,
            title: "迁移测试.pvdoc".to_string(),
            dirty: false,
            work_mode: crate::WorkMode::Design,
            meta: crate::ProjectMeta::default(),
            lining: crate::LiningSpec::default(),
            assemblies: Vec::new(),
            notes: Vec::new(),
            checkpoints: Vec::new(),
            standard_snapshot: None,
            next_node_id: 100,
        };
        let mut mc = MainComponent {
            id: 10,
            name: "筒体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 3000.0,
                thickness_mm: 12.0,
                length_mm: 6000.0,
            },
            attachments: Vec::new(),
            visual: Default::default(),
            mfg: Default::default(),
        };
        let np_id = doc.alloc_id();
        mc.attachments.push(Attachment {
            id: np_id,
            name: "铭牌座与接地极".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::NameplateAndGround {
                axial_offset_mm: 1200.0,
                angle_deg: 90.0,
                insulation_thickness_mm: 80.0,
                has_ground_lug: true,
            },
            visual: Default::default(),
            mfg: Default::default(),
        });
        let extra = AttachmentExtraSpec {
            ground_independent_z_mm: ground_z,
            insulation_gap_mm: gap_mm,
            ground_lug_count: lug_count,
            ..Default::default()
        };
        if !extra.is_empty() {
            doc.meta.extra_params.insert(
                format!("__att_extra.{np_id}"),
                serde_json::to_string(&extra)?,
            );
        }
        let ap = crate::AssemblyPoint {
            id: 1,
            name: "装配点1".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: crate::Orientation::Horizontal,
            custom_frame: None,
            main_chain: vec![mc],
        };
        doc.assemblies.push(ap);
        Ok(doc)
    }

    #[test]
    fn legacy_split_creates_bracket_and_ground_lug_losslessly()
    -> Result<(), Box<dyn std::error::Error>> {
        // 侧表接地独立标高 800、保温退让 158、覆写数量 3 —— 三个旧串台字段都应无损进入新变体
        let mut doc = doc_with_legacy(800.0, 158.0, 3)?;
        migrate_legacy_attachments(&mut doc);
        let mc = &doc.assemblies[0].main_chain[0];
        assert_eq!(
            mc.attachments.len(),
            2,
            "旧组合节点应拆为独立铭牌支架 + 独立静电接地板两个节点"
        );
        let bracket = &mc.attachments[0];
        let AttachmentKind::NameplateBracket {
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            plate_width_mm,
            plate_height_mm,
            standoff_mm,
            axial_datum,
        } = &bracket.kind
        else {
            return Err("第一个节点应为独立铭牌支架".into());
        };
        assert_eq!(*axial_offset_mm, 1200.0);
        assert_eq!(*angle_deg, 90.0);
        assert_eq!(*insulation_thickness_mm, 80.0);
        assert_eq!(*plate_width_mm, NAMEPLATE_BRACKET_PLATE_WIDTH_MM);
        assert_eq!(*plate_height_mm, NAMEPLATE_BRACKET_PLATE_HEIGHT_MM);
        // 旧侧表 insulation_gap_mm=158 > 1 → 固化为显式外伸（158+40=198，未触 260 上限）
        assert_eq!(*standoff_mm, 198.0);
        assert_eq!(*axial_datum, AxialDatum::ComponentStart);
        assert_eq!(bracket.id, 100, "铭牌节点必须保留原 ID");
        let ground = &mc.attachments[1];
        let AttachmentKind::GroundLug {
            axial_offset_mm,
            count,
            effective_length_mm,
            plate_width_mm,
            plate_thickness_mm,
            bolt_spec,
            insulation_thickness_mm,
            ..
        } = &ground.kind
        else {
            return Err("第二个节点应为独立静电接地板".into());
        };
        assert_eq!(*axial_offset_mm, 800.0, "接地板位置优先读旧独立标高");
        assert_eq!(*count, 3, "接地板数量优先读旧覆写值");
        assert_eq!(*effective_length_mm, GROUND_LUG_EFFECTIVE_LEN_INSULATED_MM);
        assert_eq!(*plate_width_mm, GROUND_LUG_PLATE_WIDTH_MM);
        assert_eq!(*plate_thickness_mm, GROUND_LUG_PLATE_THICKNESS_MM);
        assert_eq!(bolt_spec, GROUND_LUG_BOLT_SPEC);
        assert_eq!(*insulation_thickness_mm, 80.0);
        // 旧串台字段应从侧表清空
        let extra_after = doc.get_attachment_extra(bracket.id);
        assert!(extra_after.insulation_gap_mm <= 0.0);
        assert_eq!(extra_after.ground_lug_count, 0);
        assert!(extra_after.ground_independent_z_mm <= 0.0);
        Ok(())
    }

    #[test]
    fn legacy_without_ground_yields_bracket_only() -> Result<(), Box<dyn std::error::Error>> {
        let mut doc = doc_with_legacy(0.0, 0.0, 0)?;
        // has_ground_lug=false：不拆接地板
        doc.assemblies[0].main_chain[0].attachments[0].kind = AttachmentKind::NameplateAndGround {
            axial_offset_mm: 900.0,
            angle_deg: 0.0,
            insulation_thickness_mm: 0.0,
            has_ground_lug: false,
        };
        migrate_legacy_attachments(&mut doc);
        let mc = &doc.assemblies[0].main_chain[0];
        assert_eq!(mc.attachments.len(), 1, "无接地配置时只拆出铭牌支架");
        assert!(matches!(
            mc.attachments[0].kind,
            AttachmentKind::NameplateBracket { .. }
        ));
        if let AttachmentKind::NameplateBracket { standoff_mm, .. } = &mc.attachments[0].kind {
            assert_eq!(*standoff_mm, 0.0, "无侧表退让时外伸保持自动推导（0）");
        }
        Ok(())
    }

    #[test]
    fn legacy_ground_backoff_when_no_independent_z() -> Result<(), Box<dyn std::error::Error>> {
        let mut doc = doc_with_legacy(0.0, 0.0, 0)?;
        doc.assemblies[0].main_chain[0].attachments[0].kind = AttachmentKind::NameplateAndGround {
            axial_offset_mm: 1200.0,
            angle_deg: 90.0,
            insulation_thickness_mm: 0.0,
            has_ground_lug: true,
        };
        migrate_legacy_attachments(&mut doc);
        let mc = &doc.assemblies[0].main_chain[0];
        assert_eq!(mc.attachments.len(), 2);
        if let AttachmentKind::GroundLug {
            axial_offset_mm,
            count,
            effective_length_mm,
            ..
        } = &mc.attachments[1].kind
        {
            assert_eq!(
                *axial_offset_mm,
                1200.0 - LEGACY_GROUND_LUG_Z_BACKOFF_MM,
                "无独立标高时按旧几何规则退让 220 mm"
            );
            // 筒体 DN3000 属于大设备（≥2.5 m），且无覆写 → 数量按圆周 30 m 一处（向上取整，≥2）
            assert!(*count >= 2);
            // 无保温 → 有效伸出取无保温档
            assert_eq!(*effective_length_mm, GROUND_LUG_EFFECTIVE_LEN_BARE_MM);
        } else {
            return Err("第二个节点应为独立静电接地板".into());
        }
        Ok(())
    }

    #[test]
    fn migration_is_idempotent() -> Result<(), Box<dyn std::error::Error>> {
        let mut doc = doc_with_legacy(800.0, 158.0, 3)?;
        migrate_legacy_attachments(&mut doc);
        let snapshot_len = doc.assemblies[0].main_chain[0].attachments.len();
        migrate_legacy_attachments(&mut doc);
        assert_eq!(
            doc.assemblies[0].main_chain[0].attachments.len(),
            snapshot_len,
            "迁移必须幂等：二次迁移不得新增节点"
        );
        Ok(())
    }

    /// 参考底模「起始编号 + 编号增加值」：正向递增、反向递减与下限钳位（自 lib.rs 测试模块迁入）
    #[test]
    fn tray_number_supports_ascending_descending_and_clamps_at_zero() {
        assert_eq!(crate::tray_number(1, 1, 0), 1);
        assert_eq!(crate::tray_number(1, 1, 9), 10);
        assert_eq!(crate::tray_number(40, -1, 0), 40);
        assert_eq!(crate::tray_number(40, -1, 39), 1);
        assert_eq!(crate::tray_number(2, -1, 5), 0);
        assert_eq!(crate::tray_number(1, 2, 3), 7);
    }

    /// 参考底模「角度表达式」：`*`/逗号分隔、空串表示均布、越界/重复/非数值报错、可回写（自 lib.rs 迁入）
    #[test]
    fn azimuth_expression_parses_validates_and_round_trips() {
        assert_eq!(
            parse_azimuth_expression("160*200*240*280"),
            Ok(vec![160.0, 200.0, 240.0, 280.0])
        );
        assert_eq!(
            parse_azimuth_expression(" 0, 90，180、270 "),
            Ok(vec![0.0, 90.0, 180.0, 270.0])
        );
        assert_eq!(parse_azimuth_expression(""), Ok(Vec::new()));
        assert!(parse_azimuth_expression("90*360").is_err());
        assert!(parse_azimuth_expression("-10").is_err());
        assert!(parse_azimuth_expression("90*90").is_err());
        assert!(parse_azimuth_expression("90*abc").is_err());
        assert_eq!(format_azimuth_expression(&[160.0, 200.5]), "160*200.5");
    }

    #[test]
    fn new_variants_roundtrip_serde() -> Result<(), Box<dyn std::error::Error>> {
        let bracket = AttachmentKind::NameplateBracket {
            axial_offset_mm: 550.0,
            angle_deg: 90.0,
            insulation_thickness_mm: 80.0,
            plate_width_mm: 210.0,
            plate_height_mm: 140.0,
            standoff_mm: 0.0,
            axial_datum: AxialDatum::HeadTangent,
        };
        let json = serde_json::to_string(&bracket)?;
        let back: AttachmentKind = serde_json::from_str(&json)?;
        assert_eq!(back, bracket);
        // 省略全部带默认值的字段也应成功反序列化
        let minimal = r#"{"NameplateBracket":{"axial_offset_mm":100.0,"angle_deg":0.0,"insulation_thickness_mm":0.0}}"#;
        let parsed: AttachmentKind = serde_json::from_str(minimal)?;
        assert!(matches!(parsed, AttachmentKind::NameplateBracket { .. }));
        let lug = AttachmentKind::GroundLug {
            axial_offset_mm: 980.0,
            angle_deg: 180.0,
            count: 2,
            effective_length_mm: 110.0,
            plate_width_mm: 50.0,
            plate_thickness_mm: 10.0,
            bolt_spec: "M10×30".to_string(),
            insulation_thickness_mm: 80.0,
            axial_datum: AxialDatum::ComponentStart,
        };
        let json = serde_json::to_string(&lug)?;
        let back: AttachmentKind = serde_json::from_str(&json)?;
        assert_eq!(back, lug);
        let minimal = r#"{"GroundLug":{"axial_offset_mm":100.0,"angle_deg":0.0}}"#;
        let parsed: AttachmentKind = serde_json::from_str(minimal)?;
        if let AttachmentKind::GroundLug {
            count,
            effective_length_mm,
            bolt_spec,
            ..
        } = parsed
        {
            assert_eq!(count, 2);
            assert_eq!(effective_length_mm, GROUND_LUG_EFFECTIVE_LEN_INSULATED_MM);
            assert_eq!(bolt_spec, GROUND_LUG_BOLT_SPEC);
        } else {
            return Err("最小接地板 JSON 应带全默认值".into());
        }
        Ok(())
    }

    /// I级误判回归：contains("I级") 会把 II级/III级 误判为 I级，精确核必须区分
    #[test]
    fn tubesheet_grade_exact_match_rejects_second_and_third_class() {
        assert!(tubesheet_grade_label_is_first_class("I级"));
        assert!(tubesheet_grade_label_is_first_class(" I级 "));
        assert!(tubesheet_grade_label_is_first_class("Ⅰ级"));
        assert!(tubesheet_grade_label_is_first_class("一级"));
        assert!(tubesheet_grade_label_is_first_class("I"));
        assert!(tubesheet_grade_label_is_first_class("Grade I"));
        assert!(!tubesheet_grade_label_is_first_class("II级"));
        assert!(!tubesheet_grade_label_is_first_class("III级"));
        assert!(!tubesheet_grade_label_is_first_class("Grade II"));
        assert!(!tubesheet_grade_label_is_first_class("二级"));
        assert!(!tubesheet_grade_label_is_first_class(""));
    }
}
