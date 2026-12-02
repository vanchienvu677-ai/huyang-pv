//! 独立压力容器高频部件图 / 零件图生成与批量导出模块（纯 Rust 参数化）
//!
//! 参考 VCAD 车间级独立部件图组织方式，按 8 大类自动归集全量部件图（无任何截断上限）：
//! 1. **换热器部件图** (`PartDrawingKind::Tubesheet`)：管板（垫片槽/隔板槽/孔径公差 `Ra3.2`，GB/T 151-2014）、
//!    折流板/支持板、分程隔板、浮头盖、B 型钩圈等成套拆图
//! 2. **支座部件图** (`PartDrawingKind::Support`)：鞍座（固定 F 圆孔 / 滑动 S 长圆孔自动拆独立图号）、
//!    支腿、耳座、裙座+基础环/螺栓座（NB/T 47065.1~4 / NB/T 47041）
//! 3. **法兰/人孔部件图** (`PartDrawingKind::FlangeOrManhole`)：设备/接管法兰、盲板、人孔启闭详图
//!    （读取模型真实 `facing`/`BCD`/螺栓孔）
//! 4. **筒节/封头/锥壳下料图** (`PartDrawingKind::ShellOrHead`)：筒节展开下料矩形、封头坯料圆、
//!    锥壳/折边锥壳下料展开
//! 5. **非标加工图** (`PartDrawingKind::Machining`)：凡 `StandardConformance` 判
//!    `ModifiedFromStandard`/`CustomNonStandard` 的管法兰/设备法兰/垫片/鞍座/支腿/吊耳/人孔，
//!    自动纳入部件图集生成独立加工图（标题栏标 `非标(改自 XXX)`）
//! 6. **吊耳/加强圈/塔内件图** (`PartDrawingKind::LugRingInternals`)：含加强圈间断焊弧长、
//!    塔盘支撑圈、管口内附件
//! 7. **梯子平台图** (`PartDrawingKind::LadderPlatform`)：排梁与分段图
//! 8. **自定义件/衬里翻边图** (`PartDrawingKind::CustomOrLining`)
//!
//! 归集口径（任务书 T3-A2 第 1 条）：
//! - 无 `flange_count < 2` / `shell_count < 2` / `head_count < 1` / `!tubesheet_done` 等截断上限；
//! - 同规格（真实几何 + 材质 + 孔型指纹一致）合并为一张图并标注真实数量；
//! - 不同规格（如固定管板 vs 浮头管板）自动拆独立图号；
//! - 图号统一 `{设备位号}-{总图件号}`，标题栏带所属总图号、总图件号、单重/总重与下料尺寸。
//!
//! 每张部件图均具备独立 GB/T 14689 标准图框、零件标题栏及制造检验技术要求，
//! 支持一键批量导出 `.dxf` 与原生二进制 `.dwg`（`AC1032`），并同步产出部件图清单目录。

mod common;
mod custom_nonstd;
mod flange_manhole;
mod hx_parts;
mod lug_ring_internals;
mod platform_ladder;
mod shell_head_cone;
mod supports_skirt;

use std::collections::BTreeMap;
use std::path::Path;

use crate::dwg::{DwgVersion, write_sheet_to_dwg_file};
use crate::dxf::r12_writer::write_r12_dxf;
use crate::dxf::sheet::DrawingSheet;
use crate::dxf::{DrawingLanguage, DxfTextEncoding, PaperSize, atomic_write_bytes};
use crate::error::ExportError;
use pv_kernel::EvaluatedScene;
use pv_model::{
    AttachmentKind, InternalBaffleKind, MainComponentKind, NodeId, PvDocument, TubeLayoutPattern,
};
use pv_standards::StandardsCatalog;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use common::find_adjacent_tubesheet_flange_bolts;
use flange_manhole::{build_flange_part_sheet, build_manhole_part_sheet};
use hx_parts::{
    build_baffle_part_sheet, build_pass_partition_part_sheet, build_tubesheet_part_sheet,
};
use shell_head_cone::{
    build_cone_blank_part_sheet, build_cylinder_blank_part_sheet, build_head_part_sheet,
};
use supports_skirt::{
    build_saddle_support_part_sheet, build_skirt_part_sheet, build_vertical_support_part_sheet,
};

/// 独立部件图类别（8 大类，参考 VCAD 车间级部件图组织）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PartDrawingKind {
    /// 换热器部件图（管板 / 折流板 / 支持板 / 分程隔板 / 浮头盖 / 钩圈，GB/T 151-2014）
    Tubesheet,
    /// 支座部件图（鞍座 / 支腿 / 耳座 / 支承座 / 裙座+基础环，NB/T 47065.1~4 / NB/T 47041）
    Support,
    /// 设备法兰 / 人孔部件图（NB/T 47020 / HG/T 21515~21535）
    FlangeOrManhole,
    /// 筒节 / 封头 / 锥壳下料零件图（GB/T 150.4 / GB/T 25198-2023）
    ShellOrHead,
    /// 非标修改件自动加工图（`ModifiedFromStandard` / `CustomNonStandard` 自动触发）
    Machining,
    /// 吊耳 / 吊柱 / 加强圈与塔内件部件图（含间断焊弧长、塔盘支撑圈、管口内附件）
    LugRingInternals,
    /// 梯子与平台部件图（排梁与分段图，HG/T 21543 / GB 4053）
    LadderPlatform,
    /// 自定义件与衬里翻边加工图（`CustomPart` / 内衬翻边）
    CustomOrLining,
}

impl PartDrawingKind {
    /// 全部类别（顺序即桌面端勾选栏展示顺序）
    pub const ALL: [Self; 8] = [
        Self::FlangeOrManhole,
        Self::Tubesheet,
        Self::Support,
        Self::ShellOrHead,
        Self::Machining,
        Self::LugRingInternals,
        Self::LadderPlatform,
        Self::CustomOrLining,
    ];

    /// 中文类别名称
    #[must_use]
    pub const fn label_zh(self) -> &'static str {
        match self {
            Self::Tubesheet => "换热器部件图",
            Self::Support => "支座部件图",
            Self::FlangeOrManhole => "法兰/人孔部件图",
            Self::ShellOrHead => "筒节/封头下料图",
            Self::Machining => "非标加工图",
            Self::LugRingInternals => "吊耳/加强圈/内件图",
            Self::LadderPlatform => "梯子平台图",
            Self::CustomOrLining => "自定义/衬里件图",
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
            Self::Machining => "machining",
            Self::LugRingInternals => "lug_ring",
            Self::LadderPlatform => "platform",
            Self::CustomOrLining => "custom",
        }
    }
}

