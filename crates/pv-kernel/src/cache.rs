//! L2 构件节点级增量几何缓存与零依赖确定性指纹哈希器
//!
//! 解决局部编辑（如修改单个接管、调整工况/内衬/压力或重算重量）时整机 `CadMesh` 与
//! 20,000+ 换热管 `InstanceBatch` 重复构建的性能瓶颈：
//! - 主构件节点按 `(precision, mc, clad, subhide, local_to_world, explode_offset)` 缓存；
//! - 附属件节点按 `(precision, att, parent.kind, ap_frame, parent_radius, local_to_world, explode_offset, subhide)` 独立缓存；
//! - 采用零堆分配 128-bit 双通道 FNV-1a `serde::Serializer` 对完整结构体逐字段指纹化，
//!   新增任意模型字段均自动参与失效判定，杜绝漏字段导致的脏缓存。

use crate::{InstancedFastenerBatch, InstancedTubeBatch, RenderPart};
use glam::{Mat4, Vec3};
use pv_geom::{Aabb, PhysicalProps};
use pv_model::{AssemblyPoint, Attachment, MainComponent, NodeId, PvDocument};
use serde::Serialize;
use serde::ser::{
    self, SerializeMap, SerializeSeq, SerializeStruct, SerializeStructVariant, SerializeTuple,
    SerializeTupleStruct, SerializeTupleVariant,
};
use std::collections::{HashMap, HashSet};
use std::fmt;

/// 128-bit 确定性节点几何指纹
pub(crate) type NodeFingerprint = (u64, u64);

/// 单次 `evaluate_document_cached` 的缓存命中统计（供测试与性能诊断使用）
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheEvalStats {
    /// 主构件缓存命中数
    pub main_hits: usize,
    /// 主构件缓存未命中（重建）数
    pub main_misses: usize,
    /// 附属件缓存命中数
    pub attachment_hits: usize,
    /// 附属件缓存未命中（重建）数
    pub attachment_misses: usize,
}

/// 缓存的单个主构件求值结果（含裙座螺栓座、复层与设备法兰紧固件 GPU 实例化批次）
#[derive(Debug, Clone)]
pub(crate) struct CachedMainNode {
    pub fingerprint: NodeFingerprint,
    pub parts: Vec<RenderPart>,
    pub instanced_fasteners: Vec<InstancedFastenerBatch>,
    pub props: PhysicalProps,
    pub aabb: Aabb,
    pub triangle_count: usize,
    pub instance_count: usize,
}

/// 缓存的单个附属件求值结果（含普通网格、万管与紧固件 GPU Instancing 批次）
#[derive(Debug, Clone)]
pub(crate) struct CachedAttachmentNode {
    pub fingerprint: NodeFingerprint,
    pub parts: Vec<RenderPart>,
    pub instanced_batches: Vec<InstancedTubeBatch>,
    pub instanced_fasteners: Vec<InstancedFastenerBatch>,
    pub props: Option<PhysicalProps>,
    pub aabb: Aabb,
    pub dry_weight_delta: f64,
    pub total_outer_delta: f64,
    pub weighted_cg_delta: [f64; 3],
    pub triangle_count: usize,
    pub instance_count: usize,
}

/// 构件节点级增量几何缓存（挂于 `DocumentTab` 上跨帧/跨命令复用）
#[derive(Debug, Clone, Default)]
pub struct GeometryCache {
    pub(crate) main_nodes: HashMap<NodeId, CachedMainNode>,
    pub(crate) attachment_nodes: HashMap<NodeId, CachedAttachmentNode>,
    pub(crate) last_stats: CacheEvalStats,
}

impl GeometryCache {
    /// 清空全部缓存条目
    pub fn clear(&mut self) {
        self.main_nodes.clear();
        self.attachment_nodes.clear();
        self.last_stats = CacheEvalStats::default();
    }

    /// 获取最近一次 `evaluate_document_cached` 的命中/重建统计
    #[must_use]
    pub const fn last_stats(&self) -> CacheEvalStats {
        self.last_stats
    }

    /// 当前缓存的节点总条目数（主构件 + 附属件）
    #[must_use]
    pub fn cached_entry_count(&self) -> usize {
        self.main_nodes.len() + self.attachment_nodes.len()
    }

