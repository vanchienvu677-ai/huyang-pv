//! 万管渲染自检（压测）隔离行为单元测试（第 2C-B 批）
//!
//! 验收口径：`ToggleStressTubeBundle` 绝不原地改写用户当前工程文档的
//! 管束参数，不置脏、不产生撤销记录；只在独立临时副本标签页上运行。

use pv_engine::{EngineCommand, PvEngine};
use pv_model::AttachmentKind;

fn first_tube_bundle_params(tab: &pv_engine::DocumentTab) -> Option<(f64, f64)> {
    for ap in &tab.doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if let AttachmentKind::TubeBundle {
                    tube_od_mm,
                    pitch_mm,
                    ..
                } = &att.kind
                {
                    return Some((*tube_od_mm, *pitch_mm));
                }
            }
        }
    }
    None
}

#[test]
fn stress_toggle_keeps_current_document_untouched_and_undirty() -> Result<(), String> {
    let mut engine = PvEngine::new();
    // 默认工程含换热器管束：按 tab_uid 锁定用户当前工程（压测会切换激活页）
    let orig = engine
        .current()
        .ok_or_else(|| "默认应存在激活标签页".to_string())?;
    let orig_tab_uid = orig.tab_uid;
    let (od_before, pitch_before) = first_tube_bundle_params(orig)
        .ok_or_else(|| "默认工程应含管束，否则本测试前提不成立".to_string())?;
    let dirty_before = orig.doc.dirty;
    let tabs_before = engine.tabs.len();

    engine
        .try_dispatch(EngineCommand::ToggleStressTubeBundle)
        .map_err(|e| format!("压测命令应成功分派：{e}"))?;

    // 用户当前工程：管束参数零改动、脏标记零改动
    let orig = engine
        .tabs
        .iter()
        .find(|t| t.tab_uid == orig_tab_uid)
        .ok_or_else(|| "原工程标签页必须仍在".to_string())?;
    let (od_after, pitch_after) =
        first_tube_bundle_params(orig).ok_or_else(|| "原文档管束必须仍在原位".to_string())?;
    assert_eq!((od_before, pitch_before), (od_after, pitch_after));
    assert_eq!(dirty_before, orig.doc.dirty, "压测运行不得把当前工程置脏");

    // 压测在新增的独立副本标签页上执行，且标题标注隔离副本
    assert!(engine.tabs.len() > tabs_before, "必须生成隔离副本标签页");
    let last = engine
        .tabs
        .last()
        .ok_or_else(|| "应存在新标签页".to_string())?;
    assert!(
        last.doc.title.contains("自检副本"),
        "副本标题必须含「自检副本」隔离标注，实际：{}",
        last.doc.title,
    );
    assert!(!last.doc.dirty, "压测副本不得触发自动保存（保持非脏）");
    Ok(())
}

#[test]
fn stress_command_is_hidden_from_production_palette() -> Result<(), String> {
    // 与 spec_registry 门禁互为补充：注册表仍登记该命令但面板一律隐藏，
    // 文案不得出现调试向字样（压测 / GPU）污染正式生产界面
    for spec in PvEngine::registered_commands() {
        if spec.id == "hx.stress_20k_tubes" {
            assert!(!spec.palette_visible, "正式命令面板不得展示压测入口");
            let text = format!("{} {}", spec.title, spec.description);
            assert!(!text.contains("压测"));
            assert!(!text.to_uppercase().contains("GPU"));
            return Ok(());
        }
    }
    Err("注册表必须仍登记 hx.stress_20k_tubes（仅隐藏，不可删除）".to_string())
}
