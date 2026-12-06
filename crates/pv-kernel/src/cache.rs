//! L2 构件节点级增量几何缓存与零依赖确定性指纹哈希器
//!
//! 解决局部编辑（如修改单个接管、调整工况/内衬/压力或重算重量）时整机 `CadMesh` 与
//! 20,000+ 换热管 `InstanceBatch` 重复构建的性能瓶颈：
//! - 主构件节点按 `(precision, mc, clad, subhide, local_to_world, explode_offset)` 缓存；
//! - 附属件节点按 `(precision, att, parent.kind, ap_frame, parent_radius, local_to_world, explode_offset, subhide)` 独立缓存；
//! - 采用零堆分配 128-bit 双通道 FNV-1a `serde::Serializer` 对完整结构体逐字段指纹化，
//!   新增任意模型字段均自动参与失效判定，杜绝漏字段导致的脏缓存。

use crate::{InstancedFastenerBatch, InstancedTubeBatch, ModelingWarning, RenderPart};
use glam::{Mat4, Vec3};
use pv_geom::{Aabb, PhysicalProps};
use pv_model::{
    AssemblyPoint, Attachment, AttachmentKind, MainComponent, MainComponentKind, NodeId, PvDocument,
};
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
    pub explode_base_mm: Vec3,
    pub parts: Vec<RenderPart>,
    pub instanced_fasteners: Vec<InstancedFastenerBatch>,
    pub modeling_warnings: Vec<ModelingWarning>,
    pub props: PhysicalProps,
    pub aabb: Aabb,
    pub triangle_count: usize,
    pub instance_count: usize,
}

/// 缓存的单个附属件求值结果（含普通网格、万管与紧固件 GPU Instancing 批次）
#[derive(Debug, Clone)]
pub(crate) struct CachedAttachmentNode {
    pub fingerprint: NodeFingerprint,
    pub follows_parent_explode: bool,
    pub explode_base_mm: Vec3,
    pub parts: Vec<RenderPart>,
    pub instanced_batches: Vec<InstancedTubeBatch>,
    pub instanced_fasteners: Vec<InstancedFastenerBatch>,
    pub modeling_warnings: Vec<ModelingWarning>,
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
    pub(crate) clearance_cache: crate::clearance_cache::ClearancePairCache,
    pub(crate) last_stats: CacheEvalStats,
    pub(crate) last_revision: u64,
}

impl GeometryCache {
    /// 清空全部缓存条目
    pub fn clear(&mut self) {
        self.main_nodes.clear();
        self.attachment_nodes.clear();
        self.clearance_cache.clear();
        self.last_stats = CacheEvalStats::default();
        self.last_revision = 0;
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

/// 零堆分配查询 `<prefix><node_id>` 扩展配置键（栈缓冲拼接，无键时避免 format! 与 JSON 解析）
pub(crate) fn lookup_extra_param<'a>(
    doc: &'a PvDocument,
    prefix: &[u8],
    node_id: NodeId,
) -> Option<&'a str> {
    if doc.meta.extra_params.is_empty() {
        return None;
    }
    let mut buf = [0u8; 48];
    let plen = prefix.len();
    if plen + 20 > buf.len() {
        return None;
    }
    buf[..plen].copy_from_slice(prefix);

    let mut digits = [0u8; 24];
    let mut n = node_id;
    let mut dlen = 0usize;
    if n == 0 {
        digits[0] = b'0';
        dlen = 1;
    } else {
        while n > 0 && dlen < digits.len() {
            digits[dlen] = b'0' + (n % 10) as u8;
            n /= 10;
            dlen += 1;
        }
    }
    for i in 0..dlen {
        if let Some(slot) = buf.get_mut(plen + i) {
            *slot = digits[dlen - 1 - i];
        }
    }
    let key = std::str::from_utf8(buf.get(..plen + dlen)?).ok()?;
    doc.meta.extra_params.get(key).map(String::as_str)
}

