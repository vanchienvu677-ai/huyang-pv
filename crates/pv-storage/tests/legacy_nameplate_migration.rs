//! 第 2C-A 批回归：老 `.pvdoc` 无论经 `load_document`、`load_pvdoc` 还是桌面端
//! `load_document_tab_from_path` 打开，都必须执行 `NameplateAndGround` 无损拆分迁移。
//!
//! 历史漏口：`migrate_legacy_attachments` 全仓仅在 `load_document()` 调用过 1 次，
//! `load_pvdoc()` 直连路径（桌面端打开 `.pvdoc` 的真实链路）完全绕过迁移。

use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, MainComponent, MainComponentKind, Orientation,
    PvDocument, WorkMode,
};
use pv_storage::{load_document, load_pvdoc, save_pvdoc};

/// 构造含一个筒节与一个旧组合铭牌节点（带静电接地）的最小文档
fn doc_with_legacy() -> PvDocument {
    let mut doc = PvDocument {
        schema_version: 1,
        title: "迁移回归.pvdoc".to_string(),
        dirty: false,
        work_mode: WorkMode::Design,
        meta: pv_model::ProjectMeta::default(),
        lining: pv_model::LiningSpec::default(),
        assemblies: Vec::new(),
        notes: Vec::new(),
        checkpoints: Vec::new(),
        standard_snapshot: None,
        next_node_id: 100,
    };
    let mut mc = MainComponent {
        id: 10,
        name: "筒体".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 3000.0,
            thickness_mm: 12.0,
            length_mm: 6000.0,
        },
        attachments: Vec::new(),
        visual: Default::default(),
        mfg: Default::default(),
    };
    mc.attachments.push(Attachment {
        id: doc.alloc_id(),
        name: "铭牌座与接地极".to_string(),
        material: "Q235B".to_string(),
        density_kg_m3: 7850.0,
        kind: AttachmentKind::NameplateAndGround {
            axial_offset_mm: 1200.0,
            angle_deg: 90.0,
            insulation_thickness_mm: 80.0,
            has_ground_lug: true,
        },
        visual: Default::default(),
        mfg: Default::default(),
    });
    doc.assemblies.push(AssemblyPoint {
        id: 1,
        name: "装配点1".to_string(),
        origin_mm: [0.0, 0.0, 0.0],
        orientation: Orientation::Horizontal,
        custom_frame: None,
        main_chain: vec![mc],
    });
    doc
}

/// 断言文档已完成旧组合铭牌拆分：无 `NameplateAndGround` 残留、有独立铭牌支架
/// 与静电接地板，且铭牌参数无损保留
fn assert_migrated(doc: &PvDocument) -> Result<(), Box<dyn std::error::Error>> {
    let atts = &doc.assemblies[0].main_chain[0].attachments;
    let has_legacy = atts
        .iter()
        .any(|a| matches!(a.kind, AttachmentKind::NameplateAndGround { .. }));
    assert!(!has_legacy, "加载后不得残留旧 NameplateAndGround 组合节点");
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
                (insulation_thickness_mm - 80.0).abs() < 1e-6,
                "保温厚度应无损保留（当前 {insulation_thickness_mm}）"
            );
        }
        _ => return Err("铭牌支架变体字段核验失败".into()),
    }
    Ok(())
}

/// 桌面端打开 `.pvdoc` 的真实链路（`load_document_tab_from_path` 直调本函数）
#[test]
fn load_pvdoc_migrates_legacy_nameplate() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("pv_legacy_mig_{}.pvdoc", std::process::id()));
    save_pvdoc(&path, &doc_with_legacy())?;
    let doc = load_pvdoc(&path)?;
    assert_migrated(&doc)?;
    let _ = std::fs::remove_file(&path);
    Ok(())
}

/// 原有 `load_document` 通道保持迁移且幂等（重复迁移零新增）
#[test]
fn load_document_migration_is_idempotent() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("pv_legacy_mig_doc_{}.pvdoc", std::process::id()));
    save_pvdoc(&path, &doc_with_legacy())?;
    let doc = load_document(&path)?;
    assert_migrated(&doc)?;
    let count = doc.assemblies[0].main_chain[0].attachments.len();
    assert_eq!(count, 2, "拆分后应恰为铭牌支架 + 接地板两个附件");
    // 保存后再次加载：迁移不再新增节点
    save_pvdoc(&path, &doc)?;
    let reloaded = load_document(&path)?;
    assert_migrated(&reloaded)?;
    assert_eq!(
        reloaded.assemblies[0].main_chain[0].attachments.len(),
        count,
        "迁移幂等：重复加载不得新增拆分节点"
    );
    let _ = std::fs::remove_file(&path);
    Ok(())
}
