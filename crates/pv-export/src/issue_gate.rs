//! 签发拦截门：未闭环 TBD / None 必填项的图纸只允许「草稿水印」导出（架构解耦 Phase 2-3）
//!
//! 与 `sei_gate`（SEC-28 四级责任签署防伪水印）互补的第二道出图门禁：
//!
//! - **sei_gate** 管「人是否签齐」——未签署一律叠加防伪水印（`PV_WATERMARK` 层）；
//! - **issue_gate** 管「图是否闭环」——图面上仍存在 `TBD` / 「待定」/「待补」等
//!   未填闭环项时，**拒绝正式签发路径**；仅允许带「草稿」水印导出
//!   （水印实体进 `PV_DRAFT` 草稿图层，经 `DrawingSheet` 驻留表 `CadLayer::Custom`
//!   无损往返），或凭**结构化工程豁免**（明确豁免原因枚举，禁止裸放行）。
//!
//! # 安全属性
//!
//! 豁免必须以 `IssueExemption` 枚举显式传入（含工程理由），不存在「关闭门禁」
//! 的布尔开关；正式签发路径含未闭环项且无豁免时直接返回
//! [`ExportError::IssueGateBlocked`]，**不落盘任何字节**。

use crate::dxf::sheet::{DrawingSheet, Entity2D, TextAlign};
use crate::error::ExportError;
use crate::sei_gate::{SKETCH_WATERMARK_TEXT, SeiComplianceGate, draw_sketch_watermark};
use pv_geom::drafting::{BuiltinLayer, CadLayer, LayerId};
use std::path::Path;

/// 草稿水印图层名（非内建 14 层，经 `DrawingSheet.layer_table` 驻留表登记，
/// R12 写出器按实体引用自动补发 LAYER 表项）
pub const DRAFT_LAYER_NAME: &str = "PV_DRAFT";

/// 草稿水印文字（含未闭环待定项的图纸强制叠加，不可配置、不可关闭）
pub const DRAFT_WATERMARK_TEXT: &str = "草稿 · 含未闭环待定项 · 禁止用于正式签发";

/// 未闭环项标记词（命中任一即视为必填项未闭环；「待签」属 SEC-28 签署链
/// 自管标记，不重复纳入本门禁口径）
const UNCLOSED_MARKERS: [&str; 4] = ["TBD", "待定", "待补", "待录"];

/// 签发意图（决定门禁走向）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueIntent {
    /// 草稿导出：允许未闭环项，存在时强制叠加草稿水印（`PV_DRAFT` 层）
    Draft,
    /// 正式签发：存在未闭环项且无豁免时**拒绝导出**
    FormalIssue,
}

/// 结构化工程豁免原因（正式签发路径放行未闭环项的唯一合法通道，只增不改）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IssueExemption {
    /// 车间内部下料文件：不对外承压施工，标准表外选型允许后补厂核
    WorkshopFabrication,
    /// 内部预审 / 技术评审稿：评审期间允许携带待定项流转
    InternalReview,
    /// 标准表外规格待厂方确认：已锁定采购/技术协议，数值落款前流转
    StdSelectionPending,
}

impl IssueExemption {
    /// 豁免理由的稳定英文代号（落报告 / 日志，双语出口预留）
    #[must_use]
    pub const fn code(self) -> &'static str {
        match self {
            Self::WorkshopFabrication => "workshop_fabrication",
            Self::InternalReview => "internal_review",
            Self::StdSelectionPending => "std_selection_pending",
        }
    }

    /// 豁免理由中文说明（写入门禁结果报告）
    #[must_use]
    pub const fn reason_zh(self) -> &'static str {
        match self {
            Self::WorkshopFabrication => "车间内部下料文件，不对外承压施工",
            Self::InternalReview => "内部预审/技术评审稿，评审期间流转",
            Self::StdSelectionPending => "标准表外规格待厂方确认，已锁定技术协议",
        }
    }
}

/// 单条未闭环项（定位到具体图元，便于弹窗/报告跳转）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnclosedSheetItem {
    /// 图元序号（`DrawingSheet.entities` 下标）
    pub entity_index: usize,
    /// 所在 CAD 图层名
    pub layer: &'static str,
    /// 命中的文字片段（截断展示）
    pub snippet: String,
}

