//! 鞍座成组原子事务（第 4B 批新增）：对称成对新建与编辑态配对联动统一收口。
//!
//! - 成对新建：固定端 F + 滑动端 S 两台鞍座打包为 `BatchTransaction`
//!   （Copy-on-Write 原子事务，半途失败整体丢弃零副作用，撤销一次还原成对）；
//! - 编辑联动：编辑某台配对鞍座时，共享尺寸字段（轴线高 H / 底板长 b1 / 包角 α /
//!   系列型式 / 材质与垫板材质）同步写回同组配对鞍座，两台更新同样打包原子事务；
//!   位置（轴向定位 / 中心高实测值）与固定端 / 滑动端角色各自保留。

use super::*;
use pv_model::PvDocument;

/// 纯函数：根据父筒体长与首座鞍座轴向位置计算对侧对称位置（避免右端定位时反推回同侧）
#[must_use]
pub(crate) fn compute_symmetric_saddle_axial(parent_length_mm: f64, axial_offset_mm: f64) -> f64 {
    let len = if parent_length_mm > 100.0 {
        parent_length_mm
    } else {
        4000.0
    };
    let sym = (len - axial_offset_mm).clamp(0.0, len);
    if (sym - axial_offset_mm).abs() < 400.0 {
        if axial_offset_mm <= len * 0.5 {
            (axial_offset_mm + 400.0).min(len)
        } else {
            (axial_offset_mm - 400.0).max(0.0)
        }
    } else {
        sym
    }
}

/// 纯函数：根据鞍座弹窗参数生成提交命令；若勾选对称成对，在新建态同时生成配对固定端(F)/滑动端(S)鞍座
#[allow(clippy::too_many_arguments)]
pub(crate) fn build_saddle_submit_commands(
    parent_id: NodeId,
    parent_length_mm: f64,
    edit_id: Option<NodeId>,
    name: &str,
    material: &str,
    axial_offset_mm: f64,
    center_height_mm: f64,
    wrap_angle_deg: f64,
    width_mm: f64,
    spec: &SaddleDetailSpec,
    symmetric_pair: bool,
) -> (Option<EngineCommand>, Vec<EngineCommand>) {
    let kind = AttachmentKind::Saddle {
        axial_offset_mm,
        center_height_mm,
        wrap_angle_deg,
        width_mm,
        spec: spec.clone(),
    };
    if let Some(id) = edit_id {
        return (
            Some(EngineCommand::UpdateAttachment {
                node_id: id,
                name: name.to_string(),
                material: material.to_string(),
                kind,
            }),
            Vec::new(),
        );
    }
    if !symmetric_pair {
        return (
            Some(EngineCommand::AttachToMain {
                parent_main_id: parent_id,
                name: name.to_string(),
                material: material.to_string(),
                kind,
                visual: PartVisual::rgb(138, 184, 52),
            }),
            Vec::new(),
        );
    }
    let strip_suffix = name
        .trim()
        .trim_end_matches("-F")
        .trim_end_matches("-S")
        .trim_end_matches("(F)")
        .trim_end_matches("(S)")
        .trim();
    let group_id = spec.pair_group_id.clone().unwrap_or_else(|| {
        if strip_suffix.is_empty() {
            format!("PAIR-{parent_id}")
        } else {
            format!("PAIR-{parent_id}-{strip_suffix}")
        }
    });
    let mut first_spec = spec.clone();
    first_spec.pair_group_id = Some(group_id.clone());
    first_spec.pair_role = if first_spec.is_sliding {
        pv_model::SaddlePairRole::Sliding
    } else {
        pv_model::SaddlePairRole::Fixed
    };
    let first_kind = AttachmentKind::Saddle {
        axial_offset_mm,
        center_height_mm,
        wrap_angle_deg,
        width_mm,
        spec: first_spec,
    };
    let first_name = if spec.is_sliding {
        format!("{strip_suffix}-S")
    } else {
        format!("{strip_suffix}-F")
    };
    let mut mirror_spec = spec.clone();
    mirror_spec.is_sliding = !spec.is_sliding;
    mirror_spec.pair_group_id = Some(group_id);
    mirror_spec.pair_role = if mirror_spec.is_sliding {
        pv_model::SaddlePairRole::Sliding
    } else {
        pv_model::SaddlePairRole::Fixed
    };
    let second_name = if mirror_spec.is_sliding {
        format!("{strip_suffix}-S")
    } else {
        format!("{strip_suffix}-F")
    };
    let mirror_axial = compute_symmetric_saddle_axial(parent_length_mm, axial_offset_mm);
    let mirror_kind = AttachmentKind::Saddle {
        axial_offset_mm: mirror_axial,
        center_height_mm,
        wrap_angle_deg,
        width_mm,
        spec: mirror_spec,
    };
    // 成对挂载打包为原子事务：F/S 两台要么同时落库要么同时丢弃（COW 单次 rebuild）
    let tx = EngineCommand::BatchTransaction {
        label: format!("对称成对挂载鞍座 {first_name}+{second_name}"),
        commands: vec![
            EngineCommand::AttachToMain {
                parent_main_id: parent_id,
                name: first_name,
                material: material.to_string(),
                kind: first_kind,
                visual: PartVisual::rgb(138, 184, 52),
            },
            EngineCommand::AttachToMain {
                parent_main_id: parent_id,
                name: second_name,
                material: material.to_string(),
                kind: mirror_kind,
                visual: PartVisual::rgb(138, 184, 52),
            },
        ],
    };
    (Some(tx), Vec::new())
}

