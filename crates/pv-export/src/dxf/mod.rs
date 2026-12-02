//! AutoCAD R12 (AC1009) 2D 工程图与制造排板图导出子模块

pub mod details;
pub mod dialog_sheets;
pub mod fabrication;
pub mod foundation;
pub mod hlr_iso;
pub mod layers;
pub mod layout;
pub mod part_drawings;
pub mod projection;
pub mod r12_writer;
pub mod sei;
pub mod sheet;

pub use details::{
    WeldingDetailKind, WeldingDetailParams, extract_welding_detail_params, roman_detail_index,
    select_welding_details_for_doc,
};
pub use dialog_sheets::{
    EllipticalHeadBlankSheetParams, NozzleManholeSheetParams, PipeFlangeSheetParams,
    SaddleSheetParams, SheetPickKind, TubesheetLayoutSheetParams, VesselFlangeSheetParams,
    build_elliptical_head_blank_sheet, build_nozzle_manhole_sheet, build_pipe_flange_sheet,
    build_saddle_sheet, build_tubesheet_layout_sheet, build_vessel_flange_sheet, decode_pick_tag,
    make_pick_tag, validate_dialog_sheet,
};
pub use fabrication::{
    FabricationDxfOptions, ShellWeldSeamEntry, ShellWeldSeamReport, StiffeningRingWeldSpec,
    analyze_shell_weld_seams, calc_stiffening_ring_intermittent_weld,
};
pub use foundation::{
    FoundationLoadSummary, FoundationSupportKind, SaddleFoundationPoint,
    build_foundation_layout_sheet, export_foundation_dxf_to_file, export_foundation_dxf_to_string,
    export_foundation_load_csv, extract_foundation_load_summary,
};
pub use hlr_iso::{
    HlrDxfOptions, HlrViewPreset, build_hlr_projection_sheet, export_hlr_projection_dxf_to_file,
    export_hlr_projection_dxf_to_string,
};
pub use part_drawings::{
    PartDrawingBundleReport, PartDrawingEntry, PartDrawingFileItem, PartDrawingKind,
    collect_part_drawings, export_all_part_drawings, export_all_part_drawings_with_compliance,
    export_selected_part_drawings, export_selected_part_drawings_with_compliance,
};

use crate::dto::{ExportBomTable, ExportReport, ExportStats, ExportTechSummary};
use crate::dxf::fabrication::build_fabrication_sheet;
use crate::dxf::layout::build_engineering_sheet;
use crate::dxf::r12_writer::write_r12_dxf;
use crate::error::ExportError;
use pv_kernel::EvaluatedScene;
use pv_model::PvDocument;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// GB/T 14689 标准工程图幅（横向 mm）
///
/// 基本幅面 A0~A4 为 GB/T 14689-2008 表 1 原表数值；
/// 5 种加长幅按 GB/T 14689-2008「加长幅面」条款参数化导出：
/// 短边保持基本幅面短边、长边按 1/4 或 1/2 倍率增加，
/// 长边取值与该标准表 2 中 ×5/4、×3/2 倍率幅面的长边一致（1486/1783/1261/891/630）。
/// TODO(溯源): 与 GB/T 14689-2008 表 2 原件逐项复核加长幅封闭清单口径。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum PaperSize {
    A0,
    A1,
    A2,
    A3,
    /// A4 基本幅面（210×297，横向）
    A4,
    /// A0 加长 1/4（长边 1189+297=1486，短边 841 不变）
    A0PlusQuarter,
    /// A0 加长 1/2（长边 1189+594=1783，短边 841 不变）
    A0PlusHalf,
    /// A1 加长 1/2（长边 841+420=1261，短边 594 不变）
    A1PlusHalf,
    /// A2 加长 1/2（长边 594+297=891，短边 420 不变）
    A2PlusHalf,
    /// A3 加长 1/2（长边 420+210=630，短边 297 不变）
    A3PlusHalf,
}

impl PaperSize {
    /// 返回标准横向图幅尺寸 `(宽, 高)`（mm）
    #[must_use]
    pub const fn dimensions_mm(self) -> (f64, f64) {
        match self {
            Self::A0 => (1189.0, 841.0),
            Self::A1 => (841.0, 594.0),
            Self::A2 => (594.0, 420.0),
            Self::A3 => (420.0, 297.0),
            Self::A4 => (297.0, 210.0),
            Self::A0PlusQuarter => (1486.0, 841.0),
            Self::A0PlusHalf => (1783.0, 841.0),
            Self::A1PlusHalf => (1261.0, 594.0),
            Self::A2PlusHalf => (891.0, 420.0),
            Self::A3PlusHalf => (630.0, 297.0),
        }
    }

    /// 图幅短标签（用于界面选择与续图页码标注）
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::A0 => "A0",
            Self::A1 => "A1",
            Self::A2 => "A2",
            Self::A3 => "A3",
            Self::A4 => "A4",
            Self::A0PlusQuarter => "A0+1/4",
            Self::A0PlusHalf => "A0+1/2",
            Self::A1PlusHalf => "A1+1/2",
            Self::A2PlusHalf => "A2+1/2",
            Self::A3PlusHalf => "A3+1/2",
        }
    }

    /// 自动匹配候选序列：按图幅面积由小到大排列（含全部加长幅），供比例自动选择
    ///
    /// 面积严格递增：A4 < A3 < A3+1/2 < A2 < A2+1/2 < A1 < A1+1/2 < A0 < A0+1/4 < A0+1/2，
    /// 保证自动匹配优先选最小可容纳幅面（GB/T 14689 图幅选用习惯）
    #[must_use]
    pub const fn auto_candidates() -> [Self; 10] {
        [
            Self::A4,
            Self::A3,
            Self::A3PlusHalf,
            Self::A2,
            Self::A2PlusHalf,
            Self::A1,
            Self::A1PlusHalf,
            Self::A0,
            Self::A0PlusQuarter,
            Self::A0PlusHalf,
        ]
    }
}

/// 工程图纸横放 / 竖放方向（GB/T 14689 允许幅面横放或竖放）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum PaperOrientation {
    /// 横放（默认，宽 > 高）
    #[default]
    Landscape,
    /// 竖放（宽高互换）
    Portrait,
}

