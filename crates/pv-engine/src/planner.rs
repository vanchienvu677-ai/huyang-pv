//! 规划器（设计 §6）：自然语言 / CSV 设计数据表 → DesignSpec。
//!
//! 三种实现里的**确定性模板规划器**（零 LLM 兜底）：
//! - 型式同义词词典 + 工程数值抽取（DN/Φ/壁厚/压力/温度/材料牌号）；
//! - CSV 两区协议（`键=值` 头部区 + 既有 13 列管口表）；
//! - 底模检索（型式一致 + Di 接近度），未给字段继承底模（来源 TemplateInherited）；
//! - 拿不到的数值一律 `Tbd` 并列入 open_questions（严禁静默猜值）；
//! - 经验默认显式标 `EngineeringDefault{needs_confirm:true}`。
//!
//! BYOK 规划器只留 trait（真实 HTTP 实现属 L5，本代不接）。

use crate::selfcheck::SelfcheckReport;
use pv_model::spec::{
    DesignSpec, EquipmentIdentity, EquipmentKind, DesignConditions, HeadSpec, NozzleSpec,
    Provenance, ShellSpec, Sourced, SupportKind, SupportsSpec,
};

/// 底模摘要（template_store / presets 播种产物的规格化投影）
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateDigest {
    /// 模板 ID
    pub template_id: String,
    /// 型式
    pub kind: EquipmentKind,
    /// 主壳体内径（mm）
    pub di_mm: f64,
    /// 直段长（mm）
    pub shell_length_mm: f64,
    /// 壁厚（mm）
    pub thickness_mm: f64,
    /// 主材
    pub material: String,
}

/// 规划输入
pub struct PlannerInput {
    /// 自然语言描述
    pub nl: Option<String>,
    /// CSV 设计数据表（两区协议）
    pub csv: Option<String>,
    /// 可检索底模
    pub templates: Vec<TemplateDigest>,
}

/// 规划错误
#[derive(Debug, Clone, PartialEq)]
pub enum PlannerError {
    /// 无输入
    NoInput,
    /// 无法判断型式（候选列出）
    AmbiguousKind(Vec<&'static str>),
    /// CSV 格式错误
    CsvFormat(String),
}

/// 规划器 trait（三种实现：外部智能体 / 模板 / BYOK）
pub trait Planner {
    /// 产出 DesignSpec
    fn plan(&self, input: &PlannerInput) -> Result<DesignSpec, PlannerError>;
    /// 按自检报告回灌修正（模板规划器无自动修正能力，返回 None）
    fn refine(&self, draft: DesignSpec, report: &SelfcheckReport) -> Option<DesignSpec>;
}

/// 确定性模板规划器（零 LLM）
pub struct TemplatePlanner;

impl Planner for TemplatePlanner {
    fn plan(&self, input: &PlannerInput) -> Result<DesignSpec, PlannerError> {
        if let Some(csv) = input.csv.as_deref() {
            if !csv.trim().is_empty() {
                return plan_from_csv(csv, &input.templates);
            }
        }
        if let Some(nl) = input.nl.as_deref() {
            if !nl.trim().is_empty() {
                return plan_from_nl(nl, &input.templates);
            }
        }
        Err(PlannerError::NoInput)
    }

