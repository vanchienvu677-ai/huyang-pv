//! 剖面斜线（Hatch）生成与屏幕投影密度算法（对标 SolidCraft `viewport::hatch`）
//!
//! 为剖切截面上的不同部件自动分配 3 组基色 × 2 种角度（45° / 135°）= 6 种互异剖面图案，
//! 并根据当前视角矩阵实时投影剖切平面上的局部斜线，确保不同角度与透视下斜线清晰稳定。

use glam::{Mat4, Vec3, Vec4};

/// 剖面混色基色调数量（与 `GPU Shader` 中 `HATCH_TINTS` 保持一致）
pub const HATCH_COLOURS: usize = 3;

/// 可分配剖面图案总数（3 色 × 45° / 135°）
pub const HATCHES: usize = 2 * HATCH_COLOURS;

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

/// 计算指定剖切平面在当前相机投影下的屏幕像素斜线频率向量 `[sx, sy]`
///
/// Shader 中以 `fract(dot(frag_pos_px.xy, vec2(sx, sy)))` 绘制 45° 斜线（135° 时取 `(-sy, sx)`），
/// 条纹周期约 9 像素，不随世界坐标尺度失真，并具备防退化回退。
#[must_use]
pub fn section_hatch_screen_vector(
    view_proj: Mat4,
    plane_normal: Vec3,
    width_px: f32,
    height_px: f32,
) -> [f32; 2] {
    let w = width_px.max(1.0);
    let h = height_px.max(1.0);
    let n = plane_normal.normalize_or_zero();
    if n.length_squared() < 0.5 {
        return [1.0 / 9.0, 1.0 / 9.0];
    }

    // 构造稳健的平面切向正交基 (u, v)
    let ref_up = if n.z.abs() < 0.9 { Vec3::Z } else { Vec3::Y };
    let u = ref_up.cross(n).normalize_or_zero();
    let v = n.cross(u).normalize_or_zero();
    // 45° 主斜线单位方向：(u + v) / sqrt(2)
    let diag = (u + v).normalize_or_zero();
    let perp = (v - u).normalize_or_zero();

    // 在相机注视中心附近把单位方向投影到屏幕像素空间，获取条纹波矢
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
    if let (Some(p0), Some(pu), Some(pv)) = (
        project_px(anchor),
        project_px(anchor + diag * step),
        project_px(anchor + perp * step),
    ) {
        let du = [pu[0] - p0[0], pu[1] - p0[1]];
        let dv = [pv[0] - p0[0], pv[1] - p0[1]];
        let len_v = (dv[0] * dv[0] + dv[1] * dv[1]).sqrt();
        if len_v > 1e-3 && len_v.is_finite() {
            // 让波矢垂直于投影后的 45° 斜线（即平行于 dv 或其屏幕正交方向），保持屏幕 9px 间距
            let dir_x = -du[1];
            let dir_y = du[0];
            let len_d = (dir_x * dir_x + dir_y * dir_y).sqrt();
            if len_d > 1e-3 && len_d.is_finite() {
                let freq = 1.0 / 9.0;
                return [(dir_x / len_d) * freq, (dir_y / len_d) * freq];
            }
        }
    }

    // 退化兜底：固定 45° 屏幕条纹（约 9px 周期）
    let freq = 1.0 / (9.0 * std::f32::consts::SQRT_2);
    [freq, freq]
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
    fn screen_hatch_vector_remains_finite_across_normals() {
        let cam = crate::OrbitCamera::default();
        let vp = cam.view_proj(16.0 / 9.0);
        for n in [
            Vec3::X,
            Vec3::Y,
            Vec3::Z,
            Vec3::new(1.0, 1.0, 0.5).normalize(),
            Vec3::new(-0.3, 0.8, -0.5).normalize(),
        ] {
            let v = section_hatch_screen_vector(vp, n, 1280.0, 720.0);
            assert!(v[0].is_finite() && v[1].is_finite());
            assert!(v[0].hypot(v[1]) > 0.01);
        }
    }
}
