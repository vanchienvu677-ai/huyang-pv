//! 声明式弹窗字段规格与规格组（表驱动弹窗基建真源）
//!
//! 设计来源说明（仅注释）：本范式参考「参考底模」的表单规格声明思路落地为
//! 本仓自有实现；全部默认值取自本 crate 既有标准表查询结果，绝不内置凭空数值。
//!
//! - [`FieldSpec`]：单个弹窗参数字段声明（编码 / 显示名 / 单位 / 默认值来源 /
//!   数值范围或枚举集校验 / 联动组归属）；
//! - [`FieldSpecGroup`]：一组字段 + 联动触发键 + 规格摘要，由 [`saddle_field_spec_group`]
//!   等构建函数直接引用标准表查询结果组装；
//! - [`FieldValues`]：字段编码 → 当前值集合（serde 可持久化）。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::catalog::StandardsCatalog;
use crate::vessel_flange::VesselFlangeType;

/// 弹窗字段当前值（数值 / 文本 / 布尔）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "v")]
pub enum FieldValue {
    /// 数值（mm / MPa / ° / 件数等，统一以 f64 承载）
    Num(f64),
    /// 文本（材料牌号 / 型式代号 / 材质等）
    Text(String),
    /// 布尔开关（复选框：如人孔挡板 / 补强圈信号孔 / 吊耳切线骑跨等）
    Bool(bool),
}

impl FieldValue {
    /// 展示用短文本（覆盖横幅与备注区共用）
    #[must_use]
    pub fn render(&self) -> String {
        match self {
            Self::Num(v) => {
                if (v - v.round()).abs() < 1e-6 {
                    format!("{}", v.round() as i64)
                } else {
                    format!("{v:.1}")
                }
            }
            Self::Text(s) => s.clone(),
            Self::Bool(b) => if *b { "是" } else { "否" }.to_string(),
        }
    }
}

/// 字段控件渲染偏好（默认 `Auto` 按值与校验规则自动选择，枚举优先可搜索下拉）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldControlKind {
    /// 自动推导（布尔→复选框，枚举→可搜索下拉，数值→拖拽，自由文本→单行输入）
    #[default]
    Auto,
    /// 复选框控件
    Checkbox,
    /// 标准表驱动可搜索下拉框（下拉优先，替代自由输入和平铺按钮）
    SearchableDropdown,
    /// 紧凑分段按钮（仅限少量互斥选项）
    SegmentedButtons,
    /// 带单位数值拖拽控件
    NumericDrag,
}

/// 数值范围或枚举集校验规则（范围沿用弹窗既有钳位，枚举集引用既有选项）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub enum FieldRange {
    /// 无校验
    #[default]
    None,
    /// 数值闭区间 `[min, max]`
    Range {
        /// 最小值
        min: f64,
        /// 最大值
        max: f64,
    },
    /// 文本枚举集（选项与弹窗既有快选一致）
    EnumSet(Vec<String>),
}

/// 单个弹窗参数字段声明
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldSpec {
    /// 字段编码（弹窗内部唯一，如 `do_mm`）
    pub code: String,
    /// 显示名（如「外径 Do」）
    pub label: String,
    /// 单位标签（如「mm」；无量纲传空串）
    pub unit_label: String,
    /// 默认值（构建函数直接取自标准表查询结果）
    pub default: FieldValue,
    /// 默认值来源说明（引用标准编号，可溯源）
    pub default_source: String,
    /// 数值范围或枚举集校验
    pub range: FieldRange,
    /// 联动组归属（`std` = 随联动触发键刷新；空串 = 独立字段不参与联动）
    pub linkage_group: String,
    /// 控件渲染偏好（默认 `Auto`，枚举集默认可搜索下拉）
    #[serde(default)]
    pub control_kind: FieldControlKind,
    /// 2D 示意图标注锚点编码（如 `"D"` / `"C"` / `"H"` / `"f1"`；悬停或聚焦时高亮对应标注）
    #[serde(default)]
    pub diagram_anchor: String,
    /// 用户覆写偏离标准值时是否需要显式非标确认
    #[serde(default)]
    pub requires_override_confirm: bool,
}

impl FieldSpec {
    /// 数值字段构建辅助
    #[must_use]
    pub fn number(
        code: &str,
        label: &str,
        unit: &str,
        default: f64,
        source: &str,
        range: FieldRange,
        linkage_group: &str,
    ) -> Self {
        Self {
            code: code.to_string(),
            label: label.to_string(),
            unit_label: unit.to_string(),
            default: FieldValue::Num(default),
            default_source: source.to_string(),
            range,
            linkage_group: linkage_group.to_string(),
            control_kind: FieldControlKind::NumericDrag,
            diagram_anchor: String::new(),
            requires_override_confirm: !linkage_group.is_empty(),
        }
    }

    /// 文本字段构建辅助（自由输入）
    #[must_use]
    pub fn text(code: &str, label: &str, default: &str, source: &str, linkage_group: &str) -> Self {
        Self {
            code: code.to_string(),
            label: label.to_string(),
            unit_label: String::new(),
            default: FieldValue::Text(default.to_string()),
            default_source: source.to_string(),
            range: FieldRange::None,
            linkage_group: linkage_group.to_string(),
            control_kind: FieldControlKind::Auto,
            diagram_anchor: String::new(),
            requires_override_confirm: false,
        }
    }

