//! 3D 视口可校准平面参考底图（支持 XY/XZ/YZ 三向平面铺放与两点实测比例校准）

use glam::Vec3;
use serde::{Deserialize, Serialize};

/// 3D 参考底图铺放正交基准平面
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CanvasPlane {
    /// 水平地面平面 (X-Y, 法向 +Z)
    #[default]
    Xy,
    /// 立面正视平面 (X-Z, 法向 +Y)
    Xz,
    /// 侧立面平面 (Y-Z, 法向 +X)
    Yz,
}

impl CanvasPlane {
    /// 全部基准面选项
    pub const ALL: [Self; 3] = [Self::Xy, Self::Xz, Self::Yz];

    /// 中文名称
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Xy => "水平面 (X-Y · 平面布置图)",
            Self::Xz => "正立面 (X-Z · 主视图底图)",
            Self::Yz => "侧立面 (Y-Z · 左视图底图)",
        }
    }

    /// 返回 `(u_axis, v_axis, normal)` 单位正交基向量
    #[must_use]
    pub const fn axes(self) -> (Vec3, Vec3, Vec3) {
        match self {
            Self::Xy => (Vec3::X, Vec3::Y, Vec3::Z),
            Self::Xz => (Vec3::X, Vec3::Z, Vec3::Y),
            Self::Yz => (Vec3::Y, Vec3::Z, Vec3::X),
        }
    }
}

/// 3D 视口可校准图片底图图层状态（下采样 RGBA 栅格投影，零额外 GPU 纹理开销）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ReferenceCanvasState {
    pub active: bool,
    pub label: String,
    pub plane: CanvasPlane,
    /// 底图中心世界坐标（mm）
    pub origin_mm: [f32; 3],
    /// 底图在 U 轴向的总宽度（mm）
    pub width_mm: f32,
    /// 底图在 V 轴向的总高度（mm）
    pub height_mm: f32,
    /// 透明度（20..=230）
    pub alpha: u8,
    /// 下采样横向栅格数
    pub preview_cols: usize,
    /// 下采样纵向栅格数
    pub preview_rows: usize,
    /// 行优先缩略 RGBA 色块（长度 = `preview_cols * preview_rows`）
    pub cells_rgba: Vec<[u8; 4]>,
    /// 是否正在视口中进行两点比例校准拾取
    #[serde(skip)]
    pub calibrate_mode: bool,
    /// 两点校准起点（世界坐标 mm）
    #[serde(skip)]
    pub calibrate_p0: Option<Vec3>,
    /// 两点校准终点（世界坐标 mm）
    #[serde(skip)]
    pub calibrate_p1: Option<Vec3>,
    /// 用户填入的已知实际距离（mm）
    pub known_distance_mm: f32,
}

impl Default for ReferenceCanvasState {
    fn default() -> Self {
        Self {
            active: false,
            label: "参考底图".to_string(),
            plane: CanvasPlane::Xy,
            origin_mm: [0.0, 0.0, 0.0],
            width_mm: 6000.0,
            height_mm: 4000.0,
            alpha: 165,
            preview_cols: 0,
            preview_rows: 0,
            cells_rgba: Vec::new(),
            calibrate_mode: false,
            calibrate_p0: None,
            calibrate_p1: None,
            known_distance_mm: 2000.0,
        }
    }
}

impl ReferenceCanvasState {
    /// 射线与底图所在无限平面求交（返回世界交点，仅在有效有限交点时返回 `Some`）
    #[must_use]
    pub fn ray_intersect_plane(&self, ray_origin: Vec3, ray_dir: Vec3) -> Option<Vec3> {
        let (_, _, normal) = self.plane.axes();
        let denom = ray_dir.dot(normal);
        if denom.abs() < 1e-5 {
            return None;
        }
        let plane_pt = Vec3::from_array(self.origin_mm);
        let t = (plane_pt - ray_origin).dot(normal) / denom;
        if !t.is_finite() || t <= 1.0 {
            return None;
        }
        Some(ray_origin + ray_dir * t)
    }

