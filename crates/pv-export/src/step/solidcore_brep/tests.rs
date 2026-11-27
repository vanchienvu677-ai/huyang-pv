//! SolidCore 纯 Rust B-Rep 双轨三项实证门禁与全机往返测试

use pv_kernel::brep::{
    build_main_component_body, cut_nozzles_on_main_body, ensure_solidcore_session,
};
use crate::step::{StepExportMode, StepExportOptions, StepUpAxis, export_step_to_string};
use pv_kernel::evaluate_document;
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, MainComponent, MainComponentKind, MfgStatus,
    NozzleFlangeSpec, Orientation, PartVisual, presets,
};
use solidcore_ops::CheckLevel;
use solidcore_record::step::product as step_product_read;
use solidcore_step::p21;
use std::f64::consts::PI;
use std::time::Instant;

    /// 实证门禁 1：DN1200 筒体 + 偏心 45° 斜接管 B-Rep 布尔挖孔
    /// 验证：耗时统计、闭壳流形性 `is_manifold_solid`、`CheckLevel::Geometry` 零破面、切削后体积精度
    #[test]
    fn gate1_dn1200_cylinder_eccentric_45deg_skew_nozzle_boolean() -> Result<(), Box<dyn std::error::Error>> {
        ensure_solidcore_session();
        let t0 = Instant::now();

        let di = 1200.0;
        let thk = 14.0;
        let len = 2400.0;
        let ri = di * 0.5;
        let ro = ri + thk;

        let mut doc = presets::empty_document(1);
        doc.meta.equipment_tag = "G1-SKEW45".to_string();
        doc.meta.equipment_name = "斜接管门禁容器".to_string();

        let mut ap = AssemblyPoint {
            id: doc.alloc_id(),
            name: "立式装配点".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Vertical,
            custom_frame: None,
            main_chain: Vec::new(),
        };
        let mut cyl = MainComponent {
            id: doc.alloc_id(),
            name: "筒体1".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: di,
                thickness_mm: thk,
                length_mm: len,
            },
            visual: PartVisual::rgb(120, 175, 225),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        };
        let dn = 200.0;
        cyl.attachments.push(Attachment {
            id: doc.alloc_id(),
            name: "N1_偏心45度斜接管".to_string(),
            material: "20#".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: dn,
                projection_mm: 850.0,
                wall_thickness_mm: 10.0,
                axial_offset_mm: 1200.0,
                angle_deg: 30.0,
                has_repad: true,
                pn_mpa: 1.6,
                is_manhole: false,
                flange_spec: NozzleFlangeSpec {
                    eccentricity_mm: 180.0,
                    tilt_angle_deg: 45.0,
                    ..Default::default()
                },
            },
            visual: PartVisual::rgb(235, 165, 85),
            mfg: MfgStatus::default(),
        });
        ap.main_chain.push(cyl.clone());
        doc.assemblies.push(ap);

        // 单独检测壳体布尔后拓扑完整性与体积减少量
        let raw_body = build_main_component_body(&cyl)?;
        let raw_vol = raw_body.volume(1e-5)?;
        let expected_shell_vol = PI * (ro * ro - ri * ri) * len;
        assert!(
            (raw_vol - expected_shell_vol).abs() / expected_shell_vol < 1e-5,
            "未开孔筒体体积偏差过大: {raw_vol} vs {expected_shell_vol}"
        );

        let mut warnings = Vec::new();
        let (cut_body, cuts) = cut_nozzles_on_main_body(&cyl, raw_body, &mut warnings);
        assert_eq!(cuts, 1, "45° 偏心斜接管必须成功执行 1 次真实开孔布尔: {warnings:?}");
        assert!(cut_body.is_manifold_solid()?, "斜接管开孔后必须是闭合流形实体");
        let report = cut_body.check(CheckLevel::Geometry)?;
        assert!(
            report.is_valid(),
            "斜接管布尔后几何体检查存在破面/缝隙: {:?}",
            report.failed_tests()
        );
        let cut_vol = cut_body.volume(1e-4)?;
        let min_cut_vol = PI * (dn * 0.5) * (dn * 0.5) * thk;
        assert!(
            raw_vol - cut_vol >= min_cut_vol * 0.99,
            "斜插开孔减少体积不应小于正交孔体积: diff={}, min={}",
            raw_vol - cut_vol,
            min_cut_vol
        );

        let elapsed_ms = t0.elapsed().as_millis();
        eprintln!(
            "[SolidCore 门禁1] DN1200+偏心45°斜接管布尔耗时: {elapsed_ms} ms, 切削前体积={raw_vol:.1} mm³, 切削后={cut_vol:.1} mm³"
        );
        assert!(elapsed_ms < 15000, "门禁 1 布尔耗时过高: {elapsed_ms} ms");

        // 同文档 AP242 STEP 导出并验证可被 P21/STEP 解析器回读
        let scene = evaluate_document(&doc);
        let opts = StepExportOptions {
            use_solidcore_brep: true,
            ..Default::default()
        };
        let (step, export_rep) = export_step_to_string(&doc, &scene, None, &opts)?;
        assert_eq!(export_rep.format, "STEP AP242 (SolidCore B-Rep)");
        assert!(step.contains("AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF"));
        let ex = p21::parse(&step)?;
        let prod = step_product_read::read(&ex)?;
        assert!(
            !prod.definitions.is_empty(),
            "回读产品结构不应为空"
        );
        Ok(())
    }

    /// 实证门禁 2：2:1 标准椭圆封头旋转体 B-Rep + 偏心开孔与正/反朝向一致性
    #[test]
    fn gate2_elliptical_head_revolve_and_nozzle_cut() -> Result<(), Box<dyn std::error::Error>> {
        ensure_solidcore_session();
        let mut head = MainComponent {
            id: 1,
            name: "封头1".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::EllipticalHead {
                inner_diameter_mm: 1000.0,
                thickness_mm: 12.0,
                blank_thickness_mm: 14.0,
                min_formed_thickness_mm: 11.0,
                straight_flange_mm: 40.0,
                flipped: false,
                standard: "GB/T 25198-2023".to_string(),
            },
            visual: PartVisual::rgb(120, 175, 225),
            mfg: MfgStatus::default(),
            attachments: vec![Attachment {
                id: 2,
                name: "N_HEAD".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 150.0,
                    projection_mm: 450.0,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 0.0,
                    angle_deg: 0.0,
                    has_repad: false,
                    pn_mpa: 1.6,
                    is_manhole: false,
                    flange_spec: NozzleFlangeSpec {
                        eccentricity_mm: 180.0,
                        ..Default::default()
                    },
                },
                visual: PartVisual::rgb(235, 165, 85),
                mfg: MfgStatus::default(),
            }],
        };

        let raw_top = build_main_component_body(&head)?;
        assert!(raw_top.is_manifold_solid()?);
        assert!(raw_top.check(CheckLevel::Geometry)?.is_valid());
        let vol_top = raw_top.volume(1e-3)?;

        let mut warnings = Vec::new();
        let (cut_top, cuts) = cut_nozzles_on_main_body(&head, raw_top, &mut warnings);
        assert_eq!(cuts, 1, "椭圆封头偏心开孔应当成功: {warnings:?}");
        assert!(cut_top.is_manifold_solid()?);
        assert!(cut_top.volume(1e-3)? < vol_top);

        // 测试 flipped = true（下/左封头）体积对称且闭合有效
        if let MainComponentKind::EllipticalHead { flipped, .. } = &mut head.kind {
            *flipped = true;
        }
        let raw_bot = build_main_component_body(&head)?;
        assert!(raw_bot.is_manifold_solid()?);
        let vol_bot = raw_bot.volume(1e-3)?;
        assert!(
            (vol_top - vol_bot).abs() / vol_top < 1e-4,
            "正反椭圆封头旋转实体体积应一致: {vol_top} vs {vol_bot}"
        );
        Ok(())
    }

    /// 实证门禁 3：中文 `\X2\...\X0\` 编码树、Y-Up 坐标变换与预设全机 AP242 往返自检
    #[test]
    fn gate3_chinese_product_tree_and_presets_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
        for (doc, mode) in [
            (presets::preset_v1101_vertical_ptfe_tank(), StepExportMode::AssemblyInstanced),
            (presets::preset_3e_128_kettle_exchanger(), StepExportMode::AssemblyInstanced),
        ] {
            let scene = evaluate_document(&doc);
            let opts = StepExportOptions {
                mode,
                up_axis: StepUpAxis::YUp,
                use_solidcore_brep: true,
                ..Default::default()
            };
            let (step, report) = export_step_to_string(&doc, &scene, None, &opts)?;
            assert!(step.contains("\\X2\\"), "中文设备树应编码为 ISO 10303-21 \\X2\\");
            assert!(step.contains("NEXT_ASSEMBLY_USAGE_OCCURRENCE"));
            assert!(step.contains("MANIFOLD_SOLID_BREP"));
            assert!(report.stats.entity_count > 50);

            // 使用 SolidCore 官方 STEP 解析器做全量 P21 语法与产品结构回读校验
            let ex = p21::parse(&step)?;
            let prod = step_product_read::read(&ex)?;
            assert!(!prod.roots.is_empty());
            assert!(
                prod.products.iter().any(|p| p.name.contains("筒") || p.name.contains("壳") || p.name.contains("封头")),
                "回读后的产品名应完整恢复中文构件名"
            );
            eprintln!(
                "[SolidCore 门禁3] {} AP242 导出完成: {} bytes, {} entities, 管束复用={} 根, warnings={:?}",
                doc.meta.equipment_tag,
                report.stats.byte_len,
                report.stats.entity_count,
                report.stats.instanced_tube_count,
                report.warnings
            );
        }
        Ok(())
    }
