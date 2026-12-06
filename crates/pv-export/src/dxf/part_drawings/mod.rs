//! 独立压力容器高频部件图 / 零件图生成与批量导出模块（纯 Rust 参数化）
//!
//! 参考同类 CAD 软件车间级独立部件图组织方式，按 8 大类自动归集全量部件图（无任何截断上限）：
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

mod catalog;
mod common;
mod custom_nonstd;
mod flange_manhole;
mod hx_parts;
mod lug_ring_internals;
mod machining;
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
use flange_manhole::{
    build_flange_part_sheet, build_gasket_ring_part_sheet, build_manhole_part_sheet,
};
use hx_parts::{
    build_baffle_part_sheet, build_floating_head_cover_sheet, build_hook_ring_part_sheet,
    build_impingement_plate_part_sheet, build_pass_partition_part_sheet,
    build_tubesheet_part_sheet,
};
use machining::{MachiningTarget, build_machining_sheet};
use shell_head_cone::{
    build_cone_blank_part_sheet, build_cylinder_blank_part_sheet, build_head_part_sheet,
};
use supports_skirt::{
    build_saddle_support_part_sheet, build_skirt_part_sheet, build_vertical_support_part_sheet,
};

/// 独立部件图类别（8 大类，参考同类 CAD 软件车间级部件图组织）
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
    /// 映射到当前基线可用的 `PaperSize`（A4 暂映射相邻图幅 A3，见类型注释；
    /// A2 保持 1:1 直映射不受影响）
    #[must_use]
    pub const fn to_paper_size(self) -> PaperSize {
        match self {
            Self::A0 => PaperSize::A0,
            Self::A1 => PaperSize::A1,
            Self::A2 => PaperSize::A2,
            Self::A3 | Self::A4 => PaperSize::A3,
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

/// 单张部件图归集覆盖项（图幅 / 比例 / 语言 / 加工图模式）
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PartDrawOverrides {
    /// 覆盖图幅（`None` = 按构件自动匹配）
    pub paper: Option<PaperSize>,
    /// 覆盖比例分母（`None` = 按构件包络自动匹配）
    pub forced_scale: Option<f64>,
    /// 图面语言
    pub lang: DrawingLanguage,
    /// 非标加工图绘制模式（仅 Machining 类条目消费）
    pub machining_mode: MachiningDrawingMode,
}

/// 部件图归集选项（语言 / 单张图幅与比例覆盖 / 加工图模式）
///
/// 容器级 `serde(default)`（评审 P3-12 预防项）：结构体反序列化允许整段缺省，
/// 字段级 default 兜底逐字段缺省，与手动 `Default` 实现口径一致。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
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
    /// 浮头钩圈组件（GB/T 151 浮头式换热器）
    HookRing {
        od_mm: f64,
        thickness_mm: f64,
        kind_label: String,
    },
    /// 浮头盖详图（盖板 + 管板侧止口 + 钩圈连接螺栓孔位，GB/T 151 浮头结构）
    FloatingHeadCover {
        od_mm: f64,
        thickness_mm: f64,
        spigot_od_mm: f64,
        spigot_depth_mm: f64,
        bolt_pcd_mm: f64,
        bolt_count: u32,
        gasket_od_mm: f64,
        gasket_id_mm: f64,
    },
    /// 入口防冲板 / 出口破涡器
    ImpingementPlate {
        kind_label: String,
        size_mm: f64,
        thickness_mm: f64,
        shell_dia_mm: f64,
    },
    /// 非标件自动加工图（`ModifiedFromStandard` / `CustomNonStandard` 自动触发）
    Machining {
        target: MachiningTarget,
        std_col: String,
        dev_summary: Option<String>,
    },
    /// 设备法兰垫片下料环板（NB/T 47024~47026-2012）
    GasketRing {
        od_mm: f64,
        id_mm: f64,
        thickness_mm: f64,
        gasket_std: String,
    },
    /// 吊耳零件详图（HG/T 21574-2018 SP 细部）
    LugDetail { rated_load_ton: f64 },
    /// 加强圈间断焊弧长等分展开（GB/T 150.3 §5.5.4）
    StiffenerWeld {
        contact_dia_mm: f64,
        ring_height_mm: f64,
        ring_thickness_mm: f64,
        section_label: String,
        on_inside: bool,
    },
    /// 塔盘支撑圈部件图
    TraySupport {
        tower_di_mm: f64,
        ring_width_mm: f64,
        ring_thickness_mm: f64,
        layer_count: u32,
        tray_spacing_mm: f64,
    },
    /// 平台排梁分段图（弧带展开）
    PlatformSeg {
        shell_r_mm: f64,
        sweep_angle_deg: f64,
        walk_width_mm: f64,
        guardrail_height_mm: f64,
        elevation_mm: f64,
    },
    /// 直梯 / 盘梯部件图
    LadderSeg {
        start_elevation_mm: f64,
        end_elevation_mm: f64,
        width_mm: f64,
        is_spiral: bool,
        shell_r_mm: f64,
        has_safety_cage: bool,
    },
    /// 企业非标自定义件加工图（形态线框 + 特征表）
    CustomSheet {
        shape: pv_model::CustomPartShape,
        enterprise_no: String,
        remark: String,
    },
    /// 衬里法兰翻边加工图
    LiningFlange {
        lining_label: String,
        lining_thickness_mm: f64,
        bolt_ext: pv_lining::BoltExtensionResult,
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
                // 官方依据：容器法兰现行标准为 NB/T 47020-2012（pv-standards 目录溯源版本）
                "NB/T 47020-2012",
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
            Self::HookRing {
                od_mm,
                thickness_mm,
                kind_label,
            } => build_hook_ring_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *od_mm,
                *thickness_mm,
                kind_label,
                over,
            ),
            Self::FloatingHeadCover {
                od_mm,
                thickness_mm,
                spigot_od_mm,
                spigot_depth_mm,
                bolt_pcd_mm,
                bolt_count,
                gasket_od_mm,
                gasket_id_mm,
            } => build_floating_head_cover_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *od_mm,
                *thickness_mm,
                *spigot_od_mm,
                *spigot_depth_mm,
                *bolt_pcd_mm,
                *bolt_count,
                *gasket_od_mm,
                *gasket_id_mm,
                over,
            ),
            Self::ImpingementPlate {
                kind_label,
                size_mm,
                thickness_mm,
                shell_dia_mm,
            } => build_impingement_plate_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                kind_label,
                *size_mm,
                *thickness_mm,
                *shell_dia_mm,
                over,
            ),
            Self::Machining {
                target,
                std_col,
                dev_summary,
            } => build_machining_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                std_col,
                dev_summary.as_deref(),
                target,
                over.machining_mode,
                over,
            ),
            Self::GasketRing {
                od_mm,
                id_mm,
                thickness_mm,
                gasket_std,
            } => build_gasket_ring_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *od_mm,
                *id_mm,
                *thickness_mm,
                gasket_std,
                over,
            ),
            Self::LugDetail { rated_load_ton } => {
                // SP 细部在归集端已验存在（find_sp_detail），此处兜底出简化详图
                match lug_ring_internals::find_sp_detail(*rated_load_ton) {
                    Some(detail) => lug_ring_internals::build_lug_detail_sheet(
                        doc,
                        part_no,
                        part_name,
                        material,
                        quantity,
                        *rated_load_ton,
                        detail,
                        over,
                    ),
                    None => build_machining_sheet(
                        doc,
                        part_no,
                        part_name,
                        material,
                        quantity,
                        "非标(按图)",
                        Some("吊耳规格超出 HG/T 21574 SP 系列表上限"),
                        &MachiningTarget::LiftingLug {
                            load_ton: *rated_load_ton,
                            projection_mm: 300.0,
                            thickness_mm: 16.0,
                            pin_dia_mm: 50.0,
                        },
                        over.machining_mode,
                        over,
                    ),
                }
            }
            Self::StiffenerWeld {
                contact_dia_mm,
                ring_height_mm,
                ring_thickness_mm,
                section_label,
                on_inside,
            } => lug_ring_internals::build_stiffener_weld_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *contact_dia_mm,
                *ring_height_mm,
                *ring_thickness_mm,
                section_label,
                *on_inside,
                over,
            ),
            Self::TraySupport {
                tower_di_mm,
                ring_width_mm,
                ring_thickness_mm,
                layer_count,
                tray_spacing_mm,
            } => lug_ring_internals::build_tray_support_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *tower_di_mm,
                *ring_width_mm,
                *ring_thickness_mm,
                *layer_count,
                *tray_spacing_mm,
                over,
            ),
            Self::PlatformSeg {
                shell_r_mm,
                sweep_angle_deg,
                walk_width_mm,
                guardrail_height_mm,
                elevation_mm,
            } => platform_ladder::build_platform_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *shell_r_mm,
                *sweep_angle_deg,
                *walk_width_mm,
                *guardrail_height_mm,
                *elevation_mm,
                over,
            ),
            Self::LadderSeg {
                start_elevation_mm,
                end_elevation_mm,
                width_mm,
                is_spiral,
                shell_r_mm,
                has_safety_cage,
            } => platform_ladder::build_ladder_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                *start_elevation_mm,
                *end_elevation_mm,
                *width_mm,
                *is_spiral,
                *shell_r_mm,
                *has_safety_cage,
                over,
            ),
            Self::CustomSheet {
                shape,
                enterprise_no,
                remark,
            } => custom_nonstd::build_custom_part_sheet(
                doc,
                part_no,
                part_name,
                material,
                quantity,
                shape,
                enterprise_no,
                remark,
                over,
            ),
            Self::LiningFlange {
                lining_label,
                lining_thickness_mm,
                bolt_ext,
            } => custom_nonstd::build_lining_flange_sheet(
                doc,
                part_no,
                part_name,
                lining_label,
                *lining_thickness_mm,
                bolt_ext,
                quantity,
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

/// 手孔密封面显式回退口径：模型 `AttachmentKind::Handhole` 无密封面型式字段，
/// 按所属手孔分册常用 RF 突面默认绘制（经标题栏非标覆写可修正）
const HANDHOLE_FALLBACK_FACING: &str = "RF";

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

    // 非标件自动加工图统一登记（`Machining` 类；图号在构建循环统一追加 M 后缀）。
    // 口径：仅 `ModifiedFromStandard` 或显式非标覆写（ov 触发的 `CustomNonStandard`）
    // 出加工图；标准件查无对照表项且无覆写时不误判出图（留扩展点）。
    let push_machining = |groups: &mut Vec<PartGroup>,
                          fingerprint: String,
                          id: NodeId,
                          title: String,
                          material: String,
                          unit_weight_kg: f64,
                          cutting_size: String,
                          std_col: String,
                          dev_summary: Option<String>,
                          instance_qty: u32,
                          target: MachiningTarget| {
        push_group(
            groups,
            fingerprint,
            id,
            PartDrawingKind::Machining,
            title,
            material,
            unit_weight_kg,
            cutting_size,
            std_col.clone(),
            instance_qty,
            PartBuildSpec::Machining {
                target,
                std_col,
                dev_summary,
            },
        );
    };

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
                    pn_mpa,
                    facing,
                    ..
                } => {
                    let flange_meta = doc.get_main_extra_meta(mc.id);
                    // 密封面型式：直接读取主构件 facing 字段（RF/MFM/TG/RJ 等真实配置值）；
                    // 模型未配置（空串）时显式回退 RF 突面并置 fallback 标记，图纸注明口径
                    let facing_blank = facing.trim().is_empty();
                    let eff_facing = if facing_blank {
                        "RF".to_string()
                    } else {
                        facing.trim().to_string()
                    };
                    // 模型未配置密封面时按 RF 回退并在图题如实注明（评审 P1-3 口径）
                    let flg_title = if facing_blank {
                        format!("{}（设备法兰零件图·密封面未配置按RF回退）", mc.name)
                    } else {
                        format!("{}（设备法兰零件图）", mc.name)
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
                        flg_title,
                        mc.material.clone(),
                        mc_wt,
                        format!("Φ{}×{}", fmt(*outer_diameter_mm), fmt(*height_mm)),
                        // 官方依据：容器法兰现行标准为 NB/T 47020-2012（pv-standards 目录溯源版本）
                        "NB/T 47020-2012".to_string(),
                        1,
                        PartBuildSpec::EquipFlange {
                            inner_diameter_mm: *inner_diameter_mm,
                            outer_diameter_mm: *outer_diameter_mm,
                            height_mm: *height_mm,
                            facing: eff_facing.clone(),
                        },
                    );
                    // 非标自动加工图（设备法兰，NB/T 47021~47023 比对；无覆写且查无表项不误判）
                    let ov = doc.get_standard_override(mc.id);
                    if let Some(ov) = ov {
                        let vf_type = if *height_mm > 80.0 {
                            pv_standards::VesselFlangeType::LongWeldNeck
                        } else {
                            pv_standards::VesselFlangeType::TypeAFlatWeld
                        };
                        let vf_rec = StandardsCatalog::find_vessel_flange(
                            vf_type,
                            (pn_mpa * 10.0).round() as u32,
                            inner_diameter_mm.round() as u32,
                        );
                        let vf_actual = pv_standards::VesselFlangeActual {
                            outer_diameter_mm: Some(*outer_diameter_mm),
                            bolt_circle_mm: (bcd > 0.0).then_some(bcd),
                            bolt_hole_dia_mm: None,
                            bolt_count: Some(*bolt_count),
                            thickness_c_mm: None,
                            total_height_h_mm: Some(*height_mm),
                            rf_dia_d_mm: None,
                            rf_height_f1_mm: None,
                        };
                        let vf_conf = pv_standards::check_vessel_flange_conformance(
                            vf_rec,
                            vf_actual,
                            Some(&ov),
                        );
                        if vf_conf.is_non_standard() {
                            let std_col = vf_conf.format_standard_column();
                            let dev = vf_conf.format_deviation_summary();
                            let (k_mm, l_mm) = vf_rec.map_or(
                                (
                                    outer_diameter_mm * 0.82,
                                    (outer_diameter_mm * 0.045).clamp(18.0, 36.0),
                                ),
                                |r| (r.bolt_circle, r.bolt_hole_dia),
                            );
                            let mach_fp = format!(
                                "Mach|EFlg|Di{}|Do{}|{std_col}|K{:.0}",
                                fmt(*inner_diameter_mm),
                                fmt(*outer_diameter_mm),
                                k_mm
                            );
                            push_machining(
                                &mut groups,
                                mach_fp,
                                mc.id,
                                format!("{}（非标设备法兰加工图）", mc.name),
                                mc.material.clone(),
                                mc_wt,
                                format!("Φ{}×{}", fmt(*outer_diameter_mm), fmt(*height_mm)),
                                std_col,
                                dev,
                                1,
                                MachiningTarget::Flange {
                                    dn_mm: *inner_diameter_mm,
                                    od_mm: *outer_diameter_mm,
                                    thickness_mm: (*height_mm * 0.4).max(20.0),
                                    bcd_mm: k_mm,
                                    hole_dia_mm: l_mm,
                                    bolt_count: *bolt_count,
                                    facing: eff_facing,
                                },
                            );
                        }
                    }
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
                MainComponentKind::Gasket {
                    inner_diameter_mm,
                    outer_diameter_mm,
                    thickness_mm,
                    radial_expand_mm,
                } => {
                    // 径向扩径非标垫片：内外径同步扩大 ΔD（几何按扩径后尺寸）
                    let eff_id = inner_diameter_mm + radial_expand_mm;
                    let eff_od = outer_diameter_mm + radial_expand_mm;
                    // TODO(扩展点): MainPartExtraMeta 暂无垫片标准/型式字段，默认按 NB/T 47024-2012 非金属软垫片口径；后续 meta 扩充后接入
                    let gsk_std = "NB/T 47024-2012";
                    let fp = format!(
                        "Gsk|Di{:.1}|Do{:.1}|t{}|Δ{}|{}",
                        fmt(eff_id),
                        fmt(eff_od),
                        fmt(*thickness_mm),
                        fmt(*radial_expand_mm),
                        mc.material.trim()
                    );
                    push_group(
                        &mut groups,
                        fp,
                        mc.id,
                        PartDrawingKind::FlangeOrManhole,
                        format!("{}（垫片下料零件图）", mc.name),
                        mc.material.clone(),
                        mc_wt,
                        format!("Φ{}×Φ{}×{}", fmt(eff_od), fmt(eff_id), fmt(*thickness_mm)),
                        gsk_std.to_string(),
                        1,
                        PartBuildSpec::GasketRing {
                            od_mm: eff_od,
                            id_mm: eff_id,
                            thickness_mm: *thickness_mm,
                            gasket_std: gsk_std.to_string(),
                        },
                    );
                    // 非标自动加工图（垫片，NB/T 47024~47026 比对；扩径>0 视为改自标准）
                    let gsk_ov = doc.get_standard_override(mc.id);
                    let gsk_conf = pv_standards::check_vessel_gasket_conformance(
                        StandardsCatalog::find_vessel_gasket(
                            pv_standards::VesselGasketKind::NonMetallicSoft,
                            inner_diameter_mm.round() as u32,
                            None,
                        ),
                        pv_standards::VesselGasketActual {
                            inner_dia_mm: Some(eff_id),
                            outer_dia_mm: Some(eff_od),
                            thickness_mm: Some(*thickness_mm),
                        },
                        gsk_ov.as_ref(),
                    );
                    let gsk_nonstd = *radial_expand_mm > 0.0
                        || matches!(
                            gsk_conf,
                            pv_standards::StandardConformance::ModifiedFromStandard { .. }
                        )
                        || (gsk_conf.is_non_standard() && gsk_ov.is_some());
                    if gsk_nonstd {
                        let std_col = gsk_conf.format_standard_column();
                        let dev = gsk_conf.format_deviation_summary();
                        let mach_fp = format!(
                            "Mach|Gsk|Di{:.1}|Do{:.1}|Δ{}|{std_col}",
                            fmt(eff_id),
                            fmt(eff_od),
                            fmt(*radial_expand_mm)
                        );
                        push_machining(
                            &mut groups,
                            mach_fp,
                            mc.id,
                            format!("{}（非标垫片加工图）", mc.name),
                            mc.material.clone(),
                            mc_wt,
                            format!("Φ{}×Φ{}×{}", fmt(eff_od), fmt(eff_id), fmt(*thickness_mm)),
                            std_col,
                            dev,
                            1,
                            MachiningTarget::Gasket {
                                od_mm: eff_od,
                                id_mm: eff_id,
                                thickness_mm: *thickness_mm,
                            },
                        );
                    }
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
            // 父构件壁厚（内加强圈贴合圆 / 塔内支撑圈口径推导用）
            let parent_thk = match mc.kind {
                MainComponentKind::Cylinder { thickness_mm, .. } => Some(thickness_mm),
                _ => None,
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
                        // 非标自动加工图（鞍座，NB/T 47065.1-2018 比对）
                        let ov = doc.get_standard_override(att.id);
                        let wrap_u32 = wrap_angle_deg.round() as u32;
                        let dn_u32 = parent_od.round() as u32;
                        let sad_rec = StandardsCatalog::find_saddle(st, wrap_u32, dn_u32);
                        let sad_actual = pv_standards::SaddleActual {
                            // 净高 h 与建模弹窗同口径：中心高 - 壳体外半径
                            axis_height_h_mm: Some((*center_height_mm - parent_od * 0.5).max(0.0)),
                            wrap_angle_deg: Some(*wrap_angle_deg),
                            base_plate_len_b1_mm: Some(*width_mm),
                            base_plate_width_b2_mm: None,
                        };
                        let sad_conf = pv_standards::check_saddle_conformance(
                            sad_rec,
                            sad_actual,
                            ov.as_ref(),
                        );
                        let sad_nonstd = matches!(
                            sad_conf,
                            pv_standards::StandardConformance::ModifiedFromStandard { .. }
                        ) || (sad_conf.is_non_standard() && ov.is_some());
                        if sad_nonstd {
                            let std_col = sad_conf.format_standard_column();
                            let dev = sad_conf.format_deviation_summary();
                            let mach_fp = format!(
                                "Mach|Saddle|{}|{}|wrap{:.0}|h{}|w{}|{std_col}",
                                st,
                                hole_kind,
                                wrap_angle_deg,
                                fmt(*center_height_mm),
                                fmt(*width_mm)
                            );
                            push_machining(
                                &mut groups,
                                mach_fp,
                                att.id,
                                format!("{}（非标鞍座加工图·{}端）", att.name, hole_kind),
                                att.material.clone(),
                                att_wt,
                                format!("底板 {}×{}×10", fmt(parent_od * 0.85), fmt(*width_mm)),
                                std_col,
                                dev,
                                1,
                                MachiningTarget::Saddle {
                                    di_mm: parent_od,
                                    wrap_deg: *wrap_angle_deg,
                                    height_mm: (*center_height_mm - parent_od * 0.5).max(0.0),
                                    width_mm: *width_mm,
                                    base_len_mm: parent_od * 0.85,
                                },
                            );
                        }
                    }
                    AttachmentKind::SupportLeg {
                        leg_type,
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
                        // 非标自动加工图（支腿，NB/T 47065.2-2018 比对）
                        let ov = doc.get_standard_override(att.id);
                        let series_group = match leg_type {
                            pv_model::LegType::TypeA => "A",
                            pv_model::LegType::TypeB => "B",
                            pv_model::LegType::TypeC => "CN",
                        };
                        let series_group = if series_group == "CN" {
                            "C"
                        } else {
                            series_group
                        };
                        let leg_rec =
                            StandardsCatalog::find_leg_support(series_group, *section_size_mm);
                        let leg_actual = pv_standards::LegSupportActual {
                            section_size_mm: Some(*section_size_mm),
                            height_mm: Some(*leg_height_mm),
                            base_width_mm: None,
                        };
                        let leg_conf = pv_standards::check_leg_support_conformance(
                            leg_rec,
                            None,
                            leg_actual,
                            ov.as_ref(),
                        );
                        let leg_nonstd = matches!(
                            leg_conf,
                            pv_standards::StandardConformance::ModifiedFromStandard { .. }
                        ) || (leg_conf.is_non_standard() && ov.is_some());
                        if leg_nonstd {
                            let std_col = leg_conf.format_standard_column();
                            let dev = leg_conf.format_deviation_summary();
                            let mach_fp = format!(
                                "Mach|Leg|n{}|h{}|sec{}|{std_col}",
                                leg_count,
                                fmt(*leg_height_mm),
                                fmt(*section_size_mm)
                            );
                            push_machining(
                                &mut groups,
                                mach_fp,
                                att.id,
                                format!("{}（非标支腿加工图）", att.name),
                                att.material.clone(),
                                att_wt / f64::from((*leg_count).max(1)),
                                format!("型钢 {}×{}", fmt(*section_size_mm), fmt(*leg_height_mm)),
                                std_col,
                                dev,
                                *leg_count,
                                MachiningTarget::LegSupport {
                                    count: *leg_count,
                                    height_mm: *leg_height_mm,
                                    section_mm: *section_size_mm,
                                    shell_dia_mm: parent_od,
                                },
                            );
                        }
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
                    // 吊耳（HG/T 21574-2018 比对；常规吊耳详图由 LugRingInternals 类补全）
                    AttachmentKind::LiftingLug {
                        lug_kind,
                        count: lug_count,
                        rated_load_ton,
                        projection_mm,
                        head_thk_mm,
                        pin_shaft_dia_mm,
                        ..
                    } => {
                        let lug_code = match lug_kind {
                            pv_model::LiftingLugKind::PlateSide => "SP",
                            pv_model::LiftingLugKind::TrunnionShaft => "AX",
                            pv_model::LiftingLugKind::TopPlate => "TP",
                            pv_model::LiftingLugKind::TailLug => "AP",
                        };
                        let ov = doc.get_standard_override(att.id);
                        let lug_rec = StandardsCatalog::find_lifting_lug(lug_code, *rated_load_ton);
                        let lug_actual = pv_standards::LiftingLugActual {
                            projection_mm: Some(*projection_mm),
                            thickness_or_dia_mm: Some(*head_thk_mm),
                            pin_hole_dia_mm: (*pin_shaft_dia_mm > 0.0).then_some(*pin_shaft_dia_mm),
                        };
                        let lug_conf = pv_standards::check_lifting_lug_conformance(
                            lug_rec,
                            lug_actual,
                            ov.as_ref(),
                        );
                        let lug_nonstd = matches!(
                            lug_conf,
                            pv_standards::StandardConformance::ModifiedFromStandard { .. }
                        ) || (lug_conf.is_non_standard() && ov.is_some());
                        if lug_nonstd {
                            let std_col = lug_conf.format_standard_column();
                            let dev = lug_conf.format_deviation_summary();
                            let (std_proj, std_thk, std_pin) = lug_rec
                                .map_or((*projection_mm, *head_thk_mm, 0.0), |r| {
                                    (r.projection_mm, r.thickness_or_dia_mm, r.pin_hole_dia_mm)
                                });
                            let mach_fp = format!(
                                "Mach|Lug|{lug_code}|t{:.0}|L{:.0}|{std_col}",
                                *rated_load_ton, *projection_mm
                            );
                            push_machining(
                                &mut groups,
                                mach_fp,
                                att.id,
                                format!("{}（非标吊耳加工图）", att.name),
                                att.material.clone(),
                                att_wt / f64::from((*lug_count).max(1)),
                                format!("板厚 {}×外伸 {}", fmt(std_thk.max(8.0)), fmt(std_proj)),
                                std_col,
                                dev,
                                *lug_count,
                                MachiningTarget::LiftingLug {
                                    load_ton: *rated_load_ton,
                                    projection_mm: *projection_mm,
                                    thickness_mm: (*head_thk_mm).max(std_thk * 0.5),
                                    pin_dia_mm: if *pin_shaft_dia_mm > 0.0 {
                                        *pin_shaft_dia_mm
                                    } else {
                                        std_pin
                                    },
                                },
                            );
                        } else {
                            // 常规吊耳详图（HG/T 21574-2018 SP 侧壁板式细部表；
                            // 非 SP 型式与超表上限暂留扩展点，不误出无据详图）
                            if *lug_kind == pv_model::LiftingLugKind::PlateSide
                                && let Some(sp) =
                                    lug_ring_internals::find_sp_detail(*rated_load_ton)
                            {
                                let fp = format!(
                                    "LugD|{lug_code}|t{:.0}|{}",
                                    *rated_load_ton,
                                    att.material.trim()
                                );
                                push_group(
                                    &mut groups,
                                    fp,
                                    att.id,
                                    PartDrawingKind::LugRingInternals,
                                    format!("{}（吊耳详图）", att.name),
                                    att.material.clone(),
                                    att_wt / f64::from((*lug_count).max(1)),
                                    format!(
                                        "板 {}×{}×{}",
                                        fmt(sp.pad_lsp_mm),
                                        fmt(sp.pad_len_mm),
                                        fmt(sp.pad_thk_mm)
                                    ),
                                    "HG/T 21574-2018".to_string(),
                                    *lug_count,
                                    PartBuildSpec::LugDetail {
                                        rated_load_ton: *rated_load_ton,
                                    },
                                );
                            }
                        }
                    }
                    // 加强圈间断焊弧长等分展开图（GB/T 150.3 §5.5.4）
                    AttachmentKind::StiffeningRing {
                        height_mm,
                        thickness_mm,
                        section,
                        ..
                    } => {
                        let section_label = if section.section_model.trim().is_empty() {
                            section.profile_kind.trim().to_string()
                        } else {
                            format!(
                                "{} {}",
                                section.profile_kind.trim(),
                                section.section_model.trim()
                            )
                        };
                        // 贴合圆：外圈贴壳体外壁；内圈贴内壁（内径 = OD − 2×壁厚，壁厚未知时退化为 OD）
                        let contact_dia = if section.on_inside {
                            parent_od - 2.0 * parent_thk.unwrap_or(0.0)
                        } else {
                            parent_od
                        };
                        let side_cn = if section.on_inside { "内" } else { "外" };
                        let fp = format!(
                            "RingW|D{:.0}|h{}|t{}|{}|{}",
                            contact_dia,
                            fmt(*height_mm),
                            fmt(*thickness_mm),
                            side_cn,
                            att.material.trim()
                        );
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::LugRingInternals,
                            format!("{}（加强圈间断焊展开图）", att.name),
                            att.material.clone(),
                            att_wt,
                            format!(
                                "{} {} 贴合Φ{}",
                                side_cn,
                                section_label.trim(),
                                fmt(contact_dia)
                            ),
                            "GB/T 150.3-2024".to_string(),
                            1,
                            PartBuildSpec::StiffenerWeld {
                                contact_dia_mm: contact_dia,
                                ring_height_mm: *height_mm,
                                ring_thickness_mm: *thickness_mm,
                                section_label: format!("{side_cn}{section_label}"),
                                on_inside: section.on_inside,
                            },
                        );
                    }
                    // 塔盘支撑圈部件图（GB/T 151 塔内件；配置了支撑圈宽才单独建圈）
                    AttachmentKind::TowerInternal {
                        internal_kind,
                        layer_count,
                        tray_spacing_mm,
                        diameter_mm,
                        support_ring_width_mm,
                        support_ring_thickness_mm,
                        ..
                    } if *support_ring_width_mm > 0.0 => {
                        let fp = format!(
                            "TraySup|D{}|w{}|t{}|{}",
                            fmt(*diameter_mm),
                            fmt(*support_ring_width_mm),
                            fmt(*support_ring_thickness_mm),
                            att.material.trim()
                        );
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::LugRingInternals,
                            format!("{}（塔盘支撑圈）", internal_kind.label()),
                            att.material.clone(),
                            att_wt / f64::from((*layer_count).max(1)),
                            format!(
                                "Φ{} 圈{}×{}",
                                fmt(*diameter_mm),
                                fmt(*support_ring_width_mm),
                                fmt(*support_ring_thickness_mm)
                            ),
                            "GB/T 151-2014".to_string(),
                            *layer_count,
                            PartBuildSpec::TraySupport {
                                tower_di_mm: (*diameter_mm)
                                    .max(parent_od - 2.0 * parent_thk.unwrap_or(0.0)),
                                ring_width_mm: *support_ring_width_mm,
                                ring_thickness_mm: (*support_ring_thickness_mm).max(8.0),
                                layer_count: *layer_count,
                                tray_spacing_mm: *tray_spacing_mm,
                            },
                        );
                    }
                    // 平台排梁分段图（HG/T 21543：弧带展开 + 格栅 + 护栏立柱）
                    AttachmentKind::Platform {
                        sweep_angle_deg,
                        width_mm,
                        guardrail_height_mm,
                        elevation_mm,
                        ..
                    } => {
                        let shell_r = parent_od * 0.5;
                        let fp = format!(
                            "Plat|R{:.0}|W{}|{}deg|{}",
                            shell_r,
                            fmt(*width_mm),
                            *sweep_angle_deg,
                            att.material.trim()
                        );
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::LadderPlatform,
                            format!("{}（平台排梁分段图）", att.name),
                            att.material.clone(),
                            att_wt,
                            format!(
                                "EL+{} 弧带 R{}×{}° 宽{}",
                                fmt(*elevation_mm),
                                fmt(shell_r),
                                fmt(*sweep_angle_deg),
                                fmt(*width_mm)
                            ),
                            "HG/T 21543-2009".to_string(),
                            1,
                            PartBuildSpec::PlatformSeg {
                                shell_r_mm: shell_r,
                                sweep_angle_deg: *sweep_angle_deg,
                                walk_width_mm: *width_mm,
                                guardrail_height_mm: *guardrail_height_mm,
                                elevation_mm: *elevation_mm,
                            },
                        );
                    }
                    // 直梯 / 盘梯分段图（GB 4053）
                    AttachmentKind::Ladder {
                        start_elevation_mm,
                        end_elevation_mm,
                        width_mm,
                        is_spiral,
                        has_safety_cage,
                        ..
                    } => {
                        let shell_r = parent_od * 0.5;
                        let fp = format!(
                            "Ladder|E{}~{}|w{}|{}|{}",
                            fmt(*start_elevation_mm),
                            fmt(*end_elevation_mm),
                            fmt(*width_mm),
                            if *is_spiral { "spiral" } else { "straight" },
                            att.material.trim()
                        );
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::LadderPlatform,
                            format!(
                                "{}（{}分段图）",
                                att.name,
                                if *is_spiral { "盘梯" } else { "直梯" }
                            ),
                            att.material.clone(),
                            att_wt,
                            format!(
                                "EL{}~EL{} 梯宽{}",
                                fmt(*start_elevation_mm),
                                fmt(*end_elevation_mm),
                                fmt(*width_mm)
                            ),
                            "GB 4053.1~4053.3".to_string(),
                            1,
                            PartBuildSpec::LadderSeg {
                                start_elevation_mm: *start_elevation_mm,
                                end_elevation_mm: *end_elevation_mm,
                                width_mm: *width_mm,
                                is_spiral: *is_spiral,
                                shell_r_mm: shell_r,
                                has_safety_cage: *has_safety_cage,
                            },
                        );
                    }
                    // 企业非标自定义件加工图（按几何形态出线框与特征表）
                    AttachmentKind::CustomPart {
                        part_no,
                        shape,
                        remark,
                        ..
                    } => {
                        let ent_no = if part_no.trim().is_empty() {
                            "企业图号待编"
                        } else {
                            part_no.trim()
                        };
                        let purch_tag = if att.material.trim().is_empty() {
                            String::new()
                        } else {
                            att.material.trim().to_string()
                        };
                        let shape_tag = match shape {
                            pv_model::CustomPartShape::Box { .. } => "box",
                            pv_model::CustomPartShape::Cylinder { .. } => "cyl",
                            pv_model::CustomPartShape::RevolvedProfile { .. } => "rev",
                            pv_model::CustomPartShape::ExternalMesh { .. } => "mesh",
                            pv_model::CustomPartShape::ImportedBrep { .. } => "brep",
                        };
                        let fp = format!("Custom|{ent_no}|{shape_tag}|{purch_tag}");
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::CustomOrLining,
                            format!("{}（企业非标加工图）", att.name),
                            att.material.clone(),
                            att_wt,
                            format!("企业图号 {ent_no}"),
                            "企业非标(按图)".to_string(),
                            1,
                            PartBuildSpec::CustomSheet {
                                shape: shape.clone(),
                                enterprise_no: ent_no.to_string(),
                                remark: remark.trim().to_string(),
                            },
                        );
                    }
                    AttachmentKind::Nozzle {
                        dn_mm,
                        pn_mpa,
                        wall_thickness_mm,
                        has_repad,
                        is_manhole,
                        flange_spec,
                        ..
                    } => {
                        // 人孔 / 手孔成套详图（勾选生成；显式取消勾选优先于默认）
                        let wants_manhole = flange_spec.should_generate_part_drawing(*is_manhole);
                        let mh_std = flange_spec.manhole_standard.trim().to_string();
                        let mh_face = flange_spec.manhole_facing.trim().to_string();
                        if wants_manhole {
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
                                    mh_std_hint: mh_std.clone(),
                                    mh_face_hint: mh_face.clone(),
                                    flange_face_fallback: flange_spec.facing.trim().to_string(),
                                    open_dir: flange_spec.manhole_open_dir.trim().to_string(),
                                    custom_h1_mm: flange_spec.manhole_h1_mm,
                                },
                            );
                        }
                        // 非标自动加工图（人孔 / 手孔，HG/T 21514~21535 比对；
                        // 显式取消常规详图不影响非标加工图自动出图）
                        let mh_ov = doc.get_standard_override(att.id);
                        if let Some(mh_ov) = mh_ov {
                            let face_q = if mh_face.trim().is_empty() {
                                flange_spec.facing.trim()
                            } else {
                                mh_face.trim()
                            };
                            let mh_rec = StandardsCatalog::find_manhole_handhole_exact(
                                *is_manhole,
                                if mh_std.trim().is_empty() {
                                    None
                                } else {
                                    Some(mh_std.trim())
                                },
                                if face_q.is_empty() {
                                    None
                                } else {
                                    Some(face_q)
                                },
                                dn_mm.round() as u32,
                                *pn_mpa,
                            );
                            let mh_actual = pv_standards::ManholeHandholeActual {
                                flange_od_mm: None,
                                total_height_mm: (flange_spec.manhole_h1_mm > 0.0)
                                    .then_some(flange_spec.manhole_h1_mm),
                                neck_od_mm: None,
                                neck_thk_mm: Some(*wall_thickness_mm),
                                bolt_circle_mm: None,
                                bolt_count: None,
                            };
                            let mh_conf = pv_standards::check_manhole_handhole_conformance(
                                mh_rec,
                                mh_actual,
                                Some(&mh_ov),
                            );
                            if mh_conf.is_non_standard() {
                                let std_col = mh_conf.format_standard_column();
                                let dev = mh_conf.format_deviation_summary();
                                let (od_mm, h_mm, k_mm, n_holes) =
                                    mh_rec.map_or((dn_mm + 220.0, 260.0, dn_mm + 150.0, 8), |r| {
                                        (
                                            r.flange_od_mm,
                                            r.total_height_mm,
                                            r.bolt_circle_mm,
                                            r.bolt_count,
                                        )
                                    });
                                let mach_fp = format!(
                                    "Mach|MH|DN{}|{std_col}|D{:.0}|H{:.0}",
                                    fmt(*dn_mm),
                                    od_mm,
                                    h_mm
                                );
                                push_machining(
                                    &mut groups,
                                    mach_fp,
                                    att.id,
                                    format!(
                                        "{}（{}非标加工图）",
                                        att.name,
                                        if *is_manhole { "人孔" } else { "手孔" }
                                    ),
                                    att.material.clone(),
                                    att_wt,
                                    format!("DN{}×Φ{:.0}", fmt(*dn_mm), od_mm),
                                    std_col,
                                    dev,
                                    1,
                                    MachiningTarget::Flange {
                                        dn_mm: *dn_mm,
                                        od_mm,
                                        thickness_mm: (*wall_thickness_mm).max(10.0),
                                        bcd_mm: k_mm,
                                        hole_dia_mm: (od_mm - k_mm) * 0.4,
                                        bolt_count: n_holes,
                                        facing: face_q.to_string(),
                                    },
                                );
                            }
                        }
                        // 接管法兰零件图（勾选生成；普通接管默认不生成，非标自动出图见提交3）
                        if !*is_manhole {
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
                            if flange_spec.should_generate_part_drawing(false) {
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
                                        facing: facing.clone(),
                                        std_ref,
                                    },
                                );
                            }
                            // 非标自动加工图（管法兰，pv_standards::conformance 比对）：
                            // 显式取消常规零件图（generate_part_drawing=false）不影响非标加工图自动出图
                            let ov = doc.get_standard_override(att.id);
                            let series_b = flange_spec.pipe_series.trim().eq_ignore_ascii_case("B");
                            let conf = pv_standards::check_pipe_flange_conformance(
                                std_rec,
                                "",
                                ov.as_ref(),
                                series_b,
                            );
                            let flg_nonstd = matches!(
                                conf,
                                pv_standards::StandardConformance::ModifiedFromStandard { .. }
                            ) || (conf.is_non_standard() && ov.is_some());
                            if flg_nonstd {
                                let std_col = conf.format_standard_column();
                                let dev = conf.format_deviation_summary();
                                let (k_mm, l_mm, n_holes) = std_rec
                                    .map_or((od * 0.80, (od * 0.05).clamp(14.0, 30.0), 8), |r| {
                                        (r.bolt_circle, r.bolt_hole_dia, r.bolt_count)
                                    });
                                let mach_fp = format!(
                                    "Mach|Flg|DN{}|{std_col}|D{:.0}|K{:.0}|t{:.0}",
                                    fmt(*dn_mm),
                                    od,
                                    k_mm,
                                    thk
                                );
                                push_machining(
                                    &mut groups,
                                    mach_fp,
                                    att.id,
                                    format!("{}（非标法兰加工图）", att.name),
                                    flange_spec
                                        .effective_flange_material(&att.material)
                                        .to_string(),
                                    att_wt,
                                    format!("DN{}×Φ{:.0}×{:.0}", fmt(*dn_mm), od, thk),
                                    std_col,
                                    dev,
                                    1,
                                    MachiningTarget::Flange {
                                        dn_mm: *dn_mm,
                                        od_mm: od,
                                        thickness_mm: thk,
                                        bcd_mm: k_mm,
                                        hole_dia_mm: l_mm,
                                        bolt_count: n_holes,
                                        facing: facing.clone(),
                                    },
                                );
                            }
                        }
                    }
                    AttachmentKind::Handhole {
                        dn_mm,
                        pn_mpa,
                        is_quick_open,
                        ..
                    } => {
                        let std_hint =
                            pv_standards::select_handhole_series(*pn_mpa, *is_quick_open)
                                .map_or("21514", |s| s.code);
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
                                // 模型手孔无密封面字段：按所属分册常用 RF 突面回退并标注，其它型式可经非标覆写修正
                                mh_face_hint: HANDHOLE_FALLBACK_FACING.to_string(),
                                flange_face_fallback: HANDHOLE_FALLBACK_FACING.to_string(),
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
                    // 浮头钩圈组件（GB/T 151-2014 浮头式换热器成套拆图）
                    AttachmentKind::InternalBaffleOrPipe {
                        baffle_kind: InternalBaffleKind::FloatingHeadHookRing,
                        size_mm,
                        thickness_mm,
                        ..
                    } => {
                        let shell_di = mc.kind.end_diameter_mm().max(*size_mm);
                        let fp = format!(
                            "HookRing|Do{:.0}|t{}|{}",
                            fmt(*size_mm),
                            fmt(*thickness_mm),
                            att.material.trim()
                        );
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::Tubesheet,
                            format!("{}（浮头钩圈组件图）", att.name),
                            att.material.clone(),
                            att_wt,
                            format!("Φ{}×{}", fmt(*size_mm), fmt(*thickness_mm)),
                            "GB/T 151-2014".to_string(),
                            1,
                            PartBuildSpec::HookRing {
                                od_mm: (*size_mm).max(shell_di * 0.85),
                                thickness_mm: *thickness_mm,
                                kind_label: "B型钩圈组件".to_string(),
                            },
                        );
                        // 浮头盖与钩圈成对出图（GB/T 151 浮头结构：盖板+管板侧止口+钩圈螺栓孔位）
                        let cover_od = (*size_mm).max(shell_di * 0.85) - 2.0;
                        let spigot_od = (*size_mm).max(cover_od * 0.6) - 2.0;
                        let spigot_depth = ((*thickness_mm) * 0.5).max(12.0);
                        let cover_fp = format!(
                            "FHCover|D{:.0}|t{}|{}",
                            fmt(cover_od),
                            fmt(*thickness_mm),
                            att.material.trim()
                        );
                        push_group(
                            &mut groups,
                            cover_fp,
                            att.id,
                            PartDrawingKind::Tubesheet,
                            format!("{}（浮头盖详图·管板侧止口+钩圈螺栓孔）", att.name),
                            att.material.clone(),
                            att_wt,
                            format!(
                                "Φ{}×{} 止口Φ{}",
                                fmt(cover_od),
                                fmt(*thickness_mm),
                                fmt(spigot_od)
                            ),
                            "GB/T 151-2014".to_string(),
                            1,
                            PartBuildSpec::FloatingHeadCover {
                                od_mm: cover_od,
                                thickness_mm: (*thickness_mm).max(16.0),
                                spigot_od_mm: spigot_od,
                                spigot_depth_mm: spigot_depth,
                                bolt_pcd_mm: (cover_od + spigot_od) * 0.5,
                                bolt_count: 16,
                                gasket_od_mm: spigot_od + 24.0,
                                gasket_id_mm: spigot_od - 24.0,
                            },
                        );
                    }
                    // 入口防冲板 / 出口破涡器（GB/T 151 / HG/T 20583 内件）
                    AttachmentKind::InternalBaffleOrPipe {
                        baffle_kind:
                            b @ (InternalBaffleKind::ImpingementPlate
                            | InternalBaffleKind::VortexBreaker),
                        size_mm,
                        thickness_mm,
                        ..
                    } => {
                        let kind_label = b.label();
                        let shell_di = mc.kind.end_diameter_mm().max(600.0);
                        let fp = format!(
                            "Imp|{}|w{:.0}|t{}|{}",
                            kind_label,
                            fmt(*size_mm),
                            fmt(*thickness_mm),
                            att.material.trim()
                        );
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::Tubesheet,
                            format!("{}（{}零件图）", att.name, kind_label),
                            att.material.clone(),
                            att_wt,
                            format!(
                                "{}×{}×{}",
                                fmt(*size_mm),
                                fmt(*size_mm * 0.4),
                                fmt(*thickness_mm)
                            ),
                            "GB/T 151-2014".to_string(),
                            1,
                            PartBuildSpec::ImpingementPlate {
                                kind_label: kind_label.to_string(),
                                size_mm: *size_mm,
                                thickness_mm: *thickness_mm,
                                shell_dia_mm: shell_di,
                            },
                        );
                    }
                    // 其余内件（评审 P3-5：分布管/中心立管/螺旋导流叶片/壳程纵向隔板/
                    // 溢流挡板/夹套螺旋导板/内部斜梯——通用内件零件图通道，
                    // 内附件类别全覆盖；标准列溯源 pv-standards: HG/T 20583-2020 内件制造规定）
                    AttachmentKind::InternalBaffleOrPipe {
                        baffle_kind: b,
                        size_mm,
                        thickness_mm,
                        ..
                    } => {
                        let kind_label = b.label();
                        let fp = format!(
                            "Int|{}|s{:.0}|t{}|{}",
                            kind_label,
                            fmt(*size_mm),
                            fmt(*thickness_mm),
                            att.material.trim()
                        );
                        push_group(
                            &mut groups,
                            fp,
                            att.id,
                            PartDrawingKind::LugRingInternals,
                            format!("{}（{}零件图）", att.name, kind_label),
                            att.material.clone(),
                            att_wt,
                            format!(
                                "{}×{}×{}",
                                fmt(*size_mm),
                                fmt(*size_mm * 0.4),
                                fmt(*thickness_mm)
                            ),
                            "HG/T 20583-2020".to_string(),
                            1,
                            PartBuildSpec::ImpingementPlate {
                                kind_label: kind_label.to_string(),
                                size_mm: *size_mm,
                                thickness_mm: *thickness_mm,
                                shell_dia_mm: mc.kind.end_diameter_mm().max(600.0),
                            },
                        );
                    }
                    _ => {}
                }
            }
        }
    }

    // 衬里法兰翻边加工图（LiningSpec.extend_bolts 启用时全局追加一张；
    // 锚定第一台设备法兰的图号件号，无设备法兰时锚定首件主构件）
    if doc.lining.kind != pv_model::LiningKind::None
        && doc.lining.extend_bolts
        && doc.lining.thickness_mm > 0.0
    {
        let anchor = doc
            .assemblies
            .iter()
            .flat_map(|a| a.main_chain.iter())
            .find(|m| matches!(m.kind, MainComponentKind::EquipmentFlange { .. }))
            .or_else(|| {
                doc.assemblies
                    .iter()
                    .flat_map(|a| a.main_chain.iter())
                    .next()
            });
        if let Some(anchor) = anchor {
            // TODO(溯源): 基准螺柱长度 80mm 按 HG/T 20613 常用 M24 双头螺柱初值取，
            // 精确基准长度应由法兰装配图紧固件明细回填。
            let bolt_ext =
                pv_lining::compute_extended_bolt_length(80.0, doc.lining.thickness_mm, 2);
            let flange_qty = doc
                .assemblies
                .iter()
                .flat_map(|a| a.main_chain.iter())
                .filter(|m| matches!(m.kind, MainComponentKind::EquipmentFlange { .. }))
                .count()
                .max(1);
            let fp = format!(
                "LiningFlg|{}|t{:.1}|x{}",
                doc.lining.kind.label(),
                doc.lining.thickness_mm,
                flange_qty
            );
            push_group(
                &mut groups,
                fp,
                anchor.id,
                PartDrawingKind::CustomOrLining,
                "衬里法兰翻边加工图".to_string(),
                doc.lining.kind.label().to_string(),
                0.0,
                format!(
                    "翻边厚 {:.1} 螺栓→{}",
                    doc.lining.thickness_mm, bolt_ext.recommended_bolt_length_mm
                ),
                "HG/T 20613-2009".to_string(),
                u32::try_from(flange_qty).unwrap_or(1),
                PartBuildSpec::LiningFlange {
                    lining_label: doc.lining.kind.label().to_string(),
                    lining_thickness_mm: doc.lining.thickness_mm,
                    bolt_ext,
                },
            );
        }
    }

    // 聚合组 → 独立部件图（图号 = {设备位号}-{总图件号}；加工图追加 M 后缀、
    // 衬里翻边图追加 L 后缀、浮头盖追加 C 后缀（三者均与锚定件的普通零件图
    // 共用总图件号，后缀避免同号冲突）；覆盖项按图号生效）
    let mut entries = Vec::with_capacity(groups.len());
    for g in groups {
        let is_machining = g.kind == PartDrawingKind::Machining;
        let is_lining = matches!(g.spec, PartBuildSpec::LiningFlange { .. });
        let is_cover = matches!(g.spec, PartBuildSpec::FloatingHeadCover { .. });
        let part_no = if g.item_no > 0 {
            if is_machining {
                format!("{tag}-{:02}M", g.item_no)
            } else if is_lining {
                format!("{tag}-{:02}L", g.item_no)
            } else if is_cover {
                format!("{tag}-{:02}C", g.item_no)
            } else {
                format!("{tag}-{:02}", g.item_no)
            }
        } else if is_machining {
            format!("{tag}-XXM")
        } else if is_lining {
            format!("{tag}-XXL")
        } else if is_cover {
            format!("{tag}-XXC")
        } else {
            format!("{tag}-XX")
        };
        let paper_target =
            options
                .paper_overrides
                .get(&part_no)
                .copied()
                .unwrap_or(if is_machining {
                    PartPaperTarget::A4
                } else {
                    PartPaperTarget::A2
                });
        let over = PartDrawOverrides {
            paper: Some(paper_target.to_paper_size()),
            forced_scale: options.scale_overrides.get(&part_no).copied(),
            lang: options.language,
            machining_mode: options.machining_mode,
        };
        let total_weight_kg = g.unit_weight_kg * f64::from(g.quantity);
        let mut sheet = g
            .spec
            .build(doc, &part_no, &g.title_base, &g.material, g.quantity, &over);
        // 标题栏附加栏：所属总图号 / 总图件号 / 单重 / 总重 / 下料尺寸（加工图附非标标注）
        let drawn_scale = sheet.scale;
        let resolved_paper = over.paper.unwrap_or(PartPaperTarget::A2.to_paper_size());
        let ext = common::TitleExtension {
            master_drawing_no: &master_no,
            master_item_no: g.item_no,
            unit_weight_kg: g.unit_weight_kg,
            total_weight_kg,
            cutting_size: &g.cutting_size,
            quantity: g.quantity,
            nonstandard_note: if is_machining {
                Some(g.standard_ref.as_str())
            } else {
                None
            },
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
            is_nonstandard: is_machining,
            nonstandard_note: if is_machining {
                // 非标备注取 conformance 偏差摘要（PartBuildSpec::Machining 携带）
                if let PartBuildSpec::Machining { dev_summary, .. } = &g.spec {
                    dev_summary.clone()
                } else {
                    None
                }
            } else {
                None
            },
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

    // 落盘循环会消耗条目；清单目录先借用收集轻量快照
    let catalog_rows: Vec<catalog::CatalogRow> =
        entries.iter().map(catalog::CatalogRow::from).collect();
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

    // 同步产出部件图清单目录（xlsx + csv），失败不阻断已成功落盘的图纸包
    let mut catalog_files = Vec::new();
    match catalog::write_catalog_files(dir, &catalog_rows) {
        Ok(paths) => catalog_files = paths,
        Err(e) => warnings.push(format!("部件图清单目录生成失败（不影响图纸导出）: {e}")),
    }

    Ok(PartDrawingBundleReport {
        output_dir: dir.display().to_string(),
        part_count: files.len(),
        files,
        warnings,
        catalog_files,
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

    /// 测试用默认覆盖项（自动图幅/比例、中文图面、按比例加工图）
    fn default_overrides() -> PartDrawOverrides {
        PartDrawOverrides {
            paper: None,
            forced_scale: None,
            lang: DrawingLanguage::Chinese,
            machining_mode: MachiningDrawingMode::Proportional,
        }
    }

    /// 测试用默认归集选项（无图幅/比例覆盖、中文、按比例加工图）
    fn default_collect_options() -> PartDrawingCollectOptions {
        PartDrawingCollectOptions {
            language: DrawingLanguage::Chinese,
            paper_overrides: Default::default(),
            scale_overrides: Default::default(),
            machining_mode: MachiningDrawingMode::Proportional,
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

    /// 构造 V-600 单筒节卧式储罐 + DN200 PN2.5 带颈对焊接管 N1
    fn build_single_shell_nozzle_doc() -> PvDocument {
        use pv_model::{
            Attachment, AttachmentKind, MainComponent, MainComponentKind, NozzleFlangeSpec,
            Orientation, PartVisual, WorkMode,
        };

        let mut doc = PvDocument {
            schema_version: 1,
            title: "V-600_单筒节卧式储罐.pvdoc".to_string(),
            dirty: false,
            work_mode: WorkMode::Design,
            meta: pv_model::ProjectMeta {
                equipment_tag: "V-600".to_string(),
                equipment_name: "单筒节卧式储罐".to_string(),
                ..pv_model::ProjectMeta::default()
            },
            lining: pv_model::LiningSpec::default(),
            assemblies: Vec::new(),
            notes: Vec::new(),
            checkpoints: Vec::new(),
            next_node_id: 6000,
        };
        let ap_id = doc.alloc_id();
        let nozzle_id = doc.alloc_id();
        let main_chain = vec![MainComponent {
            id: doc.alloc_id(),
            name: "筒体".to_string(),
            material: "Q345R".to_string(),
            density_kg_m3: 7850.0,
            kind: MainComponentKind::Cylinder {
                inner_diameter_mm: 600.0,
                thickness_mm: 10.0,
                length_mm: 2000.0,
            },
            visual: PartVisual::rgb(90, 90, 90),
            mfg: pv_model::MfgStatus::default(),
            attachments: vec![Attachment {
                id: nozzle_id,
                name: "N1(物料入口)".to_string(),
                material: "20#".to_string(),
                density_kg_m3: 7850.0,
                kind: AttachmentKind::Nozzle {
                    dn_mm: 200.0,
                    projection_mm: 300.0,
                    wall_thickness_mm: 8.0,
                    axial_offset_mm: 700.0,
                    angle_deg: 90.0,
                    has_repad: false,
                    pn_mpa: 2.5,
                    is_manhole: false,
                    flange_spec: NozzleFlangeSpec {
                        standard: "HG/T 20592-2009".to_string(),
                        flange_type: "WN".to_string(),
                        // 普通接管显式取消常规零件图：非标时仍应自动出加工图
                        generate_part_drawing: Some(false),
                        ..NozzleFlangeSpec::default()
                    },
                },
                visual: PartVisual::rgb(60, 180, 90),
                mfg: pv_model::MfgStatus::default(),
            }],
        }];
        doc.assemblies.push(pv_model::AssemblyPoint {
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
    fn test_modified_flange_auto_generates_a4_machining_drawing() -> Result<(), String> {
        let mut doc = build_single_shell_nozzle_doc();
        // 对 N1 管口法兰塞非标覆写：外径较 HG/T 20592 标准表 +25mm，触发 ModifiedFromStandard
        let nozzle_id = doc.assemblies[0].main_chain[0].attachments[0].id;
        let std_rec = StandardsCatalog::find_flange_by_standard_name(
            "HG/T 20592-2009",
            pv_standards::FlangeType::WeldNeck,
            25.0,
            200.0,
        )
        .map(|x| x.record)
        .ok_or_else(|| "WN DN200 PN25 应能从统一表精确命中".to_string())?;
        let std_od = std_rec.flange_od;
        doc.set_standard_override(
            nozzle_id,
            Some(&pv_standards::StandardDimOverride {
                outer_diameter_mm: Some(std_od + 25.0),
                ..pv_standards::StandardDimOverride::default()
            }),
        );
        let test_override = doc.get_standard_override(nozzle_id);
        assert!(test_override.is_some(), "法兰尺寸覆写应写入文档侧表");
        let test_conformance = pv_standards::check_pipe_flange_conformance(
            Some(std_rec),
            "",
            test_override.as_ref(),
            false,
        );
        assert!(
            test_conformance.is_modified(),
            "覆写应得到改制状态: {test_conformance:?}"
        );
        let scene = evaluate_document(&doc);
        let entries = collect_part_drawings_with_options(&doc, &scene, &default_collect_options());

        // 1) 非标接管法兰自动生成独立加工图（普通接管未勾选常规零件图）
        let machining: Vec<&PartDrawingEntry> = entries
            .iter()
            .filter(|e| e.kind == PartDrawingKind::Machining)
            .collect();
        assert!(
            !machining.is_empty(),
            "ModifiedFromStandard 管法兰必须自动生成独立加工图，实际条目: {:?}",
            entries
                .iter()
                .map(|e| (e.part_no.as_str(), e.title.as_str()))
                .collect::<Vec<_>>()
        );
        let mach = machining
            .iter()
            .copied()
            .find(|entry| entry.standard_ref.contains("非标(改自 HG/T 20592-2009"))
            .ok_or_else(|| "标准改制法兰应生成对应的非标加工图".to_string())?;
        // 2) 加工图目标图幅为 A4 语义
        assert_eq!(
            mach.paper_target,
            PartPaperTarget::A4,
            "非标加工图应按 A4 语义图幅出图"
        );
        // 2b) A4→A3 回归（评审 P2-1）：基线 PaperSize 无 A4 变体时，
        // A4 语义目标映射相邻图幅 A3（与 to_paper_size 注释一致，非 A2）
        assert_eq!(
            mach.paper_target.to_paper_size(),
            PaperSize::A3,
            "PartPaperTarget::A4 应映射相邻图幅 A3，而非 A2"
        );
        // 3) 非标标注与「非标(改自 …)」标准列
        assert!(mach.is_nonstandard, "加工图条目应标记非标");
        assert!(
            mach.standard_ref.contains("非标(改自"),
            "标准列应为「非标(改自 …)」，实际: {}",
            mach.standard_ref
        );
        assert!(mach.nonstandard_note.is_some(), "加工图应携带偏差明细备注");
        // 4) 图号绑定总图件号且唯一（M 后缀区别常规零件图）
        assert!(
            mach.part_no.starts_with("V-600-") && mach.part_no.ends_with('M'),
            "加工图图号应为 V-600-{{件号}}M 形式（件号为绑定的总图件号），实际: {}",
            mach.part_no
        );
        assert!(mach.master_item_no >= 1, "加工图应绑定有效总图件号");
        // 5) 加工图图幅实体非空（含参数表与非标标题文字）
        assert!(
            !mach.sheet.entities.is_empty(),
            "加工图应包含参数表/视图实体"
        );
        Ok(())
    }

    #[test]
    fn test_bes_hx_generates_tubesheet_baffle_floating_head_hook_ring() {
        let mut doc = presets::preset_aes_floating_head_exchanger();
        // 在壳程主筒体之后增补浮头管板（tubesheet_kind = 浮头管板）主构件
        let ft_id = doc.alloc_id();
        let hook_id = doc.alloc_id();
        let imp_id = doc.alloc_id();
        let ts_meta = pv_model::MainPartExtraMeta {
            tubesheet_kind: "浮头管板".to_string(),
            ..pv_model::MainPartExtraMeta::default()
        };
        if let Ok(json) = serde_json::to_string(&ts_meta) {
            doc.meta
                .extra_params
                .insert(format!("__main_extra.{ft_id}"), json);
        }
        let ap = &mut doc.assemblies[0];
        let insert_pos = ap
            .main_chain
            .iter()
            .position(|m| m.name.contains("外头盖设备法兰"))
            .unwrap_or(ap.main_chain.len());
        ap.main_chain.insert(
            insert_pos,
            pv_model::MainComponent {
                id: ft_id,
                name: "浮头管板".to_string(),
                material: "16MnIII".to_string(),
                density_kg_m3: 7850.0,
                kind: MainComponentKind::Tubesheet {
                    outer_diameter_mm: 1120.0,
                    thickness_mm: 60.0,
                    tube_od_mm: 25.0,
                    tube_pitch_mm: 32.0,
                    hole_count: 560,
                },
                visual: pv_model::PartVisual::rgb(200, 60, 90),
                mfg: pv_model::MfgStatus::default(),
                attachments: Vec::new(),
            },
        );
        // 壳程主筒体增补浮头钩圈组件与入口防冲板内部附件
        let shell = ap
            .main_chain
            .iter_mut()
            .find(|m| m.name.contains("壳程主筒体"));
        assert!(shell.is_some(), "preset 应含壳程主筒体");
        let Some(shell) = shell else {
            return;
        };
        shell.attachments.push(pv_model::Attachment {
            id: hook_id,
            name: "B型浮头钩圈".to_string(),
            material: "16MnIII".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::FloatingHeadHookRing,
                axial_offset_mm: 4520.0,
                angle_deg: 0.0,
                size_mm: 1120.0,
                thickness_mm: 40.0,
            },
            visual: pv_model::PartVisual::rgb(150, 120, 60),
            mfg: pv_model::MfgStatus::default(),
        });
        shell.attachments.push(pv_model::Attachment {
            id: imp_id,
            name: "入口防冲板".to_string(),
            material: "16MnIII".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::ImpingementPlate,
                axial_offset_mm: 380.0,
                angle_deg: 0.0,
                size_mm: 500.0,
                thickness_mm: 12.0,
            },
            visual: pv_model::PartVisual::rgb(120, 150, 60),
            mfg: pv_model::MfgStatus::default(),
        });

        let scene = evaluate_document(&doc);
        let entries = collect_part_drawings_with_options(&doc, &scene, &default_collect_options());
        let titles: Vec<String> = entries.iter().map(|e| e.title.clone()).collect();
        let nos = entries
            .iter()
            .map(|e| e.part_no.as_str())
            .collect::<Vec<_>>();

        // 1) 固定管板与浮头管板自动拆为两张独立图号
        let fixed = entries.iter().find(|e| e.title.contains("固定管板"));
        let floating = entries.iter().find(|e| e.title.contains("浮头管板"));
        assert!(
            fixed.is_some() && floating.is_some(),
            "AES 换热器应同时出固定管板与浮头管板零件图，实际标题: {titles:?}"
        );
        let fixed = fixed.unwrap_or(&entries[0]);
        let floating = floating.unwrap_or(&entries[entries.len() - 1]);
        assert_ne!(
            fixed.part_no, floating.part_no,
            "固定/浮头管板按指纹自动拆独立图号"
        );
        // 2) 折流板图
        assert!(
            titles.iter().any(|t| t.contains("折流板")),
            "管束 baffle_count=9 应聚合出折流板图"
        );
        // 3) 浮头钩圈组件图
        assert!(
            titles.iter().any(|t| t.contains("钩圈")),
            "FloatingHeadHookRing 附件应出浮头钩圈图，实际: {titles:?}"
        );
        // 4) 入口防冲板图
        assert!(
            titles.iter().any(|t| t.contains("防冲板")),
            "ImpingementPlate 附件应出防冲板图，实际: {titles:?}"
        );
        // 5) 图号统一 {设备位号}-{总图件号} 且唯一
        for (i, no) in nos.iter().enumerate() {
            assert!(
                no.starts_with("E-208-"),
                "部件图号应绑定设备位号，实际: {no}"
            );
            assert!(
                nos.iter().filter(|n| *n == no).count() == 1,
                "图号必须唯一，第 {i} 张 {no} 重复"
            );
        }
    }

    /// 修复轮 RED→GREEN：浮头钩圈附件应成对生成浮头盖独立详图
    /// （浮头盖板 + 管板侧止口 + 钩圈连接螺栓孔位，GB/T 151-2014 浮头结构成套拆图）
    #[test]
    fn test_floating_head_cover_detail_sheet_generated() {
        let mut doc = presets::preset_aes_floating_head_exchanger();
        let hook_id = doc.alloc_id();
        let ap = &mut doc.assemblies[0];
        let shell = ap
            .main_chain
            .iter_mut()
            .find(|m| m.name.contains("壳程主筒体"));
        assert!(shell.is_some(), "preset 应含壳程主筒体");
        let Some(shell) = shell else {
            return;
        };
        shell.attachments.push(pv_model::Attachment {
            id: hook_id,
            name: "B型浮头钩圈".to_string(),
            material: "16MnIII".to_string(),
            density_kg_m3: 7850.0,
            kind: AttachmentKind::InternalBaffleOrPipe {
                baffle_kind: InternalBaffleKind::FloatingHeadHookRing,
                axial_offset_mm: 4520.0,
                angle_deg: 0.0,
                size_mm: 1120.0,
                thickness_mm: 40.0,
            },
            visual: pv_model::PartVisual::rgb(150, 120, 60),
            mfg: pv_model::MfgStatus::default(),
        });
        let scene = evaluate_document(&doc);
        let entries = collect_part_drawings_with_options(&doc, &scene, &default_collect_options());
        let titles: Vec<String> = entries.iter().map(|e| e.title.clone()).collect();
        let cover = entries.iter().find(|e| e.title.contains("浮头盖"));
        assert!(
            cover.is_some(),
            "浮头钩圈附件应成对生成浮头盖详图（盖板+管板侧止口+钩圈螺栓孔位），实际标题: {titles:?}"
        );
        let Some(cover) = cover else {
            return;
        };
        assert!(
            cover.sheet.entities.len() >= 12,
            "浮头盖详图应含盖板轮廓/止口/螺栓孔等真实图元，实际 {} 个",
            cover.sheet.entities.len()
        );
        assert!(
            cover.standard_ref.contains("GB/T 151"),
            "浮头盖详图标准依据应为 GB/T 151，实际: {}",
            cover.standard_ref
        );
        assert!(
            cover.title.contains("止口") || cover.title.contains("浮头盖"),
            "浮头盖标题应体现浮头结构语义，实际: {}",
            cover.title
        );
        assert!(
            cover.part_no.ends_with('C'),
            "浮头盖与钩圈共用总图件号，图号应以 C 后缀防同号冲突，实际: {}",
            cover.part_no
        );
    }
}
