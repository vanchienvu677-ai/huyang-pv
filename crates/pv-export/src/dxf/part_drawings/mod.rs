//! 独立压力容器高频部件图 / 零件图生成与批量导出模块（纯 Rust 参数化）
//!
//! 覆盖压力容器工程制造最常拆图下发车间的 4 大类独立部件图：
//! 1. **管板零件图** (`PartDrawingKind::Tubesheet`)：布管孔位正视图 + 垫片槽/分程隔板槽侧剖视图 + 孔径公差 `H11/H12` 与 `Ra3.2` 粗糙度要求（GB/T 151-2014）
//! 2. **支座部件图** (`PartDrawingKind::Support`)：鞍座/支腿/耳座主视图 + 侧视图 + 底板地脚螺栓孔投影（固定圆孔 + 滑动长圆孔）与焊脚 `K`/试漏孔要求（NB/T 47065.1~4-2018）
//! 3. **法兰/人孔部件图** (`PartDrawingKind::FlangeOrManhole`)：螺栓孔均布正视图 + 半剖密封面结构图（RF/MFM 密封面 `Ra3.2`、坡口与颈部尺寸，NB/T 47020 / HG/T 21515）
//! 4. **筒节/封头下料零件图** (`PartDrawingKind::ShellOrHead`)：筒节展开下料矩形（中径周长 `π×(Di+δ) × L` + V/X 型坡口）或封头截面与下料坯料直径 `Db`（GB/T 25198-2023）
//!
//! 每张部件图均具备独立的 GB/T 14689 A2/A3 标准图框、零件标题栏（图号 `{位号}-01`、名称、材料、数量、比例、标准号）及制造检验技术要求，
//! 支持一键批量导出 `.dxf` 与原生二进制 `.dwg`（`AC1032`）。

mod common;
mod custom_nonstd;
mod flange_manhole;
mod hx_parts;
mod lug_ring_internals;
mod platform_ladder;
mod shell_head_cone;
mod supports_skirt;

use crate::dwg::{DwgVersion, write_sheet_to_dwg_file};
use crate::dxf::r12_writer::write_r12_dxf;
use crate::dxf::sheet::DrawingSheet;
use crate::dxf::{DxfTextEncoding, PaperSize, atomic_write_bytes};
use crate::error::ExportError;
use pv_kernel::EvaluatedScene;
use pv_model::{
    AttachmentKind, InternalBaffleKind, MainComponentKind, PvDocument, TubeLayoutPattern,
};
use pv_standards::{FlangeType, StandardsCatalog};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

use common::find_adjacent_tubesheet_flange_bolts;
use flange_manhole::{build_flange_part_sheet, build_manhole_part_sheet};
use hx_parts::{
    build_baffle_part_sheet, build_pass_partition_part_sheet, build_tubesheet_part_sheet,
};
use shell_head_cone::{build_cylinder_blank_part_sheet, build_head_part_sheet};
use supports_skirt::{
    build_saddle_support_part_sheet, build_skirt_part_sheet, build_vertical_support_part_sheet,
};

/// 独立部件图类别
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PartDrawingKind {
    /// 管板零件图（GB/T 151-2014）
    Tubesheet,
    /// 支座部件图（鞍座 / 支腿 / 耳座 / 支承座，NB/T 47065.1~4-2018）
    Support,
    /// 设备法兰 / 人孔部件图（NB/T 47020 / HG/T 21515）
    FlangeOrManhole,
    /// 筒节 / 封头下料零件图（GB/T 150.4 / GB/T 25198-2023）
    ShellOrHead,
}

impl PartDrawingKind {
    /// 中文类别名称
    #[must_use]
    pub const fn label_zh(self) -> &'static str {
        match self {
            Self::Tubesheet => "管板零件图",
            Self::Support => "支座部件图",
            Self::FlangeOrManhole => "法兰/人孔部件图",
            Self::ShellOrHead => "筒节/封头下料图",
        }
    }

    /// 文件名安全前缀
    #[must_use]
    pub const fn file_slug(self) -> &'static str {
        match self {
            Self::Tubesheet => "tubesheet",
            Self::Support => "support",
            Self::FlangeOrManhole => "flange",
            Self::ShellOrHead => "shell_head",
        }
    }
}

