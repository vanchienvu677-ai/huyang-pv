//! 右侧属性栏收口视图：摘要状态 + 快捷操作 + 虚拟子件父件归属定位 + 导入属性工程化净化
//!
//! 职责边界：
//! - 属性栏仅保留安全的「元件位号/名称」修改、制造/显隐状态与快捷操作；
//! - 涉及主构件改径联动、附属件 DN/壁厚标准规格校验、材料牌号选型的修改，
//!   统一收口至对应专业弹窗，杜绝绕过校验与改径联动；
//! - 虚拟子件明确标注所属父件并支持一键定位父件；
//! - 清洗导入工程原始扩展备注，彻底隐藏内部字段名并转为规范工程中文标签。

use super::field_glossary::SubPartInspectorDetail;
use super::properties::{
    PROP_CUSTOM_ROW_H, cad_prop_grid, glossary_custom_row, glossary_prop_row, key_col_width,
    track_field_hover,
};
use crate::PvStudioApp;
use egui::{Color32, CornerRadius, Frame, Margin, RichText, Stroke, Ui};
use pv_engine::EngineCommand;
use pv_model::{AttachmentKind, NodeId, PvDocument};
use pv_ui_kit::theme;

/// 虚拟子件卡片交互动作
#[derive(Default)]
pub(super) struct SubPartCardAction {
    /// 一键定位所属父件（退出子件视图并聚焦父构件）
    pub focus_parent: bool,
    /// 打开所属父构件详细参数弹窗（带子件页签提示）
    pub edit_parent_with_sub: Option<String>,
}

/// 清洗后的导入扩展属性（面向工程人员，零内部字段名暴露）
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SanitizedImportedMeta {
    /// 规范中文类别标题（不含原始内部类型字段名）
    pub category_label: String,
    /// 清洗后的 `(工程中文标签, 值)` 明细列表
    pub rows: Vec<(String, String)>,
}

/// 解析节点归属的父件显示信息 `(父件名称, 父件工程类别)`
#[must_use]
pub(crate) fn resolve_parent_identity(
    doc: &PvDocument,
    node_id: NodeId,
) -> Option<(String, String)> {
    if let Some(mc) = doc.find_main(node_id) {
        return Some((mc.name.clone(), mc.kind.type_label().to_string()));
    }
    if let Some(att) = doc.find_attachment(node_id) {
        let type_str = match &att.kind {
            AttachmentKind::Saddle { spec, .. } => {
                if spec.is_sliding {
                    "卧式鞍座 [滑动端 S]".to_string()
                } else {
                    "卧式鞍座 [固定端 F]".to_string()
                }
            }
            _ => att.kind.type_label().to_string(),
        };
        return Some((att.name.clone(), type_str));
    }
    None
}

/// 渲染虚拟子件归属提示卡片（显式标注所属父件，提供「定位父件」与「编辑父件」一键动作）
pub(super) fn render_virtual_sub_part_card(
    ui: &mut Ui,
    doc: &PvDocument,
    parent_id: NodeId,
    detail: &SubPartInspectorDetail,
    ak: Option<&str>,
    hovered_hint: &mut Option<(String, String)>,
) -> SubPartCardAction {
    let mut action = SubPartCardAction::default();
    let parent_info = resolve_parent_identity(doc, parent_id);
    let parent_banner = match &parent_info {
        Some((pname, ptype)) => format!("所属父件：{pname}（{ptype}）"),
        None => format!("所属父件：{}", detail.parent_name),
    };

    Frame::new()
        .inner_margin(Margin::symmetric(8, 5))
        .show(ui, |ui| {
            Frame::new()
                .fill(Color32::from_rgb(239, 246, 255))
                .stroke(Stroke::new(0.9, Color32::from_rgb(166, 202, 244)))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("虚拟子件 · {}", detail.sub_name))
                                .size(11.3)
                                .family(theme::semibold_family())
                                .color(theme::ACCENT_DARK),
                        );
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(&parent_banner)
                            .size(10.6)
                            .family(theme::semibold_family())
                            .color(theme::TEXT_PRIMARY),
                    );
                    ui.label(
                        RichText::new(format!("{}  |  {}", detail.category, detail.standard))
                            .size(10.2)
                            .color(theme::ACCENT_BLUE),
                    );
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(detail.description)
                            .size(10.1)
                            .color(theme::TEXT_SECONDARY),
                    );
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 6.0;
                        if ui
                            .small_button("定位所属父件")
                            .on_hover_text("返回并选中所属父构件，同时在 3D 视口居中聚焦")
                            .clicked()
                        {
                            action.focus_parent = true;
                        }
                        if ui
                            .small_button("编辑父件参数...")
                            .on_hover_text("打开所属父构件参数弹窗调整成套规格")
                            .clicked()
                        {
                            action.edit_parent_with_sub = Some(detail.sub_name.clone());
                        }
                    });
                });
        });

    cad_prop_grid(
        ui,
        ("pv_sub_part_grid", parent_id, &detail.sub_name),
        |ui| {
            for (k, v) in &detail.rows {
                glossary_prop_row(ui, k, v, ak, hovered_hint);
            }
        },
    );
    ui.add_space(4.0);
    action
}

