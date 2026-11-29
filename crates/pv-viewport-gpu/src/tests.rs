use super::*;
use crate::buffers::{FrameUniforms, PartUniforms, compute_render_key};
use crate::pipelines::{
    ClipClass, build_instanced_lod_mesh, classify_aabb_vs_planes, frustum_intersects_aabb,
};
use pv_geom::{Aabb, InstanceRaw, MeshVertex, PhysicalProps};

/// 共享单实例离屏 GPU 测试设备（对标 SolidCraft #13395，避免并行测试重复创建 Metal/Vulkan Device）
fn shared_test_gpu() -> Option<&'static (wgpu::Adapter, wgpu::Device, wgpu::Queue)> {
    static GPU: std::sync::OnceLock<Option<(wgpu::Adapter, wgpu::Device, wgpu::Queue)>> =
        std::sync::OnceLock::new();
    GPU.get_or_init(|| {
        let instance = wgpu::Instance::default();
        let adapter = pollster_block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: None,
            force_fallback_adapter: false,
            ..Default::default()
        }))
        .ok()?;
        let (device, queue) =
            pollster_block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).ok()?;
        Some((adapter, device, queue))
    })
    .as_ref()
}

fn readback_rgba(device: &wgpu::Device, queue: &wgpu::Queue, res: &GpuCadResources) -> Vec<u8> {
    let Some(target) = &res.target else {
        return Vec::new();
    };
    let [w, h] = target.size;
    let bytes_per_row = w * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_row = bytes_per_row.div_ceil(align) * align;
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("gpu_test_readback"),
        size: u64::from(padded_row) * u64::from(h),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut copy_enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("gpu_test_copy"),
    });
    copy_enc.copy_texture_to_buffer(
        target.resolve_color_tex.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_row),
                rows_per_image: Some(h),
            },
        },
        wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(copy_enc.finish()));
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
    assert!(matches!(rx.recv(), Ok(Ok(()))));
    let mapped_res = slice.get_mapped_range();
    assert!(mapped_res.is_ok());
    let mut tight = Vec::with_capacity((bytes_per_row * h) as usize);
    if let Ok(mapped) = mapped_res {
        for row in 0..h as usize {
            let off = row * padded_row as usize;
            tight.extend_from_slice(&mapped[off..off + bytes_per_row as usize]);
        }
    }
    staging.unmap();
    tight
}

/// 把 RGBA8 像素编码为 PNG 字节流（8-bit RGBA，像素行过滤 None，deflate 仅用 stored 非压缩块）。
///
/// 刻意不引入 `image` 依赖：体积换零依赖，仅供测试夹具与黄金图基线读写
/// （配合 [`read_uncompressed_rgba_png`]）。
fn encode_uncompressed_rgba_png(out: &mut Vec<u8>, w: u32, h: u32, rgba: &[u8]) {
    fn crc32(bytes: &[u8]) -> u32 {
        let mut crc = 0xffff_ffff_u32;
        for &b in bytes {
            crc ^= u32::from(b);
            for _ in 0..8 {
                let mask = (crc & 1).wrapping_neg();
                crc = (crc >> 1) ^ (0xedb8_8320 & mask);
            }
        }
        !crc
    }
    fn write_chunk(out: &mut Vec<u8>, kind: [u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let start = out.len();
        out.extend_from_slice(&kind);
        out.extend_from_slice(data);
        let c = crc32(&out[start..]);
        out.extend_from_slice(&c.to_be_bytes());
    }
    let raw_stride = (w as usize) * 4 + 1;
    let mut scanlines = Vec::with_capacity(raw_stride * (h as usize));
    for row in rgba.chunks_exact((w as usize) * 4).take(h as usize) {
        scanlines.push(0); // filter None
        scanlines.extend_from_slice(row);
    }
    let mut zlib = Vec::with_capacity(scanlines.len() + 64);
    zlib.extend_from_slice(&[0x78, 0x01]);
    let mut s1 = 1_u32;
    let mut s2 = 0_u32;
    for &b in &scanlines {
        s1 = (s1 + u32::from(b)) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    let mut pos = 0;
    while pos < scanlines.len() {
        let end = (pos + 65535).min(scanlines.len());
        let final_blk = u8::from(end == scanlines.len());
        let len = (end - pos) as u16;
        zlib.push(final_blk);
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(&scanlines[pos..end]);
        pos = end;
    }
    zlib.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());

    out.reserve(zlib.len() + 64);
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]); // 8-bit RGBA
    write_chunk(out, *b"IHDR", &ihdr);
    write_chunk(out, *b"IDAT", &zlib);
    write_chunk(out, *b"IEND", &[]);
}

/// 把 RGBA8 像素写为 PNG 文件（像素行过滤 None，deflate 仅用 stored 非压缩块，零依赖）
fn write_uncompressed_rgba_png(path: &std::path::Path, w: u32, h: u32, rgba: &[u8]) {
    let mut png = Vec::new();
    encode_uncompressed_rgba_png(&mut png, w, h, rgba);
    let _ = std::fs::write(path, png);
}

