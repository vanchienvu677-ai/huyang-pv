//! 工艺与辅助附属件几何生成（支腿、吊耳、视镜、塔内件、铭牌接地、液位计、手孔、保温圈、螺旋破风板、内件防冲板、支承支座、安全泄放、夹套盘管、搅拌器、呼吸阀阻火器、牺牲阳极、排净放空）

use crate::main_parts::shell_local_inner_radius_mm;
use crate::mesh_builders::{
    make_box,
    make_hollow_frustum,
    make_perforated_blind_flange,
    make_perforated_flange_ring,
    make_solid_cylinder,
    make_uv_sphere,
};
use crate::{EvaluatedScene, RenderPart};
use glam::{Mat4, Quat, Vec3};
use pv_geom::{CadMesh, PhysicalProps, formulas};
use pv_model::{
    AssemblyPoint,
    Attachment,
    AttachmentKind,
    InternalBaffleKind,
    JacketKind,
    LegType,
    LiftingLugKind,
    MainComponent,
    MainComponentKind,
    PvDocument,
    SafetyReliefKind,
    SightGlassKind,
    TowerInternalKind,
};
use std::f32::consts::TAU;
use std::f64::consts::PI;

/// 生成工艺与辅助附属件并汇入场景
#[allow(clippy::too_many_arguments, unused_variables)]
pub(super) fn build_process_attachment(
    doc: &PvDocument,
    att: &Attachment,
    ap: &AssemblyPoint,
    parent: &MainComponent,
    parent_to_world: Mat4,
    parent_radius_mm: f64,
    parent_explode: Vec3,
    scene: &mut EvaluatedScene,
    dry_weight: &mut f64,
    total_outer: &mut f64,
    weighted_cg: &mut [f64; 3],
) {
    let rho = att.density_kg_m3;
    match &att.kind {
        AttachmentKind::SupportLeg {
            leg_type,
            count,
            leg_height_mm,
            section_size_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
        } => {
            let r = parent_radius_mm as f32;
            let n = (*count).clamp(2, 8);
            let h = (*leg_height_mm as f32).clamp(300.0, 4500.0);
            let sec = (*section_size_mm as f32).clamp(60.0, 360.0);
            let z_top = *axial_offset_mm as f32;
            let z_bot = z_top - h;
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let ang = (*start_angle_deg as f32 + (360.0 / n as f32) * i as f32).to_radians();
                let rot = Mat4::from_rotation_z(ang);
                match leg_type {
                    LegType::TypeA => {
                        let col = make_solid_cylinder(sec * 0.5, h, 14);
                        local_mesh.append_transformed(
                            &col,
                            rot * Mat4::from_translation(Vec3::new(r + sec * 0.35, 0.0, z_bot)),
                        );
                        let foot = make_box(sec * 1.9, sec * 1.9, 20.0);
                        local_mesh.append_transformed(
                            &foot,
                            rot * Mat4::from_translation(Vec3::new(r + sec * 0.35, 0.0, z_bot + 10.0)),
                        );
                    }
                    LegType::TypeC => {
                        let web = make_box(sec, 14.0, h);
                        local_mesh.append_transformed(
                            &web,
                            rot * Mat4::from_translation(Vec3::new(r + sec * 0.52, 0.0, z_bot + h * 0.5)),
                        );
                        for dy in [-sec * 0.38, sec * 0.38] {
                            let flange = make_box(sec * 0.92, 16.0, h);
                            local_mesh.append_transformed(
                                &flange,
                                rot * Mat4::from_translation(Vec3::new(r + sec * 0.52, dy, z_bot + h * 0.5)),
                            );
                        }
                        let foot = make_box(sec * 2.1, sec * 1.8, 24.0);
                        local_mesh.append_transformed(
                            &foot,
                            rot * Mat4::from_translation(Vec3::new(r + sec * 0.52, 0.0, z_bot + 12.0)),
                        );
                    }
                }
                if *has_repad {
                    let pad = make_box(16.0, sec * 1.6, (h * 0.32).clamp(180.0, 420.0));
                    local_mesh.append_transformed(
                        &pad,
                        rot * Mat4::from_translation(Vec3::new(r + 6.0, 0.0, z_top - (h * 0.14).min(180.0))),
                    );
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let unit_area_m2 = match leg_type {
                LegType::TypeA => PI * (*section_size_mm / 1000.0) * 0.008,
                LegType::TypeC => (*section_size_mm / 1000.0) * 0.022,
            };
            let solid_vol = f64::from(n) * (unit_area_m2 * (*leg_height_mm / 1000.0) + 0.0018);
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n) * (PI * (*section_size_mm / 1000.0) * (*leg_height_mm / 1000.0)),
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm - *leg_height_mm * 0.5,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *leg_height_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + Vec3::new(0.0, 0.0, -320.0),
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::LiftingLug {
            lug_kind,
            count,
            rated_load_ton,
            axial_offset_mm,
            start_angle_deg,
            projection_mm,
        } => {
            let r = parent_radius_mm as f32;
            let n = (*count).clamp(1, 4);
            let proj = (*projection_mm as f32).clamp(100.0, 600.0);
            let thk = (16.0 + (*rated_load_ton as f32) * 0.8).clamp(16.0, 48.0);
            let z_pos = *axial_offset_mm as f32;
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let ang = (*start_angle_deg as f32 + (360.0 / n as f32) * i as f32).to_radians();
                let rot = Mat4::from_rotation_z(ang);
                match lug_kind {
                    LiftingLugKind::PlateSide => {
                        let pad = make_box(16.0, proj * 1.15, proj * 1.45);
                        local_mesh.append_transformed(
                            &pad,
                            rot * Mat4::from_translation(Vec3::new(r + 6.0, 0.0, z_pos)),
                        );
                        let ear = make_box(proj, thk, proj * 1.1);
                        local_mesh.append_transformed(
                            &ear,
                            rot * Mat4::from_translation(Vec3::new(r + proj * 0.5, 0.0, z_pos)),
                        );
                    }
                    LiftingLugKind::TrunnionShaft => {
                        let pad = make_box(20.0, proj * 1.1, proj * 1.1);
                        local_mesh.append_transformed(
                            &pad,
                            rot * Mat4::from_translation(Vec3::new(r + 8.0, 0.0, z_pos)),
                        );
                        let shaft_r = (35.0 + (*rated_load_ton as f32) * 1.8).clamp(38.0, 120.0);
                        let shaft = make_solid_cylinder(shaft_r, proj, 18);
                        let to_radial = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
                        local_mesh.append_transformed(
                            &shaft,
                            rot * Mat4::from_translation(Vec3::new(r, 0.0, z_pos)) * Mat4::from_quat(to_radial),
                        );
                        let keeper = make_solid_cylinder(shaft_r * 1.32, 18.0, 18);
                        local_mesh.append_transformed(
                            &keeper,
                            rot * Mat4::from_translation(Vec3::new(r + proj, 0.0, z_pos)) * Mat4::from_quat(to_radial),
                        );
                    }
                    LiftingLugKind::TopPlate => {
                        let ear = make_box(proj * 0.9, thk, proj * 1.25);
                        local_mesh.append_transformed(
                            &ear,
                            rot * Mat4::from_translation(Vec3::new(r * 0.55, 0.0, z_pos + proj * 0.6)),
                        );
                    }
                    LiftingLugKind::TailLug => {
                        // 裙座底部重型翻转尾吊耳（垫板 + 双耳板 + 销轴套筒）
                        let pad = make_box(22.0, proj * 1.35, proj * 1.55);
                        local_mesh.append_transformed(
                            &pad,
                            rot * Mat4::from_translation(Vec3::new(r + 11.0, 0.0, z_pos)),
                        );
                        for dy in [-thk * 1.35, thk * 1.35] {
                            let cheek = make_box(proj, thk * 0.9, proj * 1.15);
                            local_mesh.append_transformed(
                                &cheek,
                                rot * Mat4::from_translation(Vec3::new(r + proj * 0.5, dy, z_pos)),
                            );
                        }
                        let pin = make_solid_cylinder(thk * 1.05, thk * 4.2, 16);
                        let to_tangential = Quat::from_rotation_arc(Vec3::Z, Vec3::Y);
                        local_mesh.append_transformed(
                            &pin,
                            rot * Mat4::from_translation(Vec3::new(
                                r + proj * 0.72,
                                -thk * 2.1,
                                z_pos,
                            )) * Mat4::from_quat(to_tangential),
                        );
                    }
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let one_vol = (f64::from(proj) * f64::from(proj) * f64::from(thk) * 1.45) / 1e9;
            let solid_vol = f64::from(n) * one_vol;
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n) * (f64::from(proj) * f64::from(proj) * 3.0) / 1e6,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: f64::from(proj),
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::SightGlass {
            glass_kind,
            dn_mm,
            slot_length_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            let local_r = shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm);
            let r_in = (*dn_mm * 0.5).max(25.0) as f32;
            let r_out = r_in + 10.0;
            let proj = (*projection_mm as f32).max(local_r as f32 + 95.0);
            let start_r = (local_r as f32 * 0.88).max(10.0);
            let mut local_mesh = CadMesh::default();
            match glass_kind {
                SightGlassKind::Circular => {
                    let neck = make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj - 24.0, 28, true);
                    local_mesh.append_transformed(&neck, Mat4::IDENTITY);
                    let flg_ro = r_out + (r_out * 0.52).clamp(32.0, 75.0);
                    let sg_bcd = (r_out + flg_ro) * 0.52;
                    let sg_hole_r = ((flg_ro - r_out) * 0.17).clamp(4.5, 11.0);
                    let cover = make_perforated_flange_ring(
                        r_in * 0.82,
                        flg_ro,
                        proj - 24.0,
                        proj,
                        sg_bcd,
                        sg_hole_r,
                        8,
                        true,
                    );
                    local_mesh.append_transformed(&cover, Mat4::IDENTITY);
                    let lens = make_solid_cylinder(r_in * 0.82, 12.0, 24);
                    local_mesh.append_transformed(&lens, Mat4::from_translation(Vec3::new(0.0, 0.0, proj - 16.0)));
                }
                SightGlassKind::Oblong => {
                    let slot_l = (*slot_length_mm as f32).clamp(160.0, 800.0);
                    let body_h = (proj - start_r).max(80.0);
                    let body = make_box(slot_l, r_out * 2.2, body_h);
                    local_mesh.append_transformed(
                        &body,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, start_r + body_h * 0.5)),
                    );
                    let frame = make_box(slot_l + 60.0, r_out * 2.8, 28.0);
                    local_mesh.append_transformed(
                        &frame,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj - 14.0)),
                    );
                }
            }
            let ang = (*angle_deg as f32).to_radians();
            let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
            let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
            let xform = parent_to_world
                * Mat4::from_translation(Vec3::new(0.0, 0.0, *axial_offset_mm as f32))
                * Mat4::from_quat(rot);
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, xform);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, proj + 75.0));
            let solid_vol = match glass_kind {
                SightGlassKind::Circular => {
                    PI * ((*dn_mm / 1000.0).powi(2) * 0.08 + (*dn_mm / 1000.0) * 0.012)
                }
                SightGlassKind::Oblong => {
                    ((*slot_length_mm / 1000.0) * (*dn_mm / 1000.0) * 0.14).max(0.004)
                }
            };
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: (solid_vol * 24.0).max(0.12),
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *dn_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            let explode_dir =
                xform.transform_vector3(Vec3::Z).normalize_or_zero() * 260.0 + parent_explode;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: explode_dir,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
        AttachmentKind::TowerInternal {
            internal_kind,
            axial_start_mm,
            layer_count,
            tray_spacing_mm,
            layer_thickness_mm,
            diameter_mm,
            ..
        } => {
            let r = ((*diameter_mm * 0.5) as f32).clamp(150.0, (parent_radius_mm as f32 - 8.0).max(160.0));
            let layers = (*layer_count).clamp(1, 60);
            let spacing = (*tray_spacing_mm as f32).max(120.0);
            let thk = match internal_kind {
                TowerInternalKind::SieveTray => (*layer_thickness_mm as f32).clamp(10.0, 60.0),
                TowerInternalKind::StructuredPacking => (*layer_thickness_mm as f32).clamp(150.0, spacing),
                TowerInternalKind::MeshDemister => (*layer_thickness_mm as f32).clamp(100.0, 300.0),
            };
            let mut local_mesh = CadMesh::default();
            for i in 0..layers {
                let z = *axial_start_mm as f32 + (i as f32) * spacing;
                let disc = make_solid_cylinder(r, thk, 32);
                local_mesh.append_transformed(&disc, Mat4::from_translation(Vec3::new(0.0, 0.0, z)));
                if *internal_kind == TowerInternalKind::SieveTray {
                    let side = if i % 2 == 0 { 1.0_f32 } else { -1.0_f32 };
                    let weir = make_box(24.0, r * 1.45, spacing * 0.72);
                    local_mesh.append_transformed(
                        &weir,
                        Mat4::from_translation(Vec3::new(side * r * 0.65, 0.0, z - spacing * 0.36)),
                    );
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let area_m2 = PI * (*diameter_mm / 2000.0).powi(2);
            let weight = match internal_kind {
                TowerInternalKind::SieveTray => f64::from(layers) * area_m2 * 48.0,
                TowerInternalKind::StructuredPacking => {
                    f64::from(layers) * area_m2 * (*layer_thickness_mm / 1000.0) * 260.0
                }
                TowerInternalKind::MeshDemister => {
                    f64::from(layers) * area_m2 * (*layer_thickness_mm / 1000.0) * 160.0
                }
            };
            let solid_vol = weight / (if rho > 100.0 { rho } else { 7850.0 });
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: 0.0,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_start_mm + 0.5 * f64::from(layers) * *tray_spacing_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *diameter_mm,
            };
            *dry_weight += weight;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::NameplateAndGround {
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            has_ground_lug,
        } => {
            let r = parent_radius_mm as f32;
            let standoff = (*insulation_thickness_mm as f32 + 45.0).clamp(45.0, 260.0);
            let ang = (*angle_deg as f32).to_radians();
            let rot = Mat4::from_rotation_z(ang);
            let z_pos = *axial_offset_mm as f32;
            let mut local_mesh = CadMesh::default();
            let bracket = make_box(standoff, 160.0, 110.0);
            local_mesh.append_transformed(
                &bracket,
                rot * Mat4::from_translation(Vec3::new(r + standoff * 0.5, 0.0, z_pos)),
            );
            let plate = make_box(8.0, 210.0, 140.0);
            local_mesh.append_transformed(
                &plate,
                rot * Mat4::from_translation(Vec3::new(r + standoff + 4.0, 0.0, z_pos)),
            );
            if *has_ground_lug {
                let lug = make_box(65.0, 45.0, 10.0);
                local_mesh.append_transformed(
                    &lug,
                    rot * Mat4::from_translation(Vec3::new(r + 32.0, 0.0, z_pos - 220.0)),
                );
                let bolt = make_solid_cylinder(6.0, 32.0, 8);
                local_mesh.append_transformed(
                    &bolt,
                    rot * Mat4::from_translation(Vec3::new(r + 48.0, 0.0, z_pos - 236.0)),
                );
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let weight = if *has_ground_lug { 3.2 } else { 2.4 };
            let solid_vol = weight / (if rho > 100.0 { rho } else { 7850.0 });
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: 0.12,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: 210.0,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::LevelGauge {
            dn_mm,
            center_distance_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            is_magnetic,
            ..
        } => {
            let r = parent_radius_mm as f32;
            let pipe_r = ((*dn_mm * 0.5) as f32).clamp(10.0, 40.0);
            let proj = (*projection_mm as f32).max(r + 180.0);
            let span = (*center_distance_mm as f32).clamp(300.0, 4000.0);
            let z0 = *axial_offset_mm as f32;
            let z1 = z0 + span;
            let ang = (*angle_deg as f32).to_radians();
            let rot = Mat4::from_rotation_z(ang);
            let mut local_mesh = CadMesh::default();
            let to_radial = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
            for z in [z0, z1] {
                let stub = make_solid_cylinder(pipe_r, proj - r * 0.88, 14);
                local_mesh.append_transformed(
                    &stub,
                    rot * Mat4::from_translation(Vec3::new(r * 0.88, 0.0, z)) * Mat4::from_quat(to_radial),
                );
                let flg = make_solid_cylinder(pipe_r * 2.1, 22.0, 16);
                local_mesh.append_transformed(
                    &flg,
                    rot * Mat4::from_translation(Vec3::new(proj - 55.0, 0.0, z)) * Mat4::from_quat(to_radial),
                );
            }
            if *is_magnetic {
                let col = make_solid_cylinder((pipe_r * 1.65).clamp(24.0, 48.0), span + 180.0, 18);
                local_mesh.append_transformed(
                    &col,
                    rot * Mat4::from_translation(Vec3::new(proj, 0.0, z0 - 90.0)),
                );
                let indicator = make_box(22.0, 48.0, span + 40.0);
                local_mesh.append_transformed(
                    &indicator,
                    rot * Mat4::from_translation(Vec3::new(proj + 38.0, 0.0, z0 + span * 0.5)),
                );
            } else {
                let body = make_box(54.0, 68.0, span + 120.0);
                local_mesh.append_transformed(
                    &body,
                    rot * Mat4::from_translation(Vec3::new(proj, 0.0, z0 + span * 0.5)),
                );
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let tip_world = parent_to_world
                .transform_point3((rot * Vec3::new(proj + 85.0, 0.0, z0 + span * 0.5).extend(1.0)).truncate());
            let weight = (12.0 + (*center_distance_mm / 1000.0) * if *is_magnetic { 11.5 } else { 18.0 }).max(14.0);
            let solid_vol = weight / (if rho > 100.0 { rho } else { 7850.0 });
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: 0.18 + (*center_distance_mm / 1000.0) * 0.25,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm + *center_distance_mm * 0.5,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *center_distance_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
        AttachmentKind::Handhole {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            is_quick_open,
            ..
        } => {
            let local_r = shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm);
            let r_in = (*dn_mm * 0.5).clamp(50.0, 250.0) as f32;
            let r_out = r_in + 8.0;
            let proj = (*projection_mm as f32).max(local_r as f32 + 120.0);
            let start_r = (local_r as f32 * 0.86).max(10.0);
            let mut local_mesh = make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj - 26.0, 28, true);
            let flg_ro = r_out + (r_out * 0.45).clamp(36.0, 80.0);
            let hh_n_bolts = if *dn_mm >= 200.0 { 12 } else { 8 };
            let hh_bcd = (r_out + flg_ro) * 0.52;
            let hh_hole_r = ((flg_ro - r_out) * 0.16).clamp(5.0, 13.0);
            let flange = make_perforated_flange_ring(
                r_in,
                flg_ro,
                proj - 26.0,
                proj - 8.0,
                hh_bcd,
                hh_hole_r,
                hh_n_bolts,
                true,
            );
            local_mesh.append_transformed(&flange, Mat4::IDENTITY);
            let cover = make_perforated_blind_flange(
                flg_ro,
                proj - 8.0,
                proj + 12.0,
                hh_bcd,
                hh_hole_r,
                hh_n_bolts,
                true,
            );
            local_mesh.append_transformed(&cover, Mat4::IDENTITY);
            if *is_quick_open {
                let hinge = make_box(flg_ro * 0.7, 26.0, 36.0);
                local_mesh.append_transformed(
                    &hinge,
                    Mat4::from_translation(Vec3::new(flg_ro * 0.95, 0.0, proj + 14.0)),
                );
                let handle = make_box(24.0, flg_ro * 0.75, 42.0);
                local_mesh.append_transformed(
                    &handle,
                    Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 24.0)),
                );
            }
            let ang = (*angle_deg as f32).to_radians();
            let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
            let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
            let xform = parent_to_world
                * Mat4::from_translation(Vec3::new(0.0, 0.0, *axial_offset_mm as f32))
                * Mat4::from_quat(rot);
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, xform);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, proj + 75.0));
            let pipe_len = (f64::from(proj) - parent_radius_mm).max(120.0);
            let pipe_vol = formulas::cylinder_solid_volume_m3(*dn_mm, 8.0, pipe_len);
            let cover_vol = PI * (f64::from(flg_ro) / 1000.0).powi(2) * 0.038;
            let solid_vol = pipe_vol + cover_vol * if *is_quick_open { 1.18 } else { 1.0 };
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: formulas::cylinder_internal_volume_m3(*dn_mm, pipe_len),
                outer_area_m2: PI * ((*dn_mm + 16.0) / 1000.0) * (pipe_len / 1000.0) + 0.08,
                inner_area_m2: PI * (*dn_mm / 1000.0) * (pipe_len / 1000.0),
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: PI * (*dn_mm + 8.0),
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            let explode_dir =
                xform.transform_vector3(Vec3::Z).normalize_or_zero() * 280.0 + parent_explode;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: explode_dir,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
        AttachmentKind::InsulationSupportRing {
            axial_start_mm,
            ring_count,
            ring_spacing_mm,
            ring_width_mm,
            ring_thickness_mm,
        } => {
            let ri = parent_radius_mm as f32 + 8.0;
            let ro = ri + (*ring_width_mm as f32).clamp(30.0, 200.0);
            let thk = (*ring_thickness_mm as f32).clamp(4.0, 20.0);
            let n = (*ring_count).clamp(1, 32);
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let z = *axial_start_mm as f32 + (i as f32) * (*ring_spacing_mm as f32);
                let ring = make_hollow_frustum(ri, ro, ri, ro, z - thk * 0.5, z + thk * 0.5, 44, true);
                local_mesh.append_transformed(&ring, Mat4::IDENTITY);
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let one_vol = PI
                * ((f64::from(ro) / 1000.0).powi(2) - (f64::from(ri) / 1000.0).powi(2))
                * (*ring_thickness_mm / 1000.0);
            let solid_vol = f64::from(n) * one_vol;
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n) * 2.0 * PI * ((f64::from(ro) / 1000.0).powi(2) - (f64::from(ri) / 1000.0).powi(2)),
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_start_mm + 0.5 * f64::from(n.saturating_sub(1)) * *ring_spacing_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: PI * f64::from(ri + ro),
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::HelicalStrake {
            axial_start_mm,
            height_mm,
            pitch_mm,
            starts,
            width_mm,
            thickness_mm,
            start_angle_deg,
        } => {
            let shell_thk = match &parent.kind {
                MainComponentKind::Cylinder { thickness_mm, .. } => *thickness_mm as f32,
                _ => 8.0,
            };
            let r_shell = parent_radius_mm as f32 + shell_thk;
            let w = (*width_mm as f32).clamp(40.0, 450.0);
            let thk = (*thickness_mm as f32).clamp(4.0, 30.0);
            let h = (*height_mm as f32).max(500.0);
            let pitch = (*pitch_mm as f32).max(500.0);
            let n_starts = (*starts).clamp(1, 6);
            let turns = (h / pitch).max(0.25);
            let r_mid = r_shell + w * 0.5;
            let steps = ((turns * 36.0).ceil() as usize).clamp(24, 180);
            let base_ang0 = (*start_angle_deg as f32).to_radians();

            let mut local_mesh = CadMesh::default();
            for s in 0..n_starts {
                let s_ang = base_ang0 + (s as f32 / n_starts as f32) * TAU;
                for k in 0..steps {
                    let f0 = k as f32 / steps as f32;
                    let f1 = (k + 1) as f32 / steps as f32;
                    let fm = 0.5 * (f0 + f1);
                    let a0 = s_ang + f0 * turns * TAU;
                    let a1 = s_ang + f1 * turns * TAU;
                    let am = s_ang + fm * turns * TAU;
                    let z0 = *axial_start_mm as f32 + f0 * h;
                    let z1 = *axial_start_mm as f32 + f1 * h;
                    let zm = 0.5 * (z0 + z1);
                    let p0 = Vec3::new(r_mid * a0.cos(), r_mid * a0.sin(), z0);
                    let p1 = Vec3::new(r_mid * a1.cos(), r_mid * a1.sin(), z1);
                    let seg_vec = p1 - p0;
                    let seg_len = seg_vec.length().max(1.0);
                    let t_dir = seg_vec / seg_len;
                    let r_dir = Vec3::new(am.cos(), am.sin(), 0.0);
                    let n_dir = t_dir.cross(r_dir).normalize_or_zero();
                    let center = Vec3::new(r_mid * am.cos(), r_mid * am.sin(), zm);
                    let seg_xf = Mat4::from_cols(
                        glam::Vec4::new(r_dir.x, r_dir.y, r_dir.z, 0.0),
                        glam::Vec4::new(n_dir.x, n_dir.y, n_dir.z, 0.0),
                        glam::Vec4::new(t_dir.x, t_dir.y, t_dir.z, 0.0),
                        glam::Vec4::new(center.x, center.y, center.z, 1.0),
                    );
                    let seg_box = make_box(w, thk, seg_len * 1.05);
                    local_mesh.append_transformed(&seg_box, seg_xf);
                }
            }

            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);

            let single_len_mm =
                f64::from(h).hypot(f64::from(turns) * std::f64::consts::TAU * f64::from(r_mid));
            let solid_vol = f64::from(n_starts)
                * (f64::from(w) / 1000.0)
                * (f64::from(thk) / 1000.0)
                * (single_len_mm / 1000.0);
            let weight = solid_vol * rho;
            let outer_area =
                f64::from(n_starts) * 2.0 * (f64::from(w) / 1000.0) * (single_len_mm / 1000.0);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: outer_area,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_start_mm + f64::from(h) * 0.5,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: single_len_mm,
            };
            *dry_weight += weight;
            *total_outer += outer_area;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + Vec3::Z * 180.0,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::InternalBaffleOrPipe {
            baffle_kind,
            axial_offset_mm,
            angle_deg,
            size_mm,
            thickness_mm,
        } => {
            let shell_r_in = (parent_radius_mm as f32).max(100.0);
            let r = (shell_r_in - 20.0).max(80.0);
            let sz = (*size_mm as f32).clamp(80.0, shell_r_in * 4.0);
            let thk = (*thickness_mm as f32).clamp(4.0, 24.0);
            let ang = (*angle_deg as f32).to_radians();
            let rot = Mat4::from_rotation_z(ang);
            let z_pos = *axial_offset_mm as f32;
            let mut local_mesh = CadMesh::default();
            match baffle_kind {
                InternalBaffleKind::ImpingementPlate => {
                    let plate_sz = sz.min(r * 1.85);
                    let plate = make_box(thk, plate_sz, plate_sz);
                    local_mesh.append_transformed(
                        &plate,
                        rot * Mat4::from_translation(Vec3::new((r - 90.0).max(20.0), 0.0, z_pos)),
                    );
                    for dy in [-plate_sz * 0.35, plate_sz * 0.35] {
                        let leg = make_box(90.0, thk, 32.0);
                        local_mesh.append_transformed(
                            &leg,
                            rot * Mat4::from_translation(Vec3::new((r - 45.0).max(10.0), dy, z_pos)),
                        );
                    }
                }
                InternalBaffleKind::VortexBreaker => {
                    let vb_sz = sz.min(r * 1.85);
                    let b1 = make_box(vb_sz * 0.55, thk, vb_sz);
                    let b2 = make_box(vb_sz * 0.55, vb_sz, thk);
                    local_mesh.append_transformed(
                        &b1,
                        rot * Mat4::from_translation(Vec3::new((r - vb_sz * 0.28).max(20.0), 0.0, z_pos)),
                    );
                    local_mesh.append_transformed(
                        &b2,
                        rot * Mat4::from_translation(Vec3::new((r - vb_sz * 0.28).max(20.0), 0.0, z_pos)),
                    );
                }
                InternalBaffleKind::DistributorPipe => {
                    let pipe_sz = sz.min(r * 1.85);
                    let pipe_r = (pipe_sz * 0.08).clamp(20.0, 75.0);
                    let pipe = make_solid_cylinder(pipe_r, pipe_sz, 16);
                    let to_radial = Quat::from_rotation_arc(Vec3::Z, -Vec3::X);
                    local_mesh.append_transformed(
                        &pipe,
                        rot * Mat4::from_translation(Vec3::new(r, 0.0, z_pos)) * Mat4::from_quat(to_radial),
                    );
                }
                InternalBaffleKind::CenterStandpipe => {
                    // 内部竖直中心立管（严格按母壳内半径 shell_r_in 推算：DN2000 -> Φ325×8 L=1593 + 顶罩 Φ480×8）
                    let stand_ro = (shell_r_in * 0.1625).clamp(80.0, 220.0);
                    let stand_ri = (stand_ro - thk).max(stand_ro * 0.85);
                    let stand_h = sz.clamp(300.0, 4000.0);
                    let stand = make_hollow_frustum(stand_ri, stand_ro, stand_ri, stand_ro, z_pos, z_pos + stand_h, 28, true);
                    local_mesh.append_transformed(&stand, Mat4::IDENTITY);

                    let hood_ro = (stand_ro * (240.0 / 162.5)).clamp(120.0, shell_r_in * 0.45);
                    let hood_ri = (hood_ro - thk).max(hood_ro * 0.88);
                    let hood_h = (stand_h * 0.1833).clamp(160.0, 420.0);
                    let hood_z0 = z_pos + stand_h - hood_h * 0.35;
                    let hood = make_hollow_frustum(hood_ri, hood_ro, hood_ri, hood_ro, hood_z0, hood_z0 + hood_h, 32, true);
                    local_mesh.append_transformed(&hood, Mat4::IDENTITY);
                    let cap = make_solid_cylinder(hood_ro, thk, 32);
                    local_mesh.append_transformed(&cap, Mat4::from_translation(Vec3::new(0.0, 0.0, hood_z0 + hood_h)));
                }
                InternalBaffleKind::HelicalGuideVane => {
                    // 3 段 120° 连续接力右旋贴壁环形螺旋导流叶片（累计 360° 整圈，r_in=Ø1310/2=655mm，r_out=R975=shell_r_in-25mm，板宽 B=320mm）
                    let r_out = (shell_r_in - 25.0).max(200.0);
                    let r_in = (shell_r_in * 0.655).clamp(120.0, r_out - 120.0);
                    let blade_w = r_out - r_in;
                    let r_mid = 0.5 * (r_in + r_out);
                    let pitch_mm = sz.clamp(600.0, 4000.0);
                    let vane_sweep_deg = 120.0_f32;
                    let vane_sweep_rad = vane_sweep_deg.to_radians();
                    let segs = 18_usize;
                    let seg_arc = (r_mid * vane_sweep_rad / (segs as f32)).max(25.0);
                    let vane_rise = pitch_mm * (vane_sweep_deg / 360.0);
                    let helix_tilt = (pitch_mm / (TAU * r_mid)).atan();

                    for vane_idx in 0..3_usize {
                        let base_ang = (*angle_deg as f32 + vane_sweep_deg * (vane_idx as f32)).to_radians();
                        let z_base = z_pos + vane_rise * (vane_idx as f32);
                        for s in 0..segs {
                            let t = (s as f32 + 0.5) / (segs as f32);
                            let ang = base_ang + vane_sweep_rad * t;
                            let z_seg = z_base + vane_rise * t;
                            let strip = make_box(blade_w, seg_arc * 1.06, thk);
                            let xf = Mat4::from_translation(Vec3::new(0.0, 0.0, z_seg))
                                * Mat4::from_rotation_z(ang)
                                * Mat4::from_translation(Vec3::new(r_mid, 0.0, 0.0))
                                * Mat4::from_rotation_x(helix_tilt);
                            local_mesh.append_transformed(&strip, xf);
                        }
                    }
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let solid_vol = match baffle_kind {
                InternalBaffleKind::ImpingementPlate => (*size_mm * *size_mm * *thickness_mm * 1.25) / 1e9,
                InternalBaffleKind::VortexBreaker => (2.0 * *size_mm * (*size_mm * 0.55) * *thickness_mm) / 1e9,
                InternalBaffleKind::DistributorPipe => {
                    let pipe_d = (*size_mm * 0.16).clamp(40.0, 150.0);
                    formulas::cylinder_solid_volume_m3(pipe_d, *thickness_mm, *size_mm)
                }
                InternalBaffleKind::CenterStandpipe => {
                    let stand_d = (parent_radius_mm * 0.325).clamp(160.0, 440.0);
                    let hood_d = (stand_d * (480.0 / 325.0)).clamp(240.0, parent_radius_mm * 0.9);
                    let hood_h = (*size_mm * 0.1833).clamp(160.0, 420.0);
                    formulas::cylinder_solid_volume_m3(stand_d - *thickness_mm, *thickness_mm, *size_mm)
                        + formulas::cylinder_solid_volume_m3(hood_d - *thickness_mm, *thickness_mm, hood_h)
                        + (PI * (hood_d * 0.5).powi(2) * *thickness_mm) / 1e9
                }
                InternalBaffleKind::HelicalGuideVane => {
                    let r_out = (parent_radius_mm - 25.0).max(200.0);
                    let r_in = (parent_radius_mm * 0.655).clamp(120.0, r_out - 120.0);
                    let pitch_mm = (*size_mm).clamp(600.0, 4000.0);
                    let li = (std::f64::consts::TAU * r_in).hypot(pitch_mm);
                    let lo = (std::f64::consts::TAU * r_out).hypot(pitch_mm);
                    let area_one_mm2 = 0.5 * (li + lo) * (r_out - r_in) * (120.0 / 360.0);
                    (3.0 * area_one_mm2 * *thickness_mm) / 1e9
                }
            };
            let weight = (solid_vol * rho).max(1.5);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: 0.0,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *size_mm,
            };
            *dry_weight += weight;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::BracketSupport {
            count,
            support_height_mm,
            base_width_mm,
            axial_offset_mm,
            start_angle_deg,
            has_repad,
        } => {
            let r = parent_radius_mm as f32;
            let n = (*count).clamp(2, 8);
            let h = (*support_height_mm as f32).clamp(200.0, 1800.0);
            let w = (*base_width_mm as f32).clamp(140.0, 480.0);
            let z_top = *axial_offset_mm as f32;
            let z_bot = z_top - h;
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let ang = (*start_angle_deg as f32 + (360.0 / n as f32) * i as f32).to_radians();
                let rot = Mat4::from_rotation_z(ang);
                let base = make_box(w * 1.15, w, 22.0);
                local_mesh.append_transformed(
                    &base,
                    rot * Mat4::from_translation(Vec3::new(r * 0.94, 0.0, z_bot + 11.0)),
                );
                let web = make_box(w * 0.95, 18.0, h);
                local_mesh.append_transformed(
                    &web,
                    rot * Mat4::from_translation(Vec3::new(r * 0.94, 0.0, z_bot + h * 0.5)),
                );
                for dy in [-w * 0.36, w * 0.36] {
                    let side_rib = make_box(w * 0.85, 14.0, h * 0.88);
                    local_mesh.append_transformed(
                        &side_rib,
                        rot * Mat4::from_translation(Vec3::new(r * 0.94, dy, z_bot + h * 0.44)),
                    );
                }
                if *has_repad {
                    let pad = make_box(16.0, w * 1.2, (h * 0.4).clamp(160.0, 320.0));
                    local_mesh.append_transformed(
                        &pad,
                        rot * Mat4::from_translation(Vec3::new(r * 0.96, 0.0, z_top - 40.0)),
                    );
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let one_vol = (f64::from(w) * f64::from(w) * 22.0 + f64::from(w) * f64::from(h) * 44.0) / 1e9;
            let solid_vol = f64::from(n) * one_vol;
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n) * (f64::from(w) * f64::from(h) * 4.2) / 1e6,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm - *support_height_mm * 0.5,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *support_height_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + Vec3::new(0.0, 0.0, -280.0),
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::SafetyReliefDevice {
            device_kind,
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            let r_in = (*dn_mm * 0.5).clamp(12.0, 120.0) as f32;
            let r_out = r_in + 6.0;
            let proj = (*projection_mm as f32).max(parent_radius_mm as f32 + 160.0);
            let start_r = (parent_radius_mm as f32 * 0.88).max(10.0);
            let mut local_mesh = make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj, 24, true);
            // 进口法兰盘（带螺栓通孔）
            let flg_ro = r_out + (r_out * 0.65).clamp(26.0, 65.0);
            let sv_n_bolts = if *dn_mm >= 100.0 { 8 } else { 4 };
            let sv_bcd = (r_out + flg_ro) * 0.52;
            let sv_hole_r = ((flg_ro - r_out) * 0.17).clamp(4.5, 11.0);
            let flg = make_perforated_flange_ring(
                r_in,
                flg_ro,
                proj - 22.0,
                proj,
                sv_bcd,
                sv_hole_r,
                sv_n_bolts,
                true,
            );
            local_mesh.append_transformed(&flg, Mat4::IDENTITY);
            // 阀体与弹簧罩 / 爆破片夹持器
            match device_kind {
                SafetyReliefKind::SafetyValve => {
                    let bonnet = make_solid_cylinder(r_out * 1.15, 220.0, 20);
                    local_mesh.append_transformed(&bonnet, Mat4::from_translation(Vec3::new(0.0, 0.0, proj)));
                    let outlet = make_solid_cylinder(r_out * 1.25, 130.0, 18);
                    let to_side = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
                    local_mesh.append_transformed(
                        &outlet,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 65.0)) * Mat4::from_quat(to_side),
                    );
                }
                SafetyReliefKind::RuptureDisc => {
                    let holder = make_solid_cylinder(flg_ro * 1.05, 68.0, 24);
                    local_mesh.append_transformed(&holder, Mat4::from_translation(Vec3::new(0.0, 0.0, proj)));
                }
                SafetyReliefKind::ValveAndDisc => {
                    let holder = make_solid_cylinder(flg_ro * 1.05, 68.0, 24);
                    local_mesh.append_transformed(&holder, Mat4::from_translation(Vec3::new(0.0, 0.0, proj)));
                    let bonnet = make_solid_cylinder(r_out * 1.15, 220.0, 20);
                    local_mesh.append_transformed(&bonnet, Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 68.0)));
                    let outlet = make_solid_cylinder(r_out * 1.25, 130.0, 18);
                    let to_side = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
                    local_mesh.append_transformed(
                        &outlet,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 130.0)) * Mat4::from_quat(to_side),
                    );
                }
            }
            let ang = (*angle_deg as f32).to_radians();
            let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
            let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
            let xform = parent_to_world
                * Mat4::from_translation(Vec3::new(0.0, 0.0, *axial_offset_mm as f32))
                * Mat4::from_quat(rot);
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, xform);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, proj + 260.0));
            let weight = match device_kind {
                SafetyReliefKind::SafetyValve => (14.0 + *dn_mm * 0.42).max(16.0),
                SafetyReliefKind::RuptureDisc => (6.0 + *dn_mm * 0.16).max(8.0),
                SafetyReliefKind::ValveAndDisc => (20.0 + *dn_mm * 0.56).max(24.0),
            };
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight / (if rho > 100.0 { rho } else { 7850.0 }),
                internal_volume_m3: 0.0,
                outer_area_m2: 0.22,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *dn_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            let explode_dir =
                xform.transform_vector3(Vec3::Z).normalize_or_zero() * 260.0 + parent_explode;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: explode_dir,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
        AttachmentKind::ExternalJacketOrCoil {
            jacket_kind,
            axial_start_mm,
            jacket_length_mm,
            gap_or_pipe_dn_mm,
            wall_thickness_mm,
            coil_pitch_mm,
        } => {
            let r_shell = parent_radius_mm as f32 + 12.0;
            let z0 = *axial_start_mm as f32;
            let j_len = (*jacket_length_mm as f32).max(200.0);
            let thk = (*wall_thickness_mm as f32).clamp(4.0, 30.0);
            let mut local_mesh = CadMesh::default();
            let solid_vol = match jacket_kind {
                JacketKind::OverallJacket | JacketKind::DimpleJacket => {
                    let gap = (*gap_or_pipe_dn_mm as f32).clamp(25.0, 180.0);
                    let ri = r_shell + gap;
                    let ro = ri + thk;
                    let shell = make_hollow_frustum(ri, ro, ri, ro, z0, z0 + j_len, 44, true);
                    local_mesh.append_transformed(&shell, Mat4::IDENTITY);
                    // 上下封闭环板
                    for z_end in [z0, z0 + j_len - thk] {
                        let cap = make_hollow_frustum(r_shell, ro, r_shell, ro, z_end, z_end + thk, 44, true);
                        local_mesh.append_transformed(&cap, Mat4::IDENTITY);
                    }
                    formulas::cylinder_solid_volume_m3(f64::from(ri * 2.0), *wall_thickness_mm, *jacket_length_mm)
                }
                JacketKind::HalfPipeCoil => {
                    let pipe_r = ((*gap_or_pipe_dn_mm * 0.5) as f32).clamp(25.0, 90.0);
                    let pitch = (*coil_pitch_mm as f32).max(pipe_r * 2.4);
                    let turns = ((j_len / pitch).floor() as usize).clamp(1, 36);
                    for t_idx in 0..turns {
                        let zc = z0 + (t_idx as f32 + 0.5) * pitch;
                        let ring = make_hollow_frustum(
                            r_shell,
                            r_shell + pipe_r,
                            r_shell,
                            r_shell + pipe_r,
                            zc - pipe_r * 0.7,
                            zc + pipe_r * 0.7,
                            36,
                            true,
                        );
                        local_mesh.append_transformed(&ring, Mat4::IDENTITY);
                    }
                    let coil_len_m = f64::from(turns as u32) * PI * (f64::from(r_shell + pipe_r * 0.5) * 2.0) / 1000.0;
                    let arc_sec_m2 = 0.5 * PI * (*gap_or_pipe_dn_mm / 1000.0) * (*wall_thickness_mm / 1000.0);
                    coil_len_m * arc_sec_m2
                }
            };
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let weight = (solid_vol * rho).max(15.0);
            let outer_area = PI * ((parent_radius_mm * 2.0 + 2.0 * *gap_or_pipe_dn_mm) / 1000.0) * (*jacket_length_mm / 1000.0);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: outer_area,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_start_mm + *jacket_length_mm * 0.5,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: PI * (parent_radius_mm * 2.0 + 2.0 * *gap_or_pipe_dn_mm),
            };
            *dry_weight += weight;
            *total_outer += outer_area;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::AgitatorAssembly {
            shaft_diameter_mm,
            shaft_length_mm,
            impeller_diameter_mm,
            impeller_stages,
            motor_power_kw,
            axial_mount_mm,
        } => {
            let shaft_r = ((*shaft_diameter_mm * 0.5) as f32).clamp(18.0, 90.0);
            let shaft_l = (*shaft_length_mm as f32).clamp(500.0, 8000.0);
            let imp_d = (*impeller_diameter_mm as f32).clamp(200.0, (parent_radius_mm as f32 * 1.7).max(300.0));
            let stages = (*impeller_stages).clamp(1, 4);
            let z_mount = *axial_mount_mm as f32;
            let mut local_mesh = CadMesh::default();
            // 搅拌轴（从安装法兰向下伸入釜内）
            let shaft = make_solid_cylinder(shaft_r, shaft_l + 320.0, 16);
            local_mesh.append_transformed(
                &shaft,
                Mat4::from_translation(Vec3::new(0.0, 0.0, z_mount - shaft_l)),
            );
            // 机架底座 + 减速电机外筒
            let stand = make_solid_cylinder(shaft_r * 3.8, 280.0, 18);
            local_mesh.append_transformed(&stand, Mat4::from_translation(Vec3::new(0.0, 0.0, z_mount)));
            let motor = make_solid_cylinder(shaft_r * 3.2, 420.0, 18);
            local_mesh.append_transformed(&motor, Mat4::from_translation(Vec3::new(0.0, 0.0, z_mount + 280.0)));
            // 多层四叶桨叶
            for s in 0..stages {
                let z_imp = z_mount - shaft_l + 240.0 + (s as f32) * (shaft_l * 0.55 / (stages as f32));
                let hub = make_solid_cylinder(shaft_r * 1.8, 95.0, 16);
                local_mesh.append_transformed(&hub, Mat4::from_translation(Vec3::new(0.0, 0.0, z_imp - 47.5)));
                for b in 0..4 {
                    let ang = (b as f32) * std::f32::consts::FRAC_PI_2;
                    let blade = make_box(imp_d * 0.45, 16.0, (imp_d * 0.16).clamp(60.0, 180.0));
                    local_mesh.append_transformed(
                        &blade,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, z_imp))
                            * Mat4::from_rotation_z(ang)
                            * Mat4::from_translation(Vec3::new(imp_d * 0.25, 0.0, 0.0)),
                    );
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let shaft_wt = PI * (*shaft_diameter_mm / 2000.0).powi(2) * (*shaft_length_mm / 1000.0) * rho;
            let motor_wt = (45.0 + *motor_power_kw * 14.0).max(55.0);
            let imp_wt = f64::from(stages) * (*impeller_diameter_mm / 1000.0) * 26.0;
            let weight = shaft_wt + motor_wt + imp_wt;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight / (if rho > 100.0 { rho } else { 7850.0 }),
                internal_volume_m3: 0.0,
                outer_area_m2: 0.85,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_mount_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *shaft_length_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + Vec3::new(0.0, 0.0, 480.0),
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::BreatherAndArrestor {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            has_flame_arrestor,
        } => {
            let r_in = (*dn_mm * 0.5).clamp(25.0, 180.0) as f32;
            let r_out = r_in + 6.0;
            let proj = (*projection_mm as f32).max(parent_radius_mm as f32 + 160.0);
            let start_r = (parent_radius_mm as f32 * 0.88).max(10.0);
            let mut local_mesh = make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj, 24, true);
            let mut top_z = proj;
            if *has_flame_arrestor {
                // 阻火器波纹芯壳体
                let arr = make_solid_cylinder(r_out * 1.85, 130.0, 24);
                local_mesh.append_transformed(&arr, Mat4::from_translation(Vec3::new(0.0, 0.0, top_z)));
                top_z += 130.0;
            }
            // 呼吸阀防雨帽罩
            let hood = make_solid_cylinder(r_out * 2.15, 110.0, 24);
            local_mesh.append_transformed(&hood, Mat4::from_translation(Vec3::new(0.0, 0.0, top_z)));
            let ang = (*angle_deg as f32).to_radians();
            let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
            let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
            let xform = parent_to_world
                * Mat4::from_translation(Vec3::new(0.0, 0.0, *axial_offset_mm as f32))
                * Mat4::from_quat(rot);
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, xform);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, top_z + 160.0));
            let weight = (12.0 + *dn_mm * 0.16) * if *has_flame_arrestor { 1.65 } else { 1.0 };
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight / (if rho > 100.0 { rho } else { 7850.0 }),
                internal_volume_m3: 0.0,
                outer_area_m2: 0.35,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *dn_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
        AttachmentKind::CathodicAnode {
            count,
            anode_length_mm,
            unit_weight_kg,
            axial_start_mm,
            axial_spacing_mm,
        } => {
            let r_in = (parent_radius_mm as f32 - 55.0).max(80.0);
            let n = (*count).clamp(1, 32);
            let len = (*anode_length_mm as f32).clamp(150.0, 1200.0);
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let ang = (i as f32 / n as f32) * TAU;
                let z = *axial_start_mm as f32 + (i as f32) * (*axial_spacing_mm as f32);
                let block = make_box(45.0, 95.0, len);
                let xf = Mat4::from_translation(Vec3::new(0.0, 0.0, z))
                    * Mat4::from_rotation_z(ang)
                    * Mat4::from_translation(Vec3::new(r_in, 0.0, 0.0));
                local_mesh.append_transformed(&block, xf);
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let weight = f64::from(n) * (*unit_weight_kg).max(2.0);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight / rho.max(2700.0),
                internal_volume_m3: 0.0,
                outer_area_m2: 0.0,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_start_mm + 0.5 * f64::from(n.saturating_sub(1)) * *axial_spacing_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *anode_length_mm,
            };
            *dry_weight += weight;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::DrainAndVentSet {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            has_siphon_or_elbow,
            ..
        } => {
            let r_in = (*dn_mm * 0.5).clamp(10.0, 260.0) as f32;
            let wall_mm = if *dn_mm >= 150.0 { 8.0 } else { 5.0 };
            let r_out = r_in + wall_mm as f32;
            let flg_ro = r_out + (r_out * 0.55).clamp(24.0, 75.0);
            let is_bottom_head = matches!(
                parent.kind,
                MainComponentKind::EllipticalHead { flipped: true, .. }
                    | MainComponentKind::SphericalDishedHead { flipped: true, .. }
            );

            let (world_mesh, tip_world, pipe_len) = if is_bottom_head && *has_siphon_or_elbow {
                // 塔器下封头底排净 90° 弯管穿裙座引出（含 SH/T 3096 裙座加强套管与出口法兰）
                let drop_h = if *axial_offset_mm > 80.0 {
                    (*axial_offset_mm as f32).clamp(180.0, 950.0)
                } else {
                    380.0
                };
                let horiz_len = (*projection_mm as f32).max(parent_radius_mm as f32 + 220.0);
                let ang = (*angle_deg as f32).to_radians();
                let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
                let to_radial = Quat::from_rotation_arc(Vec3::Z, radial_dir);

                let mut local_mesh = CadMesh::default();
                // 1) 从下封头底部中心 (0,0,0) 向下垂直引出
                let v_pipe = make_hollow_frustum(r_in, r_out, r_in, r_out, -drop_h, 25.0, 24, true);
                local_mesh.append_transformed(&v_pipe, Mat4::IDENTITY);
                // 2) 底部 90° 弯头转角球壳过渡
                let elbow_knee = make_uv_sphere(r_out * 1.12, Vec3::new(0.0, 0.0, -drop_h), 16, 12);
                local_mesh.append_transformed(&elbow_knee, Mat4::IDENTITY);
                // 3) 水平穿裙座引出管
                let h_pipe = make_hollow_frustum(r_in, r_out, r_in, r_out, 0.0, horiz_len, 24, true);
                local_mesh.append_transformed(
                    &h_pipe,
                    Mat4::from_translation(Vec3::new(0.0, 0.0, -drop_h)) * Mat4::from_quat(to_radial),
                );
                // 4) SH/T 3096 穿裙座加强套管（位于裙座半径 r = parent_radius_mm 处）
                let sleeve_r_in = r_out + 12.0;
                let sleeve_r_out = sleeve_r_in + 12.0;
                let r_skirt = parent_radius_mm as f32;
                let sleeve = make_hollow_frustum(
                    sleeve_r_in,
                    sleeve_r_out,
                    sleeve_r_in,
                    sleeve_r_out,
                    (r_skirt - 70.0).max(0.0),
                    r_skirt + 70.0,
                    24,
                    true,
                );
                local_mesh.append_transformed(
                    &sleeve,
                    Mat4::from_translation(Vec3::new(0.0, 0.0, -drop_h)) * Mat4::from_quat(to_radial),
                );
                // 5) 水平出口端法兰盘（带螺栓通孔）
                let dv_n_bolts = if *dn_mm >= 150.0 { 8 } else { 4 };
                let dv_bcd = (r_out + flg_ro) * 0.52;
                let dv_hole_r = ((flg_ro - r_out) * 0.17).clamp(4.0, 11.0);
                let flg = make_perforated_flange_ring(
                    r_in,
                    flg_ro,
                    horiz_len - 24.0,
                    horiz_len,
                    dv_bcd,
                    dv_hole_r,
                    dv_n_bolts,
                    true,
                );
                local_mesh.append_transformed(
                    &flg,
                    Mat4::from_translation(Vec3::new(0.0, 0.0, -drop_h)) * Mat4::from_quat(to_radial),
                );

                let mut wm = CadMesh::default();
                wm.append_transformed(&local_mesh, parent_to_world);
                let tip_local = Vec3::new(0.0, 0.0, -drop_h) + radial_dir * (horiz_len + 90.0);
                let tip = parent_to_world.transform_point3(tip_local);
                (wm, tip, f64::from(drop_h) + f64::from(horiz_len))
            } else {
                let proj = (*projection_mm as f32).max(parent_radius_mm as f32 + 120.0);
                let start_r = (parent_radius_mm as f32 * 0.86).max(10.0);
                let mut local_mesh = make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, proj, 22, true);
                let dv_n_bolts = if *dn_mm >= 150.0 { 8 } else { 4 };
                let dv_bcd = (r_out + flg_ro) * 0.52;
                let dv_hole_r = ((flg_ro - r_out) * 0.17).clamp(4.0, 11.0);
                if *has_siphon_or_elbow {
                    let elbow = make_solid_cylinder(r_out, 160.0, 18);
                    let to_side = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
                    local_mesh.append_transformed(
                        &elbow,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj)) * Mat4::from_quat(to_side),
                    );
                    let flg = make_perforated_flange_ring(
                        r_in,
                        flg_ro,
                        0.0,
                        20.0,
                        dv_bcd,
                        dv_hole_r,
                        dv_n_bolts,
                        true,
                    );
                    local_mesh.append_transformed(
                        &flg,
                        Mat4::from_translation(Vec3::new(160.0, 0.0, proj)) * Mat4::from_quat(to_side),
                    );
                } else {
                    let flg = make_perforated_flange_ring(
                        r_in,
                        flg_ro,
                        proj - 20.0,
                        proj,
                        dv_bcd,
                        dv_hole_r,
                        dv_n_bolts,
                        true,
                    );
                    local_mesh.append_transformed(&flg, Mat4::IDENTITY);
                }
                let ang = (*angle_deg as f32).to_radians();
                let radial_dir = Vec3::new(ang.cos(), ang.sin(), 0.0);
                let rot = Quat::from_rotation_arc(Vec3::Z, radial_dir);
                let xform = parent_to_world
                    * Mat4::from_translation(Vec3::new(0.0, 0.0, *axial_offset_mm as f32))
                    * Mat4::from_quat(rot);
                let mut wm = CadMesh::default();
                wm.append_transformed(&local_mesh, xform);
                let tip = xform.transform_point3(Vec3::new(0.0, 0.0, proj + 80.0));
                let len = (f64::from(proj) - parent_radius_mm).max(120.0)
                    + if *has_siphon_or_elbow { 180.0 } else { 0.0 };
                (wm, tip, len)
            };
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let solid_vol = formulas::cylinder_solid_volume_m3(*dn_mm, wall_mm, pipe_len) + 0.0012;
            let weight = (solid_vol * rho).max(3.5);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: formulas::cylinder_internal_volume_m3(*dn_mm, pipe_len),
                outer_area_m2: PI * ((*dn_mm + 2.0 * wall_mm) / 1000.0) * (pipe_len / 1000.0),
                inner_area_m2: PI * (*dn_mm / 1000.0) * (pipe_len / 1000.0),
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: PI * (*dn_mm + wall_mm),
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh,
                aabb,
                props,
                nozzle_label: Some((tip_world, att.name.clone())),
            });
        }
        _ => {}
    }
}
