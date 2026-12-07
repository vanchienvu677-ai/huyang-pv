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
use glam::{Mat3, Mat4, Vec3};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

static NEXT_SHARED_MESH_UID: AtomicU64 = AtomicU64::new(1);
static NEXT_SHARED_INSTANCES_UID: AtomicU64 = AtomicU64::new(1);

fn next_mesh_uid() -> u64 {
    NEXT_SHARED_MESH_UID.fetch_add(1, Ordering::Relaxed)
}

fn next_instances_uid() -> u64 {
    NEXT_SHARED_INSTANCES_UID.fetch_add(1, Ordering::Relaxed)
}

pub mod bvh;
pub mod clearance;
pub mod drafting;
pub mod mesh_io;
pub mod smooth_normals;
pub use bvh::{Bvh, MeshBvh, ray_intersects_aabb_t_min};
pub use clearance::mesh_pair_clearance_mm;
pub use drafting::{
    BoundingBox2D, CadLayer, DrawingSheet, Entity2D, LayerMask, LayerTable, TextAlign,
};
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

    /// 合并另一个网格（附带刚体或仿射变换矩阵，纯恒等/正交刚体自动跳过 4×4 求逆）
    pub fn append_transformed(&mut self, other: &Self, transform: Mat4) {
        let base_idx = self.vertices.len() as u32;
        if transform == Mat4::IDENTITY {
            self.vertices.extend_from_slice(&other.vertices);
            self.indices.reserve(other.indices.len());
            for &idx in &other.indices {
                self.indices.push(base_idx + idx);
            }
            self.edge_positions.extend_from_slice(&other.edge_positions);
            return;
        }

        let m3 = Mat3::from_mat4(transform);
        let c0 = m3.x_axis.length_squared();
        let c1 = m3.y_axis.length_squared();
        let c2 = m3.z_axis.length_squared();
        let is_uniform_orthogonal = (c0 - c1).abs() < 1e-4 * c0.max(1.0)
            && (c1 - c2).abs() < 1e-4 * c1.max(1.0)
            && m3.x_axis.dot(m3.y_axis).abs() < 1e-4 * c0.max(1.0)
            && m3.y_axis.dot(m3.z_axis).abs() < 1e-4 * c1.max(1.0)
            && m3.z_axis.dot(m3.x_axis).abs() < 1e-4 * c2.max(1.0);

        self.vertices.reserve(other.vertices.len());
        if is_uniform_orthogonal {
            let inv_scale = if (c0 - 1.0).abs() < 1e-5 {
                1.0
            } else if c0 > 1e-12 {
                1.0 / c0.sqrt()
            } else {
                1.0
            };
            for v in &other.vertices {
                let p = transform.transform_point3(Vec3::from(v.position));
                let n = (m3.mul_vec3(Vec3::from(v.normal)) * inv_scale).normalize_or_zero();
                self.vertices.push(MeshVertex {
                    position: p.to_array(),
                    normal: n.to_array(),
                });
            }
        } else {
            let normal_mat = transform.inverse().transpose();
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
        let xform =
            Mat4::from_translation(Vec3::from(offset_mm)) * Mat4::from_scale(Vec3::splat(s));
        out.append_transformed(self, xform);
        out
    }

    /// 判断网格是否为闭合水密实体（按 0.01mm 量化合并硬边法线分裂顶点，每条无向边须出现偶数次）
    ///
    /// 使用规范顶点排序 + `u64` 无向边排序替代大键 `HashMap`，兼顾大网格低内存占用与缓存友好性。
    #[must_use]
    pub fn is_watertight_closed(&self) -> bool {
        let verts = &self.vertices;
        let indices = &self.indices;
        if verts.len() < 4 || indices.len() < 12 {
            return false;
        }
        let quantize = |p: [f32; 3]| -> Option<[i64; 3]> {
            if !p[0].is_finite() || !p[1].is_finite() || !p[2].is_finite() {
                return None;
            }
            Some([
                (f64::from(p[0]) * 100.0).round() as i64,
                (f64::from(p[1]) * 100.0).round() as i64,
                (f64::from(p[2]) * 100.0).round() as i64,
            ])
        };

        // 仅量化并合并三角形实际引用的顶点，语义与直接查顶点数组一致
        let mut canon_id = vec![u32::MAX; verts.len()];
        let mut unique_verts: Vec<([i64; 3], u32)> = Vec::with_capacity(verts.len());
        for tri in indices.as_chunks::<3>().0 {
            for &idx in tri {
                let idx_usize = idx as usize;
                let Some(v) = verts.get(idx_usize) else {
                    return false;
                };
                if canon_id[idx_usize] == u32::MAX {
                    let Some(q) = quantize(v.position) else {
                        return false;
                    };
                    // 临时写入 0 作为“已入组待编号”哨兵，避免重复量化与重复入表
                    canon_id[idx_usize] = 0;
                    unique_verts.push((q, idx));
                }
            }
        }
        if unique_verts.len() < 4 {
            return false;
        }
        unique_verts.sort_unstable_by_key(|entry| entry.0);
        let mut group_id = 0_u32;
        let mut prev_coord = unique_verts[0].0;
        for &(coord, orig_idx) in &unique_verts {
            if coord != prev_coord {
                group_id += 1;
                prev_coord = coord;
            }
            canon_id[orig_idx as usize] = group_id;
        }

        let mut edges: Vec<u64> = Vec::with_capacity(indices.len());
        let mut valid_tris = 0_usize;
        for tri in indices.as_chunks::<3>().0 {
            let c0 = canon_id[tri[0] as usize];
            let c1 = canon_id[tri[1] as usize];
            let c2 = canon_id[tri[2] as usize];
            if c0 == c1 || c1 == c2 || c2 == c0 {
                continue;
            }
            valid_tris += 1;
            for (a, b) in [(c0, c1), (c1, c2), (c2, c0)] {
                let (lo, hi) = if a < b { (a, b) } else { (b, a) };
                edges.push((u64::from(lo) << 32) | u64::from(hi));
            }
        }
        if valid_tris < 4 || edges.is_empty() {
            return false;
        }
        edges.sort_unstable();
        let mut i = 0;
        while i < edges.len() {
            let edge = edges[i];
            let start = i;
            i += 1;
            while i < edges.len() && edges[i] == edge {
                i += 1;
            }
            if (i - start) % 2 != 0 {
                return false;
            }
        }
        true
    }
}

