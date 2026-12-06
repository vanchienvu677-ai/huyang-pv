//! 元件树视图缓存与可见行扁平化（按 `(tab_uid, scene_revision)` 缓存并配合 `ScrollArea::show_rows` 虚拟化）

use pv_model::{NodeId, PartVisual, PvDocument, WorkMode};
use pv_ui_kit::icons::CadIcon;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use super::naming_template::{
    attachment_icon, format_attachment_tree_label, format_main_tree_label, main_component_icon,
};
use super::sub_parts::{attachment_sub_parts, main_component_sub_parts};

/// 虚拟化统一行高（原装配行 21 / 主附行 20 / 子件行 19，统一为 20px 以配合 `show_rows`）
pub(super) const TREE_ROW_H: f32 = 20.0;

/// 折叠探针类型标签：装配点 / 主构件 / 附属件
pub(super) const FOLD_TAG_AP: u8 = 0;
pub(super) const FOLD_TAG_MC: u8 = 1;
pub(super) const FOLD_TAG_ATT: u8 = 2;

/// 折叠状态代次持久化键（折叠交互或全局展开收起时递增，驱动可见行列表重算）
pub(super) fn fold_epoch_id() -> egui::Id {
    egui::Id::NULL.with("pv_tree_fold_epoch")
}

/// 扁平化可见行的种类（渲染层级由种类推导）
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FlatRowKind {
    /// 装配点行（缩进 0）
    AssemblyPoint,
    /// 空装配点占位提示行（不可交互）
    EmptyHint,
    /// 主构件行（缩进 1）
    Main,
    /// 附属件行（缩进 2）
    Attachment,
    /// 构造子件行：`parent_is_main` 区分挂主构件（缩进 2）或挂附属件（缩进 3）
    SubPart { parent_is_main: bool },
}

/// 扁平化可见行（结构骨架 + 预生成文本，随 revision 缓存，渲染阶段零重计算）
pub(super) struct FlatTreeRow {
    pub kind: FlatRowKind,
    /// 行内交互与折叠的持久化 id 种子（与旧折叠键规则一致）
    pub id_seed: egui::Id,
    pub level: u8,
    pub row_height: f32,
    pub font_size: f32,
    pub ap_idx: usize,
    pub mc_idx: usize,
    pub parent_main_id: NodeId,
    pub att_idx: usize,
    pub att_sibling_count: usize,
    pub node_id: NodeId,
    pub icon: Option<CadIcon>,
    pub sub_name: &'static str,
    pub sub_spec: String,
    pub label: String,
    pub tip: String,
    pub visual: PartVisual,
    pub expanded: bool,
    pub has_children: bool,
    pub completed_mark: bool,
    pub visible: bool,
    pub has_3d_subpart: bool,
    pub eye_visible: Option<bool>,
    pub sub_keys_all: Arc<Vec<String>>,
}

impl FlatTreeRow {
    fn base(
        kind: FlatRowKind,
        id_seed: egui::Id,
        level: u8,
        node_id: NodeId,
        label: String,
    ) -> Self {
        Self {
            kind,
            id_seed,
            level,
            row_height: TREE_ROW_H,
            font_size: 11.5,
            ap_idx: 0,
            mc_idx: 0,
            parent_main_id: 0,
            att_idx: 0,
            att_sibling_count: 0,
            node_id,
            icon: None,
            sub_name: "",
            sub_spec: String::new(),
            label,
            tip: String::new(),
            visual: PartVisual::default(),
            expanded: false,
            has_children: false,
            completed_mark: false,
            visible: true,
            has_3d_subpart: false,
            eye_visible: None,
            sub_keys_all: Arc::default(),
        }
    }
}

/// 单个节点（主构件/附属件）的预计算小写检索文本
#[derive(Clone)]
struct NodeSearchText {
    /// 节点名称小写（主构件子件行过滤沿用「名称命中即全显示」语义）
    name_lower: String,
    /// 名称/材料/规格拼接后的小写文本
    own_lower: String,
    /// 全部子零件「名称+规格」拼接后的小写文本
    subs_lower: String,
    /// 逐个子零件「名称+规格」小写文本（与子零件清单顺序一致）
    sub_texts_lower: Vec<String>,
}

