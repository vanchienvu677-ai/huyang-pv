//! 附属件细部与国标扩展参数的写入命令实现。
//!
//! 从 `lib.rs` 的命令分派中抽离，避免主文件行数棘轮回升；语义与原分支一致：
//! 先定位目标附属件、确认存在，再入撤销栈并写侧表。

use pv_model::{AttachmentExtraSpec, NodeId};

use crate::{CommandOutcome, EngineError, PvEngine};

impl PvEngine {
    /// 写入附属件扩展参数（`node_id == 0` 时作用于当前选中节点）。
    pub(crate) fn apply_attachment_extra_spec(
        &mut self,
        node_id: NodeId,
        extra: &AttachmentExtraSpec,
    ) -> Result<CommandOutcome, EngineError> {
        let Some(tab) = self.current_mut() else {
            return Err(EngineError::NoActiveDocument);
        };
        let nid = if node_id == 0 {
            tab.selected_node
        } else {
            Some(node_id)
        }
        .ok_or_else(|| EngineError::ValidationFailed {
            message: "请先选中一个附属件节点再设置国标扩展参数".to_string(),
        })?;
        if tab.doc.find_attachment(nid).is_none() {
            return Err(EngineError::NotFound {
                message: format!("节点 {nid} 不是已存在的附属件，未写入扩展参数"),
            });
        }
        tab.push_undo();
        tab.doc.set_attachment_extra(nid, extra);
        tab.rebuild_scene();
        let msg = format!("已保存附属件细部参数 (#{nid})");
        self.status_message = msg.clone();
        Ok(self.ok_outcome(msg))
    }
}