#[derive(Debug, Clone)]
struct SharedMeshInner {
    uid: u64,
    mesh: CadMesh,
    bvh: OnceLock<MeshBvh>,
    aabb: OnceLock<Aabb>,
    watertight: OnceLock<bool>,
}

impl Default for SharedMeshInner {
    fn default() -> Self {
        Self {
            uid: next_mesh_uid(),
            mesh: CadMesh::default(),
            bvh: OnceLock::new(),
            aabb: OnceLock::new(),
            watertight: OnceLock::new(),
        }
    }
}

/// 原子引用计数零拷贝共享网格句柄（附带单调 `uid` 与惰性三角形 BVH / AABB / 水密性缓存）
///
/// 借鉴 SolidCraft `SharedTris` / `app-perf-one-copy` 原则：
/// - 缓存命中、场景传参、引擎与渲染器同步时仅递增 `Arc` 计数，零顶点/索引内存拷贝；
/// - 写入修改时通过 Copy-on-Write 仅克隆被更改实体并递增 `uid`、重置空间索引；
/// - 向后实现 `Deref<Target = CadMesh>`，全部只读字段访问保持零改动兼容。
#[derive(Debug, Clone, Default)]
pub struct SharedMesh(Arc<SharedMeshInner>);

impl SharedMesh {
    /// 从独占 `CadMesh` 封装共享网格句柄
    #[must_use]
    pub fn new(mesh: CadMesh) -> Self {
        Self(Arc::new(SharedMeshInner {
            uid: next_mesh_uid(),
            mesh,
            bvh: OnceLock::new(),
            aabb: OnceLock::new(),
            watertight: OnceLock::new(),
        }))
    }

    /// 获取全局单调递增逻辑版本号（供 GPU Buffer 增量复用进行零 ABA 碰撞判等）
    #[must_use]
    pub fn uid(&self) -> u64 {
        self.0.uid
    }