/// 编辑态配对联动：鞍座属某成对组（`pair_group_id` 非空）时，把共享尺寸字段
/// （轴线高 H / 底板长 b1 / 包角 α / 系列型式 / 材质与垫板材质）同步到同组配对鞍座，
/// 两台更新打包为一次 `BatchTransaction` 原子提交；轴向定位与固定端/滑动端角色各自保留。
/// 非配对鞍座（`pair_group_id = None`）返回 `None`，调用方走普通单件更新。
#[must_use]
pub(crate) fn build_pair_edit_transaction(
    doc: &PvDocument,
    edit_id: NodeId,
    name: &str,
    material: &str,
    kind: &AttachmentKind,
) -> Option<EngineCommand> {
    let AttachmentKind::Saddle {
        center_height_mm: h,
        wrap_angle_deg: alpha,
        width_mm: b1,
        spec,
        ..
    } = kind
    else {
        return None;
    };
    let group = spec.pair_group_id.as_deref()?;
    let partner = doc
        .assemblies
        .iter()
        .flat_map(|a| a.main_chain.iter())
        .flat_map(|m| m.attachments.iter())
        .find(|att| {
            att.id != edit_id
                && matches!(
                    &att.kind,
                    AttachmentKind::Saddle {
                        spec: s,
                        ..
                    } if s.pair_group_id.as_deref() == Some(group)
                )
        })?;
    let mut partner_kind = partner.kind.clone();
    if let AttachmentKind::Saddle {
        center_height_mm,
        wrap_angle_deg,
        width_mm,
        spec: ps,
        ..
    } = &mut partner_kind
    {
        // 共享字段同步；轴向定位与 is_sliding（F/S 角色）保留配对鞍座自身值
        *center_height_mm = *h;
        *wrap_angle_deg = *alpha;
        *width_mm = *b1;
        ps.saddle_type = spec.saddle_type.clone();
        ps.web_on_left = spec.web_on_left;
        ps.repad_material = spec.repad_material.clone();
    }
    Some(EngineCommand::BatchTransaction {
        label: format!("鞍座成组联动（{name} ↔ {}）", partner.name),
        commands: vec![
            EngineCommand::UpdateAttachment {
                node_id: edit_id,
                name: name.to_string(),
                material: material.to_string(),
                kind: kind.clone(),
            },
            EngineCommand::UpdateAttachment {
                node_id: partner.id,
                name: partner.name.clone(),
                material: material.to_string(),
                kind: partner_kind,
            },
        ],
    })
}

#[cfg(test)]
mod t2c_saddle_tests {
    use super::*;

