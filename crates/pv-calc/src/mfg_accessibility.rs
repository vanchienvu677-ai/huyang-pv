//! 3D 制造可达性与规范间距体检引擎（出图前一键体检）
//!
//! 基于 `PvDocument` 装配主链与附件参数化三维坐标，执行四大类制造与检修可达性体检：
//! 1. **环/纵焊缝与开孔/补强圈最小净距检查**（GB/T 150.4 / TSG 21）；
//! 2. **法兰螺柱扳手操作空间体检**（法兰背面轴向净空、相邻接管法兰径向净距、加强圈/平台避让）；
//! 3. **人孔旋转开盖包络干涉体检**（人孔/快开手孔旋转扫掠包络与接管、梯子、平台立柱、支座碰撞检测）；
//! 4. **吊耳起吊钢丝绳包角与底口避让体检**（吊索倾角限值、钢丝绳射线与上部接管/护笼/平台干涉、
//!    吊点相对整机重心稳定性与底口翻转避让）。

use crate::lifting_lug::MAX_SLING_ANGLE_DEG;
use crate::nozzle_drc::{
    HEAVY_HEX_NUT_AF_FACTOR, nozzle_clearance_demand, resolve_nozzle_flange,
    weld_avoidance_clearance_mm,
};
use crate::seam_layout::{
    ShellCourseSeamInput, arc_length_mm, minimal_angle_gap_deg, recommend_longitudinal_seam_layout,
};
use pv_model::{
    AttachmentKind, LiftingLugKind, MainComponentKind, NodeId, Orientation, PvDocument,
};
use std::collections::HashMap;

/// 吊索与上部构件最小安全避让净距（mm）
pub(super) const MIN_SLING_CLEARANCE_MM: f64 = 50.0;
/// 吊索建议倾角预警阈值（度；超 45° 预警，超 60° 报错）
pub(super) const WARN_SLING_ANGLE_DEG: f64 = 45.0;
/// 人孔开盖回转扫掠包络最小操作安全净距（mm）
pub(super) const MIN_MANHOLE_SWING_CLEARANCE_MM: f64 = 50.0;
/// 尾耳翻转起吊时底口最小避让净距（mm）
pub(super) const MIN_TAIL_LUG_BOTTOM_NOZZLE_CLEARANCE_MM: f64 = 100.0;

#[path = "mfg_accessibility_types.rs"]
mod types;
pub use types::*;

/// 内部三维点（装配局部坐标系：Z 为设备主轴，X 为 0° 方位径向，Y 为 90° 方位径向）
#[derive(Debug, Clone, Copy)]
pub(super) struct Pt3 {
    x: f64,
    y: f64,
    z: f64,
}

impl Pt3 {
    fn from_cyl(r: f64, angle_deg: f64, z: f64) -> Self {
        let rad = angle_deg.to_radians();
        Self {
            x: r * rad.cos(),
            y: r * rad.sin(),
            z,
        }
    }

    fn dist(self, other: Self) -> f64 {
        let dx = self.x - other.x;
        let dy = self.y - other.y;
        let dz = self.z - other.z;
        (dx * dx + dy * dy + dz * dz).sqrt()
    }
}

/// 点 P 到线段 AB 的最短欧氏距离（mm）
pub(super) fn point_to_segment_distance(p: Pt3, a: Pt3, b: Pt3) -> f64 {
    let abx = b.x - a.x;
    let aby = b.y - a.y;
    let abz = b.z - a.z;
    let len2 = abx * abx + aby * aby + abz * abz;
    if len2 <= 1e-9 {
        return p.dist(a);
    }
    let t = (((p.x - a.x) * abx + (p.y - a.y) * aby + (p.z - a.z) * abz) / len2).clamp(0.0, 1.0);
    let proj = Pt3 {
        x: a.x + abx * t,
        y: a.y + aby * t,
        z: a.z + abz * t,
    };
    p.dist(proj)
}

