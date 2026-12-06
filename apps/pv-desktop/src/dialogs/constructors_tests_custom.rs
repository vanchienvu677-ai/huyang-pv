//! CustomPart 反建与字段级回归测试（5 种几何来源，自 constructors_tests.rs 迁出）
//!
//! 断言口径零变更；`custom_part_attachment` / `assert_custom_part_common_fields`
//! 仅组内消费，保持模块私有。

use super::*;
use pv_model::{Attachment, AttachmentKind, MfgStatus, PartVisual};

// ===== CustomPart 反建与更新字段级回归（5 种几何来源） =====

/// 构造 CustomPart 附属件
fn custom_part_attachment(id: u64, shape: pv_model::CustomPartShape) -> Attachment {
    Attachment {
        id,
        name: "非标件".to_string(),
        material: "304".to_string(),
        density_kg_m3: 7930.0,
        kind: AttachmentKind::CustomPart {
            part_no: "STD-CUSTOM-01".to_string(),
            shape,
            axial_offset_mm: 1200.0,
            angle_deg: 135.0,
            radial_offset_mm: 750.0,
            rot_deg: [10.0, 20.0, 30.0],
            override_weight_kg: Some(42.0),
            is_purchased: true,
            remark: "现场非标件".to_string(),
        },
        visual: PartVisual::default(),
        mfg: MfgStatus::default(),
    }
}

/// 断言反建弹窗的非几何字段与模型一致
fn assert_custom_part_common_fields(dlg: &ActiveDialog, id: u64) {
    assert!(
        matches!(dlg, ActiveDialog::CustomPart { .. }),
        "CustomPart 附属件应回填至自定义部件弹窗: {dlg:?}"
    );
    let ActiveDialog::CustomPart {
        edit_id,
        part_no,
        axial_offset_mm,
        angle_deg,
        radial_offset_mm,
        rot_deg,
        use_override_weight,
        override_weight_kg,
        is_purchased,
        remark,
        ..
    } = dlg
    else {
        return;
    };
    assert_eq!(*edit_id, Some(id));
    assert_eq!(part_no, "STD-CUSTOM-01");
    assert!((axial_offset_mm - 1200.0).abs() < 1e-9);
    assert!((angle_deg - 135.0).abs() < 1e-9);
    assert!((radial_offset_mm - 750.0).abs() < 1e-9);
    assert_eq!(*rot_deg, [10.0, 20.0, 30.0]);
    assert!(*use_override_weight);
    assert!((override_weight_kg - 42.0).abs() < 1e-9);
    assert!(*is_purchased);
    assert_eq!(remark, "现场非标件");
}

/// 反建路径（模型 → 弹窗）：长方体
#[test]
fn from_attachment_custom_part_box_maps_fields() {
    let att = custom_part_attachment(
        7001,
        pv_model::CustomPartShape::Box {
            length_mm: 320.0,
            width_mm: 210.0,
            height_mm: 180.0,
        },
    );
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert_custom_part_common_fields(&dlg, 7001);
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        length_mm,
        width_mm,
        height_mm,
        imported_brep,
        ..
    } = &dlg
    else {
        return;
    };
    assert_eq!(*shape_mode, 0);
    assert!((length_mm - 320.0).abs() < 1e-9);
    assert!((width_mm - 210.0).abs() < 1e-9);
    assert!((height_mm - 180.0).abs() < 1e-9);
    assert!(
        imported_brep.is_none(),
        "非 ImportedBrep 来源不应携带保真快照"
    );
}

/// 反建路径（模型 → 弹窗）：圆柱/圆管
#[test]
fn from_attachment_custom_part_cylinder_maps_fields() {
    let att = custom_part_attachment(
        7002,
        pv_model::CustomPartShape::Cylinder {
            od_mm: 273.0,
            id_mm: 220.0,
            length_mm: 480.0,
        },
    );
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert_custom_part_common_fields(&dlg, 7002);
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        od_mm,
        id_mm,
        length_mm,
        ..
    } = &dlg
    else {
        return;
    };
    assert_eq!(*shape_mode, 1);
    assert!((od_mm - 273.0).abs() < 1e-9);
    assert!((id_mm - 220.0).abs() < 1e-9);
    assert!((length_mm - 480.0).abs() < 1e-9);
}