impl NodeSearchText {
    fn new(name: &str, material: &str, spec: &str, sub_parts: &[(&'static str, String)]) -> Self {
        let mut own_lower = String::new();
        for field in [name, material, spec] {
            own_lower.push_str(&field.to_lowercase());
            own_lower.push('\n');
        }
        let mut subs_lower = String::new();
        let mut sub_texts_lower = Vec::with_capacity(sub_parts.len());
        for (sub_name, sub_spec) in sub_parts {
            let mut text = String::new();
            text.push_str(&sub_name.to_lowercase());
            text.push('\n');
            text.push_str(&sub_spec.to_lowercase());
            subs_lower.push_str(&text);
            subs_lower.push('\n');
            sub_texts_lower.push(text);
        }
        Self {
            name_lower: name.to_lowercase(),
            own_lower,
            subs_lower,
            sub_texts_lower,
        }
    }
}

/// 左侧结构树检索索引：随 `(tab_uid, scene_revision)` 缓存，查询词变化仅重过滤，
/// 避免逐行 `to_lowercase` / `spec_description` 与 O(行×零件) 场景子件扫描反复执行。
#[derive(Clone)]
pub(super) struct TreeSearchIndex {
    nodes: HashMap<NodeId, NodeSearchText>,
    /// 主构件整行命中文本 = 自身 + 构造子件 + 全部附属件（含附属件子件）
    main_rows: HashMap<NodeId, String>,
}

impl TreeSearchIndex {
    pub(super) fn build(doc: &PvDocument, fastener_node_ids: &HashSet<NodeId>) -> Self {
        let mut nodes = HashMap::new();
        let mut main_rows = HashMap::new();
        let mut main_seq: HashMap<&'static str, usize> = HashMap::new();
        let mut att_seq: HashMap<&'static str, usize> = HashMap::new();
        for ap in &doc.assemblies {
            for mc in &ap.main_chain {
                let mc_k = main_seq.entry(mc.kind.type_label()).or_insert(0);
                *mc_k += 1;
                let mc_display = format_main_tree_label(mc, *mc_k);
                let mc_subs = main_component_sub_parts(mc, fastener_node_ids.contains(&mc.id));
                let mc_text = NodeSearchText::new(
                    &format!("{} {mc_display}", mc.name),
                    &mc.material,
                    &doc.main_component_spec_description(mc),
                    &mc_subs,
                );
                let mut row = String::new();
                row.push_str(&mc_text.own_lower);
                row.push_str(&mc_text.subs_lower);
                let parent_di = mc.kind.end_diameter_mm();
                for att in &mc.attachments {
                    let ak = att_seq.entry(att.kind.type_label()).or_insert(0);
                    *ak += 1;
                    let att_display = format_attachment_tree_label(att, *ak, parent_di);
                    let att_subs = attachment_sub_parts(att);
                    let att_text = NodeSearchText::new(
                        &format!("{} {att_display}", att.name),
                        &att.material,
                        &att.kind.spec_description(),
                        &att_subs,
                    );
                    row.push_str(&att_text.own_lower);
                    row.push_str(&att_text.subs_lower);
                    nodes.insert(att.id, att_text);
                }
                nodes.insert(mc.id, mc_text);
                main_rows.insert(mc.id, row);
            }
        }
        Self { nodes, main_rows }
    }

    pub(super) fn main_matches(&self, mc_id: NodeId, query_lower: &str) -> bool {
        self.main_rows
            .get(&mc_id)
            .is_some_and(|row| row.contains(query_lower))
    }

    pub(super) fn attachment_matches(&self, att_id: NodeId, query_lower: &str) -> bool {
        self.nodes.get(&att_id).is_some_and(|node| {
            node.own_lower.contains(query_lower) || node.subs_lower.contains(query_lower)
        })
    }

    pub(super) fn attachment_sub_matches(&self, att_id: NodeId, query_lower: &str) -> bool {
        self.nodes
            .get(&att_id)
            .is_some_and(|node| node.subs_lower.contains(query_lower))
    }

    pub(super) fn main_sub_matches(
        &self,
        mc_id: NodeId,
        sub_idx: usize,
        query_lower: &str,
    ) -> bool {
        self.nodes.get(&mc_id).is_some_and(|node| {
            node.name_lower.contains(query_lower)
                || node
                    .sub_texts_lower
                    .get(sub_idx)
                    .is_some_and(|text| text.contains(query_lower))
        })
    }
}

/// 构建 `NodeId → 三维场景实际存在的子零件 key 集合` 索引，
/// 替代子件行逐行扫描 `scene.parts` 的 O(行×零件) 判定。
pub(super) fn collect_scene_sub_keys<'a>(
    parts: impl IntoIterator<Item = (NodeId, Option<&'a str>)>,
) -> HashMap<NodeId, HashSet<String>> {
    let mut out: HashMap<NodeId, HashSet<String>> = HashMap::new();
    for (node_id, key) in parts {
        if let Some(key) = key {
            out.entry(node_id).or_default().insert(key.to_string());
        }
    }
    out
}

/// 元件树视图缓存：结构索引随 revision 缓存，可见行列表随 (查询词, 折叠代次) 重算
pub(super) struct TreeViewCache {
    pub(super) tab_uid: u64,
    pub(super) scene_revision: u64,
    /// 已小写化的查询词缓存键
    pub(super) query_key: String,
    /// 折叠状态代次（折叠交互/全局展开收起递增）
    pub(super) fold_epoch: u64,
    /// 结构重建次数（测试与诊断观测：同 revision 内应保持不变）
    pub(super) rebuilds: u32,
    pub(super) scene_sub_keys: HashMap<NodeId, HashSet<String>>,
    pub(super) fastener_node_ids: HashSet<NodeId>,
    /// 惰性构建的小写检索索引（空查询不构建）
    pub(super) tree_index: Option<TreeSearchIndex>,
    /// 扁平化可见行列表（供 `ScrollArea::show_rows` 只绘视口行）
    pub(super) rows: Vec<FlatTreeRow>,
}

impl TreeViewCache {
    /// 完全复用判定（键全等时 UI 层直接 `Arc::clone`，零分配零重建）
    #[must_use]
    pub(super) fn matches(
        &self,
        tab_uid: u64,
        scene_revision: u64,
        query_key: &str,
        fold_epoch: u64,
    ) -> bool {
        self.tab_uid == tab_uid
            && self.scene_revision == scene_revision
            && self.query_key == query_key
            && self.fold_epoch == fold_epoch
    }

    /// 轻量继承：仅复制结构索引与代次计数（revision 未推进时 UI 层低频调用），
    /// 可见行列表由 [`Self::refresh`] 按新键重算。
    #[must_use]
    pub(super) fn clone_reusable(&self) -> Self {
        Self {
            tab_uid: self.tab_uid,
            scene_revision: self.scene_revision,
            query_key: self.query_key.clone(),
            fold_epoch: self.fold_epoch,
            rebuilds: self.rebuilds,
            scene_sub_keys: self.scene_sub_keys.clone(),
            fastener_node_ids: self.fastener_node_ids.clone(),
            tree_index: self.tree_index.clone(),
            rows: Vec::new(),
        }
    }

    /// 惰性构建小写检索索引（仅非空查询且尚未构建时执行一次）
    fn ensure_index(&mut self, query_key: &str, doc: &PvDocument) {
        if !query_key.is_empty() && self.tree_index.is_none() {
            self.tree_index = Some(TreeSearchIndex::build(doc, &self.fastener_node_ids));
        }
    }

    /// 按 `(tab_uid, scene_revision)` 复用或重建缓存：
    /// - 同 revision 且查询词与折叠代次均未变 → 完全复用（`rebuilds` 不变）；
    /// - 同 revision 但查询词/折叠代次变化 → 复用结构索引，仅重算可见行；
    /// - revision 推进 → 整体重建（`rebuilds` +1，检索索引重惰性构建）。
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn refresh(
        prev: Option<TreeViewCache>,
        tab_uid: u64,
        scene_revision: u64,
        query: &str,
        doc: Option<&PvDocument>,
        scene_sub_keys: &HashMap<NodeId, HashSet<String>>,
        fastener_node_ids: &HashSet<NodeId>,
        fold_probe: &dyn Fn(u8, NodeId) -> bool,
        expand_override: Option<bool>,
        fold_epoch: u64,
    ) -> Self {
        let prev_rebuilds = prev.as_ref().map_or(0, |p| p.rebuilds);
        let query_key = query.trim().to_lowercase();
        let Some(doc) = doc else {
            // 无激活文档：返回空缓存（键照常记录，页签关闭态零成本）
            return TreeViewCache {
                tab_uid,
                scene_revision,
                query_key,
                fold_epoch,
                rebuilds: 0,
                scene_sub_keys: HashMap::new(),
                fastener_node_ids: HashSet::new(),
                tree_index: None,
                rows: Vec::new(),
            };
        };
        if let Some(mut cache) = prev
            && cache.tab_uid == tab_uid
            && cache.scene_revision == scene_revision
        {
            let rows_fresh = cache.query_key == query_key && cache.fold_epoch == fold_epoch;
            cache.fold_epoch = fold_epoch;
            if !rows_fresh {
                cache.query_key = query_key.clone();
                cache.ensure_index(&query_key, doc);
                cache.rows = flatten_visible_rows(
                    doc,
                    &cache.scene_sub_keys,
                    &cache.fastener_node_ids,
                    cache.tree_index.as_ref(),
                    &query_key,
                    fold_probe,
                    expand_override,
                );
            }
            return cache;
        }

        // revision / 标签页推进：结构索引整体重建（继承累计重建次数供热路径复用观测）
        let mut cache = TreeViewCache {
            tab_uid,
            scene_revision,
            query_key: query_key.clone(),
            fold_epoch,
            rebuilds: prev_rebuilds.saturating_add(1),
            scene_sub_keys: scene_sub_keys.clone(),
            fastener_node_ids: fastener_node_ids.clone(),
            tree_index: None,
            rows: Vec::new(),
        };
        cache.ensure_index(&query_key, doc);
        cache.rows = flatten_visible_rows(
            doc,
            &cache.scene_sub_keys,
            &cache.fastener_node_ids,
            cache.tree_index.as_ref(),
            &query_key,
            fold_probe,
            expand_override,
        );
        cache
    }
}

/// 汇总某节点的「场景中实际存在」子件 key 清单（隔离子菜单用）
fn collect_all_keys(
    scene_sub_keys: &HashMap<NodeId, HashSet<String>>,
    node_id: NodeId,
    sub_parts: &[(&'static str, String)],
) -> Vec<String> {
    sub_parts
        .iter()
        .filter(|(k, _)| {
            scene_sub_keys
                .get(&node_id)
                .is_some_and(|keys| keys.contains(*k))
        })
        .map(|(k, _)| (*k).to_string())
        .collect()
}

/// 子件父行上下文（Copy 快照，避免借用行列表自身）
struct SubParentCtx {
    node_id: NodeId,
    ap_idx: usize,
    mc_idx: usize,
    visible: bool,
}

/// 子件行统一构建（附属件子件与主构件构造子件共用）
#[allow(clippy::too_many_arguments)]
fn push_sub_part_rows(
    rows: &mut Vec<FlatTreeRow>,
    parent: SubParentCtx,
    parent_is_main: bool,
    sub_parts: &[(&'static str, String)],
    doc: &PvDocument,
    scene_sub_keys: &HashMap<NodeId, HashSet<String>>,
    tree_index: Option<&TreeSearchIndex>,
    query_key: &str,
    all_keys: Arc<Vec<String>>,
) {
    let prefix = if parent_is_main { "mc_sn" } else { "att_sn" };
    for (sub_idx, (sub_name, sub_spec)) in sub_parts.iter().enumerate() {
        if parent_is_main
            && tree_index
                .is_some_and(|index| !index.main_sub_matches(parent.node_id, sub_idx, query_key))
        {
            continue;
        }
        let has_3d_subpart = scene_sub_keys
            .get(&parent.node_id)
            .is_some_and(|keys| keys.contains(*sub_name));
        let sub_vis =
            parent.visible && (!has_3d_subpart || doc.is_subpart_visible(parent.node_id, sub_name));
        let tip = if sub_spec.is_empty() {
            (*sub_name).to_string()
        } else {
            format!("{sub_name} · {sub_spec}")
        };
        let mut row = FlatTreeRow::base(
            FlatRowKind::SubPart { parent_is_main },
            egui::Id::NULL.with((prefix, parent.node_id, sub_idx)),
            if parent_is_main { 2 } else { 3 },
            parent.node_id,
            (*sub_name).to_string(),
        );
        row.font_size = 10.5;
        row.ap_idx = parent.ap_idx;
        row.mc_idx = parent.mc_idx;
        row.sub_name = sub_name;
        row.sub_spec = sub_spec.clone();
        row.tip = tip;
        row.visible = sub_vis;
        row.has_3d_subpart = has_3d_subpart;
        row.eye_visible = has_3d_subpart.then_some(sub_vis);
        row.sub_keys_all = Arc::clone(&all_keys);
        rows.push(row);
    }
}

/// 把文档树拍平为可见行列表（搜索过滤 + 折叠裁剪 + 文本预生成）
fn flatten_visible_rows(
    doc: &PvDocument,
    scene_sub_keys: &HashMap<NodeId, HashSet<String>>,
    fastener_node_ids: &HashSet<NodeId>,
    tree_index: Option<&TreeSearchIndex>,
    query_key: &str,
    fold_probe: &dyn Fn(u8, NodeId) -> bool,
    expand_override: Option<bool>,
) -> Vec<FlatTreeRow> {
    let query_empty = query_key.is_empty();
    // P1-2 修复：空搜索词（如清空搜索框后 reuse 既有 TreeSearchIndex）绝不查询索引，
    // 否则 `str::contains("")` 恒为 true 会强行展开全部附属件并锁死折叠。
    let active_index = (!query_empty).then_some(tree_index).flatten();
    let mut rows = Vec::new();
    let mut main_seq: HashMap<&'static str, usize> = HashMap::new();
    let mut att_seq: HashMap<&'static str, usize> = HashMap::new();
    for (ap_idx, ap) in doc.assemblies.iter().enumerate() {
        let ap_att_cnt: usize = ap.main_chain.iter().map(|m| m.attachments.len()).sum();
        let ap_open = expand_override.unwrap_or_else(|| fold_probe(FOLD_TAG_AP, ap.id));
        let mut ap_row = FlatTreeRow::base(
            FlatRowKind::AssemblyPoint,
            egui::Id::NULL.with(("ap_fold", ap.id)),
            0,
            ap.id,
            ap.display_title(),
        );
        ap_row.ap_idx = ap_idx;
        ap_row.icon = Some(CadIcon::TreeAssembly);
        ap_row.tip = format!(
            "{} — 主构件 {} 项 / 附属件 {} 项\n单击编辑装配点坐标/姿态 | 双击弹窗 | 右键更多操作",
            ap.display_title(),
            ap.main_chain.len(),
            ap_att_cnt
        );
        ap_row.expanded = ap_open;
        ap_row.has_children = true;
        rows.push(ap_row);
        if !ap_open {
            continue;
        }

        if ap.main_chain.is_empty() {
            let mut hint_row = FlatTreeRow::base(
                FlatRowKind::EmptyHint,
                egui::Id::NULL.with(("ap_hint", ap.id)),
                1,
                ap.id,
                "  (点击上方主构件添加)".to_string(),
            );
            hint_row.font_size = 11.0;
            hint_row.ap_idx = ap_idx;
            rows.push(hint_row);
            continue;
        }

        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
            let mc_k = main_seq.entry(mc.kind.type_label()).or_insert(0);
            *mc_k += 1;
            let mc_label = format_main_tree_label(mc, *mc_k);
            let mc_has_fasteners = fastener_node_ids.contains(&mc.id);
            let mc_sub_parts = main_component_sub_parts(mc, mc_has_fasteners);
            if active_index.is_some_and(|index| !index.main_matches(mc.id, query_key)) {
                continue;
            }
            let mut mc_open = expand_override.unwrap_or_else(|| fold_probe(FOLD_TAG_MC, mc.id));
            if !query_empty {
                mc_open = true;
            }
            let mut mc_row = FlatTreeRow::base(
                FlatRowKind::Main,
                egui::Id::NULL.with(("mc_fold", mc.id)),
                1,
                mc.id,
                mc_label,
            );
            mc_row.ap_idx = ap_idx;
            mc_row.mc_idx = mc_idx;
            mc_row.parent_main_id = mc.id;
            mc_row.icon = Some(main_component_icon(&mc.kind));
            mc_row.tip = format!(
                "{} | {} — 双击打开详细参数",
                doc.main_component_spec_description(mc),
                mc.material
            );
            mc_row.visual = mc.visual;
            mc_row.expanded = mc_open;
            mc_row.has_children = !mc.attachments.is_empty() || !mc_sub_parts.is_empty();
            mc_row.completed_mark = doc.work_mode == WorkMode::Workshop
                && mc.mfg.stage == pv_model::MfgStage::Completed;
            mc_row.visible = mc.visual.visible;
            mc_row.eye_visible = Some(mc.visual.visible);
            rows.push(mc_row);
            if !mc_open {
                continue;
            }

            let parent_di = mc.kind.end_diameter_mm();
            let att_total = mc.attachments.len();
            for (att_idx, att) in mc.attachments.iter().enumerate() {
                let ak = att_seq.entry(att.kind.type_label()).or_insert(0);
                *ak += 1;
                let att_label = format_attachment_tree_label(att, *ak, parent_di);
                let att_subs = attachment_sub_parts(att);
                if active_index.is_some_and(|index| !index.attachment_matches(att.id, query_key)) {
                    continue;
                }
                let sub_hit = !query_empty
                    && active_index
                        .is_some_and(|index| index.attachment_sub_matches(att.id, query_key));
                let mut att_open =
                    expand_override.unwrap_or_else(|| fold_probe(FOLD_TAG_ATT, att.id));
                if sub_hit {
                    att_open = true;
                }
                let mut att_row = FlatTreeRow::base(
                    FlatRowKind::Attachment,
                    egui::Id::NULL.with(("att_sub", att.id)),
                    2,
                    att.id,
                    att_label,
                );
                att_row.ap_idx = ap_idx;
                att_row.mc_idx = mc_idx;
                att_row.parent_main_id = mc.id;
                att_row.att_idx = att_idx;
                att_row.att_sibling_count = att_total;
                att_row.icon = Some(attachment_icon(&att.kind));
                att_row.tip = format!(
                    "{} | {} — 双击打开详细参数",
                    att.kind.spec_description(),
                    att.material
                );
                att_row.visual = att.visual;
                att_row.expanded = att_open;
                att_row.has_children = !att_subs.is_empty();
                att_row.completed_mark = doc.work_mode == WorkMode::Workshop
                    && att.mfg.stage == pv_model::MfgStage::Completed;
                att_row.visible = att.visual.visible;
                att_row.eye_visible = Some(att.visual.visible);
                rows.push(att_row);
                if !att_open || att_subs.is_empty() {
                    continue;
                }
                // 附属件子零件行不做检索过滤（父行命中即全显），保持原语义
                let all_keys = Arc::new(collect_all_keys(scene_sub_keys, att.id, &att_subs));
                let att_parent = SubParentCtx {
                    node_id: att.id,
                    ap_idx,
                    mc_idx,
                    visible: att.visual.visible,
                };
                push_sub_part_rows(
                    &mut rows,
                    att_parent,
                    false,
                    &att_subs,
                    doc,
                    scene_sub_keys,
                    tree_index,
                    query_key,
                    all_keys,
                );
            }

            // 主构件自身构造子件（无中间文件夹，直接平铺在主构件下）
            if !mc_sub_parts.is_empty() {
                let all_keys = Arc::new(collect_all_keys(scene_sub_keys, mc.id, &mc_sub_parts));
                let mc_parent = SubParentCtx {
                    node_id: mc.id,
                    ap_idx,
                    mc_idx,
                    visible: mc.visual.visible,
                };
                push_sub_part_rows(
                    &mut rows,
                    mc_parent,
                    true,
                    &mc_sub_parts,
                    doc,
                    scene_sub_keys,
                    tree_index,
                    query_key,
                    all_keys,
                );
            }
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tree_view_cache_reuses_within_same_revision() {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let (ek, ef) = (HashMap::new(), HashSet::new());
        let c1 = TreeViewCache::refresh(
            None,
            7,
            100,
            "",
            Some(&doc),
            &ek,
            &ef,
            &|_, _| true,
            None,
            0,
        );
        assert_eq!(c1.rebuilds, 1, "首次进入树应构建一次索引与可见行");
        let rows_full = c1.rows.len();
        assert!(rows_full > 0, "预设文档应产出非空可见行列表");
        assert!(c1.tree_index.is_none(), "空搜索词不应构建小写检索索引");

        let c2 = TreeViewCache::refresh(
            Some(c1),
            7,
            100,
            "",
            Some(&doc),
            &ek,
            &ef,
            &|_, _| true,
            None,
            0,
        );
        assert_eq!(
            c2.rebuilds, 1,
            "同一 (tab_uid, scene_revision) 内必须复用缓存"
        );
        assert_eq!(c2.rows.len(), rows_full, "复用帧的可见行列表必须一致");

        let c3 = TreeViewCache::refresh(
            Some(c2),
            7,
            101,
            "",
            Some(&doc),
            &ek,
            &ef,
            &|_, _| true,
            None,
            0,
        );
        assert_eq!(c3.rebuilds, 2, "scene_revision 推进必须重建缓存");
        let rows_before_filter = c3.rows.len();

        let c4 = TreeViewCache::refresh(
            Some(c3),
            7,
            101,
            "筒体",
            Some(&doc),
            &ek,
            &ef,
            &|_, _| true,
            None,
            0,
        );
        assert_eq!(
            c4.rebuilds, 2,
            "查询词变化只应重过滤可见行，不得重建检索索引"
        );
        assert!(c4.tree_index.is_some(), "非空查询应已惰性构建检索索引");
        assert!(
            c4.rows.len() < rows_before_filter,
            "命中过滤后的可见行应少于全量行"
        );
    }

    #[test]
    fn tree_fold_epoch_resizes_rows_without_rebuilding_index() {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let (ek, ef) = (HashMap::new(), HashSet::new());
        let full = TreeViewCache::refresh(
            None,
            7,
            100,
            "",
            Some(&doc),
            &ek,
            &ef,
            &|_, _| true,
            None,
            0,
        );
        let collapsed = TreeViewCache::refresh(
            Some(full),
            7,
            100,
            "",
            Some(&doc),
            &ek,
            &ef,
            &|tag, id| tag == FOLD_TAG_AP && id == doc.assemblies[0].id,
            None,
            1,
        );
        assert_eq!(collapsed.rebuilds, 1, "折叠代次变化不得重建结构索引");
        assert!(
            collapsed.rows.len() < doc.total_node_count() + doc.assemblies.len(),
            "仅首装配点展开时应显著少于全展开行数"
        );
    }

    #[test]
    fn tree_search_index_matches_attachment_sub_parts() -> Result<(), &'static str> {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let shell = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .find(|mc| {
                mc.attachments
                    .iter()
                    .any(|a| matches!(a.kind, pv_model::AttachmentKind::Saddle { .. }))
            })
            .ok_or("preset 3E-128 should have a main component with saddles")?;
        let saddle_id = shell
            .attachments
            .iter()
            .find(|a| matches!(a.kind, pv_model::AttachmentKind::Saddle { .. }))
            .map(|a| a.id)
            .ok_or("saddle attachment should exist")?;
        let index = TreeSearchIndex::build(&doc, &HashSet::new());
        assert!(index.main_matches(shell.id, "垫板"));
        assert!(index.main_matches(shell.id, "腹板"));
        assert!(index.attachment_sub_matches(saddle_id, "垫板"));
        assert!(!index.main_matches(shell.id, "__不存在的关键字__"));
        assert!(!index.attachment_matches(saddle_id, "__不存在的关键字__"));
        Ok(())
    }

    #[test]
    fn tree_search_index_matches_case_insensitive_text() {
        // 索引内所有可检索文本均已小写化，查询侧只需一次 to_lowercase。
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let index = TreeSearchIndex::build(&doc, &HashSet::new());
        let Some(mc) = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .next()
        else {
            return;
        };
        assert!(
            index.main_matches(mc.id, &mc.name.to_lowercase()),
            "主构件名称（小写）应命中自身"
        );
        assert!(
            index.main_matches(mc.id, &mc.material.to_lowercase()),
            "主构件材料（小写）应命中自身"
        );
    }

    #[test]
    fn scene_sub_key_index_groups_parts_by_node() {
        let index = collect_scene_sub_keys([
            (7_u64, Some("垫片")),
            (7_u64, Some("管法兰")),
            (8_u64, None),
            (9_u64, Some("垫板")),
        ]);
        assert_eq!(index.get(&7).map(HashSet::len), Some(2));
        assert!(index.get(&7).is_some_and(|keys| keys.contains("垫片")));
        assert!(!index.contains_key(&8), "无子件 key 的构件不入索引");
        assert!(index.get(&9).is_some_and(|keys| keys.contains("垫板")));
    }

    #[test]
    fn clearing_search_does_not_force_expand_collapsed_attachments() {
        let doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        let probe_collapsed_atts = |tag: u8, _id: NodeId| tag != FOLD_TAG_ATT;

        // 1. 先执行非空搜索，惰性构造 `tree_index`
        let searched = TreeViewCache::refresh(
            None,
            1,
            10,
            "管板",
            Some(&doc),
            &HashMap::new(),
            &HashSet::new(),
            &probe_collapsed_atts,
            None,
            0,
        );
        assert!(searched.tree_index.is_some(), "非空搜索后应保留惰性索引");

        // 2. 清空搜索框（沿用既有缓存的 Some(tree_index)）：附属件绝不能因空串命中而强制展开
        let cleared = TreeViewCache::refresh(
            Some(searched),
            1,
            10,
            "",
            Some(&doc),
            &HashMap::new(),
            &HashSet::new(),
            &probe_collapsed_atts,
            None,
            1,
        );
        assert!(cleared.tree_index.is_some());
        let att_rows: Vec<&FlatTreeRow> = cleared
            .rows
            .iter()
            .filter(|r| r.kind == FlatRowKind::Attachment)
            .collect();
        assert!(!att_rows.is_empty(), "应包含附属件行");
        assert!(
            att_rows.iter().all(|r| !r.expanded),
            "清空搜索后附属件必须遵守 fold_probe 默认折叠态，绝不得被 str::contains(\"\") 锁死展开"
        );
        assert!(
            !cleared.rows.iter().any(|r| r.kind
                == FlatRowKind::SubPart {
                    parent_is_main: false
                }),
            "已折叠附属件的子件行不应展示"
        );
    }
}