/// 安全的位号/名称就地编辑草稿（仅改名称，绝不绕过几何/改径/标准/材料校验）
#[derive(Clone, Debug)]
struct SafeNameDraft {
    tab_uid: u64,
    revision: u64,
    node_id: NodeId,
    name: String,
}

/// 渲染右侧属性栏「摘要状态 + 快捷操作」收口区（替代原先绕过校验的原地几何/材料直改）
pub(super) fn render_summary_quick_actions(
    app: &mut PvStudioApp,
    ui: &mut Ui,
    sel_id: NodeId,
    active_hint_key: Option<&str>,
    hovered_hint: &mut Option<(String, String)>,
) {
    let Some(tab) = app.engine.current() else {
        return;
    };
    let tab_uid = tab.tab_uid;
    let rev = tab.scene.revision;
    let (cur_name, is_main, visible, mfg_label, std_code) =
        if let Some(mc) = tab.doc.find_main(sel_id) {
            (
                mc.name.clone(),
                true,
                mc.visual.visible,
                mc.mfg.stage.label().to_string(),
                tab.doc.effective_standard(sel_id),
            )
        } else if let Some(att) = tab.doc.find_attachment(sel_id) {
            (
                att.name.clone(),
                false,
                att.visual.visible,
                att.mfg.stage.label().to_string(),
                tab.doc.effective_standard(sel_id),
            )
        } else {
            return;
        };

    let draft_id = egui::Id::NULL.with("pv_safe_name_draft");
    let mut draft = ui.ctx().data_mut(|d| {
        if let Some(prev) = d.get_temp::<SafeNameDraft>(draft_id)
            && prev.tab_uid == tab_uid
            && prev.revision == rev
            && prev.node_id == sel_id
        {
            return prev;
        }
        SafeNameDraft {
            tab_uid,
            revision: rev,
            node_id: sel_id,
            name: cur_name.clone(),
        }
    });

    let mut commit_name = false;
    let mut open_edit_dialog = false;
    let mut toggle_visible = false;
    let mut isolate_part = false;
    let mut fit_selected = false;
    let mut open_workshop_tab = false;

    let input_w = (ui.available_width() - key_col_width(ui.available_width(), ui.ctx()) - 18.0)
        .clamp(86.0, 175.0);

    ui.add_space(6.0);
    Frame::new()
        .inner_margin(Margin::symmetric(8, 3))
        .show(ui, |ui| {
            Frame::new()
                .fill(Color32::from_rgb(248, 250, 253))
                .stroke(Stroke::new(0.8, theme::BORDER_LIGHT))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(8, 6))
                .show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.label(
                        RichText::new("摘要状态与快捷操作")
                            .size(11.0)
                            .family(theme::semibold_family())
                            .color(theme::ACCENT_DARK),
                    );
                    ui.add_space(3.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(6.0, 3.0);
                        ui.label(
                            RichText::new(format!("状态：{mfg_label}"))
                                .size(10.3)
                                .color(theme::TEXT_SECONDARY),
                        );
                        ui.label(
                            RichText::new(if visible {
                                "显示：可见"
                            } else {
                                "显示：已隐藏"
                            })
                            .size(10.3)
                            .color(if visible {
                                theme::TEXT_SECONDARY
                            } else {
                                Color32::from_rgb(180, 83, 9)
                            }),
                        );
                        if !std_code.trim().is_empty() {
                            ui.label(
                                RichText::new(format!("标准：{std_code}"))
                                    .size(10.3)
                                    .color(theme::ACCENT_BLUE),
                            );
                        }
                    });
                    ui.add_space(4.0);
                    cad_prop_grid(ui, ("pv_safe_rename_grid", sel_id), |ui| {
                        glossary_custom_row(
                            ui,
                            "位号 / 名称",
                            PROP_CUSTOM_ROW_H,
                            active_hint_key,
                            hovered_hint,
                            |ui, hovered_hint| {
                                let r = ui.add(
                                    egui::TextEdit::singleline(&mut draft.name)
                                        .desired_width(input_w),
                                );
                                track_field_hover(&r, "元件名", hovered_hint);
                                if r.lost_focus() {
                                    commit_name = true;
                                }
                            },
                        );
                    });
                    ui.add_space(5.0);
                    if ui
                        .add_sized(
                            [ui.available_width(), 24.0],
                            egui::Button::new(
                                RichText::new("打开详细参数弹窗（改径联动 / 标准选型 / 材质）...")
                                    .size(10.6)
                                    .color(theme::ACCENT_DARK),
                            )
                            .fill(theme::ACCENT_FILL)
                            .stroke(Stroke::new(0.8, theme::HOVER_BORDER)),
                        )
                        .on_hover_text(
                            "尺寸修改、改径联动、标准规格选型与材料牌号更换统一在参数弹窗内校验并提交",
                        )
                        .clicked()
                    {
                        open_edit_dialog = true;
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                        if ui.small_button("聚焦").on_hover_text("3D 视口居中缩放选中件").clicked() {
                            fit_selected = true;
                        }
                        if ui.small_button("隔离显示").on_hover_text("隔离显示当前构件").clicked() {
                            isolate_part = true;
                        }
                        if ui
                            .small_button(if visible { "隐藏" } else { "显示" })
                            .on_hover_text("切换当前构件三维可见性")
                            .clicked()
                        {
                            toggle_visible = true;
                        }
                        if ui
                            .small_button("报工状态")
                            .on_hover_text("跳转右侧车间制造报工页签")
                            .clicked()
                        {
                            open_workshop_tab = true;
                        }
                    });
                    ui.add_space(2.0);
                    ui.label(
                        RichText::new(if is_main {
                            "提示：主构件直径、壁厚及材质变更请使用上方「详细参数弹窗」，以保证等径联动与规范校核一致。"
                        } else {
                            "提示：附属件公称直径、壁厚、标准法兰及材质请使用上方「详细参数弹窗」统一校验。"
                        })
                        .size(9.8)
                        .color(theme::TEXT_MUTED),
                    );
                });
        });

    if commit_name {
        let trimmed = draft.name.trim().to_string();
        if !trimmed.is_empty() && trimmed != cur_name {
            let cmd = app.engine.current().and_then(|t| {
                if let Some(mc) = t.doc.find_main(sel_id) {
                    Some((
                        "修改主构件名称",
                        EngineCommand::UpdateMainComponent {
                            node_id: sel_id,
                            name: trimmed.clone(),
                            material: mc.material.clone(),
                            kind: mc.kind.clone(),
                        },
                    ))
                } else {
                    t.doc.find_attachment(sel_id).map(|att| {
                        (
                            "修改附属件名称",
                            EngineCommand::UpdateAttachment {
                                node_id: sel_id,
                                name: trimmed.clone(),
                                material: att.material.clone(),
                                kind: att.kind.clone(),
                            },
                        )
                    })
                }
            });
            if let Some((reason, engine_cmd)) = cmd
                && app.can_mutate_geometry(reason)
            {
                app.dispatch_core_command(engine_cmd);
                ui.ctx().data_mut(|d| d.remove::<SafeNameDraft>(draft_id));
            }
        } else {
            draft.name = cur_name;
            ui.ctx().data_mut(|d| d.insert_temp(draft_id, draft));
        }
    } else {
        ui.ctx().data_mut(|d| d.insert_temp(draft_id, draft));
    }

    if open_edit_dialog {
        app.open_edit_dialog_for_selected();
    }
    if fit_selected {
        app.engine.fit_selected_node();
    }
    if isolate_part {
        app.dispatch_core_command(EngineCommand::IsolatePart { node_id: sel_id });
    }
    if toggle_visible
        && let Some(mut vis) = app.engine.current().and_then(|t| t.doc.get_visual(sel_id))
    {
        vis.visible = !vis.visible;
        app.dispatch_core_command(EngineCommand::SetPartVisual {
            node_id: sel_id,
            visual: vis,
        });
    }
    if open_workshop_tab {
        app.ui.inspector_tab = super::InspectorTab::WorkshopMfg;
    }
}