impl PaperOrientation {
    pub const ALL: [Self; 2] = [Self::Landscape, Self::Portrait];

    /// 图幅标签（用于界面选择）
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Landscape => "横放",
            Self::Portrait => "竖放",
        }
    }
}

/// 图框模板样式（GB/T 10609.1 / 化工设计院 / 双语出口图框）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum TitleBlockStyle {
    /// GB/T 10609.1 标准装订图框（左侧 25mm 装订边，其余三边 10mm）
    #[default]
    GbStandardBinding,
    /// 无装订边紧凑图框（四边均 10mm 边距，绘图区最大化）
    GbCompactNoBinding,
    /// 化工设计双签署图框（装订边 + 标题栏上方双行设计/校核签署通栏）
    ChemicalDesignDualSign,
    /// 双语出口图框（标准装订边距 + 标题栏中英双语标签）
    BilingualExport,
}

impl TitleBlockStyle {
    pub const ALL: [Self; 4] = [
        Self::GbStandardBinding,
        Self::GbCompactNoBinding,
        Self::ChemicalDesignDualSign,
        Self::BilingualExport,
    ];

    /// 图框模板标签（用于界面选择）
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::GbStandardBinding => "国标装订",
            Self::GbCompactNoBinding => "无装订边",
            Self::ChemicalDesignDualSign => "化工双签署",
            Self::BilingualExport => "双语出口",
        }
    }

    /// 图框内边距 `(左装订边, 其余三边)`（mm）
    ///
    /// 无目标幅面上下文时的保守取值（其余三边按 A0/A1 档 10mm）；
    /// 有确定幅面时请改用 [`Self::margins_mm_for`] 按 GB/T 14689.1 分档取值。
    #[must_use]
    pub const fn margins_mm(self) -> (f64, f64) {
        match self {
            Self::GbCompactNoBinding => (10.0, 10.0),
            // 其余三种保持左装订边 a=25mm（GB/T 14689.1-2008 留装订边图框）
            _ => (25.0, 10.0),
        }
    }

    /// 图框内边距 `(左装订边 a, 其余三边 c)`（mm，按幅面分档）
    ///
    /// 依据 GB/T 14689.1-2008「图框格式」：留装订边图框 a=25mm，
    /// 其余三边 c：A0/A1（短边 ≥ 594mm）取 10mm，A2~A4（短边 ≤ 420mm）取 5mm；
    /// 加长幅按其短边所属基本幅面归档。无装订边紧凑模板仍取四边 10mm。
    #[must_use]
    pub const fn margins_mm_for(self, paper: PaperSize) -> (f64, f64) {
        let side_c = if paper.dimensions_mm().1 >= 594.0 {
            10.0
        } else {
            5.0
        };
        match self {
            Self::GbCompactNoBinding => (10.0, 10.0),
            _ => (25.0, side_c),
        }
    }
}

/// 双比例出图模式（模型空间 1:1 或图纸空间 1:1）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum DrawingScaleMode {
    /// 模型空间 1:1：实体保持真实毫米，图框放大 `scale` 倍（默认，DXF R12 惯例）
    #[default]
    Model1To1ScaledFrame,
    /// 图纸空间 1:1：图框保持纸面毫米，全部实体按 `1/scale` 缩放，
    /// 原生 DWG 尺寸标注经 `DIMLFAC` 测量比例还原真实毫米值
    Paper1To1ScaledEntityWithDimlfac,
}

impl DrawingScaleMode {
    pub const ALL: [Self; 2] = [
        Self::Model1To1ScaledFrame,
        Self::Paper1To1ScaledEntityWithDimlfac,
    ];

    /// 模式标签（用于界面选择）
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Model1To1ScaledFrame => "模型1:1放大图框",
            Self::Paper1To1ScaledEntityWithDimlfac => "图纸1:1缩实体",
        }
    }
}

/// 件号引线齐排排序规则（GB/T 4458.2）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum BalloonOrder {
    /// 按零部件类别分组排序（默认：受压元件→内件→附件→管口）
    #[default]
    ByCategory,
    /// 自底部起顺时针绕设备一周排序
    Clockwise,
    /// 自底部向顶部逐级排序
    BottomToTop,
}

impl BalloonOrder {
    pub const ALL: [Self; 3] = [Self::ByCategory, Self::Clockwise, Self::BottomToTop];

    /// 排序规则标签（用于界面选择）
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ByCategory => "按类别",
            Self::Clockwise => "顺时针",
            Self::BottomToTop => "自下而上",
        }
    }
}

/// 尺寸标注与件号引线样式（字高 / 箭头 / 引线 / 排序 / 方位符号）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DimAndBalloonStyle {
    /// 标注与件号数字字高（mm，GB/T 14691 常用 3.5 / 5 / 7）
    pub text_height_mm: f64,
    /// 尺寸箭头长度（mm，GB/T 4458.4 机械实心箭头）
    pub arrow_len_mm: f64,
    /// 件号引线水平基准段长度（mm）
    pub leader_len_mm: f64,
    /// 件号齐排排序规则
    pub balloon_order: BalloonOrder,
    /// 是否在管口方位图附方位角符号（0°/90°/180°/270° 十字与角度标注）
    pub show_orientation_symbol: bool,
}

impl Default for DimAndBalloonStyle {
    fn default() -> Self {
        Self {
            text_height_mm: 3.5,
            arrow_len_mm: 3.5,
            leader_len_mm: 24.0,
            balloon_order: BalloonOrder::default(),
            show_orientation_symbol: true,
        }
    }
}

/// 超长设备断开缩短画法选项（HG/T 20580 立式塔器 / 长卧罐断开画法）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct BreakViewOptions {
    /// 手动强制启用断开画法（即使长径比未达阈值）
    pub force_enabled: bool,
    /// 自动触发长径比阈值 `L/D`（总长 / 最大外径），超过时自动断开缩短
    pub auto_ld_ratio: f64,
    /// 断开后两端各保留的长度比例（0.05~0.45，两端保留段对称）
    pub keep_ratio: f64,
}

impl Default for BreakViewOptions {
    fn default() -> Self {
        Self {
            force_enabled: false,
            auto_ld_ratio: 8.0,
            keep_ratio: 0.18,
        }
    }
}

