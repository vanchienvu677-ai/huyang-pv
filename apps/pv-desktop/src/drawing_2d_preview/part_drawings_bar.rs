//! 独立部件图集分类勾选与单张图幅/比例覆盖控制栏（自 `drawing_2d_preview.rs` 拆出瘦身）

use crate::drawing_2d_preview::{Drawing2DPreviewCache, Drawing2DPreviewState};
use egui::{RichText, Ui};
use pv_ui_kit::theme;

/// 渲染独立部件图模式的分类勾选栏、逐张部件切换栏与单张图幅/比例覆盖栏
pub(super) fn show_part_drawings_controls(
    ui: &mut Ui,
    state: &mut Drawing2DPreviewState,
    cache: &Drawing2DPreviewCache,
) {
    if cache.part_sheets.is_empty() {
        return;
    }
    if state.selected_part_idx >= cache.part_sheets.len() {
        state.selected_part_idx = 0;
    }

    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("勾选生成部件详图:")
                .size(11.0)
                .strong()
                .color(theme::ACCENT_DARK),
        );
        if ui.small_button("全选").clicked() {
            for (pno, _, _, _) in &cache.part_sheets {
                state.checked_parts.insert(pno.clone());
            }
        }
        if ui.small_button("全不选").clicked() {
            state.checked_parts.clear();
        }
        ui.separator();
        for cat in [
            pv_engine::PartDrawingKind::FlangeOrManhole,
            pv_engine::PartDrawingKind::Tubesheet,
            pv_engine::PartDrawingKind::Support,
            pv_engine::PartDrawingKind::ShellOrHead,
            pv_engine::PartDrawingKind::Machining,
            pv_engine::PartDrawingKind::LugRingInternals,
            pv_engine::PartDrawingKind::LadderPlatform,
            pv_engine::PartDrawingKind::CustomOrLining,
        ] {
            let cat_nos: Vec<&String> = cache
                .part_sheets
                .iter()
                .filter(|(_, _, k, _)| *k == cat)
                .map(|(pno, _, _, _)| pno)
                .collect();
            if cat_nos.is_empty() {
                continue;
            }
            let mut all_checked = cat_nos.iter().all(|pno| state.checked_parts.contains(*pno));
            if ui
                .checkbox(
                    &mut all_checked,
                    RichText::new(format!("{}({})", cat.label_zh(), cat_nos.len())).size(11.0),
                )
                .changed()
            {
                for pno in cat_nos {
                    if all_checked {
                        state.checked_parts.insert(pno.clone());
                    } else {
                        state.checked_parts.remove(pno);
                    }
                }
            }
        }
    });

    ui.horizontal_wrapped(|ui| {
        ui.label(
            RichText::new("部件图预览/勾选:")
                .size(11.0)
                .color(theme::TEXT_SECONDARY),
        );
        for (idx, (pno, title, _, _)) in cache.part_sheets.iter().enumerate() {
            let mut is_checked = state.checked_parts.contains(pno);
            if ui.checkbox(&mut is_checked, "").changed() {
                if is_checked {
                    state.checked_parts.insert(pno.clone());
                } else {
                    state.checked_parts.remove(pno);
                }
            }
            if ui
                .selectable_label(state.selected_part_idx == idx, format!("{pno} {title}"))
                .clicked()
            {
                state.selected_part_idx = idx;
                state.zoom = 1.0;
                state.pan = egui::Vec2::ZERO;
            }
        }
    });

    if let Some((sel_no, _, _, sel_sheet)) = cache.part_sheets.get(state.selected_part_idx) {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(format!("单张覆盖 [{sel_no}]:"))
                    .size(11.0)
                    .color(theme::TEXT_SECONDARY),
            );
            let current_paper = state.part_paper_overrides.get(sel_no).copied();
            egui::ComboBox::from_label("图幅")
                .selected_text(match current_paper {
                    Some(p) => format!("{p:?}"),
                    None => "自动".to_string(),
                })
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_label(current_paper.is_none(), "自动")
                        .clicked()
                    {
                        state.part_paper_overrides.remove(sel_no);
                    }
                    for target in [
                        pv_export::dxf::part_drawings::PartPaperTarget::A0,
                        pv_export::dxf::part_drawings::PartPaperTarget::A1,
                        pv_export::dxf::part_drawings::PartPaperTarget::A2,
                        pv_export::dxf::part_drawings::PartPaperTarget::A3,
                        pv_export::dxf::part_drawings::PartPaperTarget::A4,
                    ] {
                        if ui
                            .selectable_label(current_paper == Some(target), format!("{target:?}"))
                            .clicked()
                        {
                            state.part_paper_overrides.insert(sel_no.clone(), target);
                        }
                    }
                });
            let mut scale_draft = state
                .part_scale_overrides
                .get(sel_no)
                .copied()
                .unwrap_or_else(|| sel_sheet.scale.max(1.0));
            let scale_resp = ui
                .add(
                    egui::DragValue::new(&mut scale_draft)
                        .prefix("1:")
                        .range(1.0..=500.0)
                        .speed(0.5),
                )
                .on_hover_text("比例分母（拖动或输入；1:5 表示放大 5 倍绘制）");
            if scale_resp.changed() {
                let rounded = scale_draft.round().max(1.0);
                state.part_scale_overrides.insert(sel_no.clone(), rounded);
            }
            if ui.small_button("清除比例覆盖").clicked() {
                state.part_scale_overrides.remove(sel_no);
            }
            ui.separator();
            ui.checkbox(
                &mut state.part_machining_not_to_scale,
                "加工图不按比例(防压字)",
            );
        });
    }
}