/// 将导入备注中的原始类型码映射为规范工程中文名称（严禁出现内部字段名）
#[must_use]
pub(crate) fn map_imported_part_type_label(raw_code: &str) -> String {
    let trimmed = raw_code.trim();
    match trimmed.to_ascii_lowercase().as_str() {
        "cylinder" | "shell" | "1" => "筒体".to_string(),
        "head" | "ellipticalhead" | "elliptical_head" | "2" => "封头".to_string(),
        "cone" | "3" => "锥壳".to_string(),
        "flange" | "equipmentflange" | "4" => "设备法兰".to_string(),
        "gasket" | "5" => "密封垫片".to_string(),
        "tubesheet" | "6" => "管板".to_string(),
        "nozzle" | "7" => "工艺接管".to_string(),
        "manhole" | "8" => "人孔".to_string(),
        "saddle" | "9" => "卧式鞍座".to_string(),
        "skirt" | "10" => "裙座".to_string(),
        "supportlug" | "lug" | "11" => "支座/吊耳".to_string(),
        "tubebundle" | "bundle" | "12" => "换热管束".to_string(),
        "" => "通用导入构件".to_string(),
        _ if trimmed.chars().all(|c| c.is_ascii_digit()) => format!("扩展构件类型 #{trimmed}"),
        _ => "导入构件".to_string(),
    }
}

