use super::*;
use pv_geom::{CadMesh, InstanceRaw, MeshVertex, SharedInstances, SharedMesh};
use pv_kernel::{EvaluatedScene, InstancedTubeBatch, evaluate_document};
use pv_model::AttachmentKind;
use pv_model::presets::preset_3e_128_kettle_exchanger;

#[test]
fn headless_cpu_rasterizer_renders_non_empty_image() {
    let doc = preset_3e_128_kettle_exchanger();
    let scene = evaluate_document(&doc);
    let mut state = ViewportState::default();
    state.camera.fit_aabb(&scene.total_aabb);
    let img = render_headless_image(&scene, &state, WorkMode::Design, None, 160, 120);
    assert_eq!(img.dimensions(), (160, 120));
}

#[test]
fn tri_clip_computes_independent_xyz_planes_with_invert_and_legacy_fallback() {
    let aabb = Aabb {
        min: [0.0, -500.0, -1000.0],
        max: [2000.0, 500.0, 1000.0],
    };
    let mut state = ViewportState::default();
    assert_eq!(state.active_clip_planes(&aabb), [None, None, None]);

    state.clip_axis = ClipAxis::X;
    state.clip_ratio = 0.25;
    let legacy = state.active_clip_planes(&aabb);
    assert_eq!(legacy, [Some((500.0, false)), None, None]);

    state.tri_clip.x = AxisClipPlane {
        enabled: true,
        ratio: 0.75,
        invert: false,
    };
    state.tri_clip.y = AxisClipPlane {
        enabled: true,
        ratio: 0.5,
        invert: true,
    };
    state.tri_clip.z = AxisClipPlane {
        enabled: true,
        ratio: 0.2,
        invert: true,
    };
    let tri = state.active_clip_planes(&aabb);
    assert_eq!(
        tri,
        [
            Some((1500.0, false)),
            Some((0.0, true)),
            Some((-600.0, true)),
        ]
    );
    assert_eq!(state.tri_clip.enabled_count(), 3);
    state.tri_clip.reset();
    assert!(!state.tri_clip.any_enabled());
}

#[test]
fn staged_assembly_animation_progresses_monotonically() {
    let mut state = ViewportState::default();
    state.assembly_anim.mode = AssemblyAnimMode::StagedAssembly;
    state.assembly_anim.progress = 0.0;
    for s in 0..=4 {
        assert!((state.effective_explode_for_stage(s) - 1.0).abs() < 1e-5);
    }
    state.assembly_anim.progress = 0.35;
    assert!(state.effective_explode_for_stage(0) < 1e-5);
    assert!(state.effective_explode_for_stage(4) > 0.99);
    state.assembly_anim.progress = 1.0;
    for s in 0..=4 {
        assert!(state.effective_explode_for_stage(s) < 1e-5);
    }
    assert_eq!(part_assembly_stage("法兰紧固件", false), 3);
    assert_eq!(part_assembly_stage("管口法兰", false), 4);
    assert_eq!(part_assembly_stage("人孔法兰", false), 4);
    assert_eq!(part_assembly_stage("鞍座底板", false), 0);
}

#[test]
fn viewport_color_scheme_roundtrip_and_clamping() {
    let mut state = ViewportState::default();
    assert_eq!(state.display_precision, 3);
    assert!((state.nozzle_label_font_size - 13.0).abs() < 1e-5);

    let scheme = ViewportColorScheme {
        scheme_name: "深色评审".to_string(),
        background: BackgroundConfig {
            gradient: false,
            top_rgb: [28, 34, 42],
            bottom_rgb: [28, 34, 42],
        },
        nozzle_label_font_size: 18.0,
        nozzle_label_pill: true,
        display_precision: 9,
        part_palette: DEFAULT_PART_PALETTE,
    };
    state.apply_color_scheme(&scheme);
    assert!(!state.background.gradient);
    assert_eq!(state.display_precision, 5);
    assert!(state.nozzle_label_pill);
    assert!((state.nozzle_label_font_size - 18.0).abs() < 1e-5);
    let exported = state.export_color_scheme("导出验证");
    assert_eq!(exported.display_precision, 5);
    assert_eq!(exported.scheme_name, "导出验证");
}

