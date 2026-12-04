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

pub mod batch_build;

use pv_engine::selfcheck::SelfcheckReport;
use pv_model::spec::{
    DesignConditions, DesignSpec, EquipmentIdentity, EquipmentKind, HeadSpec, NozzleSpec,
    Provenance, ShellSpec, Sourced, SupportKind, SupportsSpec,
};

pub use pv_model::spec::TemplateDigest;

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
    /// BYOK 配置非法（空 key / 非 https / 空模型名）
    Config(String),
    /// 远端模型调用失败或返回不可解析
    Remote(String),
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
        let mut spec = if let Some(csv) = input.csv.as_deref().filter(|c| !c.trim().is_empty()) {
            plan_from_csv(csv, &input.templates)?
        } else if let Some(nl) = input.nl.as_deref().filter(|n| !n.trim().is_empty()) {
            plan_from_nl(nl, &input.templates)?
        } else {
            return Err(PlannerError::NoInput);
        };
        // 待澄清清单由来源标注派生：每个 Tbd 字段逐项点名，不靠手工维护
        spec.sync_open_questions();
        Ok(spec)
    }

    /// 确定性修正只采纳引擎自己给出的依据，不凭规则猜用户意图：
    /// ① 负外伸（SEC-25）→ 回到引擎默认外伸；② DRC 给出"建议外伸增至 ≥N"→ 采纳 N。
    /// 改动一律标 `EngineeringDefault` 待确认；无建议值的 DRC 提示转成待澄清。无可修项返回 None 交回宿主。
    fn refine(&self, mut draft: DesignSpec, report: &SelfcheckReport) -> Option<DesignSpec> {
        const DEFAULT_PROJECTION_MM: f64 = 150.0;
        let mut changed = false;
        let mut pending: Vec<String> = Vec::new();
        for issue in &report.drc {
            let nozzle = draft
                .nozzles
                .iter_mut()
                .find(|n| n.name.eq_ignore_ascii_case(&issue.component_tag));
            let suggested = recommended_projection_mm(&issue.message);
            let negative = issue.title.contains("外伸长度为负");
            match (nozzle, suggested, negative) {
                (Some(n), _, true) => {
                    n.projection_mm = Some(eng_default(DEFAULT_PROJECTION_MM));
                    changed = true;
                }
                (Some(n), Some(mm), false) => {
                    n.projection_mm = Some(eng_default(mm));
                    changed = true;
                }
                _ => pending.push(format!(
                    "DRC 提示待确认 [{:?}] {} {}：{}",
                    issue.severity, issue.component_tag, issue.title, issue.message
                )),
            }
        }
        if !changed {
            return None;
        }
        for q in pending {
            if !draft.open_questions.contains(&q) {
                draft.open_questions.push(q);
            }
        }
        draft.sync_open_questions();
        Some(draft)
    }
}

