//! 构件配对最小净距增量缓存（基于不可变 `SharedMesh::uid()` 复用未变更零件对的精确检测结果）
//!
//! 在大型多管口塔器单参数实时拖拽重建中，99% 的渲染部件网格未发生任何修改。
//! 本模块以 `(min(uid_a, uid_b), max(uid_a, uid_b), hard_only)` 为纯函数键缓存
//! `pv_geom::mesh_pair_clearance_mm` 结果，仅重算新增或重建网格相关的候选对，
//! 并按当前场景存活 `uid` 集合自动回收过期条目，确保净距告警列表与无缓存结果严格一致。

use crate::{ClashAlert, RenderPart};
use std::collections::{HashMap, HashSet};

/// 配对最小净距缓存键：`(较小 mesh uid, 较大 mesh uid, 是否仅检硬干涉)`
type ClearancePairKey = (u64, u64, bool);

/// 单条未命中候选对的并发计算结果：`(缓存键, 实测最小净距, 排序告警项)`
type ComputedClearance = (ClearancePairKey, Option<f32>, Option<(usize, ClashAlert)>);

/// 跨帧/跨编辑复用的构件配对净距缓存（挂于 `GeometryCache` 内）
#[derive(Debug, Clone, Default)]
pub(crate) struct ClearancePairCache {
    pairs: HashMap<ClearancePairKey, Option<f32>>,
}

impl ClearancePairCache {
    /// 清空全部缓存的配对净距
    pub(crate) fn clear(&mut self) {
        self.pairs.clear();
    }

    /// 回收引用已销毁网格的过期配对记录，防止长期编辑内存膨胀
    fn retain_live_uids(&mut self, live_uids: &HashSet<u64>) {
        if self.pairs.is_empty() {
            return;
        }
        self.pairs
            .retain(|&(u0, u1, _), _| live_uids.contains(&u0) && live_uids.contains(&u1));
    }
}

#[inline]
fn make_pair_key(a: &RenderPart, b: &RenderPart, hard_only: bool) -> ClearancePairKey {
    let ua = a.mesh.uid();
    let ub = b.mesh.uid();
    if ua <= ub {
        (ua, ub, hard_only)
    } else {
        (ub, ua, hard_only)
    }
}

fn build_alert(
    order_key: usize,
    a: &RenderPart,
    b: &RenderPart,
    hard_only: bool,
    dist_opt: Option<f32>,
) -> Option<(usize, ClashAlert)> {
    let dist_mm = dist_opt?;
    if dist_mm <= 0.5 {
        Some((
            order_key,
            ClashAlert {
                part_a: a.name.clone(),
                part_b: b.name.clone(),
                message: format!("{} 与 {} 存在三维实体干涉", a.name, b.name),
                is_hard_clash: true,
            },
        ))
    } else if !hard_only {
        Some((
            order_key,
            ClashAlert {
                part_a: a.name.clone(),
                part_b: b.name.clone(),
                message: format!(
                    "{} 与 {} 实测最小净距 {:.1}mm（不足 50mm，扳手/焊缝/梯子避让提醒）",
                    a.name, b.name, dist_mm
                ),
                is_hard_clash: false,
            },
        ))
    } else {
        None
    }
}