/// 单张独立部件图内存载体
#[derive(Debug, Clone)]
pub struct PartDrawingEntry {
    /// 零件图号（如 `E-101-01`）
    pub part_no: String,
    /// 部件图名称
    pub title: String,
    /// 部件类别
    pub kind: PartDrawingKind,
    /// 材料牌号
    pub material: String,
    /// 数量
    pub quantity: u32,
    /// 选用图幅
    pub paper_size: PaperSize,
    /// 矢量图纸
    pub sheet: DrawingSheet,
}

/// 批量导出部件图清单条目
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PartDrawingFileItem {
    pub part_no: String,
    pub title: String,
    pub kind: PartDrawingKind,
    pub dxf_path: String,
    pub dwg_path: Option<String>,
    pub entity_count: usize,
}

/// 批量导出独立部件图集报告
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct PartDrawingBundleReport {
    pub output_dir: String,
    pub part_count: usize,
    pub files: Vec<PartDrawingFileItem>,
    pub warnings: Vec<String>,
}

/// 从设备三维文档自动提取并构建所有高频独立部件图（每张均带独立 A2/A3 图框与标题栏）
#[must_use]
pub fn collect_part_drawings(doc: &PvDocument, _scene: &EvaluatedScene) -> Vec<PartDrawingEntry> {
    let mut entries = Vec::new();
    let tag = sanitize_tag(&doc.meta.equipment_tag);
    let mut seq = 1_u32;

    // 预提取管束参数，用于管板零件图布管孔位绘制
    let bundle_info = find_first_tube_bundle(doc);

    let mut tubesheet_done = false;
    let mut baffle_done = false;
    let mut partition_done = false;
    let mut saddle_done = false;
    let mut vert_support_done = false;
    let mut flange_count = 0_usize;
    let mut shell_count = 0_usize;
    let mut head_count = 0_usize;

    for ap in &doc.assemblies {
        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
            match &mc.kind {
                MainComponentKind::Tubesheet {
                    outer_diameter_mm,
                    thickness_mm,
                    ..
                } if !tubesheet_done => {
                    tubesheet_done = true;
                    let part_no = format!("{tag}-{seq:02}");
                    seq += 1;
                    let ts_meta = doc.get_main_extra_meta(mc.id);
                    let adj_bolts =
                        find_adjacent_tubesheet_flange_bolts(doc, ap, mc_idx, *outer_diameter_mm);
                    let sheet = build_tubesheet_part_sheet(
                        doc,
                        &part_no,
                        &mc.name,
                        &mc.material,
                        *outer_diameter_mm,
                        *thickness_mm,
                        bundle_info,
                        &ts_meta,
                        adj_bolts,
                    );
                    entries.push(PartDrawingEntry {
                        part_no,
                        title: format!("{}（管板零件图）", mc.name),
                        kind: PartDrawingKind::Tubesheet,
                        material: mc.material.clone(),
                        quantity: 2,
                        paper_size: PaperSize::A2,
                        sheet,
                    });
                }
                MainComponentKind::EquipmentFlange {
                    inner_diameter_mm,
                    outer_diameter_mm,
                    height_mm,
                    ..
                } if flange_count < 2 => {
                    flange_count += 1;
                    let part_no = format!("{tag}-{seq:02}");
                    seq += 1;
                    let sheet = build_flange_part_sheet(
                        doc,
                        &part_no,
                        &mc.name,
                        &mc.material,
                        *inner_diameter_mm,
                        *outer_diameter_mm,
                        *height_mm,
                        "RF",
                        "NB/T 47020-2012",
                    );
                    entries.push(PartDrawingEntry {
                        part_no,
                        title: format!("{}（设备法兰零件图）", mc.name),
                        kind: PartDrawingKind::FlangeOrManhole,
                        material: mc.material.clone(),
                        quantity: 1,
                        paper_size: PaperSize::A3,
                        sheet,
                    });
                }
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                } if shell_count < 2 => {
                    shell_count += 1;
                    let part_no = format!("{tag}-{seq:02}");
                    seq += 1;
                    let sheet = build_cylinder_blank_part_sheet(
                        doc,
                        &part_no,
                        &mc.name,
                        &mc.material,
                        *inner_diameter_mm,
                        *thickness_mm,
                        *length_mm,
                    );
                    entries.push(PartDrawingEntry {
                        part_no,
                        title: format!("{}（筒节下料零件图）", mc.name),
                        kind: PartDrawingKind::ShellOrHead,
                        material: mc.material.clone(),
                        quantity: 1,
                        paper_size: PaperSize::A3,
                        sheet,
                    });
                }
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    ..
                } if head_count < 1 => {
                    head_count += 1;
                    let part_no = format!("{tag}-{seq:02}");
                    seq += 1;
                    let sheet = build_head_part_sheet(
                        doc,
                        &part_no,
                        &mc.name,
                        &mc.material,
                        *inner_diameter_mm,
                        *thickness_mm,
                        *straight_flange_mm,
                        "EHA (2:1 椭圆封头)",
                    );
                    entries.push(PartDrawingEntry {
                        part_no,
                        title: format!("{}（封头零件图）", mc.name),
                        kind: PartDrawingKind::ShellOrHead,
                        material: mc.material.clone(),
                        quantity: 2,
                        paper_size: PaperSize::A3,
                        sheet,
                    });
                }
                MainComponentKind::SphericalDishedHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    ..
                } if head_count < 1 => {
                    head_count += 1;
                    let part_no = format!("{tag}-{seq:02}");
                    seq += 1;
                    let sheet = build_head_part_sheet(
                        doc,
                        &part_no,
                        &mc.name,
                        &mc.material,
                        *inner_diameter_mm,
                        *thickness_mm,
                        *straight_flange_mm,
                        "碟形/球冠封头",
                    );
                    entries.push(PartDrawingEntry {
                        part_no,
                        title: format!("{}（封头零件图）", mc.name),
                        kind: PartDrawingKind::ShellOrHead,
                        material: mc.material.clone(),
                        quantity: 2,
                        paper_size: PaperSize::A3,
                        sheet,
                    });
                }
                MainComponentKind::Skirt {
                    top_diameter_mm,
                    bottom_diameter_mm,
                    thickness_mm,
                    height_mm,
                    base_ring_od_mm,
                    base_ring_thickness_mm,
                    anchor_bolt_count,
                    ..
                } if !vert_support_done => {
                    vert_support_done = true;
                    let part_no = format!("{tag}-{seq:02}");
                    seq += 1;
                    let sheet = build_skirt_part_sheet(
                        doc,
                        &part_no,
                        &mc.name,
                        &mc.material,
                        *top_diameter_mm,
                        *bottom_diameter_mm,
                        *thickness_mm,
                        *height_mm,
                        *base_ring_od_mm,
                        *base_ring_thickness_mm,
                        *anchor_bolt_count,
                    );
                    entries.push(PartDrawingEntry {
                        part_no,
                        title: format!("{}（裙座部件图）", mc.name),
                        kind: PartDrawingKind::Support,
                        material: mc.material.clone(),
                        quantity: 1,
                        paper_size: PaperSize::A2,
                        sheet,
                    });
                }
                _ => {}
            }

            let parent_od = match mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    ..
                } => inner_diameter_mm + 2.0 * thickness_mm,
                _ => 1000.0,
            };

            for att in &mc.attachments {
                match &att.kind {
                    AttachmentKind::Saddle {
                        center_height_mm,
                        width_mm,
                        wrap_angle_deg: saddle_angle_deg,
                        ..
                    } if !saddle_done => {
                        saddle_done = true;
                        let part_no = format!("{tag}-{seq:02}");
                        seq += 1;
                        let sheet = build_saddle_support_part_sheet(
                            doc,
                            &part_no,
                            &att.name,
                            &att.material,
                            parent_od,
                            *center_height_mm,
                            *width_mm,
                            *saddle_angle_deg,
                        );
                        entries.push(PartDrawingEntry {
                            part_no,
                            title: format!("{}（鞍式支座部件图）", att.name),
                            kind: PartDrawingKind::Support,
                            material: att.material.clone(),
                            quantity: 2,
                            paper_size: PaperSize::A2,
                            sheet,
                        });
                    }
                    AttachmentKind::SupportLeg {
                        leg_height_mm,
                        section_size_mm,
                        count: leg_count,
                        ..
                    } if !vert_support_done => {
                        vert_support_done = true;
                        let part_no = format!("{tag}-{seq:02}");
                        seq += 1;
                        let sheet = build_vertical_support_part_sheet(
                            doc,
                            &part_no,
                            &att.name,
                            &att.material,
                            "支腿支座 (NB/T 47065.2-2018)",
                            *leg_height_mm,
                            *section_size_mm,
                            *leg_count,
                        );
                        entries.push(PartDrawingEntry {
                            part_no,
                            title: format!("{}（支腿部件图）", att.name),
                            kind: PartDrawingKind::Support,
                            material: att.material.clone(),
                            quantity: *leg_count,
                            paper_size: PaperSize::A3,
                            sheet,
                        });
                    }
                    AttachmentKind::SupportLug {
                        count: lug_count, ..
                    } if !vert_support_done => {
                        vert_support_done = true;
                        let part_no = format!("{tag}-{seq:02}");
                        seq += 1;
                        let sheet = build_vertical_support_part_sheet(
                            doc,
                            &part_no,
                            &att.name,
                            &att.material,
                            "耳式支座 (NB/T 47065.3-2018)",
                            260.0,
                            180.0,
                            *lug_count,
                        );
                        entries.push(PartDrawingEntry {
                            part_no,
                            title: format!("{}（耳座部件图）", att.name),
                            kind: PartDrawingKind::Support,
                            material: att.material.clone(),
                            quantity: *lug_count,
                            paper_size: PaperSize::A3,
                            sheet,
                        });
                    }
                    AttachmentKind::Nozzle {
                        dn_mm,
                        pn_mpa,
                        has_repad,
                        is_manhole,
                        flange_spec,
                        ..
                    } if flange_spec.should_generate_part_drawing(*is_manhole) => {
                        let part_no = format!("{tag}-{seq:02}");
                        seq += 1;
                        if *is_manhole {
                            let sheet = build_manhole_part_sheet(
                                doc,
                                &part_no,
                                &att.name,
                                &att.material,
                                false,
                                *dn_mm,
                                *pn_mpa,
                                *has_repad,
                                flange_spec.manhole_standard.as_str(),
                                flange_spec.manhole_facing.as_str(),
                                flange_spec.facing.as_str(),
                                flange_spec.manhole_open_dir.as_str(),
                                flange_spec.manhole_h1_mm,
                            );
                            entries.push(PartDrawingEntry {
                                part_no,
                                title: format!("{}（人孔部件详图）", att.name),
                                kind: PartDrawingKind::FlangeOrManhole,
                                material: att.material.clone(),
                                quantity: 1,
                                paper_size: PaperSize::A3,
                                sheet,
                            });
                        } else {
                            let is_cls = flange_spec.is_class_series();
                            let query_p = if is_cls {
                                f64::from(flange_spec.class_rating.unwrap_or(150))
                            } else {
                                *pn_mpa * 10.0
                            };
                            let flg_type = match flange_spec
                                .flange_type
                                .trim()
                                .to_ascii_uppercase()
                                .as_str()
                            {
                                "SO" => FlangeType::SlipOn,
                                "PL" => FlangeType::PlateWeld,
                                "BL" => FlangeType::Blind,
                                "LWN" => FlangeType::LongWeldNeck,
                                _ => FlangeType::WeldNeck,
                            };
                            let std_rec = StandardsCatalog::find_flange_by_standard_name(
                                &flange_spec.standard,
                                flg_type,
                                query_p,
                                *dn_mm,
                            )
                            .map(|x| x.record);
                            let od = std_rec.map_or(dn_mm + 120.0, |r| r.flange_od);
                            let thk = std_rec
                                .map_or((dn_mm * 0.08).clamp(18.0, 48.0), |r| r.flange_thickness);
                            let std_ref = if flange_spec.standard.trim().is_empty() {
                                "HG/T 20592-2009"
                            } else {
                                flange_spec.standard.as_str()
                            };
                            let sheet = build_flange_part_sheet(
                                doc,
                                &part_no,
                                &format!("{} 接管法兰", att.name),
                                flange_spec.effective_flange_material(&att.material),
                                *dn_mm,
                                od,
                                thk,
                                if flange_spec.facing.is_empty() {
                                    "RF"
                                } else {
                                    &flange_spec.facing
                                },
                                std_ref,
                            );
                            entries.push(PartDrawingEntry {
                                part_no,
                                title: format!("{}（接管法兰部件图）", att.name),
                                kind: PartDrawingKind::FlangeOrManhole,
                                material: flange_spec
                                    .effective_flange_material(&att.material)
                                    .to_string(),
                                quantity: 1,
                                paper_size: PaperSize::A3,
                                sheet,
                            });
                        }
                    }
                    AttachmentKind::Handhole {
                        dn_mm,
                        pn_mpa,
                        is_quick_open,
                        ..
                    } => {
                        let part_no = format!("{tag}-{seq:02}");
                        seq += 1;
                        let std_hint = if *is_quick_open { "21535" } else { "21528" };
                        let sheet = build_manhole_part_sheet(
                            doc,
                            &part_no,
                            &att.name,
                            &att.material,
                            true,
                            *dn_mm,
                            *pn_mpa,
                            false,
                            std_hint,
                            "RF",
                            "RF",
                            "水平转臂",
                            0.0,
                        );
                        entries.push(PartDrawingEntry {
                            part_no,
                            title: format!("{}（手孔部件详图）", att.name),
                            kind: PartDrawingKind::FlangeOrManhole,
                            material: att.material.clone(),
                            quantity: 1,
                            paper_size: PaperSize::A3,
                            sheet,
                        });
                    }
                    AttachmentKind::TubeBundle {
                        tube_od_mm,
                        pitch_mm,
                        length_mm,
                        outer_limit_dia_mm,
                        baffle_count,
                        baffle_cut_ratio,
                        ..
                    } if !baffle_done && *baffle_count > 0 => {
                        baffle_done = true;
                        let part_no = format!("{tag}-{seq:02}");
                        seq += 1;
                        let shell_di = mc.kind.end_diameter_mm().max(*outer_limit_dia_mm + 16.0);
                        let span = (*length_mm / (f64::from(*baffle_count) + 1.0)).max(250.0);
                        let sheet = build_baffle_part_sheet(
                            doc,
                            &part_no,
                            "折流板",
                            &mc.material,
                            shell_di,
                            *tube_od_mm,
                            *pitch_mm,
                            *baffle_cut_ratio,
                            span,
                            *baffle_count,
                        );
                        entries.push(PartDrawingEntry {
                            part_no,
                            title: "折流板（零件制造图）".to_string(),
                            kind: PartDrawingKind::Tubesheet,
                            material: mc.material.clone(),
                            quantity: *baffle_count,
                            paper_size: PaperSize::A3,
                            sheet,
                        });
                    }
                    AttachmentKind::InternalBaffleOrPipe {
                        baffle_kind: InternalBaffleKind::ChannelPassPartition,
                        size_mm,
                        thickness_mm,
                        ..
                    } if !partition_done => {
                        partition_done = true;
                        let part_no = format!("{tag}-{seq:02}");
                        seq += 1;
                        let att_extra = doc.get_attachment_extra(att.id);
                        let straight_len = if att_extra.channel_width_mm > 30.0 {
                            att_extra.channel_width_mm
                        } else {
                            mc.kind.axial_advance_mm().max(260.0)
                        };
                        let sheet = build_pass_partition_part_sheet(
                            doc,
                            &part_no,
                            &att.name,
                            &att.material,
                            (*size_mm).max(200.0),
                            straight_len,
                            *thickness_mm,
                        );
                        entries.push(PartDrawingEntry {
                            part_no,
                            title: format!("{}（分程隔板下料图）", att.name),
                            kind: PartDrawingKind::Tubesheet,
                            material: att.material.clone(),
                            quantity: 1,
                            paper_size: PaperSize::A3,
                            sheet,
                        });
                    }
                    _ => {}
                }
            }
        }
    }

    entries
}