/// 部件图目标图幅语义。
///
/// A4（210×297）属总图泳道 `PaperSize` 扩充项；当前基线 `PaperSize` 尚无 A4 变体，
/// 目标为 A4 的加工图暂以最接近的 A3 呈现（TODO(图幅扩充): 上游补入 `PaperSize::A4` 后，
/// 本枚举直接映射即可，调用方零改动）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PartPaperTarget {
    /// A0（1189×841）
    A0,
    /// A1（841×594）
    A1,
    /// A2（594×420）
    A2,
    /// A3（420×297）
    A3,
    /// A4（210×297，非标加工图常用目标图幅）
    A4,
}

impl PartPaperTarget {
    /// 映射到当前基线可用的 `PaperSize`（A4 暂映射 A3，见类型注释）
    #[must_use]
    pub const fn to_paper_size(self) -> PaperSize {
        match self {
            Self::A0 => PaperSize::A0,
            Self::A1 => PaperSize::A1,
            Self::A2 | Self::A4 => PaperSize::A2,
            Self::A3 => PaperSize::A3,
        }
    }
}

/// 非标加工图绘制模式（双模式切换）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum MachiningDrawingMode {
    /// 按比例真图（默认）：按实测尺寸真实比例绘制
    #[default]
    Proportional,
    /// 不按比例标准化防压字加工图：轮廓示意 + 全部实测尺寸以表格集中标注
    NotToScaleSchematic,
}

/// 单张部件图归集覆盖项（图幅 / 比例 / 语言）
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PartDrawOverrides {
    /// 覆盖图幅（`None` = 按构件自动匹配）
    pub paper: Option<PaperSize>,
    /// 覆盖比例分母（`None` = 按构件包络自动匹配）
    pub forced_scale: Option<f64>,
    /// 图面语言
    pub lang: DrawingLanguage,
}

/// 部件图归集选项（语言 / 单张图幅与比例覆盖 / 加工图模式）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PartDrawingCollectOptions {
    /// 图面语言（中文 / English / 中英双语）
    #[serde(default)]
    pub language: DrawingLanguage,
    /// 单张部件图幅覆盖（键 = 图号，如 `E-101-03`）
    #[serde(default)]
    pub paper_overrides: BTreeMap<String, PartPaperTarget>,
    /// 单张部件图比例覆盖（键 = 图号，值 = 比例分母，如 `20.0` 表示 1:20）
    #[serde(default)]
    pub scale_overrides: BTreeMap<String, f64>,
    /// 非标加工图绘制模式
    #[serde(default)]
    pub machining_mode: MachiningDrawingMode,
}

impl Default for PartDrawingCollectOptions {
    fn default() -> Self {
        Self {
            language: DrawingLanguage::Chinese,
            paper_overrides: BTreeMap::new(),
            scale_overrides: BTreeMap::new(),
            machining_mode: MachiningDrawingMode::default(),
        }
    }
}

/// 单张独立部件图内存载体
#[derive(Debug, Clone)]
pub struct PartDrawingEntry {
    /// 零件图号（`{设备位号}-{总图件号}`，如 `E-101-07`）
    pub part_no: String,
    /// 部件图名称
    pub title: String,
    /// 部件类别
    pub kind: PartDrawingKind,
    /// 材料牌号
    pub material: String,
    /// 真实数量（同规格合并汇总；不同规格拆独立图号）
    pub quantity: u32,
    /// 选用图幅
    pub paper_size: PaperSize,
    /// 目标图幅语义（A4 加工图目标在基线缺 `PaperSize::A4` 时与 `paper_size` 不同步）
    pub paper_target: PartPaperTarget,
    /// 所属总图号（设备位号 + 名称）
    pub master_drawing_no: String,
    /// 绑定的总图件号
    pub master_item_no: u32,
    /// 单件净重（kg）
    pub unit_weight_kg: f64,
    /// 总重（kg，单重 × 真实数量）
    pub total_weight_kg: f64,
    /// 工艺下料尺寸（如 `6284×2512×12`；无下料语义的装配部件为规格描述）
    pub cutting_size: String,
    /// 是否为非标修改件
    pub is_nonstandard: bool,
    /// 非标标注（如 `非标(改自 HG/T 20592-2009)`）
    pub nonstandard_note: Option<String>,
    /// 执行标准号
    pub standard_ref: String,
    /// 绘图比例分母
    pub scale: f64,
    /// 矢量图纸
    pub sheet: DrawingSheet,
}

/// 批量导出部件图清单条目
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PartDrawingFileItem {
    pub part_no: String,
    pub title: String,
    pub kind: PartDrawingKind,
    pub dxf_path: String,
    pub dwg_path: Option<String>,
    pub entity_count: usize,
    /// 绑定的总图件号
    #[serde(default)]
    pub master_item_no: u32,
    /// 真实数量（同规格合并）
    #[serde(default)]
    pub quantity: u32,
    /// 材料牌号
    #[serde(default)]
    pub material: String,
    /// 是否为非标修改件（部件图清单目录「是否非标修改件」列）
    #[serde(default)]
    pub is_nonstandard: bool,
    /// 非标标注（如 `非标(改自 HG/T 20592-2009)`）
    #[serde(default)]
    pub nonstandard_note: Option<String>,
}

/// 批量导出独立部件图集报告
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct PartDrawingBundleReport {
    pub output_dir: String,
    pub part_count: usize,
    pub files: Vec<PartDrawingFileItem>,
    pub warnings: Vec<String>,
    /// 同步产出的部件图清单目录文件（`.csv` / `.xlsx`）路径
    #[serde(default)]
    pub catalog_files: Vec<String>,
}

/// 部件图构建参数包（几何参数确定后延迟构建，聚合数量确定时统一出图）
#[derive(Debug, Clone)]
enum PartBuildSpec {
    /// 筒节下料（中径展开矩形）
    CylinderBlank {
        inner_diameter_mm: f64,
        thickness_mm: f64,
        length_mm: f64,
    },
    /// 封头下料（椭圆 / 碟形 / 球冠）
    HeadBlank {
        head_label: String,
        inner_diameter_mm: f64,
        thickness_mm: f64,
        straight_flange_mm: f64,
    },
    /// 锥壳 / 折边锥壳下料展开（扇形环带）
    ConeBlank {
        d1_mm: f64,
        d2_mm: f64,
        thickness_mm: f64,
        length_mm: f64,
        cone_kind_label: String,
    },
    /// 管板（固定 / 浮头经指纹拆分）
    Tubesheet {
        outer_diameter_mm: f64,
        thickness_mm: f64,
        adjacent_bolts: Option<(u32, f64, f64)>,
        ts_meta: Box<pv_model::MainPartExtraMeta>,
        bundle: Option<TubeBundleBrief>,
    },
    /// 折流板 / 支持板（单弓形）
    Baffle {
        shell_di_mm: f64,
        tube_od_mm: f64,
        pitch_mm: f64,
        cut_ratio: f64,
        span_mm: f64,
    },
    /// 管箱分程隔板下料
    PassPartition {
        channel_di_mm: f64,
        straight_len_mm: f64,
        thickness_mm: f64,
    },
    /// 裙座（含基础环 / 螺栓座）
    Skirt {
        top_diameter_mm: f64,
        bottom_diameter_mm: f64,
        thickness_mm: f64,
        height_mm: f64,
        base_ring_od_mm: f64,
        base_ring_thickness_mm: f64,
        anchor_bolt_count: u32,
    },
    /// 鞍座（固定 F / 滑动 S 孔型进指纹）
    Saddle {
        vessel_od_mm: f64,
        center_height_mm: f64,
        width_mm: f64,
        wrap_angle_deg: f64,
    },
    /// 立式支腿 / 耳座 / 支承座
    VerticalSupport {
        std_label: String,
        height_mm: f64,
        width_mm: f64,
    },
    /// 设备法兰
    EquipFlange {
        inner_diameter_mm: f64,
        outer_diameter_mm: f64,
        height_mm: f64,
        facing: String,
    },
    /// 接管法兰
    NozzleFlange {
        dn_mm: f64,
        od_mm: f64,
        thickness_mm: f64,
        facing: String,
        std_ref: String,
    },
    /// 人孔 / 手孔成套详图
    Manhole {
        is_handhole: bool,
        dn_mm: f64,
        pn_mpa: f64,
        has_repad: bool,
        mh_std_hint: String,
        mh_face_hint: String,
        flange_face_fallback: String,
        open_dir: String,
        custom_h1_mm: f64,
    },
}