    #[test]
    fn test_saddle_symmetric_pair_generates_fixed_and_sliding() -> Result<(), String> {
        let spec = SaddleDetailSpec {
            saddle_type: "BI".to_string(),
            is_sliding: false,
            ..Default::default()
        };

        let (first, extra) = build_saddle_submit_commands(
            100,
            5000.0,
            None,
            "BI 1600-F",
            "Q235B",
            800.0,
            1100.0,
            120.0,
            250.0,
            &spec,
            true,
        );
        assert!(extra.is_empty(), "成对命令应整体打包为原子事务，无散命令");
        let Some(EngineCommand::BatchTransaction { label, commands }) = &first else {
            return Err(format!(
                "对称成对挂载应返回 BatchTransaction 原子事务，实际 {first:?}"
            ));
        };
        assert_eq!(commands.len(), 2, "事务应包含 F/S 两台鞍座的挂载命令");
        assert!(label.contains("鞍座"));
        let is_valid_pair = matches!(
            (commands.first(), commands.get(1)),
            (
                Some(EngineCommand::AttachToMain { .. }),
                Some(EngineCommand::AttachToMain { .. })
            ),
        );
        assert!(is_valid_pair, "事务内不是对称 Saddle AttachToMain 命令对");
        if let (
            Some(EngineCommand::AttachToMain {
                name: n1,
                kind:
                    AttachmentKind::Saddle {
                        axial_offset_mm: ax1,
                        spec: s1,
                        ..
                    },
                ..
            }),
            Some(EngineCommand::AttachToMain {
                name: n2,
                kind:
                    AttachmentKind::Saddle {
                        axial_offset_mm: ax2,
                        spec: s2,
                        ..
                    },
                ..
            }),
        ) = (commands.first(), commands.get(1))
        {
            assert!(!s1.is_sliding, "首座应为固定端 (F)");
            assert!(s2.is_sliding, "对称鞍座应自动配为滑动端 (S)");
            assert!(
                s1.pair_group_id.is_some() && s1.pair_group_id == s2.pair_group_id,
                "对称成对鞍座必须赋予同一 pair_group_id 以便后续联动"
            );
            assert_eq!(s1.pair_role, pv_model::SaddlePairRole::Fixed);
            assert_eq!(s2.pair_role, pv_model::SaddlePairRole::Sliding);
            assert!(
                n1.ends_with("-F") && n2.ends_with("-S"),
                "命名须含 -F/-S：{n1} vs {n2}"
            );
            assert!((ax1 - 800.0).abs() < 1e-6);
            assert!(
                (*ax2 - 4200.0).abs() < 1e-6,
                "对称端距另一端切线应等于 A=800mm (即 L-A=4200mm)，实际 {ax2}"
            );
        }

        // 右半侧定位（L=5000, X=4200）时对称鞍座应落回左端 X=800
        let right_sym = compute_symmetric_saddle_axial(5000.0, 4200.0);
        assert!(
            (right_sym - 800.0).abs() < 1e-6,
            "右端定位 X=4200 时对侧鞍座应位于 800mm，实际 {right_sym}"
        );
        Ok(())
    }