/// 解析 [`encode_uncompressed_rgba_png`] 写出的 PNG（8-bit RGBA、行过滤 None、stored 非压缩块）。
///
/// 黄金图基线只由本夹具生成，故只支持这一种子集：遇到压缩块、其他位深 / 色彩类型 /
/// 行过滤器或截断数据一律返回 `Err`，绝不 panic。
fn read_uncompressed_rgba_png(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a];
    fn be_u32(bytes: &[u8], at: usize, what: &str) -> Result<u32, String> {
        let slice = bytes
            .get(at..at + 4)
            .ok_or_else(|| format!("PNG {what} 越界"))?;
        Ok(u32::from_be_bytes([slice[0], slice[1], slice[2], slice[3]]))
    }

    let mut cursor = bytes
        .strip_prefix(PNG_SIGNATURE.as_slice())
        .ok_or("不是 PNG 文件")?;
    let mut size: Option<(u32, u32)> = None;
    let mut zlib = Vec::new();
    loop {
        let len = be_u32(cursor, 0, "块长度")? as usize;
        let kind = cursor.get(4..8).ok_or("PNG 块类型越界")?;
        let data = cursor.get(8..8 + len).ok_or("PNG 块数据越界")?;
        match kind {
            b"IHDR" => {
                if len != 13 {
                    return Err(format!("PNG IHDR 长度异常: {len}"));
                }
                let (bit_depth, color_type) = (data[8], data[9]);
                if bit_depth != 8 || color_type != 6 {
                    return Err(format!(
                        "仅支持 8-bit RGBA 基线，实际位深 {bit_depth} / 色彩类型 {color_type}"
                    ));
                }
                size = Some((be_u32(data, 0, "宽度")?, be_u32(data, 4, "高度")?));
            }
            b"IDAT" => zlib.extend_from_slice(data),
            b"IEND" => break,
            _ => {}
        }
        cursor = cursor.get(8 + len + 4..).ok_or("PNG 块 CRC 越界")?;
    }
    let (w, h) = size.ok_or("PNG 缺少 IHDR")?;

    // zlib 流：2 字节头 + 若干 stored 块（块头 1 字节 BFINAL/BTYPE + LEN 2 字节 + NLEN 2 字节 + 数据）+ 4 字节 adler32
    let mut at = 2_usize;
    let mut raw = Vec::new();
    loop {
        let header = zlib.get(at..at + 5).ok_or("PNG zlib 流越界")?;
        if (header[0] >> 1) & 0b11 != 0 {
            return Err("仅支持 stored 非压缩 deflate 块".to_string());
        }
        let len = u16::from_le_bytes([header[1], header[2]]) as usize;
        let start = at + 5;
        raw.extend_from_slice(zlib.get(start..start + len).ok_or("PNG zlib 块越界")?);
        at = start + len;
        if header[0] & 1 != 0 {
            break;
        }
    }

    let stride = w as usize * 4 + 1;
    if raw.len() != stride * h as usize {
        return Err(format!(
            "PNG 像素数据长度异常: {} != {stride}×{h}",
            raw.len()
        ));
    }
    let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
    for line in raw.chunks_exact(stride) {
        if line[0] != 0 {
            return Err(format!("不支持的 PNG 行过滤器 {}", line[0]));
        }
        rgba.extend_from_slice(&line[1..]);
    }
    Ok((w, h, rgba))
}

/// 统计超出容差的像素数：任一 RGB 通道差值大于 `tolerance` 即计为超差；
/// 两图长度不一致时全部像素计为超差
fn count_pixels_beyond_tolerance(current: &[u8], baseline: &[u8], tolerance: u8) -> usize {
    if current.len() != baseline.len() {
        return baseline.len().div_ceil(4).max(current.len().div_ceil(4));
    }
    current
        .as_chunks::<4>()
        .0
        .iter()
        .zip(baseline.as_chunks::<4>().0)
        .filter(|(cur, base)| {
            cur[0].abs_diff(base[0]) > tolerance
                || cur[1].abs_diff(base[1]) > tolerance
                || cur[2].abs_diff(base[2]) > tolerance
        })
        .count()
}

#[test]
fn uncompressed_png_encoder_and_reader_roundtrip() -> Result<(), String> {
    // 同时覆盖单 stored 块（小图）与跨 3 个 stored 块（> 131070 字节，同黄金图基线规模）
    for (w, h) in [(5_u32, 3_u32), (256, 192)] {
        let rgba: Vec<u8> = (0..w * h * 4).map(|i| (i * 37 % 251) as u8).collect();

        let mut encoded = Vec::new();
        encode_uncompressed_rgba_png(&mut encoded, w, h, &rgba);
        assert!(
            encoded.starts_with(b"\x89PNG\r\n\x1a\n"),
            "必须写出 PNG 签名"
        );
        let (rw, rh, decoded) = read_uncompressed_rgba_png(&encoded)?;
        assert_eq!((rw, rh), (w, h), "解码尺寸必须与编码一致");
        assert_eq!(decoded, rgba, "非压缩 PNG 编解码必须逐字节往返一致");
    }

    let (w, h) = (5_u32, 3_u32);
    let mut encoded = Vec::new();
    encode_uncompressed_rgba_png(&mut encoded, w, h, &[7_u8; 60]);

    // 截断 / 非 PNG / 篡改块类型或色彩类型的输入必须返回 Err 而非 panic
    assert!(read_uncompressed_rgba_png(b"not a png at all").is_err());
    let half = &encoded[..encoded.len() / 2];
    assert!(
        read_uncompressed_rgba_png(half).is_err(),
        "截断的 PNG 必须报错"
    );
    // IHDR 数据位于第 16..29 字节：第 24 字节为位深、第 25 字节为色彩类型
    let mut wrong_color_type = encoded.clone();
    wrong_color_type[25] = 2; // RGB（无 Alpha）
    assert!(read_uncompressed_rgba_png(&wrong_color_type).is_err());
    let mut wrong_chunk_kind = encoded.clone();
    wrong_chunk_kind[37] = b'X'; // IDAT 块类型被改写 → 无像素数据
    assert!(read_uncompressed_rgba_png(&wrong_chunk_kind).is_err());
    Ok(())
}

