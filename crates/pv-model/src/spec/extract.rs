//! DesignSpec 反提（`PvDocument → DesignSpec`）与字段级差异。
//!
//! 约定（设计 §5）：反提是**型式感知**的——换热器主壳体取最大内径圆筒（管箱筒体较小），
//! 容器/储罐合并全部圆筒段（Di 取首段、长度求和）；球罐/料仓本代不支持。
//! 反提产物所有来源一律标 `TemplateInherited{document}`（模型即事实源）。

use crate::spec::{
    DesignConditions, DesignSpec, EquipmentIdentity, EquipmentKind, HeadKind, HeadSpec, NozzleSpec,
    Provenance, ShellSpec, Sourced, SpecDiffItem, SupportKind, SupportsSpec,
};
use crate::{AttachmentKind, MainComponentKind, Orientation, PvDocument};
use std::collections::BTreeMap;

/// 反提错误
#[derive(Debug, Clone, PartialEq)]
pub enum ExtractError {
    /// 型式不在首版支持范围（球罐/料仓）
    UnsupportedKind,
    /// 主装配中没有圆筒主构件
    NoCylinder,
    /// 文档没有装配点
    NoAssembly,
}

fn from_document() -> Provenance {
    Provenance::TemplateInherited {
        template_id: "document".to_string(),
    }
}

fn doc_sourced<T>(v: T) -> Sourced<T> {
    Sourced {
        value: v,
        provenance: from_document(),
    }
}

