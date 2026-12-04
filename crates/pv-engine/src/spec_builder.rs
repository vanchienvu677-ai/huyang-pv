//! 规格构建器（L4）：DesignSpec → BuildPlan → 经命令引擎执行。
//!
//! 设计要点（AI_MODELING_AND_SELF_IMPROVEMENT_DESIGN.md §4）：
//! - 编译期不可知 NodeId（dispatch 时由 `doc.alloc_id()` 分配），计划中用 `LocateCylinderShell`
//!   查询步骤在执行时解析主壳体圆筒；
//! - 全部模型写入仍走 `EngineCommand::dispatch`（不绕过 Undo 体系与 DRC）；
//! - 失败即停并 `close_tab` 丢弃本次构建的标签页（向导 arm 不 push_undo，不能靠 Undo 回退）；
//! - `UpdateProjectMeta` 采用读-改-写合并，保住向导已写入的 design_code 等字段。

use crate::{
    BatchNozzleSpec, EngineCommand, EquipmentWizardSpec, MainComponentKind, PartVisual, PvEngine,
    WizardEquipmentType, WizardTechSpec,
};
use pv_model::spec::{self, DesignSpec, EquipmentKind, SpecIssue};

/// 构建计划步骤
#[derive(Debug, Clone)]
pub enum BuildStep {
    /// 派发一条命令（装箱：EngineCommand 体积大，避免枚举尺寸膨胀）
    Dispatch(Box<EngineCommand>),
    /// 定位主壳体圆筒（换热器取最大内径，其余取首个圆筒）——后续 BatchAttachNozzles 使用
    LocateCylinderShell,
    /// 定位端部封头主构件（链序）——后续按规格对齐封头厚度
    LocateHeads,
    /// 读-改-写合并技术特性表（保住未被规格断言的字段）
    MergeMeta {
        /// 批量建模显式录入的技术特性；空值不覆盖文档现值
        tech_spec: WizardTechSpec,
    },
    /// 对齐第 N 个封头的厚度与材料（index 在执行时绑定已定位的封头清单）
    AlignHeadThickness {
        /// 规格侧封头序号
        /// 名义厚度（mm）
        thickness_mm: f64,
        /// 材料牌号
        material: String,
    },
    /// 对齐支座数量：向导默认写死 4 个耳座，DesignSpec 可指定其他数量，
    /// 新增此步骤在读-改-写附属件时按规格同步 count 与名称。
    AlignSupportCount {
        /// 规格要求的支座数量
        count: u32,
    },
}

/// 计划/执行错误
#[derive(Debug, Clone, PartialEq)]
pub enum BuildFailure {
    /// 静态校验不通过（计划期拒绝，不降级不猜）
    SpecRejected(Vec<SpecIssue>),
    /// 型式不受支持（球罐/料仓等）
    UnsupportedKind,
    /// 定位主壳体失败（无圆筒）
    LocateFailed { step: usize },
    /// 派发未产生预期效果（结构化失速检测：节点数未增长）
    DispatchStalled { step: usize, status: String },
}

/// 构建回执（结构化失败信号，不解析中文字符串）
#[derive(Debug, Clone)]
pub struct BuildReceipt {
    /// 步骤序号
    pub step: usize,
    /// 回执内容
    pub kind: ReceiptKind,
}

/// 回执分类
#[derive(Debug, Clone)]
pub enum ReceiptKind {
    /// 命令已派发（含引擎状态文案）
    Dispatched(String),
    /// 已定位主壳体圆筒
    Located,
    /// 技术特性表已合并
    MetaMerged,
}

/// 生成构建计划（纯函数）。先静态校验（含向导域），再按型式生成步骤序列。
pub fn plan_spec(spec: &DesignSpec) -> Result<Vec<BuildStep>, BuildFailure> {
    plan_spec_with_tech_spec(spec, &WizardTechSpec::default())
}

