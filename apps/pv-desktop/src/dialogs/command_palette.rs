//! SolidCraft 风格快捷命令搜索面板（按 S 呼出）

use super::*;

/// SolidCraft 风格快捷命令搜索面板（按 `S` 呼出，模糊搜索所有注册命令）
pub fn show_command_palette(app: &mut HuyangPvApp, ctx: &Context) {
    if !app.show_palette {
        return;
    }
    let mut triggered: Option<&'static str> = None;
    let mut open = app.show_palette;

    egui::Window::new("快捷命令面板 (按 S 呼出 / Esc 关闭)")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_TOP, [0.0, 120.0])
        .fixed_size([460.0, 340.0])
        .show(ctx, |ui| {
            let te = ui.add(
                egui::TextEdit::singleline(&mut app.palette_query)
                    .hint_text("输入中文关键词或命令 ID，例如：筒体、封头、万管、报工、快照...")
                    .desired_width(ui.available_width()),
            );
            te.request_focus();

            ui.separator();
            let q = app.palette_query.trim().to_lowercase();
            egui::ScrollArea::vertical().max_height(265.0).show(ui, |ui| {
                for cmd in PvEngine::registered_commands() {
                    if !q.is_empty()
                        && !cmd.title.to_lowercase().contains(&q)
                        && !cmd.id.to_lowercase().contains(&q)
                        && !cmd.category.to_lowercase().contains(&q)
                    {
                        continue;
                    }
                    let resp = ui.add_sized(
                        [ui.available_width(), 34.0],
                        egui::Button::new(
                            RichText::new(format!("[{}] {}  —  {}", cmd.category, cmd.title, cmd.id))
                                .size(12.0),
                        )
                        .fill(theme::SURFACE_WHITE),
                    );
                    if resp.clicked() {
                        triggered = Some(cmd.id);
                    }
                }
            });
        });

    if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
        open = false;
    }
    app.show_palette = open;

    if let Some(id) = triggered {
        app.show_palette = false;
        app.trigger_registered_command(id);
    }
}