    /// 回收已从文档中删除的孤立节点缓存，防止长期编辑内存增长
    pub(crate) fn retain_live_nodes(
        &mut self,
        live_main: &HashSet<NodeId>,
        live_att: &HashSet<NodeId>,
    ) {
        self.main_nodes.retain(|id, _| live_main.contains(id));
        self.attachment_nodes.retain(|id, _| live_att.contains(id));
    }
}

/// 计算主构件段（含壳体开孔、裙座螺栓座、复层与法兰螺栓圈）的 128-bit 指纹
#[must_use]
pub(crate) fn fingerprint_main_node(
    doc: &PvDocument,
    mc: &MainComponent,
    local_to_world: Mat4,
    explode_offset_mm: Vec3,
    precision: u8,
    use_brep: bool,
    eq_bolt_plan: Option<(f32, f32)>,
) -> NodeFingerprint {
    let mut h = FingerprintHasher::new();
    h.feed_u8(precision);
    h.feed_u8(u8::from(use_brep));
    h.feed_f32_slice(&local_to_world.to_cols_array());
    h.feed_f32_slice(&explode_offset_mm.to_array());
    h.feed_serializable(mc);
    let clad = doc.get_clad(mc.id);
    h.feed_serializable(&clad);
    let placement = doc.get_main_placement(mc.id);
    h.feed_serializable(&placement);
    h.feed_serializable(&doc.lining);
    h.feed_serializable(&eq_bolt_plan);
    let subhide_key = format!("__subhide.{}", mc.id);
    h.feed_opt_str(doc.meta.extra_params.get(&subhide_key).map(String::as_str));
    h.finish()
}

/// 计算单个附属件（含接管/鞍座/平台/梯子/万管管束等）的 128-bit 指纹
#[must_use]
pub(crate) fn fingerprint_attachment_node(
    doc: &PvDocument,
    att: &Attachment,
    ap: &AssemblyPoint,
    parent: &MainComponent,
    parent_to_world: Mat4,
    parent_radius_mm: f64,
    parent_explode: Vec3,
    precision: u8,
    use_brep: bool,
) -> NodeFingerprint {
    let mut h = FingerprintHasher::new();
    h.feed_u8(precision);
    h.feed_u8(u8::from(use_brep));
    h.feed_f32_slice(&parent_to_world.to_cols_array());
    h.feed_f64(parent_radius_mm);
    h.feed_f32_slice(&parent_explode.to_array());
    h.feed_serializable(&ap.orientation);
    h.feed_serializable(&ap.custom_frame);
    h.feed_serializable(&parent.kind);
    h.feed_serializable(att);
    h.feed_serializable(&doc.lining);
    let plat_spec = doc.get_platform_spec(att.id);
    h.feed_serializable(&plat_spec);
    let ladder_spec = doc.get_ladder_spec(att.id);
    h.feed_serializable(&ladder_spec);
    let att_extra = doc.get_attachment_extra(att.id);
    h.feed_serializable(&att_extra);
    let subhide_key = format!("__subhide.{}", att.id);
    h.feed_opt_str(doc.meta.extra_params.get(&subhide_key).map(String::as_str));
    h.finish()
}

// ============================================================================
// 零堆分配 128-bit FNV-1a `serde::Serializer`
// ============================================================================

#[derive(Debug)]
struct FingerprintError;

impl fmt::Display for FingerprintError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("fingerprint serialization error")
    }
}

impl std::error::Error for FingerprintError {}

impl ser::Error for FingerprintError {
    fn custom<T: fmt::Display>(_msg: T) -> Self {
        Self
    }
}

struct FingerprintHasher {
    h1: u64,
    h2: u64,
}

impl FingerprintHasher {
    const FNV_OFFSET_1: u64 = 0xcbf2_9ce4_8422_2325;
    const FNV_PRIME_1: u64 = 0x0000_0100_0000_01b3;
    const FNV_OFFSET_2: u64 = 0x8422_2325_cbf2_9ce4;
    const FNV_PRIME_2: u64 = 0x0000_01b3_0000_0100_u64 | 1;

    const fn new() -> Self {
        Self {
            h1: Self::FNV_OFFSET_1,
            h2: Self::FNV_OFFSET_2,
        }
    }