impl PartBuildSpec {
    /// 按聚合后的真实数量与覆盖项构建矢量图纸
    fn build(
        &self,
        doc: &PvDocument,
        part_no: &str,
        part_name: &str,
        material: &str,
        quantity: u32,
        over: &PartDrawOverrides,
    ) -> DrawingSheet {
        match self {
            Self::CylinderBlank {
                inner_diameter_mm,
                thickness_mm,
                length_mm,
            } => build_cylinder_blank_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *inner_diameter_mm,
                *thickness_mm,
                *length_mm,
                over,
            ),
            Self::HeadBlank {
                head_label,
                inner_diameter_mm,
                thickness_mm,
                straight_flange_mm,
            } => build_head_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *inner_diameter_mm,
                *thickness_mm,
                *straight_flange_mm,
                head_label,
                over,
            ),
            Self::ConeBlank {
                d1_mm,
                d2_mm,
                thickness_mm,
                length_mm,
                cone_kind_label,
            } => build_cone_blank_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *d1_mm,
                *d2_mm,
                *thickness_mm,
                *length_mm,
                cone_kind_label,
                over,
            ),
            Self::Tubesheet {
                outer_diameter_mm,
                thickness_mm,
                adjacent_bolts,
                ts_meta,
                bundle,
            } => build_tubesheet_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *outer_diameter_mm,
                *thickness_mm,
                *bundle,
                ts_meta,
                *adjacent_bolts,
                over,
            ),
            Self::Baffle {
                shell_di_mm,
                tube_od_mm,
                pitch_mm,
                cut_ratio,
                span_mm,
            } => build_baffle_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *shell_di_mm,
                *tube_od_mm,
                *pitch_mm,
                *cut_ratio,
                *span_mm,
                over,
            ),
            Self::PassPartition {
                channel_di_mm,
                straight_len_mm,
                thickness_mm,
            } => build_pass_partition_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *channel_di_mm,
                *straight_len_mm,
                *thickness_mm,
                over,
            ),
            Self::Skirt {
                top_diameter_mm,
                bottom_diameter_mm,
                thickness_mm,
                height_mm,
                base_ring_od_mm,
                base_ring_thickness_mm,
                anchor_bolt_count,
            } => build_skirt_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *top_diameter_mm,
                *bottom_diameter_mm,
                *thickness_mm,
                *height_mm,
                *base_ring_od_mm,
                *base_ring_thickness_mm,
                *anchor_bolt_count,
                over,
            ),
            Self::Saddle {
                vessel_od_mm,
                center_height_mm,
                width_mm,
                wrap_angle_deg,
            } => build_saddle_support_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *vessel_od_mm,
                *center_height_mm,
                *width_mm,
                *wrap_angle_deg,
                over,
            ),
            Self::VerticalSupport {
                std_label,
                height_mm,
                width_mm,
            } => build_vertical_support_part_sheet(
                doc, part_no, part_name, material, quantity, std_label, *height_mm, *width_mm, over,
            ),
            Self::EquipFlange {
                inner_diameter_mm,
                outer_diameter_mm,
                height_mm,
                facing,
            } => build_flange_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *inner_diameter_mm,
                *outer_diameter_mm,
                *height_mm,
                facing,
                "NB/T 47020-2014",
                over,
            ),
            Self::NozzleFlange {
                dn_mm,
                od_mm,
                thickness_mm,
                facing,
                std_ref,
            } => build_flange_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *dn_mm,
                *od_mm,
                *thickness_mm,
                facing,
                std_ref,
                over,
            ),
            Self::Manhole {
                is_handhole,
                dn_mm,
                pn_mpa,
                has_repad,
                mh_std_hint,
                mh_face_hint,
                flange_face_fallback,
                open_dir,
                custom_h1_mm,
            } => build_manhole_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *is_handhole,
                *dn_mm,
                *pn_mpa,
                *has_repad,
                mh_std_hint,
                mh_face_hint,
                flange_face_fallback,
                open_dir,
                *custom_h1_mm,
                over,
            ),
        }
    }
}

/// 部件图归集聚合组（同指纹合并；`item_no` 取组内首件的总图件号）
#[derive(Debug, Clone)]
struct PartGroup {
    fingerprint: String,
    item_no: u32,
    kind: PartDrawingKind,
    title_base: String,
    material: String,
    unit_weight_kg: f64,
    cutting_size: String,
    quantity: u32,
    standard_ref: String,
    spec: PartBuildSpec,
}

impl PartGroup {
    fn push_instance(&mut self, unit_weight_kg: f64, instance_qty: u32) {
        self.quantity = self.quantity.saturating_add(instance_qty);
        self.unit_weight_kg = self.unit_weight_kg.max(unit_weight_kg);
    }
}

/// 总图 BOM 件号映射。
///
/// 件号口径与 [`crate::dto::ExportBomTable::from_document_and_scene`] 保持同序：
/// 装配点 → 主构件链逐件编号 → 每个主构件的附属件依次编号（一件一号）。
/// 部件图图号 `{设备位号}-{总图件号}` 即绑定此映射；同规格合并组取组内首件件号。
fn build_master_item_no_map(doc: &PvDocument) -> BTreeMap<NodeId, u32> {
    let mut map = BTreeMap::new();
    let mut item_no = 1_u32;
    for ap in &doc.assemblies {
        for mc in &ap.main_chain {
            map.insert(mc.id, item_no);
            item_no += 1;
            for att in &mc.attachments {
                map.insert(att.id, item_no);
                item_no += 1;
            }
        }
    }
    map
}

