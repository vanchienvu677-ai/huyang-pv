//! 寄生附属件几何生成入口与核心结构件（接管/人孔委托至 `nozzle`，鞍座、耳座、加强圈、管束、球罐支柱、平台、梯子、预焊件）

mod manhole_mech;
mod nozzle;
mod process;
mod process_ext;

use crate::heat_exchanger::{
    TubeBundleSpec, TubeLayoutOverrides, build_tube_bundle_assembly_with_overrides,
};
use crate::main_parts::{
    assembly_frame_quat, shell_local_inner_radius_mm, shell_wall_thickness_mm,
};
use crate::mesh_builders::{make_box, make_hollow_frustum, make_solid_cylinder};
use crate::{EvaluatedScene, InstancedTubeBatch, RenderPart, scale_radial_segs};
use glam::{Mat4, Vec3};
use pv_geom::{CadMesh, PhysicalProps, formulas};
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, MainComponent, MainComponentKind, PartVisual,
    PvDocument,
};
use pv_standards::CARBON_STEEL_DENSITY_KG_M3;
use std::f32::consts::TAU;
use std::f64::consts::PI;

/// 生成寄生附属件并汇入场景
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_attachment(
    doc: &PvDocument,
    att: &Attachment,
    ap: &AssemblyPoint,
    parent: &MainComponent,
    parent_to_world: Mat4,
    parent_radius_mm: f64,
    parent_explode: Vec3,
    use_brep: bool,
    scene: &mut EvaluatedScene,
    dry_weight: &mut f64,
    total_outer: &mut f64,
    weighted_cg: &mut [f64; 3],
) {
    let rho = att.density_kg_m3;
    match &att.kind {
        AttachmentKind::Nozzle { .. } => {
            nozzle::build_nozzle_attachment(
                doc,
                att,
                parent,
                parent_to_world,
                parent_radius_mm,
                parent_explode,
                use_brep,
                scene,
                dry_weight,
                total_outer,
                weighted_cg,
            );
        }
        AttachmentKind::Saddle {
            axial_offset_mm,
            center_height_mm,
            width_mm,
            wrap_angle_deg,
            spec,
        } => {
            let r = shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm)
                as f32;
            let shell_thk = shell_wall_thickness_mm(&parent.kind) as f32;
            let shell_r_out = r + shell_thk;
            let dn_u32 = (r * 2.0).round().max(100.0) as u32;
            let wrap_u32 = if *wrap_angle_deg >= 135.0 { 150 } else { 120 };
            let s_type = if spec.saddle_type.trim().is_empty() {
                "BI"
            } else {
                spec.saddle_type.trim()
            };
            let std_saddle = pv_standards::StandardsCatalog::find_saddle(s_type, wrap_u32, dn_u32)
                .or_else(|| pv_standards::StandardsCatalog::find_saddle("BI", 120, dn_u32));
            let h = (*center_height_mm as f32).max(shell_r_out + 120.0);
            let w = *width_mm as f32;
            let pad_thk = std_saddle
                .map(|s| (s.repad_thickness as f32).clamp(6.0, 32.0))
                .unwrap_or(16.0);
            let pad_w = std_saddle
                .map(|s| (s.repad_width as f32).max(w * 1.05))
                .unwrap_or(w * 1.15);
            let base_thk = std_saddle
                .map(|s| (s.base_thickness_s2 as f32).clamp(12.0, 50.0))
                .unwrap_or(28.0);
            let base_w = std_saddle
                .map(|s| (s.base_plate_len_b1 as f32).max(w * 1.05))
                .unwrap_or(w * 1.25);
            let span_y = std_saddle
                .map(|s| (s.base_plate_width_b2 as f32).clamp(r * 1.2, r * 2.1))
                .unwrap_or(r * 1.72);
            let web_thk = std_saddle
                .map(|s| (s.web_thickness_s1 as f32).clamp(8.0, 36.0))
                .unwrap_or(22.0);
            let rib_thk = std_saddle
                .map(|s| (s.rib_thickness_s3 as f32).clamp(8.0, 32.0))
                .unwrap_or(18.0);
            let web_h = (h - shell_r_out * 0.52).max(80.0);
            let z_ax = *axial_offset_mm as f32;
            let wrap_rad = (*wrap_angle_deg as f32).clamp(90.0, 150.0).to_radians();
            // 按鞍座真实方位角旋转（默认 180° 底部承重；双层叠放容器顶部鞍座 0° 自动转至顶侧）
            let saddle_rot = Mat4::from_rotation_z(((spec.angle_deg - 180.0) as f32).to_radians());
            let saddle_to_world = parent_to_world * saddle_rot;

            // 高惠 PV 风格：鞍座按「弧形包角垫板 / 腹板 / 筋板 / 底板」四子件独立分色并分级向下爆炸
            // 1. 弧形包角垫板（紫色，紧贴真实壳体外表面 shell_r_out，杜绝穿入厚壁筒体）
            let pad_segs = scale_radial_segs(28).clamp(24, 96);
            let pad_r = shell_r_out + pad_thk * 0.5;
            let mut pad_local = CadMesh::default();
            let seg_arc = (wrap_rad * pad_r / pad_segs as f32) * 1.06;
            let pad_seg_box = make_box(pad_thk, seg_arc, pad_w);
            for si in 0..pad_segs {
                let frac = (si as f32 + 0.5) / pad_segs as f32 - 0.5;
                let theta = frac * wrap_rad;
                let seg_xf = Mat4::from_rotation_z(theta)
                    * Mat4::from_translation(Vec3::new(-pad_r, 0.0, z_ax));
                pad_local.append_transformed(&pad_seg_box, seg_xf);
            }

            // 2. 腹板主体（暖橙色）
            let mut web_local = CadMesh::default();
            let web = make_box(web_h, span_y * 0.92, web_thk);
            web_local.append_transformed(
                &web,
                Mat4::from_translation(Vec3::new(-h + base_thk + web_h * 0.5, 0.0, z_ax)),
            );

            // 3. 左右筋板（青绿色，DN>=2400 生成 6 道筋板，其余 4 道，与体积/重量算量严格 1:1 一致）
            let rib_positions: &[f32] = if r >= 1200.0 {
                &[-1.0, -0.60, -0.20, 0.20, 0.60, 1.0]
            } else {
                &[-1.0, -0.35, 0.35, 1.0]
            };
            let mut ribs_local = CadMesh::default();
            let rib_w_ax = base_w.min(w * 1.05).max(w * 0.85);
            for &side in rib_positions {
                let rib = make_box(web_h * 0.92, rib_thk, rib_w_ax);
                ribs_local.append_transformed(
                    &rib,
                    Mat4::from_translation(Vec3::new(
                        -h + base_thk + web_h * 0.46,
                        side * span_y * 0.42,
                        z_ax,
                    )),
                );
            }

            // 4. 底板（亮草绿色）
            let mut base_local = CadMesh::default();
            let base_plate = make_box(base_thk, span_y, base_w);
            base_local.append_transformed(
                &base_plate,
                Mat4::from_translation(Vec3::new(-h + base_thk * 0.5, 0.0, z_ax)),
            );

            let mut pad_world = CadMesh::default();
            pad_world.append_transformed(&pad_local, saddle_to_world);
            let mut web_world = CadMesh::default();
            web_world.append_transformed(&web_local, saddle_to_world);
            let mut ribs_world = CadMesh::default();
            ribs_world.append_transformed(&ribs_local, saddle_to_world);
            let mut base_world = CadMesh::default();
            base_world.append_transformed(&base_local, saddle_to_world);

            let pad_aabb = pad_world.compute_aabb();
            let web_aabb = web_world.compute_aabb();
            let ribs_aabb = ribs_world.compute_aabb();
            let base_aabb = base_world.compute_aabb();
            let mut aabb = pad_aabb;
            aabb.union(&web_aabb);
            aabb.union(&ribs_aabb);
            aabb.union(&base_aabb);
            scene.total_aabb.union(&aabb);

            let pad_arc_mm = f64::from(pad_r) * f64::from(wrap_rad);
            let pad_w_mm = f64::from(pad_w);
            let pad_t_mm = f64::from(pad_thk);
            let base_w_mm = f64::from(base_w);
            let base_t_mm = f64::from(base_thk);
            let web_t_mm = f64::from(web_thk);
            let rib_t_mm = f64::from(rib_thk);
            let rib_w_mm = f64::from(rib_w_ax);
            let span_f = f64::from(span_y);
            let web_h_f = f64::from(web_h);
            let rib_count = rib_positions.len() as f64;
            // 按垫板 + 底板 + 腹板 + 全部筋板实建三维尺寸逐件累加体积与外表面积（NB/T 47065.1 模型单一真源）
            let pad_vol = pad_arc_mm * pad_w_mm * pad_t_mm / 1e9;
            let base_vol = span_f * base_w_mm * base_t_mm / 1e9;
            let web_vol = span_f * 0.92 * web_h_f * 0.85 * web_t_mm / 1e9;
            let ribs_vol = rib_count * (web_h_f * 0.92) * rib_w_mm * rib_t_mm / 1e9;
            let solid_vol = pad_vol + base_vol + web_vol + ribs_vol;
            let pad_area_m2 =
                (pad_arc_mm * pad_w_mm + 2.0 * (pad_arc_mm + pad_w_mm) * pad_t_mm) / 1e6;
            let base_area_m2 =
                (2.0 * span_f * base_w_mm + 2.0 * (span_f + base_w_mm) * base_t_mm) / 1e6;
            let web_area_m2 = (2.0 * span_f * 0.92 * web_h_f * 0.85) / 1e6;
            let ribs_area_m2 = (rib_count * 2.0 * (web_h_f * 0.92) * rib_w_mm) / 1e6;
            let saddle_outer_area_m2 = pad_area_m2 + base_area_m2 + web_area_m2 + ribs_area_m2;
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: saddle_outer_area_m2,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: span_f,
            };
            *dry_weight += weight;
            *total_outer += props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += props.cg_world_mm[i] * weight;
            }
            scene.props_by_id.insert(att.id, props);
            scene.summary.triangle_count += (pad_world.indices.len()
                + web_world.indices.len()
                + ribs_world.indices.len()
                + base_world.indices.len())
                / 3;

            let down = saddle_to_world
                .transform_vector3(-Vec3::X)
                .normalize_or_zero();
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: Some("垫板".to_string()),
                name: att.name.clone(),
                type_label: att.kind.type_label().to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: PartVisual {
                    r: 132,
                    g: 74,
                    b: 152,
                    alpha: att.visual.alpha,
                    visible: att.visual.visible && doc.is_subpart_visible(att.id, "垫板"),
                },
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + down * 170.0,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: pad_world.into(),
                aabb: pad_aabb,
                props,
                nozzle_label: None,
            });
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: Some("腹板".to_string()),
                name: format!("{}-腹板", att.name),
                type_label: "鞍座腹板".to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: PartVisual {
                    r: 228,
                    g: 146,
                    b: 68,
                    alpha: att.visual.alpha,
                    visible: att.visual.visible && doc.is_subpart_visible(att.id, "腹板"),
                },
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + down * 330.0,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: web_world.into(),
                aabb: web_aabb,
                props: PhysicalProps::default(),
                nozzle_label: None,
            });
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: Some("筋板".to_string()),
                name: format!("{}-筋板", att.name),
                type_label: "鞍座筋板".to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: PartVisual {
                    r: 86,
                    g: 192,
                    b: 148,
                    alpha: att.visual.alpha,
                    visible: att.visual.visible && doc.is_subpart_visible(att.id, "筋板"),
                },
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + down * 390.0,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: ribs_world.into(),
                aabb: ribs_aabb,
                props: PhysicalProps::default(),
                nozzle_label: None,
            });
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: Some("底板".to_string()),
                name: format!("{}-底板", att.name),
                type_label: "鞍座底板".to_string(),
                spec: att.kind.spec_description(),
                is_shell: false,
                visual: PartVisual {
                    r: 176,
                    g: 212,
                    b: 78,
                    alpha: att.visual.alpha,
                    visible: att.visual.visible && doc.is_subpart_visible(att.id, "底板"),
                },
                mfg_stage: att.mfg.stage,
                explode_offset_mm: parent_explode + down * 510.0,
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: base_world.into(),
                aabb: base_aabb,
                props: PhysicalProps::default(),
                nozzle_label: None,
            });
        }
        AttachmentKind::SupportLug {
            axial_offset_mm,
            count,
            start_angle_deg,
            ..
        } => {
            let r_in = shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm)
                as f32;
            let shell_r_out = r_in + shell_wall_thickness_mm(&parent.kind) as f32;
            let dn_u32 = (r_in * 2.0).round().max(300.0) as u32;
            // 按容器公称直径匹配 NB/T 47065.3-2018 A 系列耳式支座官方细部表（底板 + 双筋板 + 垫板）
            let std_ear = pv_standards::EAR_LUG_DETAIL_STANDARDS
                .iter()
                .filter(|e| e.model_code.starts_with('A'))
                .min_by_key(|e| {
                    let mid = u32::midpoint(e.dn_min_mm, e.dn_max_mm);
                    let penalty = if (e.dn_min_mm..=e.dn_max_mm).contains(&dn_u32) {
                        0
                    } else {
                        2000
                    };
                    penalty + mid.abs_diff(dn_u32)
                });
            let (
                base_b1,
                base_l1,
                base_t,
                rib_b2,
                rib_l2,
                rib_t,
                rib_half_y,
                pad_b3,
                pad_l3,
                pad_t,
            ) = if let Some(e) = std_ear {
                (
                    e.base_b1_mm as f32,
                    e.base_l1_mm as f32,
                    e.base_thk_d1_mm as f32,
                    e.rib_b2_mm as f32,
                    e.rib_l2_mm as f32,
                    e.rib_thk_d2_mm as f32,
                    ((e.rib_spacing_e_mm + e.rib_thk_d2_mm) * 0.5) as f32,
                    e.pad_b3_mm as f32,
                    e.pad_l3_mm as f32,
                    e.pad_thk_d3_mm as f32,
                )
            } else {
                (
                    140.0, 200.0, 14.0, 140.0, 160.0, 8.0, 44.0, 250.0, 315.0, 8.0,
                )
            };
            let n = (*count).clamp(2, 8);
            let z0 = *axial_offset_mm as f32;
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let ang = (*start_angle_deg as f32 + (360.0 / n as f32) * i as f32).to_radians();
                let rot = Mat4::from_rotation_z(ang);
                // 弧面垫板（紧贴真实壳体外表面 shell_r_out）
                let pad = make_box(pad_t, pad_b3, pad_l3);
                local_mesh.append_transformed(
                    &pad,
                    rot * Mat4::from_translation(Vec3::new(
                        shell_r_out + pad_t * 0.5,
                        0.0,
                        z0 + rib_l2 * 0.5,
                    )),
                );
                // 承压底板
                let base = make_box(base_b1, base_l1, base_t);
                local_mesh.append_transformed(
                    &base,
                    rot * Mat4::from_translation(Vec3::new(
                        shell_r_out + pad_t + base_b1 * 0.5,
                        0.0,
                        z0 + base_t * 0.5,
                    )),
                );
                // 双侧立筋板
                for dy in [-rib_half_y, rib_half_y] {
                    let rib = make_box(rib_b2, rib_t, rib_l2);
                    local_mesh.append_transformed(
                        &rib,
                        rot * Mat4::from_translation(Vec3::new(
                            shell_r_out + pad_t + rib_b2 * 0.5,
                            dy,
                            z0 + base_t + rib_l2 * 0.5,
                        )),
                    );
                }
            }

            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);

            let one_vol = (f64::from(pad_t) * f64::from(pad_b3) * f64::from(pad_l3)
                + f64::from(base_b1) * f64::from(base_l1) * f64::from(base_t)
                + 2.0 * f64::from(rib_b2) * f64::from(rib_t) * f64::from(rib_l2))
                / 1e9;
            let solid_vol = f64::from(n) * one_vol;
            let weight = solid_vol * rho;
            let one_area = (f64::from(pad_b3) * f64::from(pad_l3)
                + 2.0 * f64::from(base_b1) * f64::from(base_l1)
                + 4.0 * f64::from(rib_b2) * f64::from(rib_l2))
                / 1e6;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n) * one_area,
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: f64::from(rib_l2),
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
        AttachmentKind::StiffeningRing {
            axial_offset_mm,
            height_mm,
            thickness_mm,
            section,
        } => {
            let shell_ri =
                shell_local_inner_radius_mm(&parent.kind, *axial_offset_mm, parent_radius_mm)
                    as f32;
            let shell_thk = shell_wall_thickness_mm(&parent.kind) as f32;
            let (ri, ro) = if section.on_inside {
                let inner_r = (shell_ri - *height_mm as f32).max(20.0);
                (inner_r, shell_ri)
            } else {
                let outer_base = shell_ri + shell_thk;
                (outer_base, outer_base + *height_mm as f32)
            };
            let local_mesh = make_hollow_frustum(
                ri,
                ro,
                ri,
                ro,
                *axial_offset_mm as f32 - (*thickness_mm as f32 * 0.5),
                *axial_offset_mm as f32 + (*thickness_mm as f32 * 0.5),
                48,
                true,
            );
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);

            let parent_di_mm = f64::from(shell_ri) * 2.0;
            let weight = section.ring_weight_kg(parent_di_mm, *height_mm, *thickness_mm, rho);
            let solid_vol = if rho > 0.0 { weight / rho } else { 0.0 };
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: 2.0
                    * PI
                    * ((f64::from(ro) / 1000.0).powi(2) - (f64::from(ri) / 1000.0).powi(2)).abs(),
                inner_area_m2: 0.0,
                cg_offset_mm: *axial_offset_mm,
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
                mesh: world_mesh.into(),
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::TubeBundle {
            bundle_kind,
            layout_pattern,
            tube_od_mm,
            tube_wall_thickness_mm,
            pitch_mm,
            length_mm,
            outer_limit_dia_mm,
            baffle_count,
            baffle_cut_ratio,
            tie_rod_count,
            tie_rod_dia_mm,
            pass_partition_lanes,
            u_bend_min_radius_mm,
            axial_start_mm,
            center_exclude_dia_mm,
            disabled_tube_indices,
            tie_rod_tube_indices,
        } => {
            let spec = TubeBundleSpec {
                bundle_kind: *bundle_kind,
                layout_pattern: *layout_pattern,
                tube_od_mm: *tube_od_mm,
                tube_wall_thickness_mm: *tube_wall_thickness_mm,
                pitch_mm: *pitch_mm,
                length_mm: *length_mm,
                outer_limit_dia_mm: *outer_limit_dia_mm,
                baffle_count: *baffle_count,
                baffle_cut_ratio: *baffle_cut_ratio,
                tie_rod_count: *tie_rod_count,
                tie_rod_dia_mm: *tie_rod_dia_mm,
                pass_partition_lanes: *pass_partition_lanes,
                u_bend_min_radius_mm: *u_bend_min_radius_mm,
                axial_start_mm: *axial_start_mm,
            };
            let overrides = TubeLayoutOverrides {
                center_exclude_dia_mm: *center_exclude_dia_mm,
                disabled_indices: disabled_tube_indices,
                tie_rod_indices: tie_rod_tube_indices,
            };
            let wall_t =
                pv_model::effective_tube_wall_thickness_mm(*tube_od_mm, *tube_wall_thickness_mm);
            let inner_ratio =
                ((*tube_od_mm - 2.0 * wall_t) / (*tube_od_mm).max(1.0)).clamp(0.20, 0.95) as f32;
            let tube_segs = if *tube_od_mm >= 16.0 { 12 } else { 8 };
            let unit_mesh = make_hollow_frustum(
                inner_ratio,
                1.0,
                inner_ratio,
                1.0,
                0.0,
                1.0,
                tube_segs,
                false,
            );
            let built = build_tube_bundle_assembly_with_overrides(
                &spec,
                &overrides,
                parent_to_world,
                rho,
                make_solid_cylinder,
            );
            scene.total_aabb.union(&built.batch_aabb);

            let tube_count = built.instances.len();
            *dry_weight += built.props.weight_kg;
            *total_outer += built.props.outer_area_m2;
            for i in 0..3 {
                weighted_cg[i] += built.props.cg_world_mm[i] * built.props.weight_kg;
            }
            scene.props_by_id.insert(att.id, built.props);
            scene.summary.instance_count += tube_count;
            scene.summary.triangle_count += built.hardware_world_mesh.indices.len() / 3;

            let pull_dir = assembly_frame_quat(ap) * Vec3::Z;
            let bundle_explode = pull_dir * 1650.0;
            // 独立抽芯距离：沿轴向平滑抽出约 92% 管束长，便于完整检查折流板、拉杆与 U 形弯管
            let bundle_pull = pull_dir * ((*length_mm as f32) * 0.92).max(1650.0);

            scene.instanced_batches.push(InstancedTubeBatch {
                node_id: att.id,
                unit_mesh: unit_mesh.into(),
                instances: built.instances.into(),
                explode_offset_mm: bundle_explode,
                bundle_pull_offset_mm: bundle_pull,
                visible: att.visual.visible,
                mfg_stage: att.mfg.stage,
                aabb: built.batch_aabb,
            });

            let count_tag = if built.layout.u_tube_count > 0 {
                format!("{}根U形管/{tube_count}腿", built.layout.u_tube_count)
            } else {
                format!("{tube_count}根")
            };
            scene.parts.push(RenderPart {
                node_id: att.id,
                sub_part_key: None,
                name: format!(
                    "{} ({count_tag})",
                    att.name.split('(').next().unwrap_or(&att.name)
                ),
                type_label: att.kind.type_label().to_string(),
                spec: format!(
                    "{} Φ{tube_od_mm:.0}×{wall_t:.1}×{count_tag} L={length_mm:.0}",
                    layout_pattern.label()
                ),
                is_shell: false,
                visual: att.visual,
                mfg_stage: att.mfg.stage,
                explode_offset_mm: bundle_explode,
                bundle_pull_offset_mm: bundle_pull,
                mesh: built.hardware_world_mesh.into(),
                aabb: built.hardware_aabb,
                props: built.props,
                nozzle_label: None,
            });
        }
        AttachmentKind::SphereColumns {
            count,
            column_od_mm,
            drop_height_mm,
        } => {
            let r_sphere = parent_radius_mm as f32;
            let n = (*count).clamp(4, 16);
            let col_r = (*column_od_mm * 0.5) as f32;
            let h = *drop_height_mm as f32;
            let mut local_mesh = CadMesh::default();
            for i in 0..n {
                let ang = (i as f32 / n as f32) * TAU;
                let cx = (r_sphere + col_r * 0.25) * ang.cos();
                let cy = (r_sphere + col_r * 0.25) * ang.sin();
                let col = make_solid_cylinder(col_r, h, 16);
                local_mesh.append_transformed(
                    &col,
                    Mat4::from_translation(Vec3::new(cx, cy, r_sphere - h)),
                );
                // 柱底板
                let foot = make_box(col_r * 2.8, col_r * 2.8, 36.0);
                local_mesh.append_transformed(
                    &foot,
                    Mat4::from_translation(Vec3::new(cx, cy, r_sphere - h + 18.0)),
                );
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);

            let one_vol =
                formulas::cylinder_solid_volume_m3(*column_od_mm - 28.0, 14.0, *drop_height_mm);
            let solid_vol = one_vol * f64::from(n);
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n)
                    * PI
                    * (*column_od_mm / 1000.0)
                    * (*drop_height_mm / 1000.0),
                inner_area_m2: 0.0,
                cg_offset_mm: 0.0,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *drop_height_mm,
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
                explode_offset_mm: Vec3::new(0.0, 0.0, -600.0),
                bundle_pull_offset_mm: Vec3::ZERO,
                mesh: world_mesh.into(),
                aabb,
                props,
                nozzle_label: None,
            });
        }
        AttachmentKind::Platform {
            elevation_mm,
            start_angle_deg,
            sweep_angle_deg,
            width_mm,
            guardrail_height_mm,
            is_horizontal_vessel,
        } => {
            let r_shell = parent_radius_mm as f32;
            let rail_h = (*guardrail_height_mm as f32).max(900.0);
            let plat_spec = doc.get_platform_spec(att.id);
            let mut local_mesh = CadMesh::default();
            let (deck_area, weight, unfold_len) = if *is_horizontal_vessel {
                // 卧式容器局部系：+X 竖直向上、+Z 沿筒体轴向、+Y 横向水平
                // 高惠 3520（带 HCP_platformInformation）标高为容器中心轴到平台底面的高度 HCP_H；原生手建则视作高于壳顶净距
                let x_deck = if plat_spec.horiz_has_bounds {
                    (*elevation_mm as f32).max(r_shell + 40.0)
                } else {
                    r_shell + (*elevation_mm as f32).max(120.0)
                };
                let parent_len = parent.kind.axial_advance_mm() as f32;
                let (z_min, z_max, y_min, y_max) = if plat_spec.horiz_has_bounds {
                    let z0 = plat_spec
                        .horiz_axial_start_mm
                        .min(plat_spec.horiz_axial_end_mm) as f32;
                    let z1 = plat_spec
                        .horiz_axial_start_mm
                        .max(plat_spec.horiz_axial_end_mm) as f32;
                    let y0 = plat_spec.horiz_y_min_mm.min(plat_spec.horiz_y_max_mm) as f32;
                    let y1 = plat_spec.horiz_y_min_mm.max(plat_spec.horiz_y_max_mm) as f32;
                    (z0, z1.max(z0 + 400.0), y0, y1.max(y0 + 400.0))
                } else {
                    let pw = (*width_mm as f32).clamp(600.0, 2600.0);
                    let pl = if parent_len > 600.0 {
                        (parent_len * 0.80).clamp(1000.0, parent_len)
                    } else {
                        2000.0
                    };
                    let zc = parent_len * 0.5;
                    (zc - pl * 0.5, zc + pl * 0.5, -pw * 0.5, pw * 0.5)
                };
                let plat_w = (y_max - y_min).max(400.0);
                let plat_l = (z_max - z_min).max(400.0);
                let y_center = 0.5 * (y_min + y_max);
                let z_center = 0.5 * (z_min + z_max);
                let deck = make_box(45.0, plat_w, plat_l);
                local_mesh.append_transformed(
                    &deck,
                    Mat4::from_translation(Vec3::new(x_deck, y_center, z_center)),
                );

                // 纵向双侧护栏 + 踢脚板
                let top_side = make_box(38.0, 38.0, plat_l);
                let mid_side = make_box(30.0, 30.0, plat_l);
                let kick_side = make_box(100.0, 8.0, plat_l);
                for yr in [y_min + 22.0, y_max - 22.0] {
                    local_mesh.append_transformed(
                        &top_side,
                        Mat4::from_translation(Vec3::new(x_deck + rail_h, yr, z_center)),
                    );
                    local_mesh.append_transformed(
                        &mid_side,
                        Mat4::from_translation(Vec3::new(x_deck + rail_h * 0.52, yr, z_center)),
                    );
                }
                for yk in [y_min + 12.0, y_max - 12.0] {
                    local_mesh.append_transformed(
                        &kick_side,
                        Mat4::from_translation(Vec3::new(x_deck + 50.0, yk, z_center)),
                    );
                }

                // 两端横向护栏 + 踢脚板
                let top_end = make_box(38.0, plat_w, 38.0);
                let mid_end = make_box(30.0, plat_w, 30.0);
                let kick_end = make_box(100.0, plat_w, 8.0);
                for zr in [z_min + 22.0, z_max - 22.0] {
                    local_mesh.append_transformed(
                        &top_end,
                        Mat4::from_translation(Vec3::new(x_deck + rail_h, y_center, zr)),
                    );
                    local_mesh.append_transformed(
                        &mid_end,
                        Mat4::from_translation(Vec3::new(x_deck + rail_h * 0.52, y_center, zr)),
                    );
                }
                for zk in [z_min + 12.0, z_max - 12.0] {
                    local_mesh.append_transformed(
                        &kick_end,
                        Mat4::from_translation(Vec3::new(x_deck + 50.0, y_center, zk)),
                    );
                }

                // 护栏立柱
                let post = make_box(rail_h, 42.0, 42.0);
                let n_spans = ((plat_l / 1000.0).ceil() as usize).clamp(1, 12);
                for si in 0..=n_spans {
                    let pz = z_min + 22.0 + (plat_l - 44.0) * (si as f32 / n_spans as f32);
                    for yr in [y_min + 22.0, y_max - 22.0] {
                        local_mesh.append_transformed(
                            &post,
                            Mat4::from_translation(Vec3::new(x_deck + rail_h * 0.5, yr, pz)),
                        );
                    }
                }

                // 筒体肩部双排支撑腿（避开 0° 顶部接管中心）
                let half_span_y = (r_shell * 0.65).min(plat_w * 0.42);
                let leg_ys = [
                    (y_center - half_span_y).clamp(y_min + 60.0, y_max - 60.0),
                    (y_center + half_span_y).clamp(y_min + 60.0, y_max - 60.0),
                ];
                let n_legs = ((plat_l / 1400.0).ceil() as usize).clamp(2, 6);
                for li in 0..n_legs {
                    let lz = z_min
                        + 140.0
                        + (plat_l - 280.0).max(40.0) * (li as f32 / (n_legs - 1).max(1) as f32);
                    for &ly in &leg_ys {
                        let shoulder_x = if ly.abs() < r_shell {
                            (r_shell * r_shell - ly * ly).max(0.0).sqrt()
                        } else {
                            0.0
                        };
                        let leg_h = (x_deck - 22.5 - shoulder_x).max(40.0);
                        let leg_box = make_box(leg_h, 75.0, 75.0);
                        local_mesh.append_transformed(
                            &leg_box,
                            Mat4::from_translation(Vec3::new(shoulder_x + leg_h * 0.5, ly, lz)),
                        );
                    }
                }

                let area_m2 = (f64::from(plat_l) / 1000.0) * (f64::from(plat_w) / 1000.0);
                let perim_m = 2.0 * (f64::from(plat_l) + f64::from(plat_w)) / 1000.0;
                let wt = (area_m2 * 64.0 + perim_m * 24.0 + f64::from(n_legs as u32 * 2) * 32.0)
                    .max(65.0);
                (area_m2, wt, f64::from(plat_l))
            } else {
                // 3260 顶平台采用真实内环径 top_inner_radius_mm (如 DN3600 -> f_R1=660+W=1300)，不再按最大筒径外扩成飞盘
                let r_shell_out = r_shell + shell_wall_thickness_mm(&parent.kind) as f32;
                let is_top_ring = plat_spec.is_top_platform && plat_spec.top_inner_radius_mm > 50.0;
                let r_in = if is_top_ring {
                    plat_spec.top_inner_radius_mm as f32
                } else {
                    r_shell_out + 25.0
                };
                let r_out = r_in + (*width_mm as f32).max(400.0);
                let elev = *elevation_mm as f32;
                let segs = ((*sweep_angle_deg / 12.0).ceil() as usize).clamp(4, 36);
                let start_rad = (*start_angle_deg as f32).to_radians();
                let sweep_rad = (*sweep_angle_deg as f32).to_radians();
                let deck_bar_w = (r_out - r_in).max(200.0);
                let r_mid = 0.5 * (r_in + r_out);
                for i in 0..segs {
                    let a0 = start_rad + sweep_rad * (i as f32 / segs as f32);
                    let a1 = start_rad + sweep_rad * ((i + 1) as f32 / segs as f32);
                    let am = 0.5 * (a0 + a1);
                    let chord = (r_mid * (a1 - a0).abs()).max(80.0);
                    let outer_chord = (r_out * (a1 - a0).abs()).max(80.0);
                    // 平台格栅铺板
                    let seg_box = make_box(deck_bar_w, chord * 1.05, 45.0);
                    let xf = Mat4::from_translation(Vec3::new(0.0, 0.0, elev))
                        * Mat4::from_rotation_z(am)
                        * Mat4::from_translation(Vec3::new(r_mid, 0.0, 0.0));
                    local_mesh.append_transformed(&seg_box, xf);
                    // 外缘立柱 + 顶部/中部护栏 + 踢脚板
                    let post = make_box(42.0, 42.0, rail_h);
                    let xf_p = Mat4::from_translation(Vec3::new(0.0, 0.0, elev + rail_h * 0.5))
                        * Mat4::from_rotation_z(a0)
                        * Mat4::from_translation(Vec3::new(r_out - 25.0, 0.0, 0.0));
                    local_mesh.append_transformed(&post, xf_p);
                    if is_top_ring {
                        // 顶平台内环孔侧同样配备护栏保障检修安全
                        let inner_post = make_box(36.0, 36.0, rail_h);
                        let xf_ip =
                            Mat4::from_translation(Vec3::new(0.0, 0.0, elev + rail_h * 0.5))
                                * Mat4::from_rotation_z(a0)
                                * Mat4::from_translation(Vec3::new(r_in + 25.0, 0.0, 0.0));
                        local_mesh.append_transformed(&inner_post, xf_ip);
                        let inner_chord = (r_in * (a1 - a0).abs()).max(60.0);
                        let inner_top = make_box(34.0, inner_chord * 1.04, 34.0);
                        let xf_ir = Mat4::from_translation(Vec3::new(0.0, 0.0, elev + rail_h))
                            * Mat4::from_rotation_z(am)
                            * Mat4::from_translation(Vec3::new(r_in + 25.0, 0.0, 0.0));
                        local_mesh.append_transformed(&inner_top, xf_ir);
                    }
                    let top_rail = make_box(38.0, outer_chord * 1.04, 38.0);
                    let xf_r = Mat4::from_translation(Vec3::new(0.0, 0.0, elev + rail_h))
                        * Mat4::from_rotation_z(am)
                        * Mat4::from_translation(Vec3::new(r_out - 25.0, 0.0, 0.0));
                    local_mesh.append_transformed(&top_rail, xf_r);
                    let mid_rail = make_box(30.0, outer_chord * 1.04, 30.0);
                    let xf_mr = Mat4::from_translation(Vec3::new(0.0, 0.0, elev + rail_h * 0.52))
                        * Mat4::from_rotation_z(am)
                        * Mat4::from_translation(Vec3::new(r_out - 25.0, 0.0, 0.0));
                    local_mesh.append_transformed(&mid_rail, xf_mr);
                    let kickplate = make_box(8.0, outer_chord * 1.04, 100.0);
                    let xf_kp = Mat4::from_translation(Vec3::new(0.0, 0.0, elev + 50.0))
                        * Mat4::from_rotation_z(am)
                        * Mat4::from_translation(Vec3::new(r_out - 12.0, 0.0, 0.0));
                    local_mesh.append_transformed(&kickplate, xf_kp);
                }

                // 优先读取高惠真实托架角度序列 ld_psAngle（* 分隔）
                let explicit_brk_rads: Vec<f32> = plat_spec
                    .bracket_angles
                    .split('*')
                    .filter_map(|t| t.trim().parse::<f32>().ok())
                    .map(f32::to_radians)
                    .collect();
                let n_brackets = if explicit_brk_rads.len() >= 2 {
                    explicit_brk_rads.len()
                } else {
                    ((*sweep_angle_deg / 30.0).ceil() as usize).clamp(2, 16)
                };
                let brk_angles: Vec<f32> = if explicit_brk_rads.len() >= 2 {
                    explicit_brk_rads
                } else {
                    (0..n_brackets)
                        .map(|b| {
                            let t = if n_brackets <= 1 {
                                0.5
                            } else {
                                b as f32 / (n_brackets - 1) as f32
                            };
                            start_rad + sweep_rad * t
                        })
                        .collect()
                };

                if is_top_ring {
                    // 顶平台立柱与径向承载梁落座于顶封头曲面肩部，不向壳体外悬臂挂出
                    let col_r = (r_shell * 0.72).clamp(r_in + 60.0, r_out - 60.0);
                    let drop_h = (elev - r_shell * 0.35).clamp(320.0, 1200.0);
                    for &ab in &brk_angles {
                        let rot = Mat4::from_rotation_z(ab);
                        let h_beam = make_box(deck_bar_w, 65.0, 85.0);
                        local_mesh.append_transformed(
                            &h_beam,
                            rot * Mat4::from_translation(Vec3::new(r_mid, 0.0, elev - 55.0)),
                        );
                        let col = make_box(75.0, 75.0, drop_h);
                        local_mesh.append_transformed(
                            &col,
                            rot * Mat4::from_translation(Vec3::new(
                                col_r,
                                0.0,
                                elev - drop_h * 0.5,
                            )),
                        );
                    }
                } else {
                    let brk_drop = (deck_bar_w * 0.72).clamp(450.0, 950.0);
                    let brace_len = (deck_bar_w * deck_bar_w + brk_drop * brk_drop).sqrt();
                    let brace_pitch = brk_drop.atan2(deck_bar_w);
                    for &ab in &brk_angles {
                        let rot = Mat4::from_rotation_z(ab);
                        let h_beam = make_box(deck_bar_w, 65.0, 90.0);
                        local_mesh.append_transformed(
                            &h_beam,
                            rot * Mat4::from_translation(Vec3::new(r_mid, 0.0, elev - 65.0)),
                        );
                        let v_pad = make_box(18.0, 120.0, brk_drop);
                        local_mesh.append_transformed(
                            &v_pad,
                            rot * Mat4::from_translation(Vec3::new(
                                r_shell_out + 9.0,
                                0.0,
                                elev - brk_drop * 0.5,
                            )),
                        );
                        let diag = make_box(brace_len, 55.0, 65.0);
                        local_mesh.append_transformed(
                            &diag,
                            rot * Mat4::from_translation(Vec3::new(
                                r_mid,
                                0.0,
                                elev - brk_drop * 0.5,
                            )) * Mat4::from_rotation_y(-brace_pitch),
                        );
                    }
                }
                let arc_len_m = (f64::from(r_mid) * f64::from(sweep_rad)) / 1000.0;
                let outer_arc_m = (f64::from(r_out) * f64::from(sweep_rad)) / 1000.0;
                let width_m = (*width_mm / 1000.0).max(0.5);
                let area_m2 = arc_len_m * width_m;
                let bracket_wt = (n_brackets as f64) * 58.0 * (width_m / 1.0).clamp(0.65, 1.5);
                let deck_wt = area_m2 * 64.0;
                let guardrail_wt = outer_arc_m * 24.0;
                let wt = (deck_wt + bracket_wt + guardrail_wt).max(65.0);
                (area_m2, wt, arc_len_m * 1000.0)
            };
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight
                    / (if rho > 100.0 {
                        rho
                    } else {
                        CARBON_STEEL_DENSITY_KG_M3
                    }),
                internal_volume_m3: 0.0,
                outer_area_m2: deck_area * 2.6,
                inner_area_m2: 0.0,
                cg_offset_mm: *elevation_mm,
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: unfold_len,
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
        AttachmentKind::Ladder {
            start_elevation_mm,
            end_elevation_mm,
            angle_deg,
            width_mm,
            is_spiral,
            has_safety_cage,
        } => {
            let lad_spec = doc.get_ladder_spec(att.id);
            let z0 = *start_elevation_mm as f32;
            let z1 = (*end_elevation_mm as f32).max(z0 + 500.0);
            let height = z1 - z0;
            let r_shell = parent_radius_mm as f32;
            let r_base = if lad_spec.start_shell_radius_mm > 50.0 {
                lad_spec.start_shell_radius_mm as f32 + 150.0
            } else {
                r_shell + 150.0
            };
            let w = (*width_mm as f32).clamp(350.0, 1000.0);
            let start_ang = (*angle_deg as f32).to_radians();
            let mut local_mesh = CadMesh::default();
            if lad_spec.is_horizontal_vessel {
                // 卧式独立直梯（3270）：在卧式容器局部系下沿 +X 轴竖直爬升至平台，不再沿壳轴躺平
                let z_pos = lad_spec.horiz_z_mm as f32;
                let y_pos = lad_spec.horiz_y_mm as f32;
                let dir_y = if lad_spec.horiz_dir < 0 {
                    -1.0_f32
                } else {
                    1.0_f32
                };
                let x_mid = 0.5 * (z0 + z1);
                for side in [-0.5_f32, 0.5] {
                    let rail = make_box(height, 28.0, 48.0);
                    local_mesh.append_transformed(
                        &rail,
                        Mat4::from_translation(Vec3::new(x_mid, y_pos, z_pos + side * w)),
                    );
                }
                let rungs = ((height / 300.0).floor() as usize).clamp(2, 80);
                for i in 0..=rungs {
                    let rx = z0 + (i as f32) * (height / rungs as f32);
                    let rung = make_box(24.0, 24.0, w);
                    local_mesh.append_transformed(
                        &rung,
                        Mat4::from_translation(Vec3::new(rx, y_pos, z_pos)),
                    );
                }
                if *has_safety_cage && height > 2200.0 {
                    let rot_to_x = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
                    let hoops = (((height - 2100.0) / 1200.0).ceil() as usize).clamp(1, 20);
                    for i in 0..=hoops {
                        let rx = z0 + 2100.0 + (i as f32) * ((height - 2100.0) / hoops as f32);
                        let hoop =
                            make_hollow_frustum(340.0, 360.0, 340.0, 360.0, -18.0, 18.0, 16, false);
                        local_mesh.append_transformed(
                            &hoop,
                            Mat4::from_translation(Vec3::new(rx, y_pos + dir_y * 320.0, z_pos))
                                * rot_to_x,
                        );
                    }
                }
            } else if *is_spiral {
                let steps = ((height / 200.0).ceil() as usize).clamp(4, 120);
                let r_mid = (r_base + w * 0.5).max(500.0);
                // 默认正旋转（由 +X 转 +Y 为逆时针上升）；若显式指明顺时针且指定终点角，改为负向旋转
                let spiral_sign = if lad_spec.has_custom_end_angle && !lad_spec.ccw_spiral {
                    -1.0_f32
                } else {
                    1.0_f32
                };
                let total_arc_rad = if lad_spec.has_custom_end_angle {
                    let end_deg = lad_spec.end_angle_deg as f32;
                    let start_deg = *angle_deg as f32;
                    let raw_deg = if lad_spec.ccw_spiral {
                        (end_deg - start_deg).rem_euclid(360.0)
                    } else {
                        (start_deg - end_deg).rem_euclid(360.0)
                    };
                    let sweep_deg = if raw_deg < 25.0 {
                        raw_deg + 360.0
                    } else {
                        raw_deg
                    };
                    sweep_deg.to_radians()
                } else {
                    (height / (r_mid * 0.825)).min(TAU * 1.5)
                };
                let step_dz = height / steps as f32;
                let step_da = spiral_sign * total_arc_rad / steps as f32;
                let r_outer = r_base + w;
                let outer_chord = (r_outer * step_da.abs()).hypot(step_dz);
                let inner_chord = (r_base * step_da.abs()).hypot(step_dz);
                let slope_sign = spiral_sign;
                let outer_slope = slope_sign * step_dz.atan2((r_outer * step_da.abs()).max(1.0));
                let inner_slope = slope_sign * step_dz.atan2((r_base * step_da.abs()).max(1.0));
                for i in 0..steps {
                    let t = i as f32 / steps as f32;
                    let ang = start_ang + spiral_sign * total_arc_rad * t;
                    let ang_mid = ang + step_da * 0.5;
                    let z = z0 + height * t;
                    let z_mid = z + step_dz * 0.5;
                    let tread = make_box(w, 260.0, 35.0);
                    let xf = Mat4::from_translation(Vec3::new(0.0, 0.0, z))
                        * Mat4::from_rotation_z(ang)
                        * Mat4::from_translation(Vec3::new(r_base + w * 0.5, 0.0, 0.0));
                    local_mesh.append_transformed(&tread, xf);
                    let outer_str = make_box(55.0, outer_chord * 1.06, 160.0);
                    let xf_os = Mat4::from_translation(Vec3::new(0.0, 0.0, z_mid - 40.0))
                        * Mat4::from_rotation_z(ang_mid)
                        * Mat4::from_translation(Vec3::new(r_outer, 0.0, 0.0))
                        * Mat4::from_rotation_x(outer_slope);
                    local_mesh.append_transformed(&outer_str, xf_os);
                    let inner_str = make_box(55.0, inner_chord * 1.06, 160.0);
                    let xf_is = Mat4::from_translation(Vec3::new(0.0, 0.0, z_mid - 40.0))
                        * Mat4::from_rotation_z(ang_mid)
                        * Mat4::from_translation(Vec3::new(r_base, 0.0, 0.0))
                        * Mat4::from_rotation_x(inner_slope);
                    local_mesh.append_transformed(&inner_str, xf_is);
                    for rail_z in [1050.0_f32, 550.0_f32] {
                        let rail = make_box(34.0, outer_chord * 1.06, 34.0);
                        let xf_hr = Mat4::from_translation(Vec3::new(0.0, 0.0, z_mid + rail_z))
                            * Mat4::from_rotation_z(ang_mid)
                            * Mat4::from_translation(Vec3::new(r_outer, 0.0, 0.0))
                            * Mat4::from_rotation_x(outer_slope);
                        local_mesh.append_transformed(&rail, xf_hr);
                    }
                    if i % 3 == 0 {
                        let post = make_box(36.0, 36.0, 1050.0);
                        let xf_p = Mat4::from_translation(Vec3::new(0.0, 0.0, z + 525.0))
                            * Mat4::from_rotation_z(ang)
                            * Mat4::from_translation(Vec3::new(r_outer, 0.0, 0.0));
                        local_mesh.append_transformed(&post, xf_p);
                    }
                    if i % 6 == 0 {
                        let brk_span = r_outer - r_shell;
                        let brk = make_box(brk_span, 60.0, 80.0);
                        let xf_b = Mat4::from_translation(Vec3::new(0.0, 0.0, z - 110.0))
                            * Mat4::from_rotation_z(ang)
                            * Mat4::from_translation(Vec3::new(r_shell + brk_span * 0.5, 0.0, 0.0));
                        local_mesh.append_transformed(&brk, xf_b);
                    }
                }
            } else {
                // 立式直梯 / 跨变径斜壳贴壁斜直梯（C-1201 L4/L8/L11 等跨锥壳梯段从 ld_startod 平滑斜跨至 ld_endod）
                let r_end = if lad_spec.end_shell_radius_mm > 50.0 {
                    lad_spec.end_shell_radius_mm as f32 + 150.0
                } else {
                    r_base
                };
                let dr = r_end - r_base;
                let rail_len = dr.hypot(height);
                let tilt_rad = dr.atan2(height);
                let r_mid = 0.5 * (r_base + r_end);
                let rot = Mat4::from_rotation_z(start_ang);
                for side in [-0.5_f32, 0.5] {
                    let rail = make_box(48.0, 28.0, rail_len);
                    local_mesh.append_transformed(
                        &rail,
                        rot * Mat4::from_translation(Vec3::new(r_mid, side * w, z0 + height * 0.5))
                            * Mat4::from_rotation_y(tilt_rad),
                    );
                }
                let rungs = ((height / 300.0).floor() as usize).clamp(2, 80);
                for i in 0..=rungs {
                    let frac = i as f32 / rungs as f32;
                    let z = z0 + frac * height;
                    let r_cur = r_base + frac * dr;
                    let rung = make_box(24.0, w, 24.0);
                    local_mesh.append_transformed(
                        &rung,
                        rot * Mat4::from_translation(Vec3::new(r_cur, 0.0, z)),
                    );
                }
                if *has_safety_cage && height > 2200.0 {
                    let hoops = (((height - 2100.0) / 1200.0).ceil() as usize).clamp(1, 20);
                    for i in 0..=hoops {
                        let h_frac = (2100.0 + (i as f32) * ((height - 2100.0) / hoops as f32))
                            / height.max(1.0);
                        let z = z0 + h_frac * height;
                        let r_cur = r_base + h_frac * dr;
                        let hoop =
                            make_hollow_frustum(340.0, 360.0, 340.0, 360.0, -18.0, 18.0, 16, false);
                        local_mesh.append_transformed(
                            &hoop,
                            rot * Mat4::from_translation(Vec3::new(r_cur + 320.0, 0.0, z)),
                        );
                    }
                }
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let h_m = f64::from(height) / 1000.0;
            // 校准螺旋盘梯与直梯工程单位重量（对标 Y-101-02 14.72m 踏步净宽 650mm 总重 2095.69 kg -> ~142 kg/m）
            let width_factor = (*width_mm / 650.0).clamp(0.75, 1.45);
            let unit_kg_m = if *is_spiral {
                142.0 * width_factor
            } else if *has_safety_cage {
                38.0
            } else {
                24.0
            };
            let weight = (h_m * unit_kg_m).max(20.0);
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: weight
                    / (if rho > 100.0 {
                        rho
                    } else {
                        CARBON_STEEL_DENSITY_KG_M3
                    }),
                internal_volume_m3: 0.0,
                outer_area_m2: h_m * 1.4,
                inner_area_m2: 0.0,
                cg_offset_mm: 0.5 * (*start_elevation_mm + *end_elevation_mm),
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: f64::from(height),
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
        AttachmentKind::PreWeldClip {
            count,
            latitude_deg,
            clip_width_mm,
            clip_height_mm,
            azimuths_deg,
        } => {
            let r_shell = parent_radius_mm as f32;
            // 指定方位角（高惠「角度表达式」）优先，否则按数量周向均布
            let angles: Vec<f32> = if azimuths_deg.is_empty() {
                let n_uniform = (*count).clamp(2, 48);
                (0..n_uniform)
                    .map(|i| (i as f32 / n_uniform as f32) * TAU)
                    .collect()
            } else {
                azimuths_deg
                    .iter()
                    .take(360)
                    .map(|a| (*a as f32).to_radians())
                    .collect()
            };
            let n = u32::try_from(angles.len()).unwrap_or(u32::MAX);
            let w = (*clip_width_mm as f32).clamp(40.0, 600.0);
            let h = (*clip_height_mm as f32).clamp(40.0, 600.0);
            let lat_rad = (*latitude_deg as f32).clamp(-75.0, 75.0).to_radians();
            let is_sphere = matches!(parent.kind, MainComponentKind::SphereShell { .. });
            let ring_r = if is_sphere {
                r_shell * lat_rad.cos()
            } else {
                r_shell
            };
            let z_pos = if is_sphere {
                r_shell + r_shell * lat_rad.sin()
            } else {
                (parent.kind.axial_advance_mm() as f32) * (0.5 + 0.4 * lat_rad.sin())
            };
            let mut local_mesh = CadMesh::default();
            for &ang in &angles {
                let clip = make_box(w * 0.85, 18.0, h);
                let xf = Mat4::from_translation(Vec3::new(0.0, 0.0, z_pos))
                    * Mat4::from_rotation_z(ang)
                    * Mat4::from_translation(Vec3::new(ring_r + w * 0.42, 0.0, 0.0));
                local_mesh.append_transformed(&clip, xf);
            }
            let mut world_mesh = CadMesh::default();
            world_mesh.append_transformed(&local_mesh, parent_to_world);
            let aabb = world_mesh.compute_aabb();
            scene.total_aabb.union(&aabb);
            let solid_vol = f64::from(n) * (*clip_width_mm * *clip_height_mm * 16.0) / 1e9;
            let weight = solid_vol * rho;
            let cg = aabb.center();
            let props = PhysicalProps {
                weight_kg: weight,
                solid_volume_m3: solid_vol,
                internal_volume_m3: 0.0,
                outer_area_m2: f64::from(n) * (*clip_width_mm * *clip_height_mm * 2.0) / 1e6,
                inner_area_m2: 0.0,
                cg_offset_mm: f64::from(z_pos),
                cg_world_mm: [f64::from(cg.x), f64::from(cg.y), f64::from(cg.z)],
                unfold_length_mm: *clip_width_mm,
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
        _ => {
            process::build_process_attachment(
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