/// 焊接与结构节点图库勾选选项（挂接图面自动编罗马序号 I、II、III…）
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct WeldNodeLibraryOptions {
    /// 是否启用节点图库（关闭后仅保留模型自动挂接的最小集）
    pub enabled: bool,
    /// A/B/C/D 四类对接焊缝坡口型式系列卡（GB/T 985.1~2）
    pub groove_series: bool,
    /// 管板与筒体/换热管 a~g 型连接节点系列（GB/T 151-2014 附录 C 口径）
    pub tubesheet_grooves: bool,
    /// 补强圈与通气信号孔节点（NB/T 47019 / GB/T 150.3）
    pub repad_vent_hole: bool,
    /// 防腐衬里翻边与通气检测孔节点（HG/T 20678-2023）
    pub lining_flare: bool,
    /// GB/T 150 附录 D / HG/T 20583 非受压元件结构节点（支承圈、吊柱等）
    pub structure_nodes: bool,
}

impl Default for WeldNodeLibraryOptions {
    fn default() -> Self {
        Self {
            enabled: true,
            groove_series: true,
            tubesheet_grooves: true,
            repad_vent_hole: true,
            lining_flare: true,
            structure_nodes: true,
        }
    }
}

/// DXF 文本输出编码策略
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum DxfTextEncoding {
    /// 标准 UTF-8 文本流（现代 CAD / 矢量预览直接可读；R12/AC1009 中 `$DWGCODEPAGE=UTF-8` 非法，中文有乱码风险）
    Utf8,
    /// AutoCAD 通用 `\U+XXXX` 纯 ASCII Unicode 转义模式（Windows 版 AutoCAD / 中望 CAD / 浩辰 CAD 打开 R12 零乱码）
    #[default]
    AutoCadUnicode,
    /// 纯 ASCII 安全回退模式（用于仅支持英文 ASCII 的老旧数控套料机）
    AsciiSafe,
}

/// 2D 工程图纸语言模式（参考同类化工 CAD 软件出口项目双语出图习惯）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, JsonSchema)]
pub enum DrawingLanguage {
    /// 纯中文国标图面（默认）
    #[default]
    Chinese,
    /// 纯英文国际工程图面
    English,
    /// 中英双语对照图面（出口/涉外项目）
    Bilingual,
}

impl DrawingLanguage {
    pub const ALL: [Self; 3] = [Self::Chinese, Self::English, Self::Bilingual];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Chinese => "中文",
            Self::English => "English",
            Self::Bilingual => "中英双语",
        }
    }

    /// 按当前图纸语言选择或拼装文本
    #[must_use]
    pub fn pick(self, zh: &str, en: &str) -> String {
        match self {
            Self::Chinese => zh.to_string(),
            Self::English => en.to_string(),
            Self::Bilingual => format!("{zh} / {en}"),
        }
    }
}

/// AutoCAD R12 (AC1009) DXF 导出选项
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
pub struct DxfExportOptions {
    /// 可选指定图幅（为空时按设备尺寸自动匹配 A4~A0 及加长幅）
    pub paper_size: Option<PaperSize>,
    /// 可选强制比例分母（如 `20.0` 表示 1:20；为空时自动匹配标准比例序列）
    pub forced_scale: Option<f64>,
    /// 文本编码策略
    pub encoding: DxfTextEncoding,
    /// 是否输出管口方位图
    pub include_nozzle_orientation_view: bool,
    /// 是否在图幅右侧附加筒节展开排板图与封头下料圆
    pub include_unfold_sheet: bool,
    /// 2D 图纸语言（中文 / English / 中英双语）
    #[serde(default)]
    pub language: DrawingLanguage,
    /// 是否将图面零部件明细表拆分为「主体明细表」与「管口明细表」两张独立表
    #[serde(default)]
    pub separate_nozzle_bom: bool,
    /// SEC-28 特检院图审合规门禁（设计许可 + 四级责任签署）。
    ///
    /// `None` 等价于 [`crate::sei_gate::SeiComplianceGate::unsigned`]，
    /// 即按工程草图处理并强制加盖防伪水印。
    /// **刻意不提供"关闭水印"选项**——否则法定闭环可被一行代码绕过。
    #[serde(default)]
    pub sei_gate: Option<crate::sei_gate::SeiComplianceGate>,
    /// 图纸横放 / 竖放方向（默认横放）
    #[serde(default)]
    pub orientation: PaperOrientation,
    /// 图框模板样式（默认 GB/T 10609.1 标准装订）
    #[serde(default)]
    pub title_block_style: TitleBlockStyle,
    /// 双比例出图模式（默认模型空间 1:1 放大图框）
    #[serde(default)]
    pub scale_mode: DrawingScaleMode,
    /// 尺寸标注与件号引线样式（字高 / 箭头 / 引线 / 件号排序 / 方位符号）
    #[serde(default)]
    pub dim_style: DimAndBalloonStyle,
    /// 超长设备断开缩短画法选项（默认长径比 > 8.0 自动断开）
    #[serde(default)]
    pub break_view: BreakViewOptions,
    /// 焊接与结构节点图库勾选项（默认全部启用）
    #[serde(default)]
    pub weld_node_library: WeldNodeLibraryOptions,
    /// 节点详图独立子比例（`None` 时随总图比例；如 `1.0` 表示详图按 1:1 独立出图）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail_scale_override: Option<f64>,
}

impl Default for DxfExportOptions {
    fn default() -> Self {
        Self {
            paper_size: None,
            forced_scale: None,
            encoding: DxfTextEncoding::default(),
            include_nozzle_orientation_view: true,
            include_unfold_sheet: true,
            language: DrawingLanguage::Chinese,
            separate_nozzle_bom: false,
            sei_gate: None,
            orientation: PaperOrientation::default(),
            title_block_style: TitleBlockStyle::default(),
            scale_mode: DrawingScaleMode::default(),
            dim_style: DimAndBalloonStyle::default(),
            break_view: BreakViewOptions::default(),
            weld_node_library: WeldNodeLibraryOptions::default(),
            detail_scale_override: None,
        }
    }
}