/// 批量建模入口：在 `DesignSpec` 之外显式带入技术特性表字段。
///
/// 模型层的 `DesignSpec` 当前只描述几何与设计条件；新增技术字段由批量调用方
/// 经本入口声明，未声明字段保持 `None`，不会用设计压力/温度冒充工作条件。
pub fn plan_spec_with_tech_spec(
    spec: &DesignSpec,
    tech_spec: &WizardTechSpec,
) -> Result<Vec<BuildStep>, BuildFailure> {
    let issues = spec::validate_spec(spec);
    if !issues.is_empty() {
        return Err(BuildFailure::SpecRejected(issues));
    }
    let mut steps = Vec::new();
    match spec.kind {
        EquipmentKind::VerticalVessel
        | EquipmentKind::HorizontalVessel
        | EquipmentKind::Tower
        | EquipmentKind::FixedHeatExchanger
        | EquipmentKind::UTubeHeatExchanger => {
            steps.push(BuildStep::Dispatch(Box::new(
                EngineCommand::GenerateFromWizard {
                    spec: EquipmentWizardSpec {
                        equipment_type: to_wizard_type(spec.kind),
                        equipment_tag: spec.identity.equipment_tag.clone(),
                        equipment_name: spec.identity.equipment_name.clone(),
                        material: spec.shell.material.value.clone(),
                        inner_diameter_mm: spec.shell.di_mm.value,
                        shell_length_mm: spec.shell.straight_length_mm.value,
                        shell_thickness_mm: spec.shell.thickness_mm.value,
                        design_pressure_mpa: spec.conditions.design_pressure_a_mpa.value,
                        design_temp_c: spec.conditions.design_temp_a_c.value,
                        include_supports: spec.supports.is_some(),
                        corr_allow_mm: spec.conditions.corr_allow_a_mm.value,
                        weld_joint_efficiency: spec.conditions.weld_joint_efficiency.value,
                        medium: spec.conditions.medium.clone(),
                        fluid_density_kg_m3: spec
                            .conditions
                            .fluid_density_kg_m3
                            .as_ref()
                            .map_or(1000.0, |d| d.value),
                        design_life_years: spec.conditions.design_life_years.unwrap_or(20),
                        design_pressure_b_mpa: spec
                            .conditions
                            .design_pressure_b_mpa
                            .as_ref()
                            .map_or(0.0, |p| p.value),
                        design_temp_b_c: spec
                            .conditions
                            .design_temp_b_c
                            .as_ref()
                            .map_or(0.0, |t| t.value),
                        corr_allow_b_mm: spec
                            .conditions
                            .corr_allow_b_mm
                            .as_ref()
                            .map_or(0.0, |c| c.value),
                        tech_spec: tech_spec.clone(),
                        ..EquipmentWizardSpec::default()
                    },
                },
            )));
        }
        EquipmentKind::AtmosphericStorageTank | EquipmentKind::SprayTower => {
            // 非向导型式：空文档 + 逐段顺接（不经向导 clamp）
            steps.push(BuildStep::Dispatch(Box::new(
                EngineCommand::NewEmptyDocument,
            )));
            steps.push(BuildStep::Dispatch(Box::new(
                EngineCommand::AppendMainComponent {
                    assembly_index: 0,
                    name: "筒体1".to_string(),
                    material: spec.shell.material.value.clone(),
                    kind: MainComponentKind::Cylinder {
                        inner_diameter_mm: spec.shell.di_mm.value,
                        thickness_mm: spec.shell.thickness_mm.value,
                        length_mm: spec.shell.straight_length_mm.value,
                    },
                    visual: PartVisual::rgb(112, 186, 232),
                },
            )));
        }
    }
    // 头部封头（非向导型式需要；向导自带封头不重复添加）
    if matches!(
        spec.kind,
        EquipmentKind::AtmosphericStorageTank | EquipmentKind::SprayTower
    ) {
        if let Some(head) = spec.heads.first() {
            let thk = head.thickness_mm.value;
            let mat = head.material.value.clone();
            let (name, kind) = match head.kind {
                spec::HeadKind::Elliptical => (
                    "上椭圆封头".to_string(),
                    MainComponentKind::EllipticalHead {
                        inner_diameter_mm: spec.shell.di_mm.value,
                        thickness_mm: thk,
                        blank_thickness_mm: thk + 1.5,
                        min_formed_thickness_mm: (thk - 1.0).max(thk * 0.85),
                        straight_flange_mm: 25.0,
                        flipped: false,
                        standard: "GB/T 25198-2014 EHA".to_string(),
                    },
                ),
                spec::HeadKind::SphericalDished => (
                    "上碟形封头".to_string(),
                    MainComponentKind::SphericalDishedHead {
                        head_kind: pv_model::SphericalHeadKind::Torispherical,
                        inner_diameter_mm: spec.shell.di_mm.value,
                        thickness_mm: thk,
                        crown_radius_mm: spec.shell.di_mm.value,
                        knuckle_radius_mm: (spec.shell.di_mm.value * 0.1).max(30.0),
                        straight_flange_mm: 25.0,
                        flipped: false,
                        standard: "GB/T 25198-2014".to_string(),
                    },
                ),
                spec::HeadKind::Flat => (
                    "上平盖".to_string(),
                    MainComponentKind::FlatCover {
                        outer_diameter_mm: spec.shell.di_mm.value + 2.0 * thk + 40.0,
                        thickness_mm: thk,
                    },
                ),
            };
            steps.push(BuildStep::Dispatch(Box::new(
                EngineCommand::AppendMainComponent {
                    assembly_index: 0,
                    name,
                    material: mat,
                    kind,
                    visual: PartVisual::rgb(74, 162, 218),
                },
            )));
        }
    }
    // 支座数量对齐：向导默认写死 4 个耳座，DesignSpec 指定了不同数量时同步改。
    // 修复 `supports.count` 被忽略导致 selfcheck diff（expected 2 / actual 4）。
    if let Some(sup) = &spec.supports
        && spec.kind.uses_wizard()
    {
        steps.push(BuildStep::AlignSupportCount { count: sup.count });
    }
    // 向导型式的封头厚度对齐：规格断言了 heads 时逐个 Update（向导默认取壳体等厚）
    if spec.kind.uses_wizard() && !spec.heads.is_empty() {
        steps.push(BuildStep::LocateHeads);
        for head in &spec.heads {
            steps.push(BuildStep::AlignHeadThickness {
                thickness_mm: head.thickness_mm.value,
                material: head.material.value.clone(),
            });
        }
    }
    // 管口：定位主壳体后批量挂接
    if !spec.nozzles.is_empty() {
        steps.push(BuildStep::LocateCylinderShell);
        let shell_len = spec.shell.straight_length_mm.value;
        let pn = spec.conditions.design_pressure_a_mpa.value.max(0.6);
        let nozzles: Vec<BatchNozzleSpec> = spec
            .nozzles
            .iter()
            .enumerate()
            .map(|(i, n)| BatchNozzleSpec {
                name: n.name.clone(),
                dn_mm: n.dn_mm.value,
                projection_mm: n.projection_mm.as_ref().map_or(150.0, |s| s.value),
                wall_thickness_mm: n.wall_thickness_mm.as_ref().map_or(4.0, |s| s.value),
                axial_offset_mm: n
                    .axial_offset_mm
                    .as_ref()
                    .map_or(shell_len * (0.25 + 0.5 * (i % 3) as f64 / 2.0), |s| s.value),
                angle_deg: n.angle_deg.as_ref().map_or(
                    match i % 4 {
                        0 => 0.0,
                        1 => 90.0,
                        2 => 180.0,
                        _ => 270.0,
                    },
                    |s| s.value,
                ),
                has_repad: n.has_repad,
                pn_mpa: n.pn_mpa.as_ref().map_or(pn, |s| s.value),
                is_manhole: n.is_manhole,
                material: n
                    .material
                    .as_ref()
                    .map_or_else(|| "20#".to_string(), |s| s.value.clone()),
                flange_spec: n.flange.clone().unwrap_or_default(),
            })
            .collect();
        steps.push(BuildStep::Dispatch(Box::new(
            EngineCommand::BatchAttachNozzles {
                parent_main_id: pv_model::NodeId::default(),
                nozzles,
            },
        )));
    }
    // 技术特性表合并（读-改-写）；非向导型式也在此写入批量技术特性
    steps.push(BuildStep::MergeMeta {
        tech_spec: tech_spec.clone(),
    });
    // 内衬
    if let Some(lining) = spec.lining.clone() {
        steps.push(BuildStep::Dispatch(Box::new(EngineCommand::UpdateLining {
            lining,
        })));
    }
    Ok(steps)
}

