//! 核心设备文档 `PvDocument`、装配点拓扑与主从构件容器

use crate::attachments::AttachmentKind;
use crate::specs::{
    AttachmentExtraSpec, CladSpec, ComponentDesignCondition, EnterpriseProfile, LadderDetailSpec,
    MainPartExtraMeta, MainPlacementOverride, PlatformDetailSpec,
};
use crate::{
    LiningSpec, MainComponentKind, MfgStage, MfgStatus, NodeId, Orientation, PartVisual,
    ProjectMeta, WorkMode,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// 寄生附属件节点
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct Attachment {
    /// 节点 ID
    pub id: NodeId,
    /// 位号/名称（如 `V1`、`D1`、`C1`、`鞍座1`）
    pub name: String,
    /// 材料牌号
    pub material: String,
    /// 材料密度（kg/m³）
    pub density_kg_m3: f64,
    /// 附属件参数
    pub kind: AttachmentKind,
    /// 颜色与显隐
    pub visual: PartVisual,
    /// 车间制造报工状态
    pub mfg: MfgStatus,
}

/// 主构件节点
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct MainComponent {
    /// 节点 ID
    pub id: NodeId,
    /// 名称（如 `设备法兰1`、`锥壳1`、`筒体2`）
    pub name: String,
    /// 材料牌号
    pub material: String,
    /// 材料密度（kg/m³）
    pub density_kg_m3: f64,
    /// 主构件参数
    pub kind: MainComponentKind,
    /// 颜色与显隐
    pub visual: PartVisual,
    /// 车间制造报工状态
    pub mfg: MfgStatus,
    /// 挂载在此主构件上的全部附属件
    pub attachments: Vec<Attachment>,
}

/// 装配点自定义右手局部坐标基（1:1 承接高惠 GHPV `ax3_Dir` / `ax3_XDir` 等任意空间方向）
///
/// 约定：
/// - `axis_dir` 为主构件链生长方向（局部 `+Z`）；
/// - `zero_angle_dir` 为接管/附件 0° 基准方向（局部 `+X`，与 `axis_dir` 正交）；
/// - 局部 `+Y`（90° 方向）由右手定则 `axis_dir × zero_angle_dir` 确定。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AssemblyFrame {
    /// 主轴延伸方向向量（局部 +Z）
    pub axis_dir: [f64; 3],
    /// 周向 0° 基准方向向量（局部 +X）
    pub zero_angle_dir: [f64; 3],
}

/// 装配点节点（对应 GHPV 树 `装配点1(X:0 Y:0 Z:0 卧)`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct AssemblyPoint {
    /// 装配点 ID
    pub id: NodeId,
    /// 名称
    pub name: String,
    /// 起点坐标（mm）
    pub origin_mm: [f64; 3],
    /// 姿态（立/卧/斜）
    pub orientation: Orientation,
    /// 可选自定义右手局部坐标基（非标准立/卧姿态如反向立式 -Z、水平偏角卧式等）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom_frame: Option<AssemblyFrame>,
    /// 首尾顺接的主构件链
    pub main_chain: Vec<MainComponent>,
}

fn vec3_normalize(v: [f64; 3]) -> Option<[f64; 3]> {
    let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if len.is_finite() && len > 1e-9 {
        Some([v[0] / len, v[1] / len, v[2] / len])
    } else {
        None
    }
}

fn vec3_dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn vec3_cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

impl AssemblyPoint {
    /// 树状展示标题
    #[must_use]
    pub fn display_title(&self) -> String {
        format!(
            "{}(X:{:.0} Y:{:.0} Z:{:.0} {})",
            self.name,
            self.origin_mm[0],
            self.origin_mm[1],
            self.origin_mm[2],
            self.orientation.label()
        )
    }

