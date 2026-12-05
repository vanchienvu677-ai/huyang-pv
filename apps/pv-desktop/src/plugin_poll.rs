use crate::PvStudioApp;
use eframe::egui;
use pv_engine::EngineCommand;

impl PvStudioApp {
    /// 每帧非阻塞轮询后台插件任务，仅在原文档标签与场景版本未变化时提交结果。
    pub(crate) fn poll_pending_plugin(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.io.pending_plugin else {
            return;
        };
        let Some(result) = job.try_poll() else {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
            return;
        };
        let plugin_name = job.plugin_name.clone();
        let origin = job.origin;
        self.io.pending_plugin = None;
        let current_origin = self.engine.current().map(|t| (t.tab_uid, t.scene.revision));
        if !crate::plugins::plugin_origin_matches(origin, current_origin) {
            self.engine.status_message =
                format!("插件「{plugin_name}」结果已丢弃：发起时的文档标签或场景版本已变化");
            return;
        }
        match result {
            Ok(out) => {
                let cmd_count = out.commands.len();
                let submission = if cmd_count > 1 {
                    self.try_dispatch_core_command(EngineCommand::BatchTransaction {
                        label: format!("插件「{plugin_name}」批量操作"),
                        commands: out.commands,
                    })
                    .map(|_| ())
                } else if let Some(cmd) = out.commands.into_iter().next() {
                    self.try_dispatch_core_command(cmd).map(|_| ())
                } else {
                    Ok(())
                };
                match submission {
                    Ok(()) => {
                        if let Some(msg) = out.status_message {
                            self.engine.status_message = msg;
                        } else if !out.exported_files.is_empty() {
                            self.engine.status_message = format!(
                                "插件「{plugin_name}」已导出：{}",
                                out.exported_files.join(", ")
                            );
                        } else {
                            self.engine.status_message = format!(
                                "插件「{plugin_name}」执行完成（已派发 {cmd_count} 条命令）"
                            );
                        }
                    }
                    Err(err) => {
                        self.engine.status_message =
                            format!("插件「{plugin_name}」结果提交失败：{err}");
                    }
                }
            }
            Err(err) => self.engine.status_message = err,
        }
    }
}