    /// 枚举集字段构建辅助（默认采用可搜索标准下拉框，替代平铺按钮）
    #[must_use]
    pub fn choice(
        code: &str,
        label: &str,
        default: &str,
        allowed: &[&str],
        source: &str,
        linkage_group: &str,
    ) -> Self {
        Self {
            code: code.to_string(),
            label: label.to_string(),
            unit_label: String::new(),
            default: FieldValue::Text(default.to_string()),
            default_source: source.to_string(),
            range: FieldRange::EnumSet(allowed.iter().map(|s| (*s).to_string()).collect()),
            linkage_group: linkage_group.to_string(),
            control_kind: FieldControlKind::SearchableDropdown,
            diagram_anchor: String::new(),
            requires_override_confirm: !linkage_group.is_empty(),
        }
    }

    /// 布尔开关字段构建辅助（复选框控件）
    #[must_use]
    pub fn bool_flag(
        code: &str,
        label: &str,
        default: bool,
        source: &str,
        linkage_group: &str,
    ) -> Self {
        Self {
            code: code.to_string(),
            label: label.to_string(),
            unit_label: String::new(),
            default: FieldValue::Bool(default),
            default_source: source.to_string(),
            range: FieldRange::None,
            linkage_group: linkage_group.to_string(),
            control_kind: FieldControlKind::Checkbox,
            diagram_anchor: String::new(),
            requires_override_confirm: false,
        }
    }

    /// 设置控件渲染偏好（链式）
    #[must_use]
    pub const fn with_control_kind(mut self, kind: FieldControlKind) -> Self {
        self.control_kind = kind;
        self
    }

    /// 绑定 2D 示意图标注锚点（链式）
    #[must_use]
    pub fn with_diagram_anchor(mut self, anchor: &str) -> Self {
        self.diagram_anchor = anchor.to_string();
        self
    }

    /// 设置是否需要非标覆写确认（链式）
    #[must_use]
    pub const fn with_override_confirm(mut self, required: bool) -> Self {
        self.requires_override_confirm = required;
        self
    }

    /// 枚举集允许值（非枚举集返回空切片）
    #[must_use]
    pub fn allowed_text_values(&self) -> &[String] {
        match &self.range {
            FieldRange::EnumSet(items) => items,
            _ => &[],
        }
    }
}

/// 字段规格组（名称 + 执行标准 + 规格摘要 + 联动触发键 + 字段列表）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FieldSpecGroup {
    /// 组名（如「NB/T 47065.1 鞍座关联参数」）
    pub name: String,
    /// 执行标准编号（含年号）
    pub standard_code: String,
    /// 命中原表规格摘要（一行展示，引用原表字段值）
    pub spec_summary: String,
    /// 联动触发键字段编码（变更后同组字段重取标准默认值）
    pub linkage_trigger_codes: Vec<String>,
    /// 字段列表
    pub fields: Vec<FieldSpec>,
}

impl FieldSpecGroup {
    /// 基础组构建
    #[must_use]
    pub fn new(name: &str, standard_code: &str) -> Self {
        Self {
            name: name.to_string(),
            standard_code: standard_code.to_string(),
            spec_summary: String::new(),
            linkage_trigger_codes: Vec::new(),
            fields: Vec::new(),
        }
    }

    /// 追加字段（链式）
    #[must_use]
    pub fn with_field(mut self, spec: FieldSpec) -> Self {
        self.fields.push(spec);
        self
    }

    /// 追加多个字段（链式）
    #[must_use]
    pub fn with_fields(mut self, specs: impl IntoIterator<Item = FieldSpec>) -> Self {
        self.fields.extend(specs);
        self
    }

    /// 设置规格摘要（链式）
    #[must_use]
    pub fn with_summary(mut self, summary: &str) -> Self {
        self.spec_summary = summary.to_string();
        self
    }

    /// 设置联动触发键（链式）
    #[must_use]
    pub fn with_triggers(mut self, codes: &[&str]) -> Self {
        self.linkage_trigger_codes = codes.iter().map(|c| (*c).to_string()).collect();
        self
    }

    /// 按字段编码取规格
    #[must_use]
    pub fn spec(&self, code: &str) -> Option<&FieldSpec> {
        self.fields.iter().find(|f| f.code == code)
    }

    /// 按字段编码取规格（可变）
    #[must_use]
    pub fn spec_mut(&mut self, code: &str) -> Option<&mut FieldSpec> {
        self.fields.iter_mut().find(|f| f.code == code)
    }

    /// 校验当前值集合：越界 / 越集返回错误说明，合规返回空
    #[must_use]
    pub fn validate(&self, values: &FieldValues) -> Vec<String> {
        let mut errs = Vec::new();
        for f in &self.fields {
            let Some(v) = values.0.get(&f.code) else {
                continue;
            };
            match (&f.range, v) {
                (FieldRange::Range { min, max }, FieldValue::Num(n)) => {
                    if !(min..=max).contains(&n) {
                        errs.push(format!(
                            "{} 超出 {:.0}~{:.0} {} 范围",
                            f.label, min, max, f.unit_label
                        ));
                    }
                }
                (FieldRange::EnumSet(items), FieldValue::Text(s)) if !items.contains(s) => {
                    errs.push(format!("{} 不在允许选项集内", f.label));
                }
                _ => {}
            }
        }
        errs
    }
}

