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

use crate::dwg::{DwgVersion, write_sheet_to_dwg_file};
use crate::dxf::r12_writer::write_r12_dxf;
use crate::dxf::sheet::{DrawingSheet, TextAlign};
use crate::dxf::{DxfTextEncoding, PaperSize, atomic_write_bytes};
use crate::error::ExportError;
use pv_kernel::EvaluatedScene;
use pv_model::{
    AttachmentKind, InternalBaffleKind, MainComponentKind, PvDocument, TubeLayoutPattern,
};
use pv_standards::{
    FlangeType, StandardsCatalog, TubeBundleGrade, gb151_hx_tolerance_summary,
    oblong_manhole_short_axis_mm,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use std::path::Path;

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
struct TubeBundleBrief {
    tube_od_mm: f64,
    pitch_mm: f64,
    outer_limit_dia_mm: f64,
    pattern: TubeLayoutPattern,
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

/// 绘制独立零件图标准 GB/T 14689 图框 + 零件图专用标题栏（返回内部可用绘图区 `(x0, y0, x1, y1)`）
#[allow(clippy::too_many_arguments)]
fn setup_part_sheet_frame(
    paper: PaperSize,
    scale: f64,
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    quantity: u32,
    standard_ref: &str,
) -> (DrawingSheet, (f64, f64, f64, f64)) {
    let (pw, ph) = paper.dimensions_mm();
    let mut sheet = DrawingSheet::new(pw, ph, scale);
    let w = pw * scale;
    let h = ph * scale;

    // 外裁切框 + 内图框（左装订边 25mm，其余三边 10mm）
    sheet.add_rect("PV_FRAME", 0.0, 0.0, w, h);
    let ix0 = 25.0 * scale;
    let iy0 = 10.0 * scale;
    let ix1 = w - 10.0 * scale;
    let iy1 = h - 10.0 * scale;
    sheet.add_rect("PV_FRAME", ix0, iy0, ix1 - ix0, iy1 - iy0);

    // 零件图右下角标准标题栏（140mm × 42mm）
    let tb_w = 140.0 * scale;
    let tb_h = 42.0 * scale;
    let tx0 = ix1 - tb_w;
    let ty0 = iy0;
    let th = 3.2 * scale;
    sheet.add_rect("PV_TABLE", tx0, ty0, tb_w, tb_h);
    for r in 1..4 {
        let ry = ty0 + (r as f64) * (tb_h / 4.0);
        sheet.add_line("PV_TABLE", tx0, ry, ix1, ry);
    }
    sheet.add_line(
        "PV_TABLE",
        tx0 + 75.0 * scale,
        ty0,
        tx0 + 75.0 * scale,
        ty0 + tb_h,
    );

    let row_h = tb_h / 4.0;
    sheet.add_text(
        "PV_TEXT",
        tx0 + 3.0 * scale,
        ty0 + row_h * 3.3,
        th * 1.05,
        0.0,
        TextAlign::Left,
        part_name,
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 78.0 * scale,
        ty0 + row_h * 3.3,
        th,
        0.0,
        TextAlign::Left,
        format!("图号: {part_no}"),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 3.0 * scale,
        ty0 + row_h * 2.3,
        th * 0.9,
        0.0,
        TextAlign::Left,
        format!("材料: {material}"),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 78.0 * scale,
        ty0 + row_h * 2.3,
        th * 0.9,
        0.0,
        TextAlign::Left,
        format!("数量: {quantity} 件  比例 1:{scale:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 3.0 * scale,
        ty0 + row_h * 1.3,
        th * 0.85,
        0.0,
        TextAlign::Left,
        format!(
            "所属设备: {} {}",
            doc.meta.equipment_tag, doc.meta.equipment_name
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 78.0 * scale,
        ty0 + row_h * 1.3,
        th * 0.85,
        0.0,
        TextAlign::Left,
        format!("标准: {standard_ref}"),
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 3.0 * scale,
        ty0 + row_h * 0.3,
        th * 0.82,
        0.0,
        TextAlign::Left,
        "未注公差按 GB/T 1804-m  未注粗糙度 Ra12.5",
    );
    sheet.add_text(
        "PV_TEXT",
        tx0 + 78.0 * scale,
        ty0 + row_h * 0.3,
        th * 0.82,
        0.0,
        TextAlign::Left,
        format!("图幅: {paper:?}"),
    );

    (sheet, (ix0, iy0, ix1, iy1))
}

fn draw_part_notes(sheet: &mut DrawingSheet, x: f64, y_top: f64, scale: f64, notes: &[String]) {
    let th = 3.0 * scale;
    let line_gap = 5.4 * scale;
    sheet.add_text(
        "PV_TEXT",
        x,
        y_top,
        th * 1.15,
        0.0,
        TextAlign::Left,
        "技术要求:",
    );
    for (idx, line) in notes.iter().enumerate() {
        sheet.add_text(
            "PV_TEXT",
            x,
            y_top - ((idx + 1) as f64) * line_gap,
            th * 0.9,
            0.0,
            TextAlign::Left,
            format!("{}. {line}", idx + 1),
        );
    }
}

/// 查找与管板相邻（直接或隔 1 片垫片）的配对设备法兰螺栓孔参数 `(bolt_count, bcd_mm, hole_dia_mm)`
fn find_adjacent_tubesheet_flange_bolts(
    doc: &PvDocument,
    ap: &pv_model::AssemblyPoint,
    mc_idx: usize,
    ts_od_mm: f64,
) -> Option<(u32, f64, f64)> {
    let lo = mc_idx.saturating_sub(2);
    let hi = (mc_idx + 2).min(ap.main_chain.len().saturating_sub(1));
    for idx in lo..=hi {
        if idx == mc_idx {
            continue;
        }
        let Some(nbr) = ap.main_chain.get(idx) else {
            continue;
        };
        if let MainComponentKind::EquipmentFlange {
            inner_diameter_mm,
            outer_diameter_mm,
            bolt_count,
            ..
        } = &nbr.kind
        {
            let meta = doc.get_main_extra_meta(nbr.id);
            let bcd_mm = if meta.flange_bcd_mm > 0.0 {
                meta.flange_bcd_mm
            } else {
                inner_diameter_mm + (outer_diameter_mm - inner_diameter_mm) * 0.54
            };
            let hole_dia_mm = meta
                .flange_bolt_dia_mm
                .filter(|v| *v > 0.0)
                .map(|d| d + 3.0)
                .unwrap_or(((outer_diameter_mm - bcd_mm) * 0.42).clamp(18.0, 42.0));
            if *bolt_count >= 4 && ts_od_mm >= bcd_mm + hole_dia_mm + 3.0 {
                return Some((*bolt_count, bcd_mm, hole_dia_mm));
            }
        }
    }
    None
}

/// 1. 管板零件图（A2：布管孔位正视图 + 兼作法兰螺栓孔 + 分程槽 + GB/T 151-2014 I/II 级公差）
#[allow(clippy::too_many_arguments)]
fn build_tubesheet_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    od_mm: f64,
    thickness_mm: f64,
    bundle: Option<TubeBundleBrief>,
    ts_meta: &pv_model::MainPartExtraMeta,
    adj_bolts: Option<(u32, f64, f64)>,
) -> DrawingSheet {
    let scale = (od_mm / 220.0).clamp(2.0, 20.0).ceil();
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        PaperSize::A2,
        scale,
        doc,
        part_no,
        &format!("{part_name} (管板零件图)"),
        material,
        2,
        "GB/T 151-2014",
    );
    let th = 3.2 * scale;
    let r_out = od_mm * 0.5;
    let r_otl = bundle
        .map(|b| (b.outer_limit_dia_mm * 0.5).min(r_out * 0.86))
        .unwrap_or(r_out * 0.82);

    let cx = ix0 + (ix1 - ix0) * 0.30;
    let cy = iy0 + (iy1 - iy0) * 0.56;
    sheet.add_circle("PV_OUTLINE", cx, cy, r_out);
    if let Some((n_bolts, bcd_mm, hole_dia_mm)) = adj_bolts {
        let r_bcd = bcd_mm * 0.5;
        let bolt_r = (hole_dia_mm * 0.5).clamp(7.0, 24.0);
        sheet.add_circle("PV_CENTER", cx, cy, r_bcd);
        for k in 0..n_bolts {
            let ang = ((k as f64) + 0.5) * (2.0 * PI / f64::from(n_bolts));
            sheet.add_circle(
                "PV_OUTLINE",
                cx + r_bcd * ang.cos(),
                cy + r_bcd * ang.sin(),
                bolt_r,
            );
        }
    } else {
        sheet.add_circle("PV_OUTLINE", cx, cy, r_out * 0.93);
    }
    sheet.add_circle("PV_CENTER", cx, cy, r_otl);
    sheet.add_line("PV_CENTER", cx - r_out * 1.12, cy, cx + r_out * 1.12, cy);
    sheet.add_line("PV_CENTER", cx, cy - r_out * 1.12, cx, cy + r_out * 1.12);

    let (tube_od, pitch, is_tri) = bundle
        .map(|b| {
            (
                b.tube_od_mm,
                b.pitch_mm,
                matches!(
                    b.pattern,
                    TubeLayoutPattern::Triangular30 | TubeLayoutPattern::RotatedTriangular60
                ),
            )
        })
        .unwrap_or((25.0, 32.0, true));

    let grade = if ts_meta.tubesheet_grade.eq_ignore_ascii_case("I")
        || ts_meta.tubesheet_grade.contains("I级")
    {
        TubeBundleGrade::GradeI
    } else {
        TubeBundleGrade::GradeII
    };
    let tol = gb151_hx_tolerance_summary(r_otl * 2.0 + 20.0, tube_od, pitch, 600.0, grade);

    let dy = if is_tri { pitch * 0.866_025_4 } else { pitch };
    let max_rows = ((r_otl / dy).ceil() as i32).min(12);
    let max_cols = ((r_otl / pitch).ceil() as i32).min(12);
    let hole_r = tol.map_or((tube_od * 0.5 + 0.2).max(6.0), |t| {
        (t.tubesheet_hole_dia_mm * 0.5).max(6.0)
    });
    let mut drawn_holes = 0_usize;
    for row in -max_rows..=max_rows {
        let hy = (row as f64) * dy;
        if hy.abs() < pitch * 0.65 {
            continue;
        }
        let x_shift = if is_tri && row.rem_euclid(2) == 1 {
            pitch * 0.5
        } else {
            0.0
        };
        for col in -max_cols..=max_cols {
            if drawn_holes >= 220 {
                break;
            }
            let hx = (col as f64) * pitch + x_shift;
            if hx.hypot(hy) + hole_r <= r_otl {
                sheet.add_circle("PV_OUTLINE", cx + hx, cy + hy, hole_r);
                drawn_holes += 1;
            }
        }
    }

    let groove_w = if ts_meta.tubesheet_groove_width_mm > 2.0 {
        ts_meta.tubesheet_groove_width_mm
    } else {
        tol.map_or(12.0, |t| t.partition_groove_width_mm)
    };
    let groove_d = if ts_meta.tubesheet_groove_depth_mm > 1.0 {
        ts_meta.tubesheet_groove_depth_mm
    } else {
        tol.map_or(5.0, |t| t.partition_groove_depth_mm)
    };
    let groove_half = (groove_w * 0.5).max(5.0);
    sheet.add_line(
        "PV_HIDDEN",
        cx - r_otl,
        cy + groove_half,
        cx + r_otl,
        cy + groove_half,
    );
    sheet.add_line(
        "PV_HIDDEN",
        cx - r_otl,
        cy - groove_half,
        cx + r_otl,
        cy - groove_half,
    );

    sheet.add_horizontal_dim(
        cx - r_out,
        cx + r_out,
        cy - r_out,
        cy - r_out - 14.0 * scale,
        th,
        format!("Φ{od_mm:.0}"),
    );
    sheet.add_horizontal_dim(
        cx - r_otl,
        cx + r_otl,
        cy + r_out,
        cy + r_out + 12.0 * scale,
        th * 0.9,
        format!("布管限定圆 DL=Φ{:.0}", r_otl * 2.0),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - r_out - 24.0 * scale,
        th * 1.1,
        0.0,
        TextAlign::Center,
        if adj_bolts.is_some() {
            "管板正视图（兼作法兰螺栓孔 · 布管与分程槽）"
        } else {
            "管板正视图（布管与分程槽）"
        },
    );

    let sx = ix0 + (ix1 - ix0) * 0.72;
    let sy_bot = cy - r_out;
    let vis_thk = thickness_mm.max(30.0);
    sheet.add_rect("PV_OUTLINE", sx, sy_bot, vis_thk, od_mm);
    sheet.add_line(
        "PV_CENTER",
        sx - 12.0 * scale,
        cy,
        sx + vis_thk + 12.0 * scale,
        cy,
    );
    let step_d = groove_d.clamp(4.0, 12.0);
    sheet.add_line(
        "PV_OUTLINE",
        sx + step_d,
        sy_bot,
        sx + step_d,
        sy_bot + od_mm * 0.08,
    );
    sheet.add_line(
        "PV_OUTLINE",
        sx + step_d,
        sy_bot + od_mm * 0.92,
        sx + step_d,
        sy_bot + od_mm,
    );
    sheet.add_rect("PV_HIDDEN", sx, cy - groove_half, step_d, groove_half * 2.0);
    sheet.add_horizontal_dim(
        sx,
        sx + vis_thk,
        sy_bot,
        sy_bot - 14.0 * scale,
        th,
        format!("δ={thickness_mm:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        sx + vis_thk * 0.5,
        sy_bot - 24.0 * scale,
        th * 1.1,
        0.0,
        TextAlign::Center,
        "A-A 剖视图",
    );

    let groove_area_mm2 = (r_otl * 2.0) * groove_w;
    let grade_lbl = match grade {
        TubeBundleGrade::GradeI => "I级",
        TubeBundleGrade::GradeII => "II级",
    };
    let notes = if let Some(t) = tol {
        vec![
            format!(
                "换热管孔径 Φ{:.2} (+{:.2}/0)（GB/T 151-2014 {grade_lbl}管束），孔内壁粗糙度 Ra≤12.5μm，严禁纵向划痕。",
                t.tubesheet_hole_dia_mm, t.tubesheet_hole_upper_tol_mm
            ),
            format!(
                "管心距 t={pitch:.1}mm，96% 孔桥宽≥{:.2}mm，4% 允许最小孔桥≥{:.2}mm；隔板槽两侧相邻管距 sn={:.0}mm。",
                t.min_ligament_96pct_mm, t.min_ligament_4pct_mm, t.partition_adjacent_pitch_mm
            ),
            format!(
                "密封面及分程隔板槽底面 Ra3.2，槽宽 {groove_w:.0}mm×槽深 {groove_d:.0}mm（槽面积 Ad≈{groove_area_mm2:.0}mm²），倒角 2×45°。"
            ),
            "管板锻件按 NB/T 47008-2017 III级供货，100% UT 检测按 NB/T 47013.3-2023 I级合格。"
                .to_string(),
        ]
    } else {
        vec![
            format!(
                "换热管孔径 Φ{:.1} H12（GB/T 151-2014 表 21），孔内壁表面粗糙度 Ra≤12.5μm，胀接区严禁有纵向划痕。",
                tube_od + 0.3
            ),
            format!(
                "管中心距 t={pitch:.1}mm，管孔中心距允许偏差 ±0.5mm，任意两孔中心距偏差 ≤1.0mm。"
            ),
            "密封面及分程隔板槽底面表面粗糙度 Ra3.2，槽深 5mm，倒角 2×45°。".to_string(),
            "管板锻件按 NB/T 47008-2017 III级供货，100% UT 检测按 NB/T 47013.3-2023 I级合格。"
                .to_string(),
        ]
    };
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 38.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 1B. 折流板零件制造图（A3：单弓形切口正视图 + GB/T 151-2014 外径下偏差/管孔公差/最小厚度）
#[allow(clippy::too_many_arguments)]
fn build_baffle_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    shell_di_mm: f64,
    tube_od_mm: f64,
    pitch_mm: f64,
    cut_ratio: f64,
    unsupported_span_mm: f64,
    baffle_count: u32,
) -> DrawingSheet {
    let tol = gb151_hx_tolerance_summary(
        shell_di_mm,
        tube_od_mm,
        pitch_mm,
        unsupported_span_mm,
        TubeBundleGrade::GradeII,
    );
    let baffle_od = tol.map_or((shell_di_mm - 4.0).max(100.0), |t| t.baffle_od_mm);
    let od_tol = tol.map_or(0.8, |t| t.baffle_od_lower_tol_mm);
    let min_thk = tol.map_or(6.0, |t| t.baffle_min_thickness_mm);
    let hole_d = tol.map_or(tube_od_mm + 0.6, |t| t.baffle_hole_dia_mm);
    let hole_tol = tol.map_or(0.4, |t| t.baffle_hole_upper_tol_mm);
    let cut = cut_ratio.clamp(0.15, 0.45);
    let r = baffle_od * 0.5;
    let y_cut = r * (1.0 - 2.0 * cut);
    let half_chord = (r * r - y_cut * y_cut).max(0.0).sqrt();

    let scale = (baffle_od / 170.0).clamp(2.0, 20.0).ceil();
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        PaperSize::A3,
        scale,
        doc,
        part_no,
        &format!("{part_name} (折流板零件图)"),
        material,
        baffle_count,
        "GB/T 151-2014",
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.44;
    let cy = iy0 + (iy1 - iy0) * 0.58;

    let alpha_deg = (y_cut / r).clamp(-1.0, 1.0).asin().to_degrees();
    sheet.add_arc(
        "PV_OUTLINE",
        cx,
        cy,
        r,
        180.0 - alpha_deg,
        360.0 + alpha_deg,
    );
    sheet.add_line(
        "PV_OUTLINE",
        cx - half_chord,
        cy + y_cut,
        cx + half_chord,
        cy + y_cut,
    );
    sheet.add_line("PV_CENTER", cx - r * 1.12, cy, cx + r * 1.12, cy);
    sheet.add_line("PV_CENTER", cx, cy - r * 1.12, cx, cy + r * 1.12);
    sheet.add_circle("PV_OUTLINE", cx, cy - r * 0.88, 10.0);

    sheet.add_horizontal_dim(
        cx - r,
        cx + r,
        cy - r,
        cy - r - 14.0 * scale,
        th,
        format!("Φ{baffle_od:.1} (0/-{od_tol:.1})"),
    );
    sheet.add_vertical_dim(
        cy - r,
        cy + y_cut,
        cx + r,
        cx + r + 16.0 * scale,
        th,
        format!("保留高 H={:.1} (切口 {:.0}%)", r + y_cut, cut * 100.0),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - r - 24.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!("单弓形折流板  厚 δ={min_thk:.0}mm  共 {baffle_count} 块"),
    );

    let notes = vec![
        format!(
            "折流板外径 Φ{baffle_od:.1} (0/-{od_tol:.1})mm，最小板厚 δ≥{min_thk:.0}mm（GB/T 151-2014 6.8.2）。"
        ),
        format!(
            "折流板管孔 Φ{hole_d:.2} (+{hole_tol:.2}/0)mm，两面孔口倒角 1×45° 去毛刺，严禁划伤换热管。"
        ),
        "卧式/立式折流板最低处按图开设排液孔（Φ20），相邻折流板切口 180° 交替组装。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 36.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 1C. 管箱分程隔板下料图（A3：贴合 2:1 椭圆封头弧段 + 直筒段轮廓下料图）
#[allow(clippy::too_many_arguments)]
fn build_pass_partition_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    channel_di_mm: f64,
    straight_len_mm: f64,
    thickness_mm: f64,
) -> DrawingSheet {
    let w = (channel_di_mm - 4.0).max(160.0);
    let dome_h = (channel_di_mm * 0.25 - 2.0).max(40.0);
    let total_h = straight_len_mm + dome_h;
    let scale = (total_h.max(w) / 170.0).clamp(2.0, 20.0).ceil();
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        PaperSize::A3,
        scale,
        doc,
        part_no,
        &format!("{part_name} (分程隔板下料图)"),
        material,
        1,
        "GB/T 151-2014",
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.45;
    let base_y = iy0 + (iy1 - iy0) * 0.36;
    let half_w = w * 0.5;

    let mut pts = Vec::with_capacity(36);
    pts.push((cx - half_w, base_y + total_h));
    pts.push((cx - half_w, base_y + dome_h));
    for i in 0..=28 {
        let theta = PI + (i as f64 / 28.0) * PI;
        pts.push((
            cx + half_w * theta.cos(),
            base_y + dome_h + dome_h * theta.sin(),
        ));
    }
    pts.push((cx + half_w, base_y + total_h));
    pts.push((cx - half_w, base_y + total_h));
    sheet.add_polyline("PV_OUTLINE", pts, false);
    sheet.add_line(
        "PV_CENTER",
        cx,
        base_y - 12.0 * scale,
        cx,
        base_y + total_h + 12.0 * scale,
    );
    sheet.add_horizontal_dim(
        cx - half_w,
        cx + half_w,
        base_y + total_h,
        base_y + total_h + 12.0 * scale,
        th,
        format!("宽 W={w:.0}"),
    );
    sheet.add_vertical_dim(
        base_y,
        base_y + total_h,
        cx - half_w,
        cx - half_w - 16.0 * scale,
        th,
        format!("总长 L={total_h:.0} (弧高{dome_h:.0}+直段{straight_len_mm:.0})"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - 18.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!("分程隔板展开轮廓  板厚 δ={thickness_mm:.0}mm"),
    );

    let notes = vec![
        format!(
            "分程隔板按管箱内径 Di={channel_di_mm:.0}mm 与 2:1 椭圆封头内壁配作下料，板厚 δ={thickness_mm:.0}mm。"
        ),
        "隔板与管箱内壁采用双面连续角焊，焊脚 K≥0.7δ；密封端面与管箱法兰密封面加工平齐（Ra3.2）。"
            .to_string(),
        "下料后检查平面度 ≤2mm，焊后按管箱压力进行渗透检测（PT）合格。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 36.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 2A. 卧式鞍式支座部件图（A2：主视图 + 侧视图 + 底板螺栓孔投影）
#[allow(clippy::too_many_arguments)]
fn build_saddle_support_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    vessel_od_mm: f64,
    center_height_mm: f64,
    width_mm: f64,
    saddle_angle_deg: f64,
) -> DrawingSheet {
    let span = vessel_od_mm.max(center_height_mm * 1.4).max(800.0);
    let scale = (span / 180.0).clamp(2.0, 25.0).ceil();
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        PaperSize::A2,
        scale,
        doc,
        part_no,
        &format!("{part_name} (鞍式支座部件图)"),
        material,
        2,
        "NB/T 47065.1-2018",
    );
    let th = 3.2 * scale;
    let r = vessel_od_mm * 0.5;
    let base_w = vessel_od_mm * 0.85;
    let base_y = iy0 + (iy1 - iy0) * 0.42;

    // 左上：鞍座主视图（弧形托座 + 腹板 + 底板 + 筋板）
    let cx = ix0 + (ix1 - ix0) * 0.28;
    let cy_shell = base_y + center_height_mm;
    let half_ang = (saddle_angle_deg.clamp(120.0, 150.0)) * 0.5;
    sheet.add_arc(
        "PV_OUTLINE",
        cx,
        cy_shell,
        r,
        270.0 - half_ang,
        270.0 + half_ang,
    );
    sheet.add_arc(
        "PV_OUTLINE",
        cx,
        cy_shell,
        r + 12.0,
        270.0 - half_ang,
        270.0 + half_ang,
    );
    let leg_top_y = cy_shell - r * half_ang.to_radians().cos();
    sheet.add_rect("PV_OUTLINE", cx - base_w * 0.5, base_y, base_w, 20.0);
    sheet.add_line(
        "PV_OUTLINE",
        cx - base_w * 0.46,
        base_y + 20.0,
        cx - base_w * 0.46,
        leg_top_y,
    );
    sheet.add_line(
        "PV_OUTLINE",
        cx + base_w * 0.46,
        base_y + 20.0,
        cx + base_w * 0.46,
        leg_top_y,
    );
    sheet.add_line(
        "PV_CENTER",
        cx,
        base_y - 20.0 * scale,
        cx,
        cy_shell + 10.0 * scale,
    );
    sheet.add_horizontal_dim(
        cx - base_w * 0.5,
        cx + base_w * 0.5,
        base_y,
        base_y - 14.0 * scale,
        th,
        format!("B={base_w:.0}"),
    );
    sheet.add_vertical_dim(
        base_y,
        cy_shell,
        cx - base_w * 0.5,
        cx - base_w * 0.5 - 16.0 * scale,
        th,
        format!("H={center_height_mm:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - 24.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        "鞍座主视图",
    );

    // 右上：鞍座侧视图（宽 W + 腹板 + 垫板）
    let sx = ix0 + (ix1 - ix0) * 0.72;
    let w_eff = width_mm.max(180.0);
    let h_side = (center_height_mm - r).max(160.0);
    sheet.add_rect("PV_OUTLINE", sx - w_eff * 0.5, base_y, w_eff, 20.0);
    sheet.add_rect(
        "PV_OUTLINE",
        sx - w_eff * 0.42,
        base_y + 20.0,
        w_eff * 0.84,
        h_side,
    );
    sheet.add_rect(
        "PV_OUTLINE",
        sx - w_eff * 0.55,
        base_y + 20.0 + h_side,
        w_eff * 1.1,
        12.0,
    );
    sheet.add_horizontal_dim(
        sx - w_eff * 0.5,
        sx + w_eff * 0.5,
        base_y,
        base_y - 14.0 * scale,
        th,
        format!("W={w_eff:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        sx,
        base_y - 24.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        "鞍座侧视图",
    );

    // 左下：底板地脚螺栓孔投影（左固定圆孔 + 右滑动长圆孔）
    let py = iy0 + 48.0 * scale;
    let ph = w_eff.min(base_w * 0.32);
    sheet.add_rect("PV_OUTLINE", cx - base_w * 0.5, py, base_w, ph);
    let mid_py = py + ph * 0.5;
    sheet.add_line(
        "PV_CENTER",
        cx - base_w * 0.55,
        mid_py,
        cx + base_w * 0.55,
        mid_py,
    );
    let bolt_r = (ph * 0.14).clamp(14.0, 26.0);
    // 固定端圆孔
    sheet.add_circle("PV_OUTLINE", cx - base_w * 0.36, mid_py, bolt_r);
    // 滑动端长圆孔
    let slx = cx + base_w * 0.36;
    let slot_half = bolt_r * 1.5;
    sheet.add_arc("PV_OUTLINE", slx - slot_half, mid_py, bolt_r, 90.0, 270.0);
    sheet.add_arc("PV_OUTLINE", slx + slot_half, mid_py, bolt_r, 270.0, 90.0);
    sheet.add_line(
        "PV_OUTLINE",
        slx - slot_half,
        mid_py + bolt_r,
        slx + slot_half,
        mid_py + bolt_r,
    );
    sheet.add_line(
        "PV_OUTLINE",
        slx - slot_half,
        mid_py - bolt_r,
        slx + slot_half,
        mid_py - bolt_r,
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        py - 8.0 * scale,
        th * 0.95,
        0.0,
        TextAlign::Center,
        "底板仰视图（左固定圆孔 / 右滑动长圆孔）",
    );

    let notes = vec![
        format!(
            "鞍座包角 {saddle_angle_deg:.0}°，弧形垫板与筒体贴合间隙 ≤2mm，周边连续角焊 K=0.7δp。"
        ),
        "弧形垫板最低处开 M10×1 检漏信号孔，水压试验合格后以耐候腻子封堵。".to_string(),
        "一端为固定支座（圆孔），另一端为滑动支座（长圆孔），安装时滑动端地脚螺母留 2~3mm 间隙。"
            .to_string(),
        "垫板与筒体焊缝 100% MT/PT 检测，按 NB/T 47013.4/.5-2023 I级合格。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 34.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 2B. 立式支腿/耳座部件图（A3）
#[allow(clippy::too_many_arguments)]
fn build_vertical_support_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    std_label: &str,
    height_mm: f64,
    width_mm: f64,
    count: u32,
) -> DrawingSheet {
    let span = height_mm.max(width_mm * 2.0).max(400.0);
    let scale = (span / 160.0).clamp(2.0, 15.0).ceil();
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        PaperSize::A3,
        scale,
        doc,
        part_no,
        &format!("{part_name} (支座部件图)"),
        material,
        count,
        std_label,
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.28;
    let base_y = iy0 + (iy1 - iy0) * 0.36;
    let w = width_mm.max(100.0);
    let h = height_mm.max(220.0);

    // 主视图（支腿/耳座本体 + 底板 + 补强垫板）
    sheet.add_rect("PV_OUTLINE", cx - w * 0.5, base_y + 18.0, w, h - 18.0);
    sheet.add_rect("PV_OUTLINE", cx - w * 0.8, base_y, w * 1.6, 18.0);
    sheet.add_rect(
        "PV_HIDDEN",
        cx - w * 0.7,
        base_y + h * 0.55,
        w * 1.4,
        h * 0.45,
    );
    sheet.add_line(
        "PV_CENTER",
        cx,
        base_y - 12.0 * scale,
        cx,
        base_y + h + 12.0 * scale,
    );
    sheet.add_vertical_dim(
        base_y,
        base_y + h,
        cx - w * 0.8,
        cx - w * 0.8 - 14.0 * scale,
        th,
        format!("H={h:.0}"),
    );
    sheet.add_horizontal_dim(
        cx - w * 0.8,
        cx + w * 0.8,
        base_y,
        base_y - 12.0 * scale,
        th,
        format!("B={:.0}", w * 1.6),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - 22.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        "支座主视图",
    );

    // 右侧：底板俯视图 + 螺栓孔
    let rx = ix0 + (ix1 - ix0) * 0.68;
    let ry = base_y + h * 0.25;
    let bp_w = w * 1.6;
    let bp_h = w * 1.2;
    sheet.add_rect("PV_OUTLINE", rx - bp_w * 0.5, ry, bp_w, bp_h);
    sheet.add_circle(
        "PV_OUTLINE",
        rx,
        ry + bp_h * 0.5,
        (w * 0.14).clamp(12.0, 22.0),
    );
    sheet.add_line(
        "PV_CENTER",
        rx - bp_w * 0.6,
        ry + bp_h * 0.5,
        rx + bp_w * 0.6,
        ry + bp_h * 0.5,
    );
    sheet.add_line(
        "PV_CENTER",
        rx,
        ry - 10.0 * scale,
        rx,
        ry + bp_h + 10.0 * scale,
    );
    sheet.add_text(
        "PV_TEXT",
        rx,
        ry - 14.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        "底板螺栓孔视图",
    );

    let notes = vec![
        format!("共 {count} 件均布安装，底板水平度偏差 ≤2mm，安装高度偏差 ±3mm。"),
        "补强垫板与壳体连续角焊 K=0.7δp，垫板下部开 M10×1 试漏孔。".to_string(),
        "支座与壳体角焊缝 100% MT/PT 检测，按 NB/T 47013 I级合格。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 36.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 3. 法兰 / 人孔部件图（A3：螺栓孔均布正视图 + 半剖密封面图）
#[allow(clippy::too_many_arguments)]
fn build_flange_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    id_mm: f64,
    od_mm: f64,
    thickness_mm: f64,
    facing: &str,
    std_ref: &str,
) -> DrawingSheet {
    let scale = (od_mm / 160.0).clamp(2.0, 20.0).ceil();
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        PaperSize::A3,
        scale,
        doc,
        part_no,
        &format!("{part_name} (部件图)"),
        material,
        1,
        std_ref,
    );
    let th = 3.0 * scale;
    let r_out = od_mm * 0.5;
    let r_in = (id_mm * 0.5).min(r_out * 0.78);
    let r_bcd = (r_out + r_in) * 0.54;
    let r_rf = r_in + (r_bcd - r_in) * 0.62;
    let bolt_count = if od_mm >= 900.0 {
        24
    } else if od_mm >= 550.0 {
        16
    } else {
        12
    };
    let bolt_r = ((r_out - r_bcd) * 0.28).clamp(9.0, 18.0);

    // 左侧正视图
    let cx = ix0 + (ix1 - ix0) * 0.28;
    let cy = iy0 + (iy1 - iy0) * 0.58;
    sheet.add_circle("PV_OUTLINE", cx, cy, r_out);
    sheet.add_circle("PV_CENTER", cx, cy, r_bcd);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_rf);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_in);
    sheet.add_line("PV_CENTER", cx - r_out * 1.1, cy, cx + r_out * 1.1, cy);
    sheet.add_line("PV_CENTER", cx, cy - r_out * 1.1, cx, cy + r_out * 1.1);
    for k in 0..bolt_count {
        let ang = ((k as f64) + 0.5) * (2.0 * PI / (bolt_count as f64));
        sheet.add_circle(
            "PV_OUTLINE",
            cx + r_bcd * ang.cos(),
            cy + r_bcd * ang.sin(),
            bolt_r,
        );
    }
    sheet.add_horizontal_dim(
        cx - r_out,
        cx + r_out,
        cy - r_out,
        cy - r_out - 12.0 * scale,
        th,
        format!("D=Φ{od_mm:.0}"),
    );
    sheet.add_horizontal_dim(
        cx - r_bcd,
        cx + r_bcd,
        cy + r_out,
        cy + r_out + 10.0 * scale,
        th * 0.9,
        format!(
            "BCD=Φ{:.0} ({bolt_count}×Φ{:.0})",
            r_bcd * 2.0,
            bolt_r * 2.0
        ),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy - r_out - 22.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        "法兰正视图",
    );

    // 右侧全剖截面图
    let sx = ix0 + (ix1 - ix0) * 0.70;
    let flg_t = thickness_mm.max(24.0);
    let rf_h = (flg_t * 0.12).clamp(2.0, 5.0);
    // 上下法兰实体截面
    sheet.add_rect("PV_OUTLINE", sx, cy + r_in, flg_t, r_out - r_in);
    sheet.add_rect("PV_OUTLINE", sx, cy - r_out, flg_t, r_out - r_in);
    // 突面密封台
    sheet.add_rect("PV_OUTLINE", sx - rf_h, cy + r_in, rf_h, r_rf - r_in);
    sheet.add_rect("PV_OUTLINE", sx - rf_h, cy - r_rf, rf_h, r_rf - r_in);
    sheet.add_line(
        "PV_CENTER",
        sx - 14.0 * scale,
        cy,
        sx + flg_t + 14.0 * scale,
        cy,
    );
    sheet.add_horizontal_dim(
        sx,
        sx + flg_t,
        cy - r_out,
        cy - r_out - 12.0 * scale,
        th,
        format!("C={flg_t:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        sx + flg_t * 0.5,
        cy - r_out - 22.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        format!("剖视图 ({facing} 密封面)"),
    );

    let notes = vec![
        format!("密封面型式 {facing}，表面粗糙度 Ra3.2~6.3μm，严禁存在径向沟槽或划痕。"),
        format!("螺栓孔均布跨主轴中心线对称布置，共 {bolt_count} 孔，位置度 Φ1.0mm。"),
        "锻件按 NB/T 47008-2017 II/III级供货，100% UT 检验合格。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 36.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 3B. 人孔 / 手孔成套部件详图，仅在标准表存在精确规格时输出尺寸图
#[allow(clippy::too_many_arguments)]
fn build_manhole_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    is_handhole: bool,
    dn_mm: f64,
    pn_mpa: f64,
    has_repad: bool,
    mh_std_hint: &str,
    mh_face_hint: &str,
    flange_face_fallback: &str,
    open_dir: &str,
    custom_h1_mm: f64,
) -> DrawingSheet {
    let std_opt = if mh_std_hint.trim().is_empty() {
        None
    } else {
        Some(mh_std_hint.trim())
    };
    let face_opt = if !mh_face_hint.trim().is_empty() {
        Some(mh_face_hint.trim())
    } else if !flange_face_fallback.trim().is_empty() {
        Some(flange_face_fallback.trim())
    } else {
        None
    };
    let requested_dn = dn_mm.round().max(100.0) as u32;
    let candidate = StandardsCatalog::find_manhole_handhole_exact(
        is_handhole,
        std_opt,
        face_opt,
        requested_dn,
        pn_mpa,
    );
    let rec = candidate.filter(|r| {
        r.dn_mm == requested_dn
            && (r.pn_mpa - pn_mpa).abs() <= 1e-6
            && std_opt.is_none_or(|standard| {
                r.standard.contains(standard) || r.series_code.eq_ignore_ascii_case(standard)
            })
            && face_opt.is_none_or(|facing| r.facing.eq_ignore_ascii_case(facing))
    });
    let Some(rec) = rec else {
        let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
            PaperSize::A3,
            1.0,
            doc,
            part_no,
            &format!("{part_name} (尺寸待定)"),
            material,
            1,
            "标准规格未匹配",
        );
        let text_x = (ix0 + ix1) * 0.5;
        let text_y = iy0 + (iy1 - iy0) * 0.68;
        sheet.add_text(
            "PV_TEXT",
            text_x,
            text_y,
            5.0,
            0.0,
            TextAlign::Center,
            format!(
                "未收录标准尺寸：{} DN{} PN{:.3}MPa",
                if mh_std_hint.trim().is_empty() {
                    "未指定标准"
                } else {
                    mh_std_hint.trim()
                },
                requested_dn,
                pn_mpa
            ),
        );
        sheet.add_text(
            "PV_TEXT",
            text_x,
            text_y - 12.0,
            5.0,
            0.0,
            TextAlign::Center,
            "尺寸未定，本图不可用于制造",
        );
        return sheet;
    };

    let std_ref = rec.standard;
    let mech = rec.open_mechanism;
    let facing = rec.facing;
    let od_mm = rec.flange_od_mm;
    let bcd_mm = rec.bolt_circle_mm;
    let bolt_count = rec.bolt_count.clamp(6, 28);
    let bolt_hole_mm = rec.bolt_hole_dia_mm;
    let bolt_spec = rec.bolt_spec;
    let bolt_len_mm = rec.bolt_length_mm;
    let flg_thk = rec.flange_thk_mm.max(16.0);
    let cover_thk = rec.cover_thk_mm.max(14.0);
    let h1_mm = if custom_h1_mm > 50.0 {
        custom_h1_mm
    } else {
        rec.total_height_mm
    };
    let h3_arm_mm = rec.h3_arm_mm;
    let h4_face_mm = rec.h4_face_mm;
    let neck_thk = rec.neck_thk_mm.max(6.0);
    let repad_od = rec.repad_od_mm;
    let gasket_std = rec.gasket_std;
    let mass_kg = rec.mass_kg;

    // 标准表 h3_arm_mm 为从壳体基线至吊臂顶端的外廓总高 H3（应大于 H1）
    let h3_total_mm = if h3_arm_mm > h1_mm + 20.0 {
        h3_arm_mm
    } else {
        0.0
    };
    let span = od_mm
        .max(h3_total_mm.max(h1_mm + cover_thk + 120.0))
        .max(420.0);
    let scale = (span / 150.0).clamp(2.0, 15.0).ceil();
    let kind_lbl = if is_handhole {
        "手孔部件详图"
    } else {
        "人孔部件详图"
    };
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        PaperSize::A3,
        scale,
        doc,
        part_no,
        &format!("{part_name} ({kind_lbl})"),
        material,
        1,
        std_ref,
    );
    let th = 3.0 * scale;
    let r_out = od_mm * 0.5;
    let r_in = (dn_mm * 0.5).min(r_out * 0.78);
    let r_neck_o = (r_in + neck_thk).min(r_out * 0.84);
    let r_bcd = (bcd_mm * 0.5).clamp(r_neck_o + 10.0, r_out - 14.0);
    let r_rf = (r_in + (r_bcd - r_in) * 0.62).max(r_neck_o + 4.0);

    // 左侧：主视图（筒体基线 + 补强圈 + 接管/锥颈 + 法兰 + 密封台阶 + 盲盖 + 1:1 启闭机构）
    let cx = ix0 + (ix1 - ix0) * 0.28;
    let base_y = iy0 + (iy1 - iy0) * 0.34;
    let shell_span = r_out * 1.25;
    sheet.add_line(
        "PV_OUTLINE",
        cx - shell_span,
        base_y,
        cx + shell_span,
        base_y,
    );
    if has_repad || repad_od > 1.0 {
        let rp_r = (if repad_od > 1.0 {
            repad_od * 0.5
        } else {
            r_out * 1.05
        })
        .min(shell_span * 0.95);
        let rp_t = rec.repad_thk_mm.max(8.0);
        sheet.add_rect("PV_OUTLINE", cx - rp_r, base_y, rp_r - r_neck_o, rp_t);
        sheet.add_rect("PV_OUTLINE", cx + r_neck_o, base_y, rp_r - r_neck_o, rp_t);
    }

    let flg_top_y = base_y + h1_mm;
    let flg_bot_y = flg_top_y - flg_thk;
    let hub_h = (h4_face_mm - flg_thk).clamp(0.0, (flg_bot_y - base_y) * 0.55);
    let hub_bot_y = flg_bot_y - hub_h;
    let r_hub_top = (r_neck_o + hub_h * 0.28).min(r_bcd - 12.0);

    sheet.add_line(
        "PV_OUTLINE",
        cx - r_neck_o,
        base_y,
        cx - r_neck_o,
        hub_bot_y,
    );
    sheet.add_line(
        "PV_OUTLINE",
        cx + r_neck_o,
        base_y,
        cx + r_neck_o,
        hub_bot_y,
    );
    if hub_h > 2.0 {
        sheet.add_line(
            "PV_OUTLINE",
            cx - r_neck_o,
            hub_bot_y,
            cx - r_hub_top,
            flg_bot_y,
        );
        sheet.add_line(
            "PV_OUTLINE",
            cx + r_neck_o,
            hub_bot_y,
            cx + r_hub_top,
            flg_bot_y,
        );
    }
    sheet.add_line("PV_HIDDEN", cx - r_in, base_y, cx - r_in, flg_top_y);
    sheet.add_line("PV_HIDDEN", cx + r_in, base_y, cx + r_in, flg_top_y);

    sheet.add_rect("PV_OUTLINE", cx - r_out, flg_bot_y, od_mm, flg_thk);
    let rf_h = if facing.eq_ignore_ascii_case("FF") {
        0.0
    } else {
        4.0
    };
    if rf_h > 0.0 {
        sheet.add_rect("PV_WELD", cx - r_rf, flg_top_y, r_rf * 2.0, rf_h);
    }
    let cover_bot_y = flg_top_y + rf_h;
    let cover_top_y = cover_bot_y + cover_thk;
    sheet.add_rect("PV_OUTLINE", cx - r_out, cover_bot_y, od_mm, cover_thk);

    for s in [-1.0_f64, 1.0_f64] {
        let bx = cx + s * r_bcd;
        sheet.add_line("PV_CENTER", bx, flg_bot_y - 18.0, bx, cover_top_y + 22.0);
    }
    let dir_sign = if open_dir.contains("左") {
        -1.0_f64
    } else {
        1.0_f64
    };
    let is_davit = mech.contains("吊盖") || mech.contains("吊柱");
    let is_handwheel = mech.contains("快开") || mech.contains("手轮");
    let is_atm_blind = mech.contains("常压") && !is_handwheel;
    let davit_arm_y = if h3_total_mm > 0.0 {
        (base_y + h3_total_mm).max(cover_top_y + 75.0)
    } else {
        cover_top_y + 115.0
    };
    let center_top_y = if is_davit {
        davit_arm_y + 20.0
    } else if is_handwheel {
        cover_top_y + 105.0
    } else {
        cover_top_y + 52.0
    };
    sheet.add_line(
        "PV_CENTER",
        cx,
        base_y - 18.0 * scale,
        cx,
        center_top_y + 14.0 * scale,
    );

    if is_davit {
        let sleeve_x = cx + dir_sign * (r_out + 24.0);
        let arm_y = davit_arm_y;
        sheet.add_rect("PV_OUTLINE", sleeve_x - 16.0, flg_bot_y - 45.0, 32.0, 95.0);
        sheet.add_polyline(
            "PV_OUTLINE",
            vec![
                (cx + dir_sign * r_neck_o, flg_bot_y - 45.0),
                (sleeve_x - dir_sign * 16.0, flg_bot_y - 45.0),
                (sleeve_x - dir_sign * 16.0, flg_bot_y),
            ],
            false,
        );
        sheet.add_polyline(
            "PV_WELD",
            vec![
                (sleeve_x, flg_bot_y + 50.0),
                (sleeve_x, arm_y),
                (cx, arm_y),
                (cx, cover_top_y),
            ],
            false,
        );
        sheet.add_rect("PV_OUTLINE", cx - 14.0, arm_y + 2.0, 28.0, 14.0);
        for s in [-1.0_f64, 1.0_f64] {
            let hx = cx + s * (r_in * 0.62);
            sheet.add_polyline(
                "PV_OUTLINE",
                vec![
                    (hx - 18.0, cover_top_y),
                    (hx - 18.0, cover_top_y + 28.0),
                    (hx + 18.0, cover_top_y + 28.0),
                    (hx + 18.0, cover_top_y),
                ],
                false,
            );
        }
    } else if is_handwheel {
        let hw_y = cover_top_y + 85.0;
        sheet.add_rect("PV_OUTLINE", cx - 10.0, cover_top_y, 20.0, 85.0);
        sheet.add_rect("PV_WELD", cx - r_in * 0.55, hw_y, r_in * 1.1, 16.0);
        let hx = cx + dir_sign * (r_out + 18.0);
        sheet.add_rect(
            "PV_OUTLINE",
            hx - 12.0,
            flg_bot_y,
            24.0,
            flg_thk + rf_h + cover_thk,
        );
    } else if is_atm_blind {
        for s in [-1.0_f64, 1.0_f64] {
            let hx = cx + s * (r_in * 0.55);
            sheet.add_polyline(
                "PV_WELD",
                vec![
                    (hx - 24.0, cover_top_y),
                    (hx - 24.0, cover_top_y + 36.0),
                    (hx + 24.0, cover_top_y + 36.0),
                    (hx + 24.0, cover_top_y),
                ],
                false,
            );
        }
    } else {
        let hx = cx + dir_sign * (r_out + 22.0);
        sheet.add_rect(
            "PV_OUTLINE",
            hx - 14.0,
            flg_bot_y - 8.0,
            28.0,
            flg_thk + rf_h + cover_thk + 16.0,
        );
        sheet.add_line(
            "PV_WELD",
            cx + dir_sign * r_out,
            cover_bot_y + cover_thk * 0.5,
            hx,
            cover_bot_y + cover_thk * 0.5,
        );
        sheet.add_line("PV_CENTER", hx, flg_bot_y - 22.0, hx, cover_top_y + 26.0);
        let ux = cx - dir_sign * (r_in * 0.62);
        sheet.add_polyline(
            "PV_OUTLINE",
            vec![
                (ux - 22.0, cover_top_y),
                (ux - 22.0, cover_top_y + 34.0),
                (ux + 22.0, cover_top_y + 34.0),
                (ux + 22.0, cover_top_y),
            ],
            false,
        );
    }

    let requests_oblong = std_ref.contains("21526") || mech.contains("长圆");
    let requested_dn = dn_mm.round().max(0.0) as u32;
    let oblong_b_in = if requests_oblong && (dn_mm - f64::from(requested_dn)).abs() < 1e-6 {
        oblong_manhole_short_axis_mm(requested_dn).map(f64::from)
    } else {
        None
    };
    let is_oblong = oblong_b_in.is_some();
    let oblong_b_in = oblong_b_in.unwrap_or(dn_mm);
    let oblong_half_flat = if is_oblong {
        ((dn_mm - oblong_b_in) * 0.5).max(30.0)
    } else {
        0.0
    };
    let dim_d_lbl = if is_oblong {
        format!(
            "A×B={od_mm:.0}×{:.0} ({dn_mm:.0}×{oblong_b_in:.0})",
            (od_mm - 2.0 * oblong_half_flat).max(oblong_b_in + 60.0)
        )
    } else {
        format!("D=Φ{od_mm:.0} (DN{dn_mm:.0})")
    };

    sheet.add_horizontal_dim(
        cx - r_out,
        cx + r_out,
        base_y,
        base_y - 14.0 * scale,
        th,
        dim_d_lbl,
    );
    sheet.add_vertical_dim(
        base_y,
        flg_top_y,
        cx - r_out,
        cx - r_out - 16.0 * scale,
        th,
        format!("H1={h1_mm:.0}"),
    );
    if is_davit && h3_total_mm > 0.0 {
        sheet.add_vertical_dim(
            base_y,
            davit_arm_y,
            cx + r_out,
            cx + r_out + 20.0 * scale,
            th * 0.9,
            format!("H3={h3_total_mm:.0}"),
        );
    }
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - 24.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        format!("主视图 ({mech} · {facing} · H4={h4_face_mm:.0})"),
    );

    // 右侧：俯视图（圆形或 HG/T 21526 长圆跑道型外廓 + BCD 均布螺栓孔 + 吊臂/转轴投影）
    let rx = ix0 + (ix1 - ix0) * 0.72;
    let ry = iy0 + (iy1 - iy0) * 0.56;
    let bolt_r = (bolt_hole_mm * 0.5).clamp(7.0, 18.0);
    if is_oblong {
        let hf = oblong_half_flat;
        let ob_r_out = (r_out - hf).max(oblong_b_in * 0.5 + 24.0);
        let ob_r_in = oblong_b_in * 0.5;
        let ob_r_bcd = (r_bcd - hf).clamp(ob_r_in + 14.0, ob_r_out - 14.0);
        let ob_r_rf = (ob_r_in + (ob_r_bcd - ob_r_in) * 0.62).max(ob_r_in + 10.0);

        let add_racetrack = |s: &mut DrawingSheet, layer: &'static str, r: f64| {
            s.add_arc(layer, rx, ry + hf, r, 0.0, 180.0);
            s.add_arc(layer, rx, ry - hf, r, 180.0, 360.0);
            s.add_line(layer, rx - r, ry - hf, rx - r, ry + hf);
            s.add_line(layer, rx + r, ry - hf, rx + r, ry + hf);
        };
        add_racetrack(&mut sheet, "PV_OUTLINE", ob_r_out);
        add_racetrack(&mut sheet, "PV_CENTER", ob_r_bcd);
        add_racetrack(&mut sheet, "PV_OUTLINE", ob_r_rf);
        add_racetrack(&mut sheet, "PV_HIDDEN", ob_r_in);
        sheet.add_line(
            "PV_CENTER",
            rx - ob_r_out * 1.15,
            ry,
            rx + ob_r_out * 1.15,
            ry,
        );
        sheet.add_line(
            "PV_CENTER",
            rx,
            ry - (ob_r_out + hf) * 1.12,
            rx,
            ry + (ob_r_out + hf) * 1.12,
        );

        let straight_len = 2.0 * hf;
        let arc_len = PI * ob_r_bcd;
        let perim = 2.0 * straight_len + 2.0 * arc_len;
        let step = perim / f64::from(bolt_count);
        for k in 0..bolt_count {
            let mut s = ((f64::from(k) + 0.5) * step) % perim;
            let (bx, by) = if s < straight_len {
                (ob_r_bcd, -hf + s)
            } else {
                s -= straight_len;
                if s < arc_len {
                    let a = (s / arc_len) * PI;
                    (ob_r_bcd * a.cos(), hf + ob_r_bcd * a.sin())
                } else {
                    s -= arc_len;
                    if s < straight_len {
                        (-ob_r_bcd, hf - s)
                    } else {
                        s -= straight_len;
                        let a = PI + (s / arc_len) * PI;
                        (ob_r_bcd * a.cos(), -hf + ob_r_bcd * a.sin())
                    }
                }
            };
            sheet.add_circle("PV_OUTLINE", rx + bx, ry + by, bolt_r);
        }
        let px = rx + dir_sign * (ob_r_out + 22.0);
        sheet.add_circle("PV_WELD", px, ry, 18.0);
        sheet.add_horizontal_dim(
            rx - ob_r_bcd,
            rx + ob_r_bcd,
            ry + ob_r_out + hf,
            ry + ob_r_out + hf + 12.0 * scale,
            th * 0.9,
            format!(
                "螺栓中心线 {:.0}×{:.0} ({bolt_count}×Φ{bolt_hole_mm:.0})",
                bcd_mm,
                (bcd_mm - 2.0 * hf).max(oblong_b_in + 20.0)
            ),
        );
    } else {
        sheet.add_circle("PV_OUTLINE", rx, ry, r_out);
        sheet.add_circle("PV_CENTER", rx, ry, r_bcd);
        sheet.add_circle("PV_OUTLINE", rx, ry, r_rf);
        sheet.add_circle("PV_HIDDEN", rx, ry, r_in);
        sheet.add_line("PV_CENTER", rx - r_out * 1.12, ry, rx + r_out * 1.12, ry);
        sheet.add_line("PV_CENTER", rx, ry - r_out * 1.12, rx, ry + r_out * 1.12);
        for k in 0..bolt_count {
            let ang = ((k as f64) + 0.5) * (2.0 * PI / f64::from(bolt_count));
            sheet.add_circle(
                "PV_OUTLINE",
                rx + r_bcd * ang.cos(),
                ry + r_bcd * ang.sin(),
                bolt_r,
            );
        }
        if is_davit {
            let px = rx + dir_sign * (r_out + 24.0);
            sheet.add_circle("PV_OUTLINE", px, ry, 20.0);
            sheet.add_line("PV_WELD", px, ry, rx, ry);
            sheet.add_circle("PV_WELD", rx, ry, 18.0);
        } else if is_handwheel {
            sheet.add_circle("PV_WELD", rx, ry, r_in * 0.52);
            sheet.add_line("PV_WELD", rx - r_in * 0.52, ry, rx + r_in * 0.52, ry);
            sheet.add_line("PV_WELD", rx, ry - r_in * 0.52, rx, ry + r_in * 0.52);
        } else if !is_atm_blind {
            let px = rx + dir_sign * (r_out + 22.0);
            sheet.add_circle("PV_WELD", px, ry, 18.0);
        }
        sheet.add_horizontal_dim(
            rx - r_bcd,
            rx + r_bcd,
            ry + r_out,
            ry + r_out + 12.0 * scale,
            th * 0.9,
            format!("BCD=Φ{bcd_mm:.0} ({bolt_count}×Φ{bolt_hole_mm:.0})"),
        );
    }
    sheet.add_text(
        "PV_TEXT",
        rx,
        ry - r_out - 14.0 * scale,
        th,
        0.0,
        TextAlign::Center,
        format!(
            "俯视图 (开盖方向:{})",
            if open_dir.trim().is_empty() {
                "按方位图"
            } else {
                open_dir.trim()
            }
        ),
    );

    let pn_lbl = if pn_mpa > 0.0 {
        format!("PN{pn_mpa:.1}MPa")
    } else {
        "常压".to_string()
    };
    let wt_lbl = if mass_kg > 0.1 {
        format!("，成套参考总重 {mass_kg:.1}kg")
    } else {
        String::new()
    };
    let notes = if requests_oblong && !is_oblong {
        vec![format!(
            "警告：HG/T 21526 标准表未收录 DN{dn_mm:.0} 的长圆规格，本图几何仅为占位示意，禁止用于制造。"
        )]
    } else {
        vec![
            format!(
                "本{kind_lbl}按 {std_ref} 制造与检验，公称直径 DN{dn_mm:.0}，公称压力 {pn_lbl}，型式 {mech}（{facing} 密封面）{wt_lbl}。"
            ),
            format!(
                "紧固件：{bolt_count} 套 {bolt_spec}×{bolt_len_mm:.0} 双头螺柱及螺母，垫片按 {gasket_std} 配套供货，对角均匀紧固。"
            ),
            format!(
                "法兰密封面粗糙度 Ra3.2~6.3μm，法兰厚 C={flg_thk:.0}mm，盲盖厚 δc={cover_thk:.0}mm，接管与法兰对接焊缝 100% MT/PT 检测 I级合格。"
            ),
        ]
    };
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 34.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 4A. 筒节下料零件图（A3：中径展开下料矩形 + 坡口要求）
#[allow(clippy::too_many_arguments)]
fn build_cylinder_blank_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    id_mm: f64,
    thickness_mm: f64,
    length_mm: f64,
) -> DrawingSheet {
    let unfold_len = PI * (id_mm + thickness_mm);
    let scale = (unfold_len / 240.0)
        .max(length_mm / 150.0)
        .clamp(5.0, 40.0)
        .ceil();
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        PaperSize::A3,
        scale,
        doc,
        part_no,
        &format!("{part_name} (筒节下料零件图)"),
        material,
        1,
        "GB/T 150.4-2024",
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.48;
    let cy = iy0 + (iy1 - iy0) * 0.60;
    let rx0 = cx - unfold_len * 0.5;
    let ry0 = cy - length_mm * 0.5;

    sheet.add_rect("PV_OUTLINE", rx0, ry0, unfold_len, length_mm);
    sheet.add_line(
        "PV_CENTER",
        rx0 - 10.0 * scale,
        cy,
        rx0 + unfold_len + 10.0 * scale,
        cy,
    );
    sheet.add_line(
        "PV_CENTER",
        cx,
        ry0 - 10.0 * scale,
        cx,
        ry0 + length_mm + 10.0 * scale,
    );
    // 对角线检验示意虚线
    sheet.add_line("PV_HIDDEN", rx0, ry0, rx0 + unfold_len, ry0 + length_mm);
    sheet.add_line("PV_HIDDEN", rx0, ry0 + length_mm, rx0 + unfold_len, ry0);

    sheet.add_horizontal_dim(
        rx0,
        rx0 + unfold_len,
        ry0,
        ry0 - 14.0 * scale,
        th,
        format!("展开长 L0=π×({id_mm:.0}+{thickness_mm:.0})={unfold_len:.0}"),
    );
    sheet.add_vertical_dim(
        ry0,
        ry0 + length_mm,
        rx0,
        rx0 - 16.0 * scale,
        th,
        format!("筒节高 H={length_mm:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        cy + 4.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        format!("下料板厚 δ={thickness_mm:.0}mm  材料:{material}"),
    );

    let bevel = if thickness_mm > 16.0 {
        "双面 X 型坡口 60°±5°（GB/T 985.1）"
    } else {
        "单面 V 型坡口 60°±5°（GB/T 985.1）"
    };
    let notes = vec![
        format!("纵/环焊缝均加工 {bevel}，钝边 2±1mm。"),
        "下料钢板对角线长度差 ≤3mm，卷圆后棱角度 E≤0.1δ+2mm 且 ≤5mm。".to_string(),
        "冷卷后焊缝纵缝错边量 b≤0.25δ 且 ≤3mm，需留足产品焊接试件余料。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 36.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 4B. 封头下料零件图（A3：2:1 椭圆/碟形截面 + 下料坯料圆直径 `Db`）
#[allow(clippy::too_many_arguments)]
fn build_head_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    id_mm: f64,
    thickness_mm: f64,
    straight_flange_mm: f64,
    head_type_label: &str,
) -> DrawingSheet {
    let od_mm = id_mm + 2.0 * thickness_mm;
    let dome_h = id_mm * 0.25;
    let total_h = dome_h + straight_flange_mm + thickness_mm;
    // GB/T 25198-2023 2:1 标准椭圆封头近似展开坯料直径
    let blank_dia_mm = (1.22 * id_mm + 2.0 * straight_flange_mm + 2.0 * thickness_mm).round();
    let scale = (od_mm / 200.0).clamp(3.0, 25.0).ceil();
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        PaperSize::A3,
        scale,
        doc,
        part_no,
        &format!("{part_name} (封头零件图)"),
        material,
        2,
        "GB/T 25198-2023",
    );
    let th = 3.0 * scale;
    let cx = ix0 + (ix1 - ix0) * 0.48;
    let base_y = iy0 + (iy1 - iy0) * 0.46;
    let ro = od_mm * 0.5;
    let ri = id_mm * 0.5;

    // 外轮廓 + 内轮廓
    let mut out_pts = Vec::with_capacity(35);
    out_pts.push((cx - ro, base_y));
    out_pts.push((cx - ro, base_y + straight_flange_mm));
    for i in 0..=32 {
        let theta = PI - (i as f64 / 32.0) * PI;
        out_pts.push((
            cx + ro * theta.cos(),
            base_y + straight_flange_mm + (dome_h + thickness_mm) * theta.sin(),
        ));
    }
    out_pts.push((cx + ro, base_y));
    sheet.add_polyline("PV_OUTLINE", out_pts, false);

    let mut in_pts = Vec::with_capacity(35);
    in_pts.push((cx - ri, base_y));
    in_pts.push((cx - ri, base_y + straight_flange_mm));
    for i in 0..=32 {
        let theta = PI - (i as f64 / 32.0) * PI;
        in_pts.push((
            cx + ri * theta.cos(),
            base_y + straight_flange_mm + dome_h * theta.sin(),
        ));
    }
    in_pts.push((cx + ri, base_y));
    sheet.add_polyline("PV_HIDDEN", in_pts, false);
    sheet.add_line("PV_OUTLINE", cx - ro, base_y, cx - ri, base_y);
    sheet.add_line("PV_OUTLINE", cx + ri, base_y, cx + ro, base_y);
    sheet.add_line(
        "PV_CENTER",
        cx,
        base_y - 12.0 * scale,
        cx,
        base_y + total_h + 14.0 * scale,
    );

    sheet.add_horizontal_dim(
        cx - ri,
        cx + ri,
        base_y,
        base_y - 14.0 * scale,
        th,
        format!("Di=Φ{id_mm:.0}"),
    );
    sheet.add_vertical_dim(
        base_y,
        base_y + total_h,
        cx - ro,
        cx - ro - 16.0 * scale,
        th,
        format!("H={total_h:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y + total_h + 16.0 * scale,
        th * 0.95,
        0.0,
        TextAlign::Center,
        format!("{head_type_label}  名义壁厚δ={thickness_mm:.0}  直边h={straight_flange_mm:.0}  展开坯料Φ≈{blank_dia_mm:.0}"),
    );

    let min_formed = (thickness_mm * 0.88).max(thickness_mm - 2.0);
    let notes = vec![
        format!("封头成形后最小实测厚度 δmin≥{min_formed:.1}mm（GB/T 25198-2023）。"),
        format!("封头直边端面加工坡口（δ={thickness_mm:.0}mm），内表面形状样板间隙 ≤0.0125Di。"),
        "冷成形封头按材料标准及图样要求执行焊后/成形后热处理与 100% 表面无损检测。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 36.0 * scale,
        scale,
        &notes,
    );
    sheet
}

/// 2C. 塔器裙座部件图（A2：立面结构图 + 基础环地脚螺栓孔俯视图，NB/T 47041-2014）
#[allow(clippy::too_many_arguments)]
fn build_skirt_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    top_dia_mm: f64,
    bot_dia_mm: f64,
    thickness_mm: f64,
    height_mm: f64,
    base_ring_od_mm: f64,
    base_ring_thk_mm: f64,
    anchor_bolt_count: u32,
) -> DrawingSheet {
    let br_od = base_ring_od_mm.max(bot_dia_mm + 2.0 * thickness_mm + 260.0);
    let span = br_od.max(height_mm).max(1200.0);
    let scale = (span / 210.0).clamp(5.0, 40.0).ceil();
    let (mut sheet, (ix0, iy0, ix1, iy1)) = setup_part_sheet_frame(
        PaperSize::A2,
        scale,
        doc,
        part_no,
        &format!("{part_name} (塔器裙座部件图)"),
        material,
        1,
        "NB/T 47041-2014",
    );
    let th = 3.2 * scale;
    let r_top = top_dia_mm * 0.5 + thickness_mm;
    let r_bot = bot_dia_mm * 0.5 + thickness_mm;
    let r_br = br_od * 0.5;
    let br_t = base_ring_thk_mm.max(24.0);

    // 左侧：裙座立面图（筒体 + 基础环 + 检查孔示意）
    let cx = ix0 + (ix1 - ix0) * 0.28;
    let base_y = iy0 + (iy1 - iy0) * 0.30;
    sheet.add_polyline(
        "PV_OUTLINE",
        vec![
            (cx - r_bot, base_y + br_t),
            (cx - r_top, base_y + height_mm),
            (cx + r_top, base_y + height_mm),
            (cx + r_bot, base_y + br_t),
        ],
        false,
    );
    sheet.add_rect("PV_OUTLINE", cx - r_br, base_y, br_od, br_t);
    let access_r = (height_mm * 0.14).clamp(180.0, 260.0);
    let access_y = base_y + (height_mm * 0.45).max(access_r + br_t + 120.0);
    sheet.add_circle("PV_OUTLINE", cx, access_y, access_r);
    sheet.add_line(
        "PV_CENTER",
        cx,
        base_y - 16.0 * scale,
        cx,
        base_y + height_mm + 16.0 * scale,
    );
    sheet.add_vertical_dim(
        base_y,
        base_y + height_mm,
        cx - r_br,
        cx - r_br - 18.0 * scale,
        th,
        format!("H={height_mm:.0}"),
    );
    sheet.add_horizontal_dim(
        cx - r_br,
        cx + r_br,
        base_y,
        base_y - 14.0 * scale,
        th,
        format!("基础环外径 Φ{br_od:.0}"),
    );
    sheet.add_text(
        "PV_TEXT",
        cx,
        base_y - 24.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        "裙座主视图",
    );

    // 右侧：基础环地脚螺栓孔俯视图
    let rx = ix0 + (ix1 - ix0) * 0.72;
    let ry = iy0 + (iy1 - iy0) * 0.56;
    let r_in_br = (bot_dia_mm * 0.5 - 80.0).max(r_br * 0.65);
    let r_bcd = (r_bot + r_br) * 0.52;
    let n_bolts = anchor_bolt_count.clamp(8, 36);
    let bolt_r = ((r_br - r_bot) * 0.16).clamp(16.0, 28.0);
    sheet.add_circle("PV_OUTLINE", rx, ry, r_br);
    sheet.add_circle("PV_OUTLINE", rx, ry, r_bot);
    sheet.add_circle("PV_HIDDEN", rx, ry, r_in_br);
    sheet.add_circle("PV_CENTER", rx, ry, r_bcd);
    sheet.add_line("PV_CENTER", rx - r_br * 1.12, ry, rx + r_br * 1.12, ry);
    sheet.add_line("PV_CENTER", rx, ry - r_br * 1.12, rx, ry + r_br * 1.12);
    for k in 0..n_bolts {
        let ang = ((k as f64) + 0.5) * (2.0 * PI / (n_bolts as f64));
        sheet.add_circle(
            "PV_OUTLINE",
            rx + r_bcd * ang.cos(),
            ry + r_bcd * ang.sin(),
            bolt_r,
        );
    }
    sheet.add_horizontal_dim(
        rx - r_bcd,
        rx + r_bcd,
        ry - r_br,
        ry - r_br - 14.0 * scale,
        th * 0.92,
        format!("螺栓中心圆 BCD=Φ{:.0} ({n_bolts}孔)", r_bcd * 2.0),
    );
    sheet.add_text(
        "PV_TEXT",
        rx,
        ry - r_br - 24.0 * scale,
        th * 1.05,
        0.0,
        TextAlign::Center,
        "基础环螺栓孔俯视图",
    );

    let notes = vec![
        format!(
            "裙座壁厚 δ={thickness_mm:.0}mm，基础环厚 {br_t:.0}mm，地脚螺栓孔 {n_bolts} 处均布跨主轴中心线。"
        ),
        "裙座与下封头搭接焊缝圆滑过渡连续角焊，100% MT/PT 检测按 NB/T 47013 I级合格。".to_string(),
        "基础环底面平面度偏差 ≤3mm，地脚螺栓孔中心圆直径偏差 ±3mm，相邻孔弦距偏差 ±2mm。"
            .to_string(),
        "裙座上部按方位图开设排气孔（≥Φ50），检查孔与引出管开孔按图补强。".to_string(),
    ];
    draw_part_notes(
        &mut sheet,
        ix0 + 8.0 * scale,
        iy0 + 36.0 * scale,
        scale,
        &notes,
    );
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;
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