    /// 惰性构建并复用当前网格的三角形 BVH（首次拾取时初始化一次，全程并发只读无锁）
    #[must_use]
    pub fn bvh(&self) -> &MeshBvh {
        self.0.bvh.get_or_init(|| MeshBvh::from_mesh(&self.0.mesh))
    }

    /// 惰性缓存局部包围盒
    #[must_use]
    pub fn cached_aabb(&self) -> Aabb {
        *self.0.aabb.get_or_init(|| self.0.mesh.compute_aabb())
    }

    /// 惰性判定并缓存闭合水密实体标记（供剖切 Stencil 封口防泄漏判断）
    #[must_use]
    pub fn is_closed_solid(&self) -> bool {
        *self
            .0
            .watertight
            .get_or_init(|| self.0.mesh.is_watertight_closed())
    }
}

impl From<CadMesh> for SharedMesh {
    fn from(mesh: CadMesh) -> Self {
        Self::new(mesh)
    }
}

impl Deref for SharedMesh {
    type Target = CadMesh;

    fn deref(&self) -> &Self::Target {
        &self.0.mesh
    }
}

impl DerefMut for SharedMesh {
    fn deref_mut(&mut self) -> &mut Self::Target {
        let inner = Arc::make_mut(&mut self.0);
        inner.uid = next_mesh_uid();
        inner.bvh = OnceLock::new();
        inner.aabb = OnceLock::new();
        inner.watertight = OnceLock::new();
        &mut inner.mesh
    }
}

impl AsRef<CadMesh> for SharedMesh {
    fn as_ref(&self) -> &CadMesh {
        &self.0.mesh
    }
}

#[derive(Debug)]
struct SharedInstancesInner {
    uid: u64,
    items: Vec<InstanceRaw>,
    spatial_cache: Mutex<Vec<([u32; 6], Arc<InstanceSpatialCache>)>>,
}

/// 同一实例化批同时保留的多原型空间缓存槽位上限（防止主网格与 LOD 交替访问触发缓存抖动）
const MAX_SPATIAL_CACHE_SLOTS: usize = 4;

#[derive(Debug, Clone)]
struct InstanceSpatialCache {
    world_aabbs: Arc<[Aabb]>,
    instance_bvh: OnceLock<Arc<Bvh>>,
}

impl Clone for SharedInstancesInner {
    fn clone(&self) -> Self {
        let spatial_cache = self
            .spatial_cache
            .lock()
            .map(|cache| cache.clone())
            .unwrap_or_default();
        Self {
            uid: self.uid,
            items: self.items.clone(),
            spatial_cache: Mutex::new(spatial_cache),
        }
    }
}

impl Default for SharedInstancesInner {
    fn default() -> Self {
        Self {
            uid: next_instances_uid(),
            items: Vec::new(),
            spatial_cache: Mutex::new(Vec::new()),
        }
    }
}

/// 原子引用计数零拷贝共享实例化变换句柄（内置单调 `uid` 与惰性实例级 BVH 缓存）
#[derive(Debug, Clone, Default)]
pub struct SharedInstances(Arc<SharedInstancesInner>);

impl SharedInstances {
    /// 从实例化矩阵数组构造共享句柄
    #[must_use]
    pub fn new(items: Vec<InstanceRaw>) -> Self {
        Self(Arc::new(SharedInstancesInner {
            uid: next_instances_uid(),
            items,
            spatial_cache: Mutex::new(Vec::new()),
        }))
    }

    /// 获取全局单调递增逻辑版本号（供 GPU `instance_buf` 跨版本零 ABA 复用判等）
    #[must_use]
    pub fn uid(&self) -> u64 {
        self.0.uid
    }

    /// 获取可变实例数组（Copy-on-Write，仅首次变更且被多方共享时深拷贝并分配新 `uid`）
    pub fn make_mut(&mut self) -> &mut Vec<InstanceRaw> {
        let inner = Arc::make_mut(&mut self.0);
        inner.uid = next_instances_uid();
        if let Ok(mut cache) = inner.spatial_cache.lock() {
            cache.clear();
        }
        &mut inner.items
    }

