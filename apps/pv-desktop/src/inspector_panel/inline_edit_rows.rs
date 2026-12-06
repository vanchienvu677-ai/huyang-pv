//! 属性表「参数原地直改」行级控件（拖值行 / 布尔切换行，自 inline_edit.rs 拆出）

use super::*;
pub(super) fn drag_f64_row(
    ui: &mut PropGridUi<'_>,
    key: &str,
    val: &mut f64,
    spec: DragRange,
    ctx: &mut FieldEditCtx<'_>,
) {
    glossary_custom_row(
        ui,
        key,
        PROP_CUSTOM_ROW_H,
        ctx.ak,
        ctx.hovered_hint,
        |ui, hovered_hint| {
            let r = ui.add(
                egui::DragValue::new(val)
                    .range(spec.min..=spec.max)
                    .speed(spec.speed)
                    .max_decimals(spec.decimals),
            );
            track_field_hover(&r, key, hovered_hint);
            if r.dragged() || r.has_focus() {
                *ctx.editing = true;
            }
            if r.drag_stopped() || r.lost_focus() || (r.changed() && !r.dragged() && !r.has_focus())
            {
                *ctx.commit = true;
            }
        },
    );
}

pub(super) fn bool_toggle_row(
    ui: &mut PropGridUi<'_>,
    key: &str,
    flag: &mut bool,
    labels: (&str, &str),
    ctx: &mut FieldEditCtx<'_>,
) {
    glossary_custom_row(
        ui,
        key,
        PROP_CUSTOM_ROW_H,
        ctx.ak,
        ctx.hovered_hint,
        |ui, hovered_hint| {
            let lbl = if *flag { labels.0 } else { labels.1 };
            let r = ui.checkbox(flag, lbl);
            track_field_hover(&r, key, hovered_hint);
            if r.changed() {
                *ctx.commit = true;
            }
        },
    );
}