/// 提取的带法兰/开孔接管三维几何快照
pub(super) struct NozzleGeom {
    node_id: NodeId,
    parent_id: NodeId,
    name: String,
    wall_thk_mm: f64,
    pipe_od_mm: f64,
    has_repad: bool,
    repad_od_mm: f64,
    is_manhole_or_quick: bool,
    z_global: f64,
    axial_in_parent: f64,
    angle_deg: f64,
    projection_mm: f64,
    shell_r_out: f64,
    shell_r_mid: f64,
    shell_thk_mm: f64,
    parent_len_mm: f64,
    parent_is_shell_course: bool,
    flange_od_mm: f64,
    flange_thk_mm: f64,
    bolt_dia_mm: u32,
    radial_wrench_req_mm: f64,
    axial_clearance_avail_mm: f64,
    axial_clearance_req_mm: f64,
    governing_constraint: &'static str,
    recommended_proj_mm: f64,
    face_pt: Pt3,
    is_end_head_nozzle: bool,
}

pub(super) struct RingObstacle {
    node_id: NodeId,
    name: String,
    z_global: f64,
    outer_r: f64,
    thickness_mm: f64,
}

pub(super) struct PlatformObstacle {
    node_id: NodeId,
    name: String,
    z_global: f64,
    start_deg: f64,
    sweep_deg: f64,
    inner_r: f64,
    outer_r: f64,
    guardrail_h: f64,
}

pub(super) struct LadderObstacle {
    node_id: NodeId,
    name: String,
    z_min: f64,
    z_max: f64,
    angle_deg: f64,
    half_width_mm: f64,
    outer_r: f64,
    has_cage: bool,
}

pub(super) struct SupportObstacle {
    node_id: NodeId,
    name: String,
    z_min: f64,
    z_max: f64,
    angle_deg: f64,
    half_angle_deg: f64,
    outer_r: f64,
}

pub(super) struct LugEntry {
    node_id: NodeId,
    name: String,
    lug_kind: LiftingLugKind,
    count: u32,
    z_global: f64,
    start_angle_deg: f64,
    lug_r: f64,
    sling_angle_deg: f64,
}

/// 构造阶段的主构件几何上下文（避免辅助函数参数超限）
struct ParentCourseGeom {
    parent_id: NodeId,
    z_start: f64,
    seg_len: f64,
    r_out: f64,
    r_mid: f64,
    shell_thk: f64,
    is_course: bool,
    is_head: bool,
}

/// 单个装配点的参数化几何汇聚上下文
pub(super) struct AssemblyContext {
    orientation: Orientation,
    total_len_mm: f64,
    cg_z_mm: f64,
    max_shell_r_out: f64,
    course_seams: HashMap<NodeId, f64>,
    nozzles: Vec<NozzleGeom>,
    rings: Vec<RingObstacle>,
    platforms: Vec<PlatformObstacle>,
    ladders: Vec<LadderObstacle>,
    supports: Vec<SupportObstacle>,
    lugs: Vec<LugEntry>,
}

/// 3D 制造可达性与规范间距体检引擎
pub struct MfgAccessibilityEngine;

impl MfgAccessibilityEngine {
    /// 对整份 `PvDocument` 执行四项 3D 制造可达性与规范间距体检（纵焊缝角自动消费推荐排版）
    #[must_use]
    pub fn inspect_document(doc: &PvDocument) -> MfgAccessibilityReport {
        Self::inspect_document_with_seam_angles(doc, &HashMap::new())
    }

