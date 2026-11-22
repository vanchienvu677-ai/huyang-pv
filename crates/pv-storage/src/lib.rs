//! L3 持久化存储引擎（`.pvdoc` 原子读写 + 项目库 + 报价单价表台账 + 车间报工流水）
//!
//! 严格遵循 HuyangPV L0→L5 分层门禁：
//! - 仅依赖 L0~L1（`pv-geom` / `pv-model`）与基础序列化库
//! - 严禁依赖同层 L3 crate（`pv-fab-quote` / `pv-export` / `pv-viewport`）与任何 GUI/GPU 库
//! - 全线零 `unsafe`、`unwrap`、`expect`、`panic`、`todo!`

pub mod error;
pub mod ghpv;
pub mod pvdoc;
pub mod repository;

pub use error::StorageError;
pub use ghpv::{
    export_ghpv_bytes, is_ghpv_file, load_ghpv, load_ghpv_with_preview, parse_ghpv_archive,
    parse_ghpv_bytes, save_ghpv,
};
pub use pvdoc::{MAX_SUPPORTED_SCHEMA_VERSION, load_document, load_pvdoc, save_document, save_pvdoc};
pub use repository::{
    StoredPricingProfile, StoredProjectSummary, WorkshopProgressLog, WorkspaceStore,
};

#[cfg(test)]
mod tests {
    use super::*;
    use pv_model::{MfgStage, presets};
    use std::time::{SystemTime, UNIX_EPOCH};

    fn unique_test_dir(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        std::env::temp_dir().join(format!("huyang_pv_storage_{tag}_{nanos}"))
    }

    #[test]
    fn pvdoc_atomic_roundtrip_and_store_crud_succeed() -> Result<(), StorageError> {
        let root = unique_test_dir("crud");
        let store = WorkspaceStore::open(&root)?;

        let doc = presets::preset_v1101_vertical_ptfe_tank();
        store.save_project("v1101_demo", &doc)?;
        let loaded = store.load_project("v1101_demo")?;
        assert_eq!(loaded.meta.equipment_tag, doc.meta.equipment_tag);
        assert_eq!(loaded.total_node_count(), doc.total_node_count());
        assert!(!loaded.dirty);

        let projects = store.list_projects()?;
        assert_eq!(projects.len(), 1);
        assert_eq!(projects[0].project_id, "v1101_demo");

        // 单价表 JSON 落盘与查询
        let payload = serde_json::json!({
            "profile_name": "测试单价表",
            "vat_rate": 0.13
        });
        store.save_pricing_profile("default_2026", "测试单价表", payload.clone())?;
        let prof = store.load_pricing_profile("default_2026")?;
        assert_eq!(prof.profile_json, payload);

        // 车间报工流水追加与查询
        let log1 = store.append_workshop_log(
            "V-1101",
            1,
            "筒体1",
            MfgStage::Welded,
            "焊接一班",
            "H2026-001",
            "纵环缝探伤待检",
        )?;
        assert_eq!(log1.seq, 1);
        let logs = store.list_workshop_logs("V-1101")?;
        assert_eq!(logs.len(), 1);
        assert_eq!(logs[0].stage, MfgStage::Welded);

        // 防路径穿越校验
        assert!(store.load_project("../etc/passwd").is_err());

        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }

    #[test]
    fn load_ghpv_real_attachment_succeeds() -> Result<(), StorageError> {
        let attachment_path = "/Users/apple/.t3/userdata/attachments/414db266-d7d6-476a-af36-6e96ab653116-17e9c67c-4c07-46de-9e24-85bd1dc74756-ghpv.ghpv";
        if !std::path::Path::new(attachment_path).exists() {
            return Ok(());
        }

        let (doc, preview) = load_ghpv_with_preview(attachment_path)?;
        assert_eq!(doc.meta.equipment_tag, "414db266-d7d6-476a-af36-6e96ab653116-17e9c67c-4c07-46de-9e24-85bd1dc74756-ghpv");
        assert_eq!(doc.assemblies.len(), 1);
        let ap = &doc.assemblies[0];
        assert_eq!(ap.main_chain.len(), 17);

        // 验证主构件
        let c1 = &ap.main_chain[0];
        assert_eq!(c1.name, "设备法兰1");
        assert_eq!(c1.material, "16MnⅡ");

        // 验证缩略图提取
        assert!(preview.is_some());
        if let Some(ref p) = preview {
            assert!(!p.is_empty());
            assert_eq!(&p[1..4], b"PNG");
        }

        // 验证通用加载器
        let generic_doc = load_document(attachment_path)?;
        assert_eq!(generic_doc.assemblies[0].main_chain.len(), 17);

        Ok(())
    }

    #[test]
    fn ghpv_export_and_reimport_roundtrip_succeeds() -> Result<(), StorageError> {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let bytes = export_ghpv_bytes(&doc)?;
        assert!(bytes.len() > 100);
        assert_eq!(&bytes[0..2], b"PK");

        let (reimported, _) = parse_ghpv_bytes(&bytes, &doc.meta.equipment_tag)?;
        assert_eq!(reimported.meta.equipment_tag, doc.meta.equipment_tag);
        assert_eq!(reimported.meta.equipment_name, doc.meta.equipment_name);
        assert_eq!(reimported.assemblies.len(), doc.assemblies.len());
        assert_eq!(
            reimported.assemblies[0].main_chain.len(),
            doc.assemblies[0].main_chain.len()
        );

        // 测试通过 save_document / load_document 自动按扩展名路由
        let root = unique_test_dir("ghpv_roundtrip");
        let file_path = root.join("V-1101.ghpv");
        let written = save_document(&file_path, &doc)?;
        assert!(written > 100);
        assert!((written as i64 - bytes.len() as i64).abs() < 50);
        let loaded = load_document(&file_path)?;
        assert_eq!(loaded.assemblies[0].main_chain.len(), doc.assemblies[0].main_chain.len());
        let _ = std::fs::remove_dir_all(&root);
        Ok(())
    }
}
