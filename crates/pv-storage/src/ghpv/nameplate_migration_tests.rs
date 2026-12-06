//! partType 3190 旧组合铭牌迁移收口回归（第 2C-A 批）。
//!
//! 覆盖全部 ghpv 公开加载入口与内存解析入口：任何路径打开旧档都必须先经
//! `migrate_legacy_attachments` 无损拆分；并锁死「保存→重开」幂等不翻倍。

use pv_model::{AttachmentKind, PvDocument};

use super::tests::{chain, document, fixture_zip, node};
use super::{
    load_ghpv, load_ghpv_with_geometry_and_report, load_ghpv_with_preview, load_ghpv_with_report,
    parse_ghpv_bytes, save_ghpv,
};

/// 断言文档已完成旧组合铭牌拆分：无 `NameplateAndGround` 残留、有独立铭牌支架与
/// 静电接地板，且铭牌轴向 / 方位角 / 保温厚度参数无损保留
fn assert_3190_migrated(doc: &PvDocument) -> Result<(), Box<dyn std::error::Error>> {
    let atts = &doc.assemblies[0].main_chain[0].attachments;
    assert!(!atts.is_empty(), "夹具文档应至少含一个附件");
    let has_legacy = atts
        .iter()
        .any(|a| matches!(a.kind, AttachmentKind::NameplateAndGround { .. }));
    assert!(
        !has_legacy,
        "加载后不得残留旧 NameplateAndGround 组合节点（附件数 {}）",
        atts.len()
    );
    let bracket = atts
        .iter()
        .find(|a| matches!(a.kind, AttachmentKind::NameplateBracket { .. }));
    assert!(bracket.is_some(), "迁移后必须有独立铭牌支架");
    let ground = atts
        .iter()
        .find(|a| matches!(a.kind, AttachmentKind::GroundLug { .. }));
    assert!(ground.is_some(), "迁移后必须有独立静电接地板");
    match bracket.map(|a| &a.kind) {
        Some(AttachmentKind::NameplateBracket {
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            ..
        }) => {
            assert!(
                (axial_offset_mm - 1200.0).abs() < 1e-6,
                "铭牌轴向位置应无损保留（当前 {axial_offset_mm}）"
            );
            assert!(
                (angle_deg - 90.0).abs() < 1e-6,
                "铭牌方位角应无损保留（当前 {angle_deg}）"
            );
            assert!(
                (insulation_thickness_mm - 60.0).abs() < 1e-6,
                "保温厚度应无损保留（当前 {insulation_thickness_mm}）"
            );
        }
        _ => return Err("铭牌支架变体字段核验失败".into()),
    }
    Ok(())
}

/// 第 2C-A 批回归：partType 3190 旧组合铭牌节点经任何 ghpv 加载入口打开后
/// 都必须无损拆分为独立铭牌支架 + 静电接地板。桌面端 `load_document_tab_from_path`
/// 走 `load_ghpv_with_geometry_and_report`，此前完全绕过 `migrate_legacy_attachments`
/// （全仓仅 `load_document` 调用过 1 次迁移），本测试锁死该漏口不再回开。
#[test]
fn ghpv_3190_legacy_nameplate_is_migrated_on_all_load_entries()
-> Result<(), Box<dyn std::error::Error>> {
    let legacy = document(vec![chain(
        "筒体1",
        node(
            1070,
            2,
            "筒体1",
            "Shell",
            &[
                ("f_shelldiameter", "2000"),
                ("g_shellthickness", "16"),
                ("h_shelllength", "3800"),
            ],
            &[],
            vec![],
        ),
        vec![node(
            3190,
            3,
            "铭牌",
            "Nameplate",
            &[("np_loc", "1200"), ("np_angle", "90"), ("np_H", "60")],
            &[],
            vec![],
        )],
    )]);
    let bytes = fixture_zip(legacy)?;

    // 内存解析入口（parse_ghpv_bytes）同样收口迁移
    let (doc, _) = parse_ghpv_bytes(&bytes, "Legacy3190")?;
    assert_3190_migrated(&doc)?;

    // 磁盘加载入口：桌面端 load_document_tab_from_path 使用的正是该函数
    let path = std::env::temp_dir().join(format!("pv_3190_mig_{}.ghpv", std::process::id()));
    std::fs::write(&path, &bytes)?;
    let (doc_disk, _, _) = load_ghpv_with_geometry_and_report(&path)?;
    assert_3190_migrated(&doc_disk)?;
    let expected_count = doc_disk.assemblies[0].main_chain[0].attachments.len();

    // load_ghpv / load_ghpv_with_report / load_ghpv_with_preview 全部生效
    let doc_simple = load_ghpv(&path)?;
    assert_3190_migrated(&doc_simple)?;
    let (doc_report, _) = load_ghpv_with_report(&path)?;
    assert_3190_migrated(&doc_report)?;
    let (doc_preview, _) = load_ghpv_with_preview(&path)?;
    assert_3190_migrated(&doc_preview)?;

    // 幂等：已迁移文档保存后再次加载，附件数不再增长（迁移零重复）
    save_ghpv(&path, &doc_simple)?;
    let doc_reload = load_ghpv(&path)?;
    assert_3190_migrated(&doc_reload)?;
    assert_eq!(
        doc_reload.assemblies[0].main_chain[0].attachments.len(),
        expected_count,
        "迁移幂等：重复加载不得新增拆分节点"
    );
    let _ = std::fs::remove_file(&path);
    Ok(())
}