    /// 计算装配点在世界坐标系下的右手正交基 `(local_x_0deg, local_y_90deg, local_z_axis)`
    ///
    /// - 标准立式：`X=(1,0,0), Y=(0,1,0), Z=(0,0,1)`
    /// - 标准卧式：`X=(0,0,1)[正上方0°], Y=(0,-1,0)[前侧90°], Z=(1,0,0)[向右轴向]`
    /// - 若存在有效 `custom_frame`，按 Gram-Schmidt 正交化并由右手定则 `Y = Z × X` 构成严格正交基。
    #[must_use]
    pub fn world_axes(&self) -> ([f64; 3], [f64; 3], [f64; 3]) {
        if let Some(frame) = self.custom_frame
            && let Some(z) = vec3_normalize(frame.axis_dir)
        {
            let proj = vec3_dot(frame.zero_angle_dir, z);
            let x_orth = [
                frame.zero_angle_dir[0] - proj * z[0],
                frame.zero_angle_dir[1] - proj * z[1],
                frame.zero_angle_dir[2] - proj * z[2],
            ];
            let x = vec3_normalize(x_orth).unwrap_or_else(|| {
                let fallback = if z[2].abs() < 0.9 {
                    [0.0, 0.0, 1.0]
                } else {
                    [1.0, 0.0, 0.0]
                };
                let p = vec3_dot(fallback, z);
                vec3_normalize([
                    fallback[0] - p * z[0],
                    fallback[1] - p * z[1],
                    fallback[2] - p * z[2],
                ])
                .unwrap_or([1.0, 0.0, 0.0])
            });
            let y = vec3_cross(z, x);
            return (x, y, z);
        }
        match self.orientation {
            Orientation::Vertical => ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]),
            Orientation::Horizontal => ([0.0, 0.0, 1.0], [0.0, -1.0, 0.0], [1.0, 0.0, 0.0]),
            Orientation::Tilted { yaw_deg, pitch_deg } => {
                let (sy, cy) = yaw_deg.to_radians().sin_cos();
                let (sp, cp) = pitch_deg.to_radians().sin_cos();
                // 等价于 Rz(yaw) * Ry(pitch) 的三列
                let x = [cy * cp, sy * cp, -sp];
                let y = [-sy, cy, 0.0];
                let z = [cy * sp, sy * sp, cp];
                (x, y, z)
            }
        }
    }

    /// 导出至高惠 GHPV `document.json` 所需的 `(ax3_Dir, ax3_XDir)` 向量对
    ///
    /// 对齐高惠实测约定：
    /// - 立式（`|dir.z| > 0.7`）：`ax3_Dir = local_z`，`ax3_XDir = local_x`（0° 方向）
    /// - 卧式/水平面（`|dir.z| <= 0.7`）：`ax3_Dir = local_z`，`ax3_XDir = -local_y`（270°/+Y，使得 `ax3_Dir × ax3_XDir = local_x` 指向正上方 0°）
    #[must_use]
    pub fn ghpv_ax3_vectors(&self) -> ([f64; 3], [f64; 3]) {
        let (x, y, z) = self.world_axes();
        if z[2].abs() > 0.7 {
            (z, x)
        } else {
            (z, [-y[0], -y[1], -y[2]])
        }
    }

    /// 将附属件轴向偏移按指定的定位基准（父构件起点 / 封头切线）换算为相对父构件局部起点的偏移（mm）
    #[must_use]
    pub fn resolve_attachment_axial_mm(
        &self,
        parent_id: NodeId,
        axial_offset_mm: f64,
        datum: crate::AxialDatum,
    ) -> f64 {
        if datum == crate::AxialDatum::ComponentStart {
            return axial_offset_mm;
        }
        let mut cursor = 0.0_f64;
        let mut last_head_tl: Option<f64> = None;
        for (idx, mc) in self.main_chain.iter().enumerate() {
            let prev = idx.checked_sub(1).and_then(|i| self.main_chain.get(i));
            let nested = is_skirt_nested_bottom_head(prev, mc);
            let adv = mc.kind.axial_advance_mm();
            let seg_cursor = if nested { cursor - adv } else { cursor };
            let self_tl_local = match &mc.kind {
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    straight_flange_mm,
                    flipped,
                    ..
                } => {
                    let dome_h = inner_diameter_mm * 0.25;
                    Some(if *flipped {
                        dome_h
                    } else {
                        *straight_flange_mm
                    })
                }
                MainComponentKind::SphericalDishedHead {
                    head_kind,
                    inner_diameter_mm,
                    crown_radius_mm,
                    knuckle_radius_mm,
                    straight_flange_mm,
                    flipped,
                    ..
                } => {
                    let dome_h = crate::spherical_head_dome_height_mm(
                        *head_kind,
                        *inner_diameter_mm,
                        *crown_radius_mm,
                        *knuckle_radius_mm,
                    );
                    Some(if *flipped {
                        dome_h
                    } else {
                        *straight_flange_mm
                    })
                }
                _ => None,
            };
            if let Some(tl_local) = self_tl_local {
                last_head_tl = Some(seg_cursor + tl_local);
            }
            if mc.id == parent_id {
                if let Some(tl_local) = self_tl_local {
                    return tl_local + axial_offset_mm;
                }
                if let Some(prev_tl) = last_head_tl {
                    return prev_tl + axial_offset_mm - seg_cursor;
                }
                return axial_offset_mm;
            }
            if !nested {
                cursor += adv;
            }
        }
        axial_offset_mm
    }
}

/// 三维审图批注便签（借鉴 SolidCraft `note.*` 与 GHPV View 元件记录）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct ReviewNote {
    /// 批注 ID
    pub id: u64,
    /// 关联构件 ID（可选）
    pub target_node: Option<NodeId>,
    /// 提出人
    pub author: String,
    /// 批注内容
    pub content: String,
    /// 是否已销项
    pub resolved: bool,
}

/// 命名检查点快照（借鉴 SolidCraft `edit.checkpoint`）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct NamedCheckpoint {
    /// 快照名称
    pub label: String,
    /// 序列化后的装配点 JSON 快照
    pub assemblies_json: String,
}

/// 单台/组合设备顶层文档（对应一个 `.pvdoc` 文件与一个多文档标签页）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PvDocument {
    /// 文档模式版本号
    pub schema_version: u32,
    /// 文件名/标签标题（如 `3E-128.pvdoc`）
    pub title: String,
    /// 是否有未保存修改
    pub dirty: bool,
    /// 当前工作模式（建模设计 vs 车间制造）
    pub work_mode: WorkMode,
    /// 工程设计总参数
    pub meta: ProjectMeta,
    /// 湖阳特种防腐内衬配方
    pub lining: LiningSpec,
    /// 全部装配点列表
    pub assemblies: Vec<AssemblyPoint>,
    /// 3D 审图批注列表
    pub notes: Vec<ReviewNote>,
    /// 命名检查点列表
    pub checkpoints: Vec<NamedCheckpoint>,
    /// 下一个分配的节点 ID
    pub next_node_id: NodeId,
    /// 老项目标准快照锁定（保存/新建时记录的标准目录与公式版本指纹；
    /// 旧 `.pvdoc` 不带此字段时反序列化为 `None`，100% 向后兼容，
    /// 打开历史工程默认保持原口径不擅自重算改数）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard_snapshot: Option<crate::standard_snapshot::StandardSnapshotLock>,
}

/// 主构件工程计算几何与统计快照（单重、容积、内外表面积、质心偏移、下料展开长）
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema, Default)]
pub struct ComponentComputedSnapshot {
    /// 净重/单重（kg）
    #[serde(default)]
    pub weight_kg: f64,
    /// 内部容积（m³）
    #[serde(default)]
    pub internal_volume_m3: f64,
    /// 外表面积（m²）
    #[serde(default)]
    pub outer_area_m2: f64,
    /// 内表面积（m²）
    #[serde(default)]
    pub inner_area_m2: f64,
    /// 质心距起始截面偏移（mm）
    #[serde(default)]
    pub cg_offset_mm: f64,
    /// 筒节/板材下料展开长度（mm）
    #[serde(default)]
    pub unfold_length_mm: f64,
}

impl PvDocument {
    /// 分配新的节点 ID
    pub fn alloc_id(&mut self) -> NodeId {
        let id = self.next_node_id;
        self.next_node_id += 1;
        id
    }

    /// 统计节点总数（对齐 GHPV 左侧树右上角节点计数）
    #[must_use]
    pub fn total_node_count(&self) -> usize {
        let mut count = self.assemblies.len();
        for ap in &self.assemblies {
            count += ap.main_chain.len();
            for mc in &ap.main_chain {
                count += mc.attachments.len();
            }
        }
        count
    }

