//! L0 基础数学、物理单位与 CAD 渲染网格数据结构
//!
//! 严格遵循统一物理单位制：
//! - 长度：`mm`
//! - 压力：`MPa`
//! - 温度：`℃`
//! - 质量：`kg`
//! - 密度：`kg/m³`（工程显示支持 `g/cm³` 换算）
//! - 面积：`m²`
//! - 容积：`m³`

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

pub mod clearance;
pub mod mesh_io;
pub use clearance::mesh_pair_clearance_mm;
pub use mesh_io::{load_reference_mesh_file, parse_obj_str, parse_stl_bytes};

/// 渲染与拾取用三维网格顶点（与 WGSL 布局严格对齐）
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, PartialEq)]
pub struct MeshVertex {
    /// 世界或局部空间位置（mm）
    pub position: [f32; 3],
    /// 归一化表面法线
    pub normal: [f32; 3],
}

/// GPU 实例化变换条目（支持 2 万+ 换热管、螺栓等一帧 DrawCall）
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable, PartialEq)]
pub struct InstanceRaw {
    /// 4x4 列主序模型变换矩阵
    pub model: [[f32; 4]; 4],
    /// 实例自身颜色（RGBA 0..1）
    pub color: [f32; 4],
}

/// 轴对齐包围盒（mm）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Aabb {
    /// 最小角点
    pub min: [f32; 3],
    /// 最大角点
    pub max: [f32; 3],
}

impl Default for Aabb {
    fn default() -> Self {
        Self::empty()
    }
}

impl Aabb {
    /// 创建空包围盒
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            min: [f32::INFINITY; 3],
            max: [f32::NEG_INFINITY; 3],
        }
    }

    /// 判断是否有效
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.min[0] <= self.max[0] && self.min[1] <= self.max[1] && self.min[2] <= self.max[2]
    }

    /// 扩展包含一个点
    pub fn expand_point(&mut self, p: [f32; 3]) {
        for (i, &val) in p.iter().enumerate() {
            self.min[i] = self.min[i].min(val);
            self.max[i] = self.max[i].max(val);
        }
    }

    /// 合并另一个包围盒
    pub fn union(&mut self, other: &Self) {
        if !other.is_valid() {
            return;
        }
        self.expand_point(other.min);
        self.expand_point(other.max);
    }

    /// 包围盒中心点
    #[must_use]
    pub fn center(&self) -> Vec3 {
        if !self.is_valid() {
            return Vec3::ZERO;
        }
        Vec3::new(
            0.5 * (self.min[0] + self.max[0]),
            0.5 * (self.min[1] + self.max[1]),
            0.5 * (self.min[2] + self.max[2]),
        )
    }

    /// 包围盒对角线长度（mm）
    #[must_use]
    pub fn diagonal(&self) -> f32 {
        if !self.is_valid() {
            return 1000.0;
        }
        let dx = self.max[0] - self.min[0];
        let dy = self.max[1] - self.min[1];
        let dz = self.max[2] - self.min[2];
        (dx * dx + dy * dy + dz * dz).sqrt().max(1.0)
    }

    /// 判断两个包围盒是否相交（含安全净距容差 mm）
    #[must_use]
    pub fn intersects_with_clearance(&self, other: &Self, clearance_mm: f32) -> bool {
        if !self.is_valid() || !other.is_valid() {
            return false;
        }
        self.min[0] - clearance_mm <= other.max[0]
            && self.max[0] + clearance_mm >= other.min[0]
            && self.min[1] - clearance_mm <= other.max[1]
            && self.max[1] + clearance_mm >= other.min[1]
            && self.min[2] - clearance_mm <= other.max[2]
            && self.max[2] + clearance_mm >= other.min[2]
    }
}

/// CAD 实体双通道网格（实体三角面 + 黑色工程轮廓折痕线）
#[derive(Debug, Clone, Default)]
pub struct CadMesh {
    /// 三角网格顶点
    pub vertices: Vec<MeshVertex>,
    /// 三角形索引
    pub indices: Vec<u32>,
    /// 工程硬边线（每 2 个顶点构成一条锐利黑色线段）
    pub edge_positions: Vec<[f32; 3]>,
}

impl CadMesh {
    /// 计算包围盒
    #[must_use]
    pub fn compute_aabb(&self) -> Aabb {
        let mut aabb = Aabb::empty();
        for v in &self.vertices {
            aabb.expand_point(v.position);
        }
        aabb
    }

    /// 合并另一个网格（附带刚体变换矩阵）
    pub fn append_transformed(&mut self, other: &Self, transform: Mat4) {
        let base_idx = self.vertices.len() as u32;
        let normal_mat = transform.inverse().transpose();
        self.vertices.reserve(other.vertices.len());
        for v in &other.vertices {
            let p = transform.transform_point3(Vec3::from(v.position));
            let n = normal_mat
                .transform_vector3(Vec3::from(v.normal))
                .normalize_or_zero();
            self.vertices.push(MeshVertex {
                position: p.to_array(),
                normal: n.to_array(),
            });
        }
        self.indices.reserve(other.indices.len());
        for &idx in &other.indices {
            self.indices.push(base_idx + idx);
        }
        self.edge_positions.reserve(other.edge_positions.len());
        for &ep in &other.edge_positions {
            let p = transform.transform_point3(Vec3::from(ep));
            self.edge_positions.push(p.to_array());
        }
    }