/// 零堆分配查询 `__subhide.<node_id>` 扩展配置键
fn lookup_subhide(doc: &PvDocument, node_id: NodeId) -> Option<&str> {
    lookup_extra_param(doc, b"__subhide.", node_id)
}

/// 仅向主构件指纹喂入真正影响壳体/封头/裙座/管板开孔几何或爆炸位移的附属件签名
fn feed_main_attachment_signature(h: &mut FingerprintHasher, att: &Attachment) {
    match &att.kind {
        AttachmentKind::Nozzle {
            dn_mm,
            projection_mm,
            axial_offset_mm,
            angle_deg,
            flange_spec,
            ..
        } => {
            h.feed_tag(1);
            h.feed_f64(*dn_mm);
            h.feed_f64(*projection_mm);
            h.feed_f64(*axial_offset_mm);
            h.feed_f64(*angle_deg);
            h.feed_f64(flange_spec.eccentricity_mm);
            h.feed_f64(flange_spec.tilt_angle_deg);
        }
        AttachmentKind::Handhole {
            dn_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            h.feed_tag(2);
            h.feed_f64(*dn_mm);
            h.feed_f64(*axial_offset_mm);
            h.feed_f64(*angle_deg);
        }
        AttachmentKind::SightGlass {
            dn_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            h.feed_tag(3);
            h.feed_f64(*dn_mm);
            h.feed_f64(*axial_offset_mm);
            h.feed_f64(*angle_deg);
        }
        AttachmentKind::SafetyReliefDevice {
            dn_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            h.feed_tag(4);
            h.feed_f64(*dn_mm);
            h.feed_f64(*axial_offset_mm);
            h.feed_f64(*angle_deg);
        }
        AttachmentKind::DrainAndVentSet {
            dn_mm,
            axial_offset_mm,
            angle_deg,
            has_siphon_or_elbow,
            ..
        } => {
            h.feed_tag(5);
            h.feed_f64(*dn_mm);
            h.feed_f64(*axial_offset_mm);
            h.feed_f64(*angle_deg);
            h.feed_u8(u8::from(*has_siphon_or_elbow));
        }
        AttachmentKind::LevelGauge {
            dn_mm,
            center_distance_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            h.feed_tag(6);
            h.feed_f64(*dn_mm);
            h.feed_f64(*center_distance_mm);
            h.feed_f64(*axial_offset_mm);
            h.feed_f64(*angle_deg);
        }
        AttachmentKind::BreatherAndArrestor {
            dn_mm,
            axial_offset_mm,
            angle_deg,
            ..
        } => {
            h.feed_tag(7);
            h.feed_f64(*dn_mm);
            h.feed_f64(*axial_offset_mm);
            h.feed_f64(*angle_deg);
        }
        AttachmentKind::AgitatorAssembly {
            shaft_diameter_mm, ..
        } => {
            h.feed_tag(8);
            h.feed_f64(*shaft_diameter_mm);
        }
        AttachmentKind::TubeBundle { .. } => {
            // 主壳体爆炸系数仅感知是否存在管束，管径/排管变化不再拖累壳体重建
            h.feed_tag(9);
        }
        // 非开孔附件：主构件三角网与位置不依赖以下任何类型；显式穷举以防未来新增开孔附件漏签
        AttachmentKind::Saddle { .. }
        | AttachmentKind::SupportLug { .. }
        | AttachmentKind::SphereColumns { .. }
        | AttachmentKind::StiffeningRing { .. }
        | AttachmentKind::Platform { .. }
        | AttachmentKind::Ladder { .. }
        | AttachmentKind::PreWeldClip { .. }
        | AttachmentKind::SupportLeg { .. }
        | AttachmentKind::LiftingLug { .. }
        | AttachmentKind::TowerInternal { .. }
        | AttachmentKind::NameplateAndGround { .. }
        | AttachmentKind::NameplateBracket { .. }
        | AttachmentKind::GroundLug { .. }
        | AttachmentKind::InsulationSupportRing { .. }
        | AttachmentKind::HelicalStrake { .. }
        | AttachmentKind::InternalBaffleOrPipe { .. }
        | AttachmentKind::BracketSupport { .. }
        | AttachmentKind::ExternalJacketOrCoil { .. }
        | AttachmentKind::CathodicAnode { .. }
        | AttachmentKind::CustomPart { .. } => {}
    }
}

