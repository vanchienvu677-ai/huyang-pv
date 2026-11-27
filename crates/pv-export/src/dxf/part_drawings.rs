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
use pv_model::{AttachmentKind, MainComponentKind, PvDocument, TubeLayoutPattern};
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
    let mut saddle_done = false;
    let mut vert_support_done = false;
    let mut flange_count = 0_usize;
    let mut shell_count = 0_usize;
    let mut head_count = 0_usize;

    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            match &mc.kind {
                MainComponentKind::Tubesheet {
                    outer_diameter_mm,
                    thickness_mm,
                    ..
                } if !tubesheet_done => {
                    tubesheet_done = true;
                    let part_no = format!("{tag}-{seq:02}");
                    seq += 1;
                    let sheet = build_tubesheet_part_sheet(
                        doc,
                        &part_no,
                        &mc.name,
                        &mc.material,
                        *outer_diameter_mm,
                        *thickness_mm,
                        bundle_info,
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
                    AttachmentKind::SupportLug { count: lug_count, .. } if !vert_support_done => {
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
                        is_manhole: true,
                        flange_spec,
                        ..
                    } if flange_count < 2 => {
                        flange_count += 1;
                        let part_no = format!("{tag}-{seq:02}");
                        seq += 1;
                        let od = dn_mm + 165.0;
                        let thk = (dn_mm * 0.08).clamp(32.0, 56.0);
                        let sheet = build_flange_part_sheet(
                            doc,
                            &part_no,
                            &format!("{} 人孔法兰", att.name),
                            &att.material,
                            *dn_mm,
                            od,
                            thk,
                            if flange_spec.facing.is_empty() {
                                "RF"
                            } else {
                                &flange_spec.facing
                            },
                            "HG/T 21515-2014",
                        );
                        entries.push(PartDrawingEntry {
                            part_no,
                            title: format!("{}（人孔部件图）", att.name),
                            kind: PartDrawingKind::FlangeOrManhole,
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
    let dir = output_dir.as_ref();
    std::fs::create_dir_all(dir)
        .map_err(|e| ExportError::Io(format!("创建部件图导出目录失败: {e}")))?;

    let entries = collect_part_drawings(doc, scene);
    let mut files = Vec::with_capacity(entries.len());
    let mut warnings = Vec::new();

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
    sheet.add_line("PV_TABLE", tx0 + 75.0 * scale, ty0, tx0 + 75.0 * scale, ty0 + tb_h);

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
        format!("所属设备: {} {}", doc.meta.equipment_tag, doc.meta.equipment_name),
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

fn draw_part_notes(
    sheet: &mut DrawingSheet,
    x: f64,
    y_top: f64,
    scale: f64,
    notes: &[String],
) {
    let th = 3.0 * scale;
    let line_gap = 5.4 * scale;
    sheet.add_text("PV_TEXT", x, y_top, th * 1.15, 0.0, TextAlign::Left, "技术要求:");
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

/// 1. 管板零件图（A2：布管孔位正视图 + 垫片槽/分程槽侧剖视图 + 公差粗糙度）
#[allow(clippy::too_many_arguments)]
fn build_tubesheet_part_sheet(
    doc: &PvDocument,
    part_no: &str,
    part_name: &str,
    material: &str,
    od_mm: f64,
    thickness_mm: f64,
    bundle: Option<TubeBundleBrief>,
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

    // 左侧：管板正视图（外圆 + 垫片密封台 + 管束布管限定圆 + 中心线 + 参数化换热管孔阵）
    let cx = ix0 + (ix1 - ix0) * 0.30;
    let cy = iy0 + (iy1 - iy0) * 0.56;
    sheet.add_circle("PV_OUTLINE", cx, cy, r_out);
    sheet.add_circle("PV_OUTLINE", cx, cy, r_out * 0.93);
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

    // 在布管限定圆内生成真实代表管孔阵列（封顶 220 孔，确保图纸清晰轻量）
    let dy = if is_tri { pitch * 0.866_025_4 } else { pitch };
    let max_rows = ((r_otl / dy).ceil() as i32).min(12);
    let max_cols = ((r_otl / pitch).ceil() as i32).min(12);
    let hole_r = (tube_od * 0.5 + 0.15).max(6.0);
    let mut drawn_holes = 0_usize;
    for row in -max_rows..=max_rows {
        let hy = (row as f64) * dy;
        // 预留水平分程隔板槽通道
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

    // 水平分程隔板槽轮廓线
    let groove_half = (pitch * 0.32).max(6.0);
    sheet.add_line("PV_HIDDEN", cx - r_otl, cy + groove_half, cx + r_otl, cy + groove_half);
    sheet.add_line("PV_HIDDEN", cx - r_otl, cy - groove_half, cx + r_otl, cy - groove_half);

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
        "管板正视图（布管与分程槽）",
    );

    // 右侧：管板全剖侧视图（厚度 δ + 垫片密封台 + 分程槽深 5mm + 管孔穿通虚线）
    let sx = ix0 + (ix1 - ix0) * 0.72;
    let sy_bot = cy - r_out;
    let vis_thk = thickness_mm.max(30.0);
    sheet.add_rect("PV_OUTLINE", sx, sy_bot, vis_thk, od_mm);
    sheet.add_line("PV_CENTER", sx - 12.0 * scale, cy, sx + vis_thk + 12.0 * scale, cy);
    // 两侧密封面台阶与中心分程槽示意
    let step_d = (vis_thk * 0.14).clamp(4.0, 12.0);
    sheet.add_line("PV_OUTLINE", sx + step_d, sy_bot, sx + step_d, sy_bot + od_mm * 0.08);
    sheet.add_line("PV_OUTLINE", sx + step_d, sy_bot + od_mm * 0.92, sx + step_d, sy_bot + od_mm);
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

    let notes = vec![
        format!(
            "换热管孔径 Φ{:.1} H12（GB/T 151-2014 表 21），孔内壁表面粗糙度 Ra≤12.5μm，胀接区严禁有纵向划痕。",
            tube_od + 0.3
        ),
        format!(
            "管中心距 t={pitch:.1}mm，管孔中心距允许偏差 ±0.5mm，任意两孔中心距偏差 ≤1.0mm。"
        ),
        "密封面及分程隔板槽底面表面粗糙度 Ra3.2，槽深 5mm，倒角 2×45°。".to_string(),
        "管板锻件按 NB/T 47008-2017 III级供货，100% UT 检测按 NB/T 47013.3-2023 I级合格。".to_string(),
    ];
    draw_part_notes(&mut sheet, ix0 + 8.0 * scale, iy0 + 38.0 * scale, scale, &notes);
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
    sheet.add_arc("PV_OUTLINE", cx, cy_shell, r, 270.0 - half_ang, 270.0 + half_ang);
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
    sheet.add_line("PV_OUTLINE", cx - base_w * 0.46, base_y + 20.0, cx - base_w * 0.46, leg_top_y);
    sheet.add_line("PV_OUTLINE", cx + base_w * 0.46, base_y + 20.0, cx + base_w * 0.46, leg_top_y);
    sheet.add_line("PV_CENTER", cx, base_y - 20.0 * scale, cx, cy_shell + 10.0 * scale);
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
    sheet.add_text("PV_TEXT", cx, base_y - 24.0 * scale, th * 1.05, 0.0, TextAlign::Center, "鞍座主视图");

    // 右上：鞍座侧视图（宽 W + 腹板 + 垫板）
    let sx = ix0 + (ix1 - ix0) * 0.72;
    let w_eff = width_mm.max(180.0);
    let h_side = (center_height_mm - r).max(160.0);
    sheet.add_rect("PV_OUTLINE", sx - w_eff * 0.5, base_y, w_eff, 20.0);
    sheet.add_rect("PV_OUTLINE", sx - w_eff * 0.42, base_y + 20.0, w_eff * 0.84, h_side);
    sheet.add_rect("PV_OUTLINE", sx - w_eff * 0.55, base_y + 20.0 + h_side, w_eff * 1.1, 12.0);
    sheet.add_horizontal_dim(
        sx - w_eff * 0.5,
        sx + w_eff * 0.5,
        base_y,
        base_y - 14.0 * scale,
        th,
        format!("W={w_eff:.0}"),
    );
    sheet.add_text("PV_TEXT", sx, base_y - 24.0 * scale, th * 1.05, 0.0, TextAlign::Center, "鞍座侧视图");

    // 左下：底板地脚螺栓孔投影（左固定圆孔 + 右滑动长圆孔）
    let py = iy0 + 48.0 * scale;
    let ph = w_eff.min(base_w * 0.32);
    sheet.add_rect("PV_OUTLINE", cx - base_w * 0.5, py, base_w, ph);
    let mid_py = py + ph * 0.5;
    sheet.add_line("PV_CENTER", cx - base_w * 0.55, mid_py, cx + base_w * 0.55, mid_py);
    let bolt_r = (ph * 0.14).clamp(14.0, 26.0);
    // 固定端圆孔
    sheet.add_circle("PV_OUTLINE", cx - base_w * 0.36, mid_py, bolt_r);
    // 滑动端长圆孔
    let slx = cx + base_w * 0.36;
    let slot_half = bolt_r * 1.5;
    sheet.add_arc("PV_OUTLINE", slx - slot_half, mid_py, bolt_r, 90.0, 270.0);
    sheet.add_arc("PV_OUTLINE", slx + slot_half, mid_py, bolt_r, 270.0, 90.0);
    sheet.add_line("PV_OUTLINE", slx - slot_half, mid_py + bolt_r, slx + slot_half, mid_py + bolt_r);
    sheet.add_line("PV_OUTLINE", slx - slot_half, mid_py - bolt_r, slx + slot_half, mid_py - bolt_r);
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
        format!("鞍座包角 {saddle_angle_deg:.0}°，弧形垫板与筒体贴合间隙 ≤2mm，周边连续角焊 K=0.7δp。"),
        "弧形垫板最低处开 M10×1 检漏信号孔，水压试验合格后以耐候腻子封堵。".to_string(),
        "一端为固定支座（圆孔），另一端为滑动支座（长圆孔），安装时滑动端地脚螺母留 2~3mm 间隙。".to_string(),
        "垫板与筒体焊缝 100% MT/PT 检测，按 NB/T 47013.4/.5-2023 I级合格。".to_string(),
    ];
    draw_part_notes(&mut sheet, ix0 + 8.0 * scale, iy0 + 34.0 * scale, scale, &notes);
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
    sheet.add_rect("PV_HIDDEN", cx - w * 0.7, base_y + h * 0.55, w * 1.4, h * 0.45);
    sheet.add_line("PV_CENTER", cx, base_y - 12.0 * scale, cx, base_y + h + 12.0 * scale);
    sheet.add_vertical_dim(base_y, base_y + h, cx - w * 0.8, cx - w * 0.8 - 14.0 * scale, th, format!("H={h:.0}"));
    sheet.add_horizontal_dim(cx - w * 0.8, cx + w * 0.8, base_y, base_y - 12.0 * scale, th, format!("B={:.0}", w * 1.6));
    sheet.add_text("PV_TEXT", cx, base_y - 22.0 * scale, th, 0.0, TextAlign::Center, "支座主视图");

    // 右侧：底板俯视图 + 螺栓孔
    let rx = ix0 + (ix1 - ix0) * 0.68;
    let ry = base_y + h * 0.25;
    let bp_w = w * 1.6;
    let bp_h = w * 1.2;
    sheet.add_rect("PV_OUTLINE", rx - bp_w * 0.5, ry, bp_w, bp_h);
    sheet.add_circle("PV_OUTLINE", rx, ry + bp_h * 0.5, (w * 0.14).clamp(12.0, 22.0));
    sheet.add_line("PV_CENTER", rx - bp_w * 0.6, ry + bp_h * 0.5, rx + bp_w * 0.6, ry + bp_h * 0.5);
    sheet.add_line("PV_CENTER", rx, ry - 10.0 * scale, rx, ry + bp_h + 10.0 * scale);
    sheet.add_text("PV_TEXT", rx, ry - 14.0 * scale, th, 0.0, TextAlign::Center, "底板螺栓孔视图");

    let notes = vec![
        format!("共 {count} 件均布安装，底板水平度偏差 ≤2mm，安装高度偏差 ±3mm。"),
        "补强垫板与壳体连续角焊 K=0.7δp，垫板下部开 M10×1 试漏孔。".to_string(),
        "支座与壳体角焊缝 100% MT/PT 检测，按 NB/T 47013 I级合格。".to_string(),
    ];
    draw_part_notes(&mut sheet, ix0 + 8.0 * scale, iy0 + 36.0 * scale, scale, &notes);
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
        sheet.add_circle("PV_OUTLINE", cx + r_bcd * ang.cos(), cy + r_bcd * ang.sin(), bolt_r);
    }
    sheet.add_horizontal_dim(cx - r_out, cx + r_out, cy - r_out, cy - r_out - 12.0 * scale, th, format!("D=Φ{od_mm:.0}"));
    sheet.add_horizontal_dim(cx - r_bcd, cx + r_bcd, cy + r_out, cy + r_out + 10.0 * scale, th * 0.9, format!("BCD=Φ{:.0} ({bolt_count}×Φ{:.0})", r_bcd * 2.0, bolt_r * 2.0));
    sheet.add_text("PV_TEXT", cx, cy - r_out - 22.0 * scale, th, 0.0, TextAlign::Center, "法兰正视图");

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
    sheet.add_line("PV_CENTER", sx - 14.0 * scale, cy, sx + flg_t + 14.0 * scale, cy);
    sheet.add_horizontal_dim(sx, sx + flg_t, cy - r_out, cy - r_out - 12.0 * scale, th, format!("C={flg_t:.0}"));
    sheet.add_text("PV_TEXT", sx + flg_t * 0.5, cy - r_out - 22.0 * scale, th, 0.0, TextAlign::Center, format!("剖视图 ({facing} 密封面)"));

    let notes = vec![
        format!("密封面型式 {facing}，表面粗糙度 Ra3.2~6.3μm，严禁存在径向沟槽或划痕。"),
        format!("螺栓孔均布跨主轴中心线对称布置，共 {bolt_count} 孔，位置度 Φ1.0mm。"),
        "锻件按 NB/T 47008-2017 II/III级供货，100% UT 检验合格。".to_string(),
    ];
    draw_part_notes(&mut sheet, ix0 + 8.0 * scale, iy0 + 36.0 * scale, scale, &notes);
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
    let scale = (unfold_len / 240.0).max(length_mm / 150.0).clamp(5.0, 40.0).ceil();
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
    sheet.add_line("PV_CENTER", rx0 - 10.0 * scale, cy, rx0 + unfold_len + 10.0 * scale, cy);
    sheet.add_line("PV_CENTER", cx, ry0 - 10.0 * scale, cx, ry0 + length_mm + 10.0 * scale);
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
    draw_part_notes(&mut sheet, ix0 + 8.0 * scale, iy0 + 36.0 * scale, scale, &notes);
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
    sheet.add_line("PV_CENTER", cx, base_y - 12.0 * scale, cx, base_y + total_h + 14.0 * scale);

    sheet.add_horizontal_dim(cx - ri, cx + ri, base_y, base_y - 14.0 * scale, th, format!("Di=Φ{id_mm:.0}"));
    sheet.add_vertical_dim(base_y, base_y + total_h, cx - ro, cx - ro - 16.0 * scale, th, format!("H={total_h:.0}"));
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
    draw_part_notes(&mut sheet, ix0 + 8.0 * scale, iy0 + 36.0 * scale, scale, &notes);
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
    sheet.add_line("PV_CENTER", cx, base_y - 16.0 * scale, cx, base_y + height_mm + 16.0 * scale);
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
    sheet.add_text("PV_TEXT", cx, base_y - 24.0 * scale, th * 1.05, 0.0, TextAlign::Center, "裙座主视图");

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
        sheet.add_circle("PV_OUTLINE", rx + r_bcd * ang.cos(), ry + r_bcd * ang.sin(), bolt_r);
    }
    sheet.add_horizontal_dim(
        rx - r_bcd,
        rx + r_bcd,
        ry - r_br,
        ry - r_br - 14.0 * scale,
        th * 0.92,
        format!("螺栓中心圆 BCD=Φ{:.0} ({n_bolts}孔)", r_bcd * 2.0),
    );
    sheet.add_text("PV_TEXT", rx, ry - r_br - 24.0 * scale, th * 1.05, 0.0, TextAlign::Center, "基础环螺栓孔俯视图");

    let notes = vec![
        format!("裙座壁厚 δ={thickness_mm:.0}mm，基础环厚 {br_t:.0}mm，地脚螺栓孔 {n_bolts} 处均布跨主轴中心线。"),
        "裙座与下封头搭接焊缝圆滑过渡连续角焊，100% MT/PT 检测按 NB/T 47013 I级合格。".to_string(),
        "基础环底面平面度偏差 ≤3mm，地脚螺栓孔中心圆直径偏差 ±3mm，相邻孔弦距偏差 ±2mm。".to_string(),
        "裙座上部按方位图开设排气孔（≥Φ50），检查孔与引出管开孔按图补强。".to_string(),
    ];
    draw_part_notes(&mut sheet, ix0 + 8.0 * scale, iy0 + 36.0 * scale, scale, &notes);
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;
    use pv_kernel::evaluate_document;
    use pv_model::presets;

    #[test]
    fn collects_all_four_part_drawing_categories_across_presets() {
        let hx = presets::preset_3e_128_kettle_exchanger();
        let hx_scene = evaluate_document(&hx);
        let hx_parts = collect_part_drawings(&hx, &hx_scene);
        assert!(hx_parts.iter().any(|p| p.kind == PartDrawingKind::Tubesheet));
        assert!(hx_parts.iter().any(|p| p.kind == PartDrawingKind::Support));
        assert!(hx_parts.iter().any(|p| p.kind == PartDrawingKind::ShellOrHead));

        let tank = presets::preset_v1101_vertical_ptfe_tank();
        let tank_scene = evaluate_document(&tank);
        let tank_parts = collect_part_drawings(&tank, &tank_scene);
        assert!(tank_parts.iter().any(|p| p.kind == PartDrawingKind::Support));
        assert!(tank_parts.iter().any(|p| p.kind == PartDrawingKind::FlangeOrManhole));
        assert!(tank_parts.iter().any(|p| p.kind == PartDrawingKind::ShellOrHead));

        let tower = presets::preset_y101_spray_tower();
        let tower_scene = evaluate_document(&tower);
        let tower_parts = collect_part_drawings(&tower, &tower_scene);
        assert!(tower_parts.iter().any(|p| p.title.contains("裙座部件图")));
    }

    #[test]
    fn batch_exports_part_drawings_to_dxf_and_native_dwg() -> Result<(), ExportError> {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let out_dir = std::env::temp_dir().join(format!(
            "huyang_pv_parts_test_{}",
            std::process::id()
        ));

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
}