/// 字段编码 → 当前值集合（serde 可持久化，跨会话保留弹窗表单值）
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct FieldValues(pub BTreeMap<String, FieldValue>);

impl FieldValues {
    /// 空集合
    #[must_use]
    pub fn new() -> Self {
        Self(BTreeMap::new())
    }

    /// 取数值
    #[must_use]
    pub fn get_num(&self, code: &str) -> Option<f64> {
        match self.0.get(code) {
            Some(FieldValue::Num(v)) => Some(*v),
            _ => None,
        }
    }

    /// 取文本
    #[must_use]
    pub fn get_text(&self, code: &str) -> Option<&str> {
        match self.0.get(code) {
            Some(FieldValue::Text(s)) => Some(s.as_str()),
            _ => None,
        }
    }

    /// 取布尔值
    #[must_use]
    pub fn get_bool(&self, code: &str) -> Option<bool> {
        match self.0.get(code) {
            Some(FieldValue::Bool(b)) => Some(*b),
            _ => None,
        }
    }

    /// 写数值
    pub fn set_num(&mut self, code: &str, v: f64) {
        self.0.insert(code.to_string(), FieldValue::Num(v));
    }

    /// 写文本
    pub fn set_text(&mut self, code: &str, v: &str) {
        self.0
            .insert(code.to_string(), FieldValue::Text(v.to_string()));
    }

    /// 写布尔值
    pub fn set_bool(&mut self, code: &str, v: bool) {
        self.0.insert(code.to_string(), FieldValue::Bool(v));
    }
}

// ---------------------------------------------------------------------------
// 试点元件规格组构建（默认值全部引用标准表查询结果，零编造）
// ---------------------------------------------------------------------------

/// NB/T 47065.1-2018 鞍座关联参数规格组。
///
/// 默认值链：按 `(型式, 包角, DN)` 精确查原表，未命中时保留自定义尺寸。
#[must_use]
pub fn saddle_field_spec_group(
    series: &str,
    wrap_angle_deg: u32,
    dn_mm: u32,
    parent_di_mm: f64,
) -> FieldSpecGroup {
    let rec = StandardsCatalog::find_saddle(series, wrap_angle_deg, dn_mm);
    let mut group = FieldSpecGroup::new("NB/T 47065.1 鞍座关联参数", "NB/T 47065.1-2018")
        .with_triggers(&["saddle_type", "wrap_angle_deg", "parent_di_mm"]);
    if let Some(rec) = rec {
        group = group
            .with_summary(&format!(
                "{} DN{} ({:.0}°) — 允许载荷 {:.0} kN，单座重 {:.1} kg",
                rec.saddle_type.as_str(),
                rec.dn_mm,
                rec.wrap_angle_deg,
                rec.allowable_load_kn,
                rec.weight_kg
            ))
            .with_field(FieldSpec::number(
                "center_height_h",
                "中心高 H",
                "mm",
                parent_di_mm * 0.5 + rec.axis_height_h,
                &format!(
                    "{} 原表净高 h={:.0} mm 与母壳 Di/2 推算",
                    rec.standard, rec.axis_height_h
                ),
                FieldRange::Range {
                    min: 400.0,
                    max: 5000.0,
                },
                "std",
            ))
            .with_field(FieldSpec::number(
                "base_width_b1",
                "底板宽 b1",
                "mm",
                rec.base_plate_len_b1,
                &format!("{} 原表回填 ({}°包角)", rec.standard, rec.wrap_angle_deg),
                FieldRange::Range {
                    min: 120.0,
                    max: 600.0,
                },
                "std",
            ));
    }
    group
}

/// NB/T 47021~47023-2012 设备法兰关联参数规格组（未命中原表返回 `None`，不造数）
#[must_use]
pub fn vessel_flange_field_spec_group(
    flange_type: VesselFlangeType,
    pn_bar: u32,
    dn_mm: u32,
) -> Option<FieldSpecGroup> {
    let rec = StandardsCatalog::find_vessel_flange(flange_type, pn_bar, dn_mm)?;
    let type_code = match flange_type {
        VesselFlangeType::TypeAFlatWeld => "A",
        VesselFlangeType::TypeBFlatWeld => "B",
        VesselFlangeType::LongWeldNeck => "WN",
    };
    Some(
        FieldSpecGroup::new("NB/T 47021~47023 设备法兰关联参数", rec.standard)
            .with_triggers(&["flange_type", "pn_mpa", "di_mm"])
            .with_summary(&format!(
                "{type_code} {} DN{} — D={:.0} K={:.0} {}-Φ{:.0} C={:.0} H={:.0} ({})",
                rec.standard,
                rec.pn_label(),
                rec.dn_mm,
                rec.flange_od,
                rec.bolt_circle,
                rec.bolt_count,
                rec.bolt_hole_dia,
                rec.thickness_c,
                rec.total_height_h
            ))
            .with_field(FieldSpec::number(
                "do_mm",
                "外径 Do",
                "mm",
                rec.flange_od,
                &format!("{} 原表回填", rec.standard),
                FieldRange::Range {
                    min: 260.0,
                    max: 6600.0,
                },
                "std",
            ))
            .with_field(FieldSpec::number(
                "height_mm",
                "总高 H",
                "mm",
                rec.total_height_h,
                &format!("{} 原表回填", rec.standard),
                FieldRange::Range {
                    min: 40.0,
                    max: 500.0,
                },
                "std",
            ))
            .with_field(FieldSpec::number(
                "bolt_count",
                "螺栓数 n",
                "",
                f64::from(rec.bolt_count),
                &format!("{} 原表回填", rec.standard),
                FieldRange::Range {
                    min: 8.0,
                    max: 96.0,
                },
                "std",
            ))
            .with_field(FieldSpec::number(
                "bolt_dia_mm",
                "螺柱规格 M",
                "mm",
                rec.bolt_diameter_mm(),
                &format!("{} 原表螺栓孔 Φ{:.0} 反推", rec.standard, rec.bolt_hole_dia),
                FieldRange::Range {
                    min: 12.0,
                    max: 64.0,
                },
                "std",
            )),
    )
}