/// 执行计划。返回 (构建标签页索引, 回执)。失败时关闭本次创建的标签页。
pub fn run_plan(
    engine: &mut PvEngine,
    plan: &[BuildStep],
    spec: &DesignSpec,
) -> Result<(usize, Vec<BuildReceipt>), BuildFailure> {
    let mut receipts = Vec::new();
    let mut shell_id: Option<pv_model::NodeId> = None;
    let mut head_ids: Vec<pv_model::NodeId> = Vec::new();
    let mut head_counter: usize = 0;
    let mut created_tab: Option<usize> = None;

    let result = (|| -> Result<(), BuildFailure> {
        for (i, step) in plan.iter().enumerate() {
            match step {
                BuildStep::Dispatch(cmd) => {
                    let nodes_before = engine
                        .current()
                        .map(|t| t.doc.total_node_count())
                        .unwrap_or(0);
                    // BatchAttachNozzles 的 parent_main_id 由定位步骤填充
                    let cmd_owned: EngineCommand =
                        if let EngineCommand::BatchAttachNozzles { nozzles, .. } = cmd.as_ref() {
                            let Some(id) = shell_id else {
                                return Err(BuildFailure::LocateFailed { step: i });
                            };
                            EngineCommand::BatchAttachNozzles {
                                parent_main_id: id,
                                nozzles: nozzles.clone(),
                            }
                        } else {
                            cmd.as_ref().clone()
                        };
                    let creates_tab = matches!(
                        cmd_owned,
                        EngineCommand::NewEmptyDocument | EngineCommand::GenerateFromWizard { .. }
                    );
                    let tabs_snapshot = engine.tabs.len();
                    let _ = engine.try_dispatch(cmd_owned.clone());
                    if creates_tab {
                        if engine.tabs.len() != tabs_snapshot + 1 {
                            return Err(BuildFailure::DispatchStalled {
                                step: i,
                                status: engine.status_message.clone(),
                            });
                        }
                        created_tab = Some(engine.tabs.len() - 1);
                    } else if !creates_tab
                        && matches!(
                            cmd_owned,
                            EngineCommand::AppendMainComponent { .. }
                                | EngineCommand::BatchAttachNozzles { .. }
                        )
                        && engine
                            .current()
                            .map(|t| t.doc.total_node_count())
                            .unwrap_or(0)
                            <= nodes_before
                    {
                        return Err(BuildFailure::DispatchStalled {
                            step: i,
                            status: engine.status_message.clone(),
                        });
                    }
                    receipts.push(BuildReceipt {
                        step: i,
                        kind: ReceiptKind::Dispatched(engine.status_message.clone()),
                    });
                }
                BuildStep::LocateHeads => {
                    let Some(tab) = engine.current() else {
                        return Err(BuildFailure::LocateFailed { step: i });
                    };
                    head_ids = tab
                        .doc
                        .assemblies
                        .first()
                        .map(|ap| {
                            ap.main_chain
                                .iter()
                                .filter(|mc| {
                                    matches!(
                                        mc.kind,
                                        MainComponentKind::EllipticalHead { .. }
                                            | MainComponentKind::SphericalDishedHead { .. }
                                            | MainComponentKind::FlatCover { .. }
                                    )
                                })
                                .map(|mc| mc.id)
                                .collect::<Vec<_>>()
                        })
                        .unwrap_or_default();
                    head_counter = 0;
                    receipts.push(BuildReceipt {
                        step: i,
                        kind: ReceiptKind::Located,
                    });
                }
                BuildStep::AlignHeadThickness {
                    thickness_mm,
                    material,
                } => {
                    let Some(tab) = engine.current() else {
                        return Err(BuildFailure::DispatchStalled {
                            step: i,
                            status: "无激活文档".to_string(),
                        });
                    };
                    let Some(&node_id) = head_ids.get(head_counter) else {
                        return Err(BuildFailure::LocateFailed { step: i });
                    };
                    head_counter += 1;
                    let Some(mc) = tab.doc.find_main(node_id) else {
                        return Err(BuildFailure::LocateFailed { step: i });
                    };
                    let kind = retarget_head_thickness(&mc.kind, *thickness_mm);
                    let name = mc.name.clone();
                    let _ = engine.try_dispatch(EngineCommand::UpdateMainComponent {
                        node_id,
                        name,
                        material: material.clone(),
                        kind,
                    });
                    receipts.push(BuildReceipt {
                        step: i,
                        kind: ReceiptKind::Dispatched(engine.status_message.clone()),
                    });
                }
                BuildStep::AlignSupportCount { count } => {
                    // 先只读定位所有 SupportLug 附属件（收集 id + 构造更新参数），
                    // 避免持有 borrow 的同时调用 try_dispatch。
                    let updates: Vec<(pv_model::NodeId, String, pv_model::AttachmentKind)> = engine
                        .current()
                        .into_iter()
                        .flat_map(|tab| tab.doc.assemblies.iter())
                        .flat_map(|ap| ap.main_chain.iter())
                        .flat_map(|mc| mc.attachments.iter())
                        .filter_map(|att| match &att.kind {
                            pv_model::AttachmentKind::SupportLug {
                                axial_offset_mm,
                                count: old_count,
                                start_angle_deg,
                                slotted_hole,
                            } if old_count != count => Some((
                                att.id,
                                format!("耳座×{count}"),
                                pv_model::AttachmentKind::SupportLug {
                                    axial_offset_mm: *axial_offset_mm,
                                    count: *count,
                                    start_angle_deg: *start_angle_deg,
                                    slotted_hole: *slotted_hole,
                                },
                            )),
                            _ => None,
                        })
                        .collect();
                    for (node_id, name, kind) in updates {
                        let material = engine
                            .current()
                            .and_then(|t| t.doc.find_attachment(node_id))
                            .map(|a| a.material.clone())
                            .unwrap_or_else(|| "Q235B".to_string());
                        let _ = engine.try_dispatch(EngineCommand::UpdateAttachment {
                            node_id,
                            name,
                            material,
                            kind,
                        });
                    }
                    receipts.push(BuildReceipt {
                        step: i,
                        kind: ReceiptKind::Dispatched(engine.status_message.clone()),
                    });
                }
                BuildStep::LocateCylinderShell => {
                    let Some(tab) = engine.current() else {
                        return Err(BuildFailure::LocateFailed { step: i });
                    };
                    // 主壳体定位委托 pv_model::spec::primary_shell_id（与反提同一约定：换热器取内径最大、同径取最长）
                    let id = locate_shell_id(&tab.doc, spec.kind)
                        .ok_or(BuildFailure::LocateFailed { step: i })?;
                    shell_id = Some(id);
                    receipts.push(BuildReceipt {
                        step: i,
                        kind: ReceiptKind::Located,
                    });
                }
                BuildStep::MergeMeta { tech_spec } => {
                    let Some(tab) = engine.current() else {
                        return Err(BuildFailure::DispatchStalled {
                            step: i,
                            status: "无激活文档".to_string(),
                        });
                    };
                    let mut meta = tab.doc.meta.clone();
                    apply_meta_overrides(&mut meta, spec);
                    crate::wizard::apply_wizard_tech_spec(&mut meta, tech_spec);
                    let _ = engine.try_dispatch(EngineCommand::UpdateProjectMeta { meta });
                    receipts.push(BuildReceipt {
                        step: i,
                        kind: ReceiptKind::MetaMerged,
                    });
                }
            }
        }
        Ok(())
    })();

    match result {
        Ok(()) => Ok((created_tab.unwrap_or(engine.active_tab), receipts)),
        Err(e) => {
            if let Some(idx) = created_tab
                && idx < engine.tabs.len()
            {
                engine.close_tab(idx);
            }
            Err(e)
        }
    }
}