#[test]
fn pixel_tolerance_count_ignores_small_drift_but_catches_real_changes() {
    let base = vec![100, 150, 200, 255, 10, 20, 30, 255];
    // 仅 Alpha 通道不同不计超差；RGB 各通道差值 ≤ 容差不计超差
    let drift = vec![108, 142, 208, 0, 18, 12, 22, 255];
    assert_eq!(count_pixels_beyond_tolerance(&drift, &base, 8), 0);
    // 任一通道超出容差才计超差
    let changed = vec![109, 150, 200, 255, 10, 20, 39, 255];
    assert_eq!(count_pixels_beyond_tolerance(&changed, &base, 8), 2);
    assert_eq!(count_pixels_beyond_tolerance(&changed, &base, 9), 0);
    // 长度不一致（尺寸变了）全部计为超差
    assert_eq!(count_pixels_beyond_tolerance(&base[..4], &base, 8), 2);
    assert_eq!(count_pixels_beyond_tolerance(&base, &base, 0), 0);
}

#[test]
fn uniforms_match_wgsl_16byte_alignment() {
    assert_eq!(size_of::<FrameUniforms>() % 16, 0);
    assert_eq!(size_of::<PartUniforms>() % 16, 0);
}

#[test]
fn mesh_watertight_check_distinguishes_closed_box_from_open_sheet() {
    let tet_verts = vec![
        MeshVertex {
            position: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, -1.0],
        },
        MeshVertex {
            position: [10.0, 0.0, 0.0],
            normal: [0.0, 0.0, -1.0],
        },
        MeshVertex {
            position: [0.0, 10.0, 0.0],
            normal: [0.0, 0.0, -1.0],
        },
        MeshVertex {
            position: [0.0, 0.0, 10.0],
            normal: [0.0, 0.0, 1.0],
        },
    ];
    let tet_closed = pv_geom::SharedMesh::new(pv_geom::CadMesh {
        vertices: tet_verts.clone(),
        indices: vec![0, 2, 1, 0, 1, 3, 1, 2, 3, 2, 0, 3],
        ..Default::default()
    });
    assert!(tet_closed.is_closed_solid());

    let tet_open = pv_geom::SharedMesh::new(pv_geom::CadMesh {
        vertices: tet_verts,
        indices: vec![0, 1, 3, 1, 2, 3, 2, 0, 3],
        ..Default::default()
    });
    assert!(!tet_open.is_closed_solid());
}

#[test]
fn frustum_culling_accepts_center_and_rejects_far_offscreen() {
    let cam = pv_viewport::OrbitCamera::default();
    let vp = cam.view_proj(16.0 / 9.0);

    let visible = Aabb {
        min: [-200.0, -200.0, -200.0],
        max: [200.0, 200.0, 200.0],
    };
    let offscreen = Aabb {
        min: [50_000.0, 50_000.0, 50_000.0],
        max: [50_500.0, 50_500.0, 50_500.0],
    };
    assert!(frustum_intersects_aabb(&vp, &visible));
    assert!(!frustum_intersects_aabb(&vp, &offscreen));
}

#[test]
fn clip_class_separates_culled_uncut_and_straddling() {
    let aabb = Aabb {
        min: [100.0, -50.0, -50.0],
        max: [200.0, 50.0, 50.0],
    };
    assert_eq!(classify_aabb_vs_planes(&aabb, &[]), ClipClass::Uncut);
    assert_eq!(
        classify_aabb_vs_planes(&aabb, &[[1.0, 0.0, 0.0, 50.0]]),
        ClipClass::Culled
    );
    assert_eq!(
        classify_aabb_vs_planes(&aabb, &[[1.0, 0.0, 0.0, 300.0]]),
        ClipClass::Uncut
    );
    assert_eq!(
        classify_aabb_vs_planes(&aabb, &[[1.0, 0.0, 0.0, 150.0]]),
        ClipClass::Straddling
    );
}

#[test]
fn isolate_mode_invalidates_render_key_and_oom_clamps_target() {
    let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
    let scene = pv_kernel::evaluate_document(&doc);
    let mut vp = ViewportState::default();
    let clip_eqs = vp.active_clip_equations(&scene.total_aabb);
    let key_normal = compute_render_key(
        &scene,
        [800, 600],
        2.0,
        &vp,
        WorkMode::Design,
        None,
        &clip_eqs,
    );

    if let Some(first_part) = scene.parts.first() {
        vp.enter_isolate(
            [first_part.node_id],
            pv_viewport::IsolateMode::GhostTransparent,
        );
        let key_ghost = compute_render_key(
            &scene,
            [800, 600],
            2.0,
            &vp,
            WorkMode::Design,
            None,
            &clip_eqs,
        );
        assert_ne!(key_normal, key_ghost, "进入幽灵隔离态应使静态帧指纹失效");

        vp.enter_isolate([first_part.node_id], pv_viewport::IsolateMode::Hidden);
        let key_hidden = compute_render_key(
            &scene,
            [800, 600],
            2.0,
            &vp,
            WorkMode::Design,
            None,
            &clip_eqs,
        );
        assert_ne!(key_ghost, key_hidden, "切换隐藏隔离态应使静态帧指纹失效");

        vp.exit_isolate();
        let key_restored = compute_render_key(
            &scene,
            [800, 600],
            2.0,
            &vp,
            WorkMode::Design,
            None,
            &clip_eqs,
        );
        assert_eq!(key_normal, key_restored, "退出隔离态后帧指纹应精确还原");
    }

    if let Some((adapter, device, _queue)) = shared_test_gpu() {
        let mut res =
            GpuCadResources::new_with_adapter(adapter, device, wgpu::TextureFormat::Bgra8Unorm);
        res.oom_downgraded.store(true, Ordering::Relaxed);
        res.ensure_target(device, 3840, 2160);
        if let Some(target) = &res.target {
            assert!(target.size[0] <= 1280 && target.size[1] <= 1280);
        }
    }
}

