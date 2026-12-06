//! 第 2C-A 批回归（桌面级）：`load_document_tab_from_path` 是桌面端打开
//! `.pvdoc` / `.ghpv` 的真实链路，此前直调 `load_pvdoc` 与
//! `load_ghpv_with_geometry_and_report` 完全绕过 `migrate_legacy_attachments`。
//! 本测试锁死：两种格式经该入口打开后，旧 `NameplateAndGround` 组合节点
//! 100% 无损拆分为独立铭牌支架 + 静电接地板。

use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, MainComponent, MainComponentKind, Orientation,
    PvDocument, WorkMode,
};

/// 构造含一个筒节与一个旧组合铭牌节点（带静电接地）的最小文档
fn doc_with_legacy() -> PvDocument {
    let mut doc = PvDocument {
        schema_version: 1,
        title: "桌面迁移回归".to_string(),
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

fn assert_migrated(doc: &PvDocument) {
    let atts = &doc.assemblies[0].main_chain[0].attachments;
    let has_legacy = atts
        .iter()
        .any(|a| matches!(a.kind, AttachmentKind::NameplateAndGround { .. }));
    assert!(
        !has_legacy,
        "桌面入口打开后不得残留旧 NameplateAndGround 组合节点"
    );
    assert!(
        atts.iter()
            .any(|a| matches!(a.kind, AttachmentKind::NameplateBracket { .. })),
        "桌面入口打开后必须有独立铭牌支架"
    );
    assert!(
        atts.iter()
            .any(|a| matches!(a.kind, AttachmentKind::GroundLug { .. })),
        "桌面入口打开后必须有独立静电接地板"
    );
}

/// `.pvdoc` 经桌面级入口加载：迁移 100% 生效
#[test]
fn desktop_tab_load_migrates_legacy_pvdoc() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("pv_desktop_mig_{}.pvdoc", std::process::id()));
    pv_storage::save_pvdoc(&path, &doc_with_legacy())?;
    let (tab, message) = pv_engine::load_document_tab_from_path(path.to_str().unwrap_or(""))?;
    assert!(
        message.contains("已加载文档"),
        "加载提示应正常返回（当前：{message}）"
    );
    assert_migrated(&tab.doc);
    let _ = std::fs::remove_file(&path);
    Ok(())
}

/// `.ghpv` 经桌面级入口加载：迁移 100% 生效
#[test]
fn desktop_tab_load_migrates_legacy_ghpv() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::temp_dir().join(format!("pv_desktop_mig_{}.ghpv", std::process::id()));
    pv_storage::save_ghpv(&path, &doc_with_legacy())?;
    let (tab, message) = pv_engine::load_document_tab_from_path(path.to_str().unwrap_or(""))?;
    assert!(
        message.contains("已加载兼容模型"),
        "加载提示应正常返回（当前：{message}）"
    );
    assert_migrated(&tab.doc);
    let _ = std::fs::remove_file(&path);
    Ok(())
}