    /// 统计制造完工率（已完工节点 / 总零部件节点）
    #[must_use]
    pub fn workshop_progress(&self) -> (usize, usize) {
        let mut done = 0usize;
        let mut total = 0usize;
        for ap in &self.assemblies {
            for mc in &ap.main_chain {
                total += 1;
                if mc.mfg.stage == MfgStage::Completed {
                    done += 1;
                }
                for att in &mc.attachments {
                    total += 1;
                    if att.mfg.stage == MfgStage::Completed {
                        done += 1;
                    }
                }
            }
        }
        (done, total)
    }

    /// 按 ID 查找主构件（不可变）
    #[must_use]
    pub fn find_main(&self, id: NodeId) -> Option<&MainComponent> {
        self.assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .find(|m| m.id == id)
    }

    /// 按 ID 查找主构件（可变）
    pub fn find_main_mut(&mut self, id: NodeId) -> Option<&mut MainComponent> {
        self.assemblies
            .iter_mut()
            .flat_map(|a| a.main_chain.iter_mut())
            .find(|m| m.id == id)
    }

    /// 按 ID 查找附属件（不可变）
    #[must_use]
    pub fn find_attachment(&self, id: NodeId) -> Option<&Attachment> {
        self.assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .flat_map(|m| m.attachments.iter())
            .find(|att| att.id == id)
    }

    /// 按 ID 查找附属件（可变）
    pub fn find_attachment_mut(&mut self, id: NodeId) -> Option<&mut Attachment> {
        self.assemblies
            .iter_mut()
            .flat_map(|a| a.main_chain.iter_mut())
            .flat_map(|m| m.attachments.iter_mut())
            .find(|att| att.id == id)
    }

    /// 获取任意构件的视觉样式
    #[must_use]
    pub fn get_visual(&self, id: NodeId) -> Option<PartVisual> {
        if let Some(m) = self.find_main(id) {
            return Some(m.visual);
        }
        self.find_attachment(id).map(|a| a.visual)
    }

    /// 修改任意构件的视觉样式
    pub fn set_visual(&mut self, id: NodeId, visual: PartVisual) -> bool {
        if let Some(m) = self.find_main_mut(id) {
            m.visual = visual;
            self.dirty = true;
            return true;
        }
        if let Some(a) = self.find_attachment_mut(id) {
            a.visual = visual;
            self.dirty = true;
            return true;
        }
        false
    }

    /// 设置任意构件的制造报工阶段
    pub fn set_mfg_stage(&mut self, id: NodeId, stage: MfgStage) -> bool {
        if let Some(m) = self.find_main_mut(id) {
            m.mfg.stage = stage;
            self.dirty = true;
            return true;
        }
        if let Some(a) = self.find_attachment_mut(id) {
            a.mfg.stage = stage;
            self.dirty = true;
            return true;
        }
        false
    }

    /// 全部 10 类构件级侧表键前缀（挂于 `meta.extra_params`）
    const NODE_EXTRA_PREFIXES: [&'static str; 10] = [
        "__clad.",
        "__dcond.",
        "__plat.",
        "__subhide.",
        "__std.",
        "__snap.",
        "__main_extra.",
        "__mc_place.",
        "__ladder.",
        "__att_extra.",
    ];

    /// 删除指定构件节点（主构件或附属件，同时清理关联的全部 10 类侧表键及主构件下所有子附件的侧表键）
    pub fn delete_node(&mut self, id: NodeId) -> bool {
        for ap in &mut self.assemblies {
            if let Some(pos) = ap.main_chain.iter().position(|m| m.id == id) {
                let removed = ap.main_chain.remove(pos);
                let mut ids_to_clear = Vec::with_capacity(1 + removed.attachments.len());
                ids_to_clear.push(removed.id);
                for att in &removed.attachments {
                    ids_to_clear.push(att.id);
                }
                for target_id in ids_to_clear {
                    self.clear_node_extra_specs(target_id);
                }
                self.dirty = true;
                return true;
            }
            for mc in &mut ap.main_chain {
                let abefore = mc.attachments.len();
                mc.attachments.retain(|a| a.id != id);
                if mc.attachments.len() != abefore {
                    self.clear_node_extra_specs(id);
                    self.dirty = true;
                    return true;
                }
            }
        }
        false
    }

    fn clear_node_extra_specs(&mut self, id: NodeId) {
        for prefix in Self::NODE_EXTRA_PREFIXES {
            self.meta.extra_params.remove(&format!("{prefix}{id}"));
        }
    }

    /// 读取构件当前隐藏的子零件键列表（例如接管的 `管法兰`、`垫片`、`螺柱/螺母组`、`补强圈`）
    #[must_use]
    pub fn hidden_subparts_for(&self, node_id: NodeId) -> Vec<String> {
        self.meta
            .extra_params
            .get(&format!("__subhide.{node_id}"))
            .and_then(|s| serde_json::from_str::<Vec<String>>(s).ok())
            .unwrap_or_default()
    }

    /// 判断某构件的指定子零件是否处于可见状态
    #[must_use]
    pub fn is_subpart_visible(&self, node_id: NodeId, sub_key: &str) -> bool {
        !self
            .hidden_subparts_for(node_id)
            .iter()
            .any(|k| k == sub_key)
    }

    /// 设置某构件指定子零件的显隐状态
    pub fn set_subpart_visible(&mut self, node_id: NodeId, sub_key: &str, visible: bool) {
        let key = format!("__subhide.{node_id}");
        let mut hidden = self.hidden_subparts_for(node_id);
        if visible {
            hidden.retain(|k| k != sub_key);
        } else if !hidden.iter().any(|k| k == sub_key) {
            hidden.push(sub_key.to_string());
        }
        if hidden.is_empty() {
            self.meta.extra_params.remove(&key);
        } else if let Ok(json) = serde_json::to_string(&hidden) {
            self.meta.extra_params.insert(key, json);
        }
        self.dirty = true;
    }

    /// 切换某构件指定子零件的显隐状态，返回切换后的可见性
    pub fn toggle_subpart_visible(&mut self, node_id: NodeId, sub_key: &str) -> bool {
        let next = !self.is_subpart_visible(node_id, sub_key);
        self.set_subpart_visible(node_id, sub_key, next);
        next
    }

    /// 清空指定构件的所有子零件隐藏标记
    pub fn clear_hidden_subparts_for(&mut self, node_id: NodeId) {
        if self
            .meta
            .extra_params
            .remove(&format!("__subhide.{node_id}"))
            .is_some()
        {
            self.dirty = true;
        }
    }

