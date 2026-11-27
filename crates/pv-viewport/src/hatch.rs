//! 剖面斜线（Hatch）生成与屏幕投影密度算法（对标 SolidCraft `viewport::hatch`）
//!
//! 为剖切截面上的不同部件自动分配 3 组基色 × 2 种角度（45° / 135°）= 6 种互异剖面图案，
//! 并根据当前视角矩阵实时投影剖切平面上的局部斜线，确保不同角度与透视下斜线清晰稳定。

use glam::{Mat4, Vec3, Vec4};

/// 剖面混色基色调数量（与 `GPU Shader` 中 `HATCH_TINTS` 保持一致）
pub const HATCH_COLOURS: usize = 3;

/// 可分配剖面图案总数（3 色 × 45° / 135°）
pub const HATCHES: usize = 2 * HATCH_COLOURS;

/// 多剖切面独立基角（度），防止多平面相交时斜线方向撞车（对齐 SolidCraft `SECTION_HATCH_ANGLES`）
pub const SECTION_HATCH_ANGLES: [f32; 6] = [45.0, 135.0, 30.0, 60.0, 120.0, 150.0];

/// 与硬件渲染 Shader 共享的 3 组工程剖面辅助着色基调（中性蓝灰 / 暖铁灰 / 青铜灰）
pub const HATCH_TINTS: [[f32; 4]; HATCH_COLOURS] = [
    [0.24, 0.31, 0.42, 1.0],
    [0.42, 0.27, 0.22, 1.0],
    [0.20, 0.36, 0.34, 1.0],
];