/// 将导入备注中的原始字段键映射为规范工程中文标签；内部控制键返回 `None` 过滤隐藏
#[must_use]
pub(crate) fn map_imported_field_label(raw_key: &str) -> Option<String> {
    let key = raw_key.trim();
    if key.is_empty() || key.starts_with("__") {
        return None;
    }
    let low = key.to_ascii_lowercase();
    if matches!(
        low.as_str(),
        "parttype"
            | "part_type"
            | "id"
            | "uid"
            | "guid"
            | "nodeid"
            | "node_id"
            | "parentid"
            | "parent_id"
    ) || low.starts_with("dlg_")
        || low.ends_with("_config")
    {
        return None;
    }
    let mapped = match low.as_str() {
        "name" | "partname" => "构件名称",
        "tag" | "nozzletag" | "mark" => "位号",
        "material" | "mat" | "matname" => "材料牌号",
        "standard" | "std" | "stdcode" => "执行标准",
        "diameter" | "di" | "id_mm" => "内径 (mm)",
        "od" | "outerdiameter" => "外径 (mm)",
        "thickness" | "thk" | "wallthickness" => "名义壁厚 (mm)",
        "length" | "len" | "height" => "长度/高度 (mm)",
        "dn" | "nominaldiameter" => "公称通径 DN",
        "pn" | "nominalpressure" | "pressure" => "公称压力 PN",
        "angle" | "azimuth" => "安装方位角 (°)",
        "offset" | "axialoffset" | "elevation" => "轴向定位 (mm)",
        "weight" | "netweight" => "参考净重 (kg)",
        "facing" | "facetype" | "sealface" => "密封面型式",
        "flangetype" | "flange_type" => "法兰型式",
        "subtype" | "sub_type" | "kind" => "结构型式",
        "count" | "qty" | "quantity" => "数量",
        "remark" | "note" | "comment" => "工程备注",
        _ => {
            // 含中文的键名原样保留，纯 ASCII 内部驼峰键转为通用“扩展参数”标签，避免暴露内部字段名
            if !key.is_ascii() {
                return Some(key.to_string());
            }
            return Some("扩展规格项".to_string());
        }
    };
    Some(mapped.to_string())
}

/// 清洗导入工程备注为规范工程中文元数据（彻底去除原始类型码前缀与内部字段名）
#[must_use]
pub(crate) fn sanitize_imported_remark(raw_remark: &str) -> Option<SanitizedImportedMeta> {
    let rest = raw_remark.strip_prefix("[GHPV:")?;
    let (raw_type, body) = match rest.split_once(']') {
        Some((pt, b)) => (pt.trim(), b.trim()),
        None => (rest.trim(), ""),
    };
    let category_label = map_imported_part_type_label(raw_type);
    let mut rows = Vec::new();
    for entry in body.split(" | ").map(str::trim).filter(|s| !s.is_empty()) {
        if let Some((k, v)) = entry.split_once(':') {
            let val = v.trim();
            if val.is_empty() {
                continue;
            }
            if let Some(label) = map_imported_field_label(k) {
                rows.push((label, val.to_string()));
            }
        } else if !entry.to_ascii_lowercase().contains("parttype") {
            rows.push(("工程补充说明".to_string(), entry.to_string()));
        }
    }
    Some(SanitizedImportedMeta {
        category_label,
        rows,
    })
}