/// 从设备三维文档自动提取并构建全部独立部件图（默认中文图面与自动图幅/比例）
#[must_use]
pub fn collect_part_drawings(doc: &PvDocument, scene: &EvaluatedScene) -> Vec<PartDrawingEntry> {
    collect_part_drawings_with_options(doc, scene, &PartDrawingCollectOptions::default())
}

/// 按归集选项构建全部独立部件图（语言 / 单张图幅与比例覆盖 / 加工图模式）
#[must_use]
pub fn collect_part_drawings_with_options(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    options: &PartDrawingCollectOptions,
) -> Vec<PartDrawingEntry> {
    let tag = sanitize_tag(&doc.meta.equipment_tag);
    let item_map = build_master_item_no_map(doc);
    let bundle_info = find_first_tube_bundle(doc);
    let master_no = format!("{} {}", doc.meta.equipment_tag, doc.meta.equipment_name);

    let mut groups: Vec<PartGroup> = Vec::new();

    // 指纹插入辅助：新指纹建组，同指纹仅累加真实数量与单重
    let push_group = |groups: &mut Vec<PartGroup>,
                      fingerprint: String,
                      id: NodeId,
                      kind: PartDrawingKind,
                      title_base: String,
                      material: String,
                      unit_weight_kg: f64,
                      cutting_size: String,
                      standard_ref: String,
                      instance_qty: u32,
                      spec: PartBuildSpec| {
        if let Some(g) = groups.iter_mut().find(|g| g.fingerprint == fingerprint) {
            g.push_instance(unit_weight_kg, instance_qty);
        } else {
            groups.push(PartGroup {
                fingerprint,
                item_no: item_map.get(&id).copied().unwrap_or(0),
                kind,
                title_base,
                material,
                unit_weight_kg,
                cutting_size,
                quantity: instance_qty,
                standard_ref,
                spec,
            });
        }
    };

    let fmt = |v: f64| -> String { format!("{:.0}", v.round()) };

    for ap in &doc.assemblies {
        for (mc_idx, mc) in ap.main_chain.iter().enumerate() {
            let mc_wt = scene
                .props_by_id
                .get(&mc.id)
                .map(|p| p.weight_kg)
                .unwrap_or(0.0);
            match &mc.kind {
                MainComponentKind::Cylinder {
                    inner_diameter_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let fp = format!(
                        "Cyl|Di{}|t{}|L{}|{}",
                        fmt(*inner_diameter_mm),
                        fmt(*thickness_mm),
                        fmt(*length_mm),
                        mc.material.trim()
                    );
                    // 下料尺寸 = 中径展开周长 × 筒节长度（GB/T 150.4 卷制口径）
                    let unfold_len = std::f64::consts::PI * (inner_diameter_mm + thickness_mm);
                    let cutting = format!(
                        "{}×{}×{}",
                        fmt(unfold_len),
                        fmt(*length_mm),
                        fmt(*thickness_mm)
                    );
                    push_group(
                        &mut groups,
                        fp,
                        mc.id,
                        PartDrawingKind::ShellOrHead,
                        format!("{}（筒节下料零件图）", mc.name),
                        mc.material.clone(),
                        mc_wt,
                        cutting,
                        "GB/T 150.4-2024".to_string(),
                        1,
                        PartBuildSpec::CylinderBlank {
                            inner_diameter_mm: *inner_diameter_mm,
                            thickness_mm: *thickness_mm,
                            length_mm: *length_mm,
                        },
                    );
                }
                MainComponentKind::EllipticalHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let fp = format!(
                        "EHA|Di{}|t{}|h2{}|{}",
                        fmt(*inner_diameter_mm),
                        fmt(*thickness_mm),
                        fmt(*straight_flange_mm),
                        mc.material.trim()
                    );
                    push_group(
                        &mut groups,
                        fp,
                        mc.id,
                        PartDrawingKind::ShellOrHead,
                        format!("{}（封头零件图）", mc.name),
                        mc.material.clone(),
                        mc_wt,
                        format!("Φ{}×{}", fmt(*inner_diameter_mm * 1.22), fmt(*thickness_mm)),
                        "GB/T 25198-2023".to_string(),
                        1,
                        PartBuildSpec::HeadBlank {
                            head_label: "EHA (2:1 椭圆封头)".to_string(),
                            inner_diameter_mm: *inner_diameter_mm,
                            thickness_mm: *thickness_mm,
                            straight_flange_mm: *straight_flange_mm,
                        },
                    );
                }
                MainComponentKind::SphericalDishedHead {
                    inner_diameter_mm,
                    thickness_mm,
                    straight_flange_mm,
                    ..
                } => {
                    let head_meta = doc.get_main_extra_meta(mc.id);
                    let label = if head_meta.head_type.trim().is_empty() {
                        "碟形/球冠封头".to_string()
                    } else {
                        head_meta.head_type.trim().to_string()
                    };
                    let fp = format!(
                        "DISH|{}|Di{}|t{}|h2{}|{}",
                        label,
                        fmt(*inner_diameter_mm),
                        fmt(*thickness_mm),
                        fmt(*straight_flange_mm),
                        mc.material.trim()
                    );
                    push_group(
                        &mut groups,
                        fp,
                        mc.id,
                        PartDrawingKind::ShellOrHead,
                        format!("{}（封头零件图）", mc.name),
                        mc.material.clone(),
                        mc_wt,
                        format!("Φ{}×{}", fmt(*inner_diameter_mm * 1.35), fmt(*thickness_mm)),
                        "GB/T 25198-2023".to_string(),
                        1,
                        PartBuildSpec::HeadBlank {
                            head_label: label,
                            inner_diameter_mm: *inner_diameter_mm,
                            thickness_mm: *thickness_mm,
                            straight_flange_mm: *straight_flange_mm,
                        },
                    );
                }
                MainComponentKind::Cone {
                    d1_mm,
                    d2_mm,
                    thickness_mm,
                    length_mm,
                } => {
                    let cone_meta = doc.get_main_extra_meta(mc.id);
                    let kind_label = if cone_meta.cone_kind.trim().is_empty() {
                        "无折边锥壳".to_string()
                    } else {
                        cone_meta.cone_kind.trim().to_string()
                    };
                    let fp = format!(
                        "Cone|{}|D1{}|D2{}|t{}|L{}|{}",
                        kind_label,
                        fmt(*d1_mm),
                        fmt(*d2_mm),
                        fmt(*thickness_mm),
                        fmt(*length_mm),
                        mc.material.trim()
                    );
                    push_group(
                        &mut groups,
                        fp,
                        mc.id,
                        PartDrawingKind::ShellOrHead,
                        format!("{}（锥壳下料展开图）", mc.name),
                        mc.material.clone(),
                        mc_wt,
                        format!(
                            "扇形展开 D1{} / D2{}×{}",
                            fmt(*d1_mm),
                            fmt(*d2_mm),
                            fmt(*thickness_mm)
                        ),
                        "GB/T 150.4-2024".to_string(),
                        1,
                        PartBuildSpec::ConeBlank {
                            d1_mm: *d1_mm,
                            d2_mm: *d2_mm,
                            thickness_mm: *thickness_mm,
                            length_mm: *length_mm,
                            cone_kind_label: kind_label,
                        },
                    );
                }
                MainComponentKind::Tubesheet {
                    outer_diameter_mm,
                    thickness_mm,
                    ..
                } => {
                    let ts_meta = doc.get_main_extra_meta(mc.id);
                    let ts_kind = if ts_meta.tubesheet_kind.trim().is_empty() {
                        "固定管板"
                    } else {
                        ts_meta.tubesheet_kind.trim()
                    };
                    let adj_bolts =
                        find_adjacent_tubesheet_flange_bolts(doc, ap, mc_idx, *outer_diameter_mm);
                    // 指纹含管板型式（固定/浮头）与配对螺栓孔圈：不同型式自动拆独立图号
                    let fp = format!(
                        "TS|{}|Do{}|t{}|{}|bolt({},{:.0},{:.1})",
                        ts_kind,
                        fmt(*outer_diameter_mm),
                        fmt(*thickness_mm),
                        mc.material.trim(),
                        adj_bolts.map_or(0, |(n, _, _)| n),
                        adj_bolts.map_or(0.0, |(_, bcd, _)| bcd),
                        adj_bolts.map_or(0.0, |(_, _, d)| d),
                    );
                    push_group(
                        &mut groups,
                        fp,
                        mc.id,
                        PartDrawingKind::Tubesheet,
                        format!("{}（管板零件图·{}）", mc.name, ts_kind),
                        mc.material.clone(),
                        mc_wt,
                        format!("Φ{}×{}", fmt(*outer_diameter_mm), fmt(*thickness_mm)),
                        "GB/T 151-2014".to_string(),
                        1,
                        PartBuildSpec::Tubesheet {
                            outer_diameter_mm: *outer_diameter_mm,
                            thickness_mm: *thickness_mm,
                            adjacent_bolts: adj_bolts,
                            ts_meta: Box::new(ts_meta),
                            bundle: bundle_info,
                        },
                    );
                }
                MainComponentKind::EquipmentFlange {
                    inner_diameter_mm,
                    outer_diameter_mm,
                    height_mm,
                    bolt_count,
                    facing,
                    ..
                } => {
                    let flange_meta = doc.get_main_extra_meta(mc.id);
                    let eff_facing = if facing.trim().is_empty() {
                        flange_meta
                            .flange_facing_d_mm
                            .map_or("RF".to_string(), |_| "RF".to_string())
                    } else {
                        facing.trim().to_string()
                    };
                    let bcd = if flange_meta.flange_bcd_mm > 0.0 {
                        flange_meta.flange_bcd_mm
                    } else {
                        0.0
                    };
                    let fp = format!(
                        "EFlg|Di{}|Do{}|H{}|n{}|K{:.0}|{}|{}",
                        fmt(*inner_diameter_mm),
                        fmt(*outer_diameter_mm),
                        fmt(*height_mm),
                        bolt_count,
                        bcd,
                        eff_facing,
                        mc.material.trim()
                    );
                    push_group(
                        &mut groups,
                        fp,
                        mc.id,
                        PartDrawingKind::FlangeOrManhole,
                        format!("{}（设备法兰零件图）", mc.name),
                        mc.material.clone(),
                        mc_wt,
                        format!("Φ{}×{}", fmt(*outer_diameter_mm), fmt(*height_mm)),
                        "NB/T 47020-2014".to_string(),
                        1,
                        PartBuildSpec::EquipFlange {
                            inner_diameter_mm: *inner_diameter_mm,
                            outer_diameter_mm: *outer_diameter_mm,
                            height_mm: *height_mm,
                            facing: eff_facing,
                        },
                    );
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
                } => {
                    let fp = format!(
                        "Skirt|Dt{}|Db{}|t{}|H{}|br{}|n{}|{}",
                        fmt(*top_diameter_mm),
                        fmt(*bottom_diameter_mm),
                        fmt(*thickness_mm),
                        fmt(*height_mm),
                        fmt(*base_ring_od_mm),
                        anchor_bolt_count,
                        mc.material.trim()
                    );
                    push_group(
                        &mut groups,
                        fp,
                        mc.id,
                        PartDrawingKind::Support,
                        format!("{}（裙座部件图）", mc.name),
                        mc.material.clone(),
                        mc_wt,
                        format!(
                            "展开 {}×{}",
                            fmt(std::f64::consts::PI * (bottom_diameter_mm + thickness_mm)),
                            fmt(*height_mm)
                        ),
                        "NB/T 47041-2014".to_string(),
                        1,
                        PartBuildSpec::Skirt {
                            top_diameter_mm: *top_diameter_mm,
                            bottom_diameter_mm: *bottom_diameter_mm,
                            thickness_mm: *thickness_mm,
                            height_mm: *height_mm,
                            base_ring_od_mm: *base_ring_od_mm,
                            base_ring_thickness_mm: *base_ring_thickness_mm,
                            anchor_bolt_count: *anchor_bolt_count,
                        },
                    );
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
                let att_wt = scene
                    .props_by_id
                    .get(&att.id)
                    .map(|p| p.weight_kg)
                    .unwrap_or(0.0);
                match &att.kind {
                    AttachmentKind::Saddle {
                        center_height_mm,
                        width_mm,
                        wrap_angle_deg,
                        spec,
                        ..
                    } => {
                        // 孔型（固定 F 圆孔 / 滑动 S 长圆孔）进指纹：不同孔型自动拆独立图号
                        let hole_kind = if spec.is_sliding { "S" } else { "F" };
                        let st = if spec.saddle_type.trim().is_empty() {
                            "BI"
                        } else {
                            spec.saddle_type.trim()
                        };
                        let fp = format!(
                            "Saddle|{}|{}|wrap{:.0}|R{:.0}|h{}|w{}|{}",
                            st,
                            hole_kind,
                            wrap_angle_deg,
                            parent_od * 0.5,
                            fmt(*center_height_mm),
                            fmt(*width_mm),
                            att.material.trim()
                        );
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::Support,
                            format!("{}（鞍式支座部件图·{}端）", att.name, hole_kind),
                            att.material.clone(),
                            att_wt,
                            format!("底板 {}×{}×10", fmt(parent_od * 0.85), fmt(*width_mm)),
                            "NB/T 47065.1-2018".to_string(),
                            1,
                            PartBuildSpec::Saddle {
                                vessel_od_mm: parent_od,
                                center_height_mm: *center_height_mm,
                                width_mm: *width_mm,
                                wrap_angle_deg: *wrap_angle_deg,
                            },
                        );
                    }
                    AttachmentKind::SupportLeg {
                        leg_type: _,
                        count: leg_count,
                        leg_height_mm,
                        section_size_mm,
                        ..
                    } => {
                        let fp = format!(
                            "Leg|h{}|sec{}|{}",
                            fmt(*leg_height_mm),
                            fmt(*section_size_mm),
                            att.material.trim()
                        );
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::Support,
                            format!("{}（支腿部件图）", att.name),
                            att.material.clone(),
                            att_wt / f64::from((*leg_count).max(1)),
                            format!("型钢 {}×{}", fmt(*section_size_mm), fmt(*leg_height_mm)),
                            "NB/T 47065.2-2018".to_string(),
                            *leg_count,
                            PartBuildSpec::VerticalSupport {
                                std_label: "支腿支座 (NB/T 47065.2-2018)".to_string(),
                                height_mm: *leg_height_mm,
                                width_mm: *section_size_mm,
                            },
                        );
                    }
                    AttachmentKind::SupportLug {
                        count: lug_count,
                        slotted_hole,
                        ..
                    } => {
                        let hole = if *slotted_hole { "长圆孔" } else { "圆孔" };
                        let fp = format!("Lug|{}|{}", hole, att.material.trim());
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::Support,
                            format!("{}（耳座部件图）", att.name),
                            att.material.clone(),
                            att_wt / f64::from((*lug_count).max(1)),
                            // TODO(溯源): 耳座板下料尺寸应按 NB/T 47065.3 型号表取值，
                            // 当前为演示占位值，后续接入型号线性尺寸校准
                            "耳座板 260×180".to_string(),
                            "NB/T 47065.3-2018".to_string(),
                            *lug_count,
                            PartBuildSpec::VerticalSupport {
                                std_label: "耳式支座 (NB/T 47065.3-2018)".to_string(),
                                height_mm: 260.0,
                                width_mm: 180.0,
                            },
                        );
                    }
                    AttachmentKind::Nozzle {
                        dn_mm,
                        pn_mpa,
                        has_repad,
                        is_manhole,
                        flange_spec,
                        ..
                    } => {
                        // 人孔 / 手孔成套详图（勾选生成；显式取消勾选优先于默认）
                        let wants_manhole = flange_spec.should_generate_part_drawing(*is_manhole);
                        if wants_manhole {
                            let mh_std = flange_spec.manhole_standard.trim().to_string();
                            let mh_face = flange_spec.manhole_facing.trim().to_string();
                            let fp = format!(
                                "{}|DN{}|PN{}|{}|{}",
                                if *is_manhole { "MH" } else { "HH" },
                                fmt(*dn_mm),
                                *pn_mpa,
                                mh_std,
                                if mh_face.is_empty() {
                                    flange_spec.facing.trim().to_string()
                                } else {
                                    mh_face.clone()
                                },
                            );
                            push_group(
                                &mut groups,
                                fp,
                                att.id,
                                PartDrawingKind::FlangeOrManhole,
                                format!(
                                    "{}（{}部件详图）",
                                    att.name,
                                    if *is_manhole { "人孔" } else { "手孔" }
                                ),
                                att.material.clone(),
                                att_wt,
                                format!("DN{}×{}", fmt(*dn_mm), fmt(*pn_mpa * 10.0)),
                                if mh_std.is_empty() {
                                    "HG/T 21515-2014".to_string()
                                } else {
                                    mh_std.clone()
                                },
                                1,
                                PartBuildSpec::Manhole {
                                    is_handhole: !*is_manhole,
                                    dn_mm: *dn_mm,
                                    pn_mpa: *pn_mpa,
                                    has_repad: *has_repad,
                                    mh_std_hint: mh_std,
                                    mh_face_hint: mh_face,
                                    flange_face_fallback: flange_spec.facing.trim().to_string(),
                                    open_dir: flange_spec.manhole_open_dir.trim().to_string(),
                                    custom_h1_mm: flange_spec.manhole_h1_mm,
                                },
                            );
                        }
                        // 接管法兰零件图（勾选生成；普通接管默认不生成，非标自动出图见提交3）
                        if !*is_manhole && flange_spec.should_generate_part_drawing(false) {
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
                                "SO" => pv_standards::FlangeType::SlipOn,
                                "PL" => pv_standards::FlangeType::PlateWeld,
                                "BL" => pv_standards::FlangeType::Blind,
                                "LWN" => pv_standards::FlangeType::LongWeldNeck,
                                _ => pv_standards::FlangeType::WeldNeck,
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
                                "HG/T 20592-2009".to_string()
                            } else {
                                flange_spec.standard.trim().to_string()
                            };
                            let facing = if flange_spec.facing.trim().is_empty() {
                                "RF".to_string()
                            } else {
                                flange_spec.facing.trim().to_string()
                            };
                            let fp = format!(
                                "Flg|{}|{}|{}|DN{}|{}",
                                std_ref,
                                flange_spec.flange_type.trim(),
                                facing,
                                fmt(*dn_mm),
                                flange_spec.effective_flange_material(&att.material).trim(),
                            );
                            push_group(
                                &mut groups,
                                fp,
                                att.id,
                                PartDrawingKind::FlangeOrManhole,
                                format!("{}（接管法兰部件图）", att.name),
                                flange_spec
                                    .effective_flange_material(&att.material)
                                    .to_string(),
                                att_wt,
                                format!("DN{}×Φ{:.0}×{:.0}", fmt(*dn_mm), od, thk),
                                std_ref.clone(),
                                1,
                                PartBuildSpec::NozzleFlange {
                                    dn_mm: *dn_mm,
                                    od_mm: od,
                                    thickness_mm: thk,
                                    facing,
                                    std_ref,
                                },
                            );
                        }
                    }
                    AttachmentKind::Handhole {
                        dn_mm,
                        pn_mpa,
                        is_quick_open,
                        ..
                    } => {
                        let std_hint = if *is_quick_open { "21535" } else { "21528" };
                        let fp = format!("HH|DN{}|PN{}|{}", fmt(*dn_mm), *pn_mpa, std_hint);
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::FlangeOrManhole,
                            format!("{}（手孔部件详图）", att.name),
                            att.material.clone(),
                            att_wt,
                            format!("DN{}×{}", fmt(*dn_mm), fmt(*pn_mpa * 10.0)),
                            format!("HG/T {std_hint}-2014"),
                            1,
                            PartBuildSpec::Manhole {
                                is_handhole: true,
                                dn_mm: *dn_mm,
                                pn_mpa: *pn_mpa,
                                has_repad: false,
                                mh_std_hint: std_hint.to_string(),
                                mh_face_hint: "RF".to_string(),
                                flange_face_fallback: "RF".to_string(),
                                open_dir: "水平转臂".to_string(),
                                custom_h1_mm: 0.0,
                            },
                        );
                    }
                    AttachmentKind::TubeBundle {
                        tube_od_mm,
                        pitch_mm,
                        length_mm,
                        outer_limit_dia_mm,
                        baffle_count,
                        baffle_cut_ratio,
                        ..
                    } if *baffle_count > 0 => {
                        let shell_di = mc.kind.end_diameter_mm().max(*outer_limit_dia_mm + 16.0);
                        let span = (*length_mm / (f64::from(*baffle_count) + 1.0)).max(250.0);
                        let fp = format!(
                            "Baf|Do{:.1}|tube{}|pitch{:.1}|cut{:.2}|{}",
                            shell_di - 4.0,
                            fmt(*tube_od_mm),
                            *pitch_mm,
                            baffle_cut_ratio,
                            mc.material.trim()
                        );
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::Tubesheet,
                            "折流板（零件制造图）".to_string(),
                            mc.material.clone(),
                            att_wt / f64::from((*baffle_count).max(1)),
                            format!("扇形 Φ{:.1}×{}", shell_di - 4.0, fmt(span * 0.06)),
                            "GB/T 151-2014".to_string(),
                            *baffle_count,
                            PartBuildSpec::Baffle {
                                shell_di_mm: shell_di,
                                tube_od_mm: *tube_od_mm,
                                pitch_mm: *pitch_mm,
                                cut_ratio: *baffle_cut_ratio,
                                span_mm: span,
                            },
                        );
                    }
                    AttachmentKind::InternalBaffleOrPipe {
                        baffle_kind: InternalBaffleKind::ChannelPassPartition,
                        size_mm,
                        thickness_mm,
                        ..
                    } => {
                        let att_extra = doc.get_attachment_extra(att.id);
                        let straight_len = if att_extra.channel_width_mm > 30.0 {
                            att_extra.channel_width_mm
                        } else {
                            mc.kind.axial_advance_mm().max(260.0)
                        };
                        let fp = format!(
                            "PP|w{}|t{}|{}",
                            fmt((*size_mm).max(200.0)),
                            fmt(*thickness_mm),
                            att.material.trim()
                        );
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::Tubesheet,
                            format!("{}（分程隔板下料图）", att.name),
                            att.material.clone(),
                            att_wt,
                            format!(
                                "{}×{}×{}",
                                fmt((*size_mm).max(200.0)),
                                fmt(straight_len),
                                fmt(*thickness_mm)
                            ),
                            "GB/T 151-2014".to_string(),
                            1,
                            PartBuildSpec::PassPartition {
                                channel_di_mm: (*size_mm).max(200.0),
                                straight_len_mm: straight_len,
                                thickness_mm: *thickness_mm,
                            },
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    // 聚合组 → 独立部件图（图号 = {设备位号}-{总图件号}；覆盖项按图号生效）
    let mut entries = Vec::with_capacity(groups.len());
    for g in groups {
        let part_no = if g.item_no > 0 {
            format!("{tag}-{:02}", g.item_no)
        } else {
            format!("{tag}-XX")
        };
        let paper_target = options
            .paper_overrides
            .get(&part_no)
            .copied()
            .unwrap_or(PartPaperTarget::A2);
        let over = PartDrawOverrides {
            paper: Some(paper_target.to_paper_size()),
            forced_scale: options.scale_overrides.get(&part_no).copied(),
            lang: options.language,
        };
        let total_weight_kg = g.unit_weight_kg * f64::from(g.quantity);
        let mut sheet = g
            .spec
            .build(doc, &part_no, &g.title_base, &g.material, g.quantity, &over);
        // 标题栏附加栏：所属总图号 / 总图件号 / 单重 / 总重 / 下料尺寸
        let drawn_scale = sheet.scale;
        let resolved_paper = over.paper.unwrap_or(PartPaperTarget::A2.to_paper_size());
        let ext = common::TitleExtension {
            master_drawing_no: &master_no,
            master_item_no: g.item_no,
            unit_weight_kg: g.unit_weight_kg,
            total_weight_kg,
            cutting_size: &g.cutting_size,
            quantity: g.quantity,
            nonstandard_note: None,
        };
        common::append_title_extension(
            &mut sheet,
            resolved_paper,
            drawn_scale,
            options.language,
            &ext,
        );
        entries.push(PartDrawingEntry {
            part_no,
            title: g.title_base,
            kind: g.kind,
            material: g.material,
            quantity: g.quantity,
            paper_size: over.paper.unwrap_or(PartPaperTarget::A2.to_paper_size()),
            paper_target,
            master_drawing_no: master_no.clone(),
            master_item_no: g.item_no,
            unit_weight_kg: g.unit_weight_kg,
            total_weight_kg,
            cutting_size: g.cutting_size,
            is_nonstandard: false,
            nonstandard_note: None,
            standard_ref: g.standard_ref,
            scale: sheet.scale,
            sheet,
        });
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
        None,
        Some(compliance),
    )
}