    /// 执行体检并允许显式覆盖各筒节 A 类纵焊缝方位角（键为筒节 `NodeId`，值为度数）
    #[must_use]
    pub fn inspect_document_with_seam_angles(
        doc: &PvDocument,
        seam_overrides_deg: &HashMap<NodeId, f64>,
    ) -> MfgAccessibilityReport {
        let mut report = MfgAccessibilityReport {
            equipment_tag: doc.meta.equipment_tag.clone(),
            ..MfgAccessibilityReport::default()
        };

        for ap in &doc.assemblies {
            let ctx = Self::build_assembly_context(ap, seam_overrides_deg);
            report.checked_openings += ctx
                .nozzles
                .iter()
                .filter(|n| n.parent_is_shell_course)
                .count();
            report.checked_flanges += ctx.nozzles.len();
            report.checked_manholes += ctx.nozzles.iter().filter(|n| n.is_manhole_or_quick).count();
            report.checked_lifting_lugs += ctx.lugs.len();

            Self::check_weld_clearances(&ctx, &mut report.findings);
            Self::check_wrench_clearances(&ctx, &mut report.findings);
            Self::check_manhole_swing_envelopes(&ctx, &mut report.findings);
            Self::check_lifting_slings(&ctx, &mut report.findings);
        }

        report.error_count = report
            .findings
            .iter()
            .filter(|f| f.severity == AccessibilitySeverity::Error)
            .count();
        report.warning_count = report
            .findings
            .iter()
            .filter(|f| f.severity == AccessibilitySeverity::Warning)
            .count();
        report.passed = report.error_count == 0;
        report
    }

    /// 从单条装配主链提取统一 3D 几何快照与近似质心
    fn build_assembly_context(
        ap: &pv_model::AssemblyPoint,
        seam_overrides_deg: &HashMap<NodeId, f64>,
    ) -> AssemblyContext {
        // 先收集筒节并计算默认推荐纵焊缝方位角
        let mut cyl_ids = Vec::new();
        let mut seam_inputs = Vec::new();
        for mc in &ap.main_chain {
            if let MainComponentKind::Cylinder {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            } = mc.kind
            {
                cyl_ids.push(mc.id);
                seam_inputs.push(ShellCourseSeamInput {
                    name: mc.name.clone(),
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                    seam_angle_deg: 0.0,
                });
            }
        }
        let rec_seams = recommend_longitudinal_seam_layout(&seam_inputs);
        let mut course_seams = HashMap::new();
        for (idx, id) in cyl_ids.into_iter().enumerate() {
            let angle = seam_overrides_deg
                .get(&id)
                .copied()
                .unwrap_or_else(|| rec_seams.angles_deg.get(idx).copied().unwrap_or(0.0));
            course_seams.insert(id, angle.rem_euclid(360.0));
        }

        let mut z_cursor = 0.0_f64;
        let mut mass_moment = 0.0_f64;
        let mut total_weight_proxy = 0.0_f64;
        let mut ctx = AssemblyContext {
            orientation: ap.orientation,
            total_len_mm: 0.0,
            cg_z_mm: 0.0,
            max_shell_r_out: 0.0,
            course_seams,
            nozzles: Vec::new(),
            rings: Vec::new(),
            platforms: Vec::new(),
            ladders: Vec::new(),
            supports: Vec::new(),
            lugs: Vec::new(),
        };

        for (idx, mc) in ap.main_chain.iter().enumerate() {
            let prev = idx.checked_sub(1).and_then(|i| ap.main_chain.get(i));
            let nested = pv_model::is_skirt_nested_bottom_head(prev, mc);
            let seg_len = mc.kind.axial_advance_mm().max(0.0);
            let z_start = if nested {
                (z_cursor - seg_len).max(0.0)
            } else {
                z_cursor
            };

            let (r_in, thk, is_course, is_head) = match mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    ..
                } => (inner_diameter_mm * 0.5, thickness_mm, true, false),
                MainComponentKind::Cone {
                    d1_mm,
                    d2_mm,
                    thickness_mm,
                    ..
                } => ((d1_mm + d2_mm) * 0.25, thickness_mm, true, false),
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    thickness_mm,
                    ..
                }
                | MainComponentKind::SphericalDishedHead {
                    inner_diameter_mm,
                    thickness_mm,
                    ..
                } => (inner_diameter_mm * 0.5, thickness_mm, false, true),
                MainComponentKind::SphereShell {
                    inner_diameter_mm,
                    thickness_mm,
                    ..
                } => (inner_diameter_mm * 0.5, thickness_mm, false, false),
                MainComponentKind::Skirt {
                    top_diameter_mm,
                    bottom_diameter_mm,
                    thickness_mm,
                    ..
                } => (
                    (top_diameter_mm + bottom_diameter_mm) * 0.25,
                    thickness_mm,
                    false,
                    false,
                ),
                MainComponentKind::FlatCover {
                    outer_diameter_mm,
                    thickness_mm,
                } => (outer_diameter_mm * 0.5, thickness_mm, false, true),
                _ => (mc.kind.end_diameter_mm() * 0.5, 12.0, false, false),
            };
            let r_out = r_in + thk;
            let r_mid = r_in + thk * 0.5;
            ctx.max_shell_r_out = ctx.max_shell_r_out.max(r_out);

            let seg_w = (r_mid * thk.max(1.0) * seg_len.max(10.0)).max(1.0);
            let seg_zc = z_start + seg_len * 0.5;
            mass_moment += seg_w * seg_zc;
            total_weight_proxy += seg_w;

            let parent_geom = ParentCourseGeom {
                parent_id: mc.id,
                z_start,
                seg_len,
                r_out,
                r_mid,
                shell_thk: thk,
                is_course,
                is_head,
            };
            for att in &mc.attachments {
                ctx.collect_attachment(att, &parent_geom);
            }

            if !nested {
                z_cursor += seg_len;
            }
        }

        ctx.total_len_mm = z_cursor;
        ctx.cg_z_mm = if total_weight_proxy > 0.0 {
            mass_moment / total_weight_proxy
        } else {
            z_cursor * 0.5
        };
        ctx
    }
}