    /// 清空全部构件的子零件隐藏标记
    pub fn clear_all_hidden_subparts(&mut self) {
        let keys: Vec<String> = self
            .meta
            .extra_params
            .keys()
            .filter(|k| k.starts_with("__subhide."))
            .cloned()
            .collect();
        if !keys.is_empty() {
            for k in keys {
                self.meta.extra_params.remove(&k);
            }
            self.dirty = true;
        }
    }

    /// 统计文档中被隐藏的主构件、附属件及子零件总数量
    #[must_use]
    pub fn hidden_node_count(&self) -> usize {
        let mut hidden = 0usize;
        for ap in &self.assemblies {
            for mc in &ap.main_chain {
                if !mc.visual.visible {
                    hidden += 1;
                }
                for att in &mc.attachments {
                    if !att.visual.visible {
                        hidden += 1;
                    }
                }
            }
        }
        hidden
            + self
                .meta
                .extra_params
                .keys()
                .filter(|k| k.starts_with("__subhide."))
                .count()
    }

    /// 判断文档中是否存在任意被隐藏的主构件、附属件或子零件
    #[must_use]
    pub fn has_any_hidden(&self) -> bool {
        self.hidden_node_count() > 0
    }

    /// 获取主构件类型的默认执行标准
    #[must_use]
    pub fn default_standard_for_main(kind: &MainComponentKind) -> String {
        match kind {
            MainComponentKind::Cylinder { .. }
            | MainComponentKind::Cone { .. }
            | MainComponentKind::FlatCover { .. } => "GB/T 150.3-2024".to_string(),
            MainComponentKind::EllipticalHead { standard, .. }
            | MainComponentKind::SphericalDishedHead { standard, .. } => {
                if standard.trim().is_empty() {
                    "GB/T 25198-2023".to_string()
                } else {
                    standard.clone()
                }
            }
            MainComponentKind::EquipmentFlange { .. } => "NB/T 47021-2012".to_string(),
            MainComponentKind::Gasket { .. } => "NB/T 47024-2012".to_string(),
            MainComponentKind::Tubesheet { .. } => pv_standards::GB151_CURRENT_STANDARD.to_string(),
            MainComponentKind::SphereShell { .. } => "GB/T 12337-2014".to_string(),
            MainComponentKind::Skirt { .. } => "NB/T 47041-2014".to_string(),
            MainComponentKind::TankBottom { .. } | MainComponentKind::TankRoof { .. } => {
                "NB/T 47003.1-2022".to_string()
            }
            MainComponentKind::ExpansionJoint { standard, .. } => {
                if standard.trim().is_empty() {
                    "GB/T 16749-2018".to_string()
                } else {
                    standard.clone()
                }
            }
        }
    }

    /// 获取附属件类型的默认执行标准
    #[must_use]
    pub fn default_standard_for_attachment(kind: &AttachmentKind) -> String {
        match kind {
            AttachmentKind::Nozzle {
                is_manhole,
                flange_spec,
                ..
            } => {
                if !flange_spec.standard.trim().is_empty() {
                    flange_spec.standard.clone()
                } else if *is_manhole {
                    "HG/T 21515-2014".to_string()
                } else {
                    "HG/T 20592-2009".to_string()
                }
            }
            AttachmentKind::Saddle { .. } => "NB/T 47065.1-2018".to_string(),
            AttachmentKind::SupportLeg { .. } => "NB/T 47065.2-2018".to_string(),
            AttachmentKind::SupportLug { .. } => "NB/T 47065.3-2018".to_string(),
            AttachmentKind::BracketSupport { .. } => "NB/T 47065.4-2018".to_string(),
            AttachmentKind::TubeBundle { .. } => pv_standards::GB151_CURRENT_STANDARD.to_string(),
            AttachmentKind::SphereColumns { .. } => "GB/T 12337-2014".to_string(),
            AttachmentKind::StiffeningRing { .. } => "GB/T 150.3-2024".to_string(),
            AttachmentKind::Platform { .. } => "HG/T 21543-2009".to_string(),
            AttachmentKind::Ladder {
                is_spiral,
                standard_code,
                ..
            } => {
                if !standard_code.trim().is_empty() {
                    return standard_code.clone();
                }
                if *is_spiral {
                    "GB 4053.2-2009".to_string()
                } else {
                    "GB 4053.1-2009".to_string()
                }
            }
            AttachmentKind::PreWeldClip { .. } => "HG/T 21574-2018".to_string(),
            AttachmentKind::LiftingLug { .. } => "HG/T 21574-2018".to_string(),
            AttachmentKind::SightGlass { .. } => "NB/T 47017-2011".to_string(),
            AttachmentKind::TowerInternal { .. } => "NB/T 47041-2014".to_string(),
            AttachmentKind::NameplateAndGround { .. } => "TSG 21-2016".to_string(),
            AttachmentKind::LevelGauge { .. } => "HG/T 21584-2016".to_string(),
            // 按 PN / 是否快开落 HG/T 21528~21535-2014 分册；超族时退总则（审计 P0-7）
            AttachmentKind::Handhole {
                pn_mpa,
                is_quick_open,
                ..
            } => pv_standards::handhole_series_standard(*pn_mpa, *is_quick_open).to_string(),
            AttachmentKind::InsulationSupportRing { .. } => "SH/T 3098-2011".to_string(),
            AttachmentKind::HelicalStrake { .. } => "NB/T 47041-2014".to_string(),
            AttachmentKind::InternalBaffleOrPipe { .. } => "HG/T 20583-2020".to_string(),
            AttachmentKind::SafetyReliefDevice { .. } => "GB/T 12243-2021".to_string(),
            AttachmentKind::ExternalJacketOrCoil { .. } => "HG/T 20582-2020".to_string(),
            AttachmentKind::AgitatorAssembly { .. } => "HG/T 20569-2013".to_string(),
            AttachmentKind::BreatherAndArrestor { .. } => "SY/T 0511.1-2010".to_string(),
            AttachmentKind::CathodicAnode { .. } => "GB/T 4948-2002".to_string(),
            AttachmentKind::DrainAndVentSet { .. } => "HG/T 20592-2009".to_string(),
            AttachmentKind::CustomPart { part_no, .. } => {
                if part_no.trim().is_empty() {
                    "企业非标图".to_string()
                } else {
                    part_no.trim().to_string()
                }
            }
        }
    }