/// 定位主壳体圆筒（与 extract_spec 共用 `spec::primary_shell_id` 单一真源）
fn locate_shell_id(doc: &pv_model::PvDocument, kind: EquipmentKind) -> Option<pv_model::NodeId> {
    spec::primary_shell_id(doc, kind)
}

/// 读-改-写合并：只覆盖规格断言的字段（design_code/company 未断言时保留现值）
fn apply_meta_overrides(meta: &mut pv_model::ProjectMeta, spec: &DesignSpec) {
    meta.equipment_tag = spec.identity.equipment_tag.clone();
    meta.equipment_name = spec.identity.equipment_name.clone();
    meta.client = spec.identity.client.clone();
    if let Some(c) = &spec.identity.company_name {
        meta.company_name = c.clone();
    }
    if let Some(code) = &spec.identity.design_code {
        meta.design_code = code.clone();
    }
    meta.design_pressure_a_mpa = spec.conditions.design_pressure_a_mpa.value;
    if let Some(p) = &spec.conditions.design_pressure_b_mpa {
        meta.design_pressure_b_mpa = p.value;
    }
    meta.design_temp_a_c = spec.conditions.design_temp_a_c.value;
    if let Some(t) = &spec.conditions.design_temp_b_c {
        meta.design_temp_b_c = t.value;
    }
    meta.corr_allow_a_mm = spec.conditions.corr_allow_a_mm.value;
    if let Some(c) = &spec.conditions.corr_allow_b_mm {
        meta.corr_allow_b_mm = c.value;
    }
    meta.medium = spec.conditions.medium.clone();
    if let Some(d) = &spec.conditions.fluid_density_kg_m3 {
        meta.fluid_density_kg_m3 = d.value;
    }
    meta.weld_joint_efficiency = spec.conditions.weld_joint_efficiency.value;
    if let Some(y) = spec.conditions.design_life_years {
        meta.design_life_years = y;
    }
}