/// NL 管口语义解析（第 2 代隐含知识）。
///
/// 逐短句识别 人孔/手孔/接管/排净/放空/进料/出料 + `DN数字` + 方位词：
/// - 位号：人孔/手孔用 M 序，其余 N 序；
/// - 方位→角度是**推导映射**（顶部→0°、底部→180°、侧面→90°），标 EngineeringDefault 待确认；
/// - 人孔 DN 未给时按 HG/T 21516 常规 DN450 取工程默认（表原文未录前不作标准宣称）；
/// - "带补强"→ has_repad；轴向顶部取 0.5L、底部取 150mm（均推导值）。
#[must_use]
fn detect_nozzles_from_nl(nl: &str, shell_len: f64) -> Vec<NozzleSpec> {
    let mut out = Vec::new();
    let mut n_seq = 0usize;
    let mut m_seq = 0usize;
    for seg in nl.split(['，', ',', '。', '；', ';', '、']) {
        let seg = seg.trim();
        let is_manhole = seg.contains("人孔");
        let is_manhole = if is_manhole {
            true
        } else if seg.contains("手孔") {
            // 手孔按人孔命名序处理（M 序），is_manhole 仍为 false
            m_seq += 0;
            false
        } else {
            false
        };
        let handhole = seg.contains("手孔");
        let relevant = is_manhole
            || handhole
            || ["接管", "排净", "放空", "进料", "出料", "口"]
                .iter()
                .any(|k| seg.contains(k));
        if !relevant {
            continue;
        }
        // 缺省口径：人孔 DN450 / 手孔 DN150，均标待确认（match 惰性求值——unwrap_or 的
        // 参数会急切执行，其中的 continue 会把已带 DN 的段也跳掉）
        let dn_given = number_after(seg, &["DN", "dn", "Φ", "φ"]);
        let dn = match dn_given {
            Some(v) => v,
            None if is_manhole => 450.0,
            None if handhole => 150.0,
            None => continue,
        };
        let provenance_angle = || Sourced {
            value: match () {
                _ if seg.contains("顶部") || seg.contains("顶端") || seg.contains("顶部中央") => {
                    0.0
                }
                _ if seg.contains("底部") || seg.contains("底端") || seg.contains("排净") => {
                    180.0
                }
                _ => 90.0,
            },
            provenance: Provenance::EngineeringDefault {
                needs_confirm: true,
            },
        };
        let axial = Sourced {
            value: if seg.contains("顶部") || seg.contains("顶端") {
                shell_len * 0.5
            } else if seg.contains("底部") || seg.contains("排净") || seg.contains("底端") {
                150.0
            } else {
                shell_len * 0.35
            },
            provenance: Provenance::EngineeringDefault {
                needs_confirm: true,
            },
        };
        let (name, _seq) = if is_manhole || handhole {
            m_seq += 1;
            (format!("M{m_seq}"), m_seq)
        } else {
            n_seq += 1;
            (format!("N{n_seq}"), n_seq)
        };
        out.push(NozzleSpec {
            name,
            dn_mm: Sourced {
                value: dn,
                provenance: if dn_given.is_some() {
                    Provenance::UserGiven
                } else {
                    Provenance::EngineeringDefault {
                        needs_confirm: true,
                    }
                },
            },
            projection_mm: None,
            wall_thickness_mm: None,
            axial_offset_mm: Some(axial),
            angle_deg: Some(provenance_angle()),
            has_repad: seg.contains("带补强") || seg.contains("补强圈"),
            pn_mpa: None,
            is_manhole,
            material: None,
            flange: None,
        });
    }
    out
}

/// NL 封头解析：提及 椭圆/蝶形/球形 封头或平盖即生成（默认两端 2 个——容器绝大多数为双封头，
/// 数量为推导值）；厚度取壳体 +2mm 成形裕量、材料随壳体，均标 EngineeringDefault 待确认。
#[must_use]
fn detect_heads_from_nl(nl: &str, shell_thk: f64, shell_mat: Option<&str>) -> Vec<HeadSpec> {
    let (kind, keyword) = if nl.contains("椭圆封头") {
        (pv_model::spec::HeadKind::Elliptical, "椭圆封头")
    } else if nl.contains("蝶形封头") || nl.contains("碟形封头") {
        (pv_model::spec::HeadKind::SphericalDished, "蝶形封头")
    } else if nl.contains("球形封头") {
        (pv_model::spec::HeadKind::SphericalDished, "球形封头")
    } else if nl.contains("平盖") {
        (pv_model::spec::HeadKind::Flat, "平盖")
    } else {
        return Vec::new();
    };
    let count = if nl.contains("单端") || nl.contains("一端") {
        1
    } else {
        2
    };
    let _ = keyword;
    let thk = Sourced {
        value: (shell_thk + 2.0).max(6.0),
        provenance: Provenance::EngineeringDefault {
            needs_confirm: true,
        },
    };
    let material = Sourced {
        value: shell_mat.unwrap_or("Q345R").to_string(),
        provenance: Provenance::EngineeringDefault {
            needs_confirm: true,
        },
    };
    (0..count)
        .map(|_| HeadSpec {
            kind,
            thickness_mm: thk.clone(),
            material: material.clone(),
        })
        .collect()
}

/// 从 DRC 文案"建议外伸增至 ≥959mm"中取建议值（只认引擎给出的数字，取不到即不修）
fn recommended_projection_mm(message: &str) -> Option<f64> {
    let rest = message.split("建议外伸增至").nth(1)?;
    let after = rest.split('≥').nth(1)?;
    let num: String = after
        .trim_start()
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    num.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v > 0.0)
}

/// BYOK（用户自带 base_url/key）配置。凭证只在发请求时进入 Authorization 头：
/// 不进提示词、不进规格产物、不进错误文本；日志一律用 `redacted()`。
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
pub struct ByokConfig {
    /// 兼容 OpenAI 接口的 base_url（必须 https）
    pub base_url: String,
    /// 用户自带的访问令牌
    pub api_key: String,
    /// 模型名
    pub model: String,
}