/// 从文档反提规格。`hint` 给定时按该型式解释主壳体；None 时按启发式推断。
pub fn extract_spec(
    doc: &PvDocument,
    hint: Option<EquipmentKind>,
) -> Result<DesignSpec, ExtractError> {
    let ap = doc.assemblies.first().ok_or(ExtractError::NoAssembly)?;
    let kind = hint.or_else(|| infer_kind(doc));
    let kind = kind.ok_or(ExtractError::UnsupportedKind)?;

    // 主壳体定位与构建器共用同一约定（primary_shell_id）：管口父构件、反提参数不许两处各算
    let primary_id = primary_shell_id(doc, kind).ok_or(ExtractError::NoCylinder)?;
    let primary = ap
        .main_chain
        .iter()
        .find(|mc| mc.id == primary_id)
        .ok_or(ExtractError::NoCylinder)?;
    let (di, thk, len, shell_material) = match &primary.kind {
        MainComponentKind::Cylinder {
            inner_diameter_mm,
            thickness_mm,
            length_mm,
        } => {
            // 换热器取主壳体自身长度（管箱筒体会污染求和）；其余合并全部圆筒段（长度求和）
            let len = if kind.is_heat_exchanger() {
                *length_mm
            } else {
                ap.main_chain
                    .iter()
                    .filter_map(|mc| match &mc.kind {
                        MainComponentKind::Cylinder { length_mm, .. } => Some(*length_mm),
                        _ => None,
                    })
                    .sum::<f64>()
            };
            (
                *inner_diameter_mm,
                *thickness_mm,
                len,
                primary.material.clone(),
            )
        }
        _ => return Err(ExtractError::NoCylinder),
    };

    // 端部封头
    let heads: Vec<HeadSpec> = ap
        .main_chain
        .iter()
        .filter_map(|mc| {
            let (kind, t) = match &mc.kind {
                MainComponentKind::EllipticalHead { thickness_mm, .. } => {
                    (HeadKind::Elliptical, *thickness_mm)
                }
                MainComponentKind::SphericalDishedHead { thickness_mm, .. } => {
                    (HeadKind::SphericalDished, *thickness_mm)
                }
                MainComponentKind::FlatCover { thickness_mm, .. } => {
                    (HeadKind::Flat, *thickness_mm)
                }
                _ => return None,
            };
            Some(HeadSpec {
                kind,
                thickness_mm: doc_sourced(t),
                material: doc_sourced(mc.material.clone()),
            })
        })
        .collect();

    // 管口与支座（扫全部主构件附件树）
    let mut nozzles = Vec::new();
    let mut saddles = 0u32;
    let mut lugs = 0u32;
    let mut legs = 0u32;
    let mut lug_material = String::new();
    for mc in &ap.main_chain {
        for att in &mc.attachments {
            match &att.kind {
                AttachmentKind::Nozzle {
                    dn_mm,
                    projection_mm,
                    wall_thickness_mm,
                    axial_offset_mm,
                    angle_deg,
                    has_repad,
                    pn_mpa,
                    is_manhole,
                    flange_spec,
                } => nozzles.push(NozzleSpec {
                    name: att.name.clone(),
                    dn_mm: doc_sourced(*dn_mm),
                    projection_mm: Some(doc_sourced(*projection_mm)),
                    wall_thickness_mm: Some(doc_sourced(*wall_thickness_mm)),
                    axial_offset_mm: Some(doc_sourced(*axial_offset_mm)),
                    angle_deg: Some(doc_sourced(*angle_deg)),
                    has_repad: *has_repad,
                    pn_mpa: Some(doc_sourced(*pn_mpa)),
                    is_manhole: *is_manhole,
                    material: Some(doc_sourced(att.material.clone())),
                    flange: Some(flange_spec.clone()),
                }),
                AttachmentKind::Saddle { .. } => {
                    saddles += 1;
                    if lug_material.is_empty() {
                        lug_material = att.material.clone();
                    }
                }
                AttachmentKind::SupportLug { count, .. } => {
                    lugs += *count;
                    if lug_material.is_empty() {
                        lug_material = att.material.clone();
                    }
                }
                AttachmentKind::SupportLeg { .. } => {
                    legs += 1;
                    if lug_material.is_empty() {
                        lug_material = att.material.clone();
                    }
                }
                _ => {}
            }
        }
    }
    let supports = match (saddles, lugs, legs) {
        (0, 0, 0) => None,
        (n, 0, 0) => Some(SupportsSpec {
            kind: SupportKind::Saddle,
            count: n.max(1),
            material: doc_sourced(lug_material.clone()),
        }),
        (0, n, 0) => Some(SupportsSpec {
            kind: SupportKind::SupportLug,
            count: n.max(1),
            material: doc_sourced(lug_material.clone()),
        }),
        (0, 0, n) => Some(SupportsSpec {
            kind: SupportKind::SupportLeg,
            count: n.max(1),
            material: doc_sourced(lug_material.clone()),
        }),
        _ => Some(SupportsSpec {
            kind: SupportKind::Saddle,
            count: saddles + lugs + legs,
            material: doc_sourced(lug_material),
        }),
    };

    let m = &doc.meta;
    Ok(DesignSpec {
        spec_version: crate::spec::CURRENT_SPEC_VERSION,
        identity: EquipmentIdentity {
            equipment_tag: m.equipment_tag.clone(),
            equipment_name: m.equipment_name.clone(),
            client: m.client.clone(),
            company_name: Some(m.company_name.clone()),
            design_code: Some(m.design_code.clone()),
        },
        kind,
        conditions: DesignConditions {
            design_pressure_a_mpa: doc_sourced(m.design_pressure_a_mpa),
            design_pressure_b_mpa: Some(doc_sourced(m.design_pressure_b_mpa)),
            design_temp_a_c: doc_sourced(m.design_temp_a_c),
            design_temp_b_c: Some(doc_sourced(m.design_temp_b_c)),
            corr_allow_a_mm: doc_sourced(m.corr_allow_a_mm),
            corr_allow_b_mm: Some(doc_sourced(m.corr_allow_b_mm)),
            medium: m.medium.clone(),
            fluid_density_kg_m3: Some(doc_sourced(m.fluid_density_kg_m3)),
            weld_joint_efficiency: doc_sourced(m.weld_joint_efficiency),
            design_life_years: Some(m.design_life_years),
        },
        shell: ShellSpec {
            di_mm: doc_sourced(di),
            straight_length_mm: doc_sourced(len),
            thickness_mm: doc_sourced(thk),
            material: doc_sourced(shell_material),
        },
        heads,
        nozzles,
        supports,
        lining: Some(doc.lining.clone()),
        template_ref: None,
        open_questions: Vec::new(),
    })
}

