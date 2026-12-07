//! AP242-specific B-Rep construction for common attachment assemblies.

use super::attachments_ap242_standard::build_standard_attachment_bodies_ap242;
use super::nozzle::build_other_attachment_body;
use super::{ensure_solidcore_session, main_shell_geom_info, mat4_to_rigid_col_major_f64};
use glam::{Mat4, Vec3};
use pv_model::{Attachment, AttachmentExtraSpec, AttachmentKind, MainComponent};
use solidcore_ops::boolean::{BooleanOp, boolean};
use solidcore_ops::{Body, make_box, make_cylinder};
use std::f64::consts::PI;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentBrepDiagnostic {
    pub component_name: String,
    pub component_type: String,
    pub rejection_reason: String,
    pub downgrade_suggestion: String,
}

#[derive(Debug, Default)]
pub struct AttachmentBrepBuildResult {
    pub bodies: Vec<(String, Body)>,
    pub diagnostics: Vec<AttachmentBrepDiagnostic>,
}

impl AttachmentBrepDiagnostic {
    /// Render a human-readable warning for export logs.
    pub fn warning_text(&self) -> String {
        format!(
            "AP242 附件 {}（{}）未构造：{}；建议：{}",
            self.component_name,
            self.component_type,
            self.rejection_reason,
            self.downgrade_suggestion
        )
    }
}

/// Build AP242 bodies for one attachment, preserving separate saddle subparts.
pub fn build_attachment_bodies_ap242(
    mc: &MainComponent,
    att: &Attachment,
    warnings: &mut Vec<String>,
) -> Vec<(String, Body)> {
    let result = build_attachment_bodies_ap242_with_extra(mc, att, &AttachmentExtraSpec::default());
    warnings.extend(
        result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.warning_text()),
    );
    result.bodies
}

/// Build AP242 bodies and preserve structured diagnostics for unsupported or rejected parts.
pub fn build_attachment_bodies_ap242_with_extra(
    mc: &MainComponent,
    att: &Attachment,
    extra: &AttachmentExtraSpec,
) -> AttachmentBrepBuildResult {
    ensure_solidcore_session();
    let mut result = AttachmentBrepBuildResult::default();
    let mut construction_warnings = Vec::new();
    if let AttachmentKind::Saddle {
        axial_offset_mm,
        center_height_mm,
        width_mm,
        wrap_angle_deg,
        spec,
    } = &att.kind
    {
        result.bodies = build_saddle_bodies(
            mc,
            att,
            *axial_offset_mm,
            *center_height_mm,
            *width_mm,
            *wrap_angle_deg,
            &spec.saddle_type,
            spec.is_sliding,
            spec.angle_deg,
            &mut construction_warnings,
        );
    } else {
        match build_standard_attachment_bodies_ap242(mc, att, extra) {
            Ok(Some(bodies)) => result.bodies = bodies,
            Ok(None) => match build_other_attachment_body(mc, att, &mut construction_warnings) {
                Some(body) => result.bodies.push((att.name.clone(), body)),
                None => {
                    let reason = construction_warnings
                        .last()
                        .cloned()
                        .unwrap_or_else(|| unsupported_reason(att));
                    result.diagnostics.push(AttachmentBrepDiagnostic {
                        component_name: att.name.clone(),
                        component_type: att.kind.type_label().to_string(),
                        rejection_reason: reason,
                        downgrade_suggestion: downgrade_suggestion(att),
                    });
                }
            },
            Err(reason) => result.diagnostics.push(AttachmentBrepDiagnostic {
                component_name: att.name.clone(),
                component_type: att.kind.type_label().to_string(),
                rejection_reason: reason,
                downgrade_suggestion: downgrade_suggestion(att),
            }),
        }
    }

    for warning in construction_warnings {
        result.diagnostics.push(AttachmentBrepDiagnostic {
            component_name: att.name.clone(),
            component_type: att.kind.type_label().to_string(),
            rejection_reason: warning,
            downgrade_suggestion: downgrade_suggestion(att),
        });
    }
    if result.bodies.is_empty() && result.diagnostics.is_empty() {
        result.diagnostics.push(AttachmentBrepDiagnostic {
            component_name: att.name.clone(),
            component_type: att.kind.type_label().to_string(),
            rejection_reason: unsupported_reason(att),
            downgrade_suggestion: downgrade_suggestion(att),
        });
    }
    result
}