    /// 获取基于全部实例世界包围盒的惰性 BVH（仅首次射线拾取时按需构建并缓存在对应槽位）
    #[must_use]
    pub fn instance_bvh(&self, unit_aabb: &Aabb) -> Arc<Bvh> {
        let entry = self.spatial_cache(unit_aabb);
        Arc::clone(
            entry
                .instance_bvh
                .get_or_init(|| Arc::new(Bvh::new(&entry.world_aabbs))),
        )
    }

    /// 基于单位原型网格局部 `unit_aabb` 惰性计算并缓存全部实例的世界空间紧致 AABB（不迫建 BVH）
    #[must_use]
    pub fn world_aabbs(&self, unit_aabb: &Aabb) -> Arc<[Aabb]> {
        Arc::clone(&self.spatial_cache(unit_aabb).world_aabbs)
    }

    fn spatial_cache(&self, unit_aabb: &Aabb) -> Arc<InstanceSpatialCache> {
        let key = aabb_cache_key(unit_aabb);
        if let Ok(mut cache) = self.0.spatial_cache.lock()
            && let Some(pos) = cache.iter().position(|(k, _)| *k == key)
        {
            let entry = Arc::clone(&cache[pos].1);
            if pos + 1 < cache.len() {
                let item = cache.remove(pos);
                cache.push(item);
            }
            return entry;
        }

        let world_aabbs: Arc<[Aabb]> = if unit_aabb.is_valid() {
            let mut list = Vec::with_capacity(self.0.items.len());
            let local_center = unit_aabb.center();
            let local_half_extents = Vec3::new(
                0.5 * (unit_aabb.max[0] - unit_aabb.min[0]),
                0.5 * (unit_aabb.max[1] - unit_aabb.min[1]),
                0.5 * (unit_aabb.max[2] - unit_aabb.min[2]),
            );
            for instance in &self.0.items {
                let model = Mat4::from_cols_array_2d(&instance.model);
                let world_center = model.transform_point3(local_center);
                let world_half_extents = model.x_axis.truncate().abs() * local_half_extents.x
                    + model.y_axis.truncate().abs() * local_half_extents.y
                    + model.z_axis.truncate().abs() * local_half_extents.z;
                list.push(Aabb {
                    min: (world_center - world_half_extents).to_array(),
                    max: (world_center + world_half_extents).to_array(),
                });
            }
            Arc::from(list)
        } else {
            Arc::from(Vec::<Aabb>::new())
        };
        let entry = Arc::new(InstanceSpatialCache {
            world_aabbs,
            instance_bvh: OnceLock::new(),
        });

        if let Ok(mut cache) = self.0.spatial_cache.lock() {
            if let Some(pos) = cache.iter().position(|(k, _)| *k == key) {
                return Arc::clone(&cache[pos].1);
            }
            if cache.len() >= MAX_SPATIAL_CACHE_SLOTS {
                cache.remove(0);
            }
            cache.push((key, Arc::clone(&entry)));
        }
        entry
    }
}

fn aabb_cache_key(aabb: &Aabb) -> [u32; 6] {
    [
        aabb.min[0].to_bits(),
        aabb.min[1].to_bits(),
        aabb.min[2].to_bits(),
        aabb.max[0].to_bits(),
        aabb.max[1].to_bits(),
        aabb.max[2].to_bits(),
    ]
}

impl From<Vec<InstanceRaw>> for SharedInstances {
    fn from(items: Vec<InstanceRaw>) -> Self {
        Self::new(items)
    }
}

impl Deref for SharedInstances {
    type Target = [InstanceRaw];

    fn deref(&self) -> &Self::Target {
        &self.0.items
    }
}

impl AsRef<[InstanceRaw]> for SharedInstances {
    fn as_ref(&self) -> &[InstanceRaw] {
        &self.0.items
    }
}