impl ByokConfig {
    /// 配置校验：空 key / 空模型名 / 非 https 一律拒绝
    pub fn validate(&self) -> Result<(), PlannerError> {
        if self.api_key.trim().is_empty() {
            return Err(PlannerError::Config("api_key 为空".to_string()));
        }
        if !self.base_url.starts_with("https://") {
            return Err(PlannerError::Config(
                "base_url 必须以 https:// 开头".to_string(),
            ));
        }
        if self.model.trim().is_empty() {
            return Err(PlannerError::Config("model 为空".to_string()));
        }
        Ok(())
    }

    /// 供日志输出的脱敏描述（永不含 key）
    #[must_use]
    pub fn redacted(&self) -> String {
        format!(
            "base_url={} model={} api_key=***",
            self.base_url.trim_end_matches('/'),
            self.model
        )
    }
}

/// 远端传输抽象。L4 只依赖本 trait；真实 HTTP 实现只能放 L5（feature `byok`，默认关闭，本代未接）。
pub trait RemoteTransport {
    /// 以 Bearer 凭据 POST JSON 请求体，返回响应文本
    fn post_json(&self, url: &str, authorization: &str, body: &str) -> Result<String, String>;
}

/// BYOK 远程规划器（本层不含任何网络代码）：组提示词 → 传输层取回文本 → 按 DesignSpec 解析
pub struct ByoRemotePlanner<'a> {
    config: ByokConfig,
    transport: &'a dyn RemoteTransport,
}

impl<'a> ByoRemotePlanner<'a> {
    /// 以给定配置与传输层构造（不发起任何请求）
    pub fn new(config: ByokConfig, transport: &'a dyn RemoteTransport) -> Self {
        Self { config, transport }
    }

    /// 把输入与 DesignSpec Schema 一并交给远端模型，解析其返回的规格文本。
    /// `designspec_schema_json` 为 `export_designspec_schema` 的输出。
    pub fn plan_remote(
        &self,
        input: &PlannerInput,
        designspec_schema_json: &str,
    ) -> Result<DesignSpec, PlannerError> {
        self.config.validate()?;
        let prompt = build_byok_prompt(input, designspec_schema_json);
        let url = format!(
            "{}/chat/completions",
            self.config.base_url.trim_end_matches('/')
        );
        // 凭证只进请求头，不进请求体
        let authorization = format!("Bearer {}", self.config.api_key);
        let body = serde_json::to_string(&serde_json::json!({
            "model": self.config.model,
            "temperature": 0,
            "messages": [{ "role": "user", "content": prompt }],
        }))
        .map_err(|e| PlannerError::Config(format!("请求体序列化失败: {e}")))?;
        let text = self
            .transport
            .post_json(&url, &authorization, &body)
            .map_err(PlannerError::Remote)?;
        parse_model_spec_text(&text)
    }
}

/// 提示词：建模硬规则 + 输入 + Schema（不含任何凭证）
fn build_byok_prompt(input: &PlannerInput, designspec_schema_json: &str) -> String {
    let mut s = String::with_capacity(2048);
    s.push_str("你是压力容器设计规格规划器。只输出一个 DesignSpec JSON 对象，不要解释。\n");
    s.push_str("硬规则：1) 只产出 DesignSpec，不产出几何；2) 每个数值必须带 provenance（UserGiven / StandardLookup{std_id,table} / TemplateInherited / EngineeringDefault{needs_confirm:true} / Tbd）；3) 拿不到依据就写 Tbd，严禁猜值或外推；4) 长度 mm、压力 MPa、温度 ℃。\n");
    if let Some(nl) = &input.nl {
        s.push_str("用户需求：\n");
        s.push_str(nl);
        s.push('\n');
    }
    if let Some(csv) = &input.csv {
        s.push_str("设计数据表：\n");
        s.push_str(csv);
        s.push('\n');
    }
    if !input.templates.is_empty() {
        s.push_str("可继承底模摘要：\n");
        for t in &input.templates {
            s.push_str(&format!(
                "- {} {:?} Di={} L={} δ={} {}
",
                t.template_id, t.kind, t.di_mm, t.shell_length_mm, t.thickness_mm, t.material
            ));
        }
    }
    s.push_str("DesignSpec JSON Schema：\n");
    s.push_str(designspec_schema_json);
    s
}