fn unsupported_reason(att: &Attachment) -> String {
    match &att.kind {
        AttachmentKind::Platform {
            is_horizontal_vessel: true,
            ..
        } => "卧式平台的异形踏板、支腿与护栏尚无解析 B-Rep 构造器".to_string(),
        AttachmentKind::Ladder {
            is_spiral: true, ..
        } => "螺旋盘梯需要连续扫掠 B-Rep 曲线，目前解析轨道未构造该路径".to_string(),
        AttachmentKind::CustomPart { shape, .. } => {
            format!(
                "自定义件的{}尚未实现 B-Rep 记录导入或回转构造",
                shape.label()
            )
        }
        _ => format!("{} 尚无可用的解析 B-Rep 构造器", att.kind.type_label()),
    }
}

fn downgrade_suggestion(att: &Attachment) -> String {
    match &att.kind {
        AttachmentKind::CustomPart { .. } => {
            "将自定义实体导入为可编辑 B-Rep 记录后重试 AP242，或使用 AP214 网格实体导出".to_string()
        }
        _ => "使用 AP214 网格实体导出并核对部件名称，或将附件简化为已支持的参数化实体后重试 AP242"
            .to_string(),
    }
}

fn build_saddle_bodies(
    mc: &MainComponent,
    att: &Attachment,
    axial_offset_mm: f64,
    requested_height_mm: f64,
    width_mm: f64,
    wrap_angle_deg: f64,
    saddle_type: &str,
    sliding_end: bool,
    angle_deg: f64,
    warnings: &mut Vec<String>,
) -> Vec<(String, Body)> {
    let (shell_ri, shell_t, _) = main_shell_geom_info(&mc.kind, axial_offset_mm);
    let shell_ro = shell_ri + shell_t;
    let dn = (shell_ri * 2.0).round().max(100.0) as u32;
    let wrap = if wrap_angle_deg >= 135.0 { 150 } else { 120 };
    let standard = pv_standards::StandardsCatalog::find_saddle(saddle_type, wrap, dn);
    let pad_t = standard.map_or(16.0, |row| row.repad_thickness.max(6.0));
    let pad_w = standard.map_or(width_mm.max(120.0), |row| row.repad_width.max(120.0));
    let base_t = standard.map_or(28.0, |row| row.base_thickness_s2.max(12.0));
    let base_w = standard.map_or(width_mm.max(160.0), |row| row.base_plate_len_b1.max(160.0));
    let span_y = standard.map_or(shell_ri * 1.72, |row| row.base_plate_width_b2.max(200.0));
    let web_t = standard.map_or(22.0, |row| row.web_thickness_s1.max(8.0));
    let rib_t = standard.map_or(18.0, |row| row.rib_thickness_s3.max(8.0));
    let h = (requested_height_mm + shell_t).max(shell_ro + 120.0);
    let web_h = (h - shell_ro - base_t).max(80.0);
    let wrap_rad = wrap_angle_deg.to_radians().clamp(PI / 2.0, PI * 5.0 / 6.0);
    let yaw = (angle_deg - 180.0).to_radians();
    let transform = mat4_to_rigid_col_major_f64(Mat4::from_rotation_z(yaw as f32));

    let pad = build_pad(shell_ro, pad_t, pad_w, axial_offset_mm, wrap_rad);
    let web = build_curved_web(
        shell_ro + pad_t,
        h,
        base_t,
        span_y * 0.92,
        web_t,
        axial_offset_mm,
    );
    let ribs = build_ribs(
        shell_ro + pad_t,
        h,
        base_t,
        span_y,
        web_h,
        rib_t,
        width_mm,
        axial_offset_mm,
    );
    let base = build_base_plate(
        h,
        base_t,
        base_w,
        span_y,
        axial_offset_mm,
        standard,
        sliding_end,
    );

    let mut out = Vec::new();
    for (name, result) in [("垫板", pad), ("腹板", web), ("筋板", ribs), ("底板", base)] {
        match result.and_then(|body| {
            body.transform(&transform).map_err(|e| e.to_string())?;
            Ok(body)
        }) {
            Ok(body) => out.push((format!("{}_{name}", att.name), body)),
            Err(reason) => warnings.push(format!(
                "AP242 鞍座 {} 的{name}构造失败：{reason}",
                att.name
            )),
        }
    }
    out
}