/// 内存导出 AC1009 (R12) DXF 字符串及导出报告
pub fn export_dxf_to_string(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    bom: Option<&ExportBomTable>,
    tech: Option<&ExportTechSummary>,
    options: &DxfExportOptions,
) -> Result<(String, ExportReport), ExportError> {
    let fallback_bom;
    let effective_bom = match bom {
        Some(b) => b,
        None => {
            fallback_bom = ExportBomTable::from_document_and_scene(doc, scene);
            &fallback_bom
        }
    };

    let sheet = build_engineering_sheet(doc, scene, effective_bom, tech, options)?;
    let entity_count = sheet.entities.len();
    let (content, warnings) = write_r12_dxf(&sheet, options.encoding);

    let report = ExportReport {
        format: "DXF AC1009 (R12)".to_string(),
        output_path: None,
        stats: ExportStats {
            byte_len: content.len(),
            entity_count,
            instanced_tube_count: 0,
            tube_prototype_count: 0,
        },
        warnings,
    };
    Ok((content, report))
}

/// 导出 AC1009 (R12) DXF 文件至指定路径
pub fn export_dxf_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    bom: Option<&ExportBomTable>,
    tech: Option<&ExportTechSummary>,
    options: &DxfExportOptions,
) -> Result<ExportReport, ExportError> {
    let (content, mut report) = export_dxf_to_string(doc, scene, bom, tech, options)?;
    let path_ref = path.as_ref();
    if let Some(parent) = path_ref.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建导出目录失败: {e}")))?;
    }
    atomic_write_bytes(path_ref, content.as_bytes(), "写入 DXF 文件失败")?;
    report.output_path = Some(path_ref.display().to_string());
    Ok(report)
}

/// 内存导出独立车间制造图（展开排板 + 马鞍开孔下料 + 环板/封头下料 + 开孔坐标表）AC1009 DXF
pub fn export_fabrication_dxf_to_string(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    options: &FabricationDxfOptions,
) -> Result<(String, ExportReport), ExportError> {
    let sheet = build_fabrication_sheet(doc, scene, options)?;
    let entity_count = sheet.entities.len();
    let (content, warnings) = write_r12_dxf(&sheet, options.encoding);

    let report = ExportReport {
        format: "DXF AC1009 (R12) 制造图".to_string(),
        output_path: None,
        stats: ExportStats {
            byte_len: content.len(),
            entity_count,
            instanced_tube_count: 0,
            tube_prototype_count: 0,
        },
        warnings,
    };
    Ok((content, report))
}

/// 导出独立车间制造图 AC1009 (R12) DXF 文件至指定路径
pub fn export_fabrication_dxf_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    options: &FabricationDxfOptions,
) -> Result<ExportReport, ExportError> {
    let (content, mut report) = export_fabrication_dxf_to_string(doc, scene, options)?;
    let path_ref = path.as_ref();
    if let Some(parent) = path_ref.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建导出目录失败: {e}")))?;
    }
    atomic_write_bytes(path_ref, content.as_bytes(), "写入制造图 DXF 文件失败")?;
    report.output_path = Some(path_ref.display().to_string());
    Ok(report)
}

/// 构建「当前可见构件」的正交投影轮廓 2D `DrawingSheet`（供桌面端实时预览弹窗与 DXF 导出共用真源）
pub fn build_visible_projection_sheet(
    doc: &PvDocument,
    scene: &EvaluatedScene,
) -> Result<sheet::DrawingSheet, ExportError> {
    let mut min_x = f64::INFINITY;
    let mut max_x = f64::NEG_INFINITY;
    let mut min_z = f64::INFINITY;
    let mut max_z = f64::NEG_INFINITY;
    let mut visible_parts = 0_usize;

    for part in &scene.parts {
        if !part.visual.visible {
            continue;
        }
        visible_parts += 1;
        for pt in &part.mesh.edge_positions {
            let x = f64::from(pt[0]);
            let z = f64::from(pt[2]);
            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_z = min_z.min(z);
            max_z = max_z.max(z);
        }
    }
    if visible_parts == 0 || !min_x.is_finite() {
        min_x = 0.0;
        max_x = 1000.0;
        min_z = 0.0;
        max_z = 1000.0;
    }
    let span_x = (max_x - min_x).max(200.0);
    let span_z = (max_z - min_z).max(200.0);
    let mut sheet = sheet::DrawingSheet::new(span_x + 400.0, span_z + 400.0, 1.0);

    for part in &scene.parts {
        if !part.visual.visible {
            continue;
        }
        // clippy 1.100 起 chunks_exact(常量) 建议改用 as_chunks::<N>().0
        for seg in part.mesh.edge_positions.as_chunks::<2>().0 {
            let x0 = f64::from(seg[0][0]);
            let y0 = f64::from(seg[0][2]);
            let x1 = f64::from(seg[1][0]);
            let y1 = f64::from(seg[1][2]);
            if (x1 - x0).hypot(y1 - y0) >= 0.5 {
                sheet.add_line("PV_OUTLINE", x0, y0, x1, y1);
            }
        }
    }
    let text_h = (span_x.max(span_z) * 0.018).clamp(18.0, 120.0);
    sheet.add_text(
        "PV_TEXT",
        min_x,
        min_z - text_h * 2.2,
        text_h,
        0.0,
        sheet::TextAlign::Left,
        format!(
            "{} 可见模型投影轮廓 (XZ立面, 可见构件 {} 件, 包络 {:.0}x{:.0} mm)",
            doc.meta.equipment_tag, visible_parts, span_x, span_z
        ),
    );

    Ok(sheet)
}

/// 内存导出「当前可见构件」的正交投影轮廓 AC1009 DXF（参考同类化工 CAD 软件隔离导出能力，
/// 支持先隔离/隐藏构件后导出）
pub fn export_visible_projection_dxf_to_string(
    doc: &PvDocument,
    scene: &EvaluatedScene,
    encoding: DxfTextEncoding,
) -> Result<(String, ExportReport), ExportError> {
    let sheet = build_visible_projection_sheet(doc, scene)?;
    let entity_count = sheet.entities.len();
    let (content, warnings) = write_r12_dxf(&sheet, encoding);
    let report = ExportReport {
        format: "DXF AC1009 (R12) 可见投影轮廓".to_string(),
        output_path: None,
        stats: ExportStats {
            byte_len: content.len(),
            entity_count,
            instanced_tube_count: 0,
            tube_prototype_count: 0,
        },
        warnings,
    };
    Ok((content, report))
}