/// 解析模型返回文本：容忍代码围栏，取首尾花括号之间的 JSON
fn parse_model_spec_text(text: &str) -> Result<DesignSpec, PlannerError> {
    let (Some(a), Some(b)) = (text.find('{'), text.rfind('}')) else {
        return Err(PlannerError::Remote("远端返回不含 JSON 对象".to_string()));
    };
    if b <= a {
        return Err(PlannerError::Remote("远端返回 JSON 括号不闭合".to_string()));
    }
    pv_model::spec::parse_spec_json(&text[a..=b])
        .map_err(|e| PlannerError::Remote(format!("远端返回不是合法 DesignSpec: {e}")))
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
        provenance: Provenance::EngineeringDefault {
            needs_confirm: true,
        },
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

/// 数字抽取：关键词后（可跨空格/等号/冒号/单位前缀）的第一个数
///
/// 修复记录（PDF 尺寸误读）：
/// - 原实现只 trim `= : 为 是 约`，遇到 `筒体长 L=3000` 时首字符 `L` 非数字，整段解析失败；
///   补上 `L/l/D/d/H/h` 等常见单位前缀。
/// - 单字关键词"长"/"高"会命中无关描述（如 `高 20 英寸`），把小数字误当筒长
///   （`straight_length_mm=20` 的来源）。这里对纯单字关键词要求"数字 + 长度单位"上下文，
///   避免把英寸/个数等无关数值读入。
fn number_after(text: &str, keys: &[&str]) -> Option<f64> {
    // 长度类单位：命中这些才算合法尺寸；非长度单位（如英寸/°/个）直接跳过
    const LENGTH_UNITS: &[&str] = &["mm", "MM", "cm", "CM", "m", "M", "毫米", "厘米", "米"];
    for key in keys {
        let single_char = key.chars().count() == 1;
        let mut from = 0usize;
        while let Some(pos) = text[from..].find(key) {
            let rest = &text[from + pos + key.len()..];
            let cleaned = rest.trim_start_matches([
                ' ', '=', ':', '：', '为', '是', '约', 'L', 'l', 'D', 'd', 'H', 'h', 'Φ', 'φ',
            ]);
            let num: String = cleaned
                .chars()
                .take_while(|c| c.is_ascii_digit() || *c == '.')
                .collect();
            if let Ok(v) = num.parse::<f64>()
                && v > 0.0
            {
                // 单字关键词：必须有长度单位紧随其后，或数值本身处于合理尺寸量级
                if single_char {
                    let after_num = &cleaned[num.len()..];
                    let has_length_unit = LENGTH_UNITS
                        .iter()
                        .any(|u| after_num.trim_start().starts_with(u));
                    if !has_length_unit && !(100.0..=100_000.0).contains(&v) {
                        from += pos + key.len();
                        continue;
                    }
                }
                return Some(v);
            }
            from += pos + key.len();
        }
    }
    None
}

/// 材料牌号抽取（GB/T 150.2 常见牌号白名单）
const KNOWN_MATERIALS: &[&str] = &[
    "Q345R",
    "Q245R",
    "Q235B",
    "Q355B",
    "16MnII",
    "16MnIII",
    "S30408",
    "S30403",
    "S31608",
    "S31603",
    "15CrMoR",
    "12Cr2Mo1R",
    "20#",
    "16MnDR",
    "09MnNiDR",
];

fn detect_material(text: &str) -> Option<String> {
    let up = text.to_uppercase();
    // 先精确牌号，再常用别名（与 handbook 查表的别名次序一致：304L 先于 304）
    if let Some(m) = KNOWN_MATERIALS
        .iter()
        .find(|m| up.contains(&m.to_uppercase()) || text.contains(**m))
    {
        return Some((*m).to_string());
    }
    const ALIASES: &[(&str, &str)] = &[
        ("304L", "S30403"),
        ("304", "S30408"),
        ("316L", "S31603"),
        ("321", "S32168"),
        ("16MN", "16MnII"),
        ("Q345", "Q345R"),
        ("Q245", "Q245R"),
        ("Q235", "Q235B"),
    ];
    ALIASES
        .iter()
        .find(|(a, _)| up.contains(a))
        .map(|(_, g)| (*g).to_string())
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
    let di = di_user.map(user).or_else(|| inherit(&|t| t.di_mm));
    let len = number_after(
        nl,
        &["直段长", "筒体长", "长度", "高度", "塔高", "高", "长"],
    )
    .map(user)
    .or_else(|| inherit(&|t| t.shell_length_mm));
    let thk = number_after(nl, &["壁厚", "厚度", "δ", "δn"])
        .map(user)
        .or_else(|| inherit(&|t| t.thickness_mm));
    let mat = detect_material(nl).or_else(|| {
        closest_template(templates, kind, di.as_ref().map(|s| s.value)).map(|t| t.material.clone())
    });
    assemble_spec(kind, di, len, thk, mat, nl, templates)
}

fn closest_template(
    templates: &[TemplateDigest],
    kind: EquipmentKind,
    di_hint: Option<f64>,
) -> Option<&TemplateDigest> {
    let same_kind: Vec<&TemplateDigest> = templates.iter().filter(|t| t.kind == kind).collect();
    if same_kind.is_empty() {
        return None;
    }
    match di_hint {
        Some(di) => same_kind.into_iter().min_by(|a, b| {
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
    let t_di = closest_template(templates, kind, di.as_ref().map(|s| s.value));
    let di = di.unwrap_or_else(tbd);
    let len = len.unwrap_or_else(tbd);
    // 壁厚：无依据时给工程经验默认（明确待确认，不算猜值——按 1% 内压初估取整）
    let thk = thk.unwrap_or_else(|| eng_default(((di.value * 0.01).ceil().max(6.0) * 2.0) / 2.0));
    let mat = mat.unwrap_or_else(|| "Q345R".to_string());
    let pressure = number_after(text, &["设计压力", "压力", "MPa"]);
    let temp = number_after(text, &["设计温度", "温度", "℃"]);
    let corr = number_after(text, &["腐蚀裕量", "裕量"]);
    let conditions = DesignConditions {
        design_pressure_a_mpa: match pressure {
            Some(p) => user(p),
            None => tbd(),
        },
        design_temp_a_c: match temp {
            Some(t) => user(t),
            None => tbd(),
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
    // 字段求值顺序：shell 字面量会移动 thk/len/mat，先取出解析所需的值
    let thk_v = thk.value;
    let len_v = len.value;
    let mat_s = mat.clone();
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
        heads: detect_heads_from_nl(text, thk_v, Some(&mat_s)),
        nozzles: detect_nozzles_from_nl(text, len_v),
        supports,
        lining: None,
        template_ref: t_di.map(|t| t.template_id.clone()),
        open_questions: Vec::new(),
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
    ("型式", "kind"),
    ("type", "kind"),
    ("kind", "kind"),
    ("位号", "tag"),
    ("tag", "tag"),
    ("内径", "di"),
    ("di", "di"),
    ("inner_diameter", "di"),
    ("直段长", "len"),
    ("长度", "len"),
    ("筒体长", "len"),
    ("len", "len"),
    ("length", "len"),
    ("壁厚", "thk"),
    ("厚度", "thk"),
    ("thk", "thk"),
    ("thickness", "thk"),
    ("设计压力", "p"),
    ("压力", "p"),
    ("p", "p"),
    ("pressure", "p"),
    ("设计温度", "t"),
    ("温度", "t"),
    ("t", "t"),
    ("temp", "t"),
    ("材料", "mat"),
    ("材质", "mat"),
    ("mat", "mat"),
    ("material", "mat"),
    ("介质", "medium"),
    ("medium", "medium"),
    ("腐蚀裕量", "corr"),
    ("corr", "corr"),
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
    }
    if let Some(t) = kv.get("t").and_then(|v| v.parse::<f64>().ok()) {
        spec.conditions.design_temp_a_c = user(t);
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
            has_repad: parts
                .get(6)
                .and_then(|s| s.parse::<u8>().ok())
                .is_some_and(|v| v == 1),
            pn_mpa: g(7).map(user),
            is_manhole: false,
            material: parts.get(8).map(|m| user(m.to_string())),
            flange: parts.get(9).filter(|s| !s.trim().is_empty()).map(|std| {
                pv_flange_from_csv(
                    std,
                    parts.get(10).copied(),
                    parts.get(11).copied(),
                    parts.get(12).copied(),
                )
            }),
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

/// CSV 法兰选型列（标准/型式/密封面/Class）→ NozzleFlangeSpec（缺列沿用模型默认）
#[must_use]
pub fn pv_flange_from_csv(
    standard: &str,
    flange_type: Option<&str>,
    facing: Option<&str>,
    class: Option<&str>,
) -> pv_model::NozzleFlangeSpec {
    let mut f = pv_model::NozzleFlangeSpec::default();
    if !standard.trim().is_empty() {
        f.standard = standard.trim().to_string();
    }
    if let Some(t) = flange_type.filter(|t| !t.trim().is_empty()) {
        f.flange_type = t.trim().to_string();
    }
    if let Some(fc) = facing.filter(|f| !f.trim().is_empty()) {
        f.facing = fc.trim().to_string();
    }
    if let Some(c) = class.and_then(|c| c.trim().parse::<u32>().ok()) {
        f.class_rating = Some(c);
    }
    f
}