/// NB/T 47017-2011 / HG/T 21619~21620-1986 视镜关联参数规格组。
///
/// 视镜检索为最近邻匹配（恒命中），默认值严格取自命中原表记录；
/// 标准表为空时回退空字段组（仅保留组名与执行标准，不造数）。
/// 玻璃材质枚举集沿用既有弹窗快选三项（NB/T 47017 视镜玻璃常用材质）。
#[must_use]
pub fn sight_glass_field_spec_group(is_oblong: bool, dn_mm: u32, pn_bar: u32) -> FieldSpecGroup {
    let Some(rec) = StandardsCatalog::find_sight_glass(is_oblong, dn_mm, pn_bar) else {
        return FieldSpecGroup::new(
            "NB/T 47017 / HG/T 21619~21620 视镜关联参数",
            "NB/T 47017-2011",
        )
        .with_triggers(&["glass_kind", "dn_mm", "pn_mpa"]);
    };
    let slot_txt = if rec.slot_length_mm > 0.0 {
        format!(" | 视窗长{:.0} mm", rec.slot_length_mm)
    } else {
        String::new()
    };
    let mut group = FieldSpecGroup::new("NB/T 47017 / HG/T 21619~21620 视镜关联参数", rec.standard)
        .with_triggers(&["glass_kind", "dn_mm", "pn_mpa"])
        .with_summary(&format!(
            "{} DN{} PN{} — 外径/宽 {:.0} mm{} | {}×{}",
            rec.standard,
            rec.dn_mm,
            rec.pn_bar,
            rec.outer_dia_or_width_mm,
            slot_txt,
            rec.bolt_count,
            rec.bolt_spec
        ))
        .with_field(FieldSpec::number(
            "dn_mm",
            "通径 DN",
            "mm",
            f64::from(rec.dn_mm),
            &format!("{} 原表回填", rec.standard),
            FieldRange::Range {
                min: 50.0,
                max: 300.0,
            },
            "std",
        ))
        .with_field(FieldSpec::number(
            "pn_mpa",
            "公称压力 PN",
            "MPa",
            f64::from(rec.pn_bar) / 10.0,
            &format!("{} 原表回填", rec.standard),
            FieldRange::Range {
                min: 0.25,
                max: 4.0,
            },
            "std",
        ))
        .with_field(FieldSpec::choice(
            "glass_material",
            "玻璃材质",
            "钢化硼硅玻璃",
            &["钢化硼硅玻璃", "硼硅玻璃", "石英玻璃"],
            "NB/T 47017 视镜玻璃常用材质（既有弹窗快选集）",
            "",
        ));
    if rec.slot_length_mm > 0.0 {
        group = group.with_field(FieldSpec::number(
            "slot_length_mm",
            "长圆视窗长",
            "mm",
            rec.slot_length_mm,
            &format!("{} 原表回填", rec.standard),
            FieldRange::Range {
                min: 160.0,
                max: 800.0,
            },
            "std",
        ));
    }
    group
}

// ---------------------------------------------------------------------------
// 设备法兰全量规格组（弹窗层派生细部以载荷结构传入，默认值仍全部可溯源）
// ---------------------------------------------------------------------------

/// 设备法兰弹窗当前值载荷（未命中原表时作为各基础字段默认值，不参与联动）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VesselFlangeCurrentValues {
    /// 外径 Do (mm)
    pub do_mm: f64,
    /// 总高 H (mm)
    pub height_mm: f64,
    /// 螺栓数 n
    pub bolt_count: u32,
    /// 螺柱规格 M (mm)
    pub bolt_dia_mm: f64,
}

/// 设备法兰细部派生值载荷（由弹窗层既有派生函数提供，其内部以原表记录为基底）
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VesselFlangeDetailDerived {
    /// 法兰盘厚 C (mm)
    pub ring_thickness_mm: f64,
    /// 锥颈高 h2 (mm)
    pub neck_height_h2_mm: f64,
    /// 直边高 h1 (mm)
    pub straight_height_h1_mm: f64,
    /// 过渡圆弧 R (mm)
    pub fillet_r_mm: f64,
    /// 密封面 d (mm)
    pub facing_d_mm: f64,
    /// 突面高 f1 (mm)
    pub facing_f1_mm: f64,
    /// 台阶 f2 (mm)
    pub facing_f2_mm: f64,
    /// 槽深 f3 (mm)
    pub facing_f3_mm: f64,
    /// 螺柱长 L (mm)
    pub stud_length_mm: f64,
}