/// 按勾选图号 + 归集选项（语言/图幅/比例覆盖）导出独立部件图并执行合规门禁
///
/// - `selected_part_nos == None` 时导出全部；
/// - `options` 为 `None` 时使用默认归集选项；
/// - 落盘前逐页执行 TBD/缺签草稿水印合规校验，任一拦截则零产物直接返回；
/// - 同步产出 `部件图清单目录.csv`（图号/总图件号/名称/材料/数量/图幅/是否非标修改件）。
#[allow(clippy::too_many_arguments)]
pub fn export_part_drawings_bundle(
    output_dir: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    encoding: DxfTextEncoding,
    also_export_dwg: bool,
    dwg_version: DwgVersion,
    selected_part_nos: Option<&[String]>,
    options: Option<&PartDrawingCollectOptions>,
    compliance: Option<&crate::issue_gate::ExportComplianceContext>,
) -> Result<PartDrawingBundleReport, ExportError> {
    export_selected_part_drawings_inner(
        output_dir,
        doc,
        scene,
        encoding,
        also_export_dwg,
        dwg_version,
        selected_part_nos,
        options,
        compliance,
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
    options: Option<&PartDrawingCollectOptions>,
    compliance: Option<&crate::issue_gate::ExportComplianceContext>,
) -> Result<PartDrawingBundleReport, ExportError> {
    let dir = output_dir.as_ref();
    let default_opts = PartDrawingCollectOptions::default();
    let opts = options.unwrap_or(&default_opts);
    let mut entries: Vec<PartDrawingEntry> = collect_part_drawings_with_options(doc, scene, opts)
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
            master_item_no: entry.master_item_no,
            quantity: entry.quantity,
            material: entry.material,
            is_nonstandard: entry.is_nonstandard,
            nonstandard_note: entry.nonstandard_note,
        });
    }

    Ok(PartDrawingBundleReport {
        output_dir: dir.display().to_string(),
        part_count: files.len(),
        files,
        warnings,
        catalog_files: Vec::new(),
    })
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct TubeBundleBrief {
    pub(crate) tube_od_mm: f64,
    pub(crate) pitch_mm: f64,
    pub(crate) outer_limit_dia_mm: f64,
    pub(crate) pattern: TubeLayoutPattern,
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

    /// 测试用默认覆盖项（自动图幅/比例、中文图面）
    fn default_overrides() -> PartDrawOverrides {
        PartDrawOverrides {
            paper: None,
            forced_scale: None,
            lang: DrawingLanguage::Chinese,
        }
    }

    /// 构造 4 筒节同规格 + 3 鞍座（2 固定 F 圆孔 + 1 滑动 S 长圆孔）的卧式容器文档
    fn build_quad_shell_triple_saddle_doc() -> PvDocument {
        use pv_model::{
            AssemblyPoint, Attachment, MainComponent, Orientation, PartVisual, SaddleDetailSpec,
            WorkMode,
        };
        use pv_model::{LiningSpec, MainComponentKind, MfgStatus, ProjectMeta};

        let mut doc = PvDocument {
            schema_version: 1,
            title: "V-900_四筒节卧式储罐.pvdoc".to_string(),
            dirty: false,
            work_mode: WorkMode::Design,
            meta: ProjectMeta {
                equipment_tag: "V-900".to_string(),
                equipment_name: "四筒节卧式储罐".to_string(),
                ..ProjectMeta::default()
            },
            lining: LiningSpec::default(),
            assemblies: Vec::new(),
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 9000,
        };

        let saddle_ids = [doc.alloc_id(), doc.alloc_id(), doc.alloc_id()];
        let mk_saddle = |id: NodeId, name: &str, sliding: bool| Attachment {
            id,
            name: name.to_string(),
            material: "Q235B".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::Saddle {
                axial_offset_mm: 0.0,
                center_height_mm: 1100.0,
                wrap_angle_deg: 120.0,
                width_mm: 320.0,
                spec: SaddleDetailSpec {
                    is_sliding: sliding,
                    ..SaddleDetailSpec::default()
                },
            },
            visual: PartVisual::rgb(120, 120, 120),
            mfg: MfgStatus::default(),
        };

        let mut main_chain = Vec::new();
        for i in 0..4 {
            let attachments = if i == 1 {
                vec![
                    mk_saddle(saddle_ids[0], "鞍座1(固定端F)", false),
                    mk_saddle(saddle_ids[1], "鞍座2(固定端F)", false),
                    mk_saddle(saddle_ids[2], "鞍座3(滑动端S)", true),
                ]
            } else {
                Vec::new()
            };
            main_chain.push(MainComponent {
                id: doc.alloc_id(),
                name: format!("筒体{}", i + 1),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::Cylinder {
                    inner_diameter_mm: 2000.0,
                    thickness_mm: 12.0,
                    length_mm: 2500.0,
                },
                visual: PartVisual::rgba(82, 178, 224, 210),
                mfg: MfgStatus::default(),
                attachments,
            });
        }

        let ap_id = doc.alloc_id();
        doc.assemblies.push(AssemblyPoint {
            id: ap_id,
            name: "装配点1".to_string(),
            origin_mm: [0.0, 0.0, 0.0],
            orientation: Orientation::Horizontal,
            custom_frame: None,
            main_chain,
        });
        doc
    }

    #[test]
    fn test_part_drawings_counts_three_saddles_and_four_shells_accurately() {
        let doc = build_quad_shell_triple_saddle_doc();
        let scene = evaluate_document(&doc);
        let parts = collect_part_drawings(&doc, &scene);

        // 4 个同规格筒节必须合并为 1 张下料图，数量=4（真实数量，不再截断为 2）
        let shell_parts: Vec<_> = parts
            .iter()
            .filter(|p| p.kind == PartDrawingKind::ShellOrHead && p.title.contains("筒节"))
            .collect();
        assert_eq!(
            shell_parts.len(),
            1,
            "同规格筒节应合并为一张下料图，实际 {:?}",
            parts
                .iter()
                .map(|p| (&p.title, p.quantity))
                .collect::<Vec<_>>()
        );
        assert_eq!(shell_parts[0].quantity, 4, "4 个同规格筒节真实数量应为 4");
        assert_eq!(
            shell_parts[0].master_item_no, 1,
            "筒节图号绑定首件总图件号 1"
        );
        assert_eq!(shell_parts[0].part_no, "V-900-01");
        assert!(
            (shell_parts[0].total_weight_kg - shell_parts[0].unit_weight_kg * 4.0).abs() < 1e-6,
            "总重 = 单重 × 真实数量"
        );

        // 3 个鞍座：2 固定(F 圆孔) + 1 滑动(S 长圆孔) → 按孔型指纹拆 2 张独立图号，数量 2 与 1
        let saddle_parts: Vec<_> = parts
            .iter()
            .filter(|p| p.kind == PartDrawingKind::Support && p.title.contains("鞍"))
            .collect();
        assert_eq!(
            saddle_parts.len(),
            2,
            "固定 F 与滑动 S 鞍座应拆为两张独立部件图，实际 {:?}",
            saddle_parts
                .iter()
                .map(|p| (&p.title, p.quantity))
                .collect::<Vec<_>>()
        );
        let mut saddle_qty: Vec<u32> = saddle_parts.iter().map(|p| p.quantity).collect();
        saddle_qty.sort_unstable();
        assert_eq!(
            saddle_qty,
            vec![1, 2],
            "鞍座真实数量应为 2（固定）与 1（滑动）"
        );
        assert!(
            saddle_parts.iter().any(|p| p.title.contains('F')),
            "固定端鞍座图名应带 F 端标注"
        );
        assert!(
            saddle_parts.iter().any(|p| p.title.contains('S')),
            "滑动端鞍座图名应带 S 端标注"
        );

        // 全部图号统一 {设备位号}-{总图件号} 且唯一
        let mut seen = std::collections::BTreeSet::new();
        for p in &parts {
            assert!(
                p.part_no.starts_with("V-900-"),
                "图号 {pno} 应绑定设备位号",
                pno = p.part_no
            );
            assert!(
                seen.insert(p.part_no.clone()),
                "图号 {} 不应重复",
                p.part_no
            );
            assert!(p.master_item_no >= 1, "总图件号应有效");
        }
    }

    #[test]
    fn unsupported_manhole_size_produces_non_manufacturing_notice() {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let sheet = build_manhole_part_sheet(
            &doc,
            "TEST-01",
            "未收录规格人孔",
            "Q345R",
            1,
            false,
            777.0,
            1.6,
            false,
            "HG/T 21518-2014",
            "RF",
            "RF",
            "垂直左开",
            0.0,
            &default_overrides(),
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
            1,
            false,
            450.0,
            0.6,
            true,
            "HG/T 21526-2014",
            "GF",
            "GF",
            "垂直右开",
            0.0,
            &default_overrides(),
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