    /// 读取任意主构件或附属件的有效执行标准（优先取用户自定义覆盖，否则取原生/默认标准）
    #[must_use]
    pub fn effective_standard(&self, node_id: NodeId) -> String {
        if let Some(custom) = self.meta.extra_params.get(&format!("__std.{node_id}"))
            && !custom.trim().is_empty()
        {
            return custom.clone();
        }
        for ap in &self.assemblies {
            for mc in &ap.main_chain {
                if mc.id == node_id {
                    return Self::default_standard_for_main(&mc.kind);
                }
                for att in &mc.attachments {
                    if att.id == node_id {
                        return Self::default_standard_for_attachment(&att.kind);
                    }
                }
            }
        }
        String::new()
    }

    /// 设置任意主构件或附属件的执行标准（并同步写入原生 `standard` 字段）
    pub fn set_component_standard(&mut self, node_id: NodeId, standard: &str) -> bool {
        let trimmed = standard.trim();
        let mut found = false;
        for ap in &mut self.assemblies {
            for mc in &mut ap.main_chain {
                if mc.id == node_id {
                    found = true;
                    match &mut mc.kind {
                        MainComponentKind::EllipticalHead {
                            standard: cur_std, ..
                        }
                        | MainComponentKind::SphericalDishedHead {
                            standard: cur_std, ..
                        }
                        | MainComponentKind::ExpansionJoint {
                            standard: cur_std, ..
                        } => {
                            cur_std.clear();
                            cur_std.push_str(trimmed);
                        }
                        _ => {}
                    }
                    break;
                }
                for att in &mut mc.attachments {
                    if att.id == node_id {
                        found = true;
                        if let AttachmentKind::Nozzle { flange_spec, .. } = &mut att.kind
                            && (trimmed.contains("20592")
                                || trimmed.contains("20615")
                                || trimmed.contains("20623")
                                || trimmed.contains("B16.5")
                                || trimmed.contains("47021")
                                || trimmed.contains("47022")
                                || trimmed.contains("47023"))
                        {
                            flange_spec.standard = trimmed.to_string();
                        }
                        if let AttachmentKind::Ladder { standard_code, .. } = &mut att.kind {
                            *standard_code = trimmed.to_string();
                        }
                        break;
                    }
                }
                if found {
                    break;
                }
            }
            if found {
                break;
            }
        }
        if !found {
            return false;
        }
        let key = format!("__std.{node_id}");
        if trimmed.is_empty() {
            self.meta.extra_params.remove(&key);
        } else {
            self.meta.extra_params.insert(key, trimmed.to_string());
        }
        self.dirty = true;
        true
    }

    /// 读取构件复合板/堆焊复层规格（未设置时返回默认禁用）
    #[must_use]
    pub fn get_clad(&self, node_id: NodeId) -> CladSpec {
        self.meta
            .extra_params
            .get(&format!("__clad.{node_id}"))
            .and_then(|s| serde_json::from_str::<CladSpec>(s).ok())
            .unwrap_or_default()
    }

    /// 写入构件复合板/堆焊复层规格
    pub fn set_clad(&mut self, node_id: NodeId, spec: &CladSpec) {
        let key = format!("__clad.{node_id}");
        if !spec.enabled {
            self.meta.extra_params.remove(&key);
        } else if let Ok(json) = serde_json::to_string(spec) {
            self.meta.extra_params.insert(key, json);
        }
        self.dirty = true;
    }

    /// 读取主构件的只读工程汇总快照（单重、容积、内外表面积、距起始焊缝线质心、下料展开长）
    #[must_use]
    pub fn get_computed_snapshot(&self, node_id: NodeId) -> Option<ComponentComputedSnapshot> {
        self.meta
            .extra_params
            .get(&format!("__snap.{node_id}"))
            .and_then(|s| serde_json::from_str::<ComponentComputedSnapshot>(s).ok())
    }

    /// 写入主构件的工程汇总快照（用于快速汇总与历史重量偏差对比）
    pub fn set_computed_snapshot(&mut self, node_id: NodeId, snap: &ComponentComputedSnapshot) {
        if let Ok(json) = serde_json::to_string(snap) {
            self.meta
                .extra_params
                .insert(format!("__snap.{node_id}"), json);
        }
    }

    /// 读取构件级设计条件（未设置时自动继承项目总工况）
    #[must_use]
    pub fn get_design_cond(&self, node_id: NodeId) -> ComponentDesignCondition {
        self.meta
            .extra_params
            .get(&format!("__dcond.{node_id}"))
            .and_then(|s| serde_json::from_str::<ComponentDesignCondition>(s).ok())
            .unwrap_or_else(|| ComponentDesignCondition::from_project_meta(&self.meta))
    }

    /// 写入构件级设计条件
    pub fn set_design_cond(&mut self, node_id: NodeId, cond: &ComponentDesignCondition) {
        let key = format!("__dcond.{node_id}");
        if !cond.override_enabled {
            self.meta.extra_params.remove(&key);
        } else if let Ok(json) = serde_json::to_string(cond) {
            self.meta.extra_params.insert(key, json);
        }
        self.dirty = true;
    }

    /// 读取主构件工艺扩展元数据（封头型式/成形方法/筒体类型/锥壳折边/法兰BCD等）
    #[must_use]
    pub fn get_main_extra_meta(&self, node_id: NodeId) -> MainPartExtraMeta {
        self.meta
            .extra_params
            .get(&format!("__main_extra.{node_id}"))
            .and_then(|s| serde_json::from_str::<MainPartExtraMeta>(s).ok())
            .unwrap_or_default()
    }

    /// 读取主构件含封头型式元数据的规格描述。
    #[must_use]
    pub fn main_component_spec_description(&self, component: &MainComponent) -> String {
        match &component.kind {
            MainComponentKind::EllipticalHead {
                inner_diameter_mm,
                thickness_mm,
                min_formed_thickness_mm,
                ..
            } => {
                let stored_type = self.get_main_extra_meta(component.id).head_type;
                let head_type = match stored_type.trim() {
                    "EHB" => "EHB",
                    "EHA" | "" => "EHA",
                    _ => "椭圆封头",
                };
                format!(
                    "{head_type} Di{inner_diameter_mm:.0}×{thickness_mm:.0}({min_formed_thickness_mm:.1})"
                )
            }
            MainComponentKind::SphericalDishedHead {
                head_kind,
                inner_diameter_mm,
                thickness_mm,
                crown_radius_mm,
                ..
            } => {
                let stored_type = self.get_main_extra_meta(component.id).head_type;
                let head_type = match (head_kind, stored_type.trim()) {
                    (crate::SphericalHeadKind::Hemispherical, "" | "HHA") => "HHA",
                    (crate::SphericalHeadKind::Torispherical, "" | "THA") => "THA",
                    (crate::SphericalHeadKind::Torispherical, "THB") => "THB",
                    (crate::SphericalHeadKind::SphericalCap, "" | "SDH") => "SDH",
                    _ => head_kind.label(),
                };
                format!(
                    "{head_type} Di{inner_diameter_mm:.0}×{thickness_mm:.0} Ri={crown_radius_mm:.0}"
                )
            }
            _ => component.kind.spec_description(),
        }
    }