/// 批量将全部独立部件图导出至指定目录（默认输出 `.dxf`，可选同步输出原生 `.dwg`）
pub fn export_all_part_drawings(
    output_dir: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    encoding: DxfTextEncoding,
    also_export_dwg: bool,
    dwg_version: DwgVersion,
) -> Result<PartDrawingBundleReport, ExportError> {
    export_selected_part_drawings(
        output_dir,
        doc,
        scene,
        encoding,
        also_export_dwg,
        dwg_version,
        None,
    )
}

/// 批量导出全部独立部件图并同步执行签发/水印合规门禁（覆盖 DXF 与原生 DWG）
pub fn export_all_part_drawings_with_compliance(
    output_dir: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    encoding: DxfTextEncoding,
    also_export_dwg: bool,
    dwg_version: DwgVersion,
    compliance: &crate::issue_gate::ExportComplianceContext,
) -> Result<PartDrawingBundleReport, ExportError> {
    export_selected_part_drawings_with_compliance(
        output_dir,
        doc,
        scene,
        encoding,
        also_export_dwg,
        dwg_version,
        None,
        compliance,
    )
}

/// 按勾选的零件图号列表导出独立部件图（`selected_part_nos == None` 时导出全部）
pub fn export_selected_part_drawings(
    output_dir: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    encoding: DxfTextEncoding,
    also_export_dwg: bool,
    dwg_version: DwgVersion,
    selected_part_nos: Option<&[String]>,
) -> Result<PartDrawingBundleReport, ExportError> {
    export_selected_part_drawings_inner(
        output_dir,
        doc,
        scene,
        encoding,
        also_export_dwg,
        dwg_version,
        selected_part_nos,
        None,
    )
}