/// 克隆封头主构件 kind 并替换名义厚度（其余字段保持引擎生成值）
fn retarget_head_thickness(kind: &MainComponentKind, thk: f64) -> MainComponentKind {
    match kind {
        MainComponentKind::EllipticalHead {
            inner_diameter_mm,
            thickness_mm: _,
            blank_thickness_mm,
            min_formed_thickness_mm,
            straight_flange_mm,
            flipped,
            standard,
        } => MainComponentKind::EllipticalHead {
            inner_diameter_mm: *inner_diameter_mm,
            thickness_mm: thk,
            blank_thickness_mm: *blank_thickness_mm,
            min_formed_thickness_mm: *min_formed_thickness_mm,
            straight_flange_mm: *straight_flange_mm,
            flipped: *flipped,
            standard: standard.clone(),
        },
        MainComponentKind::SphericalDishedHead {
            head_kind,
            inner_diameter_mm,
            thickness_mm: _,
            crown_radius_mm,
            knuckle_radius_mm,
            straight_flange_mm,
            flipped,
            standard,
        } => MainComponentKind::SphericalDishedHead {
            head_kind: *head_kind,
            inner_diameter_mm: *inner_diameter_mm,
            thickness_mm: thk,
            crown_radius_mm: *crown_radius_mm,
            knuckle_radius_mm: *knuckle_radius_mm,
            straight_flange_mm: *straight_flange_mm,
            flipped: *flipped,
            standard: standard.clone(),
        },
        MainComponentKind::FlatCover {
            outer_diameter_mm, ..
        } => MainComponentKind::FlatCover {
            outer_diameter_mm: *outer_diameter_mm,
            thickness_mm: thk,
        },
        other => other.clone(),
    }
}