/// 签发拦截门判定结果
#[derive(Debug, Clone, PartialEq)]
pub struct IssueGateOutcome {
    /// 是否已叠加草稿水印（草稿意图且存在未闭环项时为真）
    pub draft_watermark_stamped: bool,
    /// 门禁放行时仍未闭环的项（豁免场景下非空保留备查）
    pub waived_items: Vec<UnclosedSheetItem>,
    /// 生效的豁免原因（`None` = 无豁免放行）
    pub exemption: Option<IssueExemption>,
}

/// 扫描图纸中的未闭环 TBD / None 必填项（口径：TEXT 实体命中未闭环标记词）
#[must_use]
pub fn scan_unclosed_items(sheet: &DrawingSheet) -> Vec<UnclosedSheetItem> {
    let mut items = Vec::new();
    for (idx, entity) in sheet.entities.iter().enumerate() {
        if let Entity2D::Text { layer, content, .. } = entity {
            let trimmed = content.trim();
            if UNCLOSED_MARKERS.iter().any(|m| trimmed.contains(m)) {
                let snippet: String = trimmed.chars().take(40).collect();
                items.push(UnclosedSheetItem {
                    entity_index: idx,
                    layer,
                    snippet,
                });
            }
        }
    }
    items
}

/// 为图纸叠加「草稿」水印（进 `PV_DRAFT` 层，经驻留表登记返回 `CadLayer::Custom`）
///
/// 水印按图幅对角线平铺 3 处、旋转 30°，随图幅自适应字高；幂等：已带同文案
/// 水印时跳过。返回叠加的水印实体数。
pub fn stamp_draft_watermark(sheet: &mut DrawingSheet) -> usize {
    let already = sheet.entities.iter().any(|e| match e {
        Entity2D::Text { content, layer, .. } => {
            *layer == DRAFT_LAYER_NAME && content.contains(DRAFT_WATERMARK_TEXT)
        }
        _ => false,
    });
    if already {
        return 0;
    }
    // 草稿层经驻留表登记：非内建名返回 CadLayer::Custom(LayerId)，
    // 外部 DWG / 客户侧无损往返由 layer_table 携带（CadLayer 驻留表真实消费路径）
    let draft_cad = sheet.intern_layer(DRAFT_LAYER_NAME);
    debug_assert!(matches!(draft_cad, CadLayer::Custom(_)));

    let (w, h) = (
        sheet.paper_width_mm.max(420.0),
        sheet.paper_height_mm.max(297.0),
    );
    let text_h = (w.min(h) * 0.055).clamp(6.0, 40.0);
    let diag = (w * w + h * h).sqrt();
    let positions = [
        (w * 0.28, h * 0.72),
        (w * 0.50, h * 0.50),
        (w * 0.72, h * 0.28),
    ];
    let mut stamped = 0_usize;
    for &(px, py) in &positions {
        sheet.add_text(
            DRAFT_LAYER_NAME,
            px,
            py,
            text_h,
            30.0,
            TextAlign::Center,
            DRAFT_WATERMARK_TEXT,
        );
        stamped += 1;
    }
    let _ = diag;
    stamped
}

/// 草稿水印图层在驻留表中的引用（供写出器 / 预览器对齐图层表；未登记返回 `None`）
#[must_use]
pub fn draft_layer_ref(sheet: &DrawingSheet) -> Option<CadLayer> {
    for i in 0..sheet.layer_table.len() {
        let Ok(idx) = u16::try_from(i) else { break };
        if sheet.layer_table.get(LayerId(idx)) == Some(DRAFT_LAYER_NAME) {
            let cad = CadLayer::Custom(LayerId(idx));
            debug_assert_eq!(sheet.resolve_layer(cad), Some(DRAFT_LAYER_NAME));
            return Some(cad);
        }
    }
    None
}