    /// 写入主构件工艺扩展元数据（全空时自动清理侧表键）
    pub fn set_main_extra_meta(&mut self, node_id: NodeId, meta: &MainPartExtraMeta) {
        let key = format!("__main_extra.{node_id}");
        if meta.is_empty() {
            self.meta.extra_params.remove(&key);
        } else if let Ok(json) = serde_json::to_string(meta) {
            self.meta.extra_params.insert(key, json);
        }
        self.dirty = true;
    }

    /// 读取 HG/T 21543 平台托架与绝热细部规格
    #[must_use]
    pub fn get_platform_spec(&self, node_id: NodeId) -> PlatformDetailSpec {
        self.meta
            .extra_params
            .get(&format!("__plat.{node_id}"))
            .and_then(|s| serde_json::from_str::<PlatformDetailSpec>(s).ok())
            .unwrap_or_default()
    }

    /// 写入 HG/T 21543 平台托架与绝热细部规格
    pub fn set_platform_spec(&mut self, node_id: NodeId, spec: &PlatformDetailSpec) {
        let key = format!("__plat.{node_id}");
        if let Ok(json) = serde_json::to_string(spec) {
            self.meta.extra_params.insert(key, json);
        }
        self.dirty = true;
    }

    /// 读取主构件三维偏心与轴向跳变定位覆写（未设置时返回全零默认）
    #[must_use]
    pub fn get_main_placement(&self, node_id: NodeId) -> MainPlacementOverride {
        self.meta
            .extra_params
            .get(&format!("__mc_place.{node_id}"))
            .and_then(|s| serde_json::from_str::<MainPlacementOverride>(s).ok())
            .unwrap_or_default()
    }

    /// 写入主构件三维偏心与轴向跳变定位覆写（全空时自动清理侧表键）
    pub fn set_main_placement(&mut self, node_id: NodeId, spec: &MainPlacementOverride) {
        let key = format!("__mc_place.{node_id}");
        if spec.is_empty() {
            self.meta.extra_params.remove(&key);
        } else if let Ok(json) = serde_json::to_string(spec) {
            self.meta.extra_params.insert(key, json);
        }
        self.dirty = true;
    }

    /// 读取梯子三维几何增强细部规格（卧式/跨变径/盘梯旋向等）
    #[must_use]
    pub fn get_ladder_spec(&self, node_id: NodeId) -> LadderDetailSpec {
        self.meta
            .extra_params
            .get(&format!("__ladder.{node_id}"))
            .and_then(|s| serde_json::from_str::<LadderDetailSpec>(s).ok())
            .unwrap_or_default()
    }

    /// 写入梯子三维几何增强细部规格（全空时自动清理侧表键）
    pub fn set_ladder_spec(&mut self, node_id: NodeId, spec: &LadderDetailSpec) {
        let key = format!("__ladder.{node_id}");
        if spec.is_empty() {
            self.meta.extra_params.remove(&key);
        } else if let Ok(json) = serde_json::to_string(spec) {
            self.meta.extra_params.insert(key, json);
        }
        self.dirty = true;
    }

    /// 读取附属件/内件/外盘管精细三维参数
    #[must_use]
    pub fn get_attachment_extra(&self, node_id: NodeId) -> AttachmentExtraSpec {
        self.meta
            .extra_params
            .get(&format!("__att_extra.{node_id}"))
            .and_then(|s| serde_json::from_str::<AttachmentExtraSpec>(s).ok())
            .unwrap_or_default()
    }

    /// 写入附属件/内件/外盘管精细三维参数（全空时自动清理侧表键）
    pub fn set_attachment_extra(&mut self, node_id: NodeId, spec: &AttachmentExtraSpec) {
        let key = format!("__att_extra.{node_id}");
        if spec.is_empty() {
            self.meta.extra_params.remove(&key);
        } else if let Ok(json) = serde_json::to_string(spec) {
            self.meta.extra_params.insert(key, json);
        }
        self.dirty = true;
    }

    /// 读取当前文档的企业数据配置（优先取文档内保存值，缺失字段回退默认企业配置）
    #[must_use]
    pub fn enterprise_profile(&self) -> EnterpriseProfile {
        let mut prof = self
            .meta
            .extra_params
            .get("__enterprise")
            .and_then(|s| serde_json::from_str::<EnterpriseProfile>(s).ok())
            .unwrap_or_default();
        if !self.meta.company_name.trim().is_empty() && prof.company_name.trim().is_empty() {
            prof.company_name = self.meta.company_name.clone();
        }
        prof
    }

    /// 将企业数据配置写入当前文档并同步 `company_name` / `design_code`
    pub fn set_enterprise_profile(&mut self, prof: &EnterpriseProfile) {
        if let Ok(json) = serde_json::to_string(prof) {
            self.meta
                .extra_params
                .insert("__enterprise".to_string(), json);
        }
        if !prof.company_name.trim().is_empty() {
            self.meta.company_name = prof.company_name.trim().to_string();
        }
        if !prof.default_design_code.trim().is_empty() && self.meta.design_code.trim().is_empty() {
            self.meta.design_code = prof.default_design_code.trim().to_string();
        }
        self.dirty = true;
    }