/// 渲染净化后的导入工程扩展属性区（折叠默认收起，面向工程用户零内部词泄露）
pub(super) fn render_sanitized_imported_meta(
    ui: &mut Ui,
    sel_id: NodeId,
    raw_remark: &str,
    ak: Option<&str>,
    hovered_hint: &mut Option<(String, String)>,
) {
    let Some(meta) = sanitize_imported_remark(raw_remark) else {
        return;
    };
    ui.add_space(6.0);
    Frame::new()
        .inner_margin(Margin::symmetric(8, 2))
        .show(ui, |ui| {
            egui::CollapsingHeader::new(
                RichText::new(format!("导入工程扩展属性（{}）", meta.category_label))
                    .size(11.0)
                    .family(theme::semibold_family())
                    .color(theme::ACCENT_DARK),
            )
            .id_salt(("pv_imported_meta_hdr", sel_id))
            .default_open(false)
            .show(ui, |ui| {
                cad_prop_grid(ui, ("pv_imported_meta_grid", sel_id), |ui| {
                    glossary_prop_row(ui, "来源构件类别", &meta.category_label, ak, hovered_hint);
                    for (label, value) in &meta.rows {
                        glossary_prop_row(ui, label, value, ak, hovered_hint);
                    }
                });
            });
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_imported_remark_strips_part_type_and_translates_keys() {
        let raw = "[GHPV:Cylinder] partType: Cylinder | material: Q345R | thickness: 14 | dn: 100 | __internal: 1 | remark: 壳体焊后热处理";
        let sanitized = sanitize_imported_remark(raw);
        assert!(sanitized.is_some(), "应成功解析导入备注");
        if let Some(meta) = sanitized {
            assert_eq!(meta.category_label, "筒体");
            assert!(
                !meta
                    .category_label
                    .to_ascii_lowercase()
                    .contains("parttype"),
                "标题严禁暴露 partType"
            );
            assert!(
                meta.rows
                    .iter()
                    .all(|(k, _)| !k.to_ascii_lowercase().contains("parttype")
                        && !k.starts_with("__")),
                "字段标签不得残留 partType 或内部双下划线键"
            );
            assert!(
                meta.rows
                    .iter()
                    .any(|(k, v)| k == "材料牌号" && v == "Q345R"),
                "material 应转换为「材料牌号」"
            );
            assert!(
                meta.rows
                    .iter()
                    .any(|(k, v)| k == "名义壁厚 (mm)" && v == "14"),
                "thickness 应转换为「名义壁厚 (mm)」"
            );
            assert!(
                meta.rows
                    .iter()
                    .any(|(k, v)| k == "公称通径 DN" && v == "100"),
                "dn 应转换为「公称通径 DN」"
            );
            assert!(
                meta.rows
                    .iter()
                    .any(|(k, v)| k == "工程备注" && v == "壳体焊后热处理"),
                "remark 应转换为「工程备注」"
            );
        }
    }

    #[test]
    fn resolve_parent_identity_formats_saddle_fixed_and_sliding() {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let saddles: Vec<_> = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .flat_map(|mc| mc.attachments.iter())
            .filter(|att| matches!(att.kind, AttachmentKind::Saddle { .. }))
            .collect();
        assert!(!saddles.is_empty(), "3E-128 预设应包含鞍座");
        for att in saddles {
            let ident = resolve_parent_identity(&doc, att.id);
            assert!(ident.is_some());
            if let Some((_, ty)) = ident {
                assert!(
                    ty.contains("固定端 F") || ty.contains("滑动端 S"),
                    "鞍座虚拟子件所属父件类型应明确标注 F/S 状态，实际={ty}"
                );
            }
        }
    }

    #[test]
    fn properties_and_inline_edit_have_no_part_type_or_dangerous_inline_mutators() {
        let props_src = include_str!("properties.rs");
        let inline_src = include_str!("inline_edit.rs");
        assert!(
            !props_src.contains("partType="),
            "properties.rs 不得原样展示 partType="
        );
        assert!(
            !inline_src.contains("render_main_inline_fields")
                && !inline_src.contains("render_att_inline_fields"),
            "inline_edit.rs 不得保留绕过改径联动与标准校验的主/附几何原地直改函数"
        );
    }
}