/// 基于零件名称、子零件键与节点 ID 为构件分配确定性 Hatch 索引 `0..6`
///
/// 奇偶位决定斜线方向（45° / 135°），高位决定混色组；通过显式错开紧固件、垫片、法兰与母壳，
/// 避免装配贴合断面在视觉上粘连成一片。
#[must_use]
pub fn part_hatch_index(part_name: &str, node_id: u64, sub_part_key: Option<&str>) -> u8 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325 ^ node_id.rotate_left(17);
    for b in part_name.as_bytes() {
        hash = (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
    }
    if let Some(sub) = sub_part_key {
        for b in sub.as_bytes() {
            hash = (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    // SplitMix64 混洗保证相似命名（如 N1 / N2、筒体1 / 筒体2）彻底分散到不同角度和色调
    let mut z = hash;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^= z >> 31;

    // 按子零件语义强制微调奇偶，确保「法兰-垫片-筒体」在相邻贴合时大概率角度相反
    let semantic_turn: u64 = match sub_part_key {
        Some(k) if k.contains("垫片") || k.contains("垫板") => 1,
        Some(k) if k.contains("法兰") => 0,
        _ => 0,
    };
    (((z >> 1) * 2 + ((z ^ semantic_turn) & 1)) % (HATCHES as u64)) as u8
}

/// 计算指定剖切平面与剖面索引在当前相机投影下的屏幕像素斜线频率向量 `[sx, sy]`
///
/// 按 `SECTION_HATCH_ANGLES[plane_index % 6]` 计算局部剖面线方向，
/// 并根据 `pixels_per_point` 维持约 `10.5` 逻辑像素的恒定条纹间距（Mac 2× Retina 下约为 21 物理像素），
/// 避免高分屏过密发毛。
#[must_use]
pub fn section_hatch_screen_vector_for_plane(
    view_proj: Mat4,
    plane_normal: Vec3,
    plane_index: usize,
    width_px: f32,
    height_px: f32,
    pixels_per_point: f32,
) -> [f32; 2] {
    let w = width_px.max(1.0);
    let h = height_px.max(1.0);
    let pitch_px = 10.5 * pixels_per_point.clamp(1.0, 4.0);
    let angle_rad = SECTION_HATCH_ANGLES[plane_index % SECTION_HATCH_ANGLES.len()].to_radians();
    let (sa, ca) = angle_rad.sin_cos();

    let n = plane_normal.normalize_or_zero();
    if n.length_squared() < 0.5 {
        return [-sa / pitch_px, ca / pitch_px];
    }

    // 构造稳健的平面切向正交基 (u, v)
    let ref_up = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::Y };
    let u = ref_up.cross(n).normalize_or_zero();
    let v = n.cross(u).normalize_or_zero();
    let line_dir = (u * ca + v * sa).normalize_or_zero();

    // 在相机注视中心附近把切面斜线方向投影到屏幕物理像素空间，获取垂直于斜线的条纹波矢
    let inv_vp = view_proj.inverse();
    let ndc_center = inv_vp * Vec4::new(0.0, 0.0, 0.5, 1.0);
    let anchor = if ndc_center.w.abs() > 1e-6 {
        ndc_center.truncate() / ndc_center.w
    } else {
        Vec3::ZERO
    };

    let project_px = |p: Vec3| -> Option<[f32; 2]> {
        let clip = view_proj * Vec4::new(p.x, p.y, p.z, 1.0);
        if clip.w.abs() < 1e-6 {
            return None;
        }
        let ndc_x = clip.x / clip.w;
        let ndc_y = clip.y / clip.w;
        Some([(ndc_x * 0.5 + 0.5) * w, (0.5 - ndc_y * 0.5) * h])
    };

    let step = 100.0;
    if let (Some(p0), Some(pu)) = (project_px(anchor), project_px(anchor + line_dir * step)) {
        let du = [pu[0] - p0[0], pu[1] - p0[1]];
        let dir_x = -du[1];
        let dir_y = du[0];
        let len_d = (dir_x * dir_x + dir_y * dir_y).sqrt();
        if len_d > 1e-3 && len_d.is_finite() {
            return [(dir_x / len_d) / pitch_px, (dir_y / len_d) / pitch_px];
        }
    }

    // 退化兜底：按指定基角与逻辑像素周期返回稳定波矢
    [-sa / pitch_px, ca / pitch_px]
}

/// 计算指定剖切平面在当前相机投影下的屏幕像素斜线频率向量 `[sx, sy]`（向后兼容 1× DPI 接口）
#[must_use]
pub fn section_hatch_screen_vector(
    view_proj: Mat4,
    plane_normal: Vec3,
    width_px: f32,
    height_px: f32,
) -> [f32; 2] {
    section_hatch_screen_vector_for_plane(view_proj, plane_normal, 0, width_px, height_px, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_hatch_index_is_deterministic_and_bounded() {
        let h1 = part_hatch_index("筒体1", 10, None);
        let h2 = part_hatch_index("筒体1", 10, None);
        let h_gasket = part_hatch_index("N1接管垫片", 11, Some("垫片"));
        assert_eq!(h1, h2);
        assert!((h1 as usize) < HATCHES);
        assert!((h_gasket as usize) < HATCHES);
    }

    #[test]
    fn screen_hatch_vector_remains_finite_across_normals_and_scales_with_hidpi() {
        let cam = crate::OrbitCamera::default();
        let vp = cam.view_proj(16.0 / 9.0);
        for n in [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::new(1.0, 1.0, 0.5).normalize(),
            Vec3::new(-0.3, 0.8, -0.5).normalize(),
        ] {
            let v1 = section_hatch_screen_vector_for_plane(vp, n, 0, 1280.0, 720.0, 1.0);
            let v2 = section_hatch_screen_vector_for_plane(vp, n, 1, 1280.0, 720.0, 1.0);
            let v_hi = section_hatch_screen_vector_for_plane(vp, n, 0, 2560.0, 1440.0, 2.0);
            assert!(v1[0].is_finite() && v1[1].is_finite());
            assert!(v1[0].hypot(v1[1]) > 0.01);
            assert_ne!(v1, v2, "多剖切面应分配不同方向斜线");
            assert!(
                v_hi[0].hypot(v_hi[1]) < v1[0].hypot(v1[1]) * 0.65,
                "HiDPI 下物理像素波矢频率应按倍率缩放以保持恒定逻辑间距"
            );
        }
    }
}