    /// 规划主构件改径后的全链联动更新（返回需同步更新的其他同径主构件与附属件列表）
    #[must_use]
    #[allow(clippy::type_complexity)]
    pub fn plan_diameter_cascade(
        &self,
        edited_main_id: NodeId,
        new_kind: &MainComponentKind,
    ) -> (
        Vec<(NodeId, String, String, MainComponentKind)>,
        Vec<(NodeId, String, String, AttachmentKind)>,
    ) {
        let mut main_updates = Vec::new();
        let mut att_updates = Vec::new();
        let Some(new_di) = new_kind.primary_inner_diameter_mm() else {
            return (main_updates, att_updates);
        };
        for ap in &self.assemblies {
            let Some(old_mc) = ap.main_chain.iter().find(|m| m.id == edited_main_id) else {
                continue;
            };
            let Some(old_di) = old_mc.kind.primary_inner_diameter_mm() else {
                return (main_updates, att_updates);
            };
            if (new_di - old_di).abs() <= 1e-3 {
                return (main_updates, att_updates);
            }
            for mc in &ap.main_chain {
                let mc_affected = if mc.id == edited_main_id {
                    true
                } else if let Some(linked_kind) = mc.kind.with_linked_diameter(old_di, new_di) {
                    main_updates.push((mc.id, mc.name.clone(), mc.material.clone(), linked_kind));
                    true
                } else {
                    false
                };
                if mc_affected {
                    for att in &mc.attachments {
                        if let Some(updated_att) =
                            att.kind.with_parent_diameter_change(old_di, new_di)
                        {
                            att_updates.push((
                                att.id,
                                att.name.clone(),
                                att.material.clone(),
                                updated_att,
                            ));
                        }
                    }
                }
            }
            break;
        }
        (main_updates, att_updates)
    }
}

/// 判断当前主构件是否为套入前一件裙座顶部搭接焊的下封头（切线位于裙座顶标高）
#[must_use]
pub fn is_skirt_nested_bottom_head(prev: Option<&MainComponent>, curr: &MainComponent) -> bool {
    let prev_is_overlap_skirt = matches!(
        prev.map(|m| &m.kind),
        Some(MainComponentKind::Skirt {
            overlap_bottom_head: true,
            ..
        })
    );
    let curr_is_bottom_head = matches!(
        curr.kind,
        MainComponentKind::EllipticalHead { flipped: true, .. }
            | MainComponentKind::SphericalDishedHead { flipped: true, .. }
    );
    prev_is_overlap_skirt && curr_is_bottom_head
}

#[cfg(test)]
mod hidden_count_tests {
    #[test]
    fn hidden_node_count_tracks_main_attachment_and_subparts() -> Result<(), &'static str> {
        let mut doc = crate::presets::preset_3e_128_kettle_exchanger();
        assert_eq!(doc.hidden_node_count(), 0);
        assert!(!doc.has_any_hidden());

        let first_main = doc
            .assemblies
            .get_mut(0)
            .and_then(|a| a.main_chain.get_mut(0))
            .ok_or("preset should have first main component")?;
        first_main.visual.visible = false;
        let first_main_id = first_main.id;
        assert_eq!(doc.hidden_node_count(), 1);
        assert!(doc.has_any_hidden());

        if let Some(att) = doc
            .assemblies
            .iter_mut()
            .flat_map(|a| a.main_chain.iter_mut())
            .flat_map(|m| m.attachments.iter_mut())
            .next()
        {
            att.visual.visible = false;
        }
        assert_eq!(doc.hidden_node_count(), 2);

        doc.set_subpart_visible(first_main_id, "法兰本体", false);
        assert_eq!(doc.hidden_node_count(), 3);