    /// 编辑态配对联动：同组两台鞍座的共享字段（H/b1/α/型式/垫板材质）在事务内同步，
    /// 轴向定位与 F/S 角色各自保留；单台独立鞍座不产生联动事务
    #[test]
    fn test_pair_edit_transaction_syncs_shared_fields_atomically() -> Result<(), String> {
        let mut doc = pv_model::presets::preset_3e_128_kettle_exchanger();
        // 把预设换热器的两台鞍座编入同一成对组（F/S 角色显式标注）
        let saddle_ids: Vec<NodeId> = doc
            .assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .flat_map(|m| m.attachments.iter())
            .filter(|att| matches!(att.kind, AttachmentKind::Saddle { .. }))
            .map(|att| att.id)
            .collect();
        assert!(saddle_ids.len() >= 2, "预设换热器应至少有两台鞍座");
        for (i, id) in saddle_ids.iter().enumerate() {
            for mc in doc
                .assemblies
                .iter_mut()
                .flat_map(|a| a.main_chain.iter_mut())
            {
                for att in mc.attachments.iter_mut() {
                    if att.id == *id
                        && let AttachmentKind::Saddle {
                            axial_offset_mm,
                            spec,
                            ..
                        } = &mut att.kind
                    {
                        spec.pair_group_id = Some("P1".to_string());
                        spec.pair_role = if i == 0 {
                            pv_model::SaddlePairRole::Fixed
                        } else {
                            pv_model::SaddlePairRole::Sliding
                        };
                        let _ = axial_offset_mm;
                    }
                }
            }
        }
        let (edit_id, orig_ax, orig_sliding) = {
            let att = doc
                .assemblies
                .iter()
                .flat_map(|a| a.main_chain.iter())
                .flat_map(|m| m.attachments.iter())
                .find(|att| att.id == saddle_ids[0])
                .ok_or("首台鞍座应存在")?;
            let AttachmentKind::Saddle {
                axial_offset_mm,
                spec,
                ..
            } = &att.kind
            else {
                return Err("首台应为鞍座".to_string());
            };
            (att.id, *axial_offset_mm, spec.is_sliding)
        };
        let partner_orig_sliding = doc
            .assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .flat_map(|m| m.attachments.iter())
            .find(|att| att.id == saddle_ids[1])
            .and_then(|att| match &att.kind {
                AttachmentKind::Saddle { spec, .. } => Some(spec.is_sliding),
                _ => None,
            })
            .ok_or("第二台鞍座应存在")?;
        let kind = AttachmentKind::Saddle {
            axial_offset_mm: 900.0,
            center_height_mm: 1250.0,
            wrap_angle_deg: 150.0,
            width_mm: 320.0,
            spec: SaddleDetailSpec {
                saddle_type: "BII".to_string(),
                is_sliding: orig_sliding,
                repad_material: "Q345R".to_string(),
                pair_group_id: Some("P1".to_string()),
                ..Default::default()
            },
        };
        let tx = build_pair_edit_transaction(&doc, edit_id, "BI 1600-F", "Q235B", &kind)
            .ok_or("同组编辑应生成联动事务")?;
        let EngineCommand::BatchTransaction { commands, .. } = &tx else {
            return Err(format!("联动应打包为 BatchTransaction，实际 {tx:?}"));
        };
        assert_eq!(commands.len(), 2, "事务 = 自身更新 + 配对鞍座更新");
        // 第二条：配对鞍座的共享字段已同步、轴向与角色保留
        let Some(EngineCommand::UpdateAttachment {
            node_id: pid,
            kind:
                AttachmentKind::Saddle {
                    axial_offset_mm,
                    center_height_mm,
                    wrap_angle_deg,
                    width_mm,
                    spec: ps,
                    ..
                },
            ..
        }) = commands.get(1)
        else {
            return Err(format!(
                "第二条应为配对鞍座 UpdateAttachment，实际 {commands:?}"
            ));
        };
        assert_ne!(*pid, edit_id, "联动目标是另一台鞍座");
        assert_ne!(*axial_offset_mm, 900.0, "配对鞍座轴向定位应保留自身值");
        assert!((*center_height_mm - 1250.0).abs() < 1e-9, "轴线高 H 应同步");
        assert!((*wrap_angle_deg - 150.0).abs() < 1e-9, "包角 α 应同步");
        assert!((*width_mm - 320.0).abs() < 1e-9, "底板长 b1 应同步");
        assert_eq!(ps.saddle_type, "BII", "系列型式应同步");
        assert_eq!(ps.repad_material, "Q345R", "垫板材质应同步");
        assert_eq!(ps.is_sliding, partner_orig_sliding, "F/S 角色应保留");
        let _ = orig_ax;
        // 独立鞍座（无 pair_group_id）不产生联动事务
        let solo = SaddleDetailSpec {
            pair_group_id: None,
            ..Default::default()
        };
        let solo_kind = AttachmentKind::Saddle {
            axial_offset_mm: 0.0,
            center_height_mm: 1000.0,
            wrap_angle_deg: 120.0,
            width_mm: 250.0,
            spec: solo,
        };
        assert!(
            build_pair_edit_transaction(&doc, edit_id + 999, "独立鞍座", "Q235B", &solo_kind)
                .is_none(),
            "无成对组 ID 时不应生成联动事务"
        );
        Ok(())
    }
}
