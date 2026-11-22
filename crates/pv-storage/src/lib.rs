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

    #[test]
    fn test_ghpv_real_models_head_orientation_and_dimensions() -> Result<(), StorageError> {
        use pv_model::{AttachmentKind, MainComponentKind, Orientation};
        use std::path::Path;

        // 1. 验证 2.储气罐 2立方.ghpv
        let tank_path = Path::new("../高惠资料/2.1模型参考/2.储气罐 2立方.ghpv");
        if tank_path.exists() {
            let doc = load_ghpv(tank_path)?;
            assert_eq!(doc.assemblies.len(), 1);
            let ap = &doc.assemblies[0];
            assert_eq!(ap.orientation, Orientation::Vertical);
            assert_eq!(ap.main_chain.len(), 3);

            // 底部封头1：向外凸出（flipped = true），直径 1000mm，壁厚 6mm，直边 25mm
            assert!(
                matches!(&ap.main_chain[0].kind, MainComponentKind::EllipticalHead { .. }),
                "第一个构件必须为椭圆封头"
            );
            if let MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                thickness_mm,
                straight_flange_mm,
                flipped,
                ..
            } = &ap.main_chain[0].kind
            {
                assert_eq!(*inner_diameter_mm, 1000.0);
                assert_eq!(*thickness_mm, 6.0);
                assert_eq!(*straight_flange_mm, 25.0);
                assert!(*flipped, "下封头方向必须翻转朝下(flipped=true)，严禁倒插入筒体");
            }

            // 中间筒体1：内径 1000mm，壁厚 6mm，长度 2200mm
            assert!(
                matches!(&ap.main_chain[1].kind, MainComponentKind::Cylinder { .. }),
                "第二个构件必须为筒体"
            );
            if let MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            } = &ap.main_chain[1].kind
            {
                assert_eq!(*inner_diameter_mm, 1000.0);
                assert_eq!(*thickness_mm, 6.0);
                assert_eq!(*length_mm, 2200.0);
            }

            // 顶部封头2：向上凸出（flipped = false），直径 1000mm，直边 25mm
            assert!(
                matches!(&ap.main_chain[2].kind, MainComponentKind::EllipticalHead { .. }),
                "第三个构件必须为椭圆封头"
            );
            if let MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                straight_flange_mm,
                flipped,
                ..
            } = &ap.main_chain[2].kind
            {
                assert_eq!(*inner_diameter_mm, 1000.0);
                assert_eq!(*straight_flange_mm, 25.0);
                assert!(!*flipped, "上封头方向必须朝上(flipped=false)");
            }

            // 验证筒体上的管口位置不再全部写死为 150mm
            let cyl_att = &ap.main_chain[1].attachments;
            assert!(!cyl_att.is_empty());
            let offsets: Vec<f64> = cyl_att
                .iter()
                .filter_map(|att| match &att.kind {
                    AttachmentKind::Nozzle { axial_offset_mm, .. } => Some(*axial_offset_mm),
                    _ => None,
                })
                .collect();
            // 真实模型中包含 1500, 300 等不同轴向定位，绝非全部 150
            assert!(offsets.iter().any(|&o| (o - 1500.0).abs() < 1e-2));
            assert!(offsets.iter().any(|&o| (o - 300.0).abs() < 1e-2));
        }

        // 2. 验证 卧式容器 (2).ghpv
        let horiz_path = Path::new("../高惠资料/2.1模型参考/卧式容器 (2).ghpv");
        if horiz_path.exists() {
            let doc = load_ghpv(horiz_path)?;
            let ap = &doc.assemblies[0];
            assert_eq!(ap.orientation, Orientation::Horizontal);

            // 左封头与右封头方向
            if let MainComponentKind::EllipticalHead { flipped, .. } = &ap.main_chain[0].kind {
                assert!(*flipped, "卧式容器左封头必须向左凸出(flipped=true)");
            }
            if let MainComponentKind::EllipticalHead { flipped, .. } = &ap.main_chain[2].kind {
                assert!(!*flipped, "卧式容器右封头必须向右凸出(flipped=false)");
            }

            // 验证鞍座的定位真实还原：400mm 与 3600mm
            let cyl_att = &ap.main_chain[1].attachments;
            let saddle_offsets: Vec<f64> = cyl_att
                .iter()
                .filter_map(|att| match &att.kind {
                    AttachmentKind::Saddle { axial_offset_mm, .. } => Some(*axial_offset_mm),
                    _ => None,
                })
                .collect();
            assert_eq!(saddle_offsets.len(), 2);
            assert!((saddle_offsets[0] - 400.0).abs() < 1e-2);
            assert!((saddle_offsets[1] - 3600.0).abs() < 1e-2);
        }

        // 3. 验证 卧式容器444.ghpv (大直径筒体与鞍座定位)
        let horiz444_path = Path::new("../高惠资料/2.1模型参考/卧式容器444.ghpv");
        if horiz444_path.exists() {
            let doc = load_ghpv(horiz444_path)?;
            let ap = &doc.assemblies[0];
            assert_eq!(ap.orientation, Orientation::Horizontal);

            // 鞍座定位尺寸真实还原：475mm 与 5075mm
            let cyl_att = &ap.main_chain[1].attachments;
            let saddle_offsets: Vec<f64> = cyl_att
                .iter()
                .filter_map(|att| match &att.kind {
                    AttachmentKind::Saddle { axial_offset_mm, .. } => Some(*axial_offset_mm),
                    _ => None,
                })
                .collect();
            assert_eq!(saddle_offsets.len(), 2);
            assert!((saddle_offsets[0] - 475.0).abs() < 1e-2);
            assert!((saddle_offsets[1] - 5075.0).abs() < 1e-2);
        }

        // 4. 验证 立式test.ghpv
        let vert_test_path = Path::new("../高惠资料/2.1模型参考/立式test.ghpv");
        if vert_test_path.exists() {
            let doc = load_ghpv(vert_test_path)?;
            let ap = &doc.assemblies[0];
            assert_eq!(ap.orientation, Orientation::Vertical);
            if let MainComponentKind::EllipticalHead { flipped, .. } = &ap.main_chain[0].kind {
                assert!(*flipped, "立式容器下封头必须向外翻转(flipped=true)");
            }
            let last_idx = ap.main_chain.len() - 1;
            if let MainComponentKind::EllipticalHead { flipped, .. } = &ap.main_chain[last_idx].kind {
                assert!(!*flipped, "立式容器顶封头必须朝上(flipped=false)");
            }
        }

        Ok(())
    }
}