#[test]
fn mesh_uid_buffer_pool_prevents_aba_stale_reuse() {
    let Some((adapter, device, _queue)) = shared_test_gpu() else {
        return;
    };
    let mut res =
        GpuCadResources::new_with_adapter(adapter, device, wgpu::TextureFormat::Bgra8Unorm);

    let make_scene = |rev: u64, size: f32| -> EvaluatedScene {
        let mut s = EvaluatedScene {
            revision: rev,
            ..Default::default()
        };
        let mesh = pv_geom::SharedMesh::new(pv_geom::CadMesh {
            vertices: vec![
                MeshVertex {
                    position: [0.0, 0.0, 0.0],
                    normal: [0.0, 0.0, 1.0],
                },
                MeshVertex {
                    position: [size, 0.0, 0.0],
                    normal: [0.0, 0.0, 1.0],
                },
                MeshVertex {
                    position: [0.0, size, 0.0],
                    normal: [0.0, 0.0, 1.0],
                },
            ],
            indices: vec![0, 1, 2],
            ..Default::default()
        });
        s.parts.push(pv_kernel::RenderPart {
            node_id: 1,
            sub_part_key: None,
            name: "测试片".to_string(),
            type_label: "壳体".to_string(),
            spec: String::new(),
            is_shell: true,
            mesh,
            visual: pv_model::PartVisual::default(),
            mfg_stage: pv_model::MfgStage::NotStarted,
            explode_offset_mm: Vec3::ZERO,
            bundle_pull_offset_mm: Vec3::ZERO,
            aabb: Aabb::empty(),
            props: PhysicalProps::default(),
            nozzle_label: None,
        });
        s
    };

    let s1 = make_scene(1, 100.0);
    res.sync_scene_buffers(device, &s1);
    let uid1 = res.cached_parts.first().map(|p| p.mesh_uid);
    let rebuilds_1 = res.last_frame_stats().buffer_rebuilds;

    // 释放 s1 并立刻按相同堆格局构造全新 SharedMesh：uid 单调递增绝不会因堆地址重合而误复用旧 GPU Buffer
    drop(s1);
    let s2 = make_scene(2, 500.0);
    res.sync_scene_buffers(device, &s2);
    let uid2 = res.cached_parts.first().map(|p| p.mesh_uid);
    let rebuilds_2 = res.last_frame_stats().buffer_rebuilds;

    assert!(uid1.is_some() && uid2.is_some());
    assert_ne!(
        uid1, uid2,
        "新建 SharedMesh 必须分配全新单调 uid 避免 ABA 碰撞"
    );
    assert!(rebuilds_2 > rebuilds_1, "不同 uid 的网格不能误命中旧缓存池");
}