fn build_pad(ro: f64, thickness: f64, width: f64, z: f64, wrap: f64) -> Result<Body, String> {
    let outer = make_cylinder([0.0, 0.0, z - width * 0.5], ro + thickness, width)
        .map_err(|e| e.to_string())?;
    let inner = make_cylinder([0.0, 0.0, z - width], ro, width * 2.0).map_err(|e| e.to_string())?;
    let annulus = boolean(outer, inner, BooleanOp::Subtract)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "垫板环带为空".to_string())?;
    let half_y = (ro + thickness) * (wrap * 0.5).sin();
    let clip = make_box(
        [-(ro + thickness), -half_y, z - width],
        [ro + thickness, 2.0 * half_y, width * 2.0],
    )
    .map_err(|e| e.to_string())?;
    boolean(annulus, clip, BooleanOp::Intersect)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "垫板包角裁剪为空".to_string())
}

fn build_curved_web(
    shell_ro: f64,
    h: f64,
    base_t: f64,
    span_y: f64,
    web_t: f64,
    z: f64,
) -> Result<Body, String> {
    let base_x = -h + base_t;
    let block = make_box(
        [base_x, -span_y * 0.5, z - web_t * 0.5],
        [h - base_t, span_y, web_t],
    )
    .map_err(|e| e.to_string())?;
    let shell =
        make_cylinder([0.0, 0.0, z - web_t], shell_ro, web_t * 2.0).map_err(|e| e.to_string())?;
    boolean(block, shell, BooleanOp::Subtract)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "腹板壳体弧面裁剪后为空".to_string())
}

fn build_ribs(
    shell_ro: f64,
    h: f64,
    base_t: f64,
    span_y: f64,
    rib_h: f64,
    rib_t: f64,
    width_mm: f64,
    z: f64,
) -> Result<Body, String> {
    let count = if shell_ro >= 1200.0 { 6 } else { 4 };
    let rib_width = width_mm.clamp(100.0, span_y * 0.45);
    let mut ribs = None;
    for index in 0..count {
        let frac = (index as f64 + 0.5) / count as f64 - 0.5;
        let y = frac * span_y * 0.84;
        let rib = make_box(
            [-h + base_t, y - rib_t * 0.5, z - rib_width * 0.5],
            [rib_h * 0.92, rib_t, rib_width],
        )
        .map_err(|e| e.to_string())?;
        let cutter = make_cylinder([0.0, 0.0, z - rib_width], shell_ro, rib_width * 2.0)
            .map_err(|e| e.to_string())?;
        let curved = boolean(rib, cutter, BooleanOp::Subtract)
            .map_err(|e| e.to_string())?
            .ok_or_else(|| format!("第 {} 块筋板弧面裁剪后为空", index + 1))?;
        ribs = Some(if let Some(current) = ribs {
            boolean(current, curved, BooleanOp::Union)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "筋板合并结果为空".to_string())?
        } else {
            curved
        });
    }
    ribs.ok_or_else(|| "未生成筋板".to_string())
}