    /// 根据两点平面投影距离与给定真实距离（mm）等比例校准底图物理宽高，返回缩放系数
    pub fn apply_two_point_calibration(
        &mut self,
        p0: Vec3,
        p1: Vec3,
        known_mm: f32,
    ) -> Option<f32> {
        if !known_mm.is_finite() || known_mm <= 1.0 {
            return None;
        }
        let (u, v, _) = self.plane.axes();
        let delta = p1 - p0;
        let du = delta.dot(u);
        let dv = delta.dot(v);
        let measured = (du * du + dv * dv).sqrt();
        if !measured.is_finite() || measured <= 1.0 {
            return None;
        }
        let factor = (known_mm / measured).clamp(0.01, 100.0);
        self.width_mm = (self.width_mm * factor).clamp(100.0, 200_000.0);
        self.height_mm = (self.height_mm * factor).clamp(100.0, 200_000.0);
        self.calibrate_mode = false;
        Some(factor)
    }
}

/// 从磁盘图片（PNG/JPG/JPEG/WebP）加载并下采样为 3D 视口可校准平面参考底图
pub fn load_reference_canvas_from_image(
    path: &std::path::Path,
) -> Result<ReferenceCanvasState, String> {
    let img =
        image::open(path).map_err(|e| format!("读取底图图片 {} 失败：{e}", path.display()))?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    if w == 0 || h == 0 {
        return Err("图片尺寸无效（宽或高为 0）".to_string());
    }
    let cols = 56_usize;
    let rows =
        ((f64::from(cols as u32) * f64::from(h) / f64::from(w)).round() as usize).clamp(16, 56);
    let mut cells_rgba = Vec::with_capacity(cols * rows);
    for r in 0..rows {
        let py = (((rows - 1 - r) as f64 + 0.5) * f64::from(h) / (rows as f64))
            .clamp(0.0, f64::from(h - 1)) as u32;
        for c in 0..cols {
            let px = (((c as f64) + 0.5) * f64::from(w) / (cols as f64))
                .clamp(0.0, f64::from(w - 1)) as u32;
            let p = rgba.get_pixel(px, py).0;
            cells_rgba.push(p);
        }
    }
    let base_width_mm = 6000.0_f32;
    let height_mm = (base_width_mm * (h as f32 / w as f32)).clamp(500.0, 40_000.0);
    let label = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("参考底图")
        .to_string();
    Ok(ReferenceCanvasState {
        active: true,
        label,
        plane: CanvasPlane::Xy,
        origin_mm: [0.0, 0.0, 0.0],
        width_mm: base_width_mm,
        height_mm,
        alpha: 170,
        preview_cols: cols,
        preview_rows: rows,
        cells_rgba,
        calibrate_mode: false,
        calibrate_p0: None,
        calibrate_p1: None,
        known_distance_mm: 2000.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_point_calibration_rescales_canvas_width_and_height_proportionally() {
        let mut canvas = ReferenceCanvasState {
            width_mm: 4000.0,
            height_mm: 2000.0,
            plane: CanvasPlane::Xy,
            ..ReferenceCanvasState::default()
        };
        // 实测两点距离 1000mm，输入真实 2500mm -> 缩放 2.5×
        let factor = canvas.apply_two_point_calibration(
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1000.0, 0.0, 50.0),
            2500.0,
        );
        assert!(factor.is_some_and(|f| (f - 2.5).abs() < 1e-4));
        assert!((canvas.width_mm - 10_000.0).abs() < 1e-2);
        assert!((canvas.height_mm - 5_000.0).abs() < 1e-2);
    }

    #[test]
    fn ray_intersects_xy_plane_at_origin_z() {
        let canvas = ReferenceCanvasState {
            plane: CanvasPlane::Xy,
            origin_mm: [0.0, 0.0, -300.0],
            ..ReferenceCanvasState::default()
        };
        let hit = canvas.ray_intersect_plane(Vec3::new(100.0, 200.0, 700.0), Vec3::NEG_Z);
        assert_eq!(hit, Some(Vec3::new(100.0, 200.0, -300.0)));
    }
}