#[test]
fn headless_wgpu_shader_and_stencil_section_cap_render_cleanly() {
    let Some((adapter, device, queue)) = shared_test_gpu() else {
        return;
    };

    let mut res =
        GpuCadResources::new_with_adapter(adapter, device, wgpu::TextureFormat::Bgra8Unorm);
    assert!(res.sample_count() == 4 || res.sample_count() == 1);
    let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
    let scene = pv_kernel::evaluate_document(&doc);
    let mut vp = ViewportState::default();
    vp.camera.fit_aabb(&scene.total_aabb);
    vp.tri_clip.x = pv_viewport::AxisClipPlane {
        enabled: true,
        ratio: 0.5,
        invert: false,
    };
    vp.tri_clip.y = pv_viewport::AxisClipPlane {
        enabled: true,
        ratio: 0.5,
        invert: false,
    };
    vp.show_section_cap = true;
    vp.show_section_hatch = true;
    vp.show_silhouettes = true;

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("gpu_smoke_test"),
    });
    res.render_offscreen(
        device,
        queue,
        &mut encoder,
        &scene,
        &vp,
        WorkMode::Design,
        None,
        [128, 128],
        2.0,
    );
    queue.submit(Some(encoder.finish()));
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
    assert!(res.last_frame_stats().draw_calls > 0);

    // 第 2 帧完全相同状态应直接命中静态帧指纹缓存（0 DrawCall）
    let mut enc2 = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("gpu_cache_hit_test"),
    });
    res.render_offscreen(
        device,
        queue,
        &mut enc2,
        &scene,
        &vp,
        WorkMode::Design,
        None,
        [128, 128],
        2.0,
    );
    assert_eq!(res.last_frame_stats().draw_calls, 0);

    let render_and_read = |res: &mut GpuCadResources, vp_ref: &ViewportState, label: &str| {
        let mut enc =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some(label) });
        res.render_offscreen(
            device,
            queue,
            &mut enc,
            &scene,
            vp_ref,
            WorkMode::Design,
            None,
            [128, 128],
            2.0,
        );
        queue.submit(Some(enc.finish()));
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        readback_rgba(device, queue, res)
    };

    let px_diff_count = |a: &[u8], b: &[u8]| -> usize {
        a.as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0.iter())
            .filter(|(pa, pb)| {
                pa[0].abs_diff(pb[0]) > 4 || pa[1].abs_diff(pb[1]) > 4 || pa[2].abs_diff(pb[2]) > 4
            })
            .count()
    };

    vp.camera.yaw += 0.25;
    let px_dual_cap = render_and_read(&mut res, &vp, "gpu_dual_section_cap");
    assert!(res.last_frame_stats().draw_calls > 0);

    let mut vp_single = vp.clone();
    vp_single.tri_clip.y.enabled = false;
    let px_single_cap = render_and_read(&mut res, &vp_single, "gpu_single_section_cap");

    let mut vp_uncut = vp.clone();
    vp_uncut.tri_clip.x.enabled = false;
    vp_uncut.tri_clip.y.enabled = false;
    let px_uncut = render_and_read(&mut res, &vp_uncut, "gpu_uncut");

    let mut vp_nocap = vp.clone();
    vp_nocap.show_section_cap = false;
    let px_dual_nocap = render_and_read(&mut res, &vp_nocap, "gpu_dual_nocap");

    let corner = &px_uncut[0..4];
    let non_bg_uncut = px_uncut
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| {
            p[0].abs_diff(corner[0]) > 10
                || p[1].abs_diff(corner[1]) > 10
                || p[2].abs_diff(corner[2]) > 10
        })
        .count();
    let non_bg_dual = px_dual_cap
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| {
            p[0].abs_diff(corner[0]) > 10
                || p[1].abs_diff(corner[1]) > 10
                || p[2].abs_diff(corner[2]) > 10
        })
        .count();
    assert!(non_bg_uncut > 400, "未剖切实体像素过少: {non_bg_uncut}");
    assert!(non_bg_dual > 250, "双平面剖切实体像素过少: {non_bg_dual}");
    assert!(
        px_diff_count(&px_uncut, &px_single_cap) > 100,
        "单平面剖切应显著改变画面内容"
    );
    assert!(
        px_diff_count(&px_single_cap, &px_dual_cap) > 50,
        "双平面剖切应比单平面再切出内部差异"
    );
    assert!(
        px_diff_count(&px_dual_cap, &px_dual_nocap) > 30,
        "Plane Quad 封口应产生真实可见剖面颜色与斜线"
    );

    // 验证半透明幽灵隔离态 + 剖切时 Pass 4 复用 section_inst_buf 剔除已切管子
    if let Some(shell_part) = scene.parts.iter().find(|p| p.is_shell) {
        let mut vp_ghost = vp_nocap;
        vp_ghost.enter_isolate(
            [shell_part.node_id],
            pv_viewport::IsolateMode::GhostTransparent,
        );
        let _ = render_and_read(&mut res, &vp_ghost, "gpu_ghost_section_clip");
        let total_tubes: u32 = scene
            .instanced_batches
            .iter()
            .map(|b| b.instances.len() as u32)
            .sum();
        assert!(
            res.last_frame_stats().instanced_tubes < total_tubes,
            "半透明隔离态结合剖切应复用 section_inst_buf 剪枝被切实例: drawn={} vs total={total_tubes}",
            res.last_frame_stats().instanced_tubes
        );
    }
}