fn to_wizard_type(kind: EquipmentKind) -> WizardEquipmentType {
    match kind {
        EquipmentKind::VerticalVessel => WizardEquipmentType::VerticalVessel,
        EquipmentKind::HorizontalVessel => WizardEquipmentType::HorizontalVessel,
        EquipmentKind::Tower => WizardEquipmentType::Tower,
        EquipmentKind::FixedHeatExchanger => WizardEquipmentType::FixedHeatExchanger,
        EquipmentKind::UTubeHeatExchanger => WizardEquipmentType::UTubeHeatExchanger,
        EquipmentKind::AtmosphericStorageTank | EquipmentKind::SprayTower => {
            WizardEquipmentType::VerticalVessel
        }
    }
}

#[cfg(test)]
mod tech_spec_tests {
    use super::*;
    use pv_model::{TechSpecMediumGroup, TechSpecMediumPhase};

    fn batch_spec(kind: EquipmentKind) -> DesignSpec {
        let mut spec = DesignSpec {
            kind,
            ..DesignSpec::default()
        };
        spec.identity.equipment_tag = "T-601".to_string();
        spec.identity.equipment_name = "批量建模技术特性".to_string();
        spec.shell.di_mm = spec::Sourced::user(1600.0);
        spec.shell.straight_length_mm = spec::Sourced::user(4000.0);
        spec.shell.thickness_mm = spec::Sourced::user(14.0);
        spec.shell.material = spec::Sourced::user("Q345R".to_string());
        spec.conditions.design_pressure_a_mpa = spec::Sourced::user(1.0);
        spec.conditions.design_temp_a_c = spec::Sourced::user(120.0);
        spec.conditions.corr_allow_a_mm = spec::Sourced::user(2.0);
        spec.conditions.weld_joint_efficiency = spec::Sourced::user(0.85);
        spec.sync_open_questions();
        spec
    }