/// 签发拦截门主入口（sheet → DXF/DWG 写出处的前置校验）
///
/// - [`IssueIntent::FormalIssue`]：存在未闭环项且无豁免 →
///   [`ExportError::IssueGateBlocked`]（拒绝，不落盘）；有豁免 → 放行并记录
///   豁免原因与未闭环清单备查；
/// - [`IssueIntent::Draft`]：存在未闭环项 → 就地叠加草稿水印后放行；无未闭环
///   项 → 直接放行（不加水印）。
///
/// 既有 `export_dxf_to_string` / `export_dwg_to_file` 等常规导出入口**不经本门禁**
/// （由 SEC-28 签署链治理），行为保持不变；本门禁仅作用于显式声明的签发路径。
pub fn enforce_issue_gate(
    sheet: &mut DrawingSheet,
    intent: IssueIntent,
    exemption: Option<IssueExemption>,
) -> Result<IssueGateOutcome, ExportError> {
    let items = scan_unclosed_items(sheet);
    match intent {
        IssueIntent::FormalIssue => {
            if items.is_empty() {
                return Ok(IssueGateOutcome {
                    draft_watermark_stamped: false,
                    waived_items: Vec::new(),
                    exemption: None,
                });
            }
            let Some(reason) = exemption else {
                return Err(ExportError::IssueGateBlocked(format!(
                    "图纸含 {} 处未闭环待定项（首条：[{}] {}），须闭环后签发，或改走草稿水印导出 / 传入结构化工程豁免",
                    items.len(),
                    items.first().map(|i| i.layer).unwrap_or(""),
                    items.first().map(|i| i.snippet.clone()).unwrap_or_default(),
                )));
            };
            Ok(IssueGateOutcome {
                draft_watermark_stamped: false,
                waived_items: items,
                exemption: Some(reason),
            })
        }
        IssueIntent::Draft => {
            if items.is_empty() {
                return Ok(IssueGateOutcome {
                    draft_watermark_stamped: false,
                    waived_items: Vec::new(),
                    exemption,
                });
            }
            let stamped = stamp_draft_watermark(sheet);
            let _ = BuiltinLayer::Watermark.name(); // 口径参照：水印位序仍属内建层，草稿层独立
            Ok(IssueGateOutcome {
                draft_watermark_stamped: stamped > 0,
                waived_items: items,
                exemption,
            })
        }
    }
}

/// 统一出图合规门禁执行结果（串联 `issue_gate` + `sei_gate`）
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComplianceCheckOutcome {
    /// 是否为完整四级签署蓝图
    pub sei_is_blueprint: bool,
    /// 本次是否新叠加了未闭环草稿水印（`PV_DRAFT`）
    pub draft_watermark_stamped: bool,
    /// 本次是否新叠加了缺签草图防伪水印（`PV_WATERMARK`）
    pub sketch_watermark_stamped: bool,
    /// 扫描到的未闭环待定项数量
    pub unclosed_count: usize,
}

/// 统一签发合规上下文（串联 `issue_gate` TBD 闭环检查与 `sei_gate` 四级责任签署检查）
#[derive(Debug, Clone)]
pub struct ExportComplianceContext {
    pub intent: IssueIntent,
    pub sei_gate: SeiComplianceGate,
    pub exemption: Option<IssueExemption>,
}

impl Default for ExportComplianceContext {
    fn default() -> Self {
        Self::draft(None)
    }
}

impl ExportComplianceContext {
    /// 构造草稿导出合规上下文（默认未签署时自动加盖缺签水印，含 TBD 时加盖草稿水印）
    #[must_use]
    pub fn draft(sei_gate: Option<SeiComplianceGate>) -> Self {
        Self {
            intent: IssueIntent::Draft,
            sei_gate: sei_gate.unwrap_or_else(SeiComplianceGate::unsigned),
            exemption: None,
        }
    }

    /// 构造正式签发合规上下文（缺四级签署或含未闭环 TBD 且无豁免时直接拦截）
    #[must_use]
    pub fn formal(sei_gate: SeiComplianceGate, exemption: Option<IssueExemption>) -> Self {
        Self {
            intent: IssueIntent::FormalIssue,
            sei_gate,
            exemption,
        }
    }

    /// 正式签发前置校验（含四级签署完整性检查）
    pub fn check_formal_preconditions(&self) -> Result<(), ExportError> {
        if self.intent == IssueIntent::FormalIssue && !self.sei_gate.is_blueprint() {
            let missing = self
                .sei_gate
                .missing_roles()
                .iter()
                .map(|r| r.label_zh())
                .collect::<Vec<_>>()
                .join("、");
            return Err(ExportError::IssueGateBlocked(format!(
                "正式签发被拦截：未满足 SEC-28 法定施工蓝图条件（许可有效={}，缺失签署=[{}]）",
                self.sei_gate.has_valid_license(),
                missing
            )));
        }
        Ok(())
    }