fn build_base_plate(
    h: f64,
    thickness: f64,
    width: f64,
    span_y: f64,
    z: f64,
    standard: Option<&pv_standards::SaddleStandardRecord>,
    sliding_end: bool,
) -> Result<Body, String> {
    let mut plate = make_box(
        [-h, -span_y * 0.5, z - width * 0.5],
        [thickness, span_y, width],
    )
    .map_err(|e| e.to_string())?;
    let hole_radius = standard.map_or(10.0, |row| row.bolt_hole_dia * 0.5);
    let spacing = standard.map_or(span_y * 0.72, |row| row.bolt_spacing_b);
    let slot = sliding_end.then(|| standard.map_or(30.0, |row| row.slot_length_l));
    let axial_offsets = if standard.is_some_and(|row| row.bolt_spec.starts_with("4-")) {
        vec![-width * 0.36, width * 0.36]
    } else {
        vec![0.0]
    };
    for y in [-spacing * 0.5, spacing * 0.5] {
        for axial_offset in &axial_offsets {
            let slot_center = z + axial_offset;
            let centers = slot.map_or_else(
                || vec![slot_center],
                |length| {
                    let half = ((length - 2.0 * hole_radius) * 0.5).max(0.0);
                    vec![slot_center - half, slot_center + half]
                },
            );
            for hole_z in centers {
                let cutter = make_cylinder([0.0, 0.0, 0.0], hole_radius, thickness + 2.0)
                    .map_err(|e| e.to_string())?;
                let rotation = Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2);
                let translation =
                    Mat4::from_translation(Vec3::new((-h - 1.0) as f32, y as f32, hole_z as f32));
                cutter
                    .transform(&mat4_to_rigid_col_major_f64(translation * rotation))
                    .map_err(|e| e.to_string())?;
                plate = boolean(plate, cutter, BooleanOp::Subtract)
                    .map_err(|e| e.to_string())?
                    .ok_or_else(|| "底板螺栓孔裁剪后为空".to_string())?;
            }
            if let Some(length) = slot {
                let segment = (length - 2.0 * hole_radius).max(0.0);
                if segment > 0.1 {
                    let cutter = make_box(
                        [-h - 1.0, y - hole_radius, slot_center - segment * 0.5],
                        [thickness + 2.0, 2.0 * hole_radius, segment],
                    )
                    .map_err(|e| e.to_string())?;
                    plate = boolean(plate, cutter, BooleanOp::Subtract)
                        .map_err(|e| e.to_string())?
                        .ok_or_else(|| "底板长圆孔裁剪后为空".to_string())?;
                }
            }
        }
    }
    Ok(plate)
}

#[cfg(test)]
mod tests {
    use super::build_attachment_bodies_ap242;
    use pv_model::{
        Attachment, AttachmentExtraSpec, AttachmentKind, MainComponent, MainComponentKind,
        MfgStatus, PartVisual, SaddleDetailSpec,
    };

    #[test]
    fn dn800_saddle_exports_four_ap242_subparts() {
        let parent = MainComponent {
            id: 1,
            name: "筒体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 800.0,
                thickness_mm: 12.0,
                length_mm: 4000.0,
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        };
        let attachment = Attachment {
            id: 2,
            name: "S1".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Saddle {
                axial_offset_mm: 1200.0,
                center_height_mm: 600.0,
                width_mm: 240.0,
                wrap_angle_deg: 120.0,
                spec: SaddleDetailSpec::default(),
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
        };
        let mut warnings = Vec::new();
        let bodies = build_attachment_bodies_ap242(&parent, &attachment, &mut warnings);
        assert_eq!(bodies.len(), 4, "{warnings:?}");
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(
            bodies
                .iter()
                .map(|(name, _)| name.as_str())
                .collect::<Vec<_>>(),
            ["S1_垫板", "S1_腹板", "S1_筋板", "S1_底板"]
        );
        assert!(bodies.iter().all(|(_, body)| body.to_record().is_ok()));
    }

    #[test]
    fn unsupported_platform_reports_structured_ap242_diagnostic() -> Result<(), String> {
        let parent = MainComponent {
            id: 1,
            name: "筒体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 2000.0,
                thickness_mm: 12.0,
                length_mm: 4000.0,
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
            attachments: Vec::new(),
        };
        let attachment = Attachment {
            id: 3,
            name: "卧式检修平台".to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Platform {
                elevation_mm: 1800.0,
                start_angle_deg: 0.0,
                sweep_angle_deg: 120.0,
                width_mm: 600.0,
                guardrail_height_mm: 1050.0,
                is_horizontal_vessel: true,
            },
            visual: PartVisual::default(),
            mfg: MfgStatus::default(),
        };

        let result = super::build_attachment_bodies_ap242_with_extra(
            &parent,
            &attachment,
            &AttachmentExtraSpec::default(),
        );

        assert!(result.bodies.is_empty());
        let Some(diagnostic) = result.diagnostics.first() else {
            return Err("未支持的平台应返回结构化诊断".to_string());
        };
        assert_eq!(diagnostic.component_name, "卧式检修平台");
        assert_eq!(diagnostic.component_type, "卧式平台");
        assert!(diagnostic.rejection_reason.contains("卧式平台"));
        assert!(!diagnostic.downgrade_suggestion.is_empty());
        Ok(())
    }
}
