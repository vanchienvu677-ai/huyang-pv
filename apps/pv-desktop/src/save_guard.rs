//! 「另存为」来源标签守卫。
//!
//! P0 回归：系统保存框打开期间用户可切换到另一份文档，文件框返回后若直接保存
//! 「当前文档」，会把另一台设备写到所选路径造成错档覆盖。这里记录发起时的文档
//! 标签并在返回时校验。纯逻辑与测试放独立模块，避免主入口 `main.rs` 行数棘轮回升。

use crate::PvStudioApp;

/// 另存为结果是否仍属于发起时的文档（无来源记录时兼容放行，避免误伤旧调用路径）。
pub(crate) fn save_pvdoc_target_matches(
    origin: Option<(u64, u64)>,
    current_uid: Option<u64>,
) -> bool {
    match (origin, current_uid) {
        (Some((uid, _rev)), Some(cur)) => uid == cur,
        _ => true,
    }
}

/// 记录发起「另存为」时所在文档标签与场景版本。
pub(crate) fn record_save_origin(app: &mut PvStudioApp) {
    app.dialogs.pending_save_pvdoc_origin =
        app.engine.current().map(|t| (t.tab_uid, t.scene.revision));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_pvdoc_origin_guard_blocks_cross_tab_save() {
        assert!(
            save_pvdoc_target_matches(Some((7, 3)), Some(7)),
            "同标签应放行"
        );
        assert!(
            !save_pvdoc_target_matches(Some((7, 3)), Some(8)),
            "切换标签后必须拒绝对新文档执行另存"
        );
        assert!(
            save_pvdoc_target_matches(None, Some(8)),
            "无来源记录时兼容放行"
        );
    }
}