/// 计算主构件段（含壳体开孔、裙座螺栓座、复层、管板螺栓孔与法兰螺栓圈）的 128-bit 指纹
#[must_use]
pub(crate) fn fingerprint_main_node(
    doc: &PvDocument,
    mc: &MainComponent,
    local_to_world: Mat4,
    precision: u8,
    use_brep: bool,
    eq_bolt_plan: Option<(f32, f32)>,
    tubesheet_ctx: Option<crate::main_parts::TubesheetBoltContext>,
) -> NodeFingerprint {
    let mut h = FingerprintHasher::new();
    h.feed_u8(precision);
    h.feed_u8(u8::from(use_brep));
    h.feed_f32_slice(&local_to_world.to_cols_array());
    h.feed_serializable(&mc.id);
    h.feed_serializable(&mc.name);
    h.feed_serializable(&mc.material);
    h.feed_f64(mc.density_kg_m3);
    h.feed_serializable(&mc.kind);
    h.feed_serializable(&mc.visual);
    h.feed_serializable(&mc.mfg);
    // 仅收集影响主壳体开孔/拓扑的轻量签名，避免改动鞍座、平台、梯子、管束明细或接管颜色/标签时重建母壳
    for att in &mc.attachments {
        feed_main_attachment_signature(&mut h, att);
        if matches!(att.kind, AttachmentKind::Nozzle { .. }) {
            h.feed_opt_str(lookup_extra_param(doc, b"__att_extra.", att.id));
        }
        if matches!(att.kind, AttachmentKind::ExternalJacketOrCoil { .. }) {
            // 盘管覆盖区间会决定配套接管是否穿透主壳，不能按普通非开孔附件省略。
            h.feed_serializable(&att.kind);
            h.feed_opt_str(lookup_extra_param(doc, b"__att_extra.", att.id));
        }
    }
    h.feed_opt_str(lookup_extra_param(doc, b"__clad.", mc.id));
    h.feed_opt_str(lookup_extra_param(doc, b"__mc_place.", mc.id));
    h.feed_opt_str(lookup_extra_param(doc, b"__main_extra.", mc.id));
    // 仅保留影响几何/螺栓长度的衬里字段，剥离检测电压与通气孔等非几何字段
    h.feed_serializable(&doc.lining.kind);
    h.feed_f64(doc.lining.thickness_mm);
    h.feed_u8(u8::from(doc.lining.extend_bolts));
    h.feed_serializable(&eq_bolt_plan);
    h.feed_serializable(&tubesheet_ctx);
    h.feed_opt_str(lookup_subhide(doc, mc.id));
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
    precision: u8,
    use_brep: bool,
) -> NodeFingerprint {
    let mut h = FingerprintHasher::new();
    h.feed_u8(precision);
    h.feed_u8(u8::from(use_brep));
    h.feed_f32_slice(&parent_to_world.to_cols_array());
    h.feed_f64(parent_radius_mm);
    h.feed_serializable(&ap.orientation);
    h.feed_serializable(&ap.custom_frame);
    h.feed_serializable(&parent.kind);
    h.feed_serializable(att);
    if matches!(att.kind, AttachmentKind::InsulationSupportRing { .. }) {
        for sibling in &parent.attachments {
            if let AttachmentKind::LiftingLug {
                lug_kind: pv_model::LiftingLugKind::PlateSide,
                ..
            } = sibling.kind
            {
                h.feed_serializable(sibling);
                h.feed_serializable(&doc.get_attachment_extra(sibling.id));
            }
        }
    }
    h.feed_serializable(&doc.lining.kind);
    h.feed_f64(doc.lining.thickness_mm);
    h.feed_u8(u8::from(doc.lining.extend_bolts));
    if matches!(att.kind, AttachmentKind::NameplateAndGround { .. }) {
        // 铭牌接地极依据同装配点整链的最大直径与估算容积决定大设备(D>=2.5m/V>=50m3)接地数量与伸出长度
        // 必须与 `attachments::process` 保持严格同源，避免修改同链其它主段跨阈值时命中脏缓存
        let mut max_dia_mm = parent_radius_mm * 2.0;
        let mut est_vol_m3 = 0.0_f64;
        for mc in &ap.main_chain {
            max_dia_mm = max_dia_mm.max(mc.kind.end_diameter_mm());
            match &mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    length_mm,
                    ..
                } => {
                    let r_m = *inner_diameter_mm / 2000.0;
                    est_vol_m3 += std::f64::consts::PI * r_m * r_m * (*length_mm / 1000.0);
                }
                MainComponentKind::Cone {
                    d1_mm,
                    d2_mm,
                    length_mm,
                    ..
                } => {
                    let r_m = (*d1_mm + *d2_mm) / 4000.0;
                    est_vol_m3 += std::f64::consts::PI * r_m * r_m * (*length_mm / 1000.0);
                }
                MainComponentKind::SphereShell {
                    inner_diameter_mm, ..
                } => {
                    let r_m = *inner_diameter_mm / 2000.0;
                    est_vol_m3 += (4.0 / 3.0) * std::f64::consts::PI * r_m.powi(3);
                }
                _ => {}
            }
        }
        let is_large_vessel = max_dia_mm >= 2500.0 || est_vol_m3 >= 50.0;
        h.feed_u8(u8::from(is_large_vessel));
        if is_large_vessel {
            let perim_count = ((std::f64::consts::PI * max_dia_mm) / 30_000.0)
                .ceil()
                .max(2.0);
            h.feed_f64(perim_count);
        }
    }
    if matches!(
        att.kind,
        AttachmentKind::InternalBaffleOrPipe {
            baffle_kind: pv_model::InternalBaffleKind::ChannelPassPartition,
            ..
        }
    ) {
        // 管箱分程隔板轮廓依赖相邻封头/圆筒/法兰/管板内腔尺寸与间距
        for mc in &ap.main_chain {
            h.feed_serializable(&mc.kind);
            h.feed_opt_str(lookup_extra_param(doc, b"__mc_place.", mc.id));
        }
    }
    let att_extra_raw = lookup_extra_param(doc, b"__att_extra.", att.id);
    match &att.kind {
        AttachmentKind::ExternalJacketOrCoil { .. } => {
            // 盘管连管依赖同父构件上的配套接管位置、口径与扩展模式
            for peer in &parent.attachments {
                if matches!(peer.kind, AttachmentKind::Nozzle { .. }) {
                    h.feed_serializable(&peer.id);
                    h.feed_serializable(&peer.kind);
                    h.feed_opt_str(lookup_extra_param(doc, b"__att_extra.", peer.id));
                }
            }
        }
        AttachmentKind::Nozzle { .. } => {
            // 仅带扩展配置的潜在盘管配套接管才依赖同父构件的外盘管，普通接管互不耦合（消除 O(N^2)）
            if att_extra_raw.is_some() {
                for peer in &parent.attachments {
                    if matches!(peer.kind, AttachmentKind::ExternalJacketOrCoil { .. }) {
                        h.feed_serializable(&peer.id);
                        h.feed_serializable(&peer.kind);
                        h.feed_opt_str(lookup_extra_param(doc, b"__att_extra.", peer.id));
                    }
                }
            }
        }
        _ => {}
    }
    h.feed_opt_str(lookup_extra_param(doc, b"__plat.", att.id));
    h.feed_opt_str(lookup_extra_param(doc, b"__ladder.", att.id));
    h.feed_opt_str(att_extra_raw);
    h.feed_opt_str(lookup_subhide(doc, att.id));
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
        let (chunks, rem) = bytes.as_chunks::<8>();
        for &chunk in chunks {
            let word = u64::from_le_bytes(chunk);
            self.h1 ^= word;
            self.h1 = self.h1.wrapping_mul(Self::FNV_PRIME_1).rotate_left(13);
            self.h2 ^= word.wrapping_add(0x9e37_79b9_7f4a_7c15);
            self.h2 = self.h2.wrapping_mul(Self::FNV_PRIME_2).rotate_left(7);
        }
        for &b in rem {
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
        for doc in [preset_3e_128_kettle_exchanger(), preset_y101_spray_tower()] {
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
            assert_eq!(
                s2.instanced_batches.len(),
                ref_scene.instanced_batches.len()
            );
            assert_eq!(
                s2.instanced_fasteners.len(),
                ref_scene.instanced_fasteners.len()
            );
            assert_eq!(s2.summary.instance_count, ref_scene.summary.instance_count);
            assert_eq!(s2.summary.triangle_count, ref_scene.summary.triangle_count);
            assert!((s2.summary.dry_weight_kg - ref_scene.summary.dry_weight_kg).abs() < 1e-6);
            assert!(
                (s2.summary.total_internal_vol_m3 - ref_scene.summary.total_internal_vol_m3).abs()
                    < 1e-6
            );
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
        assert!(
            st.attachment_hits >= 1,
            "其余附属件（含管束）应全部命中缓存"
        );

        let fresh = evaluate_document(&doc);
        assert!((updated.summary.dry_weight_kg - fresh.summary.dry_weight_kg).abs() < 1e-6);
        assert_eq!(updated.summary.instance_count, fresh.summary.instance_count);
    }

    #[test]
    fn mutating_non_opening_saddle_or_tube_bundle_reuses_all_main_shells() {
        let mut doc = preset_3e_128_kettle_exchanger();
        let mut cache = GeometryCache::default();
        let _ = evaluate_document_cached(&doc, &mut cache);

        // 1. 修改非开孔鞍座宽度：所有主构件应 100% 命中缓存（main_misses == 0）
        let mut mutated_saddle = false;
        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                for att in &mut mc.attachments {
                    if let AttachmentKind::Saddle { width_mm, .. } = &mut att.kind {
                        *width_mm += 40.0;
                        mutated_saddle = true;
                        break;
                    }
                }
                if mutated_saddle {
                    break;
                }
            }
            if mutated_saddle {
                break;
            }
        }
        assert!(mutated_saddle);
        let after_saddle = evaluate_document_cached(&doc, &mut cache);
        let st_saddle = cache.last_stats();
        assert_eq!(st_saddle.main_misses, 0, "鞍座变更不应触发任何母壳体重建");
        assert!(st_saddle.main_hits >= 1);
        assert_eq!(st_saddle.attachment_misses, 1);

        let fresh_saddle = evaluate_document(&doc);
        assert!(
            (after_saddle.summary.dry_weight_kg - fresh_saddle.summary.dry_weight_kg).abs() < 1e-6
        );
        assert!(
            (after_saddle.summary.total_internal_vol_m3
                - fresh_saddle.summary.total_internal_vol_m3)
                .abs()
                < 1e-6
        );
        assert_eq!(
            after_saddle.summary.instance_count,
            fresh_saddle.summary.instance_count
        );

        // 2. 修改换热管束管径：母壳体依然 100% 命中（main_misses == 0），且管束重建结果与全量一致
        let mut mutated_bundle = false;
        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                for att in &mut mc.attachments {
                    if let AttachmentKind::TubeBundle { tube_od_mm, .. } = &mut att.kind {
                        *tube_od_mm += 6.0;
                        mutated_bundle = true;
                        break;
                    }
                }
                if mutated_bundle {
                    break;
                }
            }
            if mutated_bundle {
                break;
            }
        }
        assert!(mutated_bundle);
        let after_bundle = evaluate_document_cached(&doc, &mut cache);
        let st_bundle = cache.last_stats();
        assert_eq!(st_bundle.main_misses, 0, "换热管参数变更不应触发母壳体重建");
        assert!(st_bundle.main_hits >= 1);
        assert_eq!(st_bundle.attachment_misses, 1);

        let fresh_bundle = evaluate_document(&doc);
        assert!(
            (after_bundle.summary.dry_weight_kg - fresh_bundle.summary.dry_weight_kg).abs() < 1e-6
        );
        assert!(
            (after_bundle.summary.total_internal_vol_m3
                - fresh_bundle.summary.total_internal_vol_m3)
                .abs()
                < 1e-6
        );
        assert_eq!(
            after_bundle.summary.instance_count,
            fresh_bundle.summary.instance_count
        );
    }

    #[test]
    fn toggling_drain_siphon_on_bottom_head_invalidates_head_opening_cache() {
        let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        let drain_id = doc.alloc_id();
        let mut head_id = 0;
        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                if matches!(
                    mc.kind,
                    MainComponentKind::EllipticalHead { flipped: true, .. }
                ) {
                    head_id = mc.id;
                    mc.attachments.clear();
                    mc.attachments.push(Attachment {
                        id: drain_id,
                        name: "DN80 排净口".to_string(),
                        material: "Q345R".to_string(),
                        density_kg_m3: 7850.0,
                        kind: AttachmentKind::DrainAndVentSet {
                            dn_mm: 80.0,
                            outlet_dn_mm: 0.0,
                            projection_mm: 200.0,
                            axial_offset_mm: 0.0,
                            angle_deg: 90.0,
                            pn_mpa: 1.6,
                            has_siphon_or_elbow: true,
                            elbow_drop_height_mm: 0.0,
                            has_skirt_sleeve: false,
                            axial_datum: pv_model::AxialDatum::default(),
                        },
                        visual: pv_model::PartVisual::default(),
                        mfg: pv_model::MfgStatus::default(),
                    });
                    break;
                }
            }
            if head_id != 0 {
                break;
            }
        }
        assert_ne!(head_id, 0);

        let mut cache = GeometryCache::default();
        let s1 = evaluate_document_cached(&doc, &mut cache);
        let head_verts_polar = s1
            .parts
            .iter()
            .find(|p| p.node_id == head_id)
            .map(|p| p.mesh.vertices.len());

        // 关闭 has_siphon_or_elbow：下封头从极点开孔切换为径向开孔，必须触发主封头缓存失效并产出与全量重建一致的网格
        if let Some(att) = doc.find_attachment_mut(drain_id)
            && let AttachmentKind::DrainAndVentSet {
                has_siphon_or_elbow,
                ..
            } = &mut att.kind
        {
            *has_siphon_or_elbow = false;
        }
        let s2 = evaluate_document_cached(&doc, &mut cache);
        assert!(
            cache.last_stats().main_misses >= 1,
            "切换 has_siphon_or_elbow 必须使关联封头重建开孔"
        );
        let fresh = evaluate_document(&doc);
        let head_s2 = s2
            .parts
            .iter()
            .find(|p| p.node_id == head_id)
            .map(|p| p.mesh.vertices.len());
        let head_fresh = fresh
            .parts
            .iter()
            .find(|p| p.node_id == head_id)
            .map(|p| p.mesh.vertices.len());
        assert_eq!(head_s2, head_fresh);
        assert_ne!(head_verts_polar, head_s2);
    }

    #[test]
    fn changing_non_parent_main_component_across_ground_threshold_invalidates_nameplate_cache() {
        let mut doc = pv_model::presets::preset_v1101_vertical_ptfe_tank();
        let plate_id = doc.alloc_id();
        let mut head_id = 0_u64;
        let mut non_parent_cyl_id = 0_u64;
        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                if let MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    length_mm,
                    ..
                } = &mut mc.kind
                {
                    *inner_diameter_mm = 1200.0;
                    *length_mm = 2000.0;
                    if non_parent_cyl_id == 0 {
                        non_parent_cyl_id = mc.id;
                    }
                }
            }
            if let Some(last_mc) = ap.main_chain.last_mut() {
                head_id = last_mc.id;
                last_mc.attachments.push(Attachment {
                    id: plate_id,
                    name: "设备铭牌与静电接地".to_string(),
                    material: "Q235B".to_string(),
                    density_kg_m3: 7850.0,
                    kind: AttachmentKind::NameplateAndGround {
                        axial_offset_mm: 0.0,
                        angle_deg: 0.0,
                        insulation_thickness_mm: 0.0,
                        has_ground_lug: true,
                    },
                    visual: pv_model::PartVisual::default(),
                    mfg: pv_model::MfgStatus::default(),
                });
            }
            if head_id != 0 {
                break;
            }
        }
        assert_ne!(head_id, 0);
        assert_ne!(non_parent_cyl_id, 0);
        assert_ne!(head_id, non_parent_cyl_id);

        let mut cache = GeometryCache::default();
        let s1 = evaluate_document_cached(&doc, &mut cache);
        let plate_verts_small = s1
            .parts
            .iter()
            .find(|p| p.node_id == plate_id)
            .map(|p| p.mesh.vertices.len());

        // 放大同装配点中“非铭牌父级”的筒体直径跨过 2500mm 阈值，铭牌接地极数量应从 1 处变为 2 处
        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                if mc.id == non_parent_cyl_id
                    && let MainComponentKind::Cylinder {
                        inner_diameter_mm, ..
                    } = &mut mc.kind
                {
                    *inner_diameter_mm = 2800.0;
                }
            }
        }

        let s2 = evaluate_document_cached(&doc, &mut cache);
        let fresh = evaluate_document(&doc);
        let plate_s2 = s2
            .parts
            .iter()
            .find(|p| p.node_id == plate_id)
            .map(|p| p.mesh.vertices.len());
        let plate_fresh = fresh
            .parts
            .iter()
            .find(|p| p.node_id == plate_id)
            .map(|p| p.mesh.vertices.len());
        assert_eq!(plate_s2, plate_fresh);
        assert_ne!(plate_verts_small, plate_s2);
    }

    #[test]
    fn coil_and_companion_nozzle_dependencies_invalidate_cached_nodes() -> Result<(), String> {
        use pv_model::{Attachment, AttachmentExtraSpec, JacketKind, NozzleFlangeSpec, PartVisual};

        let mut doc = preset_3e_128_kettle_exchanger();
        let coil_id = doc.alloc_id();
        let nozzle_id = doc.alloc_id();
        let parent_id = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .find(|mc| matches!(mc.kind, MainComponentKind::Cylinder { .. }))
            .map(|mc| mc.id)
            .ok_or("缺少测试筒体")?;
        let parent = doc.find_main_mut(parent_id).ok_or("测试筒体应可编辑")?;
        parent.attachments.push(Attachment {
            id: coil_id,
            name: "外盘管".to_string(),
            material: "20#".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::ExternalJacketOrCoil {
                jacket_kind: JacketKind::HalfPipeCoil,
                axial_start_mm: 200.0,
                jacket_length_mm: 1000.0,
                gap_or_pipe_dn_mm: 34.0,
                wall_thickness_mm: 3.5,
                coil_pitch_mm: 160.0,
                jacket_radial_gap_mm: None,
                half_pipe_dn_mm: None,
            },
            visual: PartVisual::default(),
            mfg: Default::default(),
        });
        parent.attachments.push(Attachment {
            id: nozzle_id,
            name: "盘管热媒入口".to_string(),
            material: "20#".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Nozzle {
                dn_mm: 25.0,
                projection_mm: 1400.0,
                wall_thickness_mm: 3.5,
                axial_offset_mm: 200.0,
                angle_deg: 0.0,
                has_repad: false,
                pn_mpa: 1.6,
                flange_spec: NozzleFlangeSpec::default(),
                is_manhole: false,
            },
            visual: PartVisual::default(),
            mfg: Default::default(),
        });
        doc.set_attachment_extra(
            nozzle_id,
            &AttachmentExtraSpec {
                sub_mode: "coil_nozzle".to_string(),
                ..Default::default()
            },
        );

        let attachment_fp = |doc: &PvDocument| -> Result<NodeFingerprint, String> {
            let ap = doc.assemblies.first().ok_or("缺少装配点")?;
            let parent = doc.find_main(parent_id).ok_or("缺少父构件")?;
            let coil = parent
                .attachments
                .iter()
                .find(|a| a.id == coil_id)
                .ok_or("缺少盘管")?;
            Ok(fingerprint_attachment_node(
                doc,
                coil,
                ap,
                parent,
                Mat4::IDENTITY,
                parent.kind.end_diameter_mm() * 0.5,
                3,
                false,
            ))
        };
        let before = attachment_fp(&doc)?;
        let nozzle = doc.find_attachment_mut(nozzle_id).ok_or("缺少配套接管")?;
        let AttachmentKind::Nozzle { angle_deg, .. } = &mut nozzle.kind else {
            return Err("接管类型错误".to_string());
        };
        *angle_deg = 45.0;
        assert_ne!(
            before,
            attachment_fp(&doc)?,
            "接管方位变化必须使盘管连管缓存失效"
        );

        let main_fp = |doc: &PvDocument| -> Result<NodeFingerprint, String> {
            let parent = doc.find_main(parent_id).ok_or("缺少父构件")?;
            Ok(fingerprint_main_node(
                doc,
                parent,
                Mat4::IDENTITY,
                3,
                false,
                None,
                None,
            ))
        };
        let main_before = main_fp(&doc)?;
        doc.set_attachment_extra(
            coil_id,
            &AttachmentExtraSpec {
                sub_mode: "full_pipe".to_string(),
                ..Default::default()
            },
        );
        assert_ne!(
            main_before,
            main_fp(&doc)?,
            "盘管截面模式变化必须使主壳开孔缓存失效"
        );

        // Populate then mutate a companion port; incremental cache must match a clean rebuild
        // for the affected parent, coil and nozzle, not merely change fingerprints.
        let mut cache = GeometryCache::default();
        let _ = evaluate_document_cached(&doc, &mut cache);
        let nozzle = doc.find_attachment_mut(nozzle_id).ok_or("缺少配套接管")?;
        let AttachmentKind::Nozzle { angle_deg, .. } = &mut nozzle.kind else {
            return Err("接管类型错误".to_string());
        };
        *angle_deg = 90.0;
        let incremental = evaluate_document_cached(&doc, &mut cache);
        let rebuilt = evaluate_document(&doc);
        for id in [parent_id, coil_id, nozzle_id] {
            let mut a: Vec<_> = incremental
                .parts
                .iter()
                .filter(|p| p.node_id == id)
                .collect();
            let mut b: Vec<_> = rebuilt.parts.iter().filter(|p| p.node_id == id).collect();
            a.sort_by_key(|p| (p.mesh.vertices.len(), p.mesh.indices.len()));
            b.sort_by_key(|p| (p.mesh.vertices.len(), p.mesh.indices.len()));
            assert_eq!(a.len(), b.len(), "节点 {id} 的分段数量应一致");
            for (cached, fresh) in a.iter().zip(&b) {
                assert_eq!(
                    cached.mesh.vertices, fresh.mesh.vertices,
                    "节点 {id} 缓存顶点应匹配全量重建"
                );
                assert_eq!(
                    cached.mesh.indices, fresh.mesh.indices,
                    "节点 {id} 缓存索引应匹配全量重建"
                );
            }
        }
        Ok(())
    }
}