/// 反建路径（模型 → 弹窗）：2D 回转截面，profile_text 必须可经解析器还原回原点列
#[test]
fn from_attachment_custom_part_revolved_profile_maps_fields() {
    let profile: Vec<[f64; 2]> = vec![[60.0, 0.0], [110.0, 40.0], [90.0, 140.0], [60.0, 180.0]];
    let att = custom_part_attachment(
        7003,
        pv_model::CustomPartShape::RevolvedProfile {
            profile_rz_mm: profile.clone(),
        },
    );
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert_custom_part_common_fields(&dlg, 7003);
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        profile_text,
        ..
    } = &dlg
    else {
        return;
    };
    assert_eq!(*shape_mode, 2);
    let reparsed = pv_model::CustomPartShape::parse_revolved_profile_text(profile_text);
    assert_eq!(reparsed, profile, "轮廓文本应可还原回原点列");
}

/// 反建路径（模型 → 弹窗）：外部网格（mesh_path 与 scale 逐一映射）
#[test]
fn from_attachment_custom_part_external_mesh_maps_fields() {
    let att = custom_part_attachment(
        7004,
        pv_model::CustomPartShape::ExternalMesh {
            mesh_path: "/tmp/silencer.stl".to_string(),
            scale: 1.25,
        },
    );
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert_custom_part_common_fields(&dlg, 7004);
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        mesh_path,
        mesh_scale,
        imported_brep,
        ..
    } = &dlg
    else {
        return;
    };
    assert_eq!(*shape_mode, 3);
    assert_eq!(mesh_path, "/tmp/silencer.stl");
    assert!((mesh_scale - 1.25).abs() < 1e-9);
    assert!(imported_brep.is_none());
}

/// 反建路径（模型 → 弹窗）：ImportedBrep 保真——整份 B-Rep 记录（含特征历史）快照到弹窗
#[test]
fn from_attachment_custom_part_imported_brep_keeps_full_fidelity() {
    let shape = pv_model::CustomPartShape::ImportedBrep {
        source_file: "/tmp/nozzle_assy.step".to_string(),
        brep_record_json: "{\"nodes\": [1, 2, 3]}".to_string(),
        scale: 2.0,
        features: vec![pv_model::CustomPartFeature::CylindricalCut {
            origin_mm: [0.0, 0.0, -40.0],
            radius_mm: 18.0,
            height_mm: 320.0,
        }],
    };
    let att = custom_part_attachment(7005, shape.clone());
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert_custom_part_common_fields(&dlg, 7005);
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        mesh_path,
        mesh_scale,
        imported_brep,
        ..
    } = &dlg
    else {
        return;
    };
    assert_eq!(*shape_mode, 3);
    assert_eq!(
        mesh_path, "/tmp/nozzle_assy.step",
        "mesh_path 应携带 B-Rep 源文件"
    );
    assert!((mesh_scale - 2.0).abs() < 1e-9);
    assert!(imported_brep.is_some(), "ImportedBrep 来源必须携带保真快照");
    let Some(snapshot) = imported_brep else {
        return;
    };
    assert_eq!(
        snapshot, &shape,
        "快照必须整份保真（含 brep_record_json 与特征历史）"
    );
}

