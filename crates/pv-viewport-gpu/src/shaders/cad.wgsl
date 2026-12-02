struct FrameUniforms {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    look_dir: vec4<f32>,
    clip_planes: array<vec4<f32>, 6>,
    plane_hatch: array<vec4<f32>, 6>,
    hatch_tints: array<vec4<f32>, 4>,
    bg_top: vec4<f32>,
    bg_bottom: vec4<f32>,
    flags: vec4<f32>,
    viewport_px: vec4<f32>,
    section_bounds: vec4<f32>,
};

struct PartUniforms {
    explode_offset: vec4<f32>,
    color: vec4<f32>,
    edge_color: vec4<f32>,
    hatch_meta: vec4<f32>,
};

@group(0) @binding(0) var<uniform> frame: FrameUniforms;
@group(1) @binding(0) var<uniform> part: PartUniforms;

struct BgOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv_y: f32,
};

@vertex
fn vs_bg(@builtin(vertex_index) vid: u32) -> BgOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(3.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let p = positions[vid];
    var out: BgOut;
    out.pos = vec4<f32>(p, 0.9999, 1.0);
    out.uv_y = clamp((1.0 - p.y) * 0.5, 0.0, 1.0);
    return out;
}

@fragment
fn fs_bg(in: BgOut) -> @location(0) vec4<f32> {
    if (frame.bg_top.w > 0.5) {
        let rgb = mix(frame.bg_top.rgb, frame.bg_bottom.rgb, in.uv_y);
        return vec4<f32>(rgb, 1.0);
    }
    return vec4<f32>(frame.bg_bottom.rgb, 1.0);
}

struct SolidIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
};

struct SolidOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) color: vec4<f32>,
};

@vertex
fn vs_solid(in: SolidIn) -> SolidOut {
    let wp = in.position + part.explode_offset.xyz;
    var out: SolidOut;
    out.clip_pos = frame.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.normal = in.normal;
    out.color = part.color;
    return out;
}

struct InstIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) m0: vec4<f32>,
    @location(3) m1: vec4<f32>,
    @location(4) m2: vec4<f32>,
    @location(5) m3: vec4<f32>,
    @location(6) inst_color: vec4<f32>,
};

@vertex
fn vs_instanced(in: InstIn) -> SolidOut {
    let model = mat4x4<f32>(in.m0, in.m1, in.m2, in.m3);
    let wp = (model * vec4<f32>(in.position, 1.0)).xyz + part.explode_offset.xyz;
    // 用三列长度平方倒数变换法线，避免非均匀实例缩放引起法线倾斜
    let c0 = in.m0.xyz;
    let c1 = in.m1.xyz;
    let c2 = in.m2.xyz;
    let d0 = max(dot(c0, c0), 1e-12);
    let d1 = max(dot(c1, c1), 1e-12);
    let d2 = max(dot(c2, c2), 1e-12);
    let n3 = mat3x3<f32>(c0 / d0, c1 / d1, c2 / d2) * in.normal;
    var out: SolidOut;
    out.clip_pos = frame.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    out.normal = normalize(n3);
    out.color = vec4<f32>(in.inst_color.rgb * part.color.rgb, part.color.a);
    return out;
}

fn sectioned() -> bool {
    return frame.flags.x > 0.5;
}

fn clip_slack(p: vec3<f32>, c: vec4<f32>) -> f32 {
    let manhattan = abs(p.x) + abs(p.y) + abs(p.z);
    return 1e-4 * (1.0 + abs(c.w) + manhattan);
}

fn check_clip(wp: vec3<f32>) -> bool {
    if (!sectioned()) { return false; }
    let count = min(u32(frame.flags.x + 0.5), 6u);
    for (var k = 0u; k < count; k++) {
        let c = frame.clip_planes[k];
        if (dot(c.xyz, c.xyz) > 0.25 && dot(c.xyz, wp) > c.w + clip_slack(wp, c)) {
            return true;
        }
    }
    return false;
}