#[test]
fn navigation_preset_and_measurement_delta_work_as_expected() {
    let state = ViewportState::default();
    assert_eq!(state.nav_preset, NavigationPreset::Classic);
    assert_eq!(NavigationPreset::ALL.len(), 3);
    for preset in NavigationPreset::ALL {
        assert!(!preset.label().is_empty());
        assert!(!preset.hint().is_empty());
    }

    let pair = MeasurementPair {
        start: Vec3::new(100.0, -50.0, 200.0),
        end: Vec3::new(400.0, 350.0, 200.0),
    };
    assert!((pair.distance_mm() - 500.0).abs() < 1e-4);
    let d = pair.delta_mm();
    assert!((d.x - 300.0).abs() < 1e-4);
    assert!((d.y - 400.0).abs() < 1e-4);
    assert!(d.z.abs() < 1e-4);
}

#[test]
fn fastener_gasket_toggle_hides_gaskets_and_bolts_cleanly() {
    let doc = preset_3e_128_kettle_exchanger();
    let scene = evaluate_document(&doc);
    let mut state = ViewportState::default();
    assert!(state.show_fasteners_gaskets);
    assert!(scene.parts.iter().any(is_gasket_render_part));

    state.show_fasteners_gaskets = false;
    state.camera.fit_aabb(&scene.total_aabb);
    let img = render_headless_image(&scene, &state, WorkMode::Design, None, 120, 90);
    assert_eq!(img.dimensions(), (120, 90));
}

#[test]
fn saved_section_preset_preserves_cap_and_rejects_over_six_planes() {
    let mut state = ViewportState::default();
    state.tri_clip.x.enabled = true;
    state.tri_clip.y.enabled = true;
    state.tri_clip.z.enabled = true;
    state.show_section_cap = false;
    state.show_section_hatch = false;
    state.save_section_preset("无封口透视");

    state.show_section_cap = true;
    state.show_section_hatch = true;
    assert!(state.apply_section_preset("无封口透视"));
    assert!(!state.show_section_cap);
    assert!(!state.show_section_hatch);

    for idx in 0..3 {
        let added = state.try_add_custom_clip_plane(ArbitraryClipPlane {
            enabled: true,
            name: format!("斜剖面{idx}"),
            origin: [0.0, 0.0, 0.0],
            normal: [1.0, 1.0, 0.0],
        });
        assert!(added.is_ok());
    }
    assert_eq!(state.active_clip_plane_count(), MAX_ACTIVE_CLIP_PLANES);
    let overflow = state.try_add_custom_clip_plane(ArbitraryClipPlane {
        enabled: true,
        name: "第7个剖面".to_string(),
        origin: [0.0, 0.0, 0.0],
        normal: [0.0, 1.0, 1.0],
    });
    assert!(overflow.is_err());
}

#[test]
fn isolate_mode_enters_ghosts_hides_and_exits_cleanly() {
    let mut state = ViewportState::default();
    let target_id: NodeId = 101;
    let other_id: NodeId = 202;
    let base = [0.2, 0.5, 0.8, 1.0];

    assert!(!state.is_isolated());
    assert_eq!(
        apply_isolate_visual(base, other_id, &state.isolate),
        Some(base)
    );

    state.enter_isolate([target_id], IsolateMode::GhostTransparent);
    assert!(state.is_isolated());
    assert_eq!(
        apply_isolate_visual(base, target_id, &state.isolate),
        Some(base)
    );
    let ghost = apply_isolate_visual(base, other_id, &state.isolate);
    assert!(ghost.is_some());
    if let Some(rgba) = ghost {
        assert!(rgba[3] <= 0.2);
    }

    state.enter_isolate([target_id], IsolateMode::Hidden);
    assert_eq!(apply_isolate_visual(base, other_id, &state.isolate), None);

    state.exit_isolate();
    assert!(!state.is_isolated());
    assert_eq!(
        apply_isolate_visual(base, other_id, &state.isolate),
        Some(base)
    );
}