/// 型式启发式（无 hint 时）：管束→换热器（U 形按名称）；常压大罐→储罐；塔名→塔类；否则按姿态。
fn infer_kind(doc: &PvDocument) -> Option<EquipmentKind> {
    let ap = doc.assemblies.first()?;
    let has_tube_bundle = ap.main_chain.iter().any(|mc| {
        mc.attachments
            .iter()
            .any(|a| matches!(a.kind, AttachmentKind::TubeBundle { .. }))
    });
    let name = doc.meta.equipment_name.clone() + &doc.meta.equipment_type;
    if has_tube_bundle {
        return if name.contains('U') || name.contains("U形") || name.contains("U形") {
            Some(EquipmentKind::UTubeHeatExchanger)
        } else {
            Some(EquipmentKind::FixedHeatExchanger)
        };
    }
    if doc.meta.design_pressure_a_mpa <= 0.0 {
        if name.contains("储罐") || name.contains("储槽") {
            return Some(EquipmentKind::AtmosphericStorageTank);
        }
        if name.contains("塔") {
            return Some(EquipmentKind::SprayTower);
        }
    }
    if name.contains("塔") {
        return Some(EquipmentKind::Tower);
    }
    match ap.orientation {
        Orientation::Vertical => Some(EquipmentKind::VerticalVessel),
        Orientation::Horizontal => Some(EquipmentKind::HorizontalVessel),
        Orientation::Tilted { .. } => Some(EquipmentKind::HorizontalVessel),
    }
}

/// 主壳体圆筒定位（反提与构建共用的单一约定）：
/// 换热器取内径最大者（同径取最长——向导换热器的管箱筒体与主壳体同径，首个不是主壳体）；其余取链上首个圆筒。
#[must_use]
pub fn primary_shell_id(doc: &PvDocument, kind: EquipmentKind) -> Option<crate::NodeId> {
    let ap = doc.assemblies.first()?;
    let is_hx = kind.is_heat_exchanger();
    let mut best: Option<(crate::NodeId, (f64, f64))> = None;
    for mc in &ap.main_chain {
        if let MainComponentKind::Cylinder {
            inner_diameter_mm,
            length_mm,
            ..
        } = &mc.kind
        {
            if !is_hx {
                return Some(mc.id);
            }
            let key = (*inner_diameter_mm, *length_mm);
            if best.as_ref().is_none_or(|(_, k)| key > *k) {
                best = Some((mc.id, key));
            }
        }
    }
    best.map(|(id, _)| id)
}

/// 全部 `Provenance::Tbd` 字段的点路径（管口按位号键控，与 diff_specs 键空间一致）。
/// 校验用全集来自来源标注本身——新增字段自动纳入，不靠手工清单。
#[must_use]
pub fn tbd_paths(spec: &DesignSpec) -> Vec<String> {
    let mut out = Vec::new();
    walk_tbd(
        &serde_json::to_value(spec).unwrap_or(serde_json::Value::Null),
        String::new(),
        &mut out,
    );
    out.sort();
    out
}

fn walk_tbd(v: &serde_json::Value, path: String, out: &mut Vec<String>) {
    match v {
        serde_json::Value::Object(map) => {
            if map.contains_key("value")
                && map
                    .get("provenance")
                    .and_then(|p| p.get("kind"))
                    .and_then(|k| k.as_str())
                    == Some("Tbd")
            {
                out.push(path);
                return;
            }
            for (k, val) in map {
                if k == "provenance" {
                    continue;
                }
                let p = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                walk_tbd(val, p, out);
            }
        }
        serde_json::Value::Array(arr) => {
            let keyed = path.ends_with("nozzles")
                && arr.iter().all(|it| {
                    it.get("name")
                        .and_then(|n| n.as_str())
                        .is_some_and(|n| !n.is_empty())
                });
            for (i, val) in arr.iter().enumerate() {
                let key = if keyed {
                    format!("{{{}}}", val["name"].as_str().unwrap_or_default())
                } else {
                    format!("[{i}]")
                };
                walk_tbd(val, format!("{path}.{key}"), out);
            }
        }
        _ => {}
    }
}