    /// 检查文本或参数字段中是否含未闭环标记（排除既有水印文字本身，兼容 AutoCAD `\U+XXXX` 编码）
    #[must_use]
    pub fn scan_text_unclosed_count(text: &str) -> usize {
        let mut count = 0_usize;
        for line in text.lines() {
            let trimmed = line.trim();
            let decoded = decode_autocad_unicode_escapes(trimmed);
            if trimmed.contains(DRAFT_WATERMARK_TEXT)
                || trimmed.contains(SKETCH_WATERMARK_TEXT)
                || decoded.contains(DRAFT_WATERMARK_TEXT)
                || decoded.contains(SKETCH_WATERMARK_TEXT)
            {
                continue;
            }
            if UNCLOSED_MARKERS
                .iter()
                .any(|m| trimmed.contains(m) || decoded.contains(m))
            {
                count += 1;
            }
        }
        count
    }

    /// 检查非 DXF 文本载体（如 DWG 伴随 BOM/技术参数）是否在正式签发路径含未闭环项
    pub fn check_text_fields(&self, fields: &[&str]) -> Result<(), ExportError> {
        self.check_formal_preconditions()?;
        if self.intent == IssueIntent::FormalIssue && self.exemption.is_none() {
            let unclosed: usize = fields
                .iter()
                .map(|s| Self::scan_text_unclosed_count(s))
                .sum();
            if unclosed > 0 {
                return Err(ExportError::IssueGateBlocked(format!(
                    "正式签发被拦截：检测到 {unclosed} 处未闭环 TBD/待定项"
                )));
            }
        }
        Ok(())
    }

    /// 对内存 `DrawingSheet` 执行双门禁校验（`issue_gate` + `sei_gate`）
    pub fn enforce_sheet(
        &self,
        sheet: &mut DrawingSheet,
    ) -> Result<ComplianceCheckOutcome, ExportError> {
        self.check_formal_preconditions()?;
        let unclosed_count = scan_unclosed_items(sheet).len();
        let issue_outcome = enforce_issue_gate(sheet, self.intent, self.exemption)?;
        let sei_is_blueprint = self.sei_gate.is_blueprint();
        let mut sketch_watermark_stamped = false;
        if !sei_is_blueprint {
            let already_sketch = sheet.entities.iter().any(|e| match e {
                Entity2D::Text { content, .. } => content.contains(SKETCH_WATERMARK_TEXT),
                _ => false,
            });
            if !already_sketch {
                let (w, h) = (
                    sheet.paper_width_mm.max(420.0),
                    sheet.paper_height_mm.max(297.0),
                );
                let text_h = (w.min(h) * 0.055).clamp(6.0, 40.0);
                draw_sketch_watermark(sheet, &self.sei_gate, w, h, text_h);
                sketch_watermark_stamped = true;
            }
        }
        Ok(ComplianceCheckOutcome {
            sei_is_blueprint,
            draft_watermark_stamped: issue_outcome.draft_watermark_stamped,
            sketch_watermark_stamped,
            unclosed_count,
        })
    }