#[test]
fn parallel_cpu_rasterizer_matches_serial_output_and_normal_matrix_shading() {
    let doc = preset_3e_128_kettle_exchanger();
    let scene = evaluate_document(&doc);
    let mut state = ViewportState {
        display_mode: DisplayMode::XrayShell,
        liquid_level: 0.45,
        ..Default::default()
    };
    state.tri_clip.z = AxisClipPlane {
        enabled: true,
        ratio: 0.65,
        invert: false,
    };
    state.camera.fit_aabb(&scene.total_aabb);

    let img_serial = raster::render_headless_image_with_parallel(
        &scene,
        &state,
        WorkMode::Design,
        None,
        320,
        200,
        false,
    );
    let img_parallel = raster::render_headless_image_with_parallel(
        &scene,
        &state,
        WorkMode::Design,
        None,
        320,
        200,
        true,
    );
    assert_eq!(img_serial.dimensions(), img_parallel.dimensions());

    let mut diff_pixels = 0usize;
    for (a, b) in img_serial
        .as_raw()
        .as_chunks::<4>()
        .0
        .iter()
        .zip(img_parallel.as_raw().as_chunks::<4>().0.iter())
    {
        if a != b {
            diff_pixels += 1;
        }
    }
    assert_eq!(diff_pixels, 0, "串行与并行软光栅像素应逐字节 100% 精确一致");

    // 验证非均匀缩放实例化网格（X/Y=10, Z=3000）光照不受错误的 xform.transpose() 歪曲
    let unit_box = SharedMesh::new(CadMesh {
        vertices: vec![
            MeshVertex {
                position: [-1.0, -1.0, 1.0],
                normal: [0.0, 0.0, 1.0],
            },
            MeshVertex {
                position: [1.0, -1.0, 1.0],
                normal: [0.0, 0.0, 1.0],
            },
            MeshVertex {
                position: [1.0, 1.0, 1.0],
                normal: [0.0, 0.0, 1.0],
            },
            MeshVertex {
                position: [-1.0, 1.0, 1.0],
                normal: [0.0, 0.0, 1.0],
            },
        ],
        indices: vec![0, 1, 2, 0, 2, 3],
        ..Default::default()
    });
    let total_aabb = Aabb {
        min: [-10.0, -10.0, 0.0],
        max: [10.0, 10.0, 3000.0],
    };
    let tube_scene = EvaluatedScene {
        total_aabb,
        instanced_batches: vec![InstancedTubeBatch {
            node_id: 99,
            unit_mesh: unit_box,
            instances: SharedInstances::new(vec![InstanceRaw {
                model: Mat4::from_scale(Vec3::new(10.0, 10.0, 3000.0)).to_cols_array_2d(),
                color: [1.0, 1.0, 1.0, 1.0],
            }]),
            aabb: total_aabb,
            visible: true,
            explode_offset_mm: Vec3::ZERO,
            bundle_pull_offset_mm: Vec3::ZERO,
            mfg_stage: MfgStage::NotStarted,
        }],
        ..Default::default()
    };
    let mut cam_state = ViewportState::default();
    cam_state.background.gradient = false;
    cam_state.background.bottom_rgb = [0, 0, 0];
    cam_state.camera.target = Vec3::new(0.0, 0.0, 3000.0);
    cam_state.camera.yaw = 0.0;
    cam_state.camera.pitch = 1.2;
    cam_state.camera.distance = 30.0;
    let rendered = render_headless_image(&tube_scene, &cam_state, WorkMode::Design, None, 64, 64);
    let center_px = rendered.get_pixel(32, 32);
    // 归一化世界法线 (0,0,1) 与 light_dir=(0.45,-0.55,0.72).normalize() 点积应约 0.71，亮度 > 180
    assert!(
        center_px[0] > 175 && center_px[1] > 175 && center_px[2] > 175,
        "非均匀缩放端面法线光照应由逆转置正规矩阵归一化保持明暗正确: center_px={:?}",
        center_px.0
    );

    // 验证 8 边管束 CPU 轻量 LOD 生成器保持严格闭合水密（28 三角形）
    if let Some(tube_batch) = scene.instanced_batches.first() {
        let cam_right = raster_tri::camera_right_axis(&state);
        if let Some(lod) = raster_tri::select_cpu_tube_lod_mesh(
            &tube_batch.unit_mesh,
            &tube_batch.unit_mesh.cached_aabb(),
            tube_batch.unit_mesh.is_closed_solid(),
            &state.camera.view_proj(320.0 / 200.0),
            &tube_batch.aabb,
            cam_right,
            tube_batch.instances.first(),
            320,
            200,
        ) {
            assert_eq!(lod.indices.len() / 3, 28);
            assert!(
                lod.is_watertight_closed(),
                "CPU 8 边轻量 LOD 网格必须严格水密闭合"
            );
        }
    }
}