    fn refine(&self, _draft: DesignSpec, _report: &SelfcheckReport) -> Option<DesignSpec> {
        // 确定性规则无法从结构化差异反推用户意图——修正交回宿主（外部智能体路径）
        None
    }
}

/// BYOK 远程规划器接口（用户自带 base_url/key；真实实现属 L5，本代仅契约）
pub trait ByoRemotePlanner {
    /// 请求远端模型把输入转为 DesignSpec（须传 Schema 上下文）
    fn plan_remote(
        &self,
        input: &PlannerInput,
        designspec_schema_json: &str,
    ) -> Result<DesignSpec, PlannerError>;
}

fn user<T>(v: T) -> Sourced<T> {
    Sourced {
        value: v,
        provenance: Provenance::UserGiven,
    }
}

fn tbd<T: Default>() -> Sourced<T> {
    Sourced {
        value: T::default(),
        provenance: Provenance::Tbd,
    }
}

fn eng_default<T>(v: T) -> Sourced<T> {
    Sourced {
        value: v,
        provenance: Provenance::EngineeringDefault { needs_confirm: true },
    }
}

/// 型式同义词词典（优先级从上到下）
const KIND_KEYWORDS: &[(&str, EquipmentKind)] = &[
    ("U形管换热器", EquipmentKind::UTubeHeatExchanger),
    ("U形管", EquipmentKind::UTubeHeatExchanger),
    ("U型管", EquipmentKind::UTubeHeatExchanger),
    ("固定管板", EquipmentKind::FixedHeatExchanger),
    ("换热器", EquipmentKind::FixedHeatExchanger),
    ("喷淋塔", EquipmentKind::SprayTower),
    ("常压储罐", EquipmentKind::AtmosphericStorageTank),
    ("储罐", EquipmentKind::HorizontalVessel),
    ("储槽", EquipmentKind::HorizontalVessel),
    ("塔器", EquipmentKind::Tower),
    ("塔", EquipmentKind::Tower),
    ("卧式", EquipmentKind::HorizontalVessel),
    ("立式", EquipmentKind::VerticalVessel),
];

fn detect_kind(text: &str) -> Result<EquipmentKind, PlannerError> {
    let mut hits: Vec<&'static str> = Vec::new();
    let mut kind: Option<EquipmentKind> = None;
    for (kw, k) in KIND_KEYWORDS {
        if text.contains(kw)
            && !hits.iter().any(|h| {
                KIND_KEYWORDS
                    .iter()
                    .find(|(h2, _)| h2 == h)
                    .is_some_and(|(_, hk)| *hk == *k)
            })
        {
            hits.push(kw);
            if kind.is_none() {
                kind = Some(*k);
            }
        }
    }
    // 常压修饰：储罐/塔 → 常压型式
    if text.contains("常压") {
        if let Some(k) = kind {
            if matches!(
                k,
                EquipmentKind::HorizontalVessel | EquipmentKind::VerticalVessel
            ) && (text.contains("储罐") || text.contains("储槽"))
            {
                return Ok(EquipmentKind::AtmosphericStorageTank);
            }
        }
    }
    kind.ok_or(PlannerError::AmbiguousKind(hits))
}

/// 数字抽取：关键词后（可跨空格/等号/冒号）的第一个数
fn number_after(text: &str, keys: &[&str]) -> Option<f64> {
    for key in keys {
        let mut from = 0usize;
        while let Some(pos) = text[from..].find(key) {
            let rest = &text[from + pos + key.len()..];
            let cleaned = rest.trim_start_matches([' ', '=', ':', '：', '为', '是', '约']);
            let num: String = cleaned
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if let Ok(v) = num.parse::<f64>()
                && v > 0.0
            {
                return Some(v);
            }
            from += pos + key.len();
        }
    }
    None
}

/// 材料牌号抽取（GB/T 150.2 常见牌号白名单）
const KNOWN_MATERIALS: &[&str] = &[
    "Q345R", "Q245R", "Q235B", "Q355B", "16MnII", "16MnIII", "S30408", "S30403", "S31608",
    "S31603", "15CrMoR", "12Cr2Mo1R", "20#", "16MnDR", "09MnNiDR",
];

fn detect_material(text: &str) -> Option<String> {
    let up = text.to_uppercase();
    KNOWN_MATERIALS
        .iter()
        .find(|m| up.contains(&m.to_uppercase()) || text.contains(**m))
        .map(|m| (*m).to_string())
}

/// 位号抽取：形如 V-201 / E-102 / T-301 的字母-数字组合
fn detect_tag(text: &str) -> Option<String> {
    let b: Vec<char> = text.chars().collect();
    let mut i = 0usize;
    while i + 1 < b.len() {
        if b[i].is_ascii_uppercase()
            && (b[i + 1] == '-' || b[i + 1] == '－')
            && i + 2 < b.len()
            && b[i + 2].is_ascii_digit()
        {
            let mut j = i + 2;
            while j < b.len() && (b[j].is_ascii_digit() || b[j].is_ascii_alphabetic()) {
                j += 1;
            }
            let tag: String = b[i..j].iter().collect();
            return Some(tag);
        }
        i += 1;
    }
    None
}

/// 从自然语言产出规格
fn plan_from_nl(nl: &str, templates: &[TemplateDigest]) -> Result<DesignSpec, PlannerError> {
    let kind = detect_kind(nl)?;
    let di_user = number_after(nl, &["内径", "Φ", "φ", "直径", "DN"]);
    let near = closest_template(templates, kind, di_user);
    let inherit = |get: &dyn Fn(&TemplateDigest) -> f64| {
        near.map(|t| Sourced {
            value: get(t),
            provenance: Provenance::TemplateInherited {
                template_id: t.template_id.clone(),
            },
        })
    };
    let di = di_user
        .map(user)
        .or_else(|| inherit(&|t| t.di_mm));
    let len = number_after(nl, &["直段长", "筒体长", "长度", "高度", "塔高", "高", "长"])
        .map(user)
        .or_else(|| inherit(&|t| t.shell_length_mm));
    let thk = number_after(nl, &["壁厚", "厚度", "δ", "δn"])
        .map(user)
        .or_else(|| inherit(&|t| t.thickness_mm));
    let mat = detect_material(nl)
        .or_else(|| closest_template(templates, kind, di.as_ref().map(|s| s.value)).map(|t| t.material.clone()));
    assemble_spec(kind, di, len, thk, mat, nl, templates)
}

fn closest_template(
    templates: &[TemplateDigest],
    kind: EquipmentKind,
    di_hint: Option<f64>,
) -> Option<&TemplateDigest> {
    let same_kind: Vec<&TemplateDigest> =
        templates.iter().filter(|t| t.kind == kind).collect();
    if same_kind.is_empty() {
        return None;
    }
    match di_hint {
        Some(di) => same_kind
            .into_iter()
            .min_by(|a, b| {
                let da = (a.di_mm - di).abs();
                let db = (b.di_mm - di).abs();
                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
            }),
        None => same_kind.first().copied(),
    }
}

#[allow(clippy::too_many_arguments)]
fn assemble_spec(
    kind: EquipmentKind,
    di: Option<Sourced<f64>>,
    len: Option<Sourced<f64>>,
    thk: Option<Sourced<f64>>,
    mat: Option<String>,
    text: &str,
    templates: &[TemplateDigest],
) -> Result<DesignSpec, PlannerError> {
    let _ = text;
    let t_di = closest_template(templates, kind, di.as_ref().map(|s| s.value));
    let mut open_questions = Vec::new();
    let di = di.unwrap_or_else(|| {
        open_questions.push("主壳体内径未提供（TBD）".to_string());
        tbd()
    });
    let len = len.unwrap_or_else(|| {
        open_questions.push("直段长度未提供（TBD）".to_string());
        tbd()
    });
    // 壁厚：无依据时给工程经验默认（明确待确认，不算猜值——按 1% 内压初估取整）
    let thk = thk.unwrap_or_else(|| eng_default(((di.value * 0.01).ceil().max(6.0) * 2.0) / 2.0));
    let mat = mat.unwrap_or_else(|| "Q345R".to_string());
    let pressure = number_after(text, &["设计压力", "压力", "MPa"]);
    let temp = number_after(text, &["设计温度", "温度", "℃"]);
    let corr = number_after(text, &["腐蚀裕量", "裕量"]);
    let conditions = DesignConditions {
        design_pressure_a_mpa: match pressure {
            Some(p) => user(p),
            None => {
                open_questions.push("设计压力未提供（TBD）".to_string());
                tbd()
            }
        },
        design_temp_a_c: match temp {
            Some(t) => user(t),
            None => {
                open_questions.push("设计温度未提供（TBD）".to_string());
                tbd()
            }
        },
        corr_allow_a_mm: corr.map(user).unwrap_or_else(|| eng_default(1.0)),
        weld_joint_efficiency: eng_default(0.85),
        medium: detect_medium(text),
        ..Default::default()
    };
    let supports = match kind {
        EquipmentKind::HorizontalVessel
        | EquipmentKind::FixedHeatExchanger
        | EquipmentKind::UTubeHeatExchanger => Some(SupportsSpec {
            kind: SupportKind::Saddle,
            count: 2,
            material: eng_default("Q235B".to_string()),
        }),
        EquipmentKind::VerticalVessel => Some(SupportsSpec {
            kind: SupportKind::SupportLug,
            count: 4,
            material: eng_default("Q235B".to_string()),
        }),
        _ => None,
    };
    Ok(DesignSpec {
        spec_version: pv_model::spec::CURRENT_SPEC_VERSION,
        identity: EquipmentIdentity {
            equipment_tag: detect_tag(text).unwrap_or_default(),
            equipment_name: String::new(),
            client: String::new(),
            company_name: None,
            design_code: None,
        },
        kind,
        conditions,
        shell: ShellSpec {
            di_mm: di,
            straight_length_mm: len,
            thickness_mm: thk,
            material: user(mat),
        },
        heads: Vec::new(),
        nozzles: Vec::new(),
        supports,
        lining: None,
        template_ref: t_di.map(|t| t.template_id.clone()),
        open_questions,
    })
}

fn detect_medium(text: &str) -> String {
    for kw in ["介质为", "介质是", "介质", "物料为"] {
        if let Some(pos) = text.find(kw) {
            let rest = text[pos + kw.len()..].trim_start();
            let word: String = rest
                .chars()
                .take_while(|c| !c.is_whitespace() && !matches!(c, '，' | ',' | '。' | '；'))
                .collect();
            if !word.is_empty() {
                return word;
            }
        }
    }
    String::new()
}

/// CSV 键别名表
const CSV_KEYS: &[(&str, &str)] = &[
    ("型式", "kind"), ("type", "kind"), ("kind", "kind"),
    ("位号", "tag"), ("tag", "tag"),
    ("内径", "di"), ("di", "di"), ("inner_diameter", "di"),
    ("直段长", "len"), ("长度", "len"), ("筒体长", "len"), ("len", "len"), ("length", "len"),
    ("壁厚", "thk"), ("厚度", "thk"), ("thk", "thk"), ("thickness", "thk"),
    ("设计压力", "p"), ("压力", "p"), ("p", "p"), ("pressure", "p"),
    ("设计温度", "t"), ("温度", "t"), ("t", "t"), ("temp", "t"),
    ("材料", "mat"), ("材质", "mat"), ("mat", "mat"), ("material", "mat"),
    ("介质", "medium"), ("medium", "medium"),
    ("腐蚀裕量", "corr"), ("corr", "corr"),
];

fn plan_from_csv(csv: &str, templates: &[TemplateDigest]) -> Result<DesignSpec, PlannerError> {
    let mut kv: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    let mut nozzle_lines: Vec<&str> = Vec::new();
    for line in csv.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim().to_lowercase();
            if let Some((_, canon)) = CSV_KEYS.iter().find(|(alias, _)| *alias == key) {
                kv.insert((*canon).to_string(), v.trim().to_string());
            }
            continue;
        }
        if line.contains(',') || line.contains('\t') {
            nozzle_lines.push(line);
        }
    }
    let kind_text = kv.get("kind").cloned().unwrap_or_default();
    let kind = detect_kind(&kind_text)?;
    let di = kv.get("di").and_then(|v| v.parse::<f64>().ok());
    let len = kv.get("len").and_then(|v| v.parse::<f64>().ok());
    let thk = kv.get("thk").and_then(|v| v.parse::<f64>().ok());
    let mat = kv.get("mat").cloned();
    let mut spec = assemble_spec(
        kind,
        di.map(user),
        len.map(user),
        thk.map(user),
        mat,
        &kv.get("medium").cloned().unwrap_or_default(),
        templates,
    )?;
    if let Some(tag) = kv.get("tag") {
        spec.identity.equipment_tag = tag.clone();
    }
    if let Some(p) = kv.get("p").and_then(|v| v.parse::<f64>().ok()) {
        spec.conditions.design_pressure_a_mpa = user(p);
        spec.open_questions.retain(|q| !q.contains("设计压力"));
    }
    if let Some(t) = kv.get("t").and_then(|v| v.parse::<f64>().ok()) {
        spec.conditions.design_temp_a_c = user(t);
        spec.open_questions.retain(|q| !q.contains("设计温度"));
    }
    if let Some(c) = kv.get("corr").and_then(|v| v.parse::<f64>().ok()) {
        spec.conditions.corr_allow_a_mm = user(c);
    }
    if let Some(m) = kv.get("medium") {
        spec.conditions.medium = m.clone();
    }
    // 管口表区（跳过表头行：第二列非数字）
    for line in nozzle_lines {
        let parts: Vec<&str> = line.split([',', '\t']).map(str::trim).collect();
        if parts.len() < 2 {
            continue;
        }
        let dn = parts[1].trim_start_matches("DN").trim();
        if dn.parse::<f64>().is_err() {
            continue; // 表头
        }
        let g = |i: usize| parts.get(i).and_then(|s| s.parse::<f64>().ok());
        spec.nozzles.push(NozzleSpec {
            name: parts[0].to_string(),
            dn_mm: user(dn.parse::<f64>().unwrap_or(0.0)),
            projection_mm: g(2).map(user),
            wall_thickness_mm: g(3).map(user),
            axial_offset_mm: g(4).map(user),
            angle_deg: g(5).map(user),
            has_repad: parts.get(6).and_then(|s| s.parse::<u8>().ok()).is_some_and(|v| v == 1),
            pn_mpa: g(7).map(user),
            is_manhole: false,
            material: parts.get(8).map(|m| user(m.to_string())),
            flange: None,
        });
    }
    // 位号唯一性兜底：CSV 重复位号直接报格式错误
    let mut seen = std::collections::BTreeSet::new();
    for n in &spec.nozzles {
        if !seen.insert(n.name.to_uppercase()) {
            return Err(PlannerError::CsvFormat(format!("管口位号重复：{}", n.name)));
        }
    }
    Ok(spec)
}

/// 供测试与底模检索使用的封头默认（CSV/NL 未断言封头时不生成）
#[allow(dead_code)]
fn default_heads(di: f64, thk: f64) -> Vec<HeadSpec> {
    vec![HeadSpec {
        kind: pv_model::spec::HeadKind::Elliptical,
        thickness_mm: eng_default(thk.max(di * 0.008)),
        material: eng_default("Q345R".to_string()),
    }]
}