fn view_ray(wp: vec3<f32>) -> vec3<f32> {
    if (frame.camera_pos.w > 0.5) {
        return wp - frame.camera_pos.xyz;
    }
    return frame.look_dir.xyz;
}

struct Span {
    lo: f32,
    hi: f32,
    k: u32,
};

fn kept_span(wp: vec3<f32>) -> Span {
    let dir = view_ray(wp);
    var s = Span(-1e30, 1e30, 6u);
    let count = min(u32(frame.flags.x + 0.5), 6u);
    for (var k = 0u; k < count; k++) {
        let c = frame.clip_planes[k];
        if (dot(c.xyz, c.xyz) < 0.25) { continue; }
        let dn = dot(c.xyz, dir);
        let r = c.w + clip_slack(wp, c) - dot(c.xyz, wp);
        if (abs(dn) < 1e-9) {
            if (r < 0.0) { return Span(1e30, -1e30, 6u); }
        } else if (dn > 0.0) {
            s.hi = min(s.hi, r / dn);
        } else if (r / dn > s.lo) {
            s.lo = r / dn;
            s.k = k;
        }
    }
    return s;
}

fn past_entry(s: Span) -> bool {
    return s.k < 6u && s.lo < 0.0 && s.lo < s.hi && (frame.camera_pos.w < 0.5 || s.lo > -1.0);
}

// 单激活剖切面时可直接线性判定入口（零循环、零除法），与通用 kept_span 数学严格等价
fn past_single_plane(wp: vec3<f32>, c: vec4<f32>) -> bool {
    if (dot(c.xyz, c.xyz) < 0.25) {
        return false;
    }
    let dir = view_ray(wp);
    let dn = dot(c.xyz, dir);
    if (dn >= -1e-9) {
        return false;
    }
    let r = c.w + clip_slack(wp, c) - dot(c.xyz, wp);
    if (r <= 0.0) {
        return false;
    }
    if (frame.camera_pos.w >= 0.5) {
        return r < -dn;
    }
    return true;
}

// 剖切面着色与 45°/135° 抗锯齿斜线
fn cap_color_for_plane(clip_xy: vec2<f32>, plane_idx: u32, base_rgb: vec3<f32>) -> vec4<f32> {
    if (frame.flags.z < 0.5) {
        return vec4<f32>(mix(base_rgb, vec3<f32>(0.78, 0.84, 0.90), 0.22), 1.0);
    }
    var s = frame.plane_hatch[min(plane_idx, 5u)].xy;
    let h_idx = u32(max(part.hatch_meta.x, 0.0) + 0.5);
    let tint = frame.hatch_tints[min(h_idx >> 1u, 3u)].rgb;
    if ((h_idx & 1u) == 1u) {
        s = vec2<f32>(-s.y, s.x);
    }
    let base = mix(base_rgb, tint, 0.32);
    // 基于屏幕波矢的解析亚像素抗锯齿过滤，彻底消除剖面斜线锯齿与闪烁
    let u_phase = dot(clip_xy, s);
    let du = max(length(s), 1e-4);
    let p = fract(u_phase);
    let dist = min(p, 1.0 - p);
    let half_w = 0.08;
    let aa = du * 0.65;
    let cov = 1.0 - smoothstep(max(half_w - aa, 0.0), half_w + aa, dist);
    let shade = mix(base, base * 0.56, cov);
    return vec4<f32>(shade, 1.0);
}

fn cap_color_with_span(in: SolidOut, span: Span) -> vec4<f32> {
    return cap_color_for_plane(in.clip_pos.xy, span.k, in.color.rgb);
}