#[test]
fn high_res_multi_entity_nested_section_renders_cleanly() {
    let Some((adapter, device, queue)) = shared_test_gpu() else {
        return;
    };
    let mut doc = pv_model::presets::preset_3e_128_kettle_exchanger();
    // 为整台容器启用 5mm 橡胶内衬并在高分辨下验证主壳体+内衬+管板+管束+斜接管多平面嵌套剖切
    doc.lining = pv_model::LiningSpec {
        kind: pv_model::LiningKind::Rubber,
        thickness_mm: 5.0,
        ..Default::default()
    };
    let scene = pv_kernel::evaluate_document(&doc);
    let mut res =
        GpuCadResources::new_with_adapter(adapter, device, wgpu::TextureFormat::Bgra8Unorm);
    let mut vp = ViewportState::default();
    vp.camera.fit_aabb(&scene.total_aabb);
    vp.camera.yaw += 0.35;
    vp.camera.pitch += 0.15;
    vp.tri_clip.x = pv_viewport::AxisClipPlane {
        enabled: true,
        ratio: 0.52,
        invert: false,
    };
    vp.tri_clip.y = pv_viewport::AxisClipPlane {
        enabled: true,
        ratio: 0.50,
        invert: false,
    };
    let _ = vp.try_add_custom_clip_plane(pv_viewport::ArbitraryClipPlane {
        enabled: true,
        name: "斜剖面测试".to_string(),
        origin: scene.total_aabb.center().to_array(),
        normal: [0.55, 0.35, 0.76],
    });
    vp.show_section_cap = true;
    vp.show_section_hatch = true;
    vp.show_silhouettes = true;

    let size = [1600_u32, 1000_u32];
    let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("high_res_nested_section"),
    });
    res.render_offscreen(
        device,
        queue,
        &mut enc,
        &scene,
        &vp,
        WorkMode::Design,
        None,
        size,
        2.0,
    );
    queue.submit(Some(enc.finish()));
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
    let px = readback_rgba(device, queue, &res);
    assert_eq!(px.len(), (size[0] * size[1] * 4) as usize);

    let corner = &px[0..4];
    let non_bg = px
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| {
            p[0].abs_diff(corner[0]) > 12
                || p[1].abs_diff(corner[1]) > 12
                || p[2].abs_diff(corner[2]) > 12
        })
        .count();
    assert!(
        non_bg > 50_000,
        "1600×1000 多实体三平面嵌套剖切可见实体像素应充足: non_bg={non_bg}"
    );

    // 将主壳体也设为完全不透明，实测多实体（主壳体+接管+法兰+盲板+管板+管束）在三平面嵌套剖切下的真实封口效果
    let mut solid_scene = scene.clone();
    for p in &mut solid_scene.parts {
        p.visual.alpha = 255;
    }
    solid_scene.revision += 1000;

    let render_bytes = |res: &mut GpuCadResources, sc: &EvaluatedScene, vp_cfg: &ViewportState| {
        let mut enc = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("high_res_nested_variant"),
        });
        res.render_offscreen(
            device,
            queue,
            &mut enc,
            sc,
            vp_cfg,
            WorkMode::Design,
            None,
            size,
            2.0,
        );
        queue.submit(Some(enc.finish()));
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        readback_rgba(device, queue, res)
    };
    let px_diff = |a: &[u8], b: &[u8]| -> usize {
        a.as_chunks::<4>()
            .0
            .iter()
            .zip(b.as_chunks::<4>().0.iter())
            .filter(|(pa, pb)| {
                pa[0].abs_diff(pb[0]) > 8 || pa[1].abs_diff(pb[1]) > 8 || pa[2].abs_diff(pb[2]) > 8
            })
            .count()
    };

    let px_solid_cap = render_bytes(&mut res, &solid_scene, &vp);
    let mut vp_nocap = vp.clone();
    vp_nocap.show_section_cap = false;
    let px_solid_nocap = render_bytes(&mut res, &solid_scene, &vp_nocap);
    let cap_diff = px_diff(&px_solid_cap, &px_solid_nocap);
    assert!(
        cap_diff > 1_200,
        "全不透明三平面嵌套剖切必须产生可见实心剖面斜线封口: cap_diff={cap_diff}"
    );

    // 拉近相机特写主壳体壁厚与人孔多平面切口，确保大面积切面斜线无 Stencil 遗漏
    let mut vp_close = vp.clone();
    vp_close.camera.distance *= 0.45;
    let px_close_cap = render_bytes(&mut res, &solid_scene, &vp_close);
    let mut vp_close_nocap = vp_close.clone();
    vp_close_nocap.show_section_cap = false;
    let px_close_nocap = render_bytes(&mut res, &solid_scene, &vp_close_nocap);
    let close_cap_diff = px_diff(&px_close_cap, &px_close_nocap);
    assert!(
        close_cap_diff > 6_000,
        "近景特写三平面嵌套剖切应产生大面积封口像素差异: close_cap_diff={close_cap_diff}"
    );

    // 同步回归正交投影下的三平面嵌套剖切封口
    let mut vp_ortho = vp.clone();
    vp_ortho.camera.orthographic = true;
    let px_ortho_cap = render_bytes(&mut res, &solid_scene, &vp_ortho);
    let mut vp_ortho_nocap = vp_ortho.clone();
    vp_ortho_nocap.show_section_cap = false;
    let px_ortho_nocap = render_bytes(&mut res, &solid_scene, &vp_ortho_nocap);
    let ortho_cap_diff = px_diff(&px_ortho_cap, &px_ortho_nocap);
    assert!(
        ortho_cap_diff > 1_200,
        "正交投影三平面嵌套剖切也应完整渲染实体封口: ortho_cap_diff={ortho_cap_diff}"
    );

    if let Ok(dump_path) = std::env::var("PV_GPU_DUMP_PNG")
        && !dump_path.trim().is_empty()
    {
        write_uncompressed_rgba_png(std::path::Path::new(&dump_path), size[0], size[1], &px);
    }
}

#[test]
fn instanced_tube_lod_keeps_z_axis_and_world_radius() {
    let mut unit_verts = Vec::new();
    for k in 0..24 {
        let a = (k as f32 / 24.0) * std::f32::consts::TAU;
        let (sa, ca) = a.sin_cos();
        unit_verts.push(MeshVertex {
            position: [ca, sa, 0.0],
            normal: [ca, sa, 0.0],
        });
        unit_verts.push(MeshVertex {
            position: [ca, sa, 1.0],
            normal: [ca, sa, 0.0],
        });
    }
    let sample_inst = InstanceRaw {
        model: Mat4::from_scale(Vec3::new(12.5, 12.5, 4500.0)).to_cols_array_2d(),
        color: [1.0; 4],
    };
    let built = build_instanced_lod_mesh(&unit_verts, 24 * 6, Some(2), Some(&sample_inst));
    assert!(built.is_some());
    if let Some((lod_verts, lod_indices, world_radius_mm)) = built {
        assert!(!lod_verts.is_empty());
        assert!(!lod_indices.is_empty());
        assert!((world_radius_mm - 12.5).abs() < 1e-3);
        for v in &lod_verts {
            assert!(v.position[0].abs() <= 1.01);
            assert!(v.position[1].abs() <= 1.01);
            assert!(v.position[2] >= -1e-4 && v.position[2] <= 1.0001);
        }
    }
}