    #[test]
    fn batch_plan_writes_tech_spec_for_wizard_and_non_wizard_kinds() -> Result<(), String> {
        let tech_spec = WizardTechSpec {
            working_pressure_mpa: Some(0.7),
            working_temp_c: Some(105.0),
            medium_phase: Some(TechSpecMediumPhase::LiquidBelowBoilingPoint),
            tsg21_medium_group: Some(TechSpecMediumGroup::Group1ToxicOrExplosive),
            leak_test: Some("盛水试漏 48h".to_string()),
            insulation_material: Some("硅酸铝".to_string()),
            design_life_note: Some("不含衬里".to_string()),
            supervision_note: Some("按压力容器设计制造但不属于压力容器".to_string()),
            filler_info: Some("金属丝网填料".to_string()),
        };
        for kind in [
            EquipmentKind::VerticalVessel,
            EquipmentKind::FixedHeatExchanger,
            EquipmentKind::AtmosphericStorageTank,
            EquipmentKind::SprayTower,
        ] {
            let spec = batch_spec(kind);
            let plan = plan_spec_with_tech_spec(&spec, &tech_spec)
                .map_err(|e| format!("{kind:?} 计划失败: {e:?}"))?;
            let mut engine = PvEngine::new();
            let (tab_idx, _) = run_plan(&mut engine, &plan, &spec)
                .map_err(|e| format!("{kind:?} 构建失败: {e:?}"))?;
            let meta = &engine.tabs[tab_idx].doc.meta;
            assert_eq!(meta.working_pressure_mpa(), Some(0.7));
            assert_eq!(meta.working_temp_c(), Some(105.0));
            assert_eq!(
                meta.medium_phase(),
                Some(TechSpecMediumPhase::LiquidBelowBoilingPoint)
            );
            assert_eq!(
                meta.tsg21_medium_group(),
                Some(TechSpecMediumGroup::Group1ToxicOrExplosive)
            );
            assert_eq!(meta.leak_test(), Some("盛水试漏 48h"));
            assert_eq!(meta.insulation_material(), Some("硅酸铝"));
            assert_eq!(meta.design_life_note(), Some("不含衬里"));
            assert_eq!(
                meta.supervision_note(),
                Some("按压力容器设计制造但不属于压力容器")
            );
            assert_eq!(meta.filler_info(), Some("金属丝网填料"));
        }
        Ok(())
    }

