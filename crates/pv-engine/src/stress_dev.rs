//! 开发模式专用：万管渲染自检（隔离副本运行，严禁改写用户当前工程）
//!
//! 原「2 万管压测」入口直接原地改写当前文档的管束外径与管距且不置 `dirty`，
//! 存在污染正常工程的高危缺陷，已从正式生产界面移除。仅在 `--dev` 开发模式
//! 下可见的入口点击后，本模块在**独立临时标签页的文档副本**上执行高密度管束
//! 参数切换：当前打开的工程文档保持只读零改动、零撤销记录，压测副本不入
//! 撤销栈且不触发自动保存。

use super::{CommandOutcome, DocumentTab, EngineError, PvEngine};
use pv_model::AttachmentKind;

impl PvEngine {
    /// 在独立临时标签页的隔离副本上切换万管高密度渲染自检参数
    ///
    /// 仅 `--dev` 开发模式入口可触达：正式界面（Ribbon/命令面板）一律隐藏。
    pub(crate) fn run_stress_tube_bundle_isolated(
        &mut self,
    ) -> Result<CommandOutcome, EngineError> {
        // 在当前标签页的可变借域内完成检测与副本参数切换，绝不回写原文档；
        // 返回 `None` 表示当前工程不含换热管束、无需生成副本
        let stress_doc = {
            let Some(tab) = self.current_mut() else {
                return Err(EngineError::NoActiveDocument);
            };
            let has_bundle = tab.doc.assemblies.iter().any(|ap| {
                ap.main_chain.iter().any(|mc| {
                    mc.attachments
                        .iter()
                        .any(|att| matches!(att.kind, AttachmentKind::TubeBundle { .. }))
                })
            });
            if !has_bundle {
                None
            } else {
                // 深拷贝当前工程为独立副本，再在副本上切换高/低密度管束参数
                let mut copy = tab.doc.clone();
                for ap in &mut copy.assemblies {
                    for mc in &mut ap.main_chain {
                        for att in &mut mc.attachments {
                            if let AttachmentKind::TubeBundle {
                                tube_od_mm,
                                pitch_mm,
                                ..
                            } = &mut att.kind
                                && *pitch_mm > 20.0
                            {
                                *tube_od_mm = 7.0;
                                *pitch_mm = 8.4; // 约 18,000 ~ 20,000 根换热管
                            }
                        }
                    }
                }
                copy.title = format!("{}·万管自检副本（勿保存）", copy.title);
                copy.dirty = false;
                Some(copy)
            }
        };
        let Some(stress_doc) = stress_doc else {
            let msg =
                "当前工程不含换热管束，已跳过万管渲染自检（可切至 3E-128 模板体验）".to_string();
            self.status_message = msg.clone();
            return Ok(self.ok_outcome(msg));
        };
        // 独立标签页求值压测副本场景（临时副本不入撤销栈、不参与自动保存）
        let stress_tab = DocumentTab::from_document(stress_doc);
        let count = stress_tab.scene.summary.instance_count;
        let title = stress_tab.doc.title.clone();
        self.tabs.push(stress_tab);
        self.active_tab = self.tabs.len().saturating_sub(1);
        let msg =
            format!("万管渲染自检副本已生成（{count} 根换热管，标签页「{title}」，原工程未改动）");
        self.status_message = msg.clone();
        Ok(self.ok_outcome(msg))
    }
}
