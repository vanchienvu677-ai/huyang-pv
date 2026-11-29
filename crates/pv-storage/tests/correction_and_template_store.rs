//! 修正样本与参考底模（产品侧最小切片）契约。
use pv_storage::correction_store::{append_correction, load_corrections};
use pv_storage::template_store::{
    load_templates, save_template_from_doc, seed_from_presets_if_empty,
};

/// 修正样本：追加写本地 jsonl，可回读；id 自增
#[test]
fn correction_round_trip() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("pv_corr_{}", std::process::id()));
    std::fs::create_dir_all(&dir).ok();
    let p = dir.join("corrections.jsonl");
    let _ = std::fs::remove_file(&p);
    let id1 = append_correction(&dir, "shell.thickness_mm", "12.0", "14.0")?;
    let id2 = append_correction(&dir, "nozzles.{N1}.dn_mm", "80", "100")?;
    assert!(id2 > id1, "id 必须自增");
    let all = load_corrections(&dir)?;
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].field_path, "nozzles.{N1}.dn_mm");
    assert_eq!(all[1].confirmed, "100");
    Ok(())
}

/// 底模库：空库时从 presets 自播种（球罐/料仓跳过），可按文档再存
#[test]
fn template_store_seeds_and_saves() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("pv_tpl_{}", std::process::id()));
    std::fs::create_dir_all(&dir).ok();
    let p = dir.join("templates.json");
    let _ = std::fs::remove_file(&p);
    seed_from_presets_if_empty(&dir)?;
    let seeded = load_templates(&dir)?;
    assert!(
        seeded.len() >= 5,
        "9 台预置至少 5 台可规格化（球罐/料仓跳过）: {}",
        seeded.len()
    );
    assert!(
        seeded
            .iter()
            .any(|t| t.kind == pv_model::spec::EquipmentKind::VerticalVessel)
    );
    assert!(seeded.iter().any(|t| matches!(
        t.kind,
        pv_model::spec::EquipmentKind::FixedHeatExchanger
            | pv_model::spec::EquipmentKind::UTubeHeatExchanger
    )));

    let doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    save_template_from_doc(&dir, "我的立式罐底模", &doc)?;
    let after = load_templates(&dir)?;
    assert!(after.iter().any(|t| t.name == "我的立式罐底模"));
    assert!(after.iter().any(|t| (t.di_mm - 1200.0).abs() < 1.0));
    Ok(())
}
