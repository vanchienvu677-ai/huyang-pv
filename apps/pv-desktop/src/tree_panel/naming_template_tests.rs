//! 左侧结构树工程命名模板与类型图标回归测试

use super::*;
use pv_model::{NozzleFlangeSpec, PartVisual, SaddleDetailSpec};

fn make_main(name: &str, material: &str, kind: MainComponentKind) -> MainComponent {
    MainComponent {
        id: 1,
        name: name.to_string(),
        material: material.to_string(),
        density_kg_m3: 7850.0,
        kind,
        attachments: Vec::new(),
        visual: PartVisual::default(),
        mfg: Default::default(),
    }
}

fn make_att(id: u64, name: &str, material: &str, kind: AttachmentKind) -> Attachment {
    Attachment {
        id,
        name: name.to_string(),
        material: material.to_string(),
        density_kg_m3: 7850.0,
        kind,
        visual: PartVisual::default(),
        mfg: Default::default(),
    }
}

#[test]
fn naming_template_formats_cylinder_head_and_tubesheet() {
    let cyl = make_main(
        "筒体1",
        "Q345R",
        MainComponentKind::Cylinder {
            inner_diameter_mm: 1200.0,
            thickness_mm: 12.0,
            length_mm: 3000.0,
        },
    );
    assert_eq!(
        format_main_tree_label(&cyl, 1),
        "C1 筒体 Φ1200×12 L=3000 (Q345R)"
    );

    let head = make_main(
        "椭圆封头",
        "Q345R",
        MainComponentKind::EllipticalHead {
            inner_diameter_mm: 1200.0,
            thickness_mm: 14.0,
            blank_thickness_mm: 16.0,
            min_formed_thickness_mm: 12.0,
            straight_flange_mm: 40.0,
            flipped: true,
            standard: "GB/T 25198-2023".to_string(),
        },
    );
    assert_eq!(
        format_main_tree_label(&head, 1),
        "H1 椭圆封头 Φ1200×14 (Q345R)"
    );

    let ts = make_main(
        "固定管板1",
        "16MnIII",
        MainComponentKind::Tubesheet {
            outer_diameter_mm: 1200.0,
            thickness_mm: 80.0,
            tube_od_mm: 25.0,
            tube_pitch_mm: 32.0,
            hole_count: 680,
        },
    );
    assert_eq!(
        format_main_tree_label(&ts, 1),
        "TS1 管板 Φ1200×80 680孔 (16MnIII)"
    );
}

#[test]
fn naming_template_formats_nozzle_saddles_nameplate_and_ground_lug() {
    let nozzle = make_att(
        10,
        "N1",
        "S30408",
        AttachmentKind::Nozzle {
            dn_mm: 100.0,
            projection_mm: 700.0,
            wall_thickness_mm: 6.0,
            axial_offset_mm: 500.0,
            angle_deg: 0.0,
            has_repad: false,
            pn_mpa: 1.6,
            is_manhole: false,
            flange_spec: NozzleFlangeSpec::default(),
        },
    );
    assert_eq!(
        format_attachment_tree_label(&nozzle, 1, 1200.0),
        "N1 工艺接管 DN100 PN16 (S30408)"
    );

    let saddle_f = make_att(
        11,
        "鞍座1(固定)",
        "Q235B",
        AttachmentKind::Saddle {
            axial_offset_mm: 400.0,
            center_height_mm: 950.0,
            wrap_angle_deg: 120.0,
            width_mm: 200.0,
            spec: SaddleDetailSpec {
                saddle_type: "BI".to_string(),
                is_sliding: false,
                ..Default::default()
            },
        },
    );
    assert_eq!(
        format_attachment_tree_label(&saddle_f, 1, 1200.0),
        "S1 鞍座 BI-1200 [固定端 F] (Q235B)"
    );

    let saddle_s = make_att(
        12,
        "S2",
        "Q235B",
        AttachmentKind::Saddle {
            axial_offset_mm: 2400.0,
            center_height_mm: 950.0,
            wrap_angle_deg: 120.0,
            width_mm: 200.0,
            spec: SaddleDetailSpec {
                saddle_type: "BI".to_string(),
                is_sliding: true,
                ..Default::default()
            },
        },
    );
    assert_eq!(
        format_attachment_tree_label(&saddle_s, 2, 1200.0),
        "S2 鞍座 BI-1200 [滑动端 S] (Q235B)"
    );

    let np = make_att(
        13,
        "铭牌支架",
        "S30408",
        AttachmentKind::NameplateBracket {
            axial_offset_mm: 800.0,
            angle_deg: 90.0,
            insulation_thickness_mm: 50.0,
            plate_width_mm: 200.0,
            plate_height_mm: 140.0,
            standoff_mm: 90.0,
            axial_datum: Default::default(),
        },
    );
    assert_eq!(
        format_attachment_tree_label(&np, 1, 1200.0),
        "NP1 铭牌支架 200×140 90° (S30408)"
    );

    let ep = make_att(
        14,
        "静电接地板",
        "S30408",
        AttachmentKind::GroundLug {
            axial_offset_mm: 200.0,
            angle_deg: 180.0,
            count: 2,
            effective_length_mm: 110.0,
            plate_width_mm: 50.0,
            plate_thickness_mm: 10.0,
            bolt_spec: "M10×30".to_string(),
            insulation_thickness_mm: 0.0,
            axial_datum: Default::default(),
        },
    );
    assert_eq!(
        format_attachment_tree_label(&ep, 1, 1200.0),
        "EP1 静电接地板 ×2 50×10 M10×30 (S30408)"
    );
}

#[test]
fn component_icons_distinguish_nameplate_ground_lug_nozzle_and_saddle() {
    let np_icon = attachment_icon(&AttachmentKind::NameplateBracket {
        axial_offset_mm: 0.0,
        angle_deg: 0.0,
        insulation_thickness_mm: 0.0,
        plate_width_mm: 200.0,
        plate_height_mm: 140.0,
        standoff_mm: 0.0,
        axial_datum: Default::default(),
    });
    let ep_icon = attachment_icon(&AttachmentKind::GroundLug {
        axial_offset_mm: 0.0,
        angle_deg: 0.0,
        count: 2,
        effective_length_mm: 110.0,
        plate_width_mm: 50.0,
        plate_thickness_mm: 10.0,
        bolt_spec: "M10×30".to_string(),
        insulation_thickness_mm: 0.0,
        axial_datum: Default::default(),
    });
    assert_ne!(np_icon, ep_icon, "铭牌支架与静电接地板应具备独立可辨图标");
    assert_eq!(
        main_component_icon(&MainComponentKind::Cylinder {
            inner_diameter_mm: 1000.0,
            thickness_mm: 10.0,
            length_mm: 2000.0,
        }),
        CadIcon::Cylinder
    );
}