        doc.clear_all_hidden_subparts();
        assert_eq!(doc.hidden_node_count(), 2);
        Ok(())
    }

    #[test]
    fn main_extra_meta_roundtrip_and_empty_cleanup() -> Result<(), String> {
        let mut doc = crate::presets::preset_3e_128_kettle_exchanger();
        let node_id = doc
            .assemblies
            .first()
            .and_then(|a| a.main_chain.first())
            .map(|m| m.id)
            .ok_or_else(|| "preset should have first main component".to_string())?;

        // 写入扩展工艺元数据并验证 JSON 序列化往返一致性
        let meta = crate::MainPartExtraMeta {
            head_type: "EHB".to_string(),
            forming_method: "热冲压法".to_string(),
            thinning_pct: 10.0,
            shell_kind: "锻焊筒体".to_string(),
            cone_kind: "双折边".to_string(),
            cone_r1_mm: 80.0,
            cone_r2_mm: 120.0,
            cone_h1_mm: Some(40.0),
            cone_h2_mm: Some(45.0),
            cone_eccentric_azimuth_deg: Some(90.0),
            cone_flipped: Some(true),
            flange_type_label: "NB/T 47023 长颈对焊 (WN)".to_string(),
            flange_bcd_mm: 1180.0,
            flange_bolt_spec: "M30".to_string(),
            flange_standard: "NB/T 47023-2012".to_string(),
            flange_paired_with_gasket: Some(true),
            flange_gasket_thickness_mm: Some(4.5),
            flange_bolt_dia_mm: Some(30.0),
            flange_ring_thickness_mm: Some(58.0),
            flange_neck_height_h2_mm: Some(62.0),
            flange_straight_height_h1_mm: Some(14.0),
            flange_fillet_r_mm: Some(8.0),
            flange_facing_d_mm: Some(1120.0),
            flange_facing_f1_mm: Some(2.0),
            flange_facing_f2_mm: Some(6.0),
            flange_facing_f3_mm: Some(5.0),
            flange_stud_length_mm: Some(210.0),
            cyl_trim_start_len_mm: Some(45.0),
            cyl_trim_start_thk_mm: Some(12.0),
            cyl_trim_end_len_mm: Some(60.0),
            cyl_trim_end_thk_mm: Some(10.0),
            ..Default::default()
        };
        doc.set_main_extra_meta(node_id, &meta);
        assert!(
            doc.meta
                .extra_params
                .contains_key(&format!("__main_extra.{node_id}"))
        );

        let json = serde_json::to_string(&doc).map_err(|e| e.to_string())?;
        let restored: crate::PvDocument = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        assert_eq!(restored.get_main_extra_meta(node_id), meta);

        // 全空结构体写回后应清理侧表键，保持模型精简
        doc.set_main_extra_meta(node_id, &crate::MainPartExtraMeta::default());
        assert!(
            !doc.meta
                .extra_params
                .contains_key(&format!("__main_extra.{node_id}"))
        );
        assert!(doc.get_main_extra_meta(node_id).is_empty());
        Ok(())
    }

    /// E7 回归：锥壳直边高度 0 值（无直边）与「未设置」必须可区分——
    /// ① 新格式 `Some(0.0)` 经文档序列化往返不得丢失；
    /// ② v2.3 旧格式（数值型 cone_h1_mm）须兼容解析为 `Some`；
    /// ③ 缺省字段经 `#[serde(default)]` 解析为 `None`（沿用弹窗默认 25 mm）。
    #[test]
    fn cone_straight_flange_zero_survives_doc_roundtrip_and_legacy_json() -> Result<(), String> {
        let mut doc = crate::presets::preset_3e_128_kettle_exchanger();
        let node_id = doc
            .assemblies
            .first()
            .and_then(|a| a.main_chain.first())
            .map(|m| m.id)
            .ok_or_else(|| "preset should have first main component".to_string())?;

        let zero_edge = crate::MainPartExtraMeta {
            cone_kind: "正锥".to_string(),
            cone_h1_mm: Some(0.0),
            cone_h2_mm: Some(0.0),
            ..Default::default()
        };
        assert!(!zero_edge.is_empty(), "锥壳型式非空时侧表键不得被清理");
        doc.set_main_extra_meta(node_id, &zero_edge);
        let json = serde_json::to_string(&doc).map_err(|e| e.to_string())?;
        let restored: crate::PvDocument = serde_json::from_str(&json).map_err(|e| e.to_string())?;
        let meta = restored.get_main_extra_meta(node_id);
        assert_eq!(
            meta.cone_h1_mm,
            Some(0.0),
            "显式无直边 h1=0 经 .pvdoc 往返不得漂移为 None/默认值"
        );
        assert_eq!(meta.cone_h2_mm, Some(0.0));

        // v2.3 旧格式：cone_h1_mm/cone_h2_mm 为数值，不含其余新增字段
        let legacy_json = r#"{"head_type":"","forming_method":"","thinning_pct":0.0,"shell_kind":"","cone_kind":"双折边","cone_r1_mm":80.0,"cone_r2_mm":120.0,"cone_h1_mm":25.0,"cone_h2_mm":25.0,"flange_type_label":"","flange_bcd_mm":0.0,"flange_bolt_spec":"","flange_standard":""}"#.to_string();
        let legacy: crate::MainPartExtraMeta =
            serde_json::from_str(&legacy_json).map_err(|e| e.to_string())?;
        assert_eq!(
            legacy.cone_h1_mm,
            Some(25.0),
            "旧 .pvdoc 数值型折边字段须兼容解析为 Some"
        );
        assert_eq!(legacy.cone_h2_mm, Some(25.0));

        let unset: crate::MainPartExtraMeta =
            serde_json::from_str("{}").map_err(|e| e.to_string())?;
        assert_eq!(
            unset.cone_h1_mm, None,
            "缺省字段应解析为 None（沿用弹窗默认）"
        );
        assert_eq!(unset.cyl_trim_start_len_mm, None);
        assert_eq!(unset.cyl_trim_end_thk_mm, None);
        assert_eq!(unset.cone_eccentric_azimuth_deg, None);
        assert_eq!(unset.cone_flipped, None);
        assert_eq!(unset.flange_ring_thickness_mm, None);
        assert_eq!(unset.flange_stud_length_mm, None);
        assert_eq!(legacy.cyl_trim_start_len_mm, None);
        assert_eq!(legacy.cyl_trim_end_len_mm, None);
        assert_eq!(legacy.cone_eccentric_azimuth_deg, None);
        assert_eq!(legacy.cone_flipped, None);
        assert_eq!(legacy.flange_ring_thickness_mm, None);
        assert_eq!(legacy.flange_stud_length_mm, None);
        Ok(())
    }
    #[test]
    fn resolve_attachment_axial_handles_head_tangent_datum() {
        let doc = crate::presets::preset_y101_spray_tower();
        let ap = &doc.assemblies[0];
        // 找到筒体主构件，校验从封头切线算起的偏移换算与父构件起点不同
        if let Some(cyl) = ap
            .main_chain
            .iter()
            .find(|m| matches!(m.kind, crate::MainComponentKind::Cylinder { .. }))
        {
            let from_start =
                ap.resolve_attachment_axial_mm(cyl.id, 500.0, crate::AxialDatum::ComponentStart);
            let from_tl =
                ap.resolve_attachment_axial_mm(cyl.id, 500.0, crate::AxialDatum::HeadTangent);
            assert!((from_start - 500.0).abs() < 1e-6);
            assert!(
                from_tl < from_start,
                "紧接下封头的筒体以切线为基准时，相对筒体起点的局部偏移应减去直边高度: start={from_start}, tl={from_tl}"
            );
        }
    }

    #[test]
    fn test_delete_main_clears_all_ten_extra_prefixes_and_children() -> Result<(), String> {
        let mut doc = crate::presets::preset_y101_spray_tower();
        let (main_id, child_ids): (crate::NodeId, Vec<crate::NodeId>) = doc
            .assemblies
            .first()
            .and_then(|ap| {
                ap.main_chain
                    .iter()
                    .find(|m| !m.attachments.is_empty())
                    .map(|m| (m.id, m.attachments.iter().map(|a| a.id).collect()))
            })
            .ok_or_else(|| "preset_y101_spray_tower 应包含带附属件的主构件".to_string())?;

        assert!(!child_ids.is_empty(), "主构件至少应有一个子附件");
        for target_id in std::iter::once(main_id).chain(child_ids.iter().copied()) {
            for prefix in crate::PvDocument::NODE_EXTRA_PREFIXES {
                doc.meta
                    .extra_params
                    .insert(format!("{prefix}{target_id}"), "{}".to_string());
            }
        }
        // 写入一个无关文档级键，确保不会被误删
        doc.meta
            .extra_params
            .insert("__doc_keep".to_string(), "1".to_string());

        assert!(doc.delete_node(main_id), "delete_node 应返回 true");

        for target_id in std::iter::once(main_id).chain(child_ids.iter().copied()) {
            for prefix in crate::PvDocument::NODE_EXTRA_PREFIXES {
                let key = format!("{prefix}{target_id}");
                assert!(
                    !doc.meta.extra_params.contains_key(&key),
                    "删除主构件后侧表键 {key} 必须被清理"
                );
            }
        }
        assert_eq!(
            doc.meta.extra_params.get("__doc_keep").map(String::as_str),
            Some("1"),
            "非目标节点键不得被误删"
        );
        Ok(())
    }
}