/// 按勾选的零件图号列表导出独立部件图并同步执行 `ExportComplianceContext` 门禁（覆盖 DXF 与原生 DWG）
#[allow(clippy::too_many_arguments)]
pub fn export_selected_part_drawings_with_compliance(
    output_dir: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    encoding: DxfTextEncoding,
    also_export_dwg: bool,
    dwg_version: DwgVersion,
    selected_part_nos: Option<&[String]>,
    compliance: &crate::issue_gate::ExportComplianceContext,
) -> Result<PartDrawingBundleReport, ExportError> {
    export_selected_part_drawings_inner(
        output_dir,
        doc,
        scene,
        encoding,
        also_export_dwg,
        dwg_version,
        selected_part_nos,
        Some(compliance),
    )
}

#[allow(clippy::too_many_arguments)]
fn export_selected_part_drawings_inner(
    output_dir: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    encoding: DxfTextEncoding,
    also_export_dwg: bool,
    dwg_version: DwgVersion,
    selected_part_nos: Option<&[String]>,
    compliance: Option<&crate::issue_gate::ExportComplianceContext>,
) -> Result<PartDrawingBundleReport, ExportError> {
    let dir = output_dir.as_ref();
    let mut entries: Vec<PartDrawingEntry> = collect_part_drawings(doc, scene)
        .into_iter()
        .filter(|e| match selected_part_nos {
            Some(list) => list.iter().any(|p| p == &e.part_no),
            None => true,
        })
        .collect();

    // 落盘前对全部图页执行签发/水印合规校验；任一拦截则零产物直接返回
    let mut warnings = Vec::new();
    if let Some(ctx) = compliance {
        let mut draft_cnt = 0_usize;
        let mut sketch_cnt = 0_usize;
        for entry in &mut entries {
            let outcome = ctx.enforce_sheet(&mut entry.sheet)?;
            if outcome.draft_watermark_stamped {
                draft_cnt += 1;
            }
            if outcome.sketch_watermark_stamped {
                sketch_cnt += 1;
            }
        }
        if draft_cnt > 0 {
            warnings.push(format!(
                "检测到未闭环 TBD/待定项，已对 {draft_cnt} 张独立部件图（DXF/DWG）加盖草稿水印"
            ));
        }
        if sketch_cnt > 0 {
            warnings.push(format!(
                "未满足四级审签，已对 {sketch_cnt} 张独立部件图（DXF/DWG）加盖非施工图提示水印"
            ));
        }
    }

    std::fs::create_dir_all(dir)
        .map_err(|e| ExportError::Io(format!("创建部件图导出目录失败: {e}")))?;

    let mut files = Vec::with_capacity(entries.len());

    for entry in entries {
        let stem = format!("{}_{}", entry.part_no, entry.kind.file_slug());
        let dxf_path = dir.join(format!("{stem}.dxf"));
        let (dxf_content, mut w) = write_r12_dxf(&entry.sheet, encoding);
        warnings.append(&mut w);
        atomic_write_bytes(&dxf_path, dxf_content.as_bytes(), "写入部件图 DXF 失败")?;

        let dwg_path_str = if also_export_dwg {
            let dwg_path = dir.join(format!("{stem}.dwg"));
            let dwg_rep = write_sheet_to_dwg_file(&dwg_path, &entry.sheet, dwg_version, true)?;
            warnings.extend(dwg_rep.warnings);
            Some(dwg_path.display().to_string())
        } else {
            None
        };

        files.push(PartDrawingFileItem {
            part_no: entry.part_no,
            title: entry.title,
            kind: entry.kind,
            dxf_path: dxf_path.display().to_string(),
            dwg_path: dwg_path_str,
            entity_count: entry.sheet.entities.len(),
        });
    }

    Ok(PartDrawingBundleReport {
        output_dir: dir.display().to_string(),
        part_count: files.len(),
        files,
        warnings,
    })
}

