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
use pv_geom::drafting::{BuiltinLayer, CadLayer, LayerId};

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
}