/// 导出「当前可见构件」的正交投影轮廓 AC1009 DXF 文件
pub fn export_visible_projection_dxf_to_file(
    path: impl AsRef<Path>,
    doc: &PvDocument,
    scene: &EvaluatedScene,
    encoding: DxfTextEncoding,
) -> Result<ExportReport, ExportError> {
    let (content, mut report) = export_visible_projection_dxf_to_string(doc, scene, encoding)?;
    let path_ref = path.as_ref();
    if let Some(parent) = path_ref.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| ExportError::Io(format!("创建导出目录失败: {e}")))?;
    }
    atomic_write_bytes(
        path_ref,
        content.as_bytes(),
        "写入可见投影轮廓 DXF 文件失败",
    )?;
    report.output_path = Some(path_ref.display().to_string());
    Ok(report)
}

pub(crate) fn atomic_write_bytes(
    path: &Path,
    bytes: &[u8],
    err_prefix: &str,
) -> Result<(), ExportError> {
    let tmp_name = format!(
        "{}.tmp",
        path.file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("drawing.dxf")
    );
    let tmp_path = path.with_file_name(tmp_name);
    std::fs::write(&tmp_path, bytes).map_err(|e| ExportError::Io(format!("{err_prefix}: {e}")))?;
    std::fs::rename(&tmp_path, path).map_err(|e| {
        let _ = std::fs::remove_file(&tmp_path);
        ExportError::Io(format!("{err_prefix}: {e}"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dxf::layers::STANDARD_LAYERS;
    use pv_kernel::evaluate_document;
    use pv_model::presets;

    /// 测试校验原始中文文本时显式使用 UTF-8；生产默认已改为 R12 安全的 AutoCadUnicode
    fn utf8_dxf_options() -> DxfExportOptions {
        DxfExportOptions {
            encoding: DxfTextEncoding::Utf8,
            ..Default::default()
        }
    }

    fn utf8_fab_options() -> FabricationDxfOptions {
        FabricationDxfOptions {
            encoding: DxfTextEncoding::Utf8,
            ..Default::default()
        }
    }

    #[test]
    fn r12_default_uses_autocad_unicode_and_utf8_with_chinese_warns() -> Result<(), ExportError> {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let (dxf, report) =
            export_dxf_to_string(&doc, &scene, None, None, &DxfExportOptions::default())?;
        assert!(dxf.contains("ANSI_936"), "R12 默认代码页应为 ANSI_936");
        assert!(dxf.contains("\\U+"), "R12 默认应输出 \\U+XXXX 中文转义");
        assert!(dxf.is_ascii(), "R12 默认输出应全 ASCII 避免代码页乱码");
        assert!(
            !report.warnings.iter().any(|w| w.contains("UTF-8")),
            "默认编码不应触发 UTF-8 告警"
        );

        let (_, utf8_report) = export_dxf_to_string(&doc, &scene, None, None, &utf8_dxf_options())?;
        assert!(
            utf8_report.warnings.iter().any(|w| w.contains("UTF-8")),
            "显式 Utf8 + 中文应给出 R12 乱码风险告警"
        );
        Ok(())
    }

    #[test]
    fn r12_writer_warns_on_nonfinite_coordinates() {
        let mut sheet = sheet::DrawingSheet::new(420.0, 297.0, 20.0);
        sheet.add_line("PV_GB", 0.0, 0.0, f64::NAN, 10.0);
        let (dxf, warnings) = write_r12_dxf(&sheet, DxfTextEncoding::default());
        assert!(dxf.contains("AC1009"));
        assert!(
            warnings.iter().any(|w| w.contains("非有限坐标")),
            "NaN 坐标必须显式告警，不得静默写 0"
        );
    }

    /// 校验 DXF 组码严格成对且全部组码均为合法整数
    fn assert_valid_ac1009_pairs(dxf: &str) {
        let lines: Vec<&str> = dxf.lines().collect();
        assert!(lines.len() >= 20);
        assert_eq!(lines.len() % 2, 0, "DXF 组码必须严格成对");
        for pair in lines.as_chunks::<2>().0 {
            let code_res = pair[0].trim().parse::<i32>();
            assert!(code_res.is_ok(), "非法组码行: {}", pair[0]);
        }
        assert!(dxf.contains("AC1009"));
        assert!(dxf.contains("HEADER"));
        assert!(dxf.contains("TABLES"));
        assert!(dxf.contains("BLOCKS"));
        assert!(dxf.contains("ENTITIES"));
        assert!(dxf.trim_end().ends_with("EOF"));
    }

    #[test]
    fn dxf_r12_3e_128_has_valid_ac1009_structure_all_layers_and_no_tube_explosion()
    -> Result<(), ExportError> {
        let doc = presets::preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);
        let (dxf, report) = export_dxf_to_string(&doc, &scene, None, None, &utf8_dxf_options())?;

        assert_valid_ac1009_pairs(&dxf);
        for layer in STANDARD_LAYERS {
            assert!(dxf.contains(layer.name), "缺少标准图层: {}", layer.name);
        }
        // 严禁把数百/万根换热管逐根投影进 DXF，图元总数应保持轻量可控
        assert!(report.stats.entity_count < 2000);
        assert!(dxf.contains("壳程 / 管程"));
        assert!(dxf.contains("PV_WELD"));
        assert!(dxf.contains("A、B类焊缝详图"));
        assert!(dxf.contains("连接标准"));
        assert!(dxf.contains("净重/操作/充水"));

        // 3E-128 制造图应包含锥壳扇形展开与管板布管下料图
        let (fab_3e, _) = export_fabrication_dxf_to_string(&doc, &scene, &utf8_fab_options())?;
        assert_valid_ac1009_pairs(&fab_3e);
        assert!(fab_3e.contains("锥壳扇形下料"));
        assert!(fab_3e.contains("管板布管下料"));
        Ok(())
    }

    #[test]
    fn dxf_r12_v1101_ptfe_tank_embeds_lining_layer_and_unfold_dimensions() -> Result<(), ExportError>
    {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let scene = evaluate_document(&doc);
        let (dxf, _) = export_dxf_to_string(&doc, &scene, None, None, &utf8_dxf_options())?;

        assert_valid_ac1009_pairs(&dxf);
        assert!(dxf.contains("PV_LINING"));
        assert!(dxf.contains("展开"));
        assert!(dxf.contains("下料"));
        assert!(dxf.contains("TSG 21-2016 《固定式压力容器安全技术监察规程》"));
        assert!(dxf.contains("GB/T 25198-2023 《压力容器封头》"));
        Ok(())
    }

    #[test]
    fn dxf_r12_y101_spray_tower_assembly_and_fabrication_drawings_are_complete()
    -> Result<(), ExportError> {
        let doc = presets::preset_y101_spray_tower();
        let scene = evaluate_document(&doc);

        // 1. 2D 工程总图校核：15 年年限、常压(ATM) 容器类别、地脚螺栓方位图、EL14720 平台标高
        let (ga_dxf, ga_rep) = export_dxf_to_string(&doc, &scene, None, None, &utf8_dxf_options())?;
        assert_valid_ac1009_pairs(&ga_dxf);
        assert!(ga_rep.stats.entity_count > 300);
        assert!(ga_dxf.contains("15 年"));
        // T4：容器类别按图面惯例归一为「常压(ATM)」，旧断言「常压非监检容器」同步更新
        assert!(ga_dxf.contains("常压(ATM)"));
        assert!(ga_dxf.contains("地脚螺栓孔方位图"));
        assert!(ga_dxf.contains("EL14720"));

        // 2. 独立车间制造图校核：筒体/裙座展开、N2 大开孔、开孔展开坐标表、抗风圈与基础环下料
        let (fab_dxf, fab_rep) =
            export_fabrication_dxf_to_string(&doc, &scene, &utf8_fab_options())?;
        assert_valid_ac1009_pairs(&fab_dxf);
        assert!(fab_rep.stats.entity_count > 200);
        assert!(fab_dxf.contains("制造排板与开孔下料图"));
        assert!(fab_dxf.contains("开孔展开坐标表"));
        assert!(fab_dxf.contains("塔器裙座(件6)"));
        assert!(fab_dxf.contains("N2(烟气进口DN1800)"));
        assert!(fab_dxf.contains("基础环"));
        assert!(fab_dxf.contains("三头螺旋抗风板"));

        // 3. AutoCadUnicode 编码模式校验：全文件纯 ASCII 且含 \U+XXXX 中文转义
        let (uni_dxf, _) = export_dxf_to_string(
            &doc,
            &scene,
            None,
            None,
            &DxfExportOptions {
                encoding: DxfTextEncoding::AutoCadUnicode,
                ..Default::default()
            },
        )?;
        assert_valid_ac1009_pairs(&uni_dxf);
        assert!(
            uni_dxf.is_ascii(),
            "AutoCadUnicode 模式必须全文件纯 ASCII 避免代码页乱码"
        );
        assert!(
            uni_dxf.contains("\\U+"),
            "AutoCadUnicode 模式应包含 \\U+XXXX 中文转义"
        );
        Ok(())
    }

    #[test]
    fn bilingual_and_separated_nozzle_bom_dxf() -> Result<(), Box<dyn std::error::Error>> {
        let doc = presets::preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);
        let (dxf, _) = export_dxf_to_string(
            &doc,
            &scene,
            None,
            None,
            &DxfExportOptions {
                language: DrawingLanguage::Bilingual,
                separate_nozzle_bom: true,
                ..Default::default()
            },
        )?;
        assert_valid_ac1009_pairs(&dxf);
        assert!(dxf.contains("NOZZLE SCHEDULE"));
        assert!(dxf.contains("DESIGN DATA"));
        assert!(dxf.contains("Main Vessel BOM") || dxf.contains("主体明细表"));
        Ok(())
    }

    /// SEC-28 端到端：默认（未配置签署链）必须强制加盖防伪水印，
    /// 且水印不得因任何选项而消失。
    #[test]
    fn sec28_unsigned_drawing_is_forced_to_carry_watermark() -> Result<(), ExportError> {
        let doc = presets::preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);

        // 默认选项：sei_gate = None → 视为未签署
        let (dxf, _) = export_dxf_to_string(&doc, &scene, None, None, &utf8_dxf_options())?;
        assert_valid_ac1009_pairs(&dxf);
        assert!(
            dxf.contains(crate::sei_gate::SKETCH_WATERMARK_TEXT),
            "未签署图纸必须强制叠加防伪水印"
        );
        assert!(dxf.contains("PV_WATERMARK"), "应生成独立水印图层");
        assert!(dxf.contains("（待签）"), "签字区应标注待签角色");

        // 遍历全部语言与常用选项组合，水印都不得消失（证明无旁路）
        for lang in [
            DrawingLanguage::Chinese,
            DrawingLanguage::English,
            DrawingLanguage::Bilingual,
        ] {
            for sep in [false, true] {
                let (d, _) = export_dxf_to_string(
                    &doc,
                    &scene,
                    None,
                    None,
                    &DxfExportOptions {
                        encoding: DxfTextEncoding::Utf8,
                        language: lang,
                        separate_nozzle_bom: sep,
                        include_unfold_sheet: false,
                        include_nozzle_orientation_view: false,
                        ..Default::default()
                    },
                )?;
                assert!(
                    d.contains(crate::sei_gate::SKETCH_WATERMARK_TEXT),
                    "语言 {lang:?} / separate_nozzle_bom={sep} 下水印不得消失"
                );
            }
        }
        Ok(())
    }

    /// SEC-28 端到端：四级签署 + 许可证齐全后，水印必须消失并呈现签署栏。
    #[test]
    fn sec28_fully_signed_drawing_drops_watermark() -> Result<(), ExportError> {
        use crate::sei_gate::{DesignSignRole, SeiComplianceGate, SignatureEntry};

        let doc = presets::preset_3e_128_kettle_exchanger();
        let scene = evaluate_document(&doc);
        let gate = SeiComplianceGate {
            design_license_no: "TS1710123-2026".to_string(),
            signatures: DesignSignRole::ALL
                .into_iter()
                .map(|role| SignatureEntry {
                    role,
                    signer: "张伟".to_string(),
                    cert_no: "APS-2026-0187".to_string(),
                    signed_at: "2026-11-22T18:30:00+08:00".to_string(),
                    content_hash: "a".repeat(64),
                })
                .collect(),
        };

        let (dxf, _) = export_dxf_to_string(
            &doc,
            &scene,
            None,
            None,
            &DxfExportOptions {
                encoding: DxfTextEncoding::Utf8,
                sei_gate: Some(gate.clone()),
                ..Default::default()
            },
        )?;
        assert_valid_ac1009_pairs(&dxf);
        assert!(
            !dxf.contains(crate::sei_gate::SKETCH_WATERMARK_TEXT),
            "完整签署后严禁再叠加防伪水印"
        );
        assert!(dxf.contains("TS1710123-2026"), "应呈现设计许可证编号");
        assert!(dxf.contains("张伟"), "应呈现签署人");
        assert!(dxf.contains("APS-2026-0187"), "应呈现注册编号");
        assert!(dxf.contains("存证校验"), "应呈现存证校验行");

        // 抽掉"审定"签署 → 必须立刻退回水印状态
        let mut partial = gate;
        partial
            .signatures
            .retain(|e| e.role != DesignSignRole::Approve);
        let (dxf2, _) = export_dxf_to_string(
            &doc,
            &scene,
            None,
            None,
            &DxfExportOptions {
                encoding: DxfTextEncoding::Utf8,
                sei_gate: Some(partial),
                ..Default::default()
            },
        )?;
        assert!(
            dxf2.contains(crate::sei_gate::SKETCH_WATERMARK_TEXT),
            "缺任一签署即应退回水印"
        );
        Ok(())
    }

    #[test]
    fn visible_projection_dxf_respects_part_visibility() -> Result<(), ExportError> {
        let doc = presets::preset_v1101_vertical_ptfe_tank();
        let mut scene = evaluate_document(&doc);
        let (full_dxf, full_rep) =
            export_visible_projection_dxf_to_string(&doc, &scene, DxfTextEncoding::Utf8)?;
        assert_valid_ac1009_pairs(&full_dxf);
        assert!(full_rep.stats.entity_count > 50);

        for (i, part) in scene.parts.iter_mut().enumerate() {
            part.visual.visible = i == 0;
        }
        let (iso_dxf, iso_rep) =
            export_visible_projection_dxf_to_string(&doc, &scene, DxfTextEncoding::Utf8)?;
        assert_valid_ac1009_pairs(&iso_dxf);
        assert!(iso_rep.stats.entity_count < full_rep.stats.entity_count);
        assert!(iso_dxf.contains("可见构件 1 件"));
        Ok(())
    }

    #[test]
    fn test_format_pipe_spec_manhole_and_standards() {
        use super::layout::format_pipe_spec;

        // 1. 公制 (Series B) 人孔大通径规格精确匹配（消除死代码检验）
        // DN500 -> Φ530×8
        let spec_500 = format_pipe_spec(500.0, 0.0, false);
        assert_eq!(
            spec_500, "Φ530×8",
            "DN500 公制人孔外径应为 Φ530×8，实际输出为: {spec_500}"
        );

        // DN600 -> Φ630×8
        let spec_600 = format_pipe_spec(600.0, 0.0, false);
        assert_eq!(
            spec_600, "Φ630×8",
            "DN600 公制人孔外径应为 Φ630×8，实际输出为: {spec_600}"
        );

        // DN800 -> 800 + 30 = Φ830×8
        let spec_800 = format_pipe_spec(800.0, 0.0, false);
        assert_eq!(
            spec_800, "Φ830×8",
            "DN800 公制人孔外径应为 Φ830×8，实际输出为: {spec_800}"
        );

        // 2. 显式壁厚覆盖测试
        let spec_500_custom_thk = format_pipe_spec(500.0, 10.0, false);
        assert_eq!(spec_500_custom_thk, "Φ530×10", "显式指定壁厚 10mm 应生效");

        // 3. 常规 Series B 无缝钢管查表测试 (DN100 -> Φ108×5 依据 GB/T 8163-2018)
        let spec_100 = format_pipe_spec(100.0, 0.0, false);
        assert_eq!(
            spec_100, "Φ108×5",
            "DN100 Series B 应匹配无缝钢管标准尺寸 Φ108×5"
        );

        // 4. Series A (美标/Class 系列) 查表测试 (DN100 -> Φ114 系列)
        let spec_100_a = format_pipe_spec(100.0, 0.0, true);
        assert!(
            spec_100_a.starts_with("Φ114"),
            "DN100 Series A 外径应为 Φ114 系列"
        );
    }

    #[test]
    fn dxf_r12_nozzle_schedule_12_columns_all_languages_and_elevation_spec()
    -> Result<(), ExportError> {
        let mut doc = presets::preset_3e_128_kettle_exchanger();
        let man_id = doc.alloc_id();
        // 在主链首个主筒体上动态装配一个 DN500 标准公制人孔
        if let Some(ap) = doc.assemblies.first_mut()
            && let Some(mc) = ap.main_chain.first_mut()
        {
            mc.attachments.push(pv_model::Attachment {
                id: man_id,
                name: "MAN1".to_string(),
                material: "Q345R".to_string(),
                density_kg_m3: 7850.0,
                kind: pv_model::AttachmentKind::Nozzle {
                    dn_mm: 500.0,
                    projection_mm: 350.0,
                    wall_thickness_mm: 0.0,
                    axial_offset_mm: 500.0,
                    angle_deg: 0.0,
                    has_repad: true,
                    pn_mpa: 1.6,
                    is_manhole: true,
                    flange_spec: pv_model::NozzleFlangeSpec {
                        flange_type: "WN".to_string(),
                        facing: "RF".to_string(),
                        standard: "HG/T 20592-2009".to_string(),
                        service_purpose: "公称通径人孔".to_string(),
                        ..Default::default()
                    },
                },
                visual: pv_model::PartVisual::rgb(200, 100, 50),
                mfg: pv_model::MfgStatus::default(),
            });
        }
        let scene = evaluate_document(&doc);

        // 1. 中文模式 (Chinese)：断言包含新增的 12 列表头与真实数据
        let (dxf_cn, _) = export_dxf_to_string(
            &doc,
            &scene,
            None,
            None,
            &DxfExportOptions {
                encoding: DxfTextEncoding::Utf8,
                language: DrawingLanguage::Chinese,
                ..Default::default()
            },
        )?;
        assert_valid_ac1009_pairs(&dxf_cn);
        let cn_headers = [
            "符号",
            "DN",
            "PN",
            "连接标准",
            "法兰型式",
            "密封面",
            "接管规格",
            "材质",
            "用途/名称",
            "外伸",
            "标高",
            "方位",
        ];
        for hdr in &cn_headers {
            assert!(dxf_cn.contains(hdr), "中文管口表缺少列头: {hdr}");
        }
        // 断言接管规格包含标准 Φ 格式与材质
        assert!(dxf_cn.contains("Φ"), "管口表应包含接管规格 Φ 前缀");
        // 核心死代码消灭断言：DN500 人孔应包含 Φ530×8
        assert!(
            dxf_cn.contains("Φ530×8"),
            "管口表中 DN500 人孔外径规格必须输出为 Φ530×8"
        );
        assert!(
            dxf_cn.contains("标高自基准面算起"),
            "底部注记应说明标高基准"
        );
        assert!(dxf_cn.contains("HG/T21515"), "人孔标准应标注 HG/T21515");

        // 2. 英文模式 (English)：断言包含 12 列英文列头与英文注记
        let (dxf_en, _) = export_dxf_to_string(
            &doc,
            &scene,
            None,
            None,
            &DxfExportOptions {
                language: DrawingLanguage::English,
                ..Default::default()
            },
        )?;
        assert_valid_ac1009_pairs(&dxf_en);
        let en_headers = [
            "Mark",
            "DN",
            "PN",
            "Standard",
            "Type",
            "Face",
            "Pipe Size",
            "Material",
            "Service",
            "Proj.",
            "Elev.",
            "Angle",
        ];
        for hdr in &en_headers {
            assert!(dxf_en.contains(hdr), "英文管口表缺少列头: {hdr}");
        }
        assert!(
            dxf_en.contains("elev. from datum"),
            "英文底部注记应包含标高说明"
        );
        assert!(
            dxf_en.contains("Note: Flanges comply with"),
            "英文底部注记应符合规范格式"
        );

        // 3. 双语模式 (Bilingual)：断言包含 12 列双语列头
        let (dxf_bi, _) = export_dxf_to_string(
            &doc,
            &scene,
            None,
            None,
            &DxfExportOptions {
                encoding: DxfTextEncoding::Utf8,
                language: DrawingLanguage::Bilingual,
                ..Default::default()
            },
        )?;
        assert_valid_ac1009_pairs(&dxf_bi);
        let bi_headers = [
            "符号/Mk",
            "DN",
            "PN",
            "标准/Std",
            "型式/Typ",
            "面/Face",
            "接管/Pipe",
            "材质/Mat",
            "用途/Use",
            "外伸/H",
            "标高/EL",
            "方位/Ang",
        ];
        for hdr in &bi_headers {
            assert!(dxf_bi.contains(hdr), "双语管口表缺少列头: {hdr}");
        }

        Ok(())
    }

    /// P2 + P3 导出回归：平台/梯子细部规格与 P2 附属件新字段切实反映进 DXF 出图
    #[test]
    fn dxf_exports_p2_attachment_details_and_p3_platform_ladder_specs() -> Result<(), ExportError> {
        let mut doc = presets::preset_y101_spray_tower();
        let pf_id = doc
            .assemblies
            .iter()
            .flat_map(|a| &a.main_chain)
            .flat_map(|m| &m.attachments)
            .find(|a| matches!(a.kind, pv_model::AttachmentKind::Platform { .. }))
            .map(|a| a.id)
            .ok_or_else(|| ExportError::InvalidParameter("Y-101 应含平台".to_string()))?;
        doc.set_platform_spec(
            pf_id,
            &pv_model::PlatformDetailSpec {
                platform_kind: "整圈平台".to_string(),
                deck_type: "钢格栅板(G325/30/100)".to_string(),
                load_kn_m2: 4.0,
                ..Default::default()
            },
        );
        let sv_id = doc.alloc_id();
        let lg_id = doc.alloc_id();
        if let Some(cyl) = doc
            .assemblies
            .iter_mut()
            .flat_map(|a| a.main_chain.iter_mut())
            .find(|m| matches!(m.kind, pv_model::MainComponentKind::Cylinder { .. }))
        {
            cyl.attachments.push(pv_model::Attachment {
                id: sv_id,
                name: "PSV1".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: pv_model::AttachmentKind::SafetyReliefDevice {
                    device_kind: pv_model::SafetyReliefKind::SafetyValve,
                    dn_mm: 50.0,
                    outlet_dn_mm: 80.0,
                    set_pressure_mpa: 1.6,
                    projection_mm: 1200.0,
                    axial_offset_mm: 1200.0,
                    angle_deg: 0.0,
                    axial_datum: pv_model::AxialDatum::HeadTangent,
                },
                visual: Default::default(),
                mfg: Default::default(),
            });
            cyl.attachments.push(pv_model::Attachment {
                id: lg_id,
                name: "LT1".to_string(),
                material: "S30408".to_string(),
                density_kg_m3: 7930.0,
                kind: pv_model::AttachmentKind::LevelGauge {
                    dn_mm: 25.0,
                    center_distance_mm: 1000.0,
                    projection_mm: 1220.0,
                    axial_offset_mm: 1500.0,
                    angle_deg: 90.0,
                    pn_mpa: 1.6,
                    is_magnetic: true,
                    has_drain_valve: true,
                    has_heat_tracing: true,
                    has_remote_transmitter: true,
                },
                visual: Default::default(),
                mfg: Default::default(),
            });
        }
        let scene = evaluate_document(&doc);
        let (dxf, _) = export_dxf_to_string(
            &doc,
            &scene,
            None,
            None,
            &DxfExportOptions {
                encoding: DxfTextEncoding::Utf8,
                language: DrawingLanguage::Chinese,
                ..Default::default()
            },
        )?;
        assert_valid_ac1009_pairs(&dxf);
        assert!(dxf.contains("钢格栅板") && dxf.contains("活载荷4kN/m²"));
        assert!(dxf.contains("PSV1(DN50/DN80)"));
        assert!(dxf.contains("LT1(LT)[伴热]"));
        Ok(())
    }
}