/// NB/T 47021~47023-2012 设备法兰全量规格组：原表命中字段 + 细部派生字段。
///
/// 默认值全部引用标准表查询结果或调用方传入的既有派生载荷（其内部亦以原表记录为
/// 基底），来源说明逐字段可溯源；未命中原表时基础字段以当前值为默认且不参与联动。
#[must_use]
pub fn vessel_flange_full_field_spec_group(
    flange_type: VesselFlangeType,
    pn_bar: u32,
    dn_mm: u32,
    current: &VesselFlangeCurrentValues,
    detail: &VesselFlangeDetailDerived,
) -> FieldSpecGroup {
    let std_code = match flange_type {
        VesselFlangeType::TypeAFlatWeld => "NB/T 47021-2012",
        VesselFlangeType::TypeBFlatWeld => "NB/T 47022-2012",
        VesselFlangeType::LongWeldNeck => "NB/T 47023-2012",
    };
    let hit = StandardsCatalog::find_vessel_flange(flange_type, pn_bar, dn_mm);
    let src_base = |suffix: &str| -> String {
        if hit.is_some() {
            format!("{std_code} {suffix}")
        } else {
            "未命中 NB/T 47021~47023 原表（自定义尺寸，不参与标准联动）".to_string()
        }
    };
    let linkage = if hit.is_some() { "std" } else { "" };
    let mut group =
        vessel_flange_field_spec_group(flange_type, pn_bar, dn_mm).unwrap_or_else(|| {
            FieldSpecGroup::new("设备法兰关联参数（未命中原表）", std_code)
                .with_summary("未命中 NB/T 47021~47023 原表，按自定义尺寸建模")
                .with_triggers(&["flange_type", "pn_mpa", "di_mm"])
        });
    // 未命中时基础字段以当前值为默认补齐（命中时 vessel_flange_field_spec_group 已含）
    if hit.is_none() {
        group = group
            .with_field(FieldSpec::number(
                "do_mm",
                "外径 Do",
                "mm",
                current.do_mm,
                &src_base("原表回填"),
                FieldRange::Range {
                    min: 260.0,
                    max: 6600.0,
                },
                linkage,
            ))
            .with_field(FieldSpec::number(
                "height_mm",
                "总高 H",
                "mm",
                current.height_mm,
                &src_base("原表回填"),
                FieldRange::Range {
                    min: 40.0,
                    max: 500.0,
                },
                linkage,
            ))
            .with_field(FieldSpec::number(
                "bolt_count",
                "螺栓数 n",
                "",
                f64::from(current.bolt_count),
                &src_base("原表回填"),
                FieldRange::Range {
                    min: 8.0,
                    max: 96.0,
                },
                linkage,
            ))
            .with_field(FieldSpec::number(
                "bolt_dia_mm",
                "螺柱规格 M",
                "mm",
                current.bolt_dia_mm,
                &src_base("原表回填"),
                FieldRange::Range {
                    min: 12.0,
                    max: 64.0,
                },
                linkage,
            ));
    }
    let type_code = match flange_type {
        VesselFlangeType::TypeAFlatWeld => "A",
        VesselFlangeType::TypeBFlatWeld => "B",
        VesselFlangeType::LongWeldNeck => "WN",
    };
    if let Some(vf) = hit {
        group.spec_summary = format!(
            "{type_code} {} DN{} — D={:.0} K={:.0} {}-Φ{:.0} C={:.0} H={:.0} ({})",
            vf.pn_label(),
            vf.dn_mm,
            vf.flange_od,
            vf.bolt_circle,
            vf.bolt_count,
            vf.bolt_hole_dia,
            vf.thickness_c,
            vf.total_height_h,
            vf.standard
        );
    }
    let mut group = group
        .with_field(FieldSpec::number(
            "ring_thickness_mm",
            "法兰盘厚 C",
            "mm",
            detail.ring_thickness_mm,
            &src_base(&format!(
                "原表 C={:.0} 回填（δ 下限校核）",
                hit.map_or(0.0, |vf| vf.thickness_c)
            )),
            FieldRange::Range {
                min: 12.0,
                max: 300.0,
            },
            linkage,
        ))
        .with_field(FieldSpec::number(
            "neck_height_h2_mm",
            "锥颈高 h2",
            "mm",
            detail.neck_height_h2_mm,
            &src_base("原表 H/C 派生"),
            FieldRange::Range {
                min: 0.0,
                max: 300.0,
            },
            linkage,
        ))
        .with_field(FieldSpec::number(
            "straight_height_h1_mm",
            "直边高 h1",
            "mm",
            detail.straight_height_h1_mm,
            &src_base("原表 H/C 派生"),
            FieldRange::Range {
                min: 0.0,
                max: 150.0,
            },
            linkage,
        ))
        .with_field(FieldSpec::number(
            "fillet_r_mm",
            "过渡圆弧 R",
            "mm",
            detail.fillet_r_mm,
            "按法兰型式设计惯例取值 (甲型4/乙型6/长颈8 mm，既有弹窗惯例)",
            FieldRange::Range {
                min: 0.0,
                max: 50.0,
            },
            linkage,
        ))
        .with_field(FieldSpec::number(
            "facing_d_mm",
            "密封面 d",
            "mm",
            detail.facing_d_mm,
            &src_base(&format!(
                "原表 d={:.0} 回填",
                hit.map_or(0.0, |vf| vf.rf_dia_d)
            )),
            FieldRange::Range {
                min: 200.0,
                max: 6500.0,
            },
            linkage,
        ))
        .with_field(FieldSpec::number(
            "facing_f1_mm",
            "突面高 f1",
            "mm",
            detail.facing_f1_mm,
            &src_base(&format!(
                "原表 f1={:.0} 回填",
                hit.map_or(0.0, |vf| vf.rf_height_f1)
            )),
            FieldRange::Range {
                min: 0.0,
                max: 20.0,
            },
            linkage,
        ))
        .with_field(FieldSpec::number(
            "facing_f2_mm",
            "台阶 f2",
            "mm",
            detail.facing_f2_mm,
            &src_base("NB/T 47020 密封面台阶派生"),
            FieldRange::Range {
                min: 0.0,
                max: 20.0,
            },
            linkage,
        ))
        .with_field(FieldSpec::number(
            "facing_f3_mm",
            "槽深 f3",
            "mm",
            detail.facing_f3_mm,
            &src_base("NB/T 47020 密封面槽深派生"),
            FieldRange::Range {
                min: 0.0,
                max: 20.0,
            },
            linkage,
        ))
        .with_field(FieldSpec::number(
            "stud_length_mm",
            "螺柱长 L",
            "mm",
            detail.stud_length_mm,
            &src_base("NB/T 47027-2012 算长回填"),
            FieldRange::Range {
                min: 40.0,
                max: 800.0,
            },
            linkage,
        ));
    for (code, anchor) in [
        ("do_mm", "D"),
        ("height_mm", "H"),
        ("bolt_count", "n"),
        ("bolt_dia_mm", "M"),
        ("ring_thickness_mm", "C"),
        ("neck_height_h2_mm", "h2"),
        ("straight_height_h1_mm", "h1"),
        ("fillet_r_mm", "R"),
        ("facing_d_mm", "d"),
        ("facing_f1_mm", "f1"),
        ("facing_f2_mm", "f2"),
        ("facing_f3_mm", "f3"),
        ("stud_length_mm", "L"),
    ] {
        if let Some(f) = group.spec_mut(code) {
            f.diagram_anchor = anchor.to_string();
        }
    }
    group
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vessel_flange::VesselFlangeType;

    /// 鞍座规格组默认值必须与 NB/T 47065.1 原表查询结果逐值一致（零编造）
    #[test]
    fn saddle_group_defaults_match_standard_record() -> Result<(), String> {
        let di = 1000.0_f64;
        let group = saddle_field_spec_group("BI", 120, 1000, di);
        let rec =
            StandardsCatalog::find_saddle("BI", 120, 1000).ok_or("标准表应收录 BI/DN1000/120°")?;
        let center = group
            .spec("center_height_h")
            .ok_or("鞍座组应含中心高字段")?;
        let FieldValue::Num(h) = &center.default else {
            return Err("中心高默认值应为数值".to_string());
        };
        assert!(
            (h - (di * 0.5 + rec.axis_height_h)).abs() < 1e-6,
            "中心高默认值 = Di/2 + 原表净高 h"
        );
        let b1 = group.spec("base_width_b1").ok_or("应含底板宽字段")?;
        let FieldValue::Num(w) = &b1.default else {
            return Err("底板宽默认值应为数值".to_string());
        };
        assert!((w - rec.base_plate_len_b1).abs() < 1e-6);
        // 默认值来源必须引用标准编号，可溯源
        assert!(
            center.default_source.contains("NB/T 47065.1"),
            "来源说明应含标准编号: {}",
            center.default_source
        );
        // 联动触发键与联动组归属
        assert!(
            group
                .linkage_trigger_codes
                .iter()
                .any(|c| c == "saddle_type")
        );
        assert_eq!(center.linkage_group, "std");
        // 规格摘要必须引用原表型号与允许载荷
        assert!(group.spec_summary.contains("BI"));
        Ok(())
    }

    /// 鞍座型式未命中原表时不跨型式回退
    #[test]
    fn saddle_group_keeps_unmatched_type_custom() -> Result<(), String> {
        let group = saddle_field_spec_group("A", 150, 1200, 1200.0);
        assert!(
            group.spec("base_width_b1").is_none(),
            "未命中型式不得继承其他型式的标准尺寸"
        );
        Ok(())
    }

    /// 设备法兰规格组默认值与 NB/T 47021~47023 原表记录逐值一致
    #[test]
    fn vessel_flange_group_defaults_match_record() -> Result<(), String> {
        if !crate::vessel_flange::VESSEL_FLANGE_TRANSCRIPTION_REVIEWED {
            assert!(
                vessel_flange_field_spec_group(VesselFlangeType::TypeAFlatWeld, 16, 500).is_none()
            );
            return Ok(());
        }
        let group = vessel_flange_field_spec_group(VesselFlangeType::TypeAFlatWeld, 16, 500)
            .ok_or("NB/T 47021 应收录 DN500/PN16")?;
        let rec = StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeAFlatWeld, 16, 500)
            .ok_or("标准表应收录该规格")?;
        let checks = [
            ("do_mm", rec.flange_od),
            ("height_mm", rec.total_height_h),
            ("bolt_count", f64::from(rec.bolt_count)),
            ("bolt_dia_mm", rec.bolt_diameter_mm()),
        ];
        for (code, expect) in checks {
            let f = group.spec(code).ok_or(format!("缺字段 {code}"))?;
            let FieldValue::Num(v) = &f.default else {
                return Err(format!("{code} 默认值应为数值"));
            };
            assert!((v - expect).abs() < 1e-6, "{code}: {v} ≠ {expect}");
        }
        assert!(group.spec_summary.contains(rec.standard));
        Ok(())
    }

    /// 视镜规格组默认值与 NB/T 47017 / HG/T 21619~21620 原表记录一致，且含材质枚举集
    #[test]
    fn sight_glass_group_defaults_match_record() -> Result<(), String> {
        let group = sight_glass_field_spec_group(false, 80, 6);
        let rec = StandardsCatalog::find_sight_glass(false, 80, 6).ok_or("标准表应收录该规格")?;
        let dn = group.spec("dn_mm").ok_or("缺 dn_mm")?;
        let FieldValue::Num(v) = &dn.default else {
            return Err("dn_mm 默认值应为数值".to_string());
        };
        assert!((v - f64::from(rec.dn_mm)).abs() < 1e-6);
        let pn = group.spec("pn_mpa").ok_or("缺 pn_mpa")?;
        let FieldValue::Num(p) = &pn.default else {
            return Err("pn_mpa 默认值应为数值".to_string());
        };
        assert!((p - f64::from(rec.pn_bar) / 10.0).abs() < 1e-6);
        // 长圆形组才含长圆视窗长字段；圆形组不含
        assert!(group.spec("slot_length_mm").is_none());
        let ob = sight_glass_field_spec_group(true, 100, 6);
        assert!(ob.spec("slot_length_mm").is_some());
        // 玻璃材质为枚举集校验
        let gm = ob.spec("glass_material").ok_or("缺玻璃材质")?;
        assert!(
            gm.allowed_text_values().iter().any(|s| s == "钢化硼硅玻璃"),
            "枚举集应含既有弹窗玻璃材质选项"
        );
        Ok(())
    }

    /// 设备法兰未命中规格时返回 None，不静默造数；视镜检索为最近邻匹配，
    /// 无命中态，但默认值仍必须严格取自命中原表记录
    #[test]
    fn sight_glass_group_returns_none_when_no_record() {
        // 设备法兰为精确检索：未命中规格返回 None，不静默造数
        assert!(vessel_flange_field_spec_group(VesselFlangeType::TypeBFlatWeld, 63, 200).is_none());
        // 视镜为最近邻检索（恒命中）：规格组仍存在，但默认值必须严格取自命中原表记录
        let group = sight_glass_field_spec_group(false, 123, 6);
        let Some(rec) = StandardsCatalog::find_sight_glass(false, 123, 6) else {
            return;
        };
        let Some(dn) = group.spec("dn_mm") else {
            return;
        };
        let FieldValue::Num(v) = &dn.default else {
            return;
        };
        assert!(
            (v - f64::from(rec.dn_mm)).abs() < 1e-6,
            "无精确收录时默认值取最近邻原表记录 DN{}",
            rec.dn_mm
        );
        assert!(
            dn.default_source.contains(rec.standard),
            "来源说明应引用命中原表标准编号: {}",
            dn.default_source
        );
    }

    /// 数值范围与枚举集校验：越界/越集报错，合规为空
    #[test]
    fn validate_reports_out_of_range_and_out_of_set() -> Result<(), String> {
        let group = saddle_field_spec_group("BI", 120, 1000, 1000.0);
        let mut vals = FieldValues::new();
        vals.set_num("center_height_h", 300.0); // 低于下限 400
        vals.set_num("base_width_b1", 250.0);
        let errs = group.validate(&vals);
        assert_eq!(errs.len(), 1, "应只报中心高越界: {errs:?}");
        assert!(errs[0].contains("中心高"));
        vals.set_num("center_height_h", 800.0);
        assert!(group.validate(&vals).is_empty(), "合规值不应报错");

        let ob = sight_glass_field_spec_group(true, 100, 6);
        let mut bad = FieldValues::new();
        bad.set_text("glass_material", "普通玻璃");
        let errs2 = ob.validate(&bad);
        assert!(!errs2.is_empty(), "枚举集外材质应报错");
        bad.set_text("glass_material", "石英玻璃");
        assert!(ob.validate(&bad).is_empty());
        Ok(())
    }

    /// 设备法兰全量规格组：基础字段对齐原表、细部字段取传入派生载荷、默认值过校验
    #[test]
    fn vessel_flange_full_group_tracks_record_and_detail() -> Result<(), String> {
        if !crate::vessel_flange::VESSEL_FLANGE_TRANSCRIPTION_REVIEWED {
            let group = vessel_flange_full_field_spec_group(
                VesselFlangeType::TypeAFlatWeld,
                16,
                500,
                &VesselFlangeCurrentValues {
                    do_mm: 500.0,
                    height_mm: 50.0,
                    bolt_count: 16,
                    bolt_dia_mm: 20.0,
                },
                &VesselFlangeDetailDerived {
                    ring_thickness_mm: 20.0,
                    neck_height_h2_mm: 0.0,
                    straight_height_h1_mm: 0.0,
                    fillet_r_mm: 0.0,
                    facing_d_mm: 250.0,
                    facing_f1_mm: 0.0,
                    facing_f2_mm: 0.0,
                    facing_f3_mm: 0.0,
                    stud_length_mm: 100.0,
                },
            );
            assert!(group.spec_summary.contains("未命中"));
            return Ok(());
        }
        let rec = StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeAFlatWeld, 16, 500)
            .ok_or("NB/T 47021 应收录 DN500/PN16")?;
        let detail = VesselFlangeDetailDerived {
            ring_thickness_mm: rec.thickness_c,
            neck_height_h2_mm: 40.0,
            straight_height_h1_mm: 10.0,
            fillet_r_mm: 4.0,
            facing_d_mm: rec.rf_dia_d,
            facing_f1_mm: rec.rf_height_f1,
            facing_f2_mm: 5.0,
            facing_f3_mm: 4.0,
            stud_length_mm: 90.0,
        };
        let g = vessel_flange_full_field_spec_group(
            VesselFlangeType::TypeAFlatWeld,
            16,
            500,
            &VesselFlangeCurrentValues {
                do_mm: rec.flange_od,
                height_mm: rec.total_height_h,
                bolt_count: rec.bolt_count,
                bolt_dia_mm: rec.bolt_diameter_mm(),
            },
            &detail,
        );
        let num_def = |code: &str| -> Result<f64, String> {
            match g.spec(code).ok_or(format!("缺字段 {code}"))?.default {
                FieldValue::Num(v) => Ok(v),
                _ => Err(format!("{code} 默认值应为数值")),
            }
        };
        assert!((num_def("do_mm")? - rec.flange_od).abs() < 1e-6);
        assert!((num_def("height_mm")? - rec.total_height_h).abs() < 1e-6);
        assert!((num_def("bolt_count")? - f64::from(rec.bolt_count)).abs() < 1e-6);
        assert!((num_def("bolt_dia_mm")? - rec.bolt_diameter_mm()).abs() < 1e-6);
        assert!((num_def("ring_thickness_mm")? - rec.thickness_c).abs() < 1e-6);
        assert!((num_def("neck_height_h2_mm")? - 40.0).abs() < 1e-6);
        assert!((num_def("stud_length_mm")? - 90.0).abs() < 1e-6);
        // 全部默认值通过范围校验（校验横幅常态不显示）
        let mut vals = FieldValues::new();
        for f in &g.fields {
            vals.0.insert(f.code.clone(), f.default.clone());
        }
        assert!(g.validate(&vals).is_empty(), "默认值不应触发校验");
        assert!(g.spec_summary.contains(rec.standard), "摘要应引用标准编号");
        Ok(())
    }

    /// 全量规格组未命中原表：基础字段以当前值为默认且不参与联动（不静默造标准数）
    #[test]
    fn vessel_flange_full_group_without_record_is_independent() {
        assert!(
            StandardsCatalog::find_vessel_flange(VesselFlangeType::TypeBFlatWeld, 63, 200)
                .is_none()
        );
        let g = vessel_flange_full_field_spec_group(
            VesselFlangeType::TypeBFlatWeld,
            63,
            200,
            &VesselFlangeCurrentValues {
                do_mm: 315.0,
                height_mm: 45.0,
                bolt_count: 16,
                bolt_dia_mm: 16.0,
            },
            &VesselFlangeDetailDerived {
                ring_thickness_mm: 20.0,
                neck_height_h2_mm: 0.0,
                straight_height_h1_mm: 0.0,
                fillet_r_mm: 6.0,
                facing_d_mm: 260.0,
                facing_f1_mm: 2.0,
                facing_f2_mm: 5.0,
                facing_f3_mm: 4.0,
                stud_length_mm: 60.0,
            },
        );
        let Some(do_f) = g.spec("do_mm") else {
            return;
        };
        let FieldValue::Num(v) = &do_f.default else {
            return;
        };
        assert!((v - 315.0).abs() < 1e-6, "未命中时默认=当前值");
        assert!(do_f.linkage_group.is_empty(), "未命中字段不参与联动");
    }

    /// 值集合 serde 往返无损（跨会话持久化前置条件）
    #[test]
    fn field_values_serde_roundtrip() -> Result<(), String> {
        let mut vals = FieldValues::new();
        vals.set_num("do_mm", 1330.0);
        vals.set_text("glass_material", "石英玻璃");
        let json = serde_json::to_string(&vals).map_err(|e| e.to_string())?;
        let back: FieldValues = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        assert_eq!(vals, back);
        Ok(())
    }
}