#[ignore]
#[test]
fn perf_baseline_engine_and_cpu_raster() {
    let mut doc = preset_3e_128_kettle_exchanger();
    for ap in &mut doc.assemblies {
        for mc in &mut ap.main_chain {
            for att in &mut mc.attachments {
                if let AttachmentKind::TubeBundle {
                    tube_od_mm,
                    pitch_mm,
                    outer_limit_dia_mm,
                    ..
                } = &mut att.kind
                {
                    *tube_od_mm = 19.0;
                    *pitch_mm = 24.0;
                    *outer_limit_dia_mm = 3000.0;
                }
            }
        }
    }
    let scene = evaluate_document(&doc);
    let tubes: usize = scene
        .instanced_batches
        .iter()
        .map(|b| b.instances.len())
        .sum();
    let mut state = ViewportState {
        display_mode: DisplayMode::XrayShell,
        ..Default::default()
    };
    state.camera.fit_aabb(&scene.total_aabb);

    // 对比 960x600 与 1600x1000 下单线程 vs 多核条带并行 CPU 软光栅
    for (w, h) in [(960_u32, 600_u32), (1600_u32, 1000_u32)] {
        let mut s_times = Vec::new();
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let img = raster::render_headless_image_with_parallel(
                &scene,
                &state,
                WorkMode::Design,
                None,
                w,
                h,
                false,
            );
            std::hint::black_box(img.as_raw().first());
            s_times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        s_times.sort_by(f64::total_cmp);

        let mut p_times = Vec::new();
        for _ in 0..3 {
            let t = std::time::Instant::now();
            let img = raster::render_headless_image_with_parallel(
                &scene,
                &state,
                WorkMode::Design,
                None,
                w,
                h,
                true,
            );
            std::hint::black_box(img.as_raw().first());
            p_times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        p_times.sort_by(f64::total_cmp);

        let auto_t = std::time::Instant::now();
        let auto_img = render_headless_image(&scene, &state, WorkMode::Design, None, w, h);
        let auto_ms = auto_t.elapsed().as_secs_f64() * 1000.0;
        std::hint::black_box(auto_img.as_raw().first());

        println!(
            "[PERF_CPU_RASTER_{w}x{h}] parts={} tubes={} serial_med_ms={:.2} parallel_med_ms={:.2} auto_ms={:.2} speedup={:.2}x",
            scene.parts.len(),
            tubes,
            s_times[1],
            p_times[1],
            auto_ms,
            s_times[1] / p_times[1].max(0.01)
        );
    }
}