    #[inline]
    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.h1 ^= u64::from(b);
            self.h1 = self.h1.wrapping_mul(Self::FNV_PRIME_1);
            self.h2 ^= u64::from(b).wrapping_add(0x9e);
            self.h2 = self.h2.wrapping_mul(Self::FNV_PRIME_2).rotate_left(7);
        }
    }

    #[inline]
    fn feed_tag(&mut self, tag: u8) {
        self.write_bytes(&[tag]);
    }

    #[inline]
    fn feed_u8(&mut self, v: u8) {
        self.write_bytes(&[b'u', v]);
    }

    #[inline]
    fn feed_f32(&mut self, v: f32) {
        let norm = if v == 0.0 { 0.0_f32 } else { v };
        self.feed_tag(b'f');
        self.write_bytes(&norm.to_bits().to_le_bytes());
    }

    #[inline]
    fn feed_f64(&mut self, v: f64) {
        let norm = if v == 0.0 { 0.0_f64 } else { v };
        self.feed_tag(b'd');
        self.write_bytes(&norm.to_bits().to_le_bytes());
    }

    fn feed_f32_slice(&mut self, vals: &[f32]) {
        self.feed_tag(b'[');
        self.write_bytes(&(vals.len() as u64).to_le_bytes());
        for &v in vals {
            self.feed_f32(v);
        }
    }

    fn feed_opt_str(&mut self, s: Option<&str>) {
        match s {
            Some(text) => {
                self.feed_tag(b'S');
                self.write_bytes(&(text.len() as u64).to_le_bytes());
                self.write_bytes(text.as_bytes());
            }
            None => self.feed_tag(b'N'),
        }
    }

    fn feed_serializable<T: Serialize>(&mut self, value: &T) {
        if value.serialize(&mut *self).is_err() {
            self.feed_tag(b'!');
        }
    }

    const fn finish(&self) -> NodeFingerprint {
        (self.h1, self.h2)
    }
}

impl ser::Serializer for &mut FingerprintHasher {
    type Ok = ();
    type Error = FingerprintError;
    type SerializeSeq = Self;
    type SerializeTuple = Self;
    type SerializeTupleStruct = Self;
    type SerializeTupleVariant = Self;
    type SerializeMap = Self;
    type SerializeStruct = Self;
    type SerializeStructVariant = Self;

    fn serialize_bool(self, v: bool) -> Result<(), Self::Error> {
        self.write_bytes(&[b'b', u8::from(v)]);
        Ok(())
    }