fn shade_solid_common(in: SolidOut) -> vec4<f32> {
    let n = normalize(in.normal);
    let v = select(-frame.look_dir.xyz, normalize(frame.camera_pos.xyz - in.world_pos), frame.camera_pos.w > 0.5);
    let key_dir = normalize(vec3<f32>(0.42, -0.58, 0.70));
    let fill_dir = normalize(vec3<f32>(-0.55, 0.45, 0.35));
    let diff_key = abs(dot(n, key_dir)) * 0.56;
    let diff_fill = abs(dot(n, fill_dir)) * 0.22;
    let h = normalize(key_dir + v);
    let spec = pow(abs(dot(n, h)), 32.0) * 0.18;
    let lit = clamp(in.color.rgb * (0.36 + diff_key + diff_fill) + vec3<f32>(spec), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(lit, in.color.a);
}

fn shade_solid_impl(in: SolidOut, apply_clip: bool) -> vec4<f32> {
    let n = normalize(in.normal);
    let v = select(-frame.look_dir.xyz, normalize(frame.camera_pos.xyz - in.world_pos), frame.camera_pos.w > 0.5);
    let ndv = dot(n, v);
    let fw = fwidth(ndv);

    if (apply_clip && check_clip(in.world_pos)) {
        discard;
    }

    let key_dir = normalize(vec3<f32>(0.42, -0.58, 0.70));
    let fill_dir = normalize(vec3<f32>(-0.55, 0.45, 0.35));
    let diff_key = abs(dot(n, key_dir)) * 0.56;
    let diff_fill = abs(dot(n, fill_dir)) * 0.22;
    let h = normalize(key_dir + v);
    let spec = pow(abs(dot(n, h)), 32.0) * 0.18;
    var lit = clamp(in.color.rgb * (0.36 + diff_key + diff_fill) + vec3<f32>(spec), vec3<f32>(0.0), vec3<f32>(1.0));

    // 基于视角导数的 1.5px 曲面轮廓线（圆筒/封头平滑轮廓自动勾边）
    if (frame.flags.w > 0.5 && in.color.a > 0.96 && fw > 1e-6) {
        let edge_a = (1.0 - smoothstep(fw * 0.75, fw * 1.9, abs(ndv))) * 0.78;
        lit = mix(lit, vec3<f32>(0.07, 0.08, 0.10), edge_a);
    }
    return vec4<f32>(lit, in.color.a);
}

@fragment
fn fs_solid(in: SolidOut) -> @location(0) vec4<f32> {
    return shade_solid_impl(in, true);
}

@fragment
fn fs_solid_uncut(in: SolidOut) -> @location(0) vec4<f32> {
    return shade_solid_impl(in, false);
}

@fragment
fn fs_instanced_opaque(in: SolidOut) -> @location(0) vec4<f32> {
    if (check_clip(in.world_pos)) {
        discard;
    }
    return shade_solid_common(in);
}

@fragment
fn fs_instanced_uncut(in: SolidOut) -> @location(0) vec4<f32> {
    return shade_solid_common(in);
}

@fragment
fn fs_section_count(in: SolidOut) -> @location(0) vec4<f32> {
    let count = min(u32(frame.flags.x + 0.5), 6u);
    if (count == 1u) {
        if (!past_single_plane(in.world_pos, frame.clip_planes[0])) {
            discard;
        }
    } else if (!past_entry(kept_span(in.world_pos))) {
        discard;
    }
    return vec4<f32>(0.0);
}

@fragment
fn fs_stencil_reset() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0);
}

struct FillOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
};

fn cap_depth_for_plane(wp: vec3<f32>, fallback_z: f32, c: vec4<f32>) -> f32 {
    let dir = view_ray(wp);
    let dn = dot(c.xyz, dir);
    if (abs(dn) < 1e-9) {
        return fallback_z;
    }
    let t_cap = (c.w - dot(c.xyz, wp)) / dn;
    let cap_wp = wp + t_cap * dir;
    let cap_clip = frame.view_proj * vec4<f32>(cap_wp, 1.0);
    if (cap_clip.w <= 1e-6) {
        return fallback_z;
    }
    return clamp(cap_clip.z / cap_clip.w - 1e-6, 0.0, 1.0);
}