#[derive(Debug, Clone, Copy)]

pub(super) struct TubeBundleBrief {
    pub(super) tube_od_mm: f64,
    pub(super) pitch_mm: f64,
    pub(super) outer_limit_dia_mm: f64,
    pub(super) pattern: TubeLayoutPattern,
}

fn find_first_tube_bundle(doc: &PvDocument) -> Option<TubeBundleBrief> {
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            for att in &mc.attachments {
                if let AttachmentKind::TubeBundle {
                    tube_od_mm,
                    pitch_mm,
                    outer_limit_dia_mm,
                    layout_pattern: pattern,
                    ..
                } = att.kind
                {
                    return Some(TubeBundleBrief {
                        tube_od_mm: tube_od_mm.max(19.0),
                        pitch_mm: pitch_mm.max(25.0),
                        outer_limit_dia_mm: outer_limit_dia_mm.max(200.0),
                        pattern,
                    });
                }
            }
        }
    }
    None
}

fn sanitize_tag(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "PV".to_string()
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flange_manhole::build_manhole_part_sheet;
    use pv_kernel::evaluate_document;
    use pv_model::presets;

    #[test]
    fn unsupported_manhole_size_produces_non_manufacturing_notice() {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let sheet = build_manhole_part_sheet(
            &doc,
            "TEST-01",
            "未收录规格人孔",
            "Q345R",
            false,
            777.0,
            1.6,
            false,
            "HG/T 21518-2014",
            "RF",
            "RF",
            "垂直左开",
            0.0,
        );

        let text = sheet
            .entities
            .iter()
            .filter_map(|entity| match entity {
                crate::dxf::sheet::Entity2D::Text { content, .. } => Some(content.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert!(text.iter().any(|line| line.contains("未收录标准尺寸")));
        assert!(text.iter().any(|line| line.contains("不可用于制造")));
        assert!(!text.iter().any(|line| line.contains("D=Φ")));
        assert!(
            !sheet
                .entities
                .iter()
                .any(|entity| matches!(entity, crate::dxf::sheet::Entity2D::Circle { .. }))
        );
    }

    #[test]
    fn collects_all_four_part_drawing_categories_across_presets() {
        let hx = presets::preset_3e_128_kettle_exchanger();
        let hx_scene = evaluate_document(&hx);
        let hx_parts = collect_part_drawings(&hx, &hx_scene);
        assert!(
            hx_parts
                .iter()
                .any(|p| p.kind == PartDrawingKind::Tubesheet)
        );
        assert!(hx_parts.iter().any(|p| p.kind == PartDrawingKind::Support));
        assert!(
            hx_parts
                .iter()
                .any(|p| p.kind == PartDrawingKind::ShellOrHead)
        );

        let tank = presets::preset_v1101_vertical_ptfe_tank();
        let tank_scene = evaluate_document(&tank);
        let tank_parts = collect_part_drawings(&tank, &tank_scene);
        assert!(
            tank_parts
                .iter()
                .any(|p| p.kind == PartDrawingKind::Support)
        );
        assert!(
            tank_parts
                .iter()
                .any(|p| p.kind == PartDrawingKind::FlangeOrManhole)
        );
        assert!(
            tank_parts
                .iter()
                .any(|p| p.kind == PartDrawingKind::ShellOrHead)
        );

        let tower = presets::preset_y101_spray_tower();
        let tower_scene = evaluate_document(&tower);
        let tower_parts = collect_part_drawings(&tower, &tower_scene);
        assert!(tower_parts.iter().any(|p| p.title.contains("裙座部件图")));
    }

    #[test]
    fn batch_exports_part_drawings_to_dxf_and_native_dwg() -> Result<(), ExportError> {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let out_dir =
            std::env::temp_dir().join(format!("huyang_pv_parts_test_{}", std::process::id()));

        let rep = export_all_part_drawings(
            &out_dir,
            &doc,
            &scene,
            DxfTextEncoding::AutoCadUnicode,
            true,
            DwgVersion::R2018,
        )?;
        assert!(rep.part_count >= 3);
        for item in &rep.files {
            assert!(Path::new(&item.dxf_path).exists());
            let dwg = item.dwg_path.as_deref().unwrap_or("");
            assert!(!dwg.is_empty() && Path::new(dwg).exists());
        }
        let _ = std::fs::remove_dir_all(&out_dir);
        Ok(())
    }

    #[test]
    fn manhole_part_drawing_respects_checkbox_and_selected_export_filters()
    -> Result<(), ExportError> {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let all_parts = collect_part_drawings(&doc, &scene);
        assert!(
            all_parts.iter().any(|p| p.title.contains("人孔部件详图")),
            "默认应为人孔生成 1:1 人孔部件详图"
        );

        for ap in &mut doc.assemblies {
            for mc in &mut ap.main_chain {
                for att in &mut mc.attachments {
                    if let AttachmentKind::Nozzle {
                        is_manhole: true,
                        flange_spec,
                        ..
                    } = &mut att.kind
                    {
                        flange_spec.generate_part_drawing = Some(false);
                    }
                }
            }
        }
        let scene2 = evaluate_document(&doc);
        let parts_unchecked = collect_part_drawings(&doc, &scene2);
        assert!(
            !parts_unchecked
                .iter()
                .any(|p| p.title.contains("人孔部件详图")),
            "取消勾选后不应生成人孔部件详图"
        );

        if let Some(first) = parts_unchecked.first() {
            let out_dir = std::env::temp_dir()
                .join(format!("huyang_pv_parts_sel_test_{}", std::process::id()));
            let selected = vec![first.part_no.clone()];
            let rep = export_selected_part_drawings(
                &out_dir,
                &doc,
                &scene2,
                DxfTextEncoding::AutoCadUnicode,
                false,
                DwgVersion::R2018,
                Some(&selected),
            )?;
            assert_eq!(rep.part_count, 1);
            assert_eq!(rep.files[0].part_no, first.part_no);
            let _ = std::fs::remove_dir_all(&out_dir);
        }
        Ok(())
    }

    #[test]
    fn oblong_manhole_21526_draws_racetrack_top_view_and_bolts() {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let sheet = build_manhole_part_sheet(
            &doc,
            "OBLONG-01",
            "长圆形人孔",
            "Q345R",
            false,
            450.0,
            0.6,
            true,
            "HG/T 21526-2014",
            "GF",
            "GF",
            "垂直右开",
            0.0,
        );
        let arc_count = sheet
            .entities
            .iter()
            .filter(|e| matches!(e, crate::dxf::sheet::Entity2D::Arc { .. }))
            .count();
        let circle_count = sheet
            .entities
            .iter()
            .filter(|e| matches!(e, crate::dxf::sheet::Entity2D::Circle { .. }))
            .count();
        let texts: Vec<&str> = sheet
            .entities
            .iter()
            .filter_map(|e| match e {
                crate::dxf::sheet::Entity2D::Text { content, .. } => Some(content.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            arc_count >= 8,
            "长圆形跑道俯视图应包含内外/BCD/密封面共 8 段半圆弧"
        );
        assert!(circle_count >= 16, "450×350 长圆形人孔应绘制 16 个螺栓孔圆");
        assert!(
            texts.iter().any(|t| t.contains("450×350")),
            "应标注 450×350 长圆规格"
        );
    }

    #[test]
    fn part_drawings_compliance_blocks_both_dxf_and_dwg_on_tbd() {
        let mut doc = presets::preset_v1101_vertical_ptfe_tank();
        if let Some(ap) = doc.assemblies.first_mut()
            && let Some(mc) = ap.main_chain.first_mut()
        {
            mc.material = "牌号待定".to_string();
        }
        let scene = evaluate_document(&doc);
        let dir =
            std::env::temp_dir().join(format!("huyang_pv_part_gate_blk_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let formal = crate::issue_gate::ExportComplianceContext::formal(
            crate::sei_gate::SeiComplianceGate::sample_fully_signed(),
            None,
        );
        let res = export_all_part_drawings_with_compliance(
            &dir,
            &doc,
            &scene,
            DxfTextEncoding::AutoCadUnicode,
            true,
            DwgVersion::R2018,
            &formal,
        );
        assert!(res.is_err(), "含中文待定的部件图集正式签发必须拦截");
        assert!(
            !dir.exists(),
            "部件图集被前置合规拦截后不应遗留 DWG/DXF 目录或脏产物"
        );
    }
}
