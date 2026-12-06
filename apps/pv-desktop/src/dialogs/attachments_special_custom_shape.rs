//! 自定义部件几何形态重建（自 attachments_special.rs 迁出，签名与语义零变更）

/// 从自定义部件弹窗字段重建几何形态（提交路径共用，供字段级往返回归测试）。
/// 与「反建」（`ActiveDialog::from_attachment`）构成 CustomPart 更新链路的两端。
#[allow(clippy::too_many_arguments)]
pub(crate) fn custom_part_shape_from_dialog_fields(
    shape_mode: usize,
    length_mm: f64,
    width_mm: f64,
    height_mm: f64,
    od_mm: f64,
    id_mm: f64,
    profile_text: &str,
    mesh_path: &str,
    mesh_scale: f64,
    imported_brep: Option<&pv_model::CustomPartShape>,
    add_cylindrical_cut: bool,
    cut_origin_mm: [f64; 3],
    cut_radius_mm: f64,
    cut_height_mm: f64,
) -> pv_model::CustomPartShape {
    let mut shape = match shape_mode {
        0 => pv_model::CustomPartShape::Box {
            length_mm,
            width_mm,
            height_mm,
        },
        1 => pv_model::CustomPartShape::Cylinder {
            od_mm,
            id_mm,
            length_mm,
        },
        2 => pv_model::CustomPartShape::RevolvedProfile {
            profile_rz_mm: pv_model::CustomPartShape::parse_revolved_profile_text(profile_text),
        },
        _ => match imported_brep {
            Some(existing)
                if matches!(
                    existing,
                    pv_model::CustomPartShape::ImportedBrep { source_file, .. }
                    if mesh_path.trim() == source_file.trim()
                ) =>
            {
                existing.clone()
            }
            _ => pv_model::CustomPartShape::ExternalMesh {
                mesh_path: mesh_path.trim().to_string(),
                scale: mesh_scale,
            },
        },
    };
    if let pv_model::CustomPartShape::ImportedBrep { scale, .. } = &mut shape {
        *scale = mesh_scale;
    }
    if add_cylindrical_cut {
        if let pv_model::CustomPartShape::ImportedBrep { features, .. } = &mut shape {
            features.push(pv_model::CustomPartFeature::CylindricalCut {
                origin_mm: cut_origin_mm,
                radius_mm: cut_radius_mm,
                height_mm: cut_height_mm,
            });
        }
    }
    shape
}