    /// 按统一缩放系数与平移偏移生成新的网格副本（用于外部参考底模单位换算与定位）
    #[must_use]
    pub fn scaled_translated(&self, scale: f32, offset_mm: [f32; 3]) -> Self {
        let s = if scale.is_finite() && scale > 1e-6 {
            scale
        } else {
            1.0
        };
        let mut out = Self::default();
        let xform = Mat4::from_translation(Vec3::from(offset_mm)) * Mat4::from_scale(Vec3::splat(s));
        out.append_transformed(self, xform);
        out
    }
}

/// 单个构件精确物理属性汇总（1:1 对齐 GHPV 属性栏）
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PhysicalProps {
    /// 单件净重（kg）
    pub weight_kg: f64,
    /// 金属实体体积（m³）
    pub solid_volume_m3: f64,
    /// 内容积 / 盛水容积（m³）
    pub internal_volume_m3: f64,
    /// 外表面积（m²，用于油漆与保温核算）
    pub outer_area_m2: f64,
    /// 内表面积（m²，用于湖阳特种防腐内衬核算）
    pub inner_area_m2: f64,
    /// 质心距元件起始端面的轴向距离（mm）
    pub cg_offset_mm: f64,
    /// 质心世界坐标（mm）
    pub cg_world_mm: [f64; 3],
    /// 展开长度或毛坯直径（mm）
    pub unfold_length_mm: f64,
}

/// 核准国标核心几何解析公式（严守工程红线）
pub mod formulas {
    use super::PI;

    /// GB/T 25198 标准 2:1 椭圆封头曲面面积（m²）：严格为 `1.084 * Di²`（含单位 mm -> m）
    #[must_use]
    pub fn elliptical_head_2to1_surface_area_m2(di_mm: f64, straight_flange_mm: f64) -> f64 {
        let di_m = di_mm / 1000.0;
        let h_m = straight_flange_mm / 1000.0;
        1.084 * di_m * di_m + PI * di_m * h_m
    }

    /// 2:1 椭圆封头内容积（m³）：`π * Di³ / 24 + π * Di² / 4 * h`
    #[must_use]
    pub fn elliptical_head_2to1_volume_m3(di_mm: f64, straight_flange_mm: f64) -> f64 {
        let di_m = di_mm / 1000.0;
        let h_m = straight_flange_mm / 1000.0;
        (PI * di_m.powi(3) / 24.0) + (PI * di_m * di_m / 4.0) * h_m
    }

    /// GB/T 25198 椭圆封头近似展开毛坯直径（mm）
    #[must_use]
    pub fn elliptical_head_blank_diameter_mm(di_mm: f64, straight_flange_mm: f64, thk_mm: f64) -> f64 {
        let dm = di_mm + thk_mm;
        (1.38 * dm * dm + 4.0 * dm * straight_flange_mm).sqrt()
    }

    /// 圆筒实体体积（m³）
    #[must_use]
    pub fn cylinder_solid_volume_m3(di_mm: f64, thk_mm: f64, length_mm: f64) -> f64 {
        let ri = di_mm / 2000.0;
        let ro = (di_mm + 2.0 * thk_mm) / 2000.0;
        let l = length_mm / 1000.0;
        PI * (ro * ro - ri * ri) * l
    }

    /// 圆筒内容积（m³）
    #[must_use]
    pub fn cylinder_internal_volume_m3(di_mm: f64, length_mm: f64) -> f64 {
        let ri = di_mm / 2000.0;
        let l = length_mm / 1000.0;
        PI * ri * ri * l
    }

    /// 截锥壳实体体积（m³）与内外表面积（m²）
    #[must_use]
    pub fn cone_props(
        d1_mm: f64,
        d2_mm: f64,
        thk_mm: f64,
        length_mm: f64,
    ) -> (f64, f64, f64, f64) {
        let r1 = d1_mm / 2000.0;
        let r2 = d2_mm / 2000.0;
        let t = thk_mm / 1000.0;
        let h = length_mm / 1000.0;
        let slant = ((r2 - r1).powi(2) + h * h).sqrt();
        let inner_area = PI * (r1 + r2) * slant;
        let outer_area = PI * (r1 + t + r2 + t) * slant;
        let mid_area = 0.5 * (inner_area + outer_area);
        let solid_vol = mid_area * t;
        let inner_vol = (PI * h / 3.0) * (r1 * r1 + r1 * r2 + r2 * r2);
        (solid_vol, inner_vol, outer_area, inner_area)
    }
}

#[cfg(test)]
mod tests {
    use super::formulas::*;

    #[test]
    fn verify_elliptical_head_area_formula_redline() {
        // 红线检验：Di=1000mm, h=0mm 时曲面面积严格为 1.084 * 1.0^2 = 1.084 m²
        let area = elliptical_head_2to1_surface_area_m2(1000.0, 0.0);
        assert!((area - 1.084).abs() < 1e-9);
    }
}