@fragment
fn fs_section_fill(in: SolidOut) -> FillOut {
    let count = min(u32(frame.flags.x + 0.5), 6u);
    var out: FillOut;
    if (count == 1u) {
        let c = frame.clip_planes[0];
        if (!past_single_plane(in.world_pos, c)) {
            discard;
        }
        out.color = cap_color_for_plane(in.clip_pos.xy, 0u, in.color.rgb);
        out.depth = cap_depth_for_plane(in.world_pos, in.clip_pos.z, c);
        return out;
    }
    let span = kept_span(in.world_pos);
    if (!past_entry(span)) {
        discard;
    }
    out.color = cap_color_with_span(in, span);
    out.depth = cap_depth_for_plane(in.world_pos, in.clip_pos.z, frame.clip_planes[span.k]);
    return out;
}

// 已由 vs_section_cap_quad / fs_section_cap_quad 取代旧版 fs_solid_cut

struct CapQuadOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) @interpolate(flat) plane_idx: u32,
};

@vertex
fn vs_section_cap_quad(@builtin(vertex_index) vid: u32) -> CapQuadOut {
    let plane_idx = min(vid / 6u, 5u);
    let corner = vid % 6u;
    let c = frame.clip_planes[plane_idx];
    let nlen = length(c.xyz);
    var out: CapQuadOut;
    out.plane_idx = plane_idx;
    if (nlen < 0.25) {
        out.clip_pos = vec4<f32>(0.0, 0.0, 2.0, 1.0);
        out.world_pos = vec3<f32>(0.0);
        return out;
    }
    let n = c.xyz / nlen;
    if (frame.camera_pos.w < 0.5 && dot(frame.look_dir.xyz, n) >= 0.0) {
        out.clip_pos = vec4<f32>(0.0, 0.0, 2.0, 1.0);
        out.world_pos = vec3<f32>(0.0);
        return out;
    }
    let d = c.w / nlen;
    let center = frame.section_bounds.xyz;
    let p0 = center + n * (d - dot(n, center));
    let ref_v = select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.z) > 0.9);
    let u = normalize(cross(ref_v, n));
    let v = cross(n, u);
    let half_ext = max(frame.section_bounds.w * 1.5, 2000.0);

    var qxs = array<f32, 6>(-1.0, 1.0, 1.0, -1.0, 1.0, -1.0);
    var qys = array<f32, 6>(-1.0, -1.0, 1.0, -1.0, 1.0, 1.0);
    let wp = p0 + u * (qxs[corner] * half_ext) + v * (qys[corner] * half_ext);
    out.clip_pos = frame.view_proj * vec4<f32>(wp, 1.0);
    out.world_pos = wp;
    return out;
}

fn cap_quad_clipped(in: CapQuadOut) -> bool {
    let c = frame.clip_planes[in.plane_idx];
    let nlen = length(c.xyz);
    if (nlen < 0.25) {
        return true;
    }
    let n = c.xyz / nlen;
    if (dot(view_ray(in.world_pos), n) >= 0.0) {
        return true;
    }
    let count = min(u32(frame.flags.x + 0.5), 6u);
    for (var j = 0u; j < count; j++) {
        if (j == in.plane_idx) {
            continue;
        }
        let cj = frame.clip_planes[j];
        if (length(cj.xyz) > 0.25 && dot(cj.xyz, in.world_pos) > cj.w + clip_slack(in.world_pos, cj)) {
            return true;
        }
    }
    return false;
}

@fragment
fn fs_section_cap_quad_color(in: CapQuadOut) -> @location(0) vec4<f32> {
    if (cap_quad_clipped(in)) {
        discard;
    }
    return cap_color_for_plane(in.clip_pos.xy, in.plane_idx, part.color.rgb);
}

struct EdgeOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) edge_dist_px: f32,
    @location(2) @interpolate(flat) half_w: f32,
};

