//! SolidCraft 风格快捷命令搜索面板（按 S 呼出，支持 ↑/↓/Enter 键盘直达）

use super::*;

/// SolidCraft 风格快捷命令搜索面板（按 `S` 呼出，模糊搜索所有注册命令，支持方向键与回车执行）
pub fn show_command_palette(app: &mut PvStudioApp, ctx: &Context) {
    if !app.dialogs.show_palette {
        return;
    }
    let sel_id = egui::Id::NULL.with("pv_palette_selected_idx");
    let prev_q_id = egui::Id::NULL.with("pv_palette_prev_query");
    let mut selected_idx = ctx.data_mut(|d| d.get_temp::<usize>(sel_id)).unwrap_or(0);
    let prev_query = ctx
        .data_mut(|d| d.get_temp::<String>(prev_q_id))
        .unwrap_or_default();
    if prev_query != app.dialogs.palette_query {
        selected_idx = 0;
    }

    let q = app.dialogs.palette_query.trim().to_lowercase();
    let all = PvEngine::registered_commands();
    // 只展示桌面已接线的命令（palette_visible）：API-only 条目进面板就是点了没反应的死条目
    let matched: Vec<_> = all
        .iter()
        .filter(|cmd| {
            cmd.palette_visible
                && (q.is_empty()
                    || cmd.title.to_lowercase().contains(&q)
                    || cmd.id.to_lowercase().contains(&q)
                    || cmd.category.to_lowercase().contains(&q)
                    || cmd.description.to_lowercase().contains(&q))
        })
        .collect();

    if !matched.is_empty() && selected_idx >= matched.len() {
        selected_idx = matched.len() - 1;
    }

    let (go_up, go_down, enter_pressed, esc_pressed) = ctx.input(|i| {
        (
            i.key_pressed(egui::Key::ArrowUp),
            i.key_pressed(egui::Key::ArrowDown),
            i.key_pressed(egui::Key::Enter),
            i.key_pressed(egui::Key::Escape),
        )
    });
    if !matched.is_empty() {
        if go_up {
            selected_idx = selected_idx.saturating_sub(1);
        }
        if go_down {
            selected_idx = (selected_idx + 1).min(matched.len() - 1);
        }
    }

    let mut triggered: Option<&'static str> = if enter_pressed {
        matched.get(selected_idx).map(|c| c.id)
    } else {
        None
    };
    let mut open = app.dialogs.show_palette;

    if crate::dialog_helpers::cad_command_palette_window(
        ctx,
        "pv_command_palette",
        "快捷命令面板 (S 呼出 / ↑↓选择 / Enter 执行 / Esc 关闭)",
        [510.0, 380.0],
        [0.0, 110.0],
        |ui| {
            let te = ui.add(
                egui::TextEdit::singleline(&mut app.dialogs.palette_query)
                    .hint_text("输入中文关键词或命令 ID，例如：筒体、封头、接管、球壳、强度、报价、导出...")
                    .desired_width(ui.available_width()),
            );
            te.request_focus();

            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "匹配 {} / {} 条命令",
                        matched.len(),
                        all.iter().filter(|c| c.palette_visible).count()
                    ))
                    .size(10.5)
                    .color(theme::TEXT_MUTED),
                );
            });
            ui.separator();

            egui::ScrollArea::vertical()
                .max_height((ui.available_height() - 10.0).max(120.0))
                .show(ui, |ui| {
                    if matched.is_empty() {
                        ui.label(
                            RichText::new("未找到匹配命令，请尝试更换关键词")
                                .size(11.5)
                                .color(theme::TEXT_MUTED),
                        );
                    }
                    for (idx, cmd) in matched.iter().enumerate() {
                        let is_sel = idx == selected_idx;
                        let fill = if is_sel {
                            theme::HOVER_FILL
                        } else {
                            theme::SURFACE_WHITE
                        };
                        let stroke = if is_sel {
                            Stroke::new(1.0, theme::ACCENT_BLUE)
                        } else {
                            Stroke::new(0.6, theme::BORDER_LIGHT)
                        };
                        let label = if cmd.shortcut.is_empty() {
                            format!("[{}] {}", cmd.category, cmd.title)
                        } else {
                            format!("[{}] {}  ({})", cmd.category, cmd.title, cmd.shortcut)
                        };
                        let resp = ui
                            .add_sized(
                                [ui.available_width(), 32.0],
                                egui::Button::new(RichText::new(label).size(12.0).color(
                                    if is_sel {
                                        theme::ACCENT_DARK
                                    } else {
                                        theme::TEXT_PRIMARY
                                    },
                                ))
                                .fill(fill)
                                .stroke(stroke),
                            )
                            .on_hover_text(format!("{} ({})", cmd.description, cmd.id));
                        if is_sel && (go_up || go_down) {
                            resp.scroll_to_me(Some(egui::Align::Center));
                        }
                        if resp.clicked() {
                            triggered = Some(cmd.id);
                        }
                    }
                });
        },
    ) {
        open = false;
    }

    if esc_pressed {
        open = false;
        ctx.input_mut(|i| {
            i.consume_key(egui::Modifiers::NONE, egui::Key::Escape);
        });
    }
    app.dialogs.show_palette = open;

    ctx.data_mut(|d| {
        d.insert_temp(sel_id, if open { selected_idx } else { 0 });
        d.insert_temp(prev_q_id, app.dialogs.palette_query.clone());
    });

    if let Some(id) = triggered {
        app.dialogs.show_palette = false;
        app.trigger_registered_command(ctx, id);
    }
}