    /// 对 DXF R12 字符串执行双门禁校验并在草稿模式下按需注入 `PV_DRAFT` / `PV_WATERMARK` 水印实体
    pub fn enforce_dxf_text(
        &self,
        dxf_text: &str,
    ) -> Result<(String, ComplianceCheckOutcome), ExportError> {
        self.check_formal_preconditions()?;
        let unclosed_count = Self::scan_text_unclosed_count(dxf_text);
        if self.intent == IssueIntent::FormalIssue && unclosed_count > 0 && self.exemption.is_none()
        {
            return Err(ExportError::IssueGateBlocked(format!(
                "正式签发被拦截：图纸含 {unclosed_count} 处未闭环 TBD/待定项"
            )));
        }

        let sei_is_blueprint = self.sei_gate.is_blueprint();
        let decoded_all = decode_autocad_unicode_escapes(dxf_text);
        let draft_ascii = encode_dxf_unicode_ascii(DRAFT_WATERMARK_TEXT);
        let sketch_ascii = encode_dxf_unicode_ascii(SKETCH_WATERMARK_TEXT);

        let has_draft_wm = dxf_text.contains(DRAFT_WATERMARK_TEXT)
            || dxf_text.contains(&draft_ascii)
            || decoded_all.contains(DRAFT_WATERMARK_TEXT);
        let has_sketch_wm = dxf_text.contains(SKETCH_WATERMARK_TEXT)
            || dxf_text.contains(&sketch_ascii)
            || decoded_all.contains(SKETCH_WATERMARK_TEXT);

        let need_draft = self.intent == IssueIntent::Draft && unclosed_count > 0 && !has_draft_wm;
        let need_sketch = !sei_is_blueprint && !has_sketch_wm;

        if !need_draft && !need_sketch {
            return Ok((
                dxf_text.to_string(),
                ComplianceCheckOutcome {
                    sei_is_blueprint,
                    draft_watermark_stamped: false,
                    sketch_watermark_stamped: false,
                    unclosed_count,
                },
            ));
        }

        let mut injected = String::new();
        if need_draft {
            injected.push_str(&format_dxf_watermark_text(
                DRAFT_LAYER_NAME,
                &draft_ascii,
                210.0,
                148.0,
                16.0,
                30.0,
            ));
        }
        if need_sketch {
            injected.push_str(&format_dxf_watermark_text(
                BuiltinLayer::Watermark.name(),
                &sketch_ascii,
                210.0,
                110.0,
                14.0,
                30.0,
            ));
        }

        let updated = inject_before_last_endsec(dxf_text, &injected);
        Ok((
            updated,
            ComplianceCheckOutcome {
                sei_is_blueprint,
                draft_watermark_stamped: need_draft,
                sketch_watermark_stamped: need_sketch,
                unclosed_count,
            },
        ))
    }

    /// 对磁盘上的 DXF 文件执行双门禁校验；正式签发被拦截时自动删除文件确保不留脏产物
    pub fn enforce_dxf_file(&self, path: &Path) -> Result<ComplianceCheckOutcome, ExportError> {
        let bytes = std::fs::read(path)?;
        let text = String::from_utf8_lossy(&bytes).into_owned();
        match self.enforce_dxf_text(&text) {
            Ok((updated, outcome)) => {
                if outcome.draft_watermark_stamped || outcome.sketch_watermark_stamped {
                    std::fs::write(path, updated.as_bytes())?;
                }
                Ok(outcome)
            }
            Err(err) => {
                let _ = std::fs::remove_file(path);
                Err(err)
            }
        }
    }
}

fn encode_dxf_unicode_ascii(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_ascii() {
            out.push(ch);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "\\U+{:04X}", ch as u32);
        }
    }
    out
}

fn format_dxf_watermark_text(
    layer: &str,
    text: &str,
    x: f64,
    y: f64,
    height: f64,
    angle_deg: f64,
) -> String {
    format!(
        "0\nTEXT\n8\n{layer}\n10\n{x:.2}\n20\n{y:.2}\n30\n0.0\n40\n{height:.2}\n50\n{angle_deg:.1}\n1\n{text}\n72\n1\n11\n{x:.2}\n21\n{y:.2}\n31\n0.0\n"
    )
}

fn inject_before_last_endsec(dxf: &str, entities_snippet: &str) -> String {
    if let Some(pos) = dxf.rfind("0\r\nENDSEC") {
        let mut out = String::with_capacity(dxf.len() + entities_snippet.len() + 8);
        out.push_str(&dxf[..pos]);
        out.push_str(&entities_snippet.replace('\n', "\r\n"));
        out.push_str(&dxf[pos..]);
        out
    } else if let Some(pos) = dxf.rfind("0\nENDSEC") {
        let mut out = String::with_capacity(dxf.len() + entities_snippet.len() + 8);
        out.push_str(&dxf[..pos]);
        out.push_str(entities_snippet);
        out.push_str(&dxf[pos..]);
        out
    } else {
        let mut out = dxf.to_string();
        out.push_str(entities_snippet);
        out
    }
}