    fn serialize_i8(self, v: i8) -> Result<(), Self::Error> {
        self.feed_tag(b'i');
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_i16(self, v: i16) -> Result<(), Self::Error> {
        self.feed_tag(b'i');
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_i32(self, v: i32) -> Result<(), Self::Error> {
        self.feed_tag(b'i');
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_i64(self, v: i64) -> Result<(), Self::Error> {
        self.feed_tag(b'i');
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_i128(self, v: i128) -> Result<(), Self::Error> {
        self.feed_tag(b'I');
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_u8(self, v: u8) -> Result<(), Self::Error> {
        self.feed_tag(b'u');
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_u16(self, v: u16) -> Result<(), Self::Error> {
        self.feed_tag(b'u');
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_u32(self, v: u32) -> Result<(), Self::Error> {
        self.feed_tag(b'u');
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_u64(self, v: u64) -> Result<(), Self::Error> {
        self.feed_tag(b'u');
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_u128(self, v: u128) -> Result<(), Self::Error> {
        self.feed_tag(b'U');
        self.write_bytes(&v.to_le_bytes());
        Ok(())
    }

    fn serialize_f32(self, v: f32) -> Result<(), Self::Error> {
        self.feed_f32(v);
        Ok(())
    }

    fn serialize_f64(self, v: f64) -> Result<(), Self::Error> {
        self.feed_f64(v);
        Ok(())
    }

    fn serialize_char(self, v: char) -> Result<(), Self::Error> {
        self.feed_tag(b'c');
        self.write_bytes(&(v as u32).to_le_bytes());
        Ok(())
    }

    fn serialize_str(self, v: &str) -> Result<(), Self::Error> {
        self.feed_tag(b's');
        self.write_bytes(&(v.len() as u64).to_le_bytes());
        self.write_bytes(v.as_bytes());
        Ok(())
    }

    fn serialize_bytes(self, v: &[u8]) -> Result<(), Self::Error> {
        self.feed_tag(b'B');
        self.write_bytes(&(v.len() as u64).to_le_bytes());
        self.write_bytes(v);
        Ok(())
    }

    fn serialize_none(self) -> Result<(), Self::Error> {
        self.feed_tag(b'0');
        Ok(())
    }

    fn serialize_some<T: ?Sized + Serialize>(self, value: &T) -> Result<(), Self::Error> {
        self.feed_tag(b'1');
        value.serialize(self)
    }

    fn serialize_unit(self) -> Result<(), Self::Error> {
        self.feed_tag(b'z');
        Ok(())
    }

    fn serialize_unit_struct(self, name: &'static str) -> Result<(), Self::Error> {
        self.feed_tag(b'Z');
        self.write_bytes(name.as_bytes());
        Ok(())
    }

    fn serialize_unit_variant(
        self,
        _name: &'static str,
        variant_index: u32,
        variant: &'static str,
    ) -> Result<(), Self::Error> {
        self.feed_tag(b'E');
        self.write_bytes(&variant_index.to_le_bytes());
        self.write_bytes(variant.as_bytes());
        Ok(())
    }

    fn serialize_newtype_struct<T: ?Sized + Serialize>(
        self,
        name: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        self.feed_tag(b'W');
        self.write_bytes(name.as_bytes());
        value.serialize(self)
    }

    fn serialize_newtype_variant<T: ?Sized + Serialize>(
        self,
        _name: &'static str,
        variant_index: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        self.feed_tag(b'V');
        self.write_bytes(&variant_index.to_le_bytes());
        self.write_bytes(variant.as_bytes());
        value.serialize(self)
    }

    fn serialize_seq(self, len: Option<usize>) -> Result<Self::SerializeSeq, Self::Error> {
        self.feed_tag(b'[');
        if let Some(n) = len {
            self.write_bytes(&(n as u64).to_le_bytes());
        }
        Ok(self)
    }

    fn serialize_tuple(self, len: usize) -> Result<Self::SerializeTuple, Self::Error> {
        self.feed_tag(b'(');
        self.write_bytes(&(len as u64).to_le_bytes());
        Ok(self)
    }

    fn serialize_tuple_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleStruct, Self::Error> {
        self.feed_tag(b'T');
        self.write_bytes(name.as_bytes());
        self.write_bytes(&(len as u64).to_le_bytes());
        Ok(self)
    }

    fn serialize_tuple_variant(
        self,
        _name: &'static str,
        variant_index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleVariant, Self::Error> {
        self.feed_tag(b'Q');
        self.write_bytes(&variant_index.to_le_bytes());
        self.write_bytes(variant.as_bytes());
        self.write_bytes(&(len as u64).to_le_bytes());
        Ok(self)
    }

    fn serialize_map(self, len: Option<usize>) -> Result<Self::SerializeMap, Self::Error> {
        self.feed_tag(b'{');
        if let Some(n) = len {
            self.write_bytes(&(n as u64).to_le_bytes());
        }
        Ok(self)
    }

    fn serialize_struct(
        self,
        name: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStruct, Self::Error> {
        self.feed_tag(b'R');
        self.write_bytes(name.as_bytes());
        self.write_bytes(&(len as u64).to_le_bytes());
        Ok(self)
    }

    fn serialize_struct_variant(
        self,
        _name: &'static str,
        variant_index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStructVariant, Self::Error> {
        self.feed_tag(b'X');
        self.write_bytes(&variant_index.to_le_bytes());
        self.write_bytes(variant.as_bytes());
        self.write_bytes(&(len as u64).to_le_bytes());
        Ok(self)
    }
}

impl SerializeSeq for &mut FingerprintHasher {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.feed_tag(b']');
        Ok(())
    }
}

impl SerializeTuple for &mut FingerprintHasher {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_element<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.feed_tag(b')');
        Ok(())
    }
}

impl SerializeTupleStruct for &mut FingerprintHasher {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.feed_tag(b')');
        Ok(())
    }
}

impl SerializeTupleVariant for &mut FingerprintHasher {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_field<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.feed_tag(b')');
        Ok(())
    }
}

impl SerializeMap for &mut FingerprintHasher {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_key<T: ?Sized + Serialize>(&mut self, key: &T) -> Result<(), Self::Error> {
        key.serialize(&mut **self)
    }
    fn serialize_value<T: ?Sized + Serialize>(&mut self, value: &T) -> Result<(), Self::Error> {
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.feed_tag(b'}');
        Ok(())
    }
}

impl SerializeStruct for &mut FingerprintHasher {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        self.write_bytes(key.as_bytes());
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.feed_tag(b'}');
        Ok(())
    }
}

impl SerializeStructVariant for &mut FingerprintHasher {
    type Ok = ();
    type Error = FingerprintError;
    fn serialize_field<T: ?Sized + Serialize>(
        &mut self,
        key: &'static str,
        value: &T,
    ) -> Result<(), Self::Error> {
        self.write_bytes(key.as_bytes());
        value.serialize(&mut **self)
    }
    fn end(self) -> Result<(), Self::Error> {
        self.feed_tag(b'}');
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{evaluate_document, evaluate_document_cached};
    use pv_model::AttachmentKind;
    use pv_model::presets::{preset_3e_128_kettle_exchanger, preset_y101_spray_tower};

    #[test]
    fn cached_evaluation_matches_uncached_and_hits_100pct_on_second_pass() {
        for doc in [
            preset_3e_128_kettle_exchanger(),
            preset_y101_spray_tower(),
        ] {
            let ref_scene = evaluate_document(&doc);
            let mut cache = GeometryCache::default();

            let s1 = evaluate_document_cached(&doc, &mut cache);
            assert_eq!(cache.last_stats().main_hits, 0);
            assert_eq!(cache.last_stats().attachment_hits, 0);
            assert!(cache.last_stats().main_misses > 0);
            assert!(cache.last_stats().attachment_misses > 0);

            let s2 = evaluate_document_cached(&doc, &mut cache);
            assert_eq!(cache.last_stats().main_misses, 0);
            assert_eq!(cache.last_stats().attachment_misses, 0);
            assert!(cache.last_stats().main_hits > 0);
            assert!(cache.last_stats().attachment_hits > 0);

            assert_eq!(s1.parts.len(), ref_scene.parts.len());
            assert_eq!(s2.parts.len(), ref_scene.parts.len());
            assert_eq!(s2.instanced_batches.len(), ref_scene.instanced_batches.len());
            assert_eq!(s2.instanced_fasteners.len(), ref_scene.instanced_fasteners.len());
            assert_eq!(s2.summary.instance_count, ref_scene.summary.instance_count);
            assert_eq!(s2.summary.triangle_count, ref_scene.summary.triangle_count);
            assert!((s2.summary.dry_weight_kg - ref_scene.summary.dry_weight_kg).abs() < 1e-6);
            assert!((s2.summary.total_internal_vol_m3 - ref_scene.summary.total_internal_vol_m3).abs() < 1e-6);
        }
    }

    #[test]
    fn mutating_single_nozzle_reuses_tube_bundle_and_other_nodes() {
        let mut doc = preset_3e_128_kettle_exchanger();
        let mut cache = GeometryCache::default();
        let _ = evaluate_document_cached(&doc, &mut cache);

        // 仅修改一个接管的外伸长度，换热管束及所有其他主构件/附属件应保持缓存命中
        let mut mutated = false;
        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                for att in &mut mc.attachments {
                    if let AttachmentKind::Nozzle { projection_mm, .. } = &mut att.kind {
                        *projection_mm += 50.0;
                        mutated = true;
                        break;
                    }
                }
                if mutated {
                    break;
                }
            }
            if mutated {
                break;
            }
        }
        assert!(mutated);

        let updated = evaluate_document_cached(&doc, &mut cache);
        let st = cache.last_stats();
        assert_eq!(st.main_misses, 1, "仅含被修改接管的 1 个母壳应重建");
        assert_eq!(st.attachment_misses, 1, "仅被修改的 1 个接管应重建");
        assert!(st.main_hits >= 1, "其余主构件应全部命中缓存");
        assert!(st.attachment_hits >= 1, "其余附属件（含管束）应全部命中缓存");

        let fresh = evaluate_document(&doc);
        assert!((updated.summary.dry_weight_kg - fresh.summary.dry_weight_kg).abs() < 1e-6);
        assert_eq!(updated.summary.instance_count, fresh.summary.instance_count);
    }
}