/// 字段级差异（数值按后缀容差：_mm→0.1、_mpa→0.001、其余相对 1e-9）
#[must_use]
pub fn diff_specs(expected: &DesignSpec, actual: &DesignSpec) -> Vec<SpecDiffItem> {
    let a = normalize_for_diff(expected.clone());
    let b = normalize_for_diff(actual.clone());
    let heads_aligned = a.heads.len() == b.heads.len();
    let mut fa = flatten(&serde_json::to_value(&a).unwrap_or(serde_json::Value::Null));
    let fb = flatten(&serde_json::to_value(&b).unwrap_or(serde_json::Value::Null));
    if !heads_aligned {
        fa.retain(|k, _| !k.starts_with("heads"));
    }
    let mut diffs = Vec::new();
    for (path, va) in &fa {
        match fb.get(path) {
            Some(vb) => {
                if !leaf_equal(path, va, vb) {
                    diffs.push(SpecDiffItem {
                        field_path: path.clone(),
                        expected: va.to_string(),
                        actual: vb.to_string(),
                    });
                }
            }
            None => diffs.push(SpecDiffItem {
                field_path: path.clone(),
                expected: va.to_string(),
                actual: "<缺失>".to_string(),
            }),
        }
    }
    // 期望侧未断言的字段（actual-only）不报差异：自检只核对规格明确给出的值
    diffs
}

/// 归一化：丢弃不可比字段（来源/待澄清/模板引用/版本），管口按位号排序、封头按型式+厚度排序
fn normalize_for_diff(mut s: DesignSpec) -> DesignSpec {
    s.spec_version = 0;
    s.open_questions = Vec::new();
    s.template_ref = None;
    s.identity.company_name = None;
    s.identity.design_code = None;
    s.nozzles.sort_by(|a, b| a.name.cmp(&b.name));
    s.heads.sort_by(|a, b| {
        format!("{:?}", a.kind).cmp(&format!("{:?}", b.kind)).then(
            a.thickness_mm
                .value
                .partial_cmp(&b.thickness_mm.value)
                .unwrap_or(std::cmp::Ordering::Equal),
        )
    });
    // 来源标注不参与差异比对（剥离到统一占位）
    strip_provenance(&mut s);
    s
}

fn strip_provenance(s: &mut DesignSpec) {
    let uniform = from_document();
    strip_f64(&mut s.shell.di_mm, &uniform);
    strip_f64(&mut s.shell.straight_length_mm, &uniform);
    strip_f64(&mut s.shell.thickness_mm, &uniform);
    strip_str(&mut s.shell.material, &uniform);
    strip_f64(&mut s.conditions.design_pressure_a_mpa, &uniform);
    if let Some(v) = s.conditions.design_pressure_b_mpa.as_mut() {
        strip_f64(v, &uniform);
    }
    strip_f64(&mut s.conditions.design_temp_a_c, &uniform);
    if let Some(v) = s.conditions.design_temp_b_c.as_mut() {
        strip_f64(v, &uniform);
    }
    strip_f64(&mut s.conditions.corr_allow_a_mm, &uniform);
    if let Some(v) = s.conditions.corr_allow_b_mm.as_mut() {
        strip_f64(v, &uniform);
    }
    if let Some(v) = s.conditions.fluid_density_kg_m3.as_mut() {
        strip_f64(v, &uniform);
    }
    strip_f64(&mut s.conditions.weld_joint_efficiency, &uniform);
    for h in &mut s.heads {
        strip_f64(&mut h.thickness_mm, &uniform);
        strip_str(&mut h.material, &uniform);
    }
    for n in &mut s.nozzles {
        strip_f64(&mut n.dn_mm, &uniform);
        if let Some(v) = n.projection_mm.as_mut() {
            strip_f64(v, &uniform);
        }
        if let Some(v) = n.wall_thickness_mm.as_mut() {
            strip_f64(v, &uniform);
        }
        if let Some(v) = n.axial_offset_mm.as_mut() {
            strip_f64(v, &uniform);
        }
        if let Some(v) = n.angle_deg.as_mut() {
            strip_f64(v, &uniform);
        }
        if let Some(v) = n.pn_mpa.as_mut() {
            strip_f64(v, &uniform);
        }
        if let Some(v) = n.material.as_mut() {
            strip_str(v, &uniform);
        }
    }
    if let Some(sup) = s.supports.as_mut() {
        strip_str(&mut sup.material, &uniform);
    }
}