/// 带增量配对缓存的管口/鞍座/平台/盘梯/内件安全净距自检
#[must_use]
pub(crate) fn detect_nozzle_clearances_cached(
    parts: &[RenderPart],
    cache: &mut ClearancePairCache,
) -> Vec<ClashAlert> {
    let is_platform = |p: &RenderPart| p.type_label == "塔器平台" || p.type_label == "卧式平台";
    let is_ladder = |p: &RenderPart| p.type_label == "螺旋盘梯" || p.type_label == "直梯";
    let is_lug = |p: &RenderPart| p.type_label.contains("吊耳") || p.type_label.contains("轴耳");
    let is_internal = |p: &RenderPart| {
        p.type_label.contains("折流板")
            || p.type_label.contains("支持板")
            || p.type_label.contains("分布器")
            || p.type_label.contains("搅拌")
    };
    let is_external = |p: &RenderPart| {
        p.nozzle_label.is_some()
            || p.type_label == "鞍座"
            || is_platform(p)
            || is_ladder(p)
            || is_lug(p)
    };

    // 保留原顺序序号，按 AABB min_x 升序做 Sort-and-Sweep 扫掠剪枝
    let mut targets: Vec<(usize, &RenderPart, bool)> = parts
        .iter()
        .enumerate()
        .filter_map(|(orig_idx, p)| {
            if is_external(p) {
                Some((orig_idx, p, false))
            } else if is_internal(p) {
                Some((orig_idx, p, true))
            } else {
                None
            }
        })
        .collect();
    if targets.len() < 2 {
        cache.clear();
        return Vec::new();
    }
    targets.sort_by(|a, b| {
        a.1.aabb.min[0]
            .total_cmp(&b.1.aabb.min[0])
            .then_with(|| a.0.cmp(&b.0))
    });

    let max_clearance = 50.0_f32;
    let mut hits: Vec<(usize, ClashAlert)> = Vec::new();
    let mut missed: Vec<(usize, &RenderPart, &RenderPart, bool, ClearancePairKey)> = Vec::new();

    for i in 0..targets.len() {
        let (orig_i, a, a_int) = targets[i];
        let a_max_x = a.aabb.max[0] + max_clearance;
        for &(orig_j, b, b_int) in &targets[(i + 1)..] {
            if b.aabb.min[0] > a_max_x {
                break;
            }
            if a.node_id == b.node_id {
                continue;
            }
            if a_int && b_int {
                continue;
            }
            let is_normal_access_join = (is_platform(a) && is_ladder(b))
                || (is_ladder(a) && is_platform(b))
                || (is_platform(a) && is_platform(b))
                || (is_ladder(a) && is_ladder(b));
            if is_normal_access_join {
                continue;
            }
            let hard_only = a_int || b_int;
            if hard_only
                && ((a_int && b.nozzle_label.is_none()) || (b_int && a.nozzle_label.is_none()))
            {
                continue;
            }
            let threshold = if hard_only { 1.0 } else { max_clearance };
            if !a.aabb.intersects_with_clearance(&b.aabb, threshold) {
                continue;
            }
            let order_key = orig_i.min(orig_j) * parts.len() + orig_i.max(orig_j);
            let (first, second) = if orig_i <= orig_j { (a, b) } else { (b, a) };
            let key = make_pair_key(first, second, hard_only);
            if let Some(&cached_dist) = cache.pairs.get(&key) {
                if let Some(alert) = build_alert(order_key, first, second, hard_only, cached_dist) {
                    hits.push(alert);
                }
            } else {
                missed.push((order_key, first, second, hard_only, key));
            }
        }
    }

    if !missed.is_empty() {
        let eval_missed = |&(order_key, a, b, hard_only, key): &(
            usize,
            &RenderPart,
            &RenderPart,
            bool,
            ClearancePairKey,
        )| {
            let threshold = if hard_only { 1.0 } else { max_clearance };
            let dist_opt =
                pv_geom::mesh_pair_clearance_mm(&a.mesh, &a.aabb, &b.mesh, &b.aabb, threshold);
            let alert = build_alert(order_key, a, b, hard_only, dist_opt);
            (key, dist_opt, alert)
        };

        let computed: Vec<ComputedClearance> = if missed.len() >= 4 {
            let workers = std::thread::available_parallelism()
                .map(std::num::NonZeroUsize::get)
                .unwrap_or(4)
                .min(missed.len())
                .clamp(1, 8);
            let chunk_size = missed.len().div_ceil(workers);
            let mut results = Vec::with_capacity(missed.len());
            std::thread::scope(|scope| {
                let handles: Vec<_> = missed
                    .chunks(chunk_size)
                    .map(|chunk| {
                        scope.spawn(move || chunk.iter().map(eval_missed).collect::<Vec<_>>())
                    })
                    .collect();
                for h in handles {
                    if let Ok(mut chunk_res) = h.join() {
                        results.append(&mut chunk_res);
                    }
                }
            });
            results
        } else {
            missed.iter().map(eval_missed).collect()
        };

        for (key, dist_opt, alert) in computed {
            cache.pairs.insert(key, dist_opt);
            if let Some(item) = alert {
                hits.push(item);
            }
        }

        // 仅当有新条目插入时触发一次轻量存活 UID 回收，零常规命中额外开销
        if cache.pairs.len() > targets.len().saturating_mul(8).max(64) {
            let live_uids: HashSet<u64> = targets.iter().map(|(_, p, _)| p.mesh.uid()).collect();
            cache.retain_live_uids(&live_uids);
        }
    }

    hits.sort_by_key(|(k, _)| *k);
    hits.into_iter().map(|(_, alert)| alert).collect()
}

#[cfg(test)]
mod tests {
    use crate::{GeometryCache, evaluate_document, evaluate_document_cached};
    use pv_model::AttachmentKind;

    #[test]
    fn clearance_cache_matches_uncached_after_repeated_edits() {
        let mut doc = pv_model::presets::preset_y101_spray_tower();
        let mut geom_cache = GeometryCache::default();
        let scene_initial = evaluate_document_cached(&doc, &mut geom_cache);
        let uncached_initial = evaluate_document(&doc);
        assert_eq!(
            scene_initial.clash_alerts.len(),
            uncached_initial.clash_alerts.len()
        );
        for (a, b) in scene_initial
            .clash_alerts
            .iter()
            .zip(uncached_initial.clash_alerts.iter())
        {
            assert_eq!(a.part_a, b.part_a);
            assert_eq!(a.part_b, b.part_b);
            assert_eq!(a.message, b.message);
            assert_eq!(a.is_hard_clash, b.is_hard_clash);
        }

        // 修改单个接管伸出长度后验证缓存结果与全量重算完全一致
        if let Some(ap) = doc.assemblies.first_mut()
            && let Some(mc) = ap.main_chain.first_mut()
            && let Some(att) = mc.attachments.first_mut()
            && let AttachmentKind::Nozzle { projection_mm, .. } = &mut att.kind
        {
            *projection_mm += 55.0;
        }
        let scene_cached = evaluate_document_cached(&doc, &mut geom_cache);
        let scene_fresh = evaluate_document(&doc);
        assert_eq!(
            scene_cached.clash_alerts.len(),
            scene_fresh.clash_alerts.len()
        );
        for (a, b) in scene_cached
            .clash_alerts
            .iter()
            .zip(scene_fresh.clash_alerts.iter())
        {
            assert_eq!(a.part_a, b.part_a);
            assert_eq!(a.part_b, b.part_b);
            assert_eq!(a.message, b.message);
            assert_eq!(a.is_hard_clash, b.is_hard_clash);
        }
    }
}