impl<'a> IntoIterator for &'a SharedInstances {
    type Item = &'a InstanceRaw;
    type IntoIter = std::slice::Iter<'a, InstanceRaw>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.items.iter()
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
    pub fn elliptical_head_blank_diameter_mm(
        di_mm: f64,
        straight_flange_mm: f64,
        thk_mm: f64,
    ) -> f64 {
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
    pub fn cone_props(d1_mm: f64, d2_mm: f64, thk_mm: f64, length_mm: f64) -> (f64, f64, f64, f64) {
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

    #[test]
    fn shared_mesh_and_instances_support_zero_copy_sharing_and_cow_isolation() {
        use super::{CadMesh, InstanceRaw, MeshVertex, SharedInstances, SharedMesh};
        use glam::Mat4;

        let base = CadMesh {
            vertices: vec![
                MeshVertex {
                    position: [0.0, 0.0, 0.0],
                    normal: [0.0, 0.0, 1.0],
                },
                MeshVertex {
                    position: [10.0, 0.0, 0.0],
                    normal: [0.0, 0.0, 1.0],
                },
                MeshVertex {
                    position: [0.0, 10.0, 0.0],
                    normal: [0.0, 0.0, 1.0],
                },
            ],
            indices: vec![0, 1, 2],
            ..Default::default()
        };

        let m1 = SharedMesh::new(base.clone());
        let uid1 = m1.uid();
        let mut m2 = m1.clone();
        assert_eq!(m1.uid(), m2.uid(), "未修改克隆应 O(1) 共享底层 uid");
        let bvh_ptr_before = std::ptr::from_ref(m1.bvh());
        assert_eq!(std::ptr::from_ref(m2.bvh()), bvh_ptr_before);

        // 触发 Copy-on-Write 后仅改写副本，原对象 uid、顶点与 BVH 均不受影响
        m2.vertices[2].position[1] = 20.0;
        assert_ne!(m1.uid(), m2.uid());
        assert_eq!(m1.uid(), uid1);
        assert!((m1.vertices[2].position[1] - 10.0).abs() < 1e-6);
        assert!((m2.cached_aabb().max[1] - 20.0).abs() < 1e-4);

        // 释放重建同名结构不会发生 ABA uid 碰撞，即便原地独占 DerefMut 也会刷新 uid
        let mut m3 = SharedMesh::new(base);
        let uid3_before = m3.uid();
        assert_ne!(uid3_before, uid1);
        m3.vertices[0].position[0] = 1.0;
        assert_ne!(m3.uid(), uid3_before);

        let unit_aabb = m1.cached_aabb();
        let inst1 = SharedInstances::new(vec![
            InstanceRaw {
                model: Mat4::from_translation(glam::Vec3::X * 5.0).to_cols_array_2d(),
                color: [1.0; 4],
            },
            InstanceRaw {
                model: Mat4::from_translation(glam::Vec3::Y * 15.0).to_cols_array_2d(),
                color: [1.0; 4],
            },
        ]);
        let mut inst2 = inst1.clone();
        assert_eq!(inst1.uid(), inst2.uid());
        assert_eq!(inst1.world_aabbs(&unit_aabb).len(), 2);
        let hit_inst0 = inst1.instance_bvh(&unit_aabb).nearest(
            glam::Vec3::new(0.0, 2.0, 0.0),
            glam::Vec3::X,
            100.0,
            |idx, _| Some(idx as f32 + 1.0),
        );
        assert_eq!(hit_inst0, Some((1.0, 0)));

        inst2.make_mut().push(InstanceRaw {
            model: Mat4::IDENTITY.to_cols_array_2d(),
            color: [1.0; 4],
        });
        assert_ne!(inst1.uid(), inst2.uid());
        assert_eq!(inst1.len(), 2);
        assert_eq!(inst2.len(), 3);
        assert_eq!(inst2.world_aabbs(&unit_aabb).len(), 3);
    }

    #[test]
    fn shared_instance_spatial_cache_tracks_each_prototype_bounds() {
        use super::{Aabb, InstanceRaw, SharedInstances};
        use glam::{Mat4, Vec3};

        let instances = SharedInstances::new(vec![InstanceRaw {
            model: Mat4::from_translation(Vec3::X * 5.0).to_cols_array_2d(),
            color: [1.0; 4],
        }]);
        let small = Aabb {
            min: [-1.0; 3],
            max: [1.0; 3],
        };
        let large = Aabb {
            min: [-10.0; 3],
            max: [10.0; 3],
        };

        let small_bounds = instances.world_aabbs(&small);
        let large_bounds = instances.world_aabbs(&large);
        assert!((small_bounds[0].min[0] - 4.0).abs() < 1e-5);
        assert!((large_bounds[0].min[0] + 5.0).abs() < 1e-5);
        assert_eq!(instances.instance_bvh(&small).bounds(), small_bounds[0]);
        assert_eq!(instances.instance_bvh(&large).bounds(), large_bounds[0]);
    }

    #[test]
    fn shared_mesh_is_closed_solid_matches_closed_box_and_rejects_open_or_nan() {
        use super::{CadMesh, MeshVertex, SharedMesh};

        // 封闭立方体（12 个三角形，所有无向边成对出现）
        let p = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
            [10.0, 0.0, 10.0],
            [10.0, 10.0, 10.0],
            [0.0, 10.0, 10.0],
        ];
        let tris: [[u32; 3]; 12] = [
            [0, 2, 1],
            [0, 3, 2],
            [4, 5, 6],
            [4, 6, 7],
            [0, 1, 5],
            [0, 5, 4],
            [2, 3, 7],
            [2, 7, 6],
            [0, 4, 7],
            [0, 7, 3],
            [1, 2, 6],
            [1, 6, 5],
        ];
        let closed = SharedMesh::new(CadMesh {
            vertices: p
                .into_iter()
                .map(|position| MeshVertex {
                    position,
                    normal: [0.0, 0.0, 1.0],
                })
                .collect(),
            indices: tris.into_iter().flatten().collect(),
            ..Default::default()
        });
        assert!(closed.is_closed_solid());

        // 拆掉一个面即开口，必须判定为 false
        let mut open = closed.clone();
        open.indices.truncate(30);
        assert!(!open.is_closed_solid());

        // 含 NaN 坐标判定为 false
        let mut bad = closed;
        bad.vertices[0].position[0] = f32::NAN;
        assert!(!bad.is_closed_solid());
    }

    #[test]
    fn shared_instances_concurrent_multi_aabb_spatial_cache_is_lock_safe_and_consistent() {
        use super::{Aabb, InstanceRaw, SharedInstances};
        use glam::{Mat4, Vec3};

        let items: Vec<InstanceRaw> = (0..128)
            .map(|i| InstanceRaw {
                model: Mat4::from_translation(Vec3::new((i as f32) * 15.0, 0.0, 0.0))
                    .to_cols_array_2d(),
                color: [1.0; 4],
            })
            .collect();
        let instances = SharedInstances::new(items);
        let aabb_lo = Aabb {
            min: [-1.0, -1.0, -1.0],
            max: [1.0, 1.0, 1.0],
        };
        let aabb_hi = Aabb {
            min: [-5.0, -5.0, -5.0],
            max: [5.0, 5.0, 5.0],
        };

        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for tid in 0..4usize {
                let inst_ref = &instances;
                handles.push(scope.spawn(move || {
                    for iter in 0..40usize {
                        if (tid + iter) % 2 == 0 {
                            let bounds = inst_ref.world_aabbs(&aabb_lo);
                            assert_eq!(bounds.len(), 128);
                            assert!((bounds[10].min[0] - 149.0).abs() < 1e-4);
                            let bvh = inst_ref.instance_bvh(&aabb_lo);
                            assert!((bvh.bounds().min[0] + 1.0).abs() < 1e-4);
                        } else {
                            let bounds = inst_ref.world_aabbs(&aabb_hi);
                            assert_eq!(bounds.len(), 128);
                            assert!((bounds[10].min[0] - 145.0).abs() < 1e-4);
                            let bvh = inst_ref.instance_bvh(&aabb_hi);
                            assert!((bvh.bounds().min[0] + 5.0).abs() < 1e-4);
                        }
                    }
                }));
            }
            for h in handles {
                assert!(h.join().is_ok());
            }
        });

        // 双原型槽位均未发生清空抖动，可无重建复用同一 Arc<[Aabb]> / Arc<Bvh>
        let b_lo_1 = instances.world_aabbs(&aabb_lo);
        let b_lo_2 = instances.world_aabbs(&aabb_lo);
        let bvh_hi_1 = instances.instance_bvh(&aabb_hi);
        let bvh_hi_2 = instances.instance_bvh(&aabb_hi);
        assert!(std::sync::Arc::ptr_eq(&b_lo_1, &b_lo_2));
        assert!(std::sync::Arc::ptr_eq(&bvh_hi_1, &bvh_hi_2));
    }
}
pub mod conformal_surface;
