use crate::main_parts::TubesheetBoltContext;
use crate::mesh_builders::{build_tubesheet_3d, resolve_flange_profile};
use pv_model::NozzleFlangeSpec;

#[test]
fn dn100_wn_profile_uses_catalog_height_and_pipe_series() {
    let spec = NozzleFlangeSpec {
        standard: "HG/T 20592-2009".to_string(),
        flange_type: "WN".to_string(),
        pipe_series: "B".to_string(),
        ..NozzleFlangeSpec::default()
    };
    let (ri, ro) = spec.effective_pipe_radii_mm(100.0, 6.0, false);
    let profile = resolve_flange_profile(&spec, 1.6, 100.0, ri * 2.0, ro * 2.0, 700.0);
    assert!(profile.is_some(), "DN100 PN16 WN 标准记录应存在");
    let profile = profile.unwrap_or_default();

    assert!((profile.pipe_od_mm - 108.0).abs() < 0.01);
    assert!((profile.flange_od_mm - 220.0).abs() < 0.01);
    assert!((profile.thickness_mm - 20.0).abs() < 0.01);
    assert!((profile.neck_diameter_mm - 131.0).abs() < 0.01);
    assert!((profile.weld_z_mm - (700.0 - profile.total_height_mm)).abs() < 0.01);
    assert!((profile.weld_z_mm - 648.0).abs() < 0.01);
    assert!((profile.back_z_mm - 680.0).abs() < 0.01);
    assert!((profile.bore_mm - 96.0).abs() < 0.01);
}

#[test]
fn configured_tubesheet_face_builds_neck_groove_and_protected_blind_holes() {
    let ctx = TubesheetBoltContext {
        n_bolts: 8,
        bcd_r_mm: 150.0,
        hole_r_mm: 9.0,
        pass_groove_face: Some((0.0, true, true)),
        has_bolt_ring: false,
        blind_hole_depth_mm: 500.0,
        groove_width_mm: 16.0,
        groove_depth_mm: 5.0,
        edge_connection: pv_model::TubesheetEdgeConnection::Clamped,
        tubeside_facing: 1,
        partition_groove: true,
        tube_projection_mm: 3.0,
        tubeside_clad_thk_mm: 2.0,
        shellside_neck_kind: 2,
        neck_height_mm: 24.0,
        neck_fillet_r_mm: 6.0,
        shellside_clad_thk_mm: 2.0,
    };
    let (mesh, _, _) = build_tubesheet_3d(400.0, 40.0, 25.4, 120, 7850.0, &ctx);
    let bounds = mesh.compute_aabb();

    assert!(!mesh.vertices.is_empty());
    assert!(!mesh.indices.is_empty());
    assert!((bounds.min[0] + 200.0).abs() < 1.0);
    assert!((bounds.max[0] - 200.0).abs() < 1.0);
    assert!(bounds.min[2] <= -24.0);
    assert!(bounds.max[2] >= 43.0);
    assert!(bounds.max[2] < 45.0, "盲孔深度必须在管板厚度内限幅");
}