@vertex
fn vs_edge(
    @builtin(vertex_index) vid: u32,
    @location(0) p0_in: vec3<f32>,
    @location(1) p1_in: vec3<f32>,
) -> EdgeOut {
    var pa = p0_in + part.explode_offset.xyz;
    var pb = p1_in + part.explode_offset.xyz;
    var ca = frame.view_proj * vec4<f32>(pa, 1.0);
    var cb = frame.view_proj * vec4<f32>(pb, 1.0);

    var out: EdgeOut;
    if (ca.z < 0.0 && cb.z < 0.0) {
        out.clip_pos = vec4<f32>(0.0, 0.0, 2.0, 1.0);
        out.world_pos = pa;
        out.edge_dist_px = 0.0;
        out.half_w = 1.0;
        return out;
    }
    if (ca.z < 0.0 && cb.z > 0.0) {
        let k = ca.z / (ca.z - cb.z);
        ca = mix(ca, cb, k);
        pa = mix(pa, pb, k);
    } else if (cb.z < 0.0 && ca.z > 0.0) {
        let k = cb.z / (cb.z - ca.z);
        cb = mix(cb, ca, k);
        pb = mix(pb, pa, k);
    }

    var ts = array<f32, 6>(0.0, 1.0, 1.0, 0.0, 1.0, 0.0);
    var ss = array<f32, 6>(-1.0, -1.0, 1.0, -1.0, 1.0, 1.0);
    let corner = vid % 6u;
    let t = ts[corner];
    let s = ss[corner];

    let half = max(frame.viewport_px.xy * 0.5, vec2<f32>(1.0, 1.0));
    let sa = (ca.xy / max(ca.w, 1e-5)) * half;
    let sb = (cb.xy / max(cb.w, 1e-5)) * half;
    var d = sb - sa;
    let dlen = length(d);
    if (dlen < 1e-4) {
        d = vec2<f32>(1.0, 0.0);
    } else {
        d = vec2<f32>(d.x / dlen, d.y / dlen);
    }
    let nrm = vec2<f32>(-d.y, d.x);

    let half_w = 0.65 * max(frame.viewport_px.z, 1.0);
    let expand = half_w + 0.6;
    let base = mix(ca, cb, t);
    let off = nrm * (s * expand) + d * ((t * 2.0 - 1.0) * 0.5);
    var clip = vec4<f32>(base.xy + (off / half) * base.w, base.z, base.w);
    // 仅微推投影深度防止 z-fighting，保持 world_pos 精确用于剖面裁剪
    let eps = max(2.0e-5 * abs(clip.w), 1.0e-6);
    clip.z = max(0.0, clip.z - eps);

    out.clip_pos = clip;
    out.world_pos = mix(pa, pb, t);
    out.edge_dist_px = s * expand;
    out.half_w = half_w;
    return out;
}

@fragment
fn fs_edge(in: EdgeOut) -> @location(0) vec4<f32> {
    if (check_clip(in.world_pos)) {
        discard;
    }
    let cov = 1.0 - smoothstep(max(in.half_w - 0.5, 0.0), in.half_w + 0.55, abs(in.edge_dist_px));
    if (cov <= 0.01) {
        discard;
    }
    return vec4<f32>(part.edge_color.rgb, part.edge_color.a * cov);
}

@group(0) @binding(0) var blit_tex: texture_2d<f32>;
@group(0) @binding(1) var blit_smp: sampler;

struct BlitOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_blit(@builtin(vertex_index) vid: u32) -> BlitOut {
    var positions = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -3.0),
        vec2<f32>(3.0, 1.0),
        vec2<f32>(-1.0, 1.0),
    );
    let p = positions[vid];
    var out: BlitOut;
    out.pos = vec4<f32>(p, 0.0, 1.0);
    out.uv = vec2<f32>((p.x + 1.0) * 0.5, (1.0 - p.y) * 0.5);
    return out;
}

@fragment
fn fs_blit(in: BlitOut) -> @location(0) vec4<f32> {
    return textureSample(blit_tex, blit_smp, in.uv);
}