/// 更新路径（弹窗 → 模型）：提交重建与模型反建构成往返，ImportedBrep 特征历史保真
#[test]
fn custom_part_update_round_trip_preserves_brep_features() {
    let shape = pv_model::CustomPartShape::ImportedBrep {
        source_file: "/tmp/pipe_cap.step".to_string(),
        brep_record_json: "{\"nodes\": [9]}".to_string(),
        scale: 1.5,
        features: Vec::new(),
    };
    let att = custom_part_attachment(7006, shape.clone());
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        length_mm,
        width_mm,
        height_mm,
        od_mm,
        id_mm,
        profile_text,
        mesh_path,
        mesh_scale,
        imported_brep,
        ..
    } = &dlg
    else {
        return;
    };
    // 模拟提交：勾选圆柱切除特征后重建
    let rebuilt = attachments_special::custom_part_shape_from_dialog_fields(
        *shape_mode,
        *length_mm,
        *width_mm,
        *height_mm,
        *od_mm,
        *id_mm,
        profile_text,
        mesh_path,
        *mesh_scale,
        imported_brep.as_ref(),
        true,
        [0.0, 0.0, -20.0],
        15.0,
        280.0,
    );
    let pv_model::CustomPartShape::ImportedBrep {
        source_file,
        brep_record_json,
        scale,
        features,
    } = &rebuilt
    else {
        unreachable!("ImportedBrep 弹窗提交应重建 ImportedBrep，实际为: {rebuilt:?}");
    };
    assert_eq!(source_file, "/tmp/pipe_cap.step");
    assert_eq!(brep_record_json, "{\"nodes\": [9]}");
    assert!((scale - 1.5).abs() < 1e-9, "提交时应同步弹窗缩放值");
    assert_eq!(
        features,
        &vec![pv_model::CustomPartFeature::CylindricalCut {
            origin_mm: [0.0, 0.0, -20.0],
            radius_mm: 15.0,
            height_mm: 280.0,
        }],
        "提交应把圆柱切除特征追加进特征历史"
    );
    // 反建 → 提交 → 反建：特征历史不丢
    let rebuilt_att = custom_part_attachment(7006, rebuilt);
    let dlg2 = ActiveDialog::from_attachment(&rebuilt_att);
    assert!(dlg2.is_some(), "from_attachment 不应返回 None");
    let Some(dlg2) = dlg2 else {
        return;
    };
    assert!(
        matches!(&dlg2, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart { imported_brep, .. } = &dlg2 else {
        return;
    };
    assert!(
        imported_brep.is_some(),
        "二次反建应继续携带 ImportedBrep 快照"
    );
    let Some(snapshot) = imported_brep else {
        return;
    };
    assert!(
        matches!(snapshot, pv_model::CustomPartShape::ImportedBrep { .. }),
        "快照应为 ImportedBrep"
    );
    let pv_model::CustomPartShape::ImportedBrep { features, .. } = snapshot else {
        return;
    };
    assert_eq!(features.len(), 1, "特征历史应保真");
}

/// 更新路径（弹窗 → 模型）：ImportedBrep 源文件被改动时退化为 ExternalMesh，不污染旧 B-Rep 记录
#[test]
fn custom_part_update_rebuilds_external_mesh_when_source_changed() {
    let shape = pv_model::CustomPartShape::ImportedBrep {
        source_file: "/tmp/old.step".to_string(),
        brep_record_json: "{}".to_string(),
        scale: 1.0,
        features: Vec::new(),
    };
    let att = custom_part_attachment(7007, shape);
    let dlg = ActiveDialog::from_attachment(&att);
    assert!(dlg.is_some(), "from_attachment 不应返回 None");
    let Some(dlg) = dlg else {
        return;
    };
    assert!(
        matches!(&dlg, ActiveDialog::CustomPart { .. }),
        "应为自定义部件弹窗"
    );
    let ActiveDialog::CustomPart {
        shape_mode,
        length_mm,
        width_mm,
        height_mm,
        od_mm,
        id_mm,
        profile_text,
        mesh_scale,
        imported_brep,
        ..
    } = &dlg
    else {
        return;
    };
    let rebuilt = attachments_special::custom_part_shape_from_dialog_fields(
        *shape_mode,
        *length_mm,
        *width_mm,
        *height_mm,
        *od_mm,
        *id_mm,
        profile_text,
        "/tmp/new.obj",
        *mesh_scale,
        imported_brep.as_ref(),
        false,
        [0.0, 0.0, 0.0],
        10.0,
        100.0,
    );
    assert_eq!(
        rebuilt,
        pv_model::CustomPartShape::ExternalMesh {
            mesh_path: "/tmp/new.obj".to_string(),
            scale: 1.0,
        },
        "源文件路径不一致时应退化为外部网格"
    );
}