fn pollster_block_on<F: Future>(fut: F) -> F::Output {
    use std::task::{Context, Poll, Waker};
    let waker = Waker::noop();
    let mut cx = Context::from_waker(waker);
    let mut fut = std::pin::pin!(fut);
    loop {
        match fut.as_mut().poll(&mut cx) {
            Poll::Ready(v) => return v,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

#[ignore]
#[test]
fn perf_baseline_gpu_render() {
    let instance = wgpu::Instance::default();
    let Ok(adapter) = pollster_block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
        ..Default::default()
    })) else {
        return;
    };
    let Ok((device, queue)) =
        pollster_block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
    else {
        return;
    };

    let mut heavy_doc = pv_model::presets::preset_3e_128_kettle_exchanger();
    for ap in &mut heavy_doc.assemblies {
        for mc in &mut ap.main_chain {
            for att in &mut mc.attachments {
                if let pv_model::AttachmentKind::TubeBundle {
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
    let mut scene = pv_kernel::evaluate_document(&heavy_doc);
    let mut res =
        GpuCadResources::new_with_adapter(&adapter, &device, wgpu::TextureFormat::Bgra8Unorm);
    let mut vp = ViewportState::default();
    vp.camera.fit_aabb(&scene.total_aabb);
    let px_size = [1600, 1000];

    let t_first = std::time::Instant::now();
    let mut enc0 = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("perf_first"),
    });
    res.render_offscreen(
        &device,
        &queue,
        &mut enc0,
        &scene,
        &vp,
        WorkMode::Design,
        None,
        px_size,
        2.0,
    );
    queue.submit(Some(enc0.finish()));
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
    let first_ms = t_first.elapsed().as_secs_f64() * 1000.0;

    let t_orbit = std::time::Instant::now();
    for _ in 0..20 {
        vp.camera.yaw += 0.05;
        let mut enc =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        res.render_offscreen(
            &device,
            &queue,
            &mut enc,
            &scene,
            &vp,
            WorkMode::Design,
            None,
            px_size,
            2.0,
        );
        queue.submit(Some(enc.finish()));
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
    }
    let orbit20_ms = t_orbit.elapsed().as_secs_f64() * 1000.0;

    let t_rev_uncut = std::time::Instant::now();
    scene.revision += 1;
    let mut enc_rev_uncut =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    res.render_offscreen(
        &device,
        &queue,
        &mut enc_rev_uncut,
        &scene,
        &vp,
        WorkMode::Design,
        None,
        px_size,
        2.0,
    );
    queue.submit(Some(enc_rev_uncut.finish()));
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
    let rev_bump_uncut_ms = t_rev_uncut.elapsed().as_secs_f64() * 1000.0;

    vp.tri_clip.x = pv_viewport::AxisClipPlane {
        enabled: true,
        ratio: 0.5,
        invert: false,
    };
    vp.show_section_cap = true;
    vp.show_section_hatch = true;
    let t_sec = std::time::Instant::now();
    let mut last_calls = 0u32;
    let mut last_tubes = 0u32;
    for _ in 0..20 {
        vp.camera.yaw += 0.05;
        let mut enc =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        res.render_offscreen(
            &device,
            &queue,
            &mut enc,
            &scene,
            &vp,
            WorkMode::Design,
            None,
            px_size,
            2.0,
        );
        queue.submit(Some(enc.finish()));
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        let st = res.last_frame_stats();
        last_calls = st.draw_calls;
        last_tubes = st.instanced_tubes;
    }
    let section20_ms = t_sec.elapsed().as_secs_f64() * 1000.0;

    let t_rev = std::time::Instant::now();
    scene.revision += 1;
    let mut enc_rev =
        device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
    res.render_offscreen(
        &device,
        &queue,
        &mut enc_rev,
        &scene,
        &vp,
        WorkMode::Design,
        None,
        px_size,
        2.0,
    );
    queue.submit(Some(enc_rev.finish()));
    let _ = device.poll(wgpu::PollType::Wait {
        submission_index: None,
        timeout: None,
    });
    let rev_bump_ms = t_rev.elapsed().as_secs_f64() * 1000.0;

    vp.tri_clip.x.enabled = false;
    vp.tri_clip.y = pv_viewport::AxisClipPlane {
        enabled: true,
        ratio: 0.5,
        invert: false,
    };
    let t_sec_y = std::time::Instant::now();
    let mut last_y_tubes = 0u32;
    for _ in 0..20 {
        vp.camera.yaw += 0.05;
        let mut enc =
            device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: None });
        res.render_offscreen(
            &device,
            &queue,
            &mut enc,
            &scene,
            &vp,
            WorkMode::Design,
            None,
            px_size,
            2.0,
        );
        queue.submit(Some(enc.finish()));
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        last_y_tubes = res.last_frame_stats().instanced_tubes;
    }
    let sec_y20_ms = t_sec_y.elapsed().as_secs_f64() * 1000.0;

    println!(
        "[PERF_GPU] first_ms={:.2} orbit20_avg_ms={:.2} section20_avg_ms={:.2} rev_bump_ms={:.2} rev_bump_uncut_ms={:.2} sec_y20_avg_ms={:.2} sec_calls={} sec_tubes={} sec_y_tubes={}",
        first_ms,
        orbit20_ms / 20.0,
        section20_ms / 20.0,
        rev_bump_ms,
        rev_bump_uncut_ms,
        sec_y20_ms / 20.0,
        last_calls,
        last_tubes,
        last_y_tubes,
    );
}