impl AssemblyContext {
    fn collect_attachment(&mut self, att: &pv_model::Attachment, p: &ParentCourseGeom) {
        let ParentCourseGeom {
            parent_id,
            z_start,
            seg_len,
            r_out,
            r_mid,
            shell_thk,
            is_course,
            is_head,
        } = *p;
        let nozzles = &mut self.nozzles;
        let rings = &mut self.rings;
        let platforms = &mut self.platforms;
        let ladders = &mut self.ladders;
        let supports = &mut self.supports;
        let lugs = &mut self.lugs;
        match &att.kind {
            AttachmentKind::Nozzle {
                dn_mm,
                projection_mm,
                wall_thickness_mm,
                axial_offset_mm,
                angle_deg,
                has_repad,
                pn_mpa,
                is_manhole,
                flange_spec,
            } => {
                let (_, pipe_ro) =
                    flange_spec.effective_pipe_radii_mm(*dn_mm, *wall_thickness_mm, *is_manhole);
                let pipe_od = pipe_ro * 2.0;
                let (_, repad_od, repad_thk) =
                    flange_spec.effective_repad_dims_mm(*dn_mm, pipe_od, shell_thk);
                let eff_shell_r = if *has_repad { r_out + repad_thk } else { r_out };
                let demand = nozzle_clearance_demand(*dn_mm, *pn_mpa, *projection_mm, eff_shell_r);
                let flange_od = resolve_nozzle_flange(*dn_mm, *pn_mpa).map_or_else(
                    || pipe_od + 90.0 + f64::from(demand.bolt_dia_mm) * 2.5,
                    |f| f.flange_od,
                );
                let z_g = z_start + *axial_offset_mm;
                let radial_req =
                    (2.0 * HEAVY_HEX_NUT_AF_FACTOR * f64::from(demand.bolt_dia_mm)).max(50.0);
                let face_pt = if is_head && *projection_mm <= r_out {
                    Pt3::from_cyl(*axial_offset_mm, *angle_deg, z_start + *projection_mm)
                } else {
                    Pt3::from_cyl(*projection_mm, *angle_deg, z_g)
                };
                nozzles.push(NozzleGeom {
                    node_id: att.id,
                    parent_id,
                    name: att.name.clone(),
                    wall_thk_mm: *wall_thickness_mm,
                    pipe_od_mm: pipe_od,
                    has_repad: *has_repad,
                    repad_od_mm: repad_od,
                    is_manhole_or_quick: *is_manhole,
                    z_global: z_g,
                    axial_in_parent: *axial_offset_mm,
                    angle_deg: angle_deg.rem_euclid(360.0),
                    projection_mm: *projection_mm,
                    shell_r_out: r_out,
                    shell_r_mid: r_mid,
                    shell_thk_mm: shell_thk,
                    parent_len_mm: seg_len,
                    parent_is_shell_course: is_course,
                    flange_od_mm: flange_od,
                    flange_thk_mm: demand.flange_thickness_mm,
                    bolt_dia_mm: demand.bolt_dia_mm,
                    radial_wrench_req_mm: radial_req,
                    axial_clearance_avail_mm: demand.available_clearance_mm,
                    axial_clearance_req_mm: demand.required_clearance_mm(),
                    governing_constraint: demand.governing_constraint(),
                    recommended_proj_mm: demand.recommended_projection_mm(eff_shell_r),
                    face_pt,
                    is_end_head_nozzle: is_head,
                });
            }
            AttachmentKind::Handhole {
                dn_mm,
                projection_mm,
                axial_offset_mm,
                angle_deg,
                pn_mpa,
                is_quick_open,
            } => {
                let demand = nozzle_clearance_demand(*dn_mm, *pn_mpa, *projection_mm, r_out);
                let flange_od = resolve_nozzle_flange(*dn_mm, *pn_mpa)
                    .map_or_else(|| *dn_mm + 120.0, |f| f.flange_od);
                let z_g = z_start + *axial_offset_mm;
                let radial_req =
                    (2.0 * HEAVY_HEX_NUT_AF_FACTOR * f64::from(demand.bolt_dia_mm)).max(50.0);
                nozzles.push(NozzleGeom {
                    node_id: att.id,
                    parent_id,
                    name: att.name.clone(),
                    wall_thk_mm: 8.0,
                    pipe_od_mm: *dn_mm + 16.0,
                    has_repad: false,
                    repad_od_mm: *dn_mm + 16.0,
                    is_manhole_or_quick: *is_quick_open,
                    z_global: z_g,
                    axial_in_parent: *axial_offset_mm,
                    angle_deg: angle_deg.rem_euclid(360.0),
                    projection_mm: *projection_mm,
                    shell_r_out: r_out,
                    shell_r_mid: r_mid,
                    shell_thk_mm: shell_thk,
                    parent_len_mm: seg_len,
                    parent_is_shell_course: is_course,
                    flange_od_mm: flange_od,
                    flange_thk_mm: demand.flange_thickness_mm,
                    bolt_dia_mm: demand.bolt_dia_mm,
                    radial_wrench_req_mm: radial_req,
                    axial_clearance_avail_mm: demand.available_clearance_mm,
                    axial_clearance_req_mm: demand.required_clearance_mm(),
                    governing_constraint: demand.governing_constraint(),
                    recommended_proj_mm: demand.recommended_projection_mm(r_out),
                    face_pt: Pt3::from_cyl(*projection_mm, *angle_deg, z_g),
                    is_end_head_nozzle: is_head,
                });
            }
            AttachmentKind::StiffeningRing {
                axial_offset_mm,
                height_mm,
                thickness_mm,
                section,
            } if !section.on_inside => {
                rings.push(RingObstacle {
                    node_id: att.id,
                    name: att.name.clone(),
                    z_global: z_start + *axial_offset_mm,
                    outer_r: r_out + *height_mm,
                    thickness_mm: *thickness_mm,
                });
            }
            AttachmentKind::Platform {
                elevation_mm,
                start_angle_deg,
                sweep_angle_deg,
                width_mm,
                guardrail_height_mm,
                ..
            } => {
                platforms.push(PlatformObstacle {
                    node_id: att.id,
                    name: att.name.clone(),
                    z_global: z_start + *elevation_mm,
                    start_deg: start_angle_deg.rem_euclid(360.0),
                    sweep_deg: sweep_angle_deg.clamp(1.0, 360.0),
                    inner_r: r_out,
                    outer_r: r_out + *width_mm,
                    guardrail_h: guardrail_height_mm.max(1050.0),
                });
            }
            AttachmentKind::Ladder {
                start_elevation_mm,
                end_elevation_mm,
                angle_deg,
                width_mm,
                has_safety_cage,
                ..
            } => {
                let z1 = z_start + *start_elevation_mm;
                let z2 = z_start + *end_elevation_mm;
                let cage_r = if *has_safety_cage { 750.0 } else { 220.0 };
                ladders.push(LadderObstacle {
                    node_id: att.id,
                    name: att.name.clone(),
                    z_min: z1.min(z2),
                    z_max: z1.max(z2),
                    angle_deg: angle_deg.rem_euclid(360.0),
                    half_width_mm: (*width_mm * 0.5).max(200.0)
                        + if *has_safety_cage { 150.0 } else { 0.0 },
                    outer_r: r_out + cage_r,
                    has_cage: *has_safety_cage,
                });
            }
            AttachmentKind::Saddle {
                axial_offset_mm,
                center_height_mm,
                wrap_angle_deg,
                width_mm,
                spec,
            } => {
                let zc = z_start + *axial_offset_mm;
                supports.push(SupportObstacle {
                    node_id: att.id,
                    name: att.name.clone(),
                    z_min: zc - width_mm * 0.5,
                    z_max: zc + width_mm * 0.5,
                    angle_deg: spec.angle_deg.rem_euclid(360.0),
                    half_angle_deg: wrap_angle_deg * 0.5,
                    outer_r: center_height_mm.max(r_out + 120.0),
                });
            }
            AttachmentKind::SupportLug {
                axial_offset_mm,
                count,
                start_angle_deg,
                ..
            } => {
                let n = (*count).max(1);
                let zc = z_start + *axial_offset_mm;
                for i in 0..n {
                    let ang =
                        (start_angle_deg + 360.0 * f64::from(i) / f64::from(n)).rem_euclid(360.0);
                    supports.push(SupportObstacle {
                        node_id: att.id,
                        name: att.name.clone(),
                        z_min: zc - 150.0,
                        z_max: zc + 150.0,
                        angle_deg: ang,
                        half_angle_deg: 12.0,
                        outer_r: r_out + 240.0,
                    });
                }
            }
            AttachmentKind::SupportLeg {
                count,
                leg_height_mm,
                section_size_mm,
                axial_offset_mm,
                start_angle_deg,
                ..
            } => {
                let n = (*count).max(1);
                let z_top = z_start + *axial_offset_mm;
                for i in 0..n {
                    let ang =
                        (start_angle_deg + 360.0 * f64::from(i) / f64::from(n)).rem_euclid(360.0);
                    supports.push(SupportObstacle {
                        node_id: att.id,
                        name: att.name.clone(),
                        z_min: (z_top - *leg_height_mm).min(z_top),
                        z_max: z_top + 120.0,
                        angle_deg: ang,
                        half_angle_deg: 10.0,
                        outer_r: r_out + section_size_mm.max(100.0),
                    });
                }
            }
            AttachmentKind::LiftingLug {
                lug_kind,
                count,
                axial_offset_mm,
                start_angle_deg,
                projection_mm,
                sling_angle_deg,
                ..
            } => {
                let lug_r = match lug_kind {
                    LiftingLugKind::TopPlate => (r_out * 0.55).max(150.0),
                    _ => r_out + projection_mm.max(80.0),
                };
                lugs.push(LugEntry {
                    node_id: att.id,
                    name: att.name.clone(),
                    lug_kind: *lug_kind,
                    count: (*count).max(1),
                    z_global: z_start + *axial_offset_mm,
                    start_angle_deg: start_angle_deg.rem_euclid(360.0),
                    lug_r,
                    sling_angle_deg: *sling_angle_deg,
                });
            }
            _ => {}
        }
    }
}

#[path = "mfg_accessibility_checks.rs"]
mod checks;

#[cfg(test)]
#[path = "mfg_accessibility_tests.rs"]
mod mfg_accessibility_tests;
