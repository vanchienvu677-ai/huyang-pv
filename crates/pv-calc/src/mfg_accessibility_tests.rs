//! `MfgAccessibilityEngine` 3D 制造可达性与规范间距体检回归测试。
//!
//! 覆盖全部 4 类体检项的“合规零告警”与“故意制造违规必检出 Error/Warning”成对用例：
//! 1. 环/纵焊缝与开孔/补强圈最小净距（GB/T 150.4 / TSG 21）
//! 2. 法兰螺柱扳手操作空间（轴向背面净空 / 相邻法兰外缘 / 加强圈避让）
//! 3. 人孔旋转开盖包络干涉（接管 / 梯子 / 平台护栏 / 支座）
//! 4. 吊耳起吊钢丝绳包角、上部接管避让、立式重心稳定性与尾耳底口避让

use super::*;
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, LiftingLugKind, MainComponent, MainComponentKind,
    MfgStatus, NozzleFlangeSpec, Orientation, PartVisual, PvDocument, SaddleDetailSpec,
    StiffeningRingSection,
};

/// 构造干净的立式单筒节基线容器（Di=1600, δn=14, L=3600；两椭圆封头）
fn clean_vertical_vessel() -> (PvDocument, NodeId) {
    let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
    doc.meta.equipment_tag = "V-ACCESS-01".to_string();
    doc.meta.equipment_name = "制造可达性测试容器".to_string();
    doc.assemblies.clear();
    let bot_id = doc.alloc_id();
    let cyl_id = doc.alloc_id();
    let top_id = doc.alloc_id();
    let ap_id = doc.alloc_id();
    let cyl = MainComponent {
        id: cyl_id,
        name: "主筒节".to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::Cylinder {
            inner_diameter_mm: 1600.0,
            thickness_mm: 14.0,
            length_mm: 3600.0,
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    };
    let head = |id: NodeId, name: &str, flipped: bool| MainComponent {
        id,
        name: name.to_string(),
        material: "Q345R".to_string(),
        density_kg_m3: 7850.0,
        kind: MainComponentKind::EllipticalHead {
            inner_diameter_mm: 1600.0,
            thickness_mm: 14.0,
            blank_thickness_mm: 16.0,
            min_formed_thickness_mm: 12.0,
            straight_flange_mm: 40.0,
            flipped,
            standard: "GB/T 25198-2023".to_string(),
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
        attachments: Vec::new(),
    };
    doc.assemblies.push(AssemblyPoint {
        id: ap_id,
        name: "主装配体".to_string(),
        orientation: Orientation::Vertical,
        origin_mm: [0.0, 0.0, 0.0],
        custom_frame: None,
        main_chain: vec![
            head(bot_id, "下封头", true),
            cyl,
            head(top_id, "上封头", false),
        ],
    });
    (doc, cyl_id)
}

fn push_att(doc: &mut PvDocument, parent_id: NodeId, name: &str, kind: AttachmentKind) -> NodeId {
    let id = doc.alloc_id();
    for ap in &mut doc.assemblies {
        if let Some(mc) = ap.main_chain.iter_mut().find(|m| m.id == parent_id) {
            mc.attachments.push(Attachment {
                id,
                name: name.to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind,
                visual: PartVisual::default(),
                mfg: MfgStatus::default(),
            });
            return id;
        }
    }
    id
}

fn make_nozzle(
    dn_mm: f64,
    projection_mm: f64,
    axial_offset_mm: f64,
    angle_deg: f64,
    has_repad: bool,
    is_manhole: bool,
) -> AttachmentKind {
    AttachmentKind::Nozzle {
        dn_mm,
        projection_mm,
        wall_thickness_mm: 8.0,
        axial_offset_mm,
        angle_deg,
        has_repad,
        pn_mpa: 1.6,
        is_manhole,
        flange_spec: NozzleFlangeSpec::default(),
    }
}

/// ① 焊缝与开孔/补强圈净距：合规零告警 vs 贴环缝/贴纵缝必检出 Error/Warning。
#[test]
fn weld_clearance_clean_vs_violations() {
    let (mut doc, cyl_id) = clean_vertical_vessel();
    // 合理位置：z=1800（距两端环缝各 1800mm），方位 180°（远离 0° 默认纵焊缝）
    push_att(
        &mut doc,
        cyl_id,
        "N1",
        make_nozzle(100.0, 1100.0, 1800.0, 180.0, false, false),
    );
    let clean = MfgAccessibilityEngine::inspect_document(&doc);
    assert!(
        clean.is_clean(),
        "合规布置应零告警，实际：{:?}",
        clean.findings
    );
    assert!(clean.passed);
    assert_eq!(clean.checked_openings, 1);

    // 违规 A：管口中心距环焊缝仅 30mm（孔半径 ~58mm → 直接切入环焊缝 Error）
    let n_circ = push_att(
        &mut doc,
        cyl_id,
        "N-CIRC",
        make_nozzle(100.0, 1100.0, 30.0, 90.0, false, false),
    );
    // 违规 B：管口中心正压在默认 0° 纵焊缝上 → Error
    let n_long = push_att(
        &mut doc,
        cyl_id,
        "N-LONG",
        make_nozzle(100.0, 1100.0, 2600.0, 0.0, false, false),
    );
    // 违规 C：孔边距环缝合格（130mm > 58+40），但补强圈（半径 ~102mm）焊趾距环缝仅 28mm < 40mm → Warning
    let n_pad = push_att(
        &mut doc,
        cyl_id,
        "N-PAD",
        make_nozzle(100.0, 1100.0, 130.0, 270.0, true, false),
    );

    let rep = MfgAccessibilityEngine::inspect_document(&doc);
    assert!(!rep.passed);
    assert!(rep.findings.iter().any(|f| {
        f.category == AccessibilityCategory::WeldClearance
            && f.severity == AccessibilitySeverity::Error
            && f.primary_node_id == n_circ
            && f.title.contains("环焊缝")
    }));
    assert!(rep.findings.iter().any(|f| {
        f.category == AccessibilityCategory::WeldClearance
            && f.severity == AccessibilitySeverity::Error
            && f.primary_node_id == n_long
            && f.title.contains("纵焊缝")
    }));
    assert!(rep.findings.iter().any(|f| {
        f.category == AccessibilityCategory::WeldClearance
            && f.severity == AccessibilitySeverity::Warning
            && f.primary_node_id == n_pad
            && f.title.contains("补强圈")
    }));
}

/// ② 法兰螺柱扳手操作空间：合规零告警 vs 背面净空不足 / 邻法兰贴碰 / 加强圈干涉。
#[test]
fn wrench_clearance_clean_vs_violations() {
    let (mut doc, cyl_id) = clean_vertical_vessel();
    // 合理：外伸 1150（壳外壁 814，留空 >300mm），两管口轴向相隔 1200mm
    push_att(
        &mut doc,
        cyl_id,
        "N1",
        make_nozzle(100.0, 1150.0, 1000.0, 90.0, false, false),
    );
    push_att(
        &mut doc,
        cyl_id,
        "N2",
        make_nozzle(100.0, 1150.0, 2200.0, 90.0, false, false),
    );
    let clean = MfgAccessibilityEngine::inspect_document(&doc);
    assert!(
        clean.is_clean(),
        "合规法兰空间应零告警，实际：{:?}",
        clean.findings
    );

    // 违规 A：外伸过短（890mm，背面净空仅 ~54mm < 螺柱行程需求）→ Warning
    let n_short = push_att(
        &mut doc,
        cyl_id,
        "N-SHORT",
        make_nozzle(150.0, 890.0, 1500.0, 220.0, false, false),
    );
    // 违规 B：两相邻接管中心距仅 180mm（两 DN100 法兰外径均为 220mm，半径和 220 → 实体碰撞 Error）
    let n_clash = push_att(
        &mut doc,
        cyl_id,
        "N-CLASH",
        make_nozzle(100.0, 1150.0, 1180.0, 90.0, false, false),
    );
    // 违规 C：外侧加强圈紧贴 N2 法兰（轴向差仅 50mm < 法兰半径 110mm → Error）
    let ring_id = push_att(
        &mut doc,
        cyl_id,
        "SR-1",
        AttachmentKind::StiffeningRing {
            axial_offset_mm: 2250.0,
            height_mm: 360.0,
            thickness_mm: 16.0,
            section: StiffeningRingSection::default(),
        },
    );

    let rep = MfgAccessibilityEngine::inspect_document(&doc);
    assert!(!rep.passed);
    assert!(rep.findings.iter().any(|f| {
        f.category == AccessibilityCategory::WrenchClearance
            && f.primary_node_id == n_short
            && f.title.contains("背面")
    }));
    assert!(rep.findings.iter().any(|f| {
        f.category == AccessibilityCategory::WrenchClearance
            && f.severity == AccessibilitySeverity::Error
            && (f.primary_node_id == n_clash || f.related_node_ids.contains(&n_clash))
            && f.title.contains("碰撞")
    }));
    assert!(rep.findings.iter().any(|f| {
        f.category == AccessibilityCategory::WrenchClearance
            && f.severity == AccessibilitySeverity::Error
            && f.related_node_ids.contains(&ring_id)
    }));
}

/// ③ 人孔旋转开盖包络干涉：合规零告警 vs 撞相邻接管 / 梯子 / 鞍座支座。
#[test]
fn manhole_swing_envelope_clean_vs_violations() {
    let (mut doc, cyl_id) = clean_vertical_vessel();
    // 人孔 DN500 在 z=1800, 180°（远离 0° 纵焊缝，外伸 1200 足量）
    let mh_id = push_att(
        &mut doc,
        cyl_id,
        "M1",
        make_nozzle(500.0, 1200.0, 1800.0, 180.0, false, true),
    );
    // 远处接管（0° 反向，不会干涉人孔，z=1800 显式把纵缝设为 90° 避免焊缝告警）
    push_att(
        &mut doc,
        cyl_id,
        "N-FAR",
        make_nozzle(100.0, 1150.0, 1800.0, 0.0, false, false),
    );
    let mut seams = HashMap::new();
    seams.insert(cyl_id, 90.0);
    let clean = MfgAccessibilityEngine::inspect_document_with_seam_angles(&doc, &seams);
    assert!(
        clean.is_clean(),
        "合规人孔布置应零告警，实际：{:?}",
        clean.findings
    );
    assert_eq!(clean.checked_manholes, 1);

    // 违规 A：人孔旁 550mm 处放接管（落在人孔 ~795mm 旋转半径内 → Error）
    let n_near = push_att(
        &mut doc,
        cyl_id,
        "N-NEAR",
        make_nozzle(100.0, 1150.0, 2350.0, 180.0, false, false),
    );
    // 违规 B：直梯贴着人孔 200° 方位穿过 → Error
    let lad_id = push_att(
        &mut doc,
        cyl_id,
        "L-1",
        AttachmentKind::Ladder {
            start_elevation_mm: 200.0,
            end_elevation_mm: 3400.0,
            angle_deg: 200.0,
            width_mm: 450.0,
            is_spiral: false,
            has_safety_cage: true,
            has_fall_arrester: false,
            intermediate_platform_elevations_mm: Vec::new(),
            standard_code: "GB 4053.1-2025".to_string(),
        },
    );
    // 违规 C：鞍座落在人孔同方位且轴向重合 → Error
    let sad_id = push_att(
        &mut doc,
        cyl_id,
        "S-1",
        AttachmentKind::Saddle {
            axial_offset_mm: 1850.0,
            center_height_mm: 1200.0,
            wrap_angle_deg: 120.0,
            width_mm: 250.0,
            spec: SaddleDetailSpec {
                angle_deg: 180.0,
                ..SaddleDetailSpec::default()
            },
        },
    );

    let rep = MfgAccessibilityEngine::inspect_document_with_seam_angles(&doc, &seams);
    assert!(!rep.passed);
    assert!(rep.findings.iter().any(|f| {
        f.category == AccessibilityCategory::ManholeSwingEnvelope
            && f.severity == AccessibilitySeverity::Error
            && f.primary_node_id == mh_id
            && f.related_node_ids.contains(&n_near)
    }));
    assert!(rep.findings.iter().any(|f| {
        f.category == AccessibilityCategory::ManholeSwingEnvelope
            && f.severity == AccessibilitySeverity::Error
            && f.related_node_ids.contains(&lad_id)
    }));
    assert!(rep.findings.iter().any(|f| {
        f.category == AccessibilityCategory::ManholeSwingEnvelope
            && f.severity == AccessibilitySeverity::Error
            && f.related_node_ids.contains(&sad_id)
    }));
}

/// ④ 吊耳起吊钢丝绳包角、上部接管避让与立式重心稳定性：合规零告警 vs 必检出。
#[test]
fn lifting_sling_clearance_clean_vs_violations() {
    let (mut doc, cyl_id) = clean_vertical_vessel();
    // 合理：主吊耳在 z=2900（高于中段重心 ~2240mm），包角 30°，方位 90°/270°；接管在下方 z=1200, 180°
    push_att(
        &mut doc,
        cyl_id,
        "LUG-TOP",
        AttachmentKind::LiftingLug {
            lug_kind: LiftingLugKind::PlateSide,
            count: 2,
            rated_load_ton: 10.0,
            axial_offset_mm: 2900.0,
            start_angle_deg: 90.0,
            projection_mm: 180.0,
            sling_angle_deg: 30.0,
            device_dn_mm: 1600.0,
            head_thk_mm: 14.0,
            pin_shaft_dia_mm: 40.0,
            head_kind_idx: 0,
        },
    );
    push_att(
        &mut doc,
        cyl_id,
        "N-LOW",
        make_nozzle(100.0, 1150.0, 1200.0, 180.0, false, false),
    );
    let clean = MfgAccessibilityEngine::inspect_document(&doc);
    assert!(
        clean.is_clean(),
        "合规吊耳应零告警，实际：{:?}",
        clean.findings
    );
    assert_eq!(clean.checked_lifting_lugs, 1);

    // 违规 A：在上部 90° 吊索汇聚路径上放一只长外伸接管（z=3400, 90°）→ 钢丝绳刮碰法兰 Error
    let n_hit = push_att(
        &mut doc,
        cyl_id,
        "N-UPPER",
        make_nozzle(200.0, 1150.0, 3400.0, 90.0, false, false),
    );
    // 违规 B：主吊耳装在低位 z=600（远低于重心）且包角 65° 超 HG/T 21574 限值 → 两条 Error
    let lug_bad = push_att(
        &mut doc,
        cyl_id,
        "LUG-BAD",
        AttachmentKind::LiftingLug {
            lug_kind: LiftingLugKind::PlateSide,
            count: 2,
            rated_load_ton: 10.0,
            axial_offset_mm: 600.0,
            start_angle_deg: 180.0,
            projection_mm: 150.0,
            sling_angle_deg: 65.0,
            device_dn_mm: 1600.0,
            head_thk_mm: 14.0,
            pin_shaft_dia_mm: 40.0,
            head_kind_idx: 0,
        },
    );

    let rep = MfgAccessibilityEngine::inspect_document(&doc);
    assert!(!rep.passed);
    assert!(rep.findings.iter().any(|f| {
        f.category == AccessibilityCategory::LiftingSlingClearance
            && f.severity == AccessibilitySeverity::Error
            && f.related_node_ids.contains(&n_hit)
    }));
    assert!(rep.findings.iter().any(|f| {
        f.category == AccessibilityCategory::LiftingSlingClearance
            && f.severity == AccessibilitySeverity::Error
            && f.primary_node_id == lug_bad
            && f.title.contains("夹角")
    }));
    assert!(rep.findings.iter().any(|f| {
        f.category == AccessibilityCategory::LiftingSlingClearance
            && f.severity == AccessibilitySeverity::Error
            && f.primary_node_id == lug_bad
            && f.title.contains("重心")
    }));
    let md = rep.to_markdown();
    assert!(md.contains("3D 制造可达性与规范间距体检"));
    assert!(md.contains("不通过"));
}