/// 剖视黄金图三态基线机制（`golden` feature 显式启用；默认构建零开销，无 GPU 环境静默跳过）
#[cfg(all(feature = "golden", test))]
mod golden_section {
    use super::*;

    /// 剖视黄金图离屏尺寸（px）
    const SECTION_SIZE: [u32; 2] = [256, 192];
    /// 黄金图逐像素容差：任一 RGB 通道差值不超过该值视为一致（吸收 GPU 浮点非确定性）
    const PIXEL_TOLERANCE: u8 = 8;
    /// 超容差像素占比上限：不超过该比例判整图一致
    const MAX_MISMATCH_RATIO: f64 = 0.02;

    /// 剖视黄金图三态基线机制（`golden` feature 显式启用；默认构建零开销）。
    ///
    /// 场景固定为 3E-128 釜式换热器 X/Y 双平面半剖 + 实心封口 + 剖面斜线，离屏 256×192
    /// 渲染后经 [`readback_rgba`] 回读，与入库基线 PNG 逐像素比对，为剖视渲染（Pass B
    /// Stencil 封口 / Plane Quad / Hatch）提供像素级回归防护。三态：
    /// ① 基线不存在 → bootstrap：以当前渲染写出基线并打印人工复核指令，测试通过；
    /// ② `PVSTUDIO_GOLDEN_UPDATE=1` → 以当前渲染重写基线 PNG（预期渲染变化时使用，须人工目视复核）；
    /// ③ 基线存在 → 逐像素容差比对（超容差像素占比 ≤ 2% 判一致）。
    ///
    /// 无 GPU 环境（如无头 CI）静默跳过——同既有 headless GPU 测试约定；基线与 GPU 型号相关，
    /// 换机后如超差请先人工目视确认再重写。
    #[test]
    fn golden_section_render_matches_baseline() -> Result<(), String> {
        let Some((adapter, device, queue)) = shared_test_gpu() else {
            eprintln!("[golden] 无可用 GPU 适配器，跳过黄金图比对");
            return Ok(());
        };

        let mut res =
            GpuCadResources::new_with_adapter(adapter, device, wgpu::TextureFormat::Bgra8Unorm);
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let scene = pv_kernel::evaluate_document(&doc);
        let mut vp = ViewportState::default();
        vp.camera.fit_aabb(&scene.total_aabb);
        vp.tri_clip.x = pv_viewport::AxisClipPlane {
            enabled: true,
            ratio: 0.5,
            invert: false,
        };
        vp.tri_clip.y = pv_viewport::AxisClipPlane {
            enabled: true,
            ratio: 0.5,
            invert: false,
        };
        vp.show_section_cap = true;
        vp.show_section_hatch = true;

        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("golden_section_render"),
        });
        res.render_offscreen(
            device,
            queue,
            &mut encoder,
            &scene,
            &vp,
            WorkMode::Design,
            None,
            SECTION_SIZE,
            1.0,
        );
        queue.submit(Some(encoder.finish()));
        let _ = device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: None,
        });
        assert!(
            res.last_frame_stats().draw_calls > 0,
            "黄金图渲染必须产生绘制调用"
        );

        let [w, h] = SECTION_SIZE;
        let rgba = readback_rgba(device, queue, &res);
        if rgba.len() != (w * h * 4) as usize {
            return Err(format!(
                "黄金图回读长度异常: {} != {}×{}×4",
                rgba.len(),
                w,
                h
            ));
        }

        let baseline = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests")
            .join("golden")
            .join("section_baseline.png");
        let update = std::env::var("PVSTUDIO_GOLDEN_UPDATE").is_ok_and(|v| v == "1");
        if update || !baseline.exists() {
            if let Some(dir) = baseline.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("创建黄金图基线目录失败: {e}"))?;
            }
            let mut png = Vec::new();
            encode_uncompressed_rgba_png(&mut png, w, h, &rgba);
            std::fs::write(&baseline, png).map_err(|e| format!("写黄金图基线失败: {e}"))?;
            if update {
                println!("[golden] 基线已重写: {}", baseline.display());
            } else {
                eprintln!(
                    "[golden] bootstrap：基线尚未生成，已跳过比对。人工生成/更新请运行 PVSTUDIO_GOLDEN_UPDATE=1 cargo test -p pv-viewport-gpu --features golden golden_section"
                );
            }
            return Ok(());
        }

        let baseline_bytes = std::fs::read(&baseline)
            .map_err(|e| format!("读取黄金图基线失败: {}: {e}", baseline.display()))?;
        let (bw, bh, base) = read_uncompressed_rgba_png(&baseline_bytes)
            .map_err(|e| format!("黄金图基线存在但无法解码: {}: {e}", baseline.display()))?;
        assert_eq!((bw, bh), (w, h), "基线尺寸必须与当前渲染一致");
        let total = (w * h) as usize;
        let mismatch = count_pixels_beyond_tolerance(&rgba, &base, PIXEL_TOLERANCE);
        let ratio = mismatch as f64 / total as f64;
        assert!(
            ratio <= MAX_MISMATCH_RATIO,
            "黄金图比对失败：{mismatch}/{total} 像素超容差（比例 {ratio} > {MAX_MISMATCH_RATIO}）。若为预期渲染变化，请运行 PVSTUDIO_GOLDEN_UPDATE=1 重写基线并人工复核"
        );
        println!("[golden] 剖视黄金图比对通过（超容差像素 {mismatch}/{total}）");
        Ok(())
    }
}
