//! 老项目标准快照锁定向后兼容单元测试（第 2C-B 批）
//!
//! 验收口径：旧 `.pvdoc` 不带 `standard_snapshot` 字段时反序列化 100%
//! 兼容零报错；快照差异只生成只读提示，绝不改动原工程任何数值。

use pv_engine::{PvEngine, StandardUpgradeNotice};
use pv_model::presets::preset_3e_128_kettle_exchanger;
use pv_model::standard_snapshot::{STANDARDS_RELEASE_TAG, StandardSnapshotLock};

#[test]
fn legacy_json_without_snapshot_field_deserializes_cleanly() -> Result<(), String> {
    let doc = preset_3e_128_kettle_exchanger();
    // 路径一：模拟历史版本 `.pvdoc`（无快照字段）——预设文档快照为空，
    // `skip_serializing_if` 使键不出现在 JSON 中，缺字段回读必须零报错
    let value = serde_json::to_value(&doc).map_err(|e| e.to_string())?;
    assert!(
        value
            .as_object()
            .is_some_and(|o| !o.contains_key("standard_snapshot")),
        "快照为空时序列化不应写出该字段"
    );
    let legacy: pv_model::PvDocument =
        serde_json::from_value(value).map_err(|e| format!("旧 JSON 缺快照字段必须零报错：{e}"))?;
    assert!(legacy.standard_snapshot.is_none());
    // 除快照外全字段必须逐项一致（PartialEq 等值即证明未改动任何数值）
    let mut expected = doc.clone();
    expected.standard_snapshot = None;
    assert_eq!(legacy, expected);

    // 路径二：带快照的文档删除该字段后回读——同样零报错且快照归空
    let mut captured = doc;
    captured.standard_snapshot = Some(StandardSnapshotLock::capture_current(true));
    let mut with_key = serde_json::to_value(&captured).map_err(|e| e.to_string())?;
    let removed = with_key
        .as_object_mut()
        .ok_or_else(|| "文档应序列化为 JSON 对象".to_string())?
        .remove("standard_snapshot");
    assert!(removed.is_some(), "快照非空时序列化必须写出该字段");
    let stripped: pv_model::PvDocument =
        serde_json::from_value(with_key).map_err(|e| format!("剥快照后必须零报错：{e}"))?;
    assert!(stripped.standard_snapshot.is_none());
    assert_eq!(stripped, expected);
    Ok(())
}

#[test]
fn lock_json_without_captured_at_uses_default() -> Result<(), String> {
    // 早期快照格式无 captured_at 字段 → serde default 兼容读取
    let json = format!(
        r#"{{"catalog_fingerprint":"{STANDARDS_RELEASE_TAG}","formula_versions":{{"nozzle_net_length_formula_ver":"net-len-v1","zick_formula_ver":"zick-v1"}},"locked_to_project_version":true}}"#
    );
    let lock: StandardSnapshotLock =
        serde_json::from_str(&json).map_err(|e| format!("缺 captured_at 必须零报错：{e}"))?;
    assert_eq!(lock.captured_at_unix_secs, 0);
    assert!(lock.locked_to_project_version);
    assert!(lock.diff_domains_from_current().is_empty());
    Ok(())
}

#[test]
fn upgrade_notice_has_diff_but_never_mutates_document_values() -> Result<(), String> {
    let mut engine = PvEngine::new();
    // 模拟历史工程：无快照记录 → has_diff=true，只提示不改数
    let tab = engine
        .current_mut()
        .ok_or_else(|| "默认应存在激活标签页".to_string())?;
    tab.doc.standard_snapshot = None;
    let names_before = engine
        .current()
        .ok_or_else(|| "应存在激活工程".to_string())?
        .doc
        .assemblies
        .iter()
        .map(|a| a.name.clone())
        .collect::<Vec<_>>();
    let notice = engine
        .current_standard_upgrade_notice()
        .ok_or_else(|| "存在激活工程即生成提示".to_string())?;
    assert!(notice.has_diff);
    assert!(!notice.locked);
    assert!(!notice.changed_domains.is_empty());
    // 显式应用最新标准后：快照写入且锁定，模型数值零改动
    engine.apply_latest_standards_snapshot();
    let tab = engine
        .current()
        .ok_or_else(|| "应存在激活标签页".to_string())?;
    let snap = tab
        .doc
        .standard_snapshot
        .as_ref()
        .ok_or_else(|| "显式应用后必须写入快照".to_string())?;
    assert!(snap.locked_to_project_version);
    assert_eq!(snap.catalog_fingerprint, STANDARDS_RELEASE_TAG);
    assert!(tab.doc.dirty, "显式应用必须置脏以便随保存持久化");
    let names_after = tab
        .doc
        .assemblies
        .iter()
        .map(|a| a.name.clone())
        .collect::<Vec<_>>();
    assert_eq!(names_before, names_after);
    let notice_after = engine
        .current_standard_upgrade_notice()
        .ok_or_else(|| "存在激活工程".to_string())?;
    let StandardUpgradeNotice { has_diff, .. } = notice_after;
    assert!(!has_diff, "应用当前程序快照后差异应为空");
    Ok(())
}

#[test]
fn foreign_fingerprint_snapshot_reports_domain_diff_only() -> Result<(), String> {
    let mut engine = PvEngine::new();
    let tab = engine
        .current_mut()
        .ok_or_else(|| "默认应存在激活标签页".to_string())?;
    let mut lock = StandardSnapshotLock::capture_current(false);
    lock.catalog_fingerprint = "std-1970-01-01-r0".to_string();
    tab.doc.standard_snapshot = Some(lock);
    let notice = engine
        .current_standard_upgrade_notice()
        .ok_or_else(|| "存在工程".to_string())?;
    assert!(notice.has_diff);
    assert!(
        notice
            .changed_domains
            .iter()
            .any(|d| d.contains("标准件目录版本"))
    );
    assert!(!notice.locked);
    // 只读对比：文档快照保持原指纹不变
    let snap = engine
        .current()
        .ok_or_else(|| "应存在激活标签页".to_string())?
        .doc
        .standard_snapshot
        .clone()
        .ok_or_else(|| "应保留原快照".to_string())?;
    assert_eq!(snap.catalog_fingerprint, "std-1970-01-01-r0");
    Ok(())
}