fn strip_f64(v: &mut Sourced<f64>, p: &Provenance) {
    v.provenance = p.clone();
}
fn strip_str(v: &mut Sourced<String>, p: &Provenance) {
    v.provenance = p.clone();
}

/// 数值扁平化（点路径 → 叶子值）
fn flatten(v: &serde_json::Value) -> BTreeMap<String, serde_json::Value> {
    let mut out = BTreeMap::new();
    walk(v, String::new(), &mut out);
    out
}

fn walk(v: &serde_json::Value, path: String, out: &mut BTreeMap<String, serde_json::Value>) {
    match v {
        serde_json::Value::Object(map) => {
            if map.len() == 2 && map.contains_key("value") && map.contains_key("provenance") {
                // Sourced：只取 value 子树（provenance 已归一，跳过）
                if let Some(inner) = map.get("value") {
                    walk(inner, path, out);
                }
                return;
            }
            for (k, val) in map {
                if k == "provenance" {
                    continue;
                }
                let p = if path.is_empty() {
                    k.clone()
                } else {
                    format!("{path}.{k}")
                };
                walk(val, p, out);
            }
        }
        serde_json::Value::Array(arr) => {
            // 管口数组按位号键控（nozzles.N1.dn_mm），避免顺序/数量差异淹没字段差异
            let is_nozzle_array =
                path == "nozzles" || path.ends_with(".nozzles") || path.ends_with(".nozzles.value");
            if is_nozzle_array
                && arr.iter().all(|it| {
                    it.get("name")
                        .and_then(|n| n.as_str())
                        .is_some_and(|n| !n.is_empty())
                })
            {
                for item in arr {
                    let key = item
                        .get("name")
                        .and_then(|n| n.as_str())
                        .unwrap_or_default();
                    walk(item, format!("{path}.{{{key}}}"), out);
                }
                return;
            }
            for (i, val) in arr.iter().enumerate() {
                walk(val, format!("{path}[{i}]"), out);
            }
        }
        serde_json::Value::Null => {
            // null（None 可选项）不产出路径：期望未断言的字段不参与比对
        }
        leaf => {
            out.insert(path, leaf.clone());
        }
    }
}

fn leaf_equal(path: &str, a: &serde_json::Value, b: &serde_json::Value) -> bool {
    if let (serde_json::Value::Number(na), serde_json::Value::Number(nb)) = (a, b)
        && let (Some(fa), Some(fb)) = (na.as_f64(), nb.as_f64())
    {
        let tol = if path.ends_with("_mm") {
            0.1
        } else if path.ends_with("_mpa") {
            0.001
        } else if path.ends_with("_deg") || path.ends_with("_kv") {
            0.5
        } else {
            1e-9_f64.max(1e-9 * fa.abs().max(fb.abs()))
        };
        return (fa - fb).abs() <= tol;
    }
    a == b
}

/// 评分投影：把规格展开为 `路径 → 值` 点位表（Sourced 解包、管口位号键控、剥来源）。
/// 供基准评分器与期望点位逐路比对（键空间与 diff_specs 一致）。
#[must_use]
pub fn spec_score_map(spec: &DesignSpec) -> BTreeMap<String, serde_json::Value> {
    let norm = normalize_for_diff(spec.clone());
    flatten(&serde_json::to_value(&norm).unwrap_or(serde_json::Value::Null))
}

/// 数值/字面量匹配（与 diff_specs 同容差：_mm=0.1、_mpa=0.001、_deg/_kv=0.5、其余 1e-9 相对）
#[must_use]
pub fn value_matches(path: &str, a: &serde_json::Value, b: &serde_json::Value) -> bool {
    leaf_equal(path, a, b)
}