/// 将 AutoCAD DXF `\U+XXXX` 转义还原为 Unicode 字符串以便兼容匹配中文未闭环标记
fn decode_autocad_unicode_escapes(input: &str) -> String {
    if !input.contains("\\U+") && !input.contains("\\u+") {
        return input.to_string();
    }
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' && matches!(chars.peek(), Some('U' | 'u')) {
            let mut lookahead = chars.clone();
            let u_ch = lookahead.next();
            let plus = lookahead.next();
            let mut hex_str = String::with_capacity(4);
            let mut hex_ok = u_ch.is_some() && plus == Some('+');
            if hex_ok {
                for _ in 0..4 {
                    if let Some(hc) = lookahead.next()
                        && hc.is_ascii_hexdigit()
                    {
                        hex_str.push(hc);
                    } else {
                        hex_ok = false;
                        break;
                    }
                }
            }
            if hex_ok
                && let Ok(code) = u32::from_str_radix(&hex_str, 16)
                && let Some(decoded) = char::from_u32(code)
            {
                out.push(decoded);
                chars = lookahead;
                continue;
            }
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet_with_tbd() -> DrawingSheet {
        let mut sheet = DrawingSheet::new(420.0, 297.0, 10.0);
        sheet.add_rect("PV_OUTLINE", 0.0, 0.0, 100.0, 50.0);
        sheet.add_text(
            "PV_TEXT",
            10.0,
            10.0,
            3.5,
            0.0,
            TextAlign::Left,
            "地脚螺栓规格 TBD",
        );
        sheet
    }

    fn sheet_clean() -> DrawingSheet {
        let mut sheet = DrawingSheet::new(420.0, 297.0, 10.0);
        sheet.add_rect("PV_OUTLINE", 0.0, 0.0, 100.0, 50.0);
        sheet.add_text("PV_TEXT", 10.0, 10.0, 3.5, 0.0, TextAlign::Left, "M24×500");
        sheet
    }

    /// 含 TBD 的 sheet 走正式签发路径必须被拒（不产生任何放行副作用）
    #[test]
    fn formal_issue_with_tbd_is_blocked() -> Result<(), String> {
        let mut sheet = sheet_with_tbd();
        let before = sheet.entity_count();
        let err = match enforce_issue_gate(&mut sheet, IssueIntent::FormalIssue, None) {
            Ok(_) => return Err("含 TBD 图纸必须拒绝正式签发".to_string()),
            Err(e) => e,
        };
        match err {
            ExportError::IssueGateBlocked(msg) => {
                assert!(msg.contains("未闭环"), "拒绝理由应说明未闭环项：{msg}");
                assert!(msg.contains("TBD"), "拒绝理由应携带命中片段：{msg}");
            }
            other => return Err(format!("应返回 IssueGateBlocked，实际 {other:?}")),
        }
        assert_eq!(sheet.entity_count(), before, "拒绝路径不得就地叠加任何实体");
        Ok(())
    }

    /// 结构化工程豁免生效：正式路径放行并记录豁免原因与未闭环清单
    #[test]
    fn formal_issue_with_exemption_passes_and_records() -> Result<(), String> {
        let mut sheet = sheet_with_tbd();
        let outcome = match enforce_issue_gate(
            &mut sheet,
            IssueIntent::FormalIssue,
            Some(IssueExemption::WorkshopFabrication),
        ) {
            Ok(o) => o,
            Err(e) => return Err(format!("豁免场景必须放行：{e}")),
        };
        assert!(!outcome.draft_watermark_stamped, "豁免放行不叠草稿水印");
        assert_eq!(outcome.waived_items.len(), 1);
        assert_eq!(outcome.exemption, Some(IssueExemption::WorkshopFabrication));
        assert_eq!(
            IssueExemption::StdSelectionPending.code(),
            "std_selection_pending"
        );
        Ok(())
    }

    /// 草稿路径：含 TBD 放行且叠加草稿水印（PV_DRAFT 层经驻留表登记）
    #[test]
    fn draft_intent_with_tbd_stamps_watermark_into_draft_layer() -> Result<(), String> {
        let mut sheet = sheet_with_tbd();
        let outcome = match enforce_issue_gate(&mut sheet, IssueIntent::Draft, None) {
            Ok(o) => o,
            Err(e) => return Err(format!("草稿路径必须放行：{e}")),
        };
        assert!(outcome.draft_watermark_stamped);
        // 水印实体全部落 PV_DRAFT 层
        let wm: Vec<&Entity2D> = sheet
            .entities
            .iter()
            .filter(|e| e.layer() == DRAFT_LAYER_NAME)
            .collect();
        assert!(!wm.is_empty(), "草稿水印应进入 PV_DRAFT 层");
        assert!(wm
            .iter()
            .all(|e| matches!(e, Entity2D::Text { content, .. } if content.contains(DRAFT_WATERMARK_TEXT))));
        // 草稿层经驻留表登记为 CadLayer::Custom，可反解图层名（无损往返路径）
        let cad = draft_layer_ref(&sheet).ok_or("草稿层应已登记入驻留表")?;
        assert_eq!(sheet.resolve_layer(cad), Some(DRAFT_LAYER_NAME));
        assert!(matches!(cad, CadLayer::Custom(_)));
        // 幂等：二次盖章跳过
        assert_eq!(stamp_draft_watermark(&mut sheet), 0);
        Ok(())
    }

    /// 干净图纸：正式路径直接放行且不加任何水印；草稿路径同样不加水印
    #[test]
    fn clean_sheet_passes_formal_without_watermark() -> Result<(), String> {
        let mut formal = sheet_clean();
        let outcome = match enforce_issue_gate(&mut formal, IssueIntent::FormalIssue, None) {
            Ok(o) => o,
            Err(e) => return Err(format!("干净图纸正式签发必须放行：{e}")),
        };
        assert!(!outcome.draft_watermark_stamped);
        assert!(outcome.waived_items.is_empty());
        assert!(scan_unclosed_items(&formal).is_empty());

        let mut draft = sheet_clean();
        let outcome = match enforce_issue_gate(&mut draft, IssueIntent::Draft, None) {
            Ok(o) => o,
            Err(e) => return Err(format!("干净图纸草稿导出必须放行：{e}")),
        };
        assert!(!outcome.draft_watermark_stamped);
        Ok(())
    }

    /// 扫描口径：「待签」属 SEC-28 签署链标记，不纳入 TBD 门禁；「待定/待补/待录」命中
    #[test]
    fn scan_markers_cover_tbd_variants_but_not_signature_pending() {
        let mut sheet = DrawingSheet::new(420.0, 297.0, 10.0);
        sheet.add_text(
            "PV_TEXT",
            0.0,
            0.0,
            3.5,
            0.0,
            TextAlign::Left,
            "设计（待签）",
        );
        assert!(scan_unclosed_items(&sheet).is_empty(), "待签不纳入口径");
        sheet.add_text("PV_TEXT", 0.0, 6.0, 3.5, 0.0, TextAlign::Left, "尺寸待定");
        sheet.add_text("PV_TEXT", 0.0, 12.0, 3.5, 0.0, TextAlign::Left, "壁厚待补");
        sheet.add_text("PV_TEXT", 0.0, 18.0, 3.5, 0.0, TextAlign::Left, "单价待录");
        sheet.add_text(
            "PV_TEXT",
            0.0,
            24.0,
            3.5,
            0.0,
            TextAlign::Left,
            "TBD（待录单价）",
        );
        assert_eq!(scan_unclosed_items(&sheet).len(), 4);
    }

    #[test]
    fn autocad_unicode_escaped_markers_are_detected_by_issue_gate() -> Result<(), ExportError> {
        let escaped_tbd = encode_dxf_unicode_ascii("壁厚待定（请人工补录）");
        assert!(escaped_tbd.contains("\\U+5F85\\U+5B9A"));
        assert_eq!(
            ExportComplianceContext::scan_text_unclosed_count(&escaped_tbd),
            1
        );

        let formal =
            ExportComplianceContext::formal(SeiComplianceGate::sample_fully_signed(), None);
        assert!(formal.enforce_dxf_text(&escaped_tbd).is_err());

        let draft = ExportComplianceContext::draft(None);
        let (stamped, out) = draft.enforce_dxf_text(&escaped_tbd)?;
        assert!(out.draft_watermark_stamped);
        assert!(stamped.contains(DRAFT_LAYER_NAME));
        Ok(())
    }
}