    #[test]
    fn default_batch_plan_does_not_invent_tech_spec_values() -> Result<(), String> {
        let spec = batch_spec(EquipmentKind::AtmosphericStorageTank);
        let plan = plan_spec(&spec).map_err(|e| format!("计划失败: {e:?}"))?;
        let mut engine = PvEngine::new();
        let (tab_idx, _) =
            run_plan(&mut engine, &plan, &spec).map_err(|e| format!("构建失败: {e:?}"))?;
        let meta = &engine.tabs[tab_idx].doc.meta;
        assert_eq!(meta.working_pressure_mpa(), None);
        assert_eq!(meta.working_temp_c(), None);
        assert_eq!(meta.medium_phase(), None);
        assert_eq!(meta.tsg21_medium_group(), None);
        assert_eq!(meta.leak_test(), None);
        assert_eq!(meta.insulation_material(), None);
        assert_eq!(meta.design_life_note(), None);
        assert_eq!(meta.supervision_note(), None);
        assert_eq!(meta.filler_info(), None);
        Ok(())
    }

    /// 回归：DesignSpec 的 supports.count 必须落地，向导默认写死 4 不能覆盖规格。
    #[test]
    fn support_count_from_spec_overrides_wizard_default() -> Result<(), String> {
        let mut spec = batch_spec(EquipmentKind::VerticalVessel);
        spec.supports = Some(spec::SupportsSpec {
            kind: spec::SupportKind::SupportLug,
            count: 2,
            material: spec::Sourced::user("Q235B".to_string()),
        });

        let plan = plan_spec(&spec).map_err(|e| format!("计划失败: {e:?}"))?;
        let mut engine = PvEngine::new();
        let (tab_idx, _) =
            run_plan(&mut engine, &plan, &spec).map_err(|e| format!("构建失败: {e:?}"))?;
        let doc = &engine.tabs[tab_idx].doc;
        let actual: u32 = doc
            .assemblies
            .iter()
            .flat_map(|ap| ap.main_chain.iter())
            .flat_map(|mc| mc.attachments.iter())
            .filter_map(|att| match &att.kind {
                pv_model::AttachmentKind::SupportLug { count, .. } => Some(*count),
                _ => None,
            })
            .sum();
        assert_eq!(
            actual, 2,
            "规格指定 2 个耳座，向导默认 4 应被覆盖，实际 {actual}"
        );
        Ok(())
    }

    /// 回归：replace_active 原位替换当前标签页，标签页数不增、tab_uid 保留
    #[test]
    fn replace_active_reuses_current_tab() -> Result<(), String> {
        use crate::selfcheck::{BuildTarget, build_from_spec_into};

        let spec = batch_spec(EquipmentKind::VerticalVessel);
        let mut engine = PvEngine::new();
        // 先新建一页作为"当前激活页"
        let (_idx, _) = run_plan(
            &mut engine,
            &plan_spec(&spec).map_err(|e| format!("{e:?}"))?,
            &spec,
        )
        .map_err(|e| format!("首次构建失败: {e:?}"))?;
        let tabs_before = engine.tabs.len();
        let uid_before = engine.tabs[engine.active_tab].tab_uid;

        build_from_spec_into(&mut engine, &spec, BuildTarget::ReplaceActive)
            .map_err(|e| format!("原位替换失败: {e:?}"))?;

        assert_eq!(engine.tabs.len(), tabs_before, "原位替换不应新增标签页");
        assert_eq!(
            engine.tabs[engine.active_tab].tab_uid, uid_before,
            "原位替换必须保留原 tab_uid（UI 视口缓存以 uid 为键）"
        );
        Ok(())
    }
}
