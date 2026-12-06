//! 工艺与辅助附属件几何生成（支腿、吊耳、视镜、塔内件、铭牌接地、液位计、手孔、保温圈、螺旋破风板；其余委托至 `process_ext`）

use crate::main_parts::{shell_local_inner_radius_mm, shell_wall_thickness_mm};
use crate::mesh_builders::{
    make_box, make_hollow_frustum, make_perforated_blind_flange, make_perforated_flange_ring,
    make_solid_cylinder,
};
use crate::{EvaluatedScene, RenderPart};
use glam::{Mat4, Quat, Vec3};
use pv_geom::{CadMesh, PhysicalProps, formulas};
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, LegType, LiftingLugKind, MainComponent,
    MainComponentKind, PvDocument, SightGlassKind, TowerInternalKind,
};
use pv_standards::CARBON_STEEL_DENSITY_KG_M3;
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
            let att_extra = doc.get_attachment_extra(att.id);
            let n = (*count).clamp(2, 8);
            let local_mesh = super::supports_std::build_support_leg_mesh(
                parent,
                parent_radius_mm,
                att,
                &att_extra,
            );
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let unit_area_m2 = match leg_type {
                LegType::TypeA => PI * (*section_size_mm / 1000.0) * 0.008,
                LegType::TypeB => PI * (*section_size_mm / 1000.0) * 0.008,
                LegType::TypeC => (*section_size_mm / 1000.0) * 0.022,
            };
            let solid_vol = f64::from(n) * (unit_area_m2 * (*leg_height_mm / 1000.0) + 0.0018);
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n)
                    * (PI * (*section_size_mm / 1000.0) * (*leg_height_mm / 1000.0)),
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
                mesh: world_mesh.into(),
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
            ..
        } => {
            let att_extra = doc.get_attachment_extra(att.id);
            let r_in = shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm)
                as f32;
            let r_out = r_in + shell_wall_thickness_mm(&parent.kind) as f32;
            let n = (*count).clamp(1, 4);
            let proj = (*projection_mm as f32).clamp(100.0, 600.0);
            let thk = (16.0 + (*rated_load_ton as f32) * 0.8).clamp(16.0, 48.0);
            let z_pos = *axial_offset_mm as f32;
            let (mut local_mesh, sp_unit_wt) = if matches!(lug_kind, LiftingLugKind::PlateSide) {
                super::supports_std::build_sp_lifting_lug_geometry(
                    parent,
                    parent_radius_mm,
                    att,
                    rho,
                    &att_extra,
                )
            } else {
                (CadMesh::default(), 0.0)
            };
            if !matches!(lug_kind, LiftingLugKind::PlateSide) {
                for i in 0..n {
                    let ang =
                        (*start_angle_deg as f32 + (360.0 / n as f32) * i as f32).to_radians();
                    let rot = Mat4::from_rotation_z(ang);
                    match lug_kind {
                        LiftingLugKind::PlateSide => {}
                        LiftingLugKind::TrunnionShaft => {
                            let pad = make_box(20.0, proj * 1.1, proj * 1.1);
                            local_mesh.append_transformed(
                                &pad,
                                rot * Mat4::from_translation(Vec3::new(r_out + 10.0, 0.0, z_pos)),
                            );
                            let shaft_r =
                                (35.0 + (*rated_load_ton as f32) * 1.8).clamp(38.0, 120.0);
                            let shaft = make_solid_cylinder(shaft_r, proj, 18);
                            let to_radial = Quat::from_rotation_arc(Vec3::Z, Vec3::X);
                            local_mesh.append_transformed(
                                &shaft,
                                rot * Mat4::from_translation(Vec3::new(r_out, 0.0, z_pos))
                                    * Mat4::from_quat(to_radial),
                            );
                            let keeper = make_solid_cylinder(shaft_r * 1.32, 18.0, 18);
                            local_mesh.append_transformed(
                                &keeper,
                                rot * Mat4::from_translation(Vec3::new(r_out + proj, 0.0, z_pos))
                                    * Mat4::from_quat(to_radial),
                            );
                        }
                        LiftingLugKind::TopPlate => {
                            let ear = make_box(proj * 0.9, thk, proj * 1.25);
                            local_mesh.append_transformed(
                                &ear,
                                rot * Mat4::from_translation(Vec3::new(
                                    r_in * 0.55,
                                    0.0,
                                    z_pos + proj * 0.6,
                                )),
                            );
                        }
                        LiftingLugKind::TailLug => {
                            // 裙座底部重型翻转尾吊耳（垫板 + 双耳板 + 销轴套筒，紧贴真实外半径 r_out）
                            let pad = make_box(22.0, proj * 1.35, proj * 1.55);
                            local_mesh.append_transformed(
                                &pad,
                                rot * Mat4::from_translation(Vec3::new(r_out + 11.0, 0.0, z_pos)),
                            );
                            for dy in [-thk * 1.35, thk * 1.35] {
                                let cheek = make_box(proj, thk * 0.9, proj * 1.15);
                                local_mesh.append_transformed(
                                    &cheek,
                                    rot * Mat4::from_translation(Vec3::new(
                                        r_out + 22.0 + proj * 0.5,
                                        dy,
                                        z_pos,
                                    )),
                                );
                            }
                            let pin = make_solid_cylinder(thk * 1.05, thk * 4.2, 16);
                            let to_tangential = Quat::from_rotation_arc(Vec3::Z, Vec3::Y);
                            local_mesh.append_transformed(
                                &pin,
                                rot * Mat4::from_translation(Vec3::new(
                                    r_out + 22.0 + proj * 0.72,
                                    -thk * 2.1,
                                    z_pos,
                                )) * Mat4::from_quat(to_tangential),
                            );
                        }
                    }
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let (solid_vol, weight) = if sp_unit_wt > 0.1 {
                let wt = f64::from(n) * sp_unit_wt;
                (wt / rho.max(1000.0), wt)
            } else {
                let one_vol = (f64::from(proj) * f64::from(proj) * f64::from(thk) * 1.45) / 1e9;
                let sv = f64::from(n) * one_vol;
                (sv, sv * rho)
            };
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
                mesh: world_mesh.into(),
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
            let local_r =
                shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm);
            let r_in = (*dn_mm * 0.5).max(25.0) as f32;
            let r_out = r_in + 10.0;
            let proj = (*projection_mm as f32).max(local_r as f32 + 95.0);
            let start_r = (local_r as f32 * 0.88).max(10.0);
            let mut local_mesh = CadMesh::default();
            match glass_kind {
                SightGlassKind::Circular => {
                    let neck = make_hollow_frustum(
                        r_in,
                        r_out,
                        r_in,
                        r_out,
                        start_r,
                        proj - 24.0,
                        28,
                        true,
                    );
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
                    local_mesh.append_transformed(
                        &lens,
                        Mat4::from_translation(Vec3::new(0.0, 0.0, proj - 16.0)),
                    );
                }
                SightGlassKind::Oblong => {
                    let slot_l = (*slot_length_mm as f32).clamp(160.0, 800.0);
                    let oblong = super::supports_std::build_oblong_sight_glass_mesh(
                        r_out, slot_l, start_r, proj,
                    );
                    local_mesh.append_transformed(&oblong, Mat4::IDENTITY);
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
                mesh: world_mesh.into(),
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
            support_ring_width_mm,
            support_ring_thickness_mm,
            downcomer_thickness_mm,
            packing_bulk_density_kg_m3,
            ..
        } => {
            let r = ((*diameter_mm * 0.5) as f32)
                .clamp(150.0, (parent_radius_mm as f32 - 8.0).max(160.0));
            let layers = (*layer_count).clamp(1, 60);
            let spacing = (*tray_spacing_mm as f32).max(120.0);
            let thk = match internal_kind {
                TowerInternalKind::SieveTray => (*layer_thickness_mm as f32).clamp(10.0, 60.0),
                TowerInternalKind::StructuredPacking => {
                    (*layer_thickness_mm as f32).clamp(150.0, spacing)
                }
                TowerInternalKind::MeshDemister => (*layer_thickness_mm as f32).clamp(100.0, 300.0),
            };
            // P2-①：支撑圈宽 W/厚 T 与降液板厚 G 驱动塔内件细部几何
            let ring_w = (*support_ring_width_mm as f32).clamp(0.0, 120.0);
            let ring_t = (*support_ring_thickness_mm as f32).clamp(0.0, 30.0);
            let dc_thk = if *downcomer_thickness_mm > 0.5 {
                *downcomer_thickness_mm as f32
            } else {
                24.0
            };
            let mut local_mesh = CadMesh::default();
            for i in 0..layers {
                let z = *axial_start_mm as f32 + (i as f32) * spacing;
                let disc = make_solid_cylinder(r, thk, 32);
                local_mesh
                    .append_transformed(&disc, Mat4::from_translation(Vec3::new(0.0, 0.0, z)));
                if *internal_kind == TowerInternalKind::SieveTray {
                    let side = if i % 2 == 0 { 1.0_f32 } else { -1.0_f32 };
                    let weir = make_box(dc_thk, r * 1.45, spacing * 0.72);
                    local_mesh.append_transformed(
                        &weir,
                        Mat4::from_translation(Vec3::new(side * r * 0.65, 0.0, z - spacing * 0.36)),
                    );
                }
                // 每层塔盘/单层填料栅板下方绘支撑圈（环形圈带，宽 W 厚 T，贴塔壁内伸）
                if ring_w > 1.0 && ring_t > 0.5 && (i > 0 || layers == 1) {
                    let ring_z = z - thk - ring_t;
                    let ri_ring = (r - ring_w).max(20.0);
                    let ring = make_hollow_frustum(
                        ri_ring,
                        r,
                        ri_ring,
                        r,
                        ring_z,
                        ring_z + ring_t,
                        40,
                        true,
                    );
                    local_mesh.append_transformed(&ring, Mat4::IDENTITY);
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let area_m2 = PI * (*diameter_mm / 2000.0).powi(2);
            // P2-①：填料堆积密度（用户填报）优先于内置估算值；支撑圈按环形实体体积计重
            let packing_density = if *packing_bulk_density_kg_m3 > 50.0 {
                *packing_bulk_density_kg_m3
            } else {
                260.0
            };
            let ring_ring_vol_m3 = if ring_w > 1.0 && ring_t > 0.5 {
                PI * ((r as f64 / 1000.0).powi(2) - ((r - ring_w) as f64 / 1000.0).powi(2))
                    * (ring_t as f64 / 1000.0)
                    * f64::from(layers.saturating_sub(1))
            } else {
                0.0
            };
            let steel_rho = if rho > 100.0 {
                rho
            } else {
                CARBON_STEEL_DENSITY_KG_M3
            };
            let weight = match internal_kind {
                TowerInternalKind::SieveTray => {
                    f64::from(layers) * area_m2 * 48.0 + ring_ring_vol_m3 * steel_rho
                }
                TowerInternalKind::StructuredPacking => {
                    f64::from(layers) * area_m2 * (*layer_thickness_mm / 1000.0) * packing_density
                        + ring_ring_vol_m3 * steel_rho
                }
                TowerInternalKind::MeshDemister => {
                    f64::from(layers) * area_m2 * (*layer_thickness_mm / 1000.0) * 160.0
                }
            };
            let solid_vol = weight
                / (if rho > 100.0 {
                    rho
                } else {
                    CARBON_STEEL_DENSITY_KG_M3
                });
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
                mesh: world_mesh.into(),
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::NameplateBracket {
            axial_offset_mm,
            angle_deg,
            insulation_thickness_mm,
            plate_width_mm,
            plate_height_mm,
            standoff_mm,
            ..
        } => {
            let r = shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm)
                as f32
                + shell_wall_thickness_mm(&parent.kind) as f32;
            // 外伸显式值 > 0 时直接采用，否则按保温厚度 + 40 焊脚余量自动推导（与模型层同源）
            let standoff = if *standoff_mm > 0.0 {
                *standoff_mm as f32
            } else {
                pv_model::nameplate_standoff_from_insulation(*insulation_thickness_mm) as f32
            };
            let local_mesh = super::nameplate_ground::build_nameplate_bracket_mesh(
                r,
                standoff,
                *plate_width_mm,
                *plate_height_mm,
                *angle_deg,
                *axial_offset_mm,
            );
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let weight = 2.4_f64;
            let solid_vol = weight
                / (if rho > 100.0 {
                    rho
                } else {
                    CARBON_STEEL_DENSITY_KG_M3
                });
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: (*plate_width_mm * *plate_height_mm
                    + 2.0 * standoff as f64 * (*plate_width_mm + *plate_height_mm))
                    / 1.0e6,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *plate_width_mm + 2.0 * standoff as f64,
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
                mesh: world_mesh.into(),
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::GroundLug {
            axial_offset_mm,
            angle_deg,
            count,
            effective_length_mm,
            plate_width_mm,
            plate_thickness_mm,
            bolt_spec,
            insulation_thickness_mm,
            ..
        } => {
            let r = shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm)
                as f32
                + shell_wall_thickness_mm(&parent.kind) as f32;
            // 接地螺栓规格强制下限 ≥M10（SH/T 3097-2017），低于下限按 M10 生成并保留用户原值
            let bolt_tag = if bolt_spec.trim().is_empty() {
                pv_model::GROUND_LUG_BOLT_SPEC.to_string()
            } else {
                bolt_spec.clone()
            };
            let local_mesh = super::nameplate_ground::build_ground_lug_mesh(
                r,
                *effective_length_mm,
                *plate_width_mm,
                *plate_thickness_mm,
                *angle_deg,
                *axial_offset_mm,
                usize::try_from((*count).max(1)).unwrap_or(1),
            );
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            // 单板参考重 0.85 kg（保温型）/ 0.45 kg（无保温），与拆分前组合口径严格守恒
            let unit_lug_wt = if *insulation_thickness_mm > 1.0 {
                0.85
            } else {
                0.45
            };
            let weight = unit_lug_wt * f64::from((*count).max(1));
            let solid_vol = weight
                / (if rho > 100.0 {
                    rho
                } else {
                    CARBON_STEEL_DENSITY_KG_M3
                });
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: (2.0
                    * *effective_length_mm
                    * (*plate_width_mm + *plate_thickness_mm))
                    / 1.0e6,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *effective_length_mm,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += world_mesh.indices.len() / 3;
            let spec = format!(
                "{} [{bolt_tag} 双孔φ{:.0}]",
                att.kind.spec_description(),
                pv_model::GROUND_LUG_BOLT_HOLE_DIA_MM
            );
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec,
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh.into(),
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
            let att_extra = doc.get_attachment_extra(att.id);
            let r = shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm)
                as f32
                + shell_wall_thickness_mm(&parent.kind) as f32;
            let mut max_dia_mm = parent_radius_mm * 2.0;
            let mut est_vol_m3 = 0.0_f64;
            for mc in &ap.main_chain {
                max_dia_mm = max_dia_mm.max(mc.kind.end_diameter_mm());
                match &mc.kind {
                    MainComponentKind::Cylinder {
                        inner_diameter_mm,
                        length_mm,
                        ..
                    } => {
                        let r_m = *inner_diameter_mm / 2000.0;
                        est_vol_m3 += PI * r_m * r_m * (*length_mm / 1000.0);
                    }
                    MainComponentKind::Cone {
                        d1_mm,
                        d2_mm,
                        length_mm,
                        ..
                    } => {
                        let r_m = (*d1_mm + *d2_mm) / 4000.0;
                        est_vol_m3 += PI * r_m * r_m * (*length_mm / 1000.0);
                    }
                    MainComponentKind::SphereShell {
                        inner_diameter_mm, ..
                    } => {
                        let r_m = *inner_diameter_mm / 2000.0;
                        est_vol_m3 += (4.0 / 3.0) * PI * r_m.powi(3);
                    }
                    _ => {}
                }
            }
            let is_large_vessel = max_dia_mm >= 2500.0 || est_vol_m3 >= 50.0;
            let insul_t = (*insulation_thickness_mm as f32).clamp(0.0, 200.0);
            let lug_eff_len = if is_large_vessel { 110.0_f32 } else { 60.0_f32 };
            let lug_len = insul_t + lug_eff_len;
            let lug_count = if !*has_ground_lug {
                0usize
            } else if att_extra.ground_lug_count > 0 {
                att_extra.ground_lug_count as usize
            } else if is_large_vessel {
                let perim_count = ((PI * max_dia_mm) / 30_000.0).ceil() as usize;
                perim_count.max(2)
            } else {
                1usize
            };
            let local_mesh = super::nameplate_ground::legacy_nameplate_and_ground_mesh(
                r,
                *axial_offset_mm,
                *angle_deg,
                *insulation_thickness_mm,
                *has_ground_lug,
                lug_count,
                lug_len,
                att_extra.ground_independent_z_mm,
                att_extra.insulation_gap_mm,
            );
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let unit_lug_wt = if is_large_vessel { 0.85 } else { 0.45 };
            let weight = 2.4 + (lug_count as f64) * unit_lug_wt;
            let solid_vol = weight
                / (if rho > 100.0 {
                    rho
                } else {
                    CARBON_STEEL_DENSITY_KG_M3
                });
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
            let spec_str = if *has_ground_lug {
                format!(
                    "{} [SH/T 3097-2017 {}处 {:.0}×50×δ10+M10×35]",
                    att.kind.spec_description(),
                    lug_count,
                    lug_len
                )
            } else {
                att.kind.spec_description()
            };
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: spec_str,
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh.into(),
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
            has_drain_valve,
            has_heat_tracing,
            has_remote_transmitter,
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
                    rot * Mat4::from_translation(Vec3::new(r * 0.88, 0.0, z))
                        * Mat4::from_quat(to_radial),
                );
                let flg = make_solid_cylinder(pipe_r * 2.1, 22.0, 16);
                local_mesh.append_transformed(
                    &flg,
                    rot * Mat4::from_translation(Vec3::new(proj - 55.0, 0.0, z))
                        * Mat4::from_quat(to_radial),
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
            // P2：排污阀 / 蒸汽伴热 / 远传变送器三维特征接入
            if *has_drain_valve {
                let drain_stub = make_solid_cylinder((pipe_r * 0.72).max(8.0), 95.0, 12);
                local_mesh.append_transformed(
                    &drain_stub,
                    rot * Mat4::from_translation(Vec3::new(proj, 0.0, z0 - 185.0)),
                );
                let valve_body = make_box(42.0, 42.0, 46.0);
                local_mesh.append_transformed(
                    &valve_body,
                    rot * Mat4::from_translation(Vec3::new(proj, 0.0, z0 - 155.0)),
                );
            }
            if *has_heat_tracing {
                let trace_pipe = make_solid_cylinder(8.0, span + 140.0, 10);
                local_mesh.append_transformed(
                    &trace_pipe,
                    rot * Mat4::from_translation(Vec3::new(proj - 34.0, 26.0, z0 - 70.0)),
                );
            }
            if *has_remote_transmitter {
                let head = make_solid_cylinder(36.0, 68.0, 14);
                local_mesh.append_transformed(
                    &head,
                    rot * Mat4::from_translation(Vec3::new(proj + 52.0, 32.0, z1 - 30.0))
                        * Mat4::from_quat(to_radial),
                );
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let tip_world = parent_to_world.transform_point3(
                (rot * Vec3::new(proj + 85.0, 0.0, z0 + span * 0.5).extend(1.0)).truncate(),
            );
            let extra_wt = if *has_drain_valve { 2.5 } else { 0.0 }
                + if *has_heat_tracing {
                    4.0 * (*center_distance_mm / 1000.0).max(0.5)
                } else {
                    0.0
                }
                + if *has_remote_transmitter { 3.2 } else { 0.0 };
            let weight = (12.0
                + (*center_distance_mm / 1000.0) * if *is_magnetic { 11.5 } else { 18.0 }
                + extra_wt)
                .max(14.0);
            let solid_vol = weight
                / (if rho > 100.0 {
                    rho
                } else {
                    CARBON_STEEL_DENSITY_KG_M3
                });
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
                mesh: world_mesh.into(),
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
            pn_mpa,
            is_quick_open,
        } => {
            let local_r =
                shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm);
            let hh_row = pv_standards::find_handhole_table_row(*dn_mm, *pn_mpa, *is_quick_open);
            let std_hh = hh_row.map(|row| &row.assembly);
            let r_out = std_hh.map_or((*dn_mm * 0.5).clamp(50.0, 250.0) as f32 + 8.0, |m| {
                m.neck_od_mm as f32 * 0.5
            });
            let wall = std_hh.map_or(8.0, |m| m.neck_thk_mm);
            let r_in = r_out - wall as f32;
            let proj = (*projection_mm as f32).max(local_r as f32 + 120.0);
            let start_r = (local_r as f32 * 0.86).max(10.0);
            let flg_ro = std_hh
                .map(|m| m.flange_od_mm as f32 * 0.5)
                .unwrap_or_else(|| r_out + (r_out * 0.45).clamp(36.0, 80.0));
            let cover_ro = hh_row.map_or(flg_ro, |row| row.cover_od_mm as f32 * 0.5);
            let flg_thk = std_hh.map(|m| m.flange_thk_mm as f32).unwrap_or(18.0);
            let cover_thk = std_hh.map(|m| m.cover_thk_mm as f32).unwrap_or(20.0);
            let (mut hh_bcd, mut hh_hole_r, mut hh_n_bolts) = std_hh.map_or_else(
                || {
                    (
                        (r_out + flg_ro) * 0.52,
                        ((flg_ro - r_out) * 0.16).clamp(5.0, 13.0),
                        if *dn_mm >= 200.0 { 12 } else { 8 },
                    )
                },
                |m| {
                    (
                        m.bolt_circle_mm as f32 * 0.5,
                        m.bolt_hole_dia_mm as f32 * 0.5,
                        m.bolt_count,
                    )
                },
            );
            if hh_hole_r <= 0.0 || hh_bcd + hh_hole_r >= flg_ro {
                hh_bcd = 0.0;
                hh_hole_r = 0.0;
                hh_n_bolts = 0;
            }
            let flg_z0 = (proj - flg_thk).max(start_r + 20.0);
            let mut local_mesh =
                make_hollow_frustum(r_in, r_out, r_in, r_out, start_r, flg_z0, 28, true);
            if flg_thk > 0.0 {
                let flange = make_perforated_flange_ring(
                    r_in, flg_ro, flg_z0, proj, hh_bcd, hh_hole_r, hh_n_bolts, true,
                );
                local_mesh.append_transformed(&flange, Mat4::IDENTITY);
            }
            let cover = make_perforated_blind_flange(
                cover_ro,
                proj + 3.0,
                proj + 3.0 + cover_thk,
                hh_bcd,
                hh_hole_r,
                hh_n_bolts,
                true,
            );
            local_mesh.append_transformed(&cover, Mat4::IDENTITY);
            if *is_quick_open {
                let hinge = make_box(cover_ro * 0.7, 26.0, 36.0);
                local_mesh.append_transformed(
                    &hinge,
                    Mat4::from_translation(Vec3::new(cover_ro * 0.95, 0.0, proj + 3.0 + cover_thk)),
                );
                let handle = make_box(24.0, cover_ro * 0.75, 42.0);
                local_mesh.append_transformed(
                    &handle,
                    Mat4::from_translation(Vec3::new(0.0, 0.0, proj + 13.0 + cover_thk)),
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
            let tip_world = xform.transform_point3(Vec3::new(0.0, 0.0, proj + cover_thk + 65.0));
            let pipe_len = (f64::from(proj) - local_r).max(120.0);
            let pipe_vol =
                formulas::cylinder_solid_volume_m3(f64::from(r_in) * 2.0, wall, pipe_len);
            let cover_vol = PI / 1e9
                * (f64::from(cover_ro).powi(2) * f64::from(cover_thk)
                    + (f64::from(flg_ro).powi(2) - f64::from(r_in).powi(2)).max(0.0)
                        * f64::from(flg_thk));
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
                mesh: world_mesh.into(),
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
            let att_extra = doc.get_attachment_extra(att.id);
            let shell_thk = shell_wall_thickness_mm(&parent.kind) as f32;
            let width = (*ring_width_mm as f32).clamp(30.0, 200.0);
            let thk = (*ring_thickness_mm as f32).clamp(4.0, 20.0);
            let n = (*ring_count).clamp(1, 32);
            let mut avoid_zones: Vec<(f32, f32, f32, f32)> = Vec::new();
            for sib in &parent.attachments {
                if let AttachmentKind::LiftingLug {
                    lug_kind: LiftingLugKind::PlateSide,
                    count,
                    axial_offset_mm,
                    start_angle_deg,
                    ..
                } = sib.kind
                {
                    let sib_extra = doc.get_attachment_extra(sib.id);
                    let z_tan = if sib_extra.mount_at_head_tangent
                        && let MainComponentKind::Cylinder { length_mm, .. } = parent.kind
                    {
                        length_mm as f32
                    } else {
                        axial_offset_mm as f32
                    };
                    let ring_ri = shell_local_inner_radius_mm(
                        &parent.kind,
                        *axial_start_mm,
                        parent_radius_mm,
                    ) as f32
                        + shell_thk;
                    let half_ang = (135.0 / ring_ri.max(120.0)).clamp(0.08, 0.35);
                    for j in 0..count.clamp(1, 4) {
                        let a = ((start_angle_deg as f32)
                            + (360.0 / count.max(1) as f32) * j as f32)
                            .to_radians()
                            .rem_euclid(TAU);
                        avoid_zones.push((z_tan - 260.0, z_tan + 60.0, a, half_ang));
                    }
                }
            }
            let mut local_mesh = CadMesh::default();
            let mut solid_vol = 0.0;
            let mut outer_area = 0.0;
            for ring_idx in 0..n {
                let ring_z = *axial_start_mm + f64::from(ring_idx) * *ring_spacing_mm;
                let ri = shell_local_inner_radius_mm(&parent.kind, ring_z, parent_radius_mm) as f32
                    + shell_thk;
                let ro = ri + width;
                let ring_mesh = super::supports_std::build_insulation_ring_mesh(
                    ri,
                    ro,
                    ring_z,
                    1,
                    0.0,
                    thk,
                    att_extra.insulation_ring_segments,
                    &avoid_zones,
                );
                local_mesh.append_transformed(&ring_mesh, Mat4::IDENTITY);
                let effective_ri = ri + 1.5;
                let effective_ro = effective_ri + width;
                let mut relevant_gaps: Vec<_> = avoid_zones
                    .iter()
                    .filter(|&&(z0, z1, _, _)| (ring_z as f32) >= z0 && (ring_z as f32) <= z1)
                    .map(|&(_, _, center, half_width)| (center, half_width))
                    .collect();
                if att_extra.insulation_ring_segments >= 2 {
                    let segment_count = att_extra.insulation_ring_segments.clamp(2, 16);
                    let arc_step = TAU / segment_count as f32;
                    let half_gap = (15.0 / effective_ri.max(80.0)).min(arc_step * 0.14) * 0.5;
                    relevant_gaps.extend(
                        (0..segment_count).map(|segment| (segment as f32 * arc_step, half_gap)),
                    );
                }
                let angular_fraction =
                    pv_geom::conformal_surface::angular_complement(&relevant_gaps)
                        .iter()
                        .map(|(start, end)| end - start)
                        .sum::<f32>()
                        / TAU;
                solid_vol += PI
                    * ((f64::from(effective_ro) / 1000.0).powi(2)
                        - (f64::from(effective_ri) / 1000.0).powi(2))
                    * f64::from(thk / 1000.0)
                    * f64::from(angular_fraction);
                outer_area += 2.0
                    * PI
                    * ((f64::from(effective_ro) / 1000.0).powi(2)
                        - (f64::from(effective_ri) / 1000.0).powi(2))
                    * f64::from(angular_fraction);
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: outer_area,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_start_mm
                    + 0.5 * f64::from(n.saturating_sub(1)) * *ring_spacing_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: PI * 2.0 * f64::from(width),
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
                mesh: world_mesh.into(),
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
            let shell_thk = shell_wall_thickness_mm(&parent.kind) as f32;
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
                mesh: world_mesh.into(),
                aabb,
                props,
                nozzle_label: None,
            });
        }
        _ => {
            super::process_ext::build_process_attachment_ext(
                doc,
                att,
                ap,
                parent,
                parent_to_world,
                parent_radius_mm,
                parent_explode,
                scene,
                dry_weight,
                total_outer,
                weighted_cg,
            );
        }
    }
}
